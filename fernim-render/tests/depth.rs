//! What is drawn over what, read from pixels.

mod common;

use common::{check_golden, scene};
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderOptions, Renderer};
use fernim_text::{AxesTextExt, Text};

fn render(gpu: &GpuContext, tl: &Timeline, t: f32) -> Image {
    let opts = RenderOptions::from(tl.config());
    let frame = tl.frame_at(t).unwrap();
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

/// The pixel where the point `p` of the scene is seen.
fn pixel(img: &Image, cam: &Camera, p: Vec3) -> [u8; 3] {
    let at = cam.project(p).expect("it is seen");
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

fn square(side: f32, color: Color, at: Vec3) -> VItem {
    let mut v = Square::new(side)
        .fill(color, 1.0)
        .stroke(color, 0.0)
        .build();
    v.root_mut().shift(at);
    v
}

#[test]
fn out_goes_in_front() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let first = sc.add(square(2.0, RED, ORIGIN));
        sc.add(square(2.0, BLUE, RIGHT * 0.5));
        let mut label = square(0.5, GREEN, IN * 3.0);
        label.z_index = 1;
        sc.add(label);
        sc.wait(1.0);
        sc.play(first.anim().shift(OUT));
    });
    let cam = Camera::default();
    let (before, after) = (render(gpu, &tl, 0.0), render(gpu, &tl, 2.0));
    let both = RIGHT * 0.7;
    assert_eq!(pixel(&before, &cam, both), bytes(BLUE));
    assert_eq!(pixel(&after, &cam, both), bytes(RED));
    // a higher `z_index` goes over what is nearer
    for img in [&before, &after] {
        assert_eq!(pixel(img, &cam, ORIGIN), bytes(GREEN));
        assert_eq!(pixel(img, &cam, RIGHT * 1.2), bytes(BLUE));
    }
}

#[test]
fn a_box_shows_its_near_faces() {
    let Some(gpu) = common::gpu() else { return };
    let colors = [RED, GREEN, BLUE, YELLOW, PURPLE, WHITE];
    let faces = [RIGHT, UP, OUT, LEFT, DOWN, IN];
    let tl = scene(|sc| {
        for (to, color) in faces.into_iter().zip(colors) {
            let mut face = square(3.0, color, ORIGIN);
            if to.x != 0.0 {
                face.root_mut().rotate_axis(PI / 2.0, UP, ORIGIN);
            } else if to.y != 0.0 {
                face.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
            }
            face.root_mut().shift(to * 1.5);
            sc.add(face);
        }
        let cam = sc.camera();
        sc.set(cam, |c| (c.phi, c.fov) = (70.0 * DEGREES, 40.0 * DEGREES));
        sc.play(cam.anim().orbit(TAU, 110.0 * DEGREES).duration(4.0));
    });
    let mut seen = [0; 6];
    for i in 0..=60 {
        let t = tl.duration() * i as f32 / 60.0;
        let cam = tl.frame_at(t).unwrap().camera;
        let img = render(gpu, &tl, t);
        let eye = cam.rotation() * OUT * (4.0 / (cam.fov / 2.0).tan());
        for (k, (to, color)) in faces.into_iter().zip(colors).enumerate() {
            // it is not too thin to have a whole pixel
            if to.dot(eye) - 1.5 > 2.0 {
                assert_eq!(pixel(&img, &cam, to * 1.5), bytes(color), "{to} at {t}");
                seen[k] += 1;
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 3), "{seen:?}");
}

/// Takes a family to the layer above.
fn raise(v: &mut VItem) {
    v.z_index = 1;
    v.children.iter_mut().for_each(raise);
}

#[test]
fn golden_depth() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        // what is nearer is added before
        let mut ball = Circle::new(0.7).fill(RED, 1.0).stroke(WHITE, 5.0).build();
        ball.root_mut().shift(Vec3::new(-2.0, -1.0, 1.2));
        sc.add(ball);
        let mut title = Text::new("over all").font_size(60.0).into_item();
        raise(title.root_mut());
        title.root_mut().shift(DOWN * 2.0);
        sc.add(title);
        let helix = (0..=120).map(|i| {
            let a = i as f32 * TAU / 30.0;
            Vec3::new(2.5 + 0.6 * a.cos(), -1.0 + 0.6 * a.sin(), 0.02 * i as f32)
        });
        sc.add(Polyline::new(helix).stroke(GREEN, 5.0));
        let mut wall = Rectangle::new(8.0, 2.0)
            .fill(PURPLE, 0.8)
            .stroke(WHITE, 4.0)
            .build();
        wall.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
        wall.root_mut().shift(Vec3::new(0.0, 0.5, 1.0));
        sc.add(wall);
        let axes = Axes::new()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(-3.0..=3.0, 1.0);
        let axes = sc.add(axes.grid().numbers());
        sc.add(axes.area(|x| 2.0 * x.sin(), -3.0..=3.0).fill(BLUE, 0.6));
        sc.add(axes.plot(|x| 2.0 * x.sin()).stroke(YELLOW, 5.0));
        let cam = sc.camera();
        let orbit = cam.anim().orbit(25.0 * DEGREES, 60.0 * DEGREES);
        sc.play(orbit.fov(40.0 * DEGREES));
    });
    check_golden("depth", &render(gpu, &tl, 1.0));
}
