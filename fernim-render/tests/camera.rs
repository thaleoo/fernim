//! What is seen through the camera of a scene, read from pixels.

mod common;

use common::check_golden;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderOptions, Renderer, srgb_to_linear};
use fernim_text::Text;

/// Records a scene of `width` by `height` pixels over black.
fn scene(width: u32, height: u32, f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        width,
        height,
        background: BLACK,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

fn render(gpu: &GpuContext, tl: &Timeline, t: f32) -> Image {
    let opts = RenderOptions::from(tl.config());
    let frame = tl.frame_at(t).unwrap();
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

/// The red of the pixel that has the point `(x, y)` of the frame inside.
fn ink(img: &Image, x: f32, y: f32) -> u8 {
    let px = 8.0 / img.height as f32;
    let column = (img.width as f32 / 2.0 + x / px).floor() as u32;
    let row = (img.height as f32 / 2.0 - y / px).floor() as u32;
    img.rgba[((row * img.width + column) * 4) as usize]
}

fn square(side: f32, at: Vec3) -> VItem {
    let mut v = Square::new(side)
        .fill(WHITE, 1.0)
        .stroke(WHITE, 0.0)
        .build();
    v.root_mut().shift(at);
    v
}

/// Whether the pixels inside of a white square are white, and those around it not.
#[track_caller]
fn assert_square(img: &Image, side: f32, x: f32, y: f32) {
    let (inside, outside) = (side / 2.0 - 0.1, side / 2.0 + 0.1);
    for (dx, dy) in [(1.0, 0.3), (-1.0, 0.3), (0.3, 1.0), (0.3, -1.0)] {
        assert_eq!(ink(img, x + dx * inside, y + dy * inside), 255);
        assert_eq!(ink(img, x + dx * outside, y + dy * outside), 0);
    }
}

#[test]
fn pan_and_zoom_move_pixels() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(320, 180, |sc| {
        sc.add(square(1.0, RIGHT * 2.0));
        let cam = sc.camera();
        sc.wait(1.0);
        sc.play(cam.anim().shift(RIGHT + UP * 0.5));
        sc.play(cam.anim().zoom(2.0));
        sc.play(cam.anim().reset());
    });
    let start = render(gpu, &tl, 0.0);
    assert_square(&start, 1.0, 2.0, 0.0);
    assert_square(&render(gpu, &tl, 2.0), 1.0, 1.0, -0.5);
    assert_square(&render(gpu, &tl, 3.0), 2.0, 2.0, -1.0);
    assert_eq!(render(gpu, &tl, 4.0), start);
}

#[test]
fn a_gradient_goes_with_its_item() {
    let Some(gpu) = common::gpu() else { return };
    let draw = |zoom: f32| {
        let tl = scene(320, 180, |sc| {
            let paint = Paint::gradient(LEFT / zoom, RIGHT / zoom, [BLACK, WHITE]);
            let mut v = Square::new(2.0 / zoom).fill(paint, 1.0).build();
            v.stroke.width = 0.0;
            sc.add(v.shift(UP).clone());
            let cam = sc.camera();
            sc.set(cam, |c| (c.focus, c.height) = (UP, 8.0 / zoom));
        });
        render(gpu, &tl, 0.0)
    };
    let (large, small) = (draw(1.0), draw(4.0));
    let far = large.rgba.iter().zip(&small.rgba);
    assert!(far.map(|(a, b)| a.abs_diff(*b)).max() <= Some(1));
    assert!(ink(&small, -0.9, 0.0) < 30 && ink(&small, 0.9, 0.0) > 225);
}

#[test]
fn strokes_keep_their_width() {
    let Some(gpu) = common::gpu() else { return };
    for zoom in [0.2, 1.0, 5.0] {
        // narrow, but as tall as the size the width is measured in
        let tl = scene(64, 1080, |sc| {
            sc.add(Line::new(LEFT * 9.0, RIGHT * 9.0).stroke(WHITE, 6.0));
            let cam = sc.camera();
            sc.play(cam.anim().zoom(zoom));
        });
        let img = render(gpu, &tl, 1.0);
        let column = img.rgba.chunks_exact(4).skip(32).step_by(64);
        let width: f32 = column.map(|p| srgb_to_linear(p[0] as f32 / 255.0)).sum();
        assert!((width - 6.0).abs() < 0.05, "zoom {zoom}: {width} px");
    }
}

/// The width of a white stroke in each column of an image 1080 px tall, in px.
fn widths(img: &Image) -> Vec<f32> {
    let width = img.width as usize;
    let column = |x: usize| {
        let pixels = img.rgba.chunks_exact(4).skip(x).step_by(width);
        pixels
            .map(|p| srgb_to_linear(p[0] as f32 / 255.0))
            .sum::<f32>()
    };
    (0..width).map(column).collect()
}

#[test]
fn strokes_keep_their_width_in_perspective() {
    let Some(gpu) = common::gpu() else { return };
    // the line goes away along the view: `w` is some 9 times larger at one side,
    // and in the last case its near end is behind the camera
    for (length, tilt) in [(5.0, 60.0), (9.0, 75.0), (40.0, 80.0)] {
        let tl = scene(640, 1080, |sc| {
            let line = Line::new(LEFT * length, RIGHT * length).stroke(WHITE, 40.5);
            let mut line = line.build();
            line.root_mut().rotate_axis(tilt * DEGREES, UP, ORIGIN);
            sc.add(line);
            let cam = sc.camera();
            sc.set(cam, |c| c.fov = 60.0 * DEGREES);
        });
        let img = render(gpu, &tl, 0.0);
        let widths = widths(&img);
        let across = widths.iter().filter(|w| **w > 0.0).count();
        assert!(across > 200, "{across} columns");
        // but for the round ends
        let first = widths.iter().position(|w| *w > 0.0).unwrap() + 25;
        for (x, width) in widths.iter().enumerate().skip(first).take(across - 50) {
            assert!((width - 40.5).abs() < 0.2, "tilt {tilt}, {x}: {width} px");
        }
        // and the edge is as sharp as always: a pixel on each side
        let column = first + across / 3;
        let edge = img.rgba.chunks_exact(4).skip(column).step_by(640);
        let soft = edge.filter(|p| (1..255).contains(&p[0])).count();
        assert_eq!(soft, 2, "tilt {tilt}");
    }
}

#[test]
fn gradient_follows_perspective() {
    let Some(gpu) = common::gpu() else { return };
    let (tilt, fov) = (65.0 * DEGREES, 50.0 * DEGREES);
    let tl = scene(320, 180, |sc| {
        let paint = Paint::gradient(DOWN * 3.0, UP * 3.0, [BLACK, WHITE]);
        let square = Square::new(6.0).fill(paint, 1.0).stroke(WHITE, 0.0);
        sc.add(square);
        let cam = sc.camera();
        sc.set(cam, |c| (c.phi, c.fov) = (tilt, fov));
    });
    let img = render(gpu, &tl, 0.0);
    let mut seen = 0;
    for row in 0..180 {
        let y = 4.0 - (row as f32 + 0.5) * 8.0 / 180.0;
        // the ray of the row on the plane of the square, seen from one side
        let away = 4.0 / (fov / 2.0).tan();
        let t = y * away / (away * tilt.cos() - y * tilt.sin());
        if t.abs() < 2.9 {
            seen += 1;
            let (got, want) = (ink(&img, 0.01, y), (t / 6.0 + 0.5) * 255.0);
            assert!(
                (f32::from(got) - want).abs() <= 1.5,
                "{y}: {got}, not {want}"
            );
        }
    }
    assert!(seen > 50, "{seen} rows");
}

#[test]
fn golden_perspective() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(320, 180, |sc| {
        for i in -5..=5 {
            let (x, y) = (RIGHT * i as f32, UP * i as f32);
            sc.add(Line::new(x + DOWN * 5.0, x + UP * 5.0).stroke(GRAY, 4.0));
            sc.add(Line::new(y + LEFT * 5.0, y + RIGHT * 5.0).stroke(GRAY, 4.0));
        }
        let paint = Paint::gradient(LEFT * 3.5, RIGHT * 0.5, [RED, BLUE]);
        let mut circle = Circle::new(2.0).fill(paint, 0.9).stroke(WHITE, 8.0).build();
        circle.root_mut().shift(LEFT * 1.5 + UP);
        sc.add(circle);
        let mut word = Text::new("floor").font_size(110.0).into_item();
        word.root_mut().shift(RIGHT * 2.5 + DOWN * 1.5);
        sc.add(word);
        let helix = (0..=120).map(|i| {
            let a = i as f32 * TAU / 30.0;
            Vec3::new(-3.0 + 0.6 * a.cos(), -2.5 + 0.6 * a.sin(), 0.02 * i as f32)
        });
        sc.add(Polyline::new(helix).stroke(GREEN, 5.0));
        let cam = sc.camera();
        sc.play(
            cam.anim()
                .orbit(20.0 * DEGREES, 60.0 * DEGREES)
                .fov(40.0 * DEGREES),
        );
    });
    check_golden("perspective", &render(gpu, &tl, 1.0));
}

#[test]
fn a_camera_that_makes_no_sense_shows_the_background() {
    let Some(gpu) = common::gpu() else { return };
    type Spoil = fn(&mut Camera);
    let cases: [Spoil; 7] = [
        |c| c.focus.x = f32::NAN,
        |c| c.theta = f32::INFINITY,
        |c| c.height = 0.0,
        |c| c.height = -8.0,
        |c| c.height = f32::NAN,
        |c| c.fov = PI,
        |c| c.fov = -1.0,
    ];
    for (i, spoil) in cases.into_iter().enumerate() {
        let tl = scene(64, 36, |sc| {
            sc.add(square(4.0, ORIGIN));
            let cam = sc.camera();
            sc.set(cam, spoil);
        });
        let img = render(gpu, &tl, 0.0);
        let mut pixels = img.rgba.chunks_exact(4);
        assert!(pixels.all(|p| p == [0, 0, 0, 255]), "case {i}");
    }
}

#[test]
fn any_height_gives_an_image() {
    let Some(gpu) = common::gpu() else { return };
    for height in [f32::MIN_POSITIVE, 1e-20, 1e20, f32::MAX] {
        let tl = scene(64, 36, |sc| {
            sc.add(Circle::new(1.0).fill(BLUE, 1.0));
            sc.add(Line::new(DL * 1e10, UR * 1e10));
            let cam = sc.camera();
            sc.set(cam, |c| c.height = height);
        });
        render(gpu, &tl, 0.0);
    }
}

#[test]
fn golden_camera_zoom() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(320, 180, |sc| {
        let axes = Axes::new()
            .x_range(-6.0..=6.0, 1.0)
            .y_range(-3.0..=3.0, 1.0);
        let axes = sc.add(axes.grid());
        sc.add(axes.plot(|x| 2.0 * x.sin()).stroke(YELLOW, 4.0));
        let paint = Paint::gradient(DL * 0.3, UR * 0.3, [RED, BLUE]);
        let ring = Annulus::new(0.15, 0.4).fill(paint, 1.0).stroke(WHITE, 3.0);
        let ring = sc.add(ring.pin(axes.at(2.0, 1.0)));
        // out of the view, but for a corner
        sc.add(square(2.0, Vec3::new(4.6, 2.8, 0.0)));
        let cam = sc.camera();
        sc.play(cam.anim().frame(ring, 1.0));
    });
    check_golden("camera_zoom", &render(gpu, &tl, 1.0));
}
