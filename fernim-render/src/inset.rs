//! The scene seen by another camera, inside of a rectangle on the screen.
//!
//! It is drawn as in a whole image: by a camera that sees in the rectangle what that of the
//! view does, and around it what does not fit. All of it is moved to where the rectangle is
//! and cut to its pixels. So strokes are as wide there as in the rest of the image.
//!
//! It is moved in the vertices and not in the viewport of the GPU, which would have the size
//! of the image: what is out of it is cut, and a part of a rectangle that is larger than the
//! image, or that is off to one side, would be missing.

use crate::draw_list::{Command, DrawList, finite_paints};
use crate::lamps::Stage;
use crate::order::is_fixed;
use crate::project::{Lens, Window};
use crate::screen::Area;
use crate::tess::NEAR;
use crate::view::View;
use fernim_core::item::{Fading, Fill, Placement, Rectangle, VItem};
use fernim_core::scene::{Camera, FRAME_HEIGHT};
use fernim_core::timeline::Frame;
use glam::{DVec2, Vec2, Vec3};

/// The corners of `inset`, a view, in the frame: the lower left one and the upper right one.
/// `None` if it cannot be drawn.
fn corners(inset: &VItem) -> Option<[Vec2; 2]> {
    let is_right = is_fixed(inset)
        && inset.points.len() == 4
        && inset.points.iter().all(|p| p.is_finite())
        && inset.stroke.width.is_finite()
        && finite_paints(inset);
    let first = inset.points.first().filter(|_| is_right)?.truncate();
    let grow = |[lo, hi]: [Vec2; 2], p: &Vec3| [lo.min(p.truncate()), hi.max(p.truncate())];
    Some(inset.points.iter().fold([first; 2], grow))
}

/// The pixels of the image that are between two corners of the frame, each side at the
/// nearest limit between two. `None` if there are none.
fn pixels([lo, hi]: [DVec2; 2], view: &View) -> Option<Area> {
    let size = DVec2::new(view.width.into(), view.height.into());
    let to_pixels = size.y / f64::from(FRAME_HEIGHT);
    let round = |x: f64, y: f64| {
        let at = size / 2.0 + DVec2::new(x, -y) * to_pixels;
        at.round().clamp(DVec2::ZERO, size).as_uvec2()
    };
    let (start, end) = (round(lo.x, hi.y), round(hi.x, lo.y));
    (start.x < end.x && start.y < end.y).then(|| Area {
        x: start.x,
        y: start.y,
        width: end.x - start.x,
        height: end.y - start.y,
    })
}

/// The corners of these pixels in the frame.
fn in_frame(area: &Area, view: &View) -> [DVec2; 2] {
    let px = f64::from(FRAME_HEIGHT) / f64::from(view.height);
    let at = |column: u32, row: u32| {
        let x = f64::from(column) - f64::from(view.width) / 2.0;
        DVec2::new(x, f64::from(view.height) / 2.0 - f64::from(row)) * px
    };
    [
        at(area.x, area.y + area.height),
        at(area.x + area.width, area.y),
    ]
}

/// The camera that sees in the whole height of the frame what `camera` does in `height` of
/// it, and more around that. It is at the same place.
fn whole(camera: &Camera, height: f64) -> Camera {
    let times = f64::from(FRAME_HEIGHT) / height;
    let slope = (f64::from(camera.fov) / 2.0).tan() * times;
    let mut whole = *camera;
    whole.height = (f64::from(camera.height) * times) as f32;
    whole.fov = (2.0 * slope.atan()) as f32;
    whole
}

/// A rectangle on the screen, without style.
fn rectangle([lo, hi]: [Vec2; 2]) -> VItem {
    let mut v = Rectangle::new(hi.x - lo.x, hi.y - lo.y).build();
    v.shift(lo.midpoint(hi).extend(0.0));
    v.placement = Some(Placement::Screen);
    v.stroke.width = 0.0;
    v
}

impl DrawList {
    /// Appends `inset`, a view by `camera` of a frame with its lights: what is behind the scene in it, the
    /// scene and its border. `lens` is that of the frame.
    pub(crate) fn append_inset(
        &mut self,
        inset: &VItem,
        camera: &Camera,
        lit: (&Frame, &Stage),
        lens: &Lens,
        view: &View,
    ) {
        let Some(corners) = corners(inset) else {
            return;
        };
        let place = corners.map(|p| p.as_dvec2());
        if inset.has_fill()
            && let Some(area) = pixels(place, view)
        {
            self.commands.push(Command::Clip(Some(area)));
            self.append_back(&inset.fill, &area, lens, view);
            self.commands.push(Command::NewLayer);
            self.append_inside(inset.fill.opacity, camera, place, &area, lit, view);
            self.commands.push(Command::Clip(None));
            self.commands.push(Command::NewLayer);
        }
        if inset.has_stroke() {
            let mut border = rectangle(corners);
            border.stroke = inset.stroke.clone();
            self.append_item(&border, lens, view);
        }
    }

    /// Fills `area`, to which the drawing is cut. It goes a bit out of it, so that no pixel
    /// at its edges is half filled.
    fn append_back(&mut self, fill: &Fill, area: &Area, lens: &Lens, view: &View) {
        let px = f64::from(view.px_size());
        let [lo, hi] = in_frame(area, view);
        let mut back = rectangle([(lo - px).as_vec2(), (hi + px).as_vec2()]);
        back.fill = fill.clone();
        self.append_item(&back, lens, view);
    }

    /// Appends what `camera` sees of the scene in the rectangle at `place`, of which `area`
    /// is in the image.
    fn append_inside(
        &mut self,
        opacity: f32,
        camera: &Camera,
        place: [DVec2; 2],
        area: &Area,
        (frame, stage): (&Frame, &Stage),
        view: &View,
    ) {
        let middle = (place[0] + place[1]) / 2.0;
        let [lo, hi] = in_frame(area, view).map(|p| p - middle);
        // farther than this from the middle of what a camera sees, paths are not exact
        let is_near = lo.abs().max(hi.abs()).max_element() <= NEAR;
        let whole = whole(camera, place[1].y - place[0].y);
        // it may make sense although `camera` does not
        let lens = Lens::new(camera).and_then(|_| Lens::new(&whole));
        let Some(lens) = lens.filter(|_| is_near) else {
            return;
        };
        let mut lens = lens.through(Window { middle, lo, hi });
        lens.lit = stage.write(&lens, &mut self.lights);
        let mut append = |items: &[VItem]| {
            self.append_items(items, &whole, lens, view, |list, item, lens| {
                if !is_fixed(item) {
                    list.append_item(item, lens, view);
                }
            });
        };
        if opacity >= 1.0 {
            return append(&frame.items);
        }
        let in_scene = frame.items.iter().filter(|v| !is_fixed(v));
        let faded = in_scene.map(|v| {
            let mut v = v.clone();
            v.fade(Fading::In(opacity));
            v
        });
        append(&faded.collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Area;
    use fernim_core::item::Pixels;
    use fernim_core::prelude::*;

    const HD: View = View {
        width: 1920,
        height: 1080,
    };

    fn build(f: impl FnOnce(&mut Scene)) -> DrawList {
        let mut sc = Scene::new(SceneConfig::default());
        f(&mut sc);
        DrawList::build(&sc.finish().frame_at(0.0).unwrap(), &HD)
    }

    fn square(at: Vec3) -> VItem {
        let square = Square::new(1.0).fill(RED, 1.0).stroke(RED, 0.0);
        square.move_to(at)
    }

    /// Something of each class, in two layers.
    fn scene(sc: &mut Scene) {
        sc.add(square(LEFT * 2.0));
        sc.add(Sphere::new(0.5).resolution(8, 4));
        sc.add(Dots::new([UP, DOWN]));
        let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
        sc.add(ImageItem::from_pixels(pixels).width(1.0));
        let mut over = square(RIGHT * 2.0);
        over.z_index = 1;
        sc.add(over);
    }

    #[test]
    fn the_same_list_without_views() {
        let list = build(scene);
        let is_clip = |c: &Command| matches!(c, Command::Clip(_));
        assert!(!list.commands.iter().any(is_clip));
        let layers = |list: &DrawList| {
            let new = list.commands.iter().filter(|c| **c == Command::NewLayer);
            new.count()
        };
        assert_eq!(layers(&list), 1);
        // nor does one that is not drawn change it
        let hidden = build(|sc| {
            scene(sc);
            let mut view = VItem::view(Camera::default(), 3.0, 3.0);
            view.scale_opacity(0.0);
            sc.add(view);
            sc.add(VItem::view(Camera::default(), 3.0, 0.0));
            let mut far = VItem::view(Camera::default(), 3.0, 3.0);
            far.root_mut().shift(RIGHT * 20.0);
            sc.add(far);
        });
        assert_eq!(hidden, list);
    }

    #[test]
    fn it_is_cut_to_its_pixels_and_back() {
        let list = build(|sc| {
            sc.add(square(ORIGIN));
            let mut view = VItem::view(Camera::default(), 2.0, 1.0);
            view.root_mut().stroke(WHITE, 2.0).shift(UP);
            sc.add(view);
        });
        let area = Area {
            x: 825,
            y: 338,
            width: 270,
            height: 135,
        };
        let (flat, new) = (Command::Flat, Command::NewLayer);
        let border = list.indices.len() as u32;
        assert_eq!(
            list.commands,
            [
                flat(0..6),
                Command::Clip(Some(area)),
                flat(6..12),
                new.clone(),
                flat(12..18),
                Command::Clip(None),
                new,
                flat(18..border),
            ]
        );
        assert!(!list.writes_depth);
        // the square is as large as in the scene, times 8, and in the middle of the view
        let inside = &list.vertices[8..12];
        let far = inside.iter().map(|v| (v.pos[0], v.pos[1] - 1.0));
        assert!(
            far.into_iter()
                .all(|(x, y)| (x.abs(), y.abs()) == (0.0625, 0.0625))
        );
    }

    #[test]
    fn what_does_not_touch_it_is_not_in_the_list() {
        let list = |at: [Vec3; 4], place: Vec3| {
            build(|sc| {
                let [flat, mesh, dots, image] = at.map(|at| at + UP * 100.0);
                sc.add(square(flat));
                let mut ball = Sphere::new(0.5).resolution(8, 4).build();
                ball.root_mut().shift(mesh);
                sc.add(ball);
                sc.add(Dots::new([dots]));
                let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
                sc.add(ImageItem::from_pixels(pixels).width(1.0).move_to(image));
                let mut cam = Camera::default();
                (cam.focus, cam.height) = (UP * 100.0, 4.0);
                let mut view = VItem::view(cam, 4.0, 4.0);
                view.root_mut().shift(place);
                sc.add(view);
            })
        };
        let sizes = |l: DrawList| {
            [
                l.vertices.len(),
                l.mesh_vertices.len(),
                l.dots.len(),
                l.image_vertices.len(),
            ]
        };
        let nothing = [4, 0, 0, 0];
        for by in [LEFT, RIGHT, UP, DOWN] {
            let [near, far] = [2.4, 2.6].map(|d| [by * d; 4]);
            let all = sizes(list(near.map(|p| p - by * 0.5), ORIGIN));
            assert!(
                all.iter().zip(nothing).all(|(n, back)| *n > back),
                "{all:?}"
            );
            // it is in the image, but not in the rectangle
            assert_eq!(sizes(list(far, ORIGIN)), nothing);
        }
        // nor is what would be out of the image
        assert_eq!(sizes(list([RIGHT * 1.2; 4], RIGHT * 7.0)), nothing);
        assert_ne!(sizes(list([LEFT * 1.2; 4], RIGHT * 7.0)), nothing);
    }

    #[test]
    fn the_camera_does_not_move() {
        let mut camera = Camera::default();
        (camera.height, camera.fov) = (3.0, 0.9);
        assert_eq!(whole(&camera, 8.0), camera);
        let small = whole(&camera, 2.0);
        assert_eq!((small.height, small.focus), (12.0, camera.focus));
        let distance = |c: &Camera| c.height / 2.0 / (c.fov / 2.0).tan();
        assert!((distance(&small) - distance(&camera)).abs() < 1e-5);
        camera.fov = 0.0;
        assert_eq!(whole(&camera, 2.0).fov, 0.0);
    }
}
