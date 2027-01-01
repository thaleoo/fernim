//! Items fixed on the screen, and items that face the camera, read from pixels.

mod common;

use common::{check_golden, scene};
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderOptions, Renderer};
use fernim_text::Text;

fn render(gpu: &GpuContext, tl: &Timeline, t: f32) -> Image {
    let opts = RenderOptions::from(tl.config());
    let frame = tl.frame_at(t).unwrap();
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

/// Turned, zoomed and in perspective.
fn aim(cam: &mut Camera) {
    cam.focus = Vec3::new(0.5, -0.3, 0.2);
    (cam.theta, cam.phi, cam.roll) = (0.6, 1.0, 0.3);
    (cam.height, cam.fov) = (5.0, 40.0 * DEGREES);
}

/// The pixel at a place of the frame.
fn pixel(img: &Image, at: Vec2) -> [u8; 3] {
    let px = 8.0 / img.height as f32;
    let column = (img.width as f32 / 2.0 + at.x / px).floor() as usize;
    let row = (img.height as f32 / 2.0 - at.y / px).floor() as usize;
    let i = (row * img.width as usize + column) * 4;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

fn bytes(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.to_array().map(|v| (v * 255.0).round() as u8);
    [r, g, b]
}

/// The box, in frame units, of the pixels that are not the background.
fn ink(img: &Image) -> (Vec2, Vec2) {
    let px = 8.0 / img.height as f32;
    let back = &img.rgba[..3];
    let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for (i, p) in img.rgba.chunks_exact(4).enumerate() {
        if p[..3].iter().zip(back).any(|(a, b)| a.abs_diff(*b) > 30) {
            let (x, y) = (i as u32 % img.width, i as u32 / img.width);
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * px;
            let at = Vec2::new(at.x - img.width as f32 / 2.0 * px, 4.0 - at.y);
            (lo, hi) = (lo.min(at - px / 2.0), hi.max(at + px / 2.0));
        }
    }
    (lo, hi)
}

fn square(side: f32, color: Color, at: Vec3) -> VItem {
    let mut v = Square::new(side)
        .fill(color, 1.0)
        .stroke(color, 0.0)
        .build();
    v.root_mut().shift(at);
    v
}

/// A text with several letters whose center is at `at`.
fn text(source: &str, at: Vec3) -> Text {
    let mut t = Text::new(source).font_size(80.0);
    t.root_mut().move_to(at);
    t
}

#[test]
fn a_fixed_title_does_not_move() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(text("A title", UP * 2.0).backdrop(RED, 6.0).fixed());
        let cam = sc.camera();
        sc.play(cam.anim().orbit(PI, 1.2).zoom(3.0).fov(50.0 * DEGREES));
        sc.play(cam.anim().roll(1.0).move_to(Vec3::new(3.0, -2.0, 8.0)));
    });
    let start = render(gpu, &tl, 0.0);
    let (lo, hi) = ink(&start);
    assert!(hi.x - lo.x > 2.0 && ((lo + hi) / 2.0 - Vec2::Y * 2.0).length() < 0.1);
    for i in 1..=8 {
        assert_eq!(render(gpu, &tl, i as f32 / 4.0), start, "{i}");
    }
}

#[test]
fn a_facing_label_stays_upright() {
    let Some(gpu) = common::gpu() else { return };
    let at = Vec3::new(1.0, 0.8, -0.6);
    let label = || text("Hamlet", at);
    let from_front = scene(|sc| {
        sc.add(label());
    });
    let (lo, hi) = ink(&render(gpu, &from_front, 0.0));
    let (size, middle) = (hi - lo, (lo + hi) / 2.0 - at.truncate());
    let tl = scene(|sc| {
        let label = sc.add(label().facing());
        sc.play(label.anim().shift(IN));
        let cam = sc.camera();
        sc.set(cam, aim);
        sc.play(cam.anim().orbit(2.0, -0.4));
        sc.play(cam.anim().zoom(0.4).roll(-1.0).orbit(1.5, 0.3));
        sc.play(cam.anim().fov(0.0));
    });
    let px = 8.0 / 180.0;
    for i in 0..=12 {
        let t = 1.0 + i as f32 / 4.0;
        let cam = tl.frame_at(t).unwrap().camera;
        let (lo, hi) = ink(&render(gpu, &tl, t));
        let point = cam.project(at + IN).unwrap().truncate();
        let off = (lo + hi) / 2.0 - middle - point;
        assert!(off.abs().max_element() < 1.1 * px, "{t}: {off}");
        let change = (hi - lo - size).abs().max_element();
        assert!(change < 1.6 * px, "{t}: {change}");
    }
}

/// A picture with something of everything, with every item placed by `place`.
fn picture(sc: &mut Scene, place: impl Fn(VItem) -> VItem) {
    let red = Paint::gradient(LEFT, RIGHT, [RED, YELLOW]);
    let mut tile = Square::new(2.0).fill(red, 0.8).stroke(WHITE, 5.0).build();
    tile.root_mut()
        .rotate_axis(0.7, UR.normalize(), ORIGIN)
        .shift(LEFT * 2.0);
    let mut row = vgroup![tile, Circle::new(0.8).fill(BLUE, 1.0)];
    row.add(text("seven words", DOWN * 2.0).backdrop(BLACK, 8.0).into());
    row.children[1].root_mut().shift(RIGHT + OUT);
    sc.add(place(row));
}

#[test]
fn with_the_default_camera_all_look_the_same() {
    let Some(gpu) = common::gpu() else { return };
    let image = |place: fn(VItem) -> VItem, with_camera: bool| {
        let tl = scene(|sc| {
            if with_camera {
                sc.camera();
            }
            picture(sc, place);
        });
        render(gpu, &tl, 0.0)
    };
    let world = image(|v| v, false);
    for place in [|v| v, |v: VItem| v.fixed(), |v: VItem| v.facing()] {
        for with_camera in [false, true] {
            assert_eq!(image(place, with_camera), world);
        }
    }
}

#[test]
fn a_screen_item_goes_over_its_layer() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let cam = sc.camera();
        sc.set(cam, aim);
        // the first that is added, and the farthest
        sc.add(square(2.0, RED, IN * 50.0).fixed());
        sc.add(square(1.0, GREEN, IN * 90.0).fixed());
        sc.add(square(9.0, BLUE, cam_side()));
        sc.add(square(3.0, WHITE, cam_side()).facing());
        let mut over = square(0.4, YELLOW, ORIGIN);
        over.z_index = 1;
        sc.add(over.facing());
    });
    let img = render(gpu, &tl, 0.0);
    let yellow = tl.frame_at(0.0).unwrap().camera.project(ORIGIN).unwrap();
    assert_eq!(pixel(&img, yellow.truncate()), bytes(YELLOW));
    assert_eq!(pixel(&img, Vec2::new(0.4, 0.4)), bytes(GREEN));
    assert_eq!(pixel(&img, Vec2::new(-0.9, 0.9)), bytes(RED));
    assert_ne!(pixel(&img, Vec2::new(1.1, 0.0)), bytes(RED));
}

/// A little towards the camera of [`aim`].
fn cam_side() -> Vec3 {
    let mut cam = Camera::default();
    aim(&mut cam);
    cam.focus + cam.rotation() * OUT
}

#[test]
fn a_label_behind_a_wall_is_hidden() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let mut wall = square(3.0, BLUE, ORIGIN);
        wall.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
        // it is added last, but behind
        sc.add(square(0.8, RED, UP * 1.5).facing());
        sc.add(wall);
        sc.add(square(0.4, GREEN, DOWN * 1.5).facing());
        let cam = sc.camera();
        sc.set(cam, |c| (c.phi, c.fov) = (80.0 * DEGREES, 30.0 * DEGREES));
        sc.play(cam.anim().orbit_by(PI, 0.0).rate(linear));
    });
    let see = |t: f32, p: Vec3| {
        let cam = tl.frame_at(t).unwrap().camera;
        pixel(&render(gpu, &tl, t), cam.project(p).unwrap().truncate())
    };
    assert_eq!(see(0.0, UP * 1.5), bytes(BLUE));
    assert_eq!(see(0.0, DOWN * 1.5), bytes(GREEN));
    assert_eq!(see(1.0, UP * 1.5), bytes(RED));
    assert_eq!(see(1.0, DOWN * 1.5), bytes(BLUE));
    // from the side both are next to the wall
    assert_eq!(see(0.5, UP * 1.5), bytes(RED));
    assert_eq!(see(0.5, DOWN * 1.5), bytes(GREEN));
}

#[test]
fn what_cannot_be_placed_draws_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let image = |bad: Option<VItem>| {
        let tl = scene(|sc| {
            let cam = sc.camera();
            sc.set(cam, |c| c.fov = 40.0 * DEGREES);
            sc.add(square(1.0, RED, LEFT));
            if let Some(bad) = bad {
                sc.add(bad);
            }
            sc.add(square(1.0, GREEN, RIGHT));
        });
        render(gpu, &tl, 0.0)
    };
    let alone = image(None);
    // the pivot is behind the camera, although a part of it is not
    let mut long = vgroup![square(1.0, BLUE, ORIGIN)];
    long.add(square(1.0, BLUE, OUT * 200.0));
    assert_eq!(image(Some(long.facing())), alone);
    let mut lost = square(1.0, BLUE, ORIGIN).facing();
    lost.pivot = Some(Vec3::NAN);
    assert_eq!(image(Some(lost)), alone);
    let bad = square(1.0, BLUE, RIGHT * f32::INFINITY);
    assert_eq!(image(Some(bad.fixed())), alone);
}

#[test]
fn golden_placement() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let axes = Axes::new()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(-3.0..=3.0, 1.0);
        let axes = sc.add(axes.grid());
        sc.add(axes.plot(|x| 2.0 * x.sin()).stroke(YELLOW, 5.0));
        let label = |s: &str| Text::new(s).font_size(70.0).backdrop(BLACK, 8.0);
        sc.add(label("lowest").facing().pin(axes.at(-PI / 2.0, -2.0)));
        sc.add(label("zero").facing().pin(axes.at(-PI, 0.0)));
        // the same without facing
        sc.add(label("flat").pin(axes.at(-1.5, 2.0)));
        // it hides a part of the label behind it
        let mut wall = Rectangle::new(2.5, 2.0)
            .fill(PURPLE, 0.8)
            .stroke(WHITE, 4.0)
            .build();
        wall.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
        wall.root_mut().shift(Vec3::new(3.2, -1.6, 1.0));
        sc.add(wall);
        let mut behind = label("behind");
        behind.root_mut().shift(Vec3::new(3.0, 0.6, 0.9));
        sc.add(behind.facing());
        let mut title = Text::new("fixed title").font_size(70.0);
        title.root_mut().to_edge(UP, 0.4);
        sc.add(title.fixed());
        let mut bar = square(1.2, GREEN, ORIGIN);
        bar.root_mut().to_edge(DL, 0.4);
        sc.add(bar.fixed());
        let cam = sc.camera();
        let orbit = cam.anim().orbit(25.0 * DEGREES, 60.0 * DEGREES);
        sc.play(orbit.fov(40.0 * DEGREES));
    });
    check_golden("placement", &render(gpu, &tl, 1.0));
}
