//! Gradients, ends and corners of strokes, and backdrops, read from pixels.

mod common;

use common::check_golden;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderOptions, Renderer, srgb_to_linear};

/// World units per pixel of a 320×180 image.
const PX: f32 = 8.0 / 180.0;

/// Stroke width that is one world unit.
const UNIT: f32 = 135.0;

/// Records a scene at 320×180 over black.
fn scene(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        background: BLACK,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

fn render(gpu: &GpuContext, tl: &Timeline) -> Image {
    let frame = tl.frame_at(0.0).unwrap();
    let opts = RenderOptions::from(tl.config());
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

/// An item with these points, as cubic curves.
fn curve(points: Vec<Vec3>) -> VItem {
    let mut v = VItem::empty();
    v.points = points;
    v
}

/// `item` alone over black.
fn draw(gpu: &GpuContext, item: impl Into<VItem>) -> Image {
    let item = item.into();
    render(
        gpu,
        &scene(|sc| {
            sc.add(item);
        }),
    )
}

/// The pixel that has the point `(x, y)` inside.
fn at(img: &Image, x: f32, y: f32) -> [u8; 4] {
    let column = (img.width as f32 / 2.0 + x / PX).floor() as u32;
    let row = (img.height as f32 / 2.0 - y / PX).floor() as u32;
    let i = ((row * img.width + column) * 4) as usize;
    img.rgba[i..i + 4].try_into().unwrap()
}

/// The point at the center of the pixel of `x`.
fn snap(x: f32) -> f32 {
    ((x / PX).floor() + 0.5) * PX
}

#[track_caller]
fn assert_pixel(got: [u8; 4], want: Color, tolerance: f32) {
    let far = got.iter().zip(want.to_array());
    let far = far.map(|(g, w)| (f32::from(*g) - w * 255.0).abs());
    let far = far.fold(0.0, f32::max);
    assert!(far <= tolerance, "{got:?} is not {want:?}: off by {far}");
}

fn ink(img: &Image, x: f32, y: f32) -> u8 {
    at(img, x, y)[0]
}

fn filled(paint: Paint) -> VItem {
    Square::new(4.0).stroke(WHITE, 0.0).fill(paint, 1.0).build()
}

fn red_to_blue() -> Paint {
    Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, BLUE])
}

#[test]
fn gradient_is_per_pixel() {
    let Some(gpu) = common::gpu() else { return };
    let img = draw(gpu, filled(red_to_blue()));
    for i in 0..20 {
        let x = -1.9 + i as f32 * 0.2;
        let want = RED.lerp(BLUE, (snap(x) + 2.0) / 4.0);
        for y in [-1.5, 0.3, 1.8] {
            assert_pixel(at(&img, x, y), want, 1.99);
        }
    }
}

#[test]
fn stops_are_where_they_say() {
    let Some(gpu) = common::gpu() else { return };
    let paint = Paint::linear(
        LEFT,
        RIGHT,
        [(0.25, RED), (0.5, GREEN), (0.5, WHITE), (0.75, BLUE)],
    );
    let img = draw(gpu, filled(paint));
    // before the first stop, and out of the ends too
    for x in [-1.9, -1.1, -0.6] {
        assert_pixel(at(&img, x, 0.0), RED, 1.0);
    }
    for x in [0.6, 1.1, 1.9] {
        assert_pixel(at(&img, x, 0.0), BLUE, 1.0);
    }
    let t = snap(0.01) / 0.5;
    assert_pixel(at(&img, -0.01, 0.0), GREEN.lerp(RED, t), 1.5);
    assert_pixel(at(&img, 0.01, 0.0), WHITE.lerp(BLUE, t), 1.5);
}

#[test]
fn rotated_gradient_rotates() {
    let Some(gpu) = common::gpu() else { return };
    let mut square = filled(red_to_blue());
    square
        .root_mut()
        .rotate_about(std::f32::consts::FRAC_PI_2, ORIGIN);
    let img = draw(gpu, square);
    for y in [-1.8, -0.5, 0.7, 1.8] {
        // rows go down: the center of the pixel, seen from above
        let y_center = -snap(-y);
        let want = RED.lerp(BLUE, (y_center + 2.0) / 4.0);
        for x in [-1.5, 0.0, 1.5] {
            assert_pixel(at(&img, x, y), want, 1.99);
        }
    }
}

#[test]
fn opacity_and_transparent_stops() {
    let Some(gpu) = common::gpu() else { return };
    let clear = Color(1.0, 0.0, 0.0, 0.0);
    let mut square = filled(Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, clear]));
    square.fill.opacity = 0.5;
    let tl = scene(|sc| {
        sc.add(square);
    });
    let opts = RenderOptions {
        background: Some(Color(0.0, 0.0, 0.0, 0.0)),
        ..RenderOptions::from(tl.config())
    };
    let frame = tl.frame_at(0.0).unwrap();
    let img = Renderer::new(gpu, opts).unwrap().render(&frame).unwrap();
    for x in [-1.5, -0.5, 0.5] {
        let want = RED.lerp(clear, (snap(x) + 2.0) / 4.0);
        let want = Color(want.0, want.1, want.2, want.3 * 0.5);
        assert_pixel(at(&img, x, 0.0), want, 3.0);
    }
}

#[test]
fn stroke_colors_run_along_the_curve() {
    let Some(gpu) = common::gpu() else { return };
    let line = Line::new(LEFT * 4.0, RIGHT * 4.0);
    let colors = [RED, GREEN, BLUE];
    let img = draw(gpu, line.stroke(Paint::per_point(colors), 40.0));
    for (x, a, b) in [(-3.0, RED, GREEN), (0.01, GREEN, BLUE), (3.0, GREEN, BLUE)] {
        let t = (snap(x) + 4.0) / 4.0;
        assert_pixel(at(&img, x, 0.0), a.lerp(b, t.fract()), 2.0);
    }
    // the round ends have the colors of the ends
    assert_pixel(at(&img, -4.1, 0.0), RED, 1.0);
    assert_pixel(at(&img, 4.1, 0.0), BLUE, 1.0);

    // around a closed outline there is one seam, at its start
    let circle = Circle::new(3.0);
    let img = draw(gpu, circle.stroke(Paint::per_point([RED, BLUE]), 40.0));
    for degrees in [4.0_f32, 45.0, 90.0, 180.0, 270.0, 356.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let want = RED.lerp(BLUE, degrees / 360.0);
        assert_pixel(at(&img, 3.0 * cos, 3.0 * sin), want, 5.0);
    }

    // over all the subpaths, in order
    let ring = Annulus::new(1.0, 3.0).fill(WHITE, 0.0);
    let img = draw(gpu, ring.stroke(Paint::per_point([RED, WHITE, BLUE]), 20.0));
    let radius = |r: f32| (at(&img, 0.0, r), at(&img, 0.0, -r));
    let (outer, inner) = (radius(3.0), radius(1.0));
    assert_pixel(outer.0, RED.lerp(WHITE, 0.25), 5.0);
    assert_pixel(outer.1, RED.lerp(WHITE, 0.75), 5.0);
    for p in [inner.0, inner.1] {
        assert!(p[2] > p[0], "{p:?} is on the way to blue");
    }
}

#[test]
fn a_fill_uses_the_first_color_of_a_list() {
    let Some(gpu) = common::gpu() else { return };
    let img = draw(gpu, filled(Paint::per_point([GREEN, RED, BLUE])));
    for x in [-1.5, 0.0, 1.5] {
        assert_pixel(at(&img, x, 0.0), GREEN, 1.0);
    }
}

#[test]
fn gradients_that_make_no_sense() {
    let Some(gpu) = common::gpu() else { return };
    let linear = |from: Vec3, to: Vec3, stops: &[(f32, Color)]| Paint::Linear {
        from,
        to,
        stops: stops.into(),
    };
    let nan = f32::NAN;
    let two = [(0.0, RED), (1.0, BLUE)];
    // everywhere the same color, or nothing
    for (paint, want) in [
        (linear(UP, UP, &two), BLUE),
        (linear(UP, UP + RIGHT * 1e-9, &two), BLUE),
        (linear(IN, OUT, &two), RED.lerp(BLUE, 0.5)), // it is all in the middle
        (linear(LEFT, RIGHT, &[(0.3, GREEN)]), GREEN),
        (linear(LEFT, RIGHT, &[(nan, RED), (0.3, GREEN)]), GREEN),
        (linear(LEFT, RIGHT, &[]), BLACK),
        (linear(LEFT, RIGHT, &[(nan, RED), (nan, GREEN)]), BLACK),
        (linear(LEFT, Vec3::splat(nan), &two), BLACK),
        (
            linear(LEFT, RIGHT, &[(0.0, RED), (1.0, Color(nan, 0.0, 0.0, 1.0))]),
            BLACK,
        ),
        (Paint::PerPoint([].into()), BLACK),
        (
            Paint::PerPoint([RED, Color(nan, 0.0, 0.0, 1.0)].into()),
            BLACK,
        ),
        (Paint::PerPoint([GREEN].into()), GREEN),
    ] {
        let line = Line::new(LEFT * 3.0, RIGHT * 3.0).stroke(paint.clone(), 40.0);
        for img in [draw(gpu, filled(paint.clone())), draw(gpu, line)] {
            for x in [-1.8, 0.0, 1.8] {
                let got = at(&img, x, 0.0);
                assert!(
                    got.iter()
                        .zip(want.to_array())
                        .all(|(g, w)| { (f32::from(*g) - w * 255.0).abs() <= 1.0 }),
                    "{paint:?} gives {got:?}"
                );
            }
        }
    }
    // out of order
    let img = draw(
        gpu,
        filled(linear(LEFT * 2.0, RIGHT * 2.0, &[(1.0, BLUE), (0.0, RED)])),
    );
    let want = RED.lerp(BLUE, (snap(1.0) + 2.0) / 4.0);
    assert_pixel(at(&img, 1.0, 0.0), want, 2.0);
}

#[test]
fn a_bad_gradient_does_not_spoil_the_rest() {
    let Some(gpu) = common::gpu() else { return };
    let bad = Paint::gradient(LEFT, Vec3::splat(f32::NAN), [RED, WHITE]);
    let tl = scene(|sc| {
        sc.add(filled(red_to_blue()).shift(LEFT * 3.0).clone());
        sc.add(filled(bad));
        sc.add(filled(red_to_blue()).shift(RIGHT * 3.0).clone());
    });
    let img = render(gpu, &tl);
    for x in [-3.0, 3.0] {
        let want = RED.lerp(BLUE, (snap(x) - x + 2.0) / 4.0);
        assert_pixel(at(&img, x, 0.0), want, 2.0);
    }
    assert_pixel(at(&img, 0.0, 0.0), BLACK, 0.0);
}

#[test]
fn butt_square_miter_bevel() {
    let Some(gpu) = common::gpu() else { return };
    let line = |cap| {
        let line = Line::new(LEFT * 2.0, RIGHT * 2.0);
        draw(gpu, line.stroke(WHITE, UNIT).cap(cap))
    };
    let (butt, round, square) = (line(Cap::Butt), line(Cap::Round), line(Cap::Square));
    for side in [-1.0, 1.0] {
        for img in [&butt, &round, &square] {
            assert_eq!(ink(img, side * (2.0 - PX), 0.0), 255);
            assert_eq!(ink(img, side * (2.0 - PX), 0.5 - 1.6 * PX), 255);
            assert_eq!(ink(img, 0.0, side * (0.5 + 1.1 * PX)), 0);
        }
        assert_eq!(ink(&butt, side * (2.0 + PX), 0.0), 0);
        assert_eq!(ink(&round, side * (2.5 - 1.6 * PX), 0.0), 255);
        assert_eq!(
            ink(&round, side * 2.42, 0.42),
            0,
            "a round end has no corner"
        );
        assert_eq!(ink(&square, side * (2.5 - 1.1 * PX), 0.0), 255);
        assert_eq!(ink(&square, side * 2.42, 0.42), 255);
        assert_eq!(ink(&square, side * (2.5 + 1.1 * PX), 0.0), 0);
    }

    // a right angle that points up
    let corner = |join| {
        let path = Polyline::new(vec![DL * 2.0, ORIGIN, DR * 2.0]);
        draw(gpu, path.stroke(WHITE, UNIT).join(join))
    };
    let (miter, bevel, round) = (
        corner(Join::Miter),
        corner(Join::Bevel),
        corner(Join::Round),
    );
    let half = 0.5_f32;
    let tip = |img: &Image, y: f32| ink(img, 0.01, y);
    let (flat, point) = (half / 2.0_f32.sqrt(), half * 2.0_f32.sqrt());
    for img in [&miter, &bevel, &round] {
        assert_eq!(tip(img, flat - 1.6 * PX), 255);
        assert_eq!(tip(img, point + 1.6 * PX), 0);
    }
    assert_eq!(tip(&miter, point - 3.0 * PX), 255);
    assert_eq!(tip(&bevel, flat + 1.6 * PX), 0);
    assert_eq!(tip(&round, half - 1.6 * PX), 255);
    assert_eq!(tip(&round, half + 1.6 * PX), 0);
}

#[test]
fn a_sharp_miter_is_cut() {
    let Some(gpu) = common::gpu() else { return };
    // the tip of the miter is at 1 / sin(angle / 2) half widths
    let tip = |degrees: f32| {
        let (sin, cos) = (degrees / 2.0).to_radians().sin_cos();
        let (l, r) = (Vec3::new(-sin, -cos, 0.0), Vec3::new(sin, -cos, 0.0));
        let path = Polyline::new(vec![l * 3.0, ORIGIN, r * 3.0]);
        let img = draw(gpu, path.stroke(WHITE, UNIT).join(Join::Miter));
        ink(&img, 0.01, 1.0)
    };
    // 28.96 degrees is a limit of 4
    assert_eq!(tip(31.0), 255);
    assert_eq!(tip(27.0), 0);
}

/// How much of each pixel a stroke with round joins covers: the pixels within
/// half its width of the curves.
fn exact_stroke(item: &VItem, width: f32) -> Vec<f32> {
    let radius = width / UNIT / PX / 2.0;
    let mut nearest = vec![f32::MAX; 320 * 180];
    for c in item.points.chunks(4) {
        for i in 0..=400 {
            let (t, u) = (i as f32 / 400.0, 1.0 - i as f32 / 400.0);
            let p = c[0] * u * u * u
                + c[1] * 3.0 * u * u * t
                + c[2] * 3.0 * u * t * t
                + c[3] * t * t * t;
            // in pixels, from the center of the first one
            let (x, y) = (p.x / PX + 159.5, 89.5 - p.y / PX);
            let reach = |c: f32, size: i32| {
                let (from, to) = (c - radius - 1.0, c + radius + 1.0);
                (from as i32).max(0)..(to as i32 + 1).clamp(0, size)
            };
            for py in reach(y, 180) {
                for px in reach(x, 320) {
                    let far = (px as f32 - x).hypot(py as f32 - y);
                    let old = &mut nearest[(py * 320 + px) as usize];
                    *old = old.min(far);
                }
            }
        }
    }
    let cover = |d: f32| (radius + 0.5 - d).clamp(0.0, 1.0);
    nearest.into_iter().map(cover).collect()
}

#[test]
fn a_curve_is_smooth_with_any_join() {
    let Some(gpu) = common::gpu() else { return };
    // it turns around in the middle of a single curve
    let points = vec![
        Vec3::new(-2.0, -1.0, 0.0),
        Vec3::new(2.4, 2.0, 0.0),
        Vec3::new(-2.4, 2.0, 0.0),
        Vec3::new(2.0, -1.0, 0.0),
    ];
    // bends that are tighter than the stroke
    let wave = |t: f32| Vec3::new(t, 1.5 * (5.0 * t).sin(), 0.0);
    let wave = ParametricFunction::new(wave)
        .t_range(-3.0..=3.0)
        .samples(121);
    // closed, it starts and ends in one of its two bends
    let ring = {
        let p = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let there = [p(2.0, 0.0), p(2.0, 0.2), p(-2.0, 0.2), p(-2.0, 0.0)];
        curve(there.into_iter().chain(there.map(|p| -p)).collect())
    };
    let cusp = {
        let x = |x: f32| Vec3::new(x, 0.0, 0.0);
        curve(vec![x(-1.0), x(3.0), x(3.0), x(-1.0) + UP * 0.02])
    };
    // how far a pixel may be from the exact shape
    let shapes = [
        ("wave", wave.build(), 0.26),
        ("circle", Circle::new(2.5).build(), 0.23),
        ("turn", curve(points), 0.23),
        ("cusp", cusp, 0.32),
        ("ring", ring, 0.18),
    ];
    for (name, shape, limit) in shapes {
        let exact = exact_stroke(&shape, 50.0);
        for join in [Join::Miter, Join::Bevel] {
            let mut item = shape.clone();
            item.root_mut()
                .fill(WHITE, 0.0)
                .stroke(WHITE, 50.0)
                .join(join);
            let drawn = draw(gpu, item);
            let pixels = drawn.rgba.chunks(4).zip(&exact);
            let far = pixels.map(|(p, want)| (srgb_to_linear(p[0] as f32 / 255.0) - want).abs());
            let far = far.fold(0.0, f32::max);
            assert!(far <= limit, "{name} with {join:?} is off by {far}");
        }
    }
}

#[test]
fn a_tiny_line_is_a_point() {
    let Some(gpu) = common::gpu() else { return };
    let dot = |length: f32, cap| {
        let line = Line::new(ORIGIN, (RIGHT + UP).normalize() * length);
        draw(gpu, line.stroke(WHITE, UNIT).cap(cap))
    };
    for cap in [Cap::Square, Cap::Butt, Cap::Round] {
        let point = dot(0.0, cap);
        for length in [2e-4, 5e-4, 7e-4, 9e-4] {
            let pairs = dot(length, cap).rgba.into_iter().zip(&point.rgba);
            let far = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(far <= 40, "{cap:?} of {length} is off by {far}");
        }
    }
    let square = dot(5e-4, Cap::Square);
    assert_eq!(ink(&square, 0.4, 0.4), 255);
    assert_eq!(ink(&square, 0.6, 0.0), 0);
}

#[test]
fn a_miter_that_comes_into_view_is_drawn() {
    let Some(gpu) = common::gpu() else { return };
    // the points are out of the view, and the tip of the corner is not
    let path = Polyline::new(vec![
        Vec3::new(-1.2, -9.0, 0.0),
        Vec3::new(0.0, -5.0, 0.0),
        Vec3::new(1.2, -9.0, 0.0),
    ]);
    let img = draw(gpu, path.stroke(WHITE, UNIT).join(Join::Miter));
    assert_eq!(ink(&img, 0.01, -3.9), 255);
}

#[test]
fn a_backdrop_shows_around_the_item() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(Square::new(7.0).stroke(WHITE, 0.0).fill(RED, 1.0));
        let square = |x: f32| {
            let mut v = Square::new(1.0).stroke(WHITE, 0.0).fill(WHITE, 1.0).build();
            v.root_mut().shift(RIGHT * x);
            v
        };
        let mut pair = vgroup![square(-0.55), square(0.55)];
        pair.root_mut().backdrop(BLACK, 0.6 * UNIT);
        sc.add(pair);
    });
    let img = render(gpu, &tl);
    // 0.3 units around both, and not on top of the first one
    for x in [-1.0, -0.1, 0.1, 1.0] {
        assert_eq!(at(&img, x, 0.0), [255; 4]);
    }
    assert_eq!(at(&img, -1.2, 0.0), [0, 0, 0, 255]);
    assert_eq!(at(&img, -0.5, 0.7), [0, 0, 0, 255]);
    assert_pixel(at(&img, -1.5, 0.0), RED, 1.0);
}

// ---- reference images ----

#[test]
fn golden_gradients() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let mut place = |v: VItem, x: f32, y: f32| {
            let mut v = v;
            v.root_mut().shift(Vec3::new(x, y, 0.0));
            sc.add(v);
        };
        let across = |colors: &[Color]| Paint::gradient(LEFT, RIGHT, colors);
        let square = || Square::new(2.0).stroke(WHITE, 0.0);
        place(square().fill(across(&[RED, BLUE]), 1.0).build(), -5.0, 2.0);
        let mut turned = square().fill(across(&[YELLOW, GREEN, BLUE]), 1.0).build();
        turned.root_mut().rotate_about(0.6, ORIGIN);
        place(turned, -5.0, -2.0);
        let hard = Paint::linear(
            UP,
            DOWN,
            [(0.4, RED), (0.4, WHITE), (0.6, WHITE), (0.6, BLUE)],
        );
        place(
            Circle::new(1.2).stroke(hard.clone(), 12.0).build(),
            -1.8,
            2.0,
        );
        let clear = Color(1.0, 1.0, 1.0, 0.0);
        let fade = Paint::gradient(DOWN * 1.2, UP * 1.2, [clear, WHITE]);
        place(
            Circle::new(1.2).fill(fade, 1.0).stroke(hard, 2.0).build(),
            -1.8,
            -2.0,
        );
        let rainbow = [RED, YELLOW, GREEN, BLUE, RED];
        let ring = Circle::new(1.2).stroke(Paint::per_point(rainbow), 20.0);
        place(ring.build(), 1.6, 2.0);
        let wave = ParametricFunction::new(|t| Vec3::new(t, (3.0 * t).sin(), 0.0));
        let wave = wave.t_range(-1.5..=1.5).samples(61);
        let wave = wave.stroke(Paint::per_point(rainbow), 8.0).build();
        place(wave, 1.6, -2.0);
        let star = Paint::per_point([WHITE, BLUE]);
        let star = RegularPolygon::new(5, 1.3)
            .stroke(star, 14.0)
            .join(Join::Miter);
        place(star.build(), 5.0, 2.0);
        place(
            Arrow::new(LEFT * 1.3 + DOWN, RIGHT * 1.3 + UP).build(),
            5.0,
            -2.0,
        );
    });
    check_golden("gradients", &render(gpu, &tl));
}

#[test]
fn golden_caps_joins() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let looks = [
            (Cap::Butt, Join::Bevel),
            (Cap::Round, Join::Round),
            (Cap::Square, Join::Miter),
        ];
        for (i, (cap, join)) in looks.into_iter().enumerate() {
            let x = (i as f32 - 1.0) * 4.6;
            let zigzag = vec![
                Vec3::new(-1.6, 2.2, 0.0),
                Vec3::new(-0.6, 3.2, 0.0),
                Vec3::new(0.2, 1.8, 0.0),
                Vec3::new(1.5, 2.0, 0.0),
                Vec3::new(1.1, 3.2, 0.0),
            ];
            let bend = curve(vec![
                Vec3::new(-1.6, -0.6, 0.0),
                Vec3::new(2.6, 2.0, 0.0),
                Vec3::new(-2.6, 2.0, 0.0),
                Vec3::new(1.6, -0.6, 0.0),
            ]);
            let mut triangle = Triangle::new(1.0).build();
            triangle.root_mut().shift(DOWN * 2.7);
            let thin = Line::new(DOWN * 1.3 + LEFT * 1.6, DOWN * 1.2 + RIGHT * 1.6).build();
            for (v, width) in [
                (Polyline::new(zigzag).build(), 36.0),
                (bend, 30.0),
                (triangle, 30.0),
                (thin, 12.0),
            ] {
                let mut v = v;
                v.root_mut().stroke(BLUE, width).cap(cap).join(join);
                let mut core = v.clone();
                core.root_mut().stroke(WHITE, 2.0);
                let mut pair = vgroup![v, core];
                pair.root_mut().shift(RIGHT * x);
                sc.add(pair);
            }
        }
    });
    check_golden("caps_joins", &render(gpu, &tl));
}

#[test]
fn golden_backdrop() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        for i in -7..=7 {
            let x = RIGHT * i as f32;
            sc.add(Line::new(x + DOWN * 4.0, x + UP * 4.0 + RIGHT).stroke(BLUE, 6.0));
        }
        let word = |y: f32| {
            let shapes: Vec<VItem> = vec![
                Square::new(1.0).fill(WHITE, 1.0).stroke(WHITE, 0.0).into(),
                Circle::new(0.55).fill(WHITE, 1.0).stroke(WHITE, 0.0).into(),
                Triangle::new(0.7)
                    .fill(WHITE, 1.0)
                    .stroke(WHITE, 0.0)
                    .into(),
                Annulus::new(0.3, 0.55)
                    .fill(WHITE, 1.0)
                    .stroke(WHITE, 0.0)
                    .into(),
            ];
            let mut word = VItem::group(shapes);
            for (i, c) in word.children.iter_mut().enumerate() {
                c.shift(Vec3::new(i as f32 * 1.12 - 1.7, y, 0.0));
            }
            word
        };
        sc.add(word(2.6));
        let mut dark = word(0.0);
        dark.root_mut().backdrop(BLACK, 40.0);
        sc.add(dark);
        let mut glow = word(-2.6);
        let ends = (LEFT * 2.0, RIGHT * 2.0);
        glow.root_mut()
            .backdrop(Paint::gradient(ends.0, ends.1, [RED, YELLOW]), 30.0);
        sc.add(glow);
    });
    check_golden("backdrop", &render(gpu, &tl));
}
