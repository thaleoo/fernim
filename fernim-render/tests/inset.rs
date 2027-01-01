//! The scene seen again by another camera, inside of a rectangle on the screen.

mod common;

use common::{at, bytes, check_golden, look, off, render, scene};
use fernim_core::prelude::*;
use fernim_core::scene::Inset;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderOptions, Renderer};
use fernim_text::Text;

/// The size of the images.
const SIZE: [i32; 2] = [320, 180];
/// Frame units in a pixel.
const PX: f32 = 8.0 / 180.0;

/// A rectangle of pixels: how far its center is from that of the image, to the right and up,
/// and its sides, which are even.
#[derive(Clone, Copy)]
struct Area {
    middle: [i32; 2],
    sides: [i32; 2],
}

impl Area {
    /// Whether it has this pixel.
    fn has(&self, column: i32, row: i32) -> bool {
        let x = column - SIZE[0] / 2 - self.middle[0];
        let y = row - SIZE[1] / 2 + self.middle[1];
        let [w, h] = self.sides.map(|side| side / 2);
        (-w..w).contains(&x) && (-h..h).contains(&y)
    }

    /// The view that has it, over all the scene.
    fn view(&self, cam: Camera) -> VItem {
        let [w, h] = self.sides.map(|side| side as f32 * PX);
        let [x, y] = self.middle.map(|v| v as f32 * PX);
        let mut v = VItem::view(cam, w, h);
        v.root_mut()
            .fill(BACKGROUND, 1.0)
            .shift(Vec3::new(x, y, 0.0));
        raised(v)
    }
}

/// `v` in the last layer of [`everything`].
fn raised(mut v: VItem) -> VItem {
    v.z_index = 1;
    v.children = v.children.into_iter().map(raised).collect();
    v
}

const RIGHT_ABOVE: Area = Area {
    middle: [71, 33],
    sides: [140, 90],
};

const BACKGROUND: Color = Color(0.1, 0.12, 0.2, 1.0);

/// A scene over that background.
fn over(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        background: BACKGROUND,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

fn camera(focus: Vec3, height: f32, [theta, phi, fov]: [f32; 3]) -> Camera {
    let mut cam = Camera::default();
    (cam.focus, cam.height) = (focus, height);
    let [theta, phi, fov] = [theta, phi, fov].map(|v| v * DEGREES);
    (cam.theta, cam.phi, cam.fov) = (theta, phi, fov);
    cam
}

/// The camera that sees in a whole frame what `cam` does in `height` units of it, and more
/// around that.
fn whole(cam: Camera, height: f32) -> Camera {
    let times = 8.0 / height;
    let mut out = cam;
    out.height *= times;
    out.fov = 2.0 * ((cam.fov / 2.0).tan() * times).atan();
    out
}

fn square(side: f32, color: Color, at: Vec3) -> VItem {
    let square = Square::new(side).fill(color, 1.0).stroke(color, 0.0);
    square.move_to(at)
}

fn ball(radius: f32, color: Color, at: Vec3) -> VItem {
    let sphere = Sphere::new(radius).resolution(24, 12).fill(color, 1.0);
    let mut v = sphere.build();
    v.root_mut().shift(at);
    v
}

/// Curves, a text that faces the camera, opaque surfaces in two layers, an image and dots.
fn everything(sc: &mut Scene) {
    let across = Paint::gradient(LEFT * 3.0, RIGHT * 3.0, [RED, YELLOW, BLUE]);
    sc.add(
        Rectangle::new(6.0, 4.0)
            .fill(across, 0.6)
            .stroke(WHITE, 5.0),
    );
    let checks = (0..64_u8).flat_map(|i| [i * 4, 255 - (i % 8) * 30, 90, 255]);
    let pixels = Pixels::from_rgba(8, 8, checks.collect()).unwrap();
    let mut image = ImageItem::from_pixels(pixels).width(1.6).build();
    image.root_mut().shift(Vec3::new(-1.8, 0.8, 0.3));
    sc.add(image);
    sc.add(ball(0.8, GREEN, Vec3::new(1.4, 0.5, 0.2)));
    let ring = Circle::new(1.1).stroke(PURPLE, 7.0);
    sc.add(ring.move_to(Vec3::new(1.4, 0.5, 0.2)));
    let helix = (0..60).map(|i| {
        let a = i as f32 * 0.3;
        Vec3::new(a.cos() - 0.8, a.sin() - 0.6, 0.03 * i as f32)
    });
    sc.add(Dots::new(helix).radius(8.0).fill(WHITE, 0.9));
    let text = Text::new("close").font_size(40.0).into_item();
    sc.add(text.move_to(Vec3::new(0.2, 1.2, 0.8)).facing());
    sc.add(raised(ball(0.4, RED, Vec3::new(1.4, 0.3, -1.0))));
}

/// The cameras of a scene on the plane and of one in space.
fn cameras() -> [Camera; 3] {
    [
        camera(Vec3::new(0.7, 0.4, 0.0), 3.0, [0.0; 3]),
        camera(Vec3::new(0.7, 0.4, 0.2), 4.0, [30.0, 55.0, 50.0]),
        camera(Vec3::new(-0.5, 0.0, 0.2), 5.0, [-70.0, 70.0, 0.0]),
    ]
}

/// How many pixels differ in more than 2, and how much the worst one does, among those for
/// which `other` gives another one.
fn compare(img: &Image, other: impl Fn(i32, i32) -> Option<[u8; 3]>) -> (usize, u8) {
    let (mut count, mut worst) = (0, 0);
    for row in 0..SIZE[1] {
        for column in 0..SIZE[0] {
            let Some(want) = other(column, row) else {
                continue;
            };
            let off = off(at(img, column as usize, row as usize), want);
            count += usize::from(off > 2);
            worst = worst.max(off);
        }
    }
    (count, worst)
}

fn pixel(img: &Image, column: i32, row: i32) -> Option<[u8; 3]> {
    let inside = (0..SIZE[0]).contains(&column) && (0..SIZE[1]).contains(&row);
    inside.then(|| at(img, column as usize, row as usize))
}

/// Checks that inside of `area` there is what a whole image with the camera has there.
fn check_inside(img: &Image, area: Area, alone: &Image, what: &str) {
    let [x, y] = area.middle;
    let (count, worst) = compare(img, |column, row| {
        let is_in = area.has(column, row);
        is_in.then(|| pixel(alone, column - x, row + y))?
    });
    assert!(count <= 3, "{what}: {count} pixels differ, up to {worst}");
}

#[test]
fn inside_is_what_that_camera_sees() {
    let Some(gpu) = common::gpu() else { return };
    let area = RIGHT_ABOVE;
    let height = area.sides[1] as f32 * PX;
    for (i, cam) in cameras().into_iter().enumerate() {
        for outer in [(0.0, 0.0, 0.0), (-20.0, 60.0, 40.0)] {
            let tl = over(|sc| {
                everything(sc);
                sc.add(area.view(cam));
                look(sc, outer);
            });
            let alone = over(|sc| {
                everything(sc);
                let h = sc.camera();
                sc.set(h, |c| *c = whole(cam, height));
            });
            for msaa in [1, 4] {
                let [img, alone] = [&tl, &alone].map(|tl| {
                    let opts = RenderOptions {
                        msaa,
                        ..RenderOptions::from(tl.config())
                    };
                    let frame = tl.frame_at(0.0).unwrap();
                    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
                });
                let what = format!("camera {i} from {outer:?}, {msaa} samples");
                check_inside(&img, area, &alone, &what);
            }
        }
    }
}

#[test]
fn nothing_goes_out_of_it() {
    let Some(gpu) = common::gpu() else { return };
    for outer in [(0.0, 0.0, 0.0), (-20.0, 60.0, 40.0)] {
        let both = |view: Option<VItem>| {
            let tl = over(|sc| {
                everything(sc);
                look(sc, outer);
                sc.add_all_of(view);
            });
            render(gpu, &tl, 0.0)
        };
        let without = both(None);
        for cam in cameras() {
            let img = both(Some(RIGHT_ABOVE.view(cam)));
            let mut inside = 0;
            for row in 0..SIZE[1] {
                for column in 0..SIZE[0] {
                    if RIGHT_ABOVE.has(column, row) {
                        inside += 1;
                    } else {
                        let got = pixel(&img, column, row);
                        assert_eq!(got, pixel(&without, column, row), "{column}, {row}");
                    }
                }
            }
            assert_eq!(inside, 140 * 90);
        }
    }
}

/// To add what there may be or not.
trait AddAll {
    fn add_all_of(&mut self, items: impl IntoIterator<Item = VItem>);
}

impl AddAll for Scene {
    fn add_all_of(&mut self, items: impl IntoIterator<Item = VItem>) {
        for v in items {
            self.add(v);
        }
    }
}

/// With its rectangle over what it looks at, and as large, it is as if it were not there.
#[test]
fn over_what_it_looks_at_nothing_changes() {
    let Some(gpu) = common::gpu() else { return };
    let check = |outer: Camera, middle: Vec2, [w, h]: [f32; 2]| {
        let mut own = outer;
        own.height = outer.height * h / 8.0;
        own.focus = outer.unproject(middle);
        own.fov = 2.0 * ((outer.fov / 2.0).tan() * h / 8.0).atan();
        let mut view = VItem::view(own, w, h);
        view.root_mut()
            .fill(BACKGROUND, 1.0)
            .shift(middle.extend(0.0));
        let [with, without] = [Some(view), None].map(|view| {
            let tl = over(|sc| {
                everything(sc);
                let cam = sc.camera();
                sc.set(cam, |c| *c = outer);
                sc.add_all_of(view.map(raised));
            });
            render(gpu, &tl, 0.0)
        });
        let (count, worst) = compare(&with, |column, row| pixel(&without, column, row));
        assert!(
            count <= 3,
            "{middle}, {w} by {h}: {count} pixels, up to {worst}"
        );
    };
    let front = camera(Vec3::new(0.2, 0.1, 0.0), 6.0, [0.0; 3]);
    let tilted = camera(Vec3::new(0.2, 0.1, 0.0), 6.0, [25.0, 50.0, 0.0]);
    // not on whole pixels, partly out, and larger than the image to one side
    for outer in [front, tilted] {
        check(outer, Vec2::new(1.234, -0.777), [3.1, 2.3]);
        check(outer, Vec2::new(-6.3, 3.1), [4.03, 3.7]);
        check(outer, Vec2::new(5.0, 3.0), [27.0, 19.0]);
    }
    // with perspective, only in the middle do both look the same way
    let deep = camera(Vec3::new(0.2, 0.1, 0.0), 6.0, [25.0, 50.0, 45.0]);
    check(deep, Vec2::ZERO, [5.03, 3.7]);
    check(deep, Vec2::ZERO, [20.0, 11.0]);
}

/// When it starts to open there is nothing to see, if it has no border.
#[test]
fn an_inset_opens_from_what_is_seen() {
    let Some(gpu) = common::gpu() else { return };
    let turned = |fov| camera(Vec3::new(0.2, 0.1, 0.0), 6.0, [25.0, 50.0, fov]);
    let near = Vec3::new(1.4, 0.5, 0.2);
    let mut rolled = turned(0.0);
    rolled.roll = 0.4;
    for (cam, point) in [
        (Camera::default(), near),
        (camera(LEFT, 3.0, [0.0; 3]), Vec3::new(-1.8, 0.8, 0.3)),
        (turned(0.0), near),
        (rolled, near),
        // out of the image in part
        (turned(0.0), Vec3::new(5.2, 0.0, 0.0)),
        // with perspective, where the camera looks at
        (turned(45.0), Vec3::new(0.2, 0.1, 0.0)),
    ] {
        for height in [0.5, 2.0, 7.0] {
            let [with, without] = [true, false].map(|has_inset| {
                let tl = over(|sc| {
                    everything(sc);
                    let h = sc.camera();
                    sc.set(h, |c| *c = cam);
                    let lens = Inset(4.0, 3.0).to_edge(UR, 0.4).look_at(point, height);
                    let lens = lens.border(WHITE, 0.0).on(sc);
                    if has_inset {
                        sc.play(lens.open());
                    }
                });
                render(gpu, &tl, 0.0)
            });
            let (count, worst) = compare(&with, |column, row| pixel(&without, column, row));
            assert!(count <= 3, "{cam:?}, {height}: {count}, up to {worst}");
        }
    }
}

#[test]
fn strokes_keep_their_width() {
    let Some(gpu) = common::gpu() else { return };
    let area = Area {
        middle: [80, 0],
        sides: [100, 100],
    };
    for height in [0.02, 0.5, 4.0, 40.0] {
        let tl = scene(|sc| {
            sc.add(Line::new(LEFT * 3.0 + DOWN * 3.0, LEFT * 3.0 + UP * 3.0).stroke(WHITE, 60.0));
            let mut view = area.view(camera(LEFT * 3.0, height, [0.0; 3]));
            view.root_mut().fill(BLACK, 1.0);
            sc.add(view);
        });
        let img = render(gpu, &tl, 0.0);
        let lit = |columns: std::ops::Range<i32>| -> f32 {
            let of = |c| f32::from(pixel(&img, c, 90).unwrap()[0]) / 255.0;
            columns.map(of).filter(|v| *v > 0.5).count() as f32
        };
        // ten pixels, outside and inside
        assert!((lit(60..130) - 10.0).abs() <= 1.0, "{}", lit(60..130));
        assert!((lit(190..290) - 10.0).abs() <= 1.0, "{height}");
    }
}

#[test]
fn depth_is_its_own() {
    let Some(gpu) = common::gpu() else { return };
    // what is seen outside, where the rectangle is, and what is seen inside
    let (here, there) = (Vec3::new(3.0, 0.0, 0.0), Vec3::new(-20.0, 0.0, 0.0));
    let area = Area {
        middle: [68, 0],
        sides: [60, 60],
    };
    let cam = camera(there, 3.0, [0.0, 0.0, 30.0]);
    let middle = |things: Vec<VItem>, last: Option<VItem>| {
        let tl = scene(|sc| {
            sc.add_all_of(things);
            sc.add(area.view(cam));
            sc.add_all_of(last);
        });
        at(&render(gpu, &tl, 0.0), 160 + 68, 90)
    };
    let flat = |color, at| square(8.0, color, at);
    let is = |got: [u8; 3], channel: usize| {
        let most = got.iter().max().unwrap();
        got[channel] == *most && *most > 100
    };
    let (red, blue) = (Color(1.0, 0.0, 0.0, 1.0), Color(0.0, 0.0, 1.0, 1.0));
    let over_it = |mut v: VItem| {
        v.z_index = 2;
        v
    };
    // a ball outside, much nearer than anything inside
    let near = ball(2.0, red, here + OUT * 50.0);
    let got = middle(vec![near.clone(), flat(blue, there + IN * 5.0)], None);
    assert_eq!(got, bytes(blue));
    let got = middle(vec![near, ball(1.0, blue, there + IN * 5.0)], None);
    assert!(is(got, 2), "{got:?}");
    // a ball inside, nearer than what is drawn outside later
    let near = ball(1.0, blue, there + OUT * 0.5);
    let got = middle(vec![near.clone(), ball(2.0, red, here + IN * 50.0)], None);
    assert!(is(got, 2), "{got:?}");
    let far = here + IN * 50.0;
    for far in [ball(2.0, red, far), flat(red, far)].map(over_it) {
        // in a higher layer it is over the rectangle
        let got = middle(vec![near.clone()], Some(far));
        assert!(is(got, 0), "{got:?}");
    }
}

/// The image of a scene with a view, and what `add` puts in it before that and after.
fn with(gpu: &GpuContext, cam: Camera, before: Option<VItem>, after: Option<VItem>) -> Image {
    let tl = over(|sc| {
        everything(sc);
        sc.add_all_of(before);
        sc.add(RIGHT_ABOVE.view(cam));
        sc.add_all_of(after);
    });
    render(gpu, &tl, 0.0)
}

/// Where the middle of [`RIGHT_ABOVE`] is in the frame.
fn middle() -> Vec3 {
    let [x, y] = RIGHT_ABOVE.middle.map(|v| v as f32 * PX);
    Vec3::new(x, y, 0.0)
}

#[test]
fn what_is_fixed_is_not_inside() {
    let Some(gpu) = common::gpu() else { return };
    let cam = camera(DOWN * 3.2, 1.6, [0.0; 3]);
    let title = || raised(square(1.0, RED, DOWN * 3.0));
    let has_red = |img: &Image| {
        let (count, _) = compare(img, |column, row| {
            RIGHT_ABOVE.has(column, row).then_some(bytes(BACKGROUND))
        });
        count > 0
    };
    assert!(has_red(&with(gpu, cam, Some(title()), None)));
    let img = with(gpu, cam, Some(title().fixed()), None);
    assert!(!has_red(&img));
    assert_eq!(pixel(&img, 160, 90 + 67), Some(bytes(RED)));
}

#[test]
fn what_is_fixed_later_goes_over_it() {
    let Some(gpu) = common::gpu() else { return };
    let cam = camera(RIGHT * 50.0, 2.0, [0.0; 3]);
    let label = raised(square(1.0, RED, middle())).fixed();
    let there = |img: &Image| pixel(img, 160 + 71, 90 - 33).unwrap();
    let img = with(gpu, cam, None, Some(label.clone()));
    assert_eq!(there(&img), bytes(RED));
    let img = with(gpu, cam, Some(label), None);
    assert!(off(there(&img), bytes(BACKGROUND)) <= 1);
    // what is in the scene is under it, whenever it was added
    let near = raised(square(3.0, RED, middle() + OUT * 5.0));
    let img = with(gpu, cam, None, Some(near));
    assert!(off(there(&img), bytes(BACKGROUND)) <= 1);
}

#[test]
fn a_view_is_not_inside_a_view() {
    let Some(gpu) = common::gpu() else { return };
    // it looks at where the other one is
    let cam = camera(LEFT * 4.0, 8.0, [0.0; 3]);
    let mut other = VItem::view(cam, 3.0, 3.0);
    other.root_mut().fill(RED, 1.0).shift(LEFT * 4.0);
    let img = with(gpu, cam, Some(other), None);
    let alone = with(gpu, cam, None, None);
    let (count, _) = compare(&img, |column, row| {
        let is_in = RIGHT_ABOVE.has(column, row);
        is_in.then(|| pixel(&alone, column, row))?
    });
    assert_eq!(count, 0);
}

#[test]
fn two_views() {
    let Some(gpu) = common::gpu() else { return };
    let left = Area {
        middle: [-90, -31],
        sides: [120, 100],
    };
    let [first, second, _] = cameras();
    let tl = over(|sc| {
        everything(sc);
        sc.add(RIGHT_ABOVE.view(first));
        sc.add(left.view(second));
        // over a part of the first one
        let mut small = VItem::view(camera(RIGHT * 50.0, 1.0, [0.0; 3]), 1.0, 1.0);
        small.root_mut().fill(RED, 1.0).shift(middle());
        sc.add(raised(small));
    });
    let img = render(gpu, &tl, 0.0);
    let alone = |area: Area, cam: Camera| {
        let tl = over(|sc| {
            everything(sc);
            let h = sc.camera();
            sc.set(h, |c| *c = whole(cam, area.sides[1] as f32 * PX));
        });
        render(gpu, &tl, 0.0)
    };
    check_inside(&img, left, &alone(left, second), "the second one");
    let first = alone(RIGHT_ABOVE, first);
    let (count, _) = compare(&img, |column, row| {
        let is_in = RIGHT_ABOVE.has(column, row);
        let [x, y] = RIGHT_ABOVE.middle;
        is_in.then(|| pixel(&first, column - x, row + y))?
    });
    // that of the small one, or less if it was red
    assert!((300..=24 * 24).contains(&count), "{count}");
    assert_eq!(pixel(&img, 160 + 71, 90 - 33), Some(bytes(RED)));
}

#[test]
fn half_opaque() {
    let Some(gpu) = common::gpu() else { return };
    let blue = Color(0.0, 0.0, 1.0, 1.0);
    let tl = scene(|sc| {
        sc.add(square(20.0, blue, ORIGIN));
        sc.add(square(1.0, WHITE, UP * 30.0));
        sc.add(ball(1.0, WHITE, UP * 40.0));
        let mut view = VItem::view(camera(UP * 30.0, 4.0, [0.0; 3]), 4.0, 4.0);
        view.root_mut().fill(BLACK, 1.0).scale_opacity(0.5);
        sc.add(view);
        let mut view = VItem::view(camera(UP * 40.0, 4.0, [0.0; 3]), 3.0, 3.0);
        view.root_mut().fill(BLACK, 0.5).shift(RIGHT * 5.0);
        sc.add(view);
    });
    let img = render(gpu, &tl, 0.0);
    // half of a half in linear light, and half of white over it
    let (quarter, half) = (137, 188);
    let near = |got: Option<[u8; 3]>, want: [u8; 3]| {
        let got = got.unwrap();
        assert!(off(got, want) <= 1, "{got:?}, not {want:?}");
    };
    near(pixel(&img, 160 - 100, 90), [0, 0, 255]);
    near(pixel(&img, 160 + 30, 90 + 30), [0, 0, half]);
    near(pixel(&img, 160, 90), [half, half, 225]);
    // through the ball its other side is seen too: more than half
    let [r, _, b] = pixel(&img, 160 + 112, 90).unwrap();
    assert!(r > quarter && r < 255 && b > r, "{r}, {b}");
}

/// Checks that `view` draws nothing.
fn same_as_without(gpu: &GpuContext, view: VItem) {
    let [img, without] = [Some(view), None].map(|view| {
        let tl = over(|sc| {
            everything(sc);
            sc.add_all_of(view);
        });
        render(gpu, &tl, 0.0)
    });
    assert!(img == without);
}

#[test]
fn partly_out_of_the_image() {
    let Some(gpu) = common::gpu() else { return };
    let cam = cameras()[1];
    for middle in [[150, 80], [-161, -10], [10, -95]] {
        let area = Area {
            middle,
            sides: [100, 80],
        };
        let tl = over(|sc| {
            everything(sc);
            sc.add(area.view(cam));
        });
        let alone = over(|sc| {
            everything(sc);
            let h = sc.camera();
            sc.set(h, |c| *c = whole(cam, 80.0 * PX));
        });
        let [img, alone] = [&tl, &alone].map(|tl| render(gpu, tl, 0.0));
        check_inside(&img, area, &alone, &format!("{middle:?}"));
    }
}

#[test]
fn out_of_the_image() {
    let Some(gpu) = common::gpu() else { return };
    let far = [RIGHT * 9.0, LEFT * 9.0, UP * 6.0, DOWN * 6.0];
    for by in far.into_iter().chain([RIGHT * 1e9, UP * 1e38, DL * 1e20]) {
        let mut view = VItem::view(Camera::default(), 3.0, 3.0);
        view.root_mut().shift(by);
        same_as_without(gpu, view);
    }
}

#[test]
fn of_no_size() {
    let Some(gpu) = common::gpu() else { return };
    for (w, h) in [(0.0, 0.0), (3.0, 0.0), (0.0, 3.0), (1e-30, 1e-30)] {
        same_as_without(gpu, VItem::view(Camera::default(), w, h));
    }
    // less than a pixel, wherever it is
    for i in 0..20 {
        let mut view = VItem::view(cameras()[1], 1e-6, 1e-6);
        view.root_mut().shift(UR * i as f32 * PX / 20.0);
        view.root_mut().stroke(WHITE, 3.0);
        let tl = over(|sc| {
            everything(sc);
            sc.add(view);
        });
        render(gpu, &tl, 0.0);
    }
}

#[test]
fn larger_than_the_image() {
    let Some(gpu) = common::gpu() else { return };
    // with the same scale as the scene, so it has the same picture
    for (w, h, middle) in [
        (40.0, 30.0, ORIGIN),
        (40.0, 9.0, RIGHT * 12.0),
        (15.0, 60.0, DOWN * 25.0),
        (900.0, 900.0, UL * 440.0),
    ] {
        let mut view = VItem::view(camera(middle, h, [0.0; 3]), w, h);
        view.root_mut().fill(BACKGROUND, 1.0).shift(middle);
        let [img, without] = [Some(view), None].map(|view| {
            let tl = over(|sc| {
                everything(sc);
                sc.add_all_of(view.map(raised));
            });
            render(gpu, &tl, 0.0)
        });
        let (count, worst) = compare(&img, |column, row| pixel(&without, column, row));
        assert!(count <= 3, "{w} by {h}: {count}, up to {worst}");
    }
    // these only have to be drawn without an error
    for (size, by) in [
        (1e6, ORIGIN),
        (1e12, RIGHT * 4e11),
        (1e30, UP * 4e29),
        (f32::MAX, ORIGIN),
    ] {
        for cam in cameras() {
            let mut view = VItem::view(cam, size, size);
            view.root_mut().stroke(WHITE, 3.0).shift(by);
            let tl = over(|sc| {
                everything(sc);
                sc.add(view);
            });
            render(gpu, &tl, 0.0);
        }
    }
}

/// The depth of a wide and tilted stroke is that of a whole image, also in a view that goes
/// farther to one side than the image does.
#[test]
fn strokes_over_a_surface_in_a_large_view() {
    let Some(gpu) = common::gpu() else { return };
    let cam = camera(Vec3::new(0.3, 0.2, 0.0), 14.0, [0.0, 0.0, 117.0]);
    for tilt in [80.0_f32, 84.0].map(|v| v * DEGREES) {
        // a ring through the middle of some balls, whose near side is next to the camera
        let add = |sc: &mut Scene| {
            for i in 0..12 {
                let (y, x) = (i as f32 * TAU / 12.0).sin_cos();
                let at = Vec3::new(x, y * tilt.cos(), y * tilt.sin()) * 2.5;
                sc.add(ball(0.35, BLUE, at));
            }
            let mut ring = Circle::new(2.5).stroke(YELLOW, 30.0).build();
            ring.root_mut().rotate_axis(tilt, RIGHT, ORIGIN);
            sc.add(ring);
        };
        for (middle, sides) in [([110, 40], [700, 420]), ([-130, -60], [900, 500])] {
            let area = Area { middle, sides };
            let tl = over(|sc| {
                add(sc);
                sc.add(area.view(cam));
            });
            let alone = over(|sc| {
                add(sc);
                let h = sc.camera();
                sc.set(h, |c| *c = whole(cam, sides[1] as f32 * PX));
            });
            let [img, alone] = [&tl, &alone].map(|tl| render(gpu, tl, 0.0));
            check_inside(&img, area, &alone, &format!("{tilt}, {middle:?}"));
        }
    }
}

/// It has no turned sides: the box of its corners is what is seen.
#[test]
fn turned() {
    let Some(gpu) = common::gpu() else { return };
    let cam = cameras()[1];
    let mut view = VItem::view(cam, 3.0, 2.0);
    view.root_mut()
        .stroke(YELLOW, 6.0)
        .rotate_about(0.5, ORIGIN);
    let (w, h) = (view.width(), view.height());
    let mut straight = VItem::view(cam, w, h);
    straight.root_mut().stroke(YELLOW, 6.0);
    let [turned, straight] = [view, straight].map(|view| {
        let tl = over(|sc| {
            everything(sc);
            sc.add(view);
        });
        render(gpu, &tl, 0.0)
    });
    let (count, worst) = compare(&turned, |column, row| pixel(&straight, column, row));
    assert!(count <= 3, "{count}, up to {worst}");
}

/// Only its background and its border.
#[test]
fn a_camera_that_makes_no_sense() {
    let Some(gpu) = common::gpu() else { return };
    let set = |f: fn(&mut Camera)| {
        let mut cam = Camera::default();
        f(&mut cam);
        cam
    };
    let bad = [
        set(|c| c.height = 0.0),
        set(|c| c.height = -3.0),
        set(|c| c.height = f32::NAN),
        set(|c| c.height = f32::INFINITY),
        set(|c| c.focus.y = f32::NAN),
        set(|c| c.phi = f32::INFINITY),
        set(|c| c.fov = 4.0),
        set(|c| c.fov = -0.5),
    ];
    let area = RIGHT_ABOVE;
    let [w, h] = area.sides.map(|side| side as f32 * PX);
    let image = |v: VItem| {
        let tl = over(|sc| {
            everything(sc);
            sc.add(v);
        });
        render(gpu, &tl, 0.0)
    };
    let plain = Rectangle::new(w, h).fill(BLUE, 1.0).stroke(YELLOW, 9.0);
    let plain = image(raised(plain.move_to(middle())).fixed());
    for cam in bad {
        let mut view = area.view(cam);
        view.root_mut().fill(BLUE, 1.0).stroke(YELLOW, 9.0);
        let img = image(view);
        let (count, worst) = compare(&img, |column, row| pixel(&plain, column, row));
        assert!(count == 0, "{cam:?}: {count}, up to {worst}");
    }
}

#[test]
fn not_finite() {
    let Some(gpu) = common::gpu() else { return };
    let changes: [fn(&mut VItem); 9] = [
        |v| v.points[2].x = f32::NAN,
        |v| v.points[0].y = f32::INFINITY,
        |v| v.fill.opacity = f32::NAN,
        |v| v.fill.opacity = f32::INFINITY,
        |v| v.fill.paint = Color(0.0, f32::NAN, 0.0, 1.0).into(),
        |v| v.stroke = Stroke::new(WHITE, f32::INFINITY),
        |v| v.stroke = Stroke::new(Color(0.0, 0.0, f32::NAN, 1.0), 3.0),
        // these are not a rectangle on the screen
        |v| v.points.truncate(3),
        |v| v.placement = Some(Placement::World),
    ];
    for change in changes {
        let mut view = VItem::view(Camera::default(), 5.0, 4.0);
        view.root_mut().fill(RED, 1.0);
        change(&mut view);
        same_as_without(gpu, view);
    }
    // and what is not finite inside draws no more there than outside
    let tl = over(|sc| {
        everything(sc);
        let mut bad = square(1.0, RED, RIGHT);
        bad.points[3].x = f32::NAN;
        sc.add(bad);
        sc.add(Dots::new([Vec3::NAN, RIGHT * f32::MAX]).radius(9.0));
        sc.add(ball(f32::MAX, RED, ORIGIN));
        for cam in cameras() {
            sc.add(RIGHT_ABOVE.view(cam));
        }
    });
    render(gpu, &tl, 0.0);
}

#[test]
fn golden_inset() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        everything(sc);
        let view = |cam, w: f32, h: f32, at: Vec3| {
            let mut v = VItem::view(cam, w, h);
            v.root_mut().fill(Color(0.05, 0.05, 0.1, 1.0), 1.0);
            v.root_mut().stroke(YELLOW, 9.0).shift(at);
            raised(v)
        };
        let near = camera(Vec3::new(0.9, 0.9, 0.3), 2.0, [10.0, 40.0, 40.0]);
        sc.add(view(near, 4.6, 3.4, Vec3::new(4.4, 1.9, 0.0)));
        let above = camera(ORIGIN, 6.0, [0.0; 3]);
        let mut faint = view(above, 3.0, 2.2, Vec3::new(-5.2, -2.5, 0.0));
        faint.scale_opacity(0.6);
        sc.add(faint);
        let title = Text::new("fixed").font_size(30.0).into_item();
        let title = title.move_to(Vec3::new(5.9, 3.1, 0.0)).fixed();
        sc.add(raised(title.root().clone()));
        look(sc, (10.0, 40.0, 40.0));
    });
    check_golden("inset", &render(gpu, &tl, 0.0));
}
