//! Items that cross each other and are seen through, read from pixels.

mod common;

use common::{bytes, look, off, pixel, render, scene};
use fernim_core::prelude::*;
use fernim_core::scene::Inset;
use fernim_render::{Image, RenderError, RenderOptions, Renderer, linear_to_srgb, srgb_to_linear};

const PURE_RED: Color = Color(1.0, 0.0, 0.0, 1.0);

/// The frame at `t`, and its camera.
fn shot(t: f32, f: impl FnOnce(&mut Scene)) -> Option<(Image, Camera)> {
    let gpu = common::gpu()?;
    let tl = scene(|sc| {
        sc.add(AmbientLight(1.0));
        // so that none comes from the camera, and each color is as it is
        sc.add(DirectionalLight(OUT).intensity(0.0));
        f(sc);
    });
    Some((render(gpu, &tl, t), tl.frame_at(t).unwrap().camera))
}

/// What is seen through all of these, from the nearest one to the farthest, over the background.
fn through(layers: &[(Color, f32)]) -> [u8; 3] {
    let linear = |c: Color| [c.0, c.1, c.2].map(srgb_to_linear);
    let mut seen = linear(SceneConfig::default().background);
    for (color, opacity) in layers.iter().rev() {
        for (seen, own) in seen.iter_mut().zip(linear(*color)) {
            *seen += (own - *seen) * opacity;
        }
    }
    seen.map(|v| (linear_to_srgb(v) * 255.0).round() as u8)
}

#[track_caller]
fn near(a: Option<[u8; 3]>, b: [u8; 3]) {
    let a = a.expect("it is in the frame");
    assert!(off(a, b) <= 2, "{a:?} is not {b:?}");
}

/// A square that turns around the Y axis.
fn leaf(color: Color, angle: f32) -> VItem {
    let mut v = Square(4.0).fill(color, 0.5).stroke(color, 0.0).build();
    v.root_mut().rotate_axis(angle, UP, ORIGIN);
    v
}

const VIEWS: [(f32, f32, f32); 3] = [(0.0, 0.0, 0.0), (0.0, 0.0, 50.0), (20.0, 30.0, 40.0)];

#[test]
fn two_flat_ones() {
    for view in [VIEWS[0], VIEWS[1]] {
        for swap in [false, true] {
            let Some((img, cam)) = shot(0.0, |sc| {
                let mut both = [leaf(RED, PI / 4.0), leaf(BLUE, -PI / 4.0)];
                if swap {
                    both.reverse();
                }
                for v in both {
                    sc.add(v);
                }
                look(sc, view);
            }) else {
                return;
            };
            // the red one goes away to the right
            let [red, blue] = [(RED, 0.5), (BLUE, 0.5)];
            for x in [-0.8, -0.3, 0.3, 0.8] {
                for y in [-0.5, 0.5] {
                    let want = through(&if x < 0.0 { [red, blue] } else { [blue, red] });
                    near(pixel(&img, &cam, Vec3::new(x, y, 0.0)), want);
                }
            }
        }
    }
}

#[test]
fn two_flat_ones_that_are_not_seen_through() {
    let Some((img, cam)) = shot(0.0, |sc| {
        for (color, angle) in [(RED, PI / 4.0), (BLUE, -PI / 4.0)] {
            let mut v = leaf(color, angle);
            v.fill.opacity = 1.0;
            sc.add(v);
        }
    }) else {
        return;
    };
    near(pixel(&img, &cam, LEFT * 0.5), bytes(RED));
    near(pixel(&img, &cam, RIGHT * 0.5), bytes(BLUE));
}

#[test]
fn a_surface_that_crosses_itself() {
    // two slopes and a flat sheet, one after another, with few triangles
    let corners = [
        (-1.5, -1.0),
        (1.5, 1.0),
        (1.5, -1.0),
        (-1.5, 1.0),
        (-1.5, 0.0),
        (1.5, 0.0),
    ];
    let fold = move |u: f32, v: f32| {
        let i = (u * 5.0).floor().min(4.0);
        let ((x, z), (x1, z1)) = (corners[i as usize], corners[i as usize + 1]);
        let part = u * 5.0 - i;
        Vec3::new(x + (x1 - x) * part, 3.0 * v - 1.5, z + (z1 - z) * part)
    };
    let Some((img, cam)) = shot(0.0, |sc| {
        let paint = Paint::gradient(IN, OUT, [RED, BLUE]);
        sc.add(Surface(fold).resolution(5, 1).fill(paint, 0.5));
        sc.set(sc.camera(), |cam| cam.fov = 1.0 * DEGREES);
    }) else {
        return;
    };
    let of = |z: f32| (RED.lerp(BLUE, (z + 1.0) / 2.0), 0.5);
    for x in [-1.2, -0.75, -0.3, 0.3, 0.75, 1.2] {
        let z = f32::abs(x) / 1.5;
        let p = pixel(&img, &cam, Vec3::new(x, 0.4, 0.0));
        near(p, through(&[of(z), of(0.0), of(-z)]));
    }
}

#[test]
fn a_disc_inside_a_ball() {
    let glass = (BLUE, 0.4);
    for view in VIEWS {
        for swap in [false, true] {
            let Some((img, cam)) = shot(0.0, |sc| {
                let ball = Sphere(2.0).fill(BLUE, 0.4).build();
                let disc = Circle(1.2).fill(YELLOW, 1.0).stroke(YELLOW, 0.0).build();
                let mut all = [ball, disc];
                if swap {
                    all.reverse();
                }
                for v in all {
                    sc.add(v);
                }
                look(sc, view);
            }) else {
                return;
            };
            // one side of the ball before the disc, and nothing of what is behind
            let want = through(&[glass, (YELLOW, 1.0), glass]);
            for p in [ORIGIN, RIGHT * 0.8, UP * 0.6] {
                near(pixel(&img, &cam, p), want);
            }
            let out = through(&[glass, glass]);
            near(pixel(&img, &cam, cam.rotation().x_axis * 1.6), out);
        }
    }
}

#[test]
fn two_balls() {
    let Some((img, cam)) = shot(0.0, |sc| {
        sc.add(Sphere(1.5).fill(RED, 0.5).shift(LEFT * 0.6));
        sc.add(Sphere(1.5).fill(GREEN, 0.5).shift(RIGHT * 0.6));
    }) else {
        return;
    };
    let [red, green] = [(RED, 0.5), (GREEN, 0.5)];
    // the nearest one is that whose center is nearer, and it is the farthest too
    near(
        pixel(&img, &cam, LEFT * 0.4),
        through(&[red, green, green, red]),
    );
    near(
        pixel(&img, &cam, RIGHT * 0.4),
        through(&[green, red, red, green]),
    );
    near(pixel(&img, &cam, LEFT * 1.6), through(&[red, red]));
    near(pixel(&img, &cam, RIGHT * 1.6), through(&[green, green]));
}

#[test]
fn what_is_opaque_still_hides() {
    // a bar through the middle of a ball of glass and of a sheet
    let Some((img, cam)) = shot(0.0, |sc| {
        sc.add(Sphere(1.5).fill(BLUE, 0.4));
        let sheet = |u: f32, v: f32| Vec3::new(4.0 * u - 2.0, 4.0 * v - 2.0, 0.0);
        sc.add(Surface(sheet).fill(RED, 0.5));
        sc.add(Cube(1.0).fill(WHITE, 1.0));
    }) else {
        return;
    };
    let [glass, red] = [(BLUE, 0.4), (RED, 0.5)];
    near(pixel(&img, &cam, ORIGIN), through(&[glass, (WHITE, 1.0)]));
    near(pixel(&img, &cam, RIGHT), through(&[glass, red, glass]));
    near(pixel(&img, &cam, UR * 1.4), through(&[red]));
}

#[test]
fn what_is_on_a_plane_goes_with_it() {
    let Some((img, cam)) = shot(0.0, |sc| {
        sc.add(Sphere(2.0).fill(BLUE, 0.3));
        // one over the other on the same plane, in the order they were added
        sc.add(Square(2.0).fill(RED, 1.0).stroke(RED, 0.0));
        sc.add(Square(1.0).fill(WHITE, 0.5).stroke(YELLOW, 20.0));
        look(sc, (30.0, 40.0, 30.0));
    }) else {
        return;
    };
    let glass = (BLUE, 0.3);
    let on_red = |own: &[(Color, f32)]| through(&[&[glass], own, &[(RED, 1.0)]].concat());
    near(pixel(&img, &cam, ORIGIN), on_red(&[(WHITE, 0.5)]));
    near(pixel(&img, &cam, RIGHT * 0.5), on_red(&[(YELLOW, 1.0)]));
    near(pixel(&img, &cam, RIGHT * 0.8), on_red(&[]));
}

/// Each sample of a pixel has its own depth, also in Direct3D and Metal, which give that of another
/// place of the pixel at the edge of what is thin.
#[test]
fn a_thin_line_on_a_plane_is_whole() {
    for view in [(30.0, 40.0, 30.0), (0.0, 0.0, 0.0), (20.0, 30.0, 40.0)] {
        for side in [2.0, 3.5] {
            let Some((img, cam)) = shot(0.0, |sc| {
                sc.add(Sphere(side).fill(BLUE, 0.3));
                sc.add(Square(side).fill(RED, 1.0).stroke(RED, 0.0));
                sc.add(Square(side / 2.0).fill(WHITE, 0.5).stroke(YELLOW, 20.0));
                look(sc, view);
            }) else {
                return;
            };
            let line = through(&[(BLUE, 0.3), (YELLOW, 1.0)]);
            for i in -50..=50 {
                let (across, along) = (side / 4.0, side / 4.0 * i as f32 / 52.0);
                near(pixel(&img, &cam, Vec3::new(across, along, 0.0)), line);
                near(pixel(&img, &cam, Vec3::new(along, across, 0.0)), line);
            }
        }
    }
}

#[test]
fn a_ring_around_a_ball_that_fades() {
    // the ring is flat and does not fade: it goes behind the ball and before it
    let Some((img, cam)) = shot(0.5, |sc| {
        look(sc, (0.0, 60.0, 0.0));
        let ball = sc.add_hidden(Sphere(1.5).fill(BLUE, 1.0));
        sc.add(Annulus(1.7, 2.3).fill(YELLOW, 1.0).stroke(YELLOW, 0.0));
        sc.play(FadeIn(ball).rate(linear));
    }) else {
        return;
    };
    near(pixel(&img, &cam, DOWN * 2.0), bytes(YELLOW));
    near(pixel(&img, &cam, RIGHT * 2.0), bytes(YELLOW));
    let behind = through(&[(BLUE, 0.5), (YELLOW, 1.0)]);
    near(pixel(&img, &cam, UP * 1.9), behind);
    // only one side of the ball
    let ball = through(&[(BLUE, 0.5)]);
    near(pixel(&img, &cam, OUT * 0.3), ball);
}

#[test]
fn dots_images_and_labels_inside() {
    let glass = (BLUE, 0.4);
    let red = Pixels::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();
    let red = ImageItem::from_pixels(red).width(1.0).height(1.0).build();
    let label = Square(1.0).fill(PURE_RED, 1.0).stroke(PURE_RED, 0.0);
    let dots = Dots([ORIGIN]).radius(40.0).fill(PURE_RED, 1.0).build();
    for item in [red, label.build().facing(), dots] {
        let Some((img, cam)) = shot(0.0, |sc| {
            sc.add(item);
            sc.add(Sphere(2.0).fill(BLUE, 0.4));
            look(sc, (30.0, 40.0, 40.0));
        }) else {
            return;
        };
        let want = through(&[glass, (PURE_RED, 1.0), glass]);
        near(pixel(&img, &cam, ORIGIN), want);
    }
}

#[test]
fn an_image_on_a_ball() {
    let half = Pixels::from_rgba(1, 1, vec![255, 0, 0, 128]).unwrap();
    let Some((img, cam)) = shot(0.0, |sc| {
        sc.add(Sphere(1.5).fill(ImageItem::from_pixels(half), 1.0));
        sc.add(Circle(1.0).fill(WHITE, 1.0).stroke(WHITE, 0.0));
    }) else {
        return;
    };
    let red = (PURE_RED, 128.0 / 255.0);
    near(pixel(&img, &cam, ORIGIN), through(&[red, (WHITE, 1.0)]));
}

#[test]
fn it_is_right_inside_an_inset_and_an_effect() {
    let want = through(&[(BLUE, 0.4), (YELLOW, 1.0)]);
    let crossed = |sc: &mut Scene, at: Vec3| {
        let ball = sc.add(Sphere(1.5).fill(BLUE, 0.4).shift(at));
        let disc = Circle(1.0).fill(YELLOW, 1.0).stroke(YELLOW, 0.0);
        (ball, sc.add(disc.shift(at)))
    };
    let Some((img, cam)) = shot(0.0, |sc| {
        crossed(sc, RIGHT * 30.0);
        sc.add(Inset(5.0, 5.0).look_at(RIGHT * 30.0, 5.0));
    }) else {
        return;
    };
    near(pixel(&img, &cam, ORIGIN), want);
    let (img, cam) = shot(0.0, |sc| {
        let both = crossed(sc, ORIGIN);
        let same = Shader::new("fn effect(uv: vec2<f32>) -> vec4<f32> { return image(uv); }");
        sc.add(FrameEffect(both, same));
    })
    .unwrap();
    near(pixel(&img, &cam, ORIGIN), want);
}

/// With one sample per pixel the shaders are others.
#[test]
fn with_any_samples() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(AmbientLight(1.0));
        sc.add(DirectionalLight(OUT).intensity(0.0));
        sc.add(Sphere(2.0).fill(BLUE, 0.4));
        sc.add(Circle(1.2).fill(YELLOW, 1.0));
    });
    let frame = tl.frame_at(0.0).unwrap();
    let want = through(&[(BLUE, 0.4), (YELLOW, 1.0)]);
    for msaa in [1, 2, 4, 8] {
        let mut opts = RenderOptions::from(tl.config());
        opts.msaa = msaa;
        match Renderer::new(gpu, opts) {
            Ok(mut renderer) => {
                let img = renderer.render(&frame).unwrap();
                near(pixel(&img, &frame.camera, ORIGIN), want);
            }
            Err(e) => assert!(matches!(e, RenderError::UnsupportedMsaa { .. }), "{e}"),
        }
    }
}
