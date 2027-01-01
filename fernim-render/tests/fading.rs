//! What is solid fades as a whole: nothing of it is seen through the rest.

mod common;

use common::{at, look, off, pixel, render, scene};
use fernim_core::anim::Clear;
use fernim_core::prelude::*;
use fernim_core::scene::Inset;
use fernim_render::{GpuContext, Image};

fn decoded(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(c: f32) -> u8 {
    let c = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// Whether the pixels of `img` have this much of those of `with`, and the rest of `without`. It
/// may not be so in a couple of them: on the screen the triangles of an opaque mesh are sorted,
/// which is not exact at an edge.
#[track_caller]
fn is_between(img: &Image, without: &Image, with: &Image, k: f32) {
    let (mut changed, mut wrong) = (0, Vec::new());
    for row in 0..img.height as usize {
        for column in 0..img.width as usize {
            let [now, a, b] = [img, without, with].map(|img| at(img, column, row));
            let want =
                std::array::from_fn(|i| encoded(decoded(a[i]) * (1.0 - k) + decoded(b[i]) * k));
            if off(now, want) > 3 {
                wrong.push((column, row, now, want));
            }
            changed += usize::from(a != b);
        }
    }
    assert!(changed > 1000, "{changed}");
    assert!(
        wrong.len() <= 2,
        "{} with {k}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(9)]
    );
}

const VIEWS: [(f32, f32, f32); 3] = [(0.0, 0.0, 0.0), (30.0, 65.0, 0.0), (200.0, 50.0, 40.0)];

fn stripes() -> Paint {
    Paint::per_point((0..65 * 33).map(|i| if i % 65 / 8 % 2 == 0 { BLUE } else { YELLOW }))
}

/// A ball with stripes in a ring that goes through a cube.
fn solids() -> VItem {
    let mut cube = Cube(1.2).fill(GREEN, 1.0).build();
    cube.root_mut().shift(LEFT * 1.5);
    let ball = Sphere(1.0).resolution(64, 32).fill(stripes(), 1.0);
    vgroup![ball, Torus(1.6, 0.3).fill(RED, 1.0), cube]
}

/// Something that stays, partly behind what fades from wherever it is seen.
fn around(sc: &mut Scene) {
    let cam = sc.camera();
    let mut cube = Cube(1.0).fill(PURPLE, 1.0).build();
    cube.root_mut()
        .shift(sc.get(cam).rotation() * Vec3::new(0.9, 0.7, -1.5));
    sc.add(cube);
}

/// Plays what `f` does for a second, and compares it with how it is before and after.
#[track_caller]
fn check(gpu: &GpuContext, view: (f32, f32, f32), f: impl FnOnce(&mut Scene)) {
    let tl = scene(|sc| {
        look(sc, view);
        around(sc);
        f(sc);
        assert_eq!(sc.time(), 2.0);
        sc.wait(1.0);
    });
    let [before, after] = [0.5, 2.5].map(|t| render(gpu, &tl, t));
    for k in [0.1, 0.5, 0.9] {
        is_between(&render(gpu, &tl, 1.0 + k), &before, &after, k);
    }
}

#[test]
fn solids_come_in_as_one() {
    let Some(gpu) = common::gpu() else { return };
    for view in VIEWS {
        check(gpu, view, |sc| {
            let v = solids().on(sc);
            sc.wait(1.0);
            sc.play(FadeIn(v).rate(linear));
        });
        // three items that fade at once are the same as one
        check(gpu, view, |sc| {
            let parts = solids().children.into_iter().map(|v| v.on(sc));
            let parts: Vec<_> = parts.collect();
            sc.wait(1.0);
            sc.play(FadeIn(parts).rate(linear));
        });
    }
}

#[test]
fn solids_go_away_as_one() {
    let Some(gpu) = common::gpu() else { return };
    for view in VIEWS {
        check(gpu, view, |sc| {
            let v = sc.add(solids());
            sc.wait(1.0);
            sc.play(FadeOut(v).rate(linear));
        });
        check(gpu, view, |sc| {
            let v = sc.add(solids());
            sc.wait(1.0);
            sc.play(v.anim().opacity(0.0).rate(linear));
        });
    }
    let tl = scene(|sc| {
        look(sc, VIEWS[1]);
        sc.add(solids());
        sc.wait(1.0);
        sc.play(Clear().duration(1.0).rate(linear));
        sc.wait(1.0);
    });
    let [before, after] = [0.5, 2.5].map(|t| render(gpu, &tl, t));
    is_between(&render(gpu, &tl, 1.5), &before, &after, 0.5);
}

#[test]
fn also_on_the_screen_and_facing_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    // one from another side, as the camera does not change it: there the last one is over the rest
    let mut turned = Torus(1.2, 0.5).fill(RED, 1.0).build();
    turned.root_mut().rotate_axis(1.0, UR.normalize(), ORIGIN);
    for view in VIEWS {
        check(gpu, view, |sc| {
            let v = turned.clone().fixed().on(sc);
            sc.wait(1.0);
            sc.play(FadeIn(v).rate(linear));
        });
        check(gpu, view, |sc| {
            let v = turned.clone().facing().on(sc);
            sc.wait(1.0);
            sc.play(FadeIn(v).rate(linear));
        });
    }
}

/// The far side of what is drawn on a ball that fades is not seen, whichever was added first.
#[test]
fn what_fades_with_a_solid_is_hidden_by_it() {
    let Some(gpu) = common::gpu() else { return };
    let meridians = || {
        let lines = (0..8).map(|i| {
            let (sin, cos) = (TAU * (i as f32 + 0.5) / 8.0).sin_cos();
            let line = ParametricFunction(move |t| {
                let a = (t - 0.5) * PI;
                Vec3::new(a.cos() * cos, a.cos() * sin, a.sin()) * 2.0
            });
            line.stroke(WHITE, 6.0).build()
        });
        VItem::group(lines.collect())
    };
    for view in [(10.0, 80.0, 0.0), (12.0, 80.0, 30.0)] {
        for order in 0..3 {
            let tl = |with_lines: bool| {
                scene(|sc| {
                    look(sc, view);
                    let ball = Sphere(2.0).fill(BLUE, 1.0).build();
                    let lines = if with_lines {
                        meridians()
                    } else {
                        VItem::empty()
                    };
                    let all = match order {
                        0 => vec![ball, lines],
                        1 => vec![lines, ball],
                        _ => vec![vgroup![lines, ball]],
                    };
                    let all: Vec<_> = all.into_iter().map(|v| v.on(sc)).collect();
                    sc.play(FadeIn(all).rate(linear));
                })
            };
            let (bare, with) = (tl(false), tl(true));
            for t in [0.2, 0.5, 0.8] {
                let [bare, with] = [&bare, &with].map(|tl| render(gpu, tl, t));
                let cam = tl(true).frame_at(t).unwrap().camera;
                let eye = cam.rotation() * OUT;
                let (mut near, mut far) = (0, 0);
                for i in 0..8 {
                    let (sin, cos) = (TAU * (i as f32 + 0.5) / 8.0).sin_cos();
                    for j in -4..=4 {
                        let a = j as f32 * 0.25 + 0.05;
                        let p = Vec3::new(a.cos() * cos, a.cos() * sin, a.sin()) * 2.0;
                        let changes = pixel(&bare, &cam, p) != pixel(&with, &cam, p);
                        match p.dot(eye) {
                            d if d > 0.4 => {
                                assert!(changes, "{p} at {t}, {order}");
                                near += 1;
                            }
                            d if d < -0.8 && !changes => far += 1,
                            _ => {}
                        }
                    }
                }
                assert!(near > 20 && far > 15, "{near} {far}");
            }
        }
    }
}

/// What does not fade is not cut by a solid of which there is almost nothing yet.
#[test]
fn what_stays_is_seen_through_what_fades() {
    let Some(gpu) = common::gpu() else { return };
    for ring_first in [true, false] {
        let tl = scene(|sc| {
            look(sc, (0.0, 60.0, 0.0));
            let ring = Circle(2.4).stroke(YELLOW, 10.0).build();
            let ball = Sphere(1.8).fill(BLUE, 1.0).build();
            let ball = if ring_first {
                sc.add(ring);
                ball.on(sc)
            } else {
                let ball = ball.on(sc);
                sc.add(ring);
                ball
            };
            sc.play(FadeIn(ball).rate(linear));
        });
        let img = render(gpu, &tl, 0.02);
        let cam = tl.frame_at(0.02).unwrap().camera;
        for i in 0..24 {
            let (sin, cos) = (TAU * i as f32 / 24.0).sin_cos();
            let p = Vec3::new(cos, sin, 0.0) * 2.4;
            let [r, g, b] = pixel(&img, &cam, p).unwrap();
            assert!(r > 200 && g > 180 && b < 120, "{r} {g} {b} at {p}");
        }
    }
}

/// The middle of what `f` makes of a ball with these colors, that of its far side first.
fn middle(
    gpu: &GpuContext,
    (far, opacity): (Color, f32),
    f: impl FnOnce(&mut Scene, Sphere),
) -> [u8; 3] {
    let tl = scene(|sc| {
        let paint = Paint::gradient(IN * 0.1, OUT * 0.1, [far, BLUE]);
        f(sc, Sphere(2.0).fill(paint, opacity));
        sc.wait(1.0);
    });
    at(&render(gpu, &tl, 0.5), 160, 90)
}

/// What is made to be seen through still is, also while it fades.
#[test]
fn a_translucent_ball_shows_its_two_sides() {
    let Some(gpu) = common::gpu() else { return };
    let glass = |far| {
        middle(gpu, (far, 0.6), |sc, ball| {
            let ball = ball.on(sc);
            sc.play(FadeIn(ball).rate(linear));
        })
    };
    assert!(off(glass(RED), glass(GREEN)) > 20);
}

#[test]
fn a_ball_in_an_inset_that_fades_shows_only_one() {
    let Some(gpu) = common::gpu() else { return };
    let inside = |far| {
        middle(gpu, (far, 1.0), |sc, ball| {
            sc.add(ball.shift(RIGHT * 20.0));
            let inset = Inset(6.0, 5.0).look_at(RIGHT * 20.0, 5.0).on(sc);
            sc.play(FadeIn(inset).rate(linear));
        })
    };
    assert_eq!(inside(RED), inside(GREEN));
    assert!(inside(RED)[2] > 80, "{:?}", inside(RED));
}
