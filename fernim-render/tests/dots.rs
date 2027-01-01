//! Clouds of dots.

mod common;

use common::{at, bytes, check_golden, large, look, off, pixel, place, render, scene};
use fernim_core::math::consts::TAU;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::Image;

const PX: f32 = 8.0 / 1080.0;

const VIEWS: [(f32, f32, f32); 6] = [
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 50.0),
    (30.0, 60.0, 0.0),
    (-20.0, 65.0, 40.0),
    (200.0, 40.0, 60.0),
    (75.0, 130.0, 60.0),
];

/// The point of a sphere of radius 1 at an angle around OUT and another over the floor.
fn direction(around: f32, up: f32) -> Vec3 {
    Vec3::new(around.cos() * up.cos(), around.sin() * up.cos(), up.sin())
}

/// How many whole pixels of white there are, on black.
fn light(img: &Image) -> f32 {
    let linear = |c: u8| fernim_render::srgb_to_linear(f32::from(c) / 255.0);
    img.rgba.chunks_exact(4).map(|p| linear(p[0])).sum()
}

/// A scene of 1080p with nothing behind.
fn on_black(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        background: BLACK,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

#[test]
fn dots_are_round_and_face_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    // neither the place, the zoom nor the distance matter
    for (i, view) in VIEWS.into_iter().enumerate() {
        for (radius, zoom) in [(6.0, 1.0), (15.0, 0.4), (40.0, 3.0)] {
            let p = Vec3::new(0.3, -0.2, 0.5 * i as f32 - 1.0);
            let tl = on_black(|sc| {
                sc.add(Dots::new([p]).radius(radius));
                look(sc, view);
                let cam = sc.camera();
                sc.set(cam, |c| c.height = 8.0 / zoom);
            });
            let cam = tl.frame_at(0.0).unwrap().camera;
            let img = render(gpu, &tl, 0.0);
            let area = light(&img);
            let want = PI * radius * radius;
            assert!((area / want - 1.0).abs() < 0.02, "{area}, {want}: {view:?}");
            let center = cam.project(p).unwrap().truncate();
            for step in 0..32 {
                let along = Vec2::from_angle(step as f32 * TAU / 32.0) * PX;
                let color = |r: f32| {
                    let [column, row] = place(&img, center + along * r).unwrap();
                    at(&img, column, row)[0]
                };
                assert_eq!(color(radius - 1.5), 255, "{step}, {radius}, {view:?}");
                assert_eq!(color(radius + 1.5), 0, "{step}, {radius}, {view:?}");
            }
        }
    }
}

/// Smaller than a pixel they get darker, but are still there wherever they are.
#[test]
fn tiny_dots_keep_their_light() {
    let Some(gpu) = common::gpu() else { return };
    for radius in [0.1_f32, 0.3, 0.5, 1.0] {
        let tl = on_black(|sc| {
            // each at another place of its pixel
            let points = (0..400).map(|i| {
                let (i, j) = ((i % 20) as f32, (i / 20) as f32);
                Vec3::new(i * 10.05 - 100.0, j * 10.05 - 100.0, 0.0) * PX
            });
            sc.add(Dots::new(points).radius(radius));
        });
        let got = light(&render(gpu, &tl, 0.0)) / 400.0;
        let want = PI * radius * radius;
        assert!((got / want - 1.0).abs() < 0.08, "{got}, {want}");
    }
}

#[test]
fn dots_hide_behind_a_sphere() {
    let Some(gpu) = common::gpu() else { return };
    for view in VIEWS {
        for behind in [-3.0, 3.0] {
            let tl = scene(|sc| {
                look(sc, view);
                let cam = sc.camera();
                let toward = sc.get(cam).rotation() * OUT;
                // the dots first and last
                sc.add(Dots::new([toward * behind]).radius(30.0).fill(YELLOW, 1.0));
                sc.add(Sphere::new(1.5).fill(BLUE, 1.0));
                sc.add(Dots::new([toward * behind]).radius(30.0).fill(YELLOW, 1.0));
            });
            let img = render(gpu, &tl, 0.0);
            let [r, _, b] = at(&img, 160, 90);
            assert_eq!(r > b, behind > 0.0, "{view:?}, {behind}");
        }
    }
}

/// All of each dot is seen where a surface faces the camera, and nothing of those of the
/// other side.
#[test]
fn dots_on_a_surface_are_whole() {
    let Some(gpu) = common::gpu() else { return };
    let all: Vec<Vec3> = (0..24)
        .flat_map(|i| (-4..=4).map(move |j| (i, j)))
        .map(|(i, j)| direction((i as f32 + 0.3) * TAU / 24.0, j as f32 * 0.3))
        .collect();
    for (radius, size) in [(4.0, 2.5), (8.0, 2.5), (12.0, 3.0)] {
        for view in VIEWS {
            let tl = large(|sc| {
                sc.add(Sphere::new(size).resolution(100, 50).fill(BLUE, 1.0));
                let points = all.iter().map(|p| *p * size);
                sc.add(Dots::new(points).radius(radius).fill(YELLOW, 1.0));
                look(sc, view);
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let fov = view.2 * DEGREES;
            let far = if fov > 0.0 {
                4.0 / (fov / 2.0).tan()
            } else {
                1e4
            };
            let eye = cam.rotation() * OUT * far;
            let (mut seen, mut hidden) = (0, 0);
            for n in &all {
                let p = *n * size;
                let facing = (eye - p).normalize().dot(*n);
                let here = cam.project(p).unwrap().truncate();
                if facing > 0.5 {
                    for step in 0..16 {
                        let along = Vec2::from_angle(step as f32 * TAU / 16.0) * PX;
                        for part in [0.0, 0.5, 1.0] {
                            let q = here + along * (radius - 1.5) * part;
                            let [column, row] = place(&img, q).unwrap();
                            let color = at(&img, column, row);
                            let what = format!("{p}, {facing}, {radius}, {view:?}");
                            assert!(off(color, bytes(YELLOW)) < 3, "{color:?}: {what}");
                        }
                    }
                    seen += 1;
                } else if facing < -0.3 {
                    let is_apart = all.iter().all(|m| {
                        let q = *m * size;
                        (eye - q).normalize().dot(*m) < -0.3
                            || cam.project(q).unwrap().truncate().distance(here)
                                > (radius + 3.0) * PX
                    });
                    if is_apart && let Some([r, _, b]) = pixel(&img, &cam, p) {
                        assert!(b > r, "{p}, {facing}, {radius}, {view:?}");
                        hidden += 1;
                    }
                }
            }
            // from above, there is one in front of each
            let enough = seen > 15 && (hidden > 5 || view.1 == 0.0);
            assert!(enough, "{seen}, {hidden}, {view:?}");
        }
    }
}

#[test]
fn dots_go_from_back_to_front() {
    let Some(gpu) = common::gpu() else { return };
    // over the center, at three heights and in no order
    let points = [OUT, IN * 2.0, OUT * 2.0, ORIGIN];
    let colors = [RED, GREEN, YELLOW, BLUE];
    for (phi, nearest) in [(0.0, YELLOW), (180.0, GREEN)] {
        for fov in [0.0, 50.0] {
            let tl = scene(|sc| {
                let paint = Paint::per_point(colors);
                sc.add(Dots::new(points).radius(60.0).fill(paint, 1.0));
                look(sc, (0.0, phi, fov));
            });
            let color = at(&render(gpu, &tl, 0.0), 160, 90);
            assert!(off(color, bytes(nearest)) < 3, "{color:?}, {phi}, {fov}");
        }
    }
    // at one depth, the last one is over the others, also away from the center
    for fov in [0.0, 50.0] {
        for x in [-3.0, 3.0] {
            let tl = scene(|sc| {
                let points = [0.0, 0.1, 0.2].map(|d| RIGHT * (x + d));
                let paint = Paint::per_point([RED, GREEN, YELLOW]);
                sc.add(Dots::new(points).radius(60.0).fill(paint, 1.0));
                look(sc, (0.0, 0.0, fov));
            });
            let color = pixel(
                &render(gpu, &tl, 0.0),
                &tl.frame_at(0.0).unwrap().camera,
                RIGHT * (x + 0.1),
            );
            assert!(
                off(color.unwrap(), bytes(YELLOW)) < 3,
                "{color:?}, {fov}, {x}"
            );
        }
    }
}

#[test]
fn each_dot_has_the_color_of_its_center() {
    let Some(gpu) = common::gpu() else { return };
    let view = (30.0, 55.0, 40.0);
    let points: [Vec3; 5] = std::array::from_fn(|i| OUT * (i as f32 - 2.0));
    let shown = |paint: Paint| {
        let tl = large(|sc| {
            sc.add(Dots::new(points).radius(20.0).fill(paint, 1.0));
            look(sc, view);
        });
        let cam = tl.frame_at(0.0).unwrap().camera;
        let img = render(gpu, &tl, 0.0);
        // the same all over the dot
        points.map(|p| {
            let here = cam.project(p).unwrap().truncate();
            let [middle, side] = [0.0, 15.0].map(|d| {
                let [column, row] = place(&img, here + Vec2::Y * d * PX).unwrap();
                at(&img, column, row)
            });
            assert_eq!(middle, side);
            middle
        })
    };
    let ramp = shown(Paint::gradient(IN * 2.0, OUT * 2.0, [RED, BLUE]));
    for (i, color) in ramp.into_iter().enumerate() {
        let want = bytes(RED.lerp(BLUE, i as f32 / 4.0));
        assert!(off(color, want) < 3, "{color:?}, {want:?}");
    }
    // those that are left have the last one
    let own = shown(Paint::per_point([RED, GREEN, YELLOW]));
    let want = [RED, GREEN, YELLOW, YELLOW, YELLOW].map(bytes);
    for (color, want) in own.into_iter().zip(want) {
        assert!(off(color, want) < 2, "{color:?}, {want:?}");
    }
}

#[test]
fn dots_that_make_no_sense_are_not_drawn() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        for radius in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            sc.add(Dots::new([ORIGIN]).radius(radius));
        }
        sc.add(Dots::new([ORIGIN]).radius(20.0).fill(WHITE, f32::NAN));
        sc.add(Dots::new(Vec::<Vec3>::new()).radius(20.0));
        // one behind the camera and some nowhere, with one that is right
        let nan = Vec3::splat(f32::NAN);
        let points = [
            nan,
            OUT * 50.0,
            RIGHT * f32::INFINITY,
            RIGHT * 3.0,
            UP * 1e38,
        ];
        let paint = Paint::per_point([RED, RED, RED, GREEN, RED]);
        sc.add(Dots::new(points).radius(40.0).fill(paint, 1.0));
        look(sc, (0.0, 0.0, 50.0));
    });
    let img = render(gpu, &tl, 0.0);
    let cam = tl.frame_at(0.0).unwrap().camera;
    assert!(off(pixel(&img, &cam, RIGHT * 3.0).unwrap(), bytes(GREEN)) < 2);
    assert_eq!(pixel(&img, &cam, ORIGIN).unwrap(), bytes(BACKGROUND));
    let red = img.rgba.chunks_exact(4).filter(|p| p[0] > 100);
    assert_eq!(red.count(), 0);
}

/// One larger than the frame covers it, whatever its size.
#[test]
fn huge_dots_cover_the_frame() {
    let Some(gpu) = common::gpu() else { return };
    for radius in [3000.0, 1e9, f32::MAX] {
        for fov in [0.0, 50.0] {
            let tl = scene(|sc| {
                sc.add(Dots::new([ORIGIN]).radius(radius));
                look(sc, (10.0, 40.0, fov));
            });
            let img = render(gpu, &tl, 0.0);
            assert!(img.rgba.iter().all(|v| *v == 255), "{radius}, {fov}");
        }
    }
}

#[test]
fn dots_can_be_fixed_or_face_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    let dots = || Dots::new([ORIGIN, RIGHT]).radius(30.0).fill(YELLOW, 1.0);
    let tl = scene(|sc| {
        sc.add(Sphere::new(1.5).fill(BLUE, 1.0));
        sc.add(dots().fixed());
        let mut far = dots().build();
        far.root_mut().shift(OUT * 3.0);
        sc.add(far.facing());
        look(sc, (30.0, 60.0, 0.0));
    });
    let img = render(gpu, &tl, 0.0);
    // these turn around the middle of both
    let middle = OUT * 3.0 + RIGHT / 2.0;
    let camera = tl.frame_at(0.0).unwrap().camera;
    let middle = camera.project(middle).unwrap().truncate();
    let half = Vec2::X / 2.0;
    for p in [Vec2::ZERO, Vec2::X, middle - half, middle + half] {
        // on the screen, as they are from the front
        let around = [Vec2::X, Vec2::NEG_X].map(|d| place(&img, p + d * 0.1).unwrap());
        for [column, row] in around {
            assert!(off(at(&img, column, row), bytes(YELLOW)) < 3, "{p}");
        }
    }
}

#[test]
fn dots_and_flat_items_go_by_distance() {
    let Some(gpu) = common::gpu() else { return };
    for (z, over) in [(-1.0, false), (1.0, true)] {
        for first in [true, false] {
            let tl = scene(|sc| {
                let dots = Dots::new([OUT * z]).radius(60.0).fill(YELLOW, 1.0);
                let square = Square::new(3.0).fill(BLUE, 1.0);
                if first {
                    sc.add(dots);
                    sc.add(square);
                } else {
                    sc.add(square);
                    sc.add(dots);
                }
                look(sc, (20.0, 30.0, 40.0));
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let [r, _, b] = pixel(&img, &cam, OUT * z).unwrap();
            assert_eq!(r > b, over, "{z}, {first}");
        }
    }
}

#[test]
fn golden_dots() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        // on a sphere, by their height, and those of the other side are hidden
        let count = 300;
        let shell = (0..count).map(|i| {
            let up = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
            direction(i as f32 * 2.399_963, up.asin()) * 1.8
        });
        let left = Vec3::new(-2.6, 0.0, 0.0);
        let ball = Sphere::new(1.8).fill(BLUE_E, 1.0).build();
        sc.add(ball.shift(left));
        let colors = Paint::gradient(IN * 1.8, OUT * 1.8, [YELLOW, RED]);
        let shell = shell.map(|p| p + left);
        sc.add(Dots::new(shell).radius(14.0).fill(colors, 1.0));
        // a helix around a line, one color each
        let helix: Vec<Vec3> = (0..90)
            .map(|i| {
                let t = i as f32 / 89.0;
                let (y, x) = (t * 4.0 * TAU).sin_cos();
                Vec3::new(2.8 + 1.2 * x, 1.2 * y, 4.0 * t - 2.0)
            })
            .collect();
        let colors = (0..90).map(|i| Color::from_hsv(i as f32 * 4.0, 0.7, 1.0));
        sc.add(Line::new(helix[0].with_x(2.8), Vec3::new(2.8, 0.0, 2.0)).stroke(WHITE, 8.0));
        sc.add(
            Dots::new(helix)
                .radius(30.0)
                .fill(Paint::per_point(colors), 0.8),
        );
        look(sc, (20.0, 65.0, 40.0));
    });
    check_golden("dots", &render(gpu, &tl, 0.0));
}
