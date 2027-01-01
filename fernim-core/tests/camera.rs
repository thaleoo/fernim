use fernim_core::prelude::*;
use fernim_core::scene::FRAME_HEIGHT;
use fernim_core::timeline::EvalError;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A camera that looks at the XY plane from the front.
fn camera(focus: Vec3, height: f32) -> Camera {
    let mut c = Camera::default();
    (c.focus, c.height) = (focus, height);
    c
}

/// A camera turned by `angles` (theta, phi, roll) with field of view `fov`.
fn turned(angles: (f32, f32, f32), fov: f32) -> Camera {
    let mut c = camera(Vec3::new(1.0, -2.0, 0.5), 6.0);
    (c.theta, c.phi, c.roll) = angles;
    c.fov = fov;
    c
}

#[track_caller]
fn close(a: Vec3, b: Vec3, tolerance: f32) {
    assert!((a - b).length() <= tolerance, "{a} is not {b}");
}

/// Half the width and half the height of the frame of a default scene.
const HALF: Vec2 = Vec2::new(4.0 * 1920.0 / 1080.0, 4.0);

/// The largest `|x|` and `|y|` of the points of `item` in the frame of `cam`,
/// as fractions of its half width and half height.
fn reach(cam: &Camera, item: &VItem) -> Vec2 {
    let points = item.family().into_iter().flat_map(|v| v.points.clone());
    points
        .map(|p| cam.project(p).expect("in front of the camera"))
        .fold(Vec2::ZERO, |m, p| m.max((p.truncate() / HALF).abs()))
}

// ---- the projection ----

#[test]
fn default_camera_changes_no_bit() {
    let cam = Camera::default();
    let numbers = [0.0, -0.0, 0.1, -7.3, 1e-40, 3e7, f32::MAX, f32::MIN];
    for x in numbers {
        for y in numbers {
            for z in [0.0, -3.0, 1e9, f32::MAX] {
                let p = cam.project(Vec3::new(x, y, z)).unwrap();
                assert_eq!((p.x.to_bits(), p.y.to_bits()), (x.to_bits(), y.to_bits()));
                assert!((0.0..=1.0).contains(&p.z));
            }
        }
    }
    assert_eq!(
        cam.unproject(Vec2::new(0.1, -7.3)),
        Vec3::new(0.1, -7.3, 0.0)
    );
    assert_eq!(cam.rotation(), Mat3::IDENTITY);
}

#[test]
fn projects_what_it_looks_at_to_the_center() {
    let cam = camera(Vec3::new(3.0, 1.0, 0.0), 4.0);
    close(
        cam.project(Vec3::new(3.0, 1.0, 0.0)).unwrap(),
        Vec3::new(0.0, 0.0, 0.5),
        1e-6,
    );
    // twice as large
    let p = cam.project(Vec3::new(4.0, 0.0, 0.0)).unwrap();
    close(p, Vec3::new(2.0, -2.0, 0.5), 1e-6);
}

#[test]
fn angles_turn_the_view() {
    let quarter = PI / 2.0;
    let look = |angles| {
        let mut c = Camera::default();
        (c.theta, c.phi, c.roll) = angles;
        c
    };
    let at = |c: &Camera, p| c.project(p).unwrap().truncate().extend(0.0);
    // around OUT: what was up is now to the right
    close(at(&look((quarter, 0.0, 0.0)), UP), RIGHT, 1e-6);
    // seen from below, which is where it looks with theta = 0, OUT is up
    let low = look((0.0, quarter, 0.0));
    close(at(&low, OUT), UP, 1e-6);
    close(at(&low, RIGHT), RIGHT, 1e-6);
    let depth = |p| low.project(p).unwrap().z;
    assert!(depth(DOWN) > depth(ORIGIN) && depth(ORIGIN) > depth(UP));
    // turning the camera to the left turns the image to the right
    close(at(&look((0.0, 0.0, quarter)), UP), RIGHT, 1e-6);
    let r = turned((0.3, 1.1, -0.4), 0.0).rotation();
    assert!((r * r.transpose() - Mat3::IDENTITY).abs_diff_eq(Mat3::ZERO, 1e-6));
    assert!((r.determinant() - 1.0).abs() < 1e-6);
}

#[test]
fn perspective_keeps_the_size_at_the_focus() {
    let cam = turned((0.7, 1.0, 0.2), 0.8);
    let flat = turned((0.7, 1.0, 0.2), 0.0);
    let r = cam.rotation();
    for (x, y) in [(1.0, 0.0), (0.0, -2.0), (2.0, 1.5)] {
        let p = cam.focus + r.x_axis * x + r.y_axis * y;
        let (a, b) = (cam.project(p).unwrap(), flat.project(p).unwrap());
        close(a.truncate().extend(0.0), b.truncate().extend(0.0), 1e-5);
        // and nearer it is larger
        let near = cam.project(p + r.z_axis).unwrap().truncate();
        let far = cam.project(p - r.z_axis).unwrap().truncate();
        assert!(near.length() > a.truncate().length() && far.length() < a.truncate().length());
    }
}

#[test]
fn what_is_behind_is_not_projected() {
    let mut cam = Camera::default();
    cam.fov = 1.0;
    // the camera is here
    let distance = 4.0 / (0.5_f32).tan();
    assert_eq!(cam.project(OUT * distance), None);
    assert_eq!(cam.project(OUT * (distance + 5.0)), None);
    assert!(cam.project(OUT * (distance * 0.98)).is_some());
    // there is no behind without perspective
    assert!(Camera::default().project(OUT * 1e6).is_some());
}

#[test]
fn depth_goes_from_far_to_near() {
    for fov in [0.0, 1e-4, 0.3, 1.5] {
        let cam = turned((0.4, 0.9, 0.0), fov);
        let out = cam.rotation().z_axis;
        let reach = if fov == 0.0 {
            1e4
        } else {
            0.9899 * 3.0 / (fov / 2.0).tan()
        };
        let mut last = -1.0;
        for i in 0..=200 {
            let z = -50.0 + (reach.min(1e4) + 50.0) * i as f32 / 200.0;
            let p = cam.project(cam.focus + out * z).unwrap();
            assert!((0.0..=1.0).contains(&p.z) && p.z >= last, "{fov}, {z}");
            last = p.z;
        }
        assert!(last > 0.98, "fov {fov}: {last}");
    }
}

#[test]
fn a_small_fov_is_almost_flat() {
    let angles = (0.5, 1.2, -0.3);
    let (flat, almost) = (turned(angles, 0.0), turned(angles, 1e-6));
    for p in [ORIGIN, UR * 3.0, OUT * 4.0, Vec3::new(-5.0, 2.0, -6.0)] {
        close(flat.project(p).unwrap(), almost.project(p).unwrap(), 2e-4);
    }
}

#[test]
fn the_depth_of_a_plane_is_flat_on_the_screen() {
    let cam = turned((0.6, 1.1, 0.3), 0.9);
    let at = |u: f32, v: f32| cam.project(RIGHT * u + UP * v).unwrap().as_dvec3();
    let (a, b, c) = (at(-1.0, -1.0), at(2.0, -1.0), at(0.0, 2.0));
    let normal = (b - a).cross(c - a);
    for (u, v) in [(0.0, 0.0), (1.5, 1.5), (-2.0, 1.0), (3.0, -2.0)] {
        let p = at(u, v);
        let z = a.z - ((p.x - a.x) * normal.x + (p.y - a.y) * normal.y) / normal.z;
        assert!((p.z - z).abs() < 1e-6, "{} is not {z}", p.z);
    }
}

#[test]
fn unproject_undoes_project() {
    for fov in [0.0, 0.7] {
        let cam = turned((0.6, 1.1, 0.3), fov);
        for at in [Vec2::ZERO, Vec2::new(3.0, -2.0), Vec2::new(-6.5, 3.9)] {
            let p = cam.unproject(at);
            let back = cam.project(p).unwrap().truncate();
            assert!((back - at).length() < 1e-5, "{back} is not {at}");
            let off = (p - cam.focus).dot(cam.rotation().z_axis);
            assert!(off.abs() < 1e-5, "it is on the plane of the focus");
        }
    }
}

#[test]
fn a_camera_that_makes_no_sense_projects_nothing() {
    type Spoil = fn(&mut Camera);
    let cases: [Spoil; 12] = [
        |c| c.focus.x = f32::NAN,
        |c| c.focus.z = f32::INFINITY,
        |c| c.theta = f32::NAN,
        |c| c.phi = f32::INFINITY,
        |c| c.roll = f32::NAN,
        |c| c.height = 0.0,
        |c| c.height = -8.0,
        |c| c.height = f32::NAN,
        |c| c.height = f32::INFINITY,
        |c| c.fov = -0.1,
        |c| c.fov = PI,
        |c| c.fov = f32::NAN,
    ];
    for (i, spoil) in cases.into_iter().enumerate() {
        let mut c = Camera::default();
        spoil(&mut c);
        assert_eq!(c.project(ORIGIN), None, "case {i}");
        assert_eq!(c.project(c.focus), None, "case {i}");
    }
}

#[test]
fn finite_points_never_give_infinite_ones() {
    let mut tiny = camera(Vec3::splat(f32::MIN), f32::MIN_POSITIVE);
    for fov in [0.0, 3.1] {
        tiny.fov = fov;
        for p in [ORIGIN, Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)] {
            assert!(tiny.project(p).is_none_or(|q| q.is_finite()));
        }
    }
}

// ---- the camera in a scene ----

#[test]
fn camera_exists_from_the_start() {
    let mut sc = scene();
    sc.wait(5.0);
    let cam = sc.camera();
    sc.play(cam.anim().zoom(2.0));
    let tl = sc.finish();
    for t in [0.0, 1.0, 5.0] {
        assert_eq!(tl.frame_at(t).unwrap().camera, Camera::default());
        assert_eq!(tl.eval_item(cam, t), Some(Camera::default()));
    }
    assert_eq!(tl.frame_at(6.0).unwrap().camera.height, 4.0);
}

#[test]
fn there_is_one_camera() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.anim().shift(UP));
    assert_eq!(sc.camera(), cam);
    // another one is just an item
    let other = sc.add(Camera::default());
    assert_ne!(sc.camera(), other);
    sc.play(other.anim().zoom(3.0));
    sc.wait(1.0);
    let frame = sc.finish().frame_at(2.0).unwrap();
    assert_eq!(frame.camera, camera(UP, 8.0));
    assert!(frame.items.is_empty());
}

#[test]
fn a_scene_that_does_not_ask_for_it_is_as_before() {
    let mut sc = Scene::new(SceneConfig {
        background: RED,
        ..SceneConfig::default()
    });
    let a = sc.add(VItem::empty());
    let b = sc.add(VItem::empty());
    // names are by position: these are still the first and the second
    sc.always(a, move |_, cx| {
        cx.get(b);
    });
    sc.always(b, move |_, cx| {
        cx.get(a);
    });
    let e = sc.finish().frame_at(0.0).unwrap_err().to_string();
    assert!(e.contains("VItem#0") && e.contains("VItem#1"), "{e}");

    let mut sc = Scene::new(SceneConfig {
        background: RED,
        ..SceneConfig::default()
    });
    sc.add(Square::new(1.0));
    let frame = sc.finish().frame_at(0.0).unwrap();
    assert_eq!((frame.camera, frame.background), (Camera::default(), RED));
}

#[test]
fn camera_in_one_line() {
    fn scene_function(sc: &mut Scene) {
        sc.play(sc.camera().anim().zoom(2.0));
        sc.play((
            sc.camera().anim().move_to(UP),
            FadeIn::new(Square::new(1.0)),
        ));
    }
    let mut sc = scene();
    scene_function(&mut sc);
    assert_eq!(sc.get(sc.camera()), &camera(UP, 4.0));
    assert_eq!(sc.time(), 2.0);
}

/// Neither asking for it nor its being there is seen in the frames.
#[test]
fn camera_does_not_change_frames_if_unused() {
    let frames = |ask: fn(&mut Scene)| {
        let mut sc = scene();
        ask(&mut sc);
        let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0)]);
        sc.play(g.part(&[1]).anim().shift(UP));
        sc.name(g, "group");
        ask(&mut sc);
        sc.play(FadeOut::new(g));
        let tl = sc.finish();
        [0.0, 0.3, 1.0, 1.7, 2.0].map(|t| tl.frame_at(t).unwrap())
    };
    let unused = frames(|_| {});
    assert_eq!(unused[0].items.len(), 3);
    assert_eq!(unused[4].camera, Camera::default());
    let asked = frames(|sc| {
        sc.camera();
    });
    assert_eq!(unused, asked);
}

/// The names in the messages count what is added to the scene, and the camera is not.
#[test]
fn the_camera_has_no_number() {
    let mut sc = scene();
    let cam = sc.camera();
    let sq = sc.add(Square::new(1.0));
    sc.always(cam, move |c, cx| c.focus = cx.get(sq).center());
    sc.always(sq, move |v, cx| {
        v.move_to(cx.get(cam).focus);
    });
    let e = sc.finish().frame_at(0.0).unwrap_err().to_string();
    assert!(e.contains("Camera") && e.contains("VItem#0"), "{e}");
    assert!(!e.contains("Camera#"), "{e}");
}

#[test]
fn removing_the_camera_keeps_the_view() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| c.height = 2.0);
    sc.remove(cam);
    sc.wait(1.0);
    sc.set(cam, |c| c.focus = UP);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_at(0.5).unwrap().camera, camera(ORIGIN, 2.0));
    assert_eq!(tl.frame_at(1.5).unwrap().camera, camera(UP, 2.0));
}

#[test]
fn follow_an_item_with_always() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let cam = sc.camera();
    sc.always(cam, move |c, cx| c.focus = cx.get(dot).center());
    sc.play((
        dot.anim().shift(RIGHT * 4.0).rate(linear),
        cam.anim().zoom(4.0).rate(linear),
    ));
    let tl = sc.finish();
    let seen = tl.frame_at(0.5).unwrap().camera;
    close(seen.focus, RIGHT * 2.0, 1e-5);
    assert!((seen.height - 4.0).abs() < 1e-5);
}

#[test]
fn an_updater_reads_the_camera() {
    let mut sc = scene();
    let label = sc.add(Square::new(1.0));
    let cam = sc.camera();
    // always in the same corner
    sc.always(label, move |v, cx| {
        v.move_to(cx.get(cam).unproject(Vec2::new(-6.0, 3.0)));
    });
    sc.play(cam.anim().zoom(2.0).shift(RIGHT).rate(linear));
    let tl = sc.finish();
    close(
        tl.eval_item(label, 1.0).unwrap().center(),
        Vec3::new(-2.0, 1.5, 0.0),
        1e-5,
    );
    for t in [0.0, 0.3, 0.7] {
        let frame = tl.frame_at(t).unwrap();
        let at = frame.camera.project(frame.items[0].center()).unwrap();
        close(at.truncate().extend(0.0), Vec3::new(-6.0, 3.0, 0.0), 1e-4);
    }
}

#[test]
fn a_camera_in_a_cycle_is_an_error() {
    let mut sc = scene();
    let dot = sc.add_hidden(Dot::new(ORIGIN));
    let cam = sc.camera();
    sc.always(cam, move |c, cx| c.focus = cx.get(dot).center());
    sc.always(dot, move |d, cx| {
        d.move_to(cx.get(cam).focus);
    });
    let e = sc.finish().frame_at(0.0).unwrap_err();
    assert!(matches!(e, EvalError::Cycle { .. }));
}

#[test]
fn simulate_the_camera() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.simulate(cam, |c, _, dt| c.theta += dt);
    sc.wait(2.0);
    let tl = sc.finish();
    assert!((tl.frame_at(1.5).unwrap().camera.theta - 1.5).abs() < 1e-3);
}

// ---- animations ----

/// The camera at `t` seconds of a linear animation of one second.
fn at(t: f32, f: impl FnOnce(AnimBuilder<Camera>) -> AnimBuilder<Camera>) -> Camera {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(f(cam.anim()).rate(linear));
    sc.finish().frame_at(t).unwrap().camera
}

#[test]
fn zoom_is_even() {
    assert!((at(0.5, |a| a.zoom(4.0)).height - 4.0).abs() < 1e-5);
    assert_eq!(at(1.0, |a| a.zoom(4.0)).height, 2.0);
    assert_eq!(at(1.0, |a| a.zoom(0.5)).height, 16.0);
    assert_eq!(at(1.0, |a| a.zoom(4.0).zoom(0.5)).height, 4.0);
}

#[test]
fn a_full_turn_turns() {
    let half = at(0.5, |a| a.orbit(TAU, 1.0));
    assert!((half.theta - PI).abs() < 1e-5 && (half.phi - 0.5).abs() < 1e-6);
    assert_eq!(at(1.0, |a| a.orbit(TAU, 1.0)).theta, TAU);
}

#[test]
fn steps_go_one_after_another() {
    let end = |f: fn(AnimBuilder<Camera>) -> AnimBuilder<Camera>| at(1.0, f);
    // relative, then absolute, and the other way around
    let c = end(|a| a.orbit_by(1.0, 1.0).orbit(0.5, 0.25));
    assert_eq!((c.theta, c.phi), (0.5, 0.25));
    let c = end(|a| a.orbit(0.5, 0.25).orbit_by(1.0, -1.0));
    assert_eq!((c.theta, c.phi), (1.5, -0.75));
    let c = end(|a| a.shift(UP).move_to(RIGHT).shift(DOWN * 2.0));
    close(c.focus, RIGHT + DOWN * 2.0, 1e-6);
    let c = end(|a| a.roll(0.3).fov(0.6));
    assert_eq!((c.roll, c.fov), (0.3, 0.6));
}

#[test]
fn move_to_coordinates() {
    let mut sc = scene();
    let axes = sc.add(Axes::new().x_range(0.0..=3.0, 1.0));
    let cam = sc.camera();
    // the range changes first, so it goes to where they will be
    sc.play((
        axes.anim().x_range(0.0..=6.0, 1.0),
        cam.anim().move_to(axes.at(3.0, 1.0)),
    ));
    let want = sc.get(axes).c2p(3.0, 1.0);
    close(sc.get(cam).focus, want, 1e-5);
}

#[test]
fn reset_is_exactly_the_default() {
    let mut sc = scene();
    let cam = sc.camera();
    let far = |a: AnimBuilder<Camera>| {
        a.zoom(3.0)
            .move_to(Vec3::new(0.1, -7.3, 2.2))
            .orbit(0.7, 1.1)
            .roll(0.2)
            .fov(0.9)
    };
    sc.play(far(cam.anim()));
    sc.play(cam.anim().reset());
    assert_eq!(*sc.get(cam), Camera::default());
    sc.play(far(cam.anim()).reset().zoom(2.0));
    assert_eq!(*sc.get(cam), camera(ORIGIN, 4.0));
}

#[test]
fn an_easing_that_goes_past_the_end_still_shows_something() {
    let past = |x: f32| 1.3 * x - 0.6 * x * (x - 1.0) * x;
    for f in [
        (|a| a.fov(0.0)) as fn(AnimBuilder<Camera>) -> AnimBuilder<Camera>,
        |a| a.fov(3.1),
        |a| a.reset(),
        |a| a.zoom(100.0),
    ] {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, |c| c.fov = 2.5);
        sc.play(f(cam.anim()).rate(past));
        let tl = sc.finish();
        for i in 0..=20 {
            let c = tl.frame_at(i as f32 / 20.0).unwrap().camera;
            assert!(c.project(c.focus).is_some(), "{c:?}");
        }
    }
}

#[test]
fn interpolates_between_cameras() {
    let (a, b) = (turned((0.0, 1.0, 0.0), 0.0), {
        let mut b = turned((2.0, 0.0, 1.0), 0.8);
        b.focus = ORIGIN;
        b.height = 24.0;
        b
    });
    assert_eq!(a.interpolate(&b, 0.0), a);
    assert_eq!(a.interpolate(&b, 1.0), b);
    let m = a.interpolate(&b, 0.5);
    assert!((m.height - 12.0).abs() < 1e-5); // 6, 12, 24
    assert_eq!((m.theta, m.phi, m.roll, m.fov), (1.0, 0.5, 0.5, 0.4));
    // the same height stays the same, to the last bit
    assert_eq!(a.interpolate(&a, 0.37), a);
    // without a logarithm
    let (up, down) = (camera(ORIGIN, 4.0), camera(ORIGIN, -2.0));
    assert_eq!(up.interpolate(&down, 0.5).height, 1.0);
}

/// How far from the middle of the frame `target` is seen in each of many instants of an
/// animation, for a camera that starts as `from`.
fn distances(
    target: Vec3,
    from: Camera,
    f: impl FnOnce(AnimBuilder<Camera>) -> AnimBuilder<Camera>,
) -> Vec<f32> {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| *c = from);
    sc.play(f(cam.anim()).duration(3.0));
    let tl = sc.finish();
    let seen = (0..=300).map(|k| {
        let camera = tl.frame_at(k as f32 / 100.0).unwrap().camera;
        camera.project(target).unwrap().truncate().length()
    });
    seen.collect()
}

#[test]
fn a_large_zoom_keeps_its_target_in_the_frame() {
    for (at, factor) in [(4.0, 20.0), (6.0, 10.0), (2.0, 40.0)] {
        let target = RIGHT * at;
        let near = camera(target, FRAME_HEIGHT / factor);
        let window = Square::new(FRAME_HEIGHT / factor).build();
        type Way = Box<dyn FnOnce(AnimBuilder<Camera>) -> AnimBuilder<Camera>>;
        let ways: [(Camera, Way); 4] = [
            (
                Camera::default(),
                Box::new(move |a| a.zoom(factor).move_to(target)),
            ),
            (
                Camera::default(),
                Box::new(move |a| a.move_to(target).zoom(factor)),
            ),
            (near, Box::new(|a| a.reset())),
            // several steps that change the height
            (
                near,
                Box::new(move |a| a.zoom(2.0).reset().zoom(1.0 / factor)),
            ),
        ];
        for (i, (from, way)) in ways.into_iter().enumerate() {
            let mut seen = distances(target, from, way);
            if from != Camera::default() {
                seen.reverse();
            }
            assert!(seen[300] < 1e-4, "way {i} at {at}: {}", seen[300]);
            assert!(seen.iter().all(|d| *d < at + 1e-3), "way {i} at {at}");
            if i == 3 {
                continue;
            }
            // it goes straight to the middle, or comes straight from it
            for k in 1..=300 {
                let (before, now) = (seen[k - 1], seen[k]);
                assert!(now < before + 1e-3, "way {i} at {at}: {before}, {now}");
            }
        }

        let mut sc = scene();
        let mut window = window;
        window.root_mut().shift(target);
        let window = sc.add(window);
        let cam = sc.camera();
        sc.play(cam.anim().frame(window, 0.0).duration(3.0));
        let tl = sc.finish();
        for k in 0..=300 {
            let c = tl.frame_at(k as f32 / 100.0).unwrap().camera;
            let x = c.project(target).unwrap().x.abs();
            assert!(x < at + 1e-3, "frame, at {at}, step {k}: {x}");
        }
        close(tl.frame_at(3.0).unwrap().camera.focus, target, 1e-6);
    }
}

#[test]
fn the_focus_goes_as_the_height_changes() {
    // a height of 8, 4, 2: two thirds of the change are in the first half
    let half = at(0.5, |a| a.zoom(4.0).move_to(RIGHT * 3.0));
    close(half.focus, RIGHT * 2.0, 1e-5);
    let half = at(0.5, |a| a.move_to(RIGHT * 3.0).zoom(0.25));
    close(half.focus, RIGHT, 1e-5);
    // once, however many steps change the height
    let half = at(0.5, |a| a.zoom(2.0).shift(RIGHT * 3.0).zoom(2.0));
    close(half.focus, RIGHT * 2.0, 1e-5);
    // the same as between two cameras
    let (from, to) = (Camera::default(), camera(RIGHT * 3.0, 2.0));
    close(from.interpolate(&to, 0.5).focus, RIGHT * 2.0, 1e-6);
    for t in [0.0, 0.1, 0.37, 0.8, 1.0] {
        let (a, b) = (
            from.interpolate(&to, t),
            at(t, |a| a.zoom(4.0).move_to(RIGHT * 3.0)),
        );
        close(a.focus, b.focus, 1e-5);
        let back = to.interpolate(&from, 1.0 - t);
        close(a.focus, back.focus, 1e-5);
    }
    // without a change of height, evenly
    let quarter = at(0.25, |a| a.zoom(1.0).move_to(Vec3::new(0.1, -7.3, 2.2)));
    assert_eq!(quarter.focus, Vec3::new(0.1, -7.3, 2.2) * 0.25);
}

#[test]
fn heights_that_are_almost_equal_are_no_trouble() {
    let mut other = camera(Vec3::new(3.0, -1.0, 0.7), 8.0);
    let from = camera(Vec3::new(0.1, 0.2, 0.3), 8.0);
    for height in [8.0_f32, 8.0_f32.next_up(), 8.0_f32.next_down()] {
        other.height = height;
        for t in [-0.2, 1e-7, 0.1, 0.5, 0.9, 1.0_f32.next_down(), 1.1] {
            let even = from.focus + (other.focus - from.focus) * t;
            let focus = from.interpolate(&other, t).focus;
            close(focus, even, 1e-6);
            if height == 8.0 {
                assert_eq!(focus, even);
            }
            let zoom = 8.0 / height;
            let mut sc = scene();
            let cam = sc.camera();
            sc.set(cam, |c| *c = from);
            let target = other.focus;
            sc.play(cam.anim().move_to(target).zoom(zoom).rate(move |_| t));
            close(sc.finish().frame_at(0.5).unwrap().camera.focus, even, 1e-6);
        }
        assert_eq!(from.interpolate(&other, 0.0), from);
        assert_eq!(from.interpolate(&other, 1.0), other);
    }
    // nor heights that are not positive
    let (up, down) = (camera(ORIGIN, 4.0), camera(RIGHT, -2.0));
    assert_eq!(up.interpolate(&down, 0.5).focus, RIGHT * 0.5);
}

#[test]
fn a_zoom_that_goes_past_the_end_does_not_lose_its_target() {
    for factor in [20.0, 1000.0] {
        for a in [1.05, 1.1] {
            let mut sc = scene();
            let cam = sc.camera();
            let zoom = cam.anim().zoom(factor).move_to(RIGHT * 4.0);
            sc.play(zoom.rate(move |_| a));
            let c = sc.finish().frame_at(0.5).unwrap().camera;
            let x = c.project(RIGHT * 4.0).unwrap().x;
            // no farther from the middle than it was
            assert!(x.abs() < 4.0, "zoom {factor}, {a}: {x}");
        }
    }
}

// ---- framing ----

#[test]
fn framing_fits_with_margin() {
    let aspect = HALF.x / HALF.y;
    for (w, h, want) in [
        (1.0, 3.0, 3.0 + 1.0),            // the height is the limit
        (6.0, 1.0, (6.0 + 1.0) / aspect), // the width is
    ] {
        let mut sc = scene();
        let mut item = Rectangle::new(w, h).build();
        item.root_mut().shift(Vec3::new(3.0, 2.0, 0.0));
        let item = sc.add(item);
        let cam = sc.camera();
        sc.play(cam.anim().frame(item, 0.5));
        let c = *sc.get(cam);
        close(c.focus, Vec3::new(3.0, 2.0, 0.0), 1e-5);
        assert!((c.height - want).abs() < 1e-5, "{} is not {want}", c.height);
    }
}

#[test]
fn framing_without_points_changes_nothing() {
    let mut sc = scene();
    let empty = sc.add(VItem::empty());
    let number = sc.add(ValueTracker::new(1.0));
    let cam = sc.camera();
    sc.set(cam, |c| (c.focus, c.height) = (UP, 3.0));
    sc.play(cam.anim().frame(empty, 0.5));
    sc.play(cam.anim().frame(number, 0.5));
    assert_eq!(*sc.get(cam), camera(UP, 3.0));
    // a point has no size
    let mut point = VItem::empty();
    point.points = vec![RIGHT; 4];
    let point = sc.add(point);
    sc.play(cam.anim().zoom(1.5).frame(point, 0.0));
    assert_eq!(*sc.get(cam), camera(RIGHT, 2.0));
    sc.play(cam.anim().frame(point, 0.5));
    assert_eq!(*sc.get(cam), camera(RIGHT, 1.0));
}

#[test]
fn framing_is_exact_with_any_camera() {
    let item = {
        let mut a = Circle::new(1.0).build();
        a.root_mut()
            .rotate_axis(1.0, UP, ORIGIN)
            .shift(Vec3::new(2.0, 1.0, -1.5));
        let mut b = Square::new(2.0).build();
        b.root_mut()
            .rotate_axis(0.5, RIGHT, ORIGIN)
            .shift(Vec3::new(-1.0, 0.0, 2.0));
        vgroup![a, b]
    };
    for (theta, phi, roll, fov) in [
        (0.0, 0.0, 0.0, 0.0),
        (0.6, 1.1, 0.2, 0.0),
        (0.6, 1.1, 0.2, 0.9),
        (-2.0, 0.4, 0.0, 2.0),
    ] {
        let mut sc = scene();
        let h = sc.add(item.clone());
        let cam = sc.camera();
        // the steps after `frame` count too
        let anim = cam.anim().roll(roll).frame(h, 0.0).orbit(theta, phi);
        sc.play(anim.fov(fov));
        let most = reach(sc.get(cam), &item).max_element();
        assert!((most - 1.0).abs() < 1e-4, "{theta}, {fov}: {most}");
    }
    // it takes no room in the frame, but its near end is in front of the camera
    let line = Line::new(ORIGIN, OUT * 2.0).build();
    for fov in [0.1, 0.9, 3.0] {
        let mut sc = scene();
        let h = sc.add(line.clone());
        let cam = sc.camera();
        sc.play(cam.anim().fov(fov).frame(h, 0.0));
        for p in &line.points {
            assert!(sc.get(cam).project(*p).is_some(), "{fov}: {p}");
        }
    }
}

#[test]
fn framing_uses_the_item_as_it_will_be() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let group = sc.add(vgroup![Square::new(1.0), Square::new(2.0)]);
    sc.always(group, move |g, cx| {
        g.shift(UP * cx.value(x));
    });
    let cam = sc.camera();
    sc.play((
        x.anim().value(3.0),
        group.anim().shift(RIGHT * 2.0),
        cam.anim().frame(group.part(&[1]), 0.0),
    ));
    let c = *sc.get(cam);
    close(c.focus, RIGHT * 2.0 + UP * 3.0, 1e-5);
    assert!((c.height - 2.0).abs() < 1e-5);
    // and what comes after goes on from there
    sc.play(cam.anim().frame(group, 0.0).zoom(0.5).shift(UP));
    let c = *sc.get(cam);
    close(c.focus, RIGHT * 2.0 + UP * 4.0, 1e-5);
    assert!((c.height - 4.0).abs() < 1e-5);
}

#[test]
fn framing_in_a_succession() {
    let mut sc = scene();
    let sq = sc.add(Square::new(2.0));
    let cam = sc.camera();
    sc.play(Succession::new(vec![
        sq.anim().shift(RIGHT).boxed(),
        cam.anim().frame(sq, 0.0).boxed(),
        sq.anim().shift(RIGHT).boxed(),
    ]));
    close(sc.get(cam).focus, RIGHT, 1e-5);
}

// ---- without an animation ----

/// Each step leaves it where its animation does.
#[test]
fn it_is_placed_with_the_words_that_animate_it() {
    type Steps = (
        fn(Camera) -> Camera,
        fn(AnimBuilder<Camera>) -> AnimBuilder<Camera>,
    );
    let steps: [Steps; 8] = [
        (|c| c.orbit(0.3, 1.1), |a| a.orbit(0.3, 1.1)),
        (|c| c.orbit_by(0.3, -0.2), |a| a.orbit_by(0.3, -0.2)),
        (|c| c.roll(0.4), |a| a.roll(0.4)),
        (|c| c.fov(0.7), |a| a.fov(0.7)),
        (|c| c.zoom(1.7), |a| a.zoom(1.7)),
        (|c| c.move_to(UP + OUT), |a| a.move_to(UP + OUT)),
        (|c| c.shift(RIGHT * 2.0), |a| a.shift(RIGHT * 2.0)),
        (
            |c| c.orbit(1.0, 0.5).orbit_by(0.5, 0.5).zoom(2.0).zoom(3.0),
            |a| a.orbit(1.0, 0.5).orbit_by(0.5, 0.5).zoom(2.0).zoom(3.0),
        ),
    ];
    for start in [Camera::default(), turned((0.2, 0.9, -0.1), 0.5)] {
        for (i, (placed, animated)) in steps.iter().enumerate() {
            let mut sc = scene();
            let cam = sc.camera();
            sc.set_camera(start);
            assert_eq!(*sc.get(cam), start);
            sc.play(animated(cam.anim()));
            assert_eq!(placed(start), *sc.get(cam), "step {i}");
        }
    }
}

#[test]
fn a_camera_is_placed_at_once_and_as_a_whole() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT));
    let cam = sc.camera();
    sc.play(cam.anim().roll(0.5).zoom(2.0).follow(dot));
    let there = Camera::default().orbit(-0.7, 1.2).fov(0.5);
    sc.set_camera(there);
    assert_eq!((*sc.get(cam), sc.time()), (there, 1.0));
    // and it lets go of the dot
    sc.play(dot.anim().shift(UP));
    assert_eq!(*sc.get(cam), there);
    // from where it is
    sc.set_camera(sc.get(cam).zoom(2.0));
    assert_eq!(*sc.get(cam), there.zoom(2.0));
    let tl = sc.finish();
    assert_eq!(tl.frame_at(1.5).unwrap().camera, there);
}

#[test]
#[should_panic(expected = "spin(0.0)")]
fn a_camera_that_turns_by_itself_is_not_placed() {
    let mut sc = scene();
    sc.play(sc.camera().spin(0.1));
    sc.set_camera(Camera::default().orbit(1.0, 1.0));
}

// ---- what is not accepted ----

#[test]
fn zoom_must_be_positive() {
    for factor in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let sc = scene();
        let cam = sc.camera();
        let zoom = std::panic::catch_unwind(|| drop(cam.anim().zoom(factor)));
        let placed = std::panic::catch_unwind(|| Camera::default().zoom(factor)).map(drop);
        for zoom in [zoom, placed] {
            let message = *zoom.unwrap_err().downcast::<String>().unwrap();
            assert!(message.starts_with("fernim: zoom"), "{message}");
        }
    }
}

#[test]
fn fov_has_limits() {
    for angle in [-0.1, PI, f32::NAN] {
        let sc = scene();
        let cam = sc.camera();
        let fov = std::panic::catch_unwind(|| drop(cam.anim().fov(angle)));
        let placed = std::panic::catch_unwind(|| Camera::default().fov(angle)).map(drop);
        for fov in [fov, placed] {
            let message = *fov.unwrap_err().downcast::<String>().unwrap();
            assert!(message.starts_with("fernim: fov"), "{message}");
        }
    }
}

#[test]
#[should_panic(expected = "fernim: margin")]
fn margin_must_be_finite() {
    let mut sc = scene();
    let sq = sc.add(Square::new(1.0));
    let _ = sc.camera().anim().frame(sq, f32::NAN);
}
