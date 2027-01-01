//! Surfaces and other triangle meshes, read from pixels.

mod common;

use common::{at, bytes, check_golden, large, off, render, scene};
use fernim_core::item::MeshTopology;
use fernim_core::prelude::*;
use fernim_render::{Image, RenderOptions, Renderer};
use fernim_text::Text;
use std::sync::Arc as Shared;

/// The column and the row where a place of the frame is.
fn place(img: &Image, p: Vec2) -> [usize; 2] {
    let px = 8.0 / img.height as f32;
    let column = (img.width as f32 / 2.0 + p.x / px).floor();
    let row = (img.height as f32 / 2.0 - p.y / px).floor();
    [column as usize, row as usize]
}

/// The pixel where the point `p` of the scene is seen.
fn pixel(img: &Image, cam: &Camera, p: Vec3) -> [u8; 3] {
    let [column, row] = place(img, cam.project(p).expect("it is seen").truncate());
    at(img, column, row)
}

#[track_caller]
fn near(a: [u8; 3], b: [u8; 3], most: u8) {
    assert!(off(a, b) <= most, "{a:?} is not {b:?}");
}

fn decoded(c: u8) -> f32 {
    fernim_render::srgb_to_linear(f32::from(c) / 255.0)
}

fn encoded(c: f32) -> u8 {
    (fernim_render::linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0).round() as u8
}

/// `c` under the default light, where the normal is this in the axes of the camera.
fn lit(c: Color, normal: Vec3) -> [u8; 3] {
    let light = Vec3::new(-0.3, 0.4, 1.0).normalize();
    let k = 0.35 + 0.65 * normal.normalize().dot(light).max(0.0);
    bytes(c).map(|c| encoded(decoded(c) * k))
}

const BG: Color = BACKGROUND;

/// Seen from `theta`, `phi` with this field of view, in degrees.
fn look(sc: &mut Scene, theta: f32, phi: f32, fov: f32) {
    let cam = sc.camera();
    sc.set(cam, |c| {
        (c.theta, c.phi, c.fov) = (theta * DEGREES, phi * DEGREES, fov * DEGREES);
    });
}

const VIEWS: [(f32, f32, f32); 6] = [
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 50.0),
    (30.0, 60.0, 0.0),
    (-110.0, 75.0, 40.0),
    (200.0, 88.0, 0.0),
    (75.0, 130.0, 60.0),
];

fn flat(side: f32, color: Color, at: Vec3) -> VItem {
    let mut v = Square::new(side)
        .fill(color, 1.0)
        .stroke(color, 0.0)
        .build();
    v.root_mut().shift(at);
    v
}

/// A mesh of `n` by `n` cells on the XY plane.
fn sheet(side: f32, n: usize) -> Surface {
    Surface::new(move |u, v| Vec3::new(u - 0.5, v - 0.5, 0.0) * side).resolution(n, n)
}

#[test]
fn sphere_has_no_seam() {
    let Some(gpu) = common::gpu() else { return };
    for (nu, nv) in [(64, 32), (16, 8)] {
        // the seam goes across the middle, and each pole is somewhat inside
        let tl = large(|sc| {
            let mut ball = Sphere::new(3.0).resolution(nu, nv).fill(WHITE, 1.0).build();
            ball.root_mut().rotate_axis(-PI / 2.0, UP, ORIGIN);
            ball.root_mut().rotate_axis(0.5, UP, ORIGIN);
            sc.add(ball.clone());
            sc.wait(1.0);
        });
        let img = render(gpu, &tl, 0.0);
        for column in (560..=1360).step_by(20) {
            let rows = [536, 538, 541, 543].map(|row| at(&img, column, row)[0]);
            // the light changes little by little, and here it is the same
            let across = i32::from(rows[1]) - i32::from(rows[2]);
            assert!(across.abs() < 2, "{nu}: {rows:?} at {column}");
        }
        // nothing is darker than what the light gives far from it
        let dark = encoded(0.35);
        let (mut least, mut count) = (255, 0);
        for row in (540 - 380..540 + 380).step_by(3) {
            for column in (960 - 380..960 + 380).step_by(3) {
                let (x, y) = (column as f32 - 960.0, row as f32 - 540.0);
                if x.hypot(y) < 370.0 {
                    let now = at(&img, column, row);
                    least = least.min(now[0]);
                    count += 1;
                    let beside = at(&img, column + 1, row);
                    assert!(off(now, beside) < 6, "{nu}: {now:?} {beside:?}");
                }
            }
        }
        assert!(count > 1000 && least >= dark, "{least} is less than {dark}");
    }
}

#[test]
fn light_follows_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in VIEWS {
        let tl = scene(|sc| {
            sc.add(Sphere::new(2.0).fill(RED, 1.0));
            look(sc, theta, phi, fov);
        });
        let img = render(gpu, &tl, 0.0);
        let cam = tl.frame_at(0.0).unwrap().camera;
        let axes = cam.rotation();
        for n in [
            OUT,
            Vec3::new(-0.3, 0.4, 1.0),
            Vec3::new(0.5, 0.0, 0.8),
            Vec3::new(0.1, -0.7, 0.6),
        ] {
            let n = n.normalize();
            let seen = pixel(&img, &cam, axes * n * 2.0);
            near(seen, lit(RED, n), 4);
        }
    }
}

#[test]
fn the_light_of_the_scene_is_used() {
    let Some(gpu) = common::gpu() else { return };
    let color = |ambient: f32, directional: f32| {
        let mut sc = Scene::new(SceneConfig {
            width: 320,
            height: 180,
            light: Light::new(ambient, directional),
            ..SceneConfig::default()
        });
        sc.add(sheet(2.0, 1).fill(RED, 1.0));
        let img = render(gpu, &sc.finish(), 0.0);
        pixel(&img, &Camera::default(), ORIGIN)
    };
    near(color(1.0, 0.0), bytes(RED), 1);
    near(color(0.35, 0.65), lit(RED, OUT), 1);
    near(color(-1.0, f32::NAN), [0; 3], 0);
    near(
        color(0.5, f32::NEG_INFINITY),
        bytes(RED).map(|c| encoded(decoded(c) * 0.5)),
        1,
    );
    near(color(f32::INFINITY, 0.0), [255; 3], 0);
}

#[test]
fn both_sides_are_lit() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi) in [(0.0, 0.0), (0.0, 180.0), (40.0, 50.0), (40.0, 230.0)] {
        let tl = scene(|sc| {
            sc.add(sheet(3.0, 2).fill(GREEN, 1.0));
            look(sc, theta, phi, 0.0);
        });
        let cam = tl.frame_at(0.0).unwrap().camera;
        let n = cam.rotation().transpose() * OUT;
        let img = render(gpu, &tl, 0.0);
        near(pixel(&img, &cam, ORIGIN), lit(GREEN, n * n.z.signum()), 1);
    }
}

#[test]
fn a_deformed_surface_is_lit_right() {
    let Some(gpu) = common::gpu() else { return };
    let bend = |p: Vec3| Vec3::new(p.x, p.y, (1.5 * p.x).sin() * p.y.cos());
    let show = |v: VItem| {
        let tl = scene(|sc| {
            sc.add(v);
            look(sc, 30.0, 50.0, 30.0);
        });
        render(gpu, &tl, 0.0)
    };
    let mut bent = sheet(5.0, 24).build();
    let flat = show(bent.clone());
    bent.apply_fn(&bend);
    let built = Surface::new(move |u, v| bend(Vec3::new(u - 0.5, v - 0.5, 0.0) * 5.0));
    let (bent, built) = (show(bent), show(built.resolution(24, 24).build()));
    assert!(bent.rgba != flat.rgba);
    assert!(bent.rgba == built.rgba);
}

#[test]
fn create_uncovers_what_is_already_lit() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let hill = Surface::new(|u, v| Vec3::new(u, v, (-u * u - v * v).exp()))
            .u_range(-3.0..=3.0)
            .v_range(-3.0..=3.0)
            .resolution(12, 12);
        let hill = sc.add_hidden(hill);
        sc.play(Create::new(hill).rate(linear));
    });
    let (half, whole) = (render(gpu, &tl, 0.5), render(gpu, &tl, 1.0));
    let cam = Camera::default();
    for x in [-2.0, -0.5, 0.3, 2.0] {
        for y in [-2.5, -1.0, -0.2] {
            let p = Vec3::new(x, y, 0.0);
            assert_ne!(pixel(&half, &cam, p), bytes(BG));
            assert_eq!(pixel(&half, &cam, p), pixel(&whole, &cam, p));
            assert_eq!(pixel(&half, &cam, p.with_y(-y)), bytes(BG));
        }
    }
}

/// Whether a ball at the origin hides `p`. `None` if it almost does or almost does not.
fn hides(cam: &Camera, radius: f32, p: Vec3) -> Option<bool> {
    let toward = if cam.fov > 0.0 {
        let eye = cam.focus + cam.rotation() * OUT * (cam.height / 2.0 / (cam.fov / 2.0).tan());
        eye - p
    } else {
        cam.rotation() * OUT * 100.0
    };
    let dir = toward.normalize();
    let nearest = p + dir * (-p.dot(dir)).max(0.0);
    let away = nearest.length() / radius;
    ((away - 1.0).abs() > 0.06).then_some(away < 1.0)
}

#[test]
fn a_curve_goes_behind_a_sphere() {
    let Some(gpu) = common::gpu() else { return };
    let helix = |t: f32| Vec3::new(1.9 * (6.0 * t).cos(), 1.9 * (6.0 * t).sin(), 2.2 * t);
    for (theta, phi, fov) in VIEWS {
        // the order in which they are added does not matter
        for first in [false, true] {
            let tl = scene(|sc| {
                let curve = ParametricFunction::new(helix)
                    .t_range(-1.0..=1.0)
                    .samples(201)
                    .stroke(YELLOW, 14.0);
                let ball = Sphere::new(1.5).fill(BLUE, 1.0);
                if first {
                    sc.add(ball);
                    sc.add(curve);
                } else {
                    sc.add(curve);
                    sc.add(ball);
                }
                look(sc, theta, phi, fov);
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let is_yellow = |p| {
                let [r, _, b] = pixel(&img, &cam, p);
                r > b
            };
            let (mut hidden, mut seen) = (0, 0);
            for i in 0..=100 {
                let p = helix(i as f32 / 50.0 - 1.0);
                let Some(is_hidden) = hides(&cam, 1.5, p) else {
                    continue;
                };
                // another turn of it may be in front
                let at = |p| cam.project(p).unwrap().truncate();
                let mut others = (0..=400).map(|i| helix(i as f32 / 200.0 - 1.0));
                if is_hidden
                    && others
                        .any(|q| at(q).distance(at(p)) < 0.2 && hides(&cam, 1.5, q) != Some(true))
                {
                    continue;
                }
                assert_eq!(is_yellow(p), !is_hidden, "{p} from {theta}, {phi}, {fov}");
                hidden += usize::from(is_hidden);
                seen += usize::from(!is_hidden);
            }
            assert!(seen > 20, "{seen}");
            assert!(hidden > 5 || phi < 20.0, "{hidden} from {theta}, {phi}");
        }
    }
}

/// The unit vector at this longitude and latitude.
fn direction(u: f32, v: f32) -> Vec3 {
    Vec3::new(u.cos() * v.cos(), u.sin() * v.cos(), v.sin())
}

#[test]
fn curves_drawn_on_a_sphere_are_seen() {
    let Some(gpu) = common::gpu() else { return };
    let parallel = |t: f32| direction(TAU * t, 0.6) * 2.5;
    let equator = |t: f32| direction(TAU * t, 0.0) * 2.5;
    let meridian = |t: f32| direction(0.4, TAU * t) * 2.5;
    let curves: [&dyn Fn(f32) -> Vec3; 3] = [&parallel, &equator, &meridian];
    for (theta, phi, fov) in VIEWS {
        for (nu, nv, width) in [(64, 32, 4.0), (100, 50, 4.0), (64, 32, 6.0)] {
            let tl = large(|sc| {
                let curve = move |f: fn(f32) -> Vec3| {
                    ParametricFunction::new(f)
                        .t_range(0.0..=1.0)
                        .samples(101)
                        .stroke(YELLOW, width)
                };
                sc.add(curve(|t| direction(TAU * t, 0.6) * 2.5));
                sc.add(curve(|t| direction(TAU * t, 0.0) * 2.5));
                sc.add(curve(|t| direction(0.4, TAU * t) * 2.5));
                sc.add(Sphere::new(2.5).resolution(nu, nv).fill(BLUE, 1.0));
                look(sc, theta, phi, fov);
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let eye = cam.rotation()
                * OUT
                * if fov > 0.0 {
                    4.0 / (cam.fov / 2.0).tan()
                } else {
                    1e4
                };
            let (mut seen, mut hidden) = (0, 0);
            for f in curves {
                for i in 0..200 {
                    let p = f((i as f32 + 0.5) / 200.0);
                    let facing = (eye - p).normalize().dot(p.normalize());
                    let look = |p: Vec3| cam.project(p).unwrap().truncate();
                    let here = look(p);
                    if facing > 0.12 {
                        // all its width, but for the pixels at the sides
                        let along = look(f((i as f32 + 0.51) / 200.0)) - here;
                        let across = along.normalize_or_zero().perp() * 8.0 / 1080.0;
                        for side in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                            let side = side * (width / 2.0 - 1.3);
                            let [column, row] = place(&img, here + across * side);
                            let color = at(&img, column, row);
                            let what = format!("{side} px off {p} from {theta}, {phi}, {fov}");
                            assert!(off(color, bytes(YELLOW)) < 40, "{color:?} {what}");
                        }
                        seen += 1;
                    } else if facing < -0.12 && {
                        // none of those that are seen is there
                        let mut others = curves
                            .iter()
                            .flat_map(|f| (0..400).map(|i| f(i as f32 / 400.0)));
                        others.all(|q| {
                            (eye - q).normalize().dot(q.normalize()) < -0.05
                                || look(q).distance(here) > 0.06
                        })
                    } {
                        let color = pixel(&img, &cam, p);
                        assert!(color[2] > color[0], "{p} from {theta}, {phi}, {fov}");
                        hidden += 1;
                    }
                }
            }
            assert!(
                seen > 100 && (hidden > 50 || phi == 0.0),
                "{seen}, {hidden}"
            );
        }
    }
}

#[test]
fn what_is_just_behind_a_surface_is_hidden() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in VIEWS {
        let mut count = 0;
        for depth in [0.06, 0.3] {
            let tl = large(|sc| {
                sc.add(Sphere::new(2.5).fill(BLUE, 1.0));
                look(sc, theta, phi, fov);
                let cam = sc.camera();
                let toward = sc.get(cam).rotation() * OUT;
                for u in 0..8 {
                    for v in [-1.2, -0.5, 0.0, 0.5, 1.2] {
                        // tangent to it, but inside
                        let n = direction(u as f32 * TAU / 8.0, v);
                        if n.dot(toward).abs() < 0.4 {
                            continue; // it almost sticks out
                        }
                        let mut disc = Circle::new(0.25)
                            .fill(YELLOW, 1.0)
                            .stroke(YELLOW, 4.0)
                            .build();
                        let turn = glam::Quat::from_rotation_arc(OUT, n);
                        disc.apply_fn(&|p| turn * p + n * (2.5 - depth));
                        sc.add(disc);
                    }
                }
            });
            let img = render(gpu, &tl, 0.0);
            let middle = (0..img.height as usize).step_by(4);
            for row in middle {
                for column in (0..img.width as usize).step_by(4) {
                    let [r, _, b] = at(&img, column, row);
                    // within the outline, that is less than a pixel off
                    assert!(
                        b >= r,
                        "{column}, {row} from {theta}, {phi}, {fov}: {r}, {b}"
                    );
                    count += 1;
                }
            }
        }
        assert!(count > 1000);
    }
}

#[test]
fn thick_strokes_lie_on_a_plane() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in [(0.0, 0.0, 0.0), (35.0, 55.0, 0.0), (35.0, 70.0, 45.0)] {
        let tl = large(|sc| {
            sc.add(sheet(6.0, 7).fill(BLUE, 1.0));
            sc.add(Circle::new(2.0).stroke(YELLOW, 40.0));
            sc.add(Line::new(LEFT * 2.5 + DOWN, RIGHT * 2.5 + UP).stroke(YELLOW, 40.0));
            look(sc, theta, phi, fov);
        });
        let img = render(gpu, &tl, 0.0);
        let cam = tl.frame_at(0.0).unwrap().camera;
        let look = |p: Vec3| cam.project(p).unwrap().truncate();
        for i in 0..60 {
            let a = i as f32 * TAU / 60.0;
            let [p, q] = [a, a + 1e-2].map(|a| look(direction(a, 0.0) * 2.0));
            let across = (q - p).normalize().perp() * 8.0 / 1080.0;
            for side in [-17.0, -8.0, 0.0, 8.0, 17.0] {
                let [column, row] = place(&img, p + across * side);
                let color = at(&img, column, row);
                assert!(
                    off(color, bytes(YELLOW)) < 6,
                    "{color:?} at {i}, {side} from {phi}"
                );
            }
        }
    }
}

#[test]
fn curves_drawn_in_a_bowl_are_seen() {
    let Some(gpu) = common::gpu() else { return };
    // there the triangles are nearer than the surface
    let bowl = |x: f32, y: f32| Vec3::new(x, y, 0.3 * (x * x + y * y));
    for (theta, phi, fov) in [(0.0, 0.0, 0.0), (0.0, 0.0, 50.0), (20.0, 40.0, 30.0)] {
        let tl = large(|sc| {
            let surface = Surface::new(move |u, v| bowl(4.0 * u - 2.0, 4.0 * v - 2.0));
            sc.add(surface.resolution(16, 16).fill(BLUE, 1.0));
            let curve = ParametricFunction::new(move |t| bowl(t, 0.11))
                .t_range(-1.5..=1.5)
                .samples(61);
            sc.add(curve.stroke(YELLOW, 4.0));
            look(sc, theta, phi, fov);
        });
        let img = render(gpu, &tl, 0.0);
        let cam = tl.frame_at(0.0).unwrap().camera;
        for i in 0..100 {
            let color = pixel(&img, &cam, bowl(i as f32 / 50.0 - 1.0, 0.11));
            assert!(
                off(color, bytes(YELLOW)) < 40,
                "{color:?} at {i} from {phi}, {fov}"
            );
        }
    }
}

/// [`look`] at `focus` from this many times nearer.
fn zoom(sc: &mut Scene, (theta, phi, fov): (f32, f32, f32), focus: Vec3, times: f32) {
    look(sc, theta, phi, fov);
    let cam = sc.camera();
    sc.set(cam, |c| (c.focus, c.height) = (focus, 8.0 / times));
}

/// How many of these points, among those in the frame, are not `color`.
fn missing(img: &Image, cam: &Camera, color: Color, points: impl Iterator<Item = Vec3>) -> usize {
    let mut count = 0;
    let points: Vec<Vec2> = points
        .filter_map(|p| Some(cam.project(p)?.truncate()))
        .filter(|p| p.x.abs() < 7.0 && p.y.abs() < 3.9)
        .collect();
    assert!(points.len() > 20, "{}", points.len());
    for p in points {
        let [column, row] = place(img, p);
        count += usize::from(off(at(img, column, row), bytes(color)) >= 40);
    }
    count
}

/// A mesh is as far from the surface it stands for from near as from afar.
#[test]
fn curves_in_a_bowl_are_seen_from_near() {
    let Some(gpu) = common::gpu() else { return };
    // curvature, half of the side and cells: the last ones are larger or coarser
    for (bend, side, cells) in [
        (0.3, 2.0, 32),
        (0.3, 2.0, 16),
        (0.1, 8.0, 32),
        (0.3, 2.0, 8),
    ] {
        let bowl = move |x: f32, y: f32| Vec3::new(x, y, bend * (x * x + y * y));
        for view in [
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 50.0),
            (20.0, 40.0, 0.0),
            (20.0, 40.0, 30.0),
        ] {
            for times in [1.0, 5.0, 20.0, 100.0] {
                if cells == 8 && times > 20.0 {
                    // the camera may be much nearer than the size of a cell
                    continue;
                }
                let tl = large(|sc| {
                    let range = 2.0 * side;
                    let surface =
                        Surface::new(move |u, v| bowl(range * u - side, range * v - side));
                    sc.add(surface.resolution(cells, cells).fill(BLUE, 1.0));
                    let curve = ParametricFunction::new(move |t| bowl(t, 0.11));
                    sc.add(curve.t_range(-1.5..=1.5).samples(301).stroke(YELLOW, 4.0));
                    zoom(sc, view, bowl(0.3, 0.11), times);
                });
                let img = render(gpu, &tl, 0.0);
                let cam = tl.frame_at(0.0).unwrap().camera;
                let points = (-100..100).map(|i| bowl(0.3 + i as f32 / 100.0 / times, 0.11));
                let missing = missing(&img, &cam, YELLOW, points);
                assert_eq!(missing, 0, "{bend}, {cells} cells, {view:?}, {times}");
            }
        }
    }
}

#[test]
fn curves_on_a_sphere_are_seen_from_near() {
    let Some(gpu) = common::gpu() else { return };
    let curve = |t: f32| direction(TAU * t, 0.6) * 2.5;
    for view in VIEWS {
        let toward = {
            let mut cam = Camera::default();
            (cam.theta, cam.phi) = (view.0 * DEGREES, view.1 * DEGREES);
            cam.rotation() * OUT
        };
        // where it is seen from the front, and where it is steep
        for steep in [1.0, 0.3] {
            let facing = |i: &i32| (curve(*i as f32 / 60.0).dot(toward) / 2.5 - steep).abs();
            let best = (0..60)
                .min_by(|a, b| facing(a).total_cmp(&facing(b)))
                .unwrap();
            if facing(&best) > 0.6 {
                continue;
            }
            let middle = best as f32 / 60.0;
            for times in [5.0, 20.0, 100.0] {
                let tl = large(|sc| {
                    let line = ParametricFunction::new(curve)
                        .t_range(0.0..=1.0)
                        .samples(501);
                    sc.add(line.stroke(YELLOW, 4.0));
                    sc.add(Sphere::new(2.5).fill(BLUE, 1.0));
                    zoom(sc, view, curve(middle), times);
                });
                let img = render(gpu, &tl, 0.0);
                let cam = tl.frame_at(0.0).unwrap().camera;
                let points = (-100..100).map(|i| curve(middle + i as f32 / 5000.0 / times));
                let missing = missing(&img, &cam, YELLOW, points);
                assert_eq!(missing, 0, "{view:?}, {steep}, {times}");
            }
        }
    }
}

/// The depths of a tilted plane are still told apart.
#[test]
fn a_line_on_a_plane_is_seen_from_very_near() {
    let Some(gpu) = common::gpu() else { return };
    for phi in [30.0, 70.0] {
        for times in [100.0, 1000.0] {
            let tl = large(|sc| {
                sc.add(sheet(4.0, 8).fill(BLUE, 1.0));
                let ends = (Vec3::new(-0.7, -1.1, 0.0), Vec3::new(0.7, 1.1, 0.0));
                sc.add(Line::new(ends.0, ends.1).stroke(YELLOW, 4.0));
                zoom(sc, (20.0, phi, 0.0), ORIGIN, times);
            });
            let img = render(gpu, &tl, 0.0);
            let cam = tl.frame_at(0.0).unwrap().camera;
            let points = (-100..100).map(|i| Vec3::new(0.7, 1.1, 0.0) * (i as f32 / 40.0 / times));
            let missing = missing(&img, &cam, YELLOW, points);
            assert_eq!(missing, 0, "{phi}, {times}");
        }
    }
}

/// The disc is parallel to the surface, and nothing else is in the frame.
#[test]
fn what_is_just_behind_a_surface_is_hidden_from_near() {
    let Some(gpu) = common::gpu() else { return };
    let bowl = |x: f32, y: f32| Vec3::new(x, y, 0.3 * (x * x + y * y));
    let hidden = |surface: VItem, p: Vec3, n: Vec3, view: (f32, f32, f32), times: f32| {
        let tl = large(|sc| {
            sc.add(surface);
            let mut disc = Circle::new(0.25)
                .fill(YELLOW, 1.0)
                .stroke(YELLOW, 4.0)
                .build();
            let turn = glam::Quat::from_rotation_arc(OUT, n);
            disc.apply_fn(&|q| turn * q + p - n * 0.06);
            sc.add(disc);
            zoom(sc, view, p, times);
        });
        let img = render(gpu, &tl, 0.0);
        let seen = img.rgba.chunks_exact(4).filter(|p| p[0] > p[2]).count();
        assert_eq!(seen, 0, "{p}, {view:?}, {times}");
    };
    for view in [
        (0.0, 0.0, 0.0),
        (0.0, 0.0, 50.0),
        (20.0, 40.0, 0.0),
        (20.0, 40.0, 30.0),
    ] {
        for times in [5.0, 20.0, 100.0] {
            for v in [1.4, 0.7] {
                let n = direction(-1.0, v);
                hidden(
                    Sphere::new(2.5).fill(BLUE, 1.0).build(),
                    n * 2.5,
                    n,
                    view,
                    times,
                );
            }
            for cells in [16, 32] {
                let surface = Surface::new(move |u, v| bowl(4.0 * u - 2.0, 4.0 * v - 2.0));
                let surface = surface.resolution(cells, cells).fill(BLUE, 1.0).build();
                let n = Vec3::new(-0.6 * 0.3, -0.6 * 0.11, 1.0).normalize();
                hidden(surface, bowl(0.3, 0.11), n, view, times);
            }
        }
    }
}

/// The corners of a box are not a sample of something round.
#[test]
fn what_is_just_behind_a_box_is_hidden() {
    let Some(gpu) = common::gpu() else { return };
    // it is seen from the inside: a face and four walls towards the camera
    let corners = |z: f32, side: f32| {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| Vec3::new(x * side, y * side, z))
    };
    let points = [corners(0.0, 1.0), corners(1.5, 1.0)].concat();
    let mut triangles = vec![[0, 1, 2], [0, 2, 3]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        triangles.extend([[i, i + 4, j + 4], [i, j + 4, j]]);
    }
    let topology = Shared::new(MeshTopology::new(8, triangles).unwrap());
    for times in [1.0, 5.0] {
        let tl = large(|sc| {
            let mut tray = VItem::mesh(points.clone(), topology.clone());
            tray.root_mut().fill(BLUE, 1.0);
            sc.add(tray);
            sc.add(flat(1.5, YELLOW, IN * 0.05));
            zoom(sc, (0.0, 0.0, 0.0), ORIGIN, times);
        });
        let img = render(gpu, &tl, 0.0);
        let seen = img.rgba.chunks_exact(4).filter(|p| p[0] > p[2]).count();
        assert_eq!(seen, 0, "{times}");
    }
}

/// An axis inside of an arrow is not seen over it, however thin the arrow is, and what is really
/// in front of it is.
#[test]
fn a_line_in_an_arrow_is_hidden() {
    let Some(gpu) = common::gpu() else { return };
    let mut looked = 0;
    for (theta, phi, fov) in VIEWS {
        for along in [RIGHT, UP, UR + OUT] {
            let mut camera = Camera::default();
            let tl = large(|sc| {
                look(sc, theta, phi, fov);
                camera = *sc.get(sc.camera());
                sc.add(Line::new(along * -3.0, along * 3.0).stroke(WHITE, 2.0));
                sc.add(Arrow3D::new(ORIGIN, along * 2.0).color(RED));
                // nearer to the camera
                let (p, out) = (along * 0.5, camera.rotation() * OUT);
                sc.add(
                    Dot::new(ORIGIN)
                        .color(BLUE)
                        .build()
                        .facing()
                        .shift(p + out * 0.2),
                );
            });
            let out = camera.rotation() * OUT;
            if out.cross(along.normalize()).length() < 0.4 {
                // from its end there is nothing to see
                continue;
            }
            looked += 1;
            let img = render(gpu, &tl, 0.0);
            for i in 9..17 {
                let [r, g, _] = pixel(&img, &camera, along * (i as f32 * 0.1));
                let is_red = f32::from(g) < 0.5 * f32::from(r);
                assert!(is_red, "{along} from {theta}, {phi}, {fov}: {i}, {r} {g}");
            }
            let dot = pixel(&img, &camera, along * 0.5 + out * 0.2);
            near(dot, bytes(BLUE), 2);
        }
    }
    assert!(looked > 12, "{looked}");
}

#[test]
fn a_facing_label_hides_behind_a_mesh() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in VIEWS {
        for (side, z_index, seen) in [(-1.0, 0, false), (1.0, 0, true), (-1.0, 1, true)] {
            let tl = scene(|sc| {
                look(sc, theta, phi, fov);
                let cam = sc.camera();
                let toward = sc.get(cam).rotation() * OUT;
                let mut label = Square::new(0.5)
                    .fill(YELLOW, 1.0)
                    .stroke(YELLOW, 0.0)
                    .build();
                label.root_mut().shift(toward * side * 2.0);
                label.z_index = z_index;
                sc.add(label.facing());
                sc.add(Sphere::new(1.5).fill(BLUE, 1.0));
            });
            let img = render(gpu, &tl, 0.0);
            let is_yellow = at(&img, 160, 90) == bytes(YELLOW);
            assert_eq!(is_yellow, seen, "at {side} from {theta}, {phi}, {fov}");
        }
    }
}

#[test]
fn each_layer_has_its_own_depth() {
    let Some(gpu) = common::gpu() else { return };
    let raised = |v: VItem, z_index| {
        let mut v = v;
        v.z_index = z_index;
        v
    };
    let tl = scene(|sc| {
        // behind the first ball, but over it, and in front of half of the second
        sc.add(Sphere::new(2.0).fill(BLUE, 1.0));
        sc.add(raised(flat(2.0, YELLOW, IN * 3.0), 1));
        let mut ball = Sphere::new(0.5).fill(RED, 1.0).build();
        ball.root_mut().shift(IN * 3.2 + RIGHT);
        sc.add(raised(ball, 1));
        sc.add(raised(flat(0.2, GREEN, IN * 9.0), 2));
    });
    let (img, cam) = (render(gpu, &tl, 0.0), Camera::default());
    assert_eq!(pixel(&img, &cam, LEFT * 0.5), bytes(YELLOW));
    assert_eq!(pixel(&img, &cam, ORIGIN), bytes(GREEN));
    let [r, _, b] = pixel(&img, &cam, RIGHT * 1.1);
    assert!(r > b);
    assert_eq!(pixel(&img, &cam, RIGHT * 0.56), bytes(YELLOW));
    let [r, _, b] = pixel(&img, &cam, LEFT * 1.5);
    assert!(b > r);
}

fn over(top: [u8; 3], alpha: f32, below: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| encoded(decoded(top[i]) * alpha + decoded(below[i]) * (1.0 - alpha)))
}

#[test]
fn a_transparent_mesh_shows_what_is_behind() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in VIEWS {
        let tl = scene(|sc| {
            look(sc, theta, phi, fov);
            let cam = sc.camera();
            let toward = sc.get(cam).rotation() * OUT;
            // a wall behind, one in the middle and a ball that hides a part
            let wall = |side: f32, color, away: f32| {
                let mut v = flat(side, color, ORIGIN);
                v.apply_fn(&|p| glam::Quat::from_rotation_arc(OUT, toward) * p + toward * away);
                v
            };
            sc.add(Sphere::new(2.0).fill(BLUE, 0.4));
            sc.add(wall(1.6, YELLOW, -2.5));
            sc.add(wall(0.6, GREEN, 2.5));
            let mut ball = Sphere::new(0.4).fill(RED, 1.0).build();
            let right = sc.get(cam).rotation() * RIGHT;
            ball.root_mut().shift(right * -1.0 + toward * 2.5);
            sc.add(ball);
        });
        let img = render(gpu, &tl, 0.0);
        // nothing hides what is in front
        assert_eq!(at(&img, 160, 90), bytes(GREEN));
        // through both sides of the ball
        let [column, row] = place(&img, Vec2::new(0.0, 0.45));
        let k = if fov > 0.0 { continue } else { 0.45 / 2.0 };
        let n = Vec3::new(0.0, k, (1.0_f32 - k * k).sqrt());
        let back = lit(BLUE, n.with_y(-n.y));
        let want = over(lit(BLUE, n), 0.4, over(back, 0.4, bytes(YELLOW)));
        near(at(&img, column, row), want, 3);
        let [column, row] = place(&img, Vec2::new(-1.0, 0.0));
        let [r, _, b] = at(&img, column, row);
        assert!(r > b);
    }
}

#[test]
fn a_transparent_mesh_goes_in_its_place() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        // what is behind is added after, and what is in front before
        sc.add(flat(0.6, YELLOW, OUT * 2.0));
        let mut ball = Sphere::new(1.0).fill(BLUE, 0.5).build();
        ball.root_mut().shift(OUT * 0.5);
        sc.add(ball);
        sc.add(flat(1.4, GREEN, IN));
        // an opaque mesh hides it
        let mut lid = sheet(0.4, 1).fill(RED, 1.0).build();
        lid.root_mut().shift(OUT * 3.0 + UP * 0.55);
        sc.add(lid);
    });
    let (img, cam) = (render(gpu, &tl, 0.0), Camera::default());
    assert_eq!(pixel(&img, &cam, ORIGIN), bytes(YELLOW));
    assert_eq!(pixel(&img, &cam, UP * 0.55), lit(RED, OUT));
    let [_, g, b] = pixel(&img, &cam, DOWN * 0.5);
    let [_, bare, _] = pixel(&img, &cam, DOWN * 0.8);
    assert!(b > bytes(GREEN)[2] && g > bare, "{g} {b} {bare}");
}

/// What crosses a mesh is cut by it little by little, also when the camera sees its
/// plane from so low that its depths are found in another way.
#[test]
fn nothing_flickers_when_the_camera_turns() {
    let Some(gpu) = common::gpu() else { return };
    let mut saddle = Circle::new(2.0).fill(RED, 1.0).stroke(RED, 0.0).build();
    saddle.apply_fn(&|p| p + OUT * 0.1 * (p.x * p.x - p.y * p.y));
    // And how many pixels may change at once, as measured in this scene: from one of these
    // frames to the next, at most 12, 0 and 14 do. If the depths of a stroke changed at
    // once below some angle, 12 of the second would, and if those of a fill did, 374 of
    // the third.
    let figures: [(VItem, usize); 3] = [
        (Circle::new(1.25).stroke(RED, 12.0).build(), 24),
        (Circle::new(0.1).stroke(RED, 60.0).build(), 6),
        (saddle, 24),
    ];
    for (n, (figure, limit)) in figures.into_iter().enumerate() {
        let tl = scene(|sc| {
            sc.add(figure);
            let mut ball = Sphere::new(1.2).fill(BLUE, 1.0).build();
            ball.root_mut().shift(RIGHT * 0.4 + UP * 0.3);
            sc.add(ball);
            look(sc, 20.0, 76.0, 40.0);
            let cam = sc.camera();
            let turn = cam.anim().orbit(20.0 * DEGREES, 81.0 * DEGREES);
            sc.play(turn.rate(linear));
        });
        let mut r = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
        let mut last: Option<Image> = None;
        for i in 0..=50 {
            let frame = tl.frame_at(i as f32 / 50.0).unwrap();
            let img = r.render(&frame).unwrap();
            if let Some(last) = last {
                let (a, b) = (last.rgba.chunks_exact(4), img.rgba.chunks_exact(4));
                // from one of the colors to the other
                let is_red = |p: &[u8]| p[0].saturating_sub(p[2]) > 20;
                let changed = a.zip(b).filter(|(a, b)| is_red(a) != is_red(b)).count();
                assert!(changed < limit, "{n}: {changed} pixels at {i}");
            }
            last = Some(img);
        }
    }
}

#[test]
fn holes_where_not_finite_are_seen_through() {
    let Some(gpu) = common::gpu() else { return };
    for opacity in [1.0, 0.5] {
        for hole in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tl = scene(|sc| {
                let f = move |u: f32, v: f32| {
                    let far = u.abs() < 0.1 && v.abs() < 0.1;
                    Vec3::new(u, v, if far { hole } else { 0.0 })
                };
                let v = Surface::new(f).u_range(-2.0..=2.0).v_range(-2.0..=2.0);
                sc.add(v.resolution(8, 8).fill(WHITE, opacity));
                sc.wait(1.0);
            });
            let (img, cam) = (render(gpu, &tl, 0.0), Camera::default());
            assert_eq!(pixel(&img, &cam, Vec3::new(0.1, -0.1, 0.0)), bytes(BG));
            let around = pixel(&img, &cam, Vec3::new(0.6, 0.6, 0.0));
            assert!(around[0] > 120);
            for p in [LEFT * 1.5, UP * 1.7, DR * 0.9] {
                assert_eq!(pixel(&img, &cam, p), around);
            }
        }
    }
}

#[test]
fn what_makes_no_sense_draws_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let corners = || vec![DL * 2.0, DR * 2.0, UP * 2.0];
    let topology = |n| Shared::new(MeshTopology::new(n, vec![[0, 1, 2]]).unwrap());
    let show = |v: VItem| {
        let tl = scene(|sc| {
            sc.add(v);
            let mut dot = flat(0.4, GREEN, OUT);
            dot.root_mut().shift(RIGHT * 4.0);
            sc.add(dot);
        });
        let (img, cam) = (render(gpu, &tl, 0.0), Camera::default());
        assert_eq!(pixel(&img, &cam, RIGHT * 4.0), bytes(GREEN));
        pixel(&img, &cam, ORIGIN)
    };
    let good = VItem::mesh(corners(), topology(3));
    near(show(good.clone()), lit(BLUE, OUT), 1);
    assert_eq!(show(VItem::mesh(corners(), topology(4))), bytes(BG));
    let mut more = corners();
    more.push(ORIGIN);
    assert_eq!(show(VItem::mesh(more, topology(3))), bytes(BG));
    let paints = [
        Paint::Solid(Color::new(f32::NAN, 0.0, 0.0, 1.0)),
        Paint::per_point([RED, Color::new(0.0, f32::INFINITY, 0.0, 1.0)]),
        Paint::gradient(LEFT, RIGHT * f32::NAN, [RED, BLUE]),
        Paint::per_point(Vec::<Color>::new()),
    ];
    for paint in paints {
        let mut bad = good.clone();
        bad.fill.paint = paint;
        assert_eq!(show(bad), bytes(BG));
    }
    let mut bad = good.clone();
    bad.fill.opacity = f32::NAN;
    assert_eq!(show(bad), bytes(BG));
    let mut far = good;
    far.points[2] = UP * f32::MAX;
    show(far);
}

#[test]
fn per_point_colors_on_a_mesh() {
    let Some(gpu) = common::gpu() else { return };
    let show = |paint: Paint| {
        let tl = scene(|sc| {
            sc.add(sheet(4.0, 2).fill(paint, 1.0));
        });
        render(gpu, &tl, 0.0)
    };
    let cam = Camera::default();
    let shaded = |c: Color| lit(c, OUT);
    let img = show(Paint::per_point([
        RED, GREEN, BLUE, YELLOW, WHITE, BLACK, PURPLE, RED, GREEN,
    ]));
    let corner = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 1.96;
    near(pixel(&img, &cam, corner(-1.0, -1.0)), shaded(RED), 8);
    near(pixel(&img, &cam, corner(0.0, -1.0)), shaded(GREEN), 8);
    near(pixel(&img, &cam, corner(1.0, -1.0)), shaded(BLUE), 8);
    near(pixel(&img, &cam, corner(1.0, 0.0)), shaded(BLACK), 8);
    near(pixel(&img, &cam, corner(1.0, 1.0)), shaded(GREEN), 8);
    // in between they are blended as in a gradient
    let half = pixel(&img, &cam, Vec3::new(-1.0, -1.98, 0.0));
    near(half, shaded(RED.lerp(GREEN, 0.5)), 6);
    // those that are missing are as the last one, and what is left over is not used
    let img = show(Paint::per_point([RED, GREEN]));
    for p in [corner(1.0, 1.0), corner(-1.0, 1.0), ORIGIN] {
        near(pixel(&img, &cam, p), shaded(GREEN), 1);
    }
    let many = (0..9).map(|_| RED).chain([TRANSPARENT; 5]);
    near(
        pixel(&show(Paint::per_point(many)), &cam, ORIGIN),
        shaded(RED),
        1,
    );
}

#[test]
fn a_gradient_goes_through_a_mesh() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in [(0.0, 0.0, 0.0), (40.0, 60.0, 0.0), (40.0, 60.0, 50.0)] {
        let paint = Paint::gradient(DL * 2.0, UR * 2.0, [RED, WHITE, BLUE]);
        let tl = scene(|sc| {
            // stops between the vertices are also seen
            sc.add(sheet(4.0, 1).fill(paint, 1.0));
            look(sc, theta, phi, fov);
        });
        let img = render(gpu, &tl, 0.0);
        let cam = tl.frame_at(0.0).unwrap().camera;
        let n = cam.rotation().transpose() * OUT;
        for (x, color) in [
            (-1.0, RED.lerp(WHITE, 0.5)),
            (0.0, WHITE),
            (1.0, WHITE.lerp(BLUE, 0.5)),
        ] {
            let p = Vec3::new(x, x, 0.0);
            near(pixel(&img, &cam, p), lit(color, n), 8);
        }
    }
}

#[test]
fn meshes_on_the_screen_and_facing_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    for (theta, phi, fov) in VIEWS {
        let tl = scene(|sc| {
            look(sc, theta, phi, fov);
            let ball = || {
                let mut v = Sphere::new(0.8).fill(RED, 1.0).build();
                v.root_mut().rotate_axis(1.0, UR.normalize(), ORIGIN);
                v
            };
            let mut corner = ball();
            corner.root_mut().shift(LEFT * 5.0 + UP * 2.0);
            sc.add(corner.fixed());
            let cam = sc.camera();
            let toward = sc.get(cam).rotation() * OUT;
            let mut hidden = ball();
            hidden.root_mut().shift(toward * -4.0);
            sc.add(hidden.facing());
            let mut seen = ball();
            seen.root_mut().scale_about(0.5, ORIGIN).shift(toward * 3.0);
            sc.add(seen.facing());
            sc.add(Sphere::new(1.5).fill(BLUE, 1.0));
        });
        let img = render(gpu, &tl, 0.0);
        for (center, radius) in [(Vec2::new(-5.0, 2.0), 0.8), (Vec2::ZERO, 0.4)] {
            for n in [OUT, Vec3::new(-0.5, 0.3, 0.8), Vec3::new(0.4, -0.5, 0.7)] {
                let n = n.normalize();
                let [column, row] = place(&img, center + n.truncate() * radius);
                near(at(&img, column, row), lit(RED, n), 14);
            }
        }
        // that one would go out to 0.8
        let [column, row] = place(&img, Vec2::new(0.0, 0.6));
        let [r, _, b] = at(&img, column, row);
        assert!(b > r, "{r}, {b} from {theta}, {phi}, {fov}");
    }
}

#[test]
fn a_floor_goes_under_the_camera() {
    let Some(gpu) = common::gpu() else { return };
    for n in [1, 40] {
        let tl = scene(|sc| {
            let mut floor = sheet(60.0, n).fill(GREEN, 1.0).build();
            floor.root_mut().shift(IN);
            sc.add(floor);
            sc.add(Sphere::new(1.0).fill(RED, 1.0));
            look(sc, 0.0, 85.0, 60.0);
        });
        let img = render(gpu, &tl, 0.0);
        for column in [10, 100, 310] {
            assert_eq!(at(&img, column, 5), bytes(BG));
            let [r, g, _] = at(&img, column, 175);
            assert!(g > r && g > 60, "{r}, {g} at {column}");
        }
        let [r, g, _] = at(&img, 160, 88);
        assert!(r > g);
    }
}

#[test]
fn a_mesh_beyond_the_limits_of_depth_is_seen() {
    let Some(gpu) = common::gpu() else { return };
    for z in [-5000.0, 5000.0] {
        let tl = scene(|sc| {
            let mut v = Sphere::new(2.0).fill(RED, 1.0).build();
            v.root_mut().shift(OUT * z);
            sc.add(v);
        });
        let img = render(gpu, &tl, 0.0);
        near(at(&img, 160, 90), lit(RED, OUT), 3);
    }
}

#[test]
fn golden_sphere() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        look(sc, 25.0, 65.0, 0.0);
        let cam = sc.camera();
        let right = sc.get(cam).rotation() * RIGHT;
        // one behind a line, one that goes through it and one that is seen through
        sc.add(Line::new(right * -7.0 + UP, right * 7.0 + UP).stroke(WHITE, 8.0));
        let ball = |paint: Paint, opacity: f32, x: f32| {
            let mut v = Sphere::new(1.8).fill(paint, opacity).build();
            v.root_mut().shift(right * x);
            v
        };
        sc.add(ball(BLUE.into(), 1.0, -4.2));
        let stripes = Paint::gradient(IN * 1.8, OUT * 1.8, [RED, YELLOW, GREEN]);
        sc.add(ball(stripes, 1.0, 0.0));
        sc.add(ball(WHITE.into(), 0.2, 4.2));
    });
    check_golden("sphere", &render(gpu, &tl, 0.0));
}

#[test]
fn golden_surface_axes() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        let axes = Axes::new()
            .x_range(-3.0..=3.0, 1.0)
            .y_range(-3.0..=3.0, 1.0);
        let axes = sc.add(axes);
        let place = sc.get(axes).coord_map();
        let hill = |x: f32, y: f32| 1.6 * (-0.5 * (x * x + y * y)).exp() - 0.4;
        let on = move |x: f32, y: f32| place.c2p(Vec3::new(x, y, 0.0)) + OUT * hill(x, y);
        let paint = Paint::gradient(IN * 0.4, OUT * 1.2, [BLUE, GREEN, YELLOW]);
        let surface = Surface::new(on.clone())
            .u_range(-2.5..=2.5)
            .v_range(-2.5..=2.5)
            .fill(paint, 1.0);
        sc.add(surface.attach(axes));
        let path = ParametricFunction::new(move |t| on(1.3 * t.cos(), 1.3 * t.sin()))
            .t_range(0.0..=TAU)
            .samples(127)
            .stroke(WHITE, 8.0);
        sc.add(path);
        // half hidden by the hill
        let mut ball = Sphere::new(0.5).fill(RED, 1.0).build();
        ball.root_mut().shift(Vec3::new(-0.7, 1.9, 0.3));
        sc.add(ball);
        let mut label = Text::new("hill").font_size(48.0).into_item();
        label.root_mut().shift(Vec3::new(0.0, 0.0, 1.7));
        sc.add(label.facing());
        look(sc, -25.0, 62.0, 35.0);
    });
    check_golden("surface_axes", &render(gpu, &tl, 0.0));
}
