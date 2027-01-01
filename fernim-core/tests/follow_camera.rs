//! `follow`: a camera that goes with something that moves.

use fernim_core::prelude::*;
use fernim_core::scene::Follow;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A pixel of a video 1080 high.
const PIXEL: f32 = 8.0 / 1080.0;

/// Something that goes around once in 4 s, by itself.
fn planet(sc: &mut Scene) -> (Handle<ValueTracker>, Follow) {
    let angle = sc.add(ValueTracker(0.0));
    let at = Follow(move |cx| {
        let a = cx.value(angle) * TAU;
        Vec3::new(3.0 * a.cos(), 2.0 * a.sin(), 0.0)
    });
    sc.play(angle.run(0.25).duration(0.01));
    (angle, at)
}

/// Where the planet is seen, `t` seconds after it began.
fn seen(tl: &Timeline, angle: Handle<ValueTracker>, t: f32) -> Vec2 {
    let a = tl.eval_item(angle, t).unwrap().value() * TAU;
    let p = Vec3::new(3.0 * a.cos(), 2.0 * a.sin(), 0.0);
    let camera = tl.frame_at(t).unwrap().camera;
    camera.project(p).unwrap().truncate()
}

fn times(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) * 60.0).round() as usize;
    (0..=n).map(move |i| from + i as f32 / 60.0)
}

/// Panics if between two frames the focus goes faster than `most` units per second or changes its
/// speed by more than `jerk`.
#[track_caller]
fn no_jumps(tl: &Timeline, from: f32, to: f32, most: f32, jerk: f32) {
    let focus = |t: f32| tl.frame_at(t).unwrap().camera.focus;
    let at: Vec<Vec3> = times(from, to).map(focus).collect();
    let speeds: Vec<Vec3> = at.windows(2).map(|w| (w[1] - w[0]) * 60.0).collect();
    for (i, v) in speeds.iter().enumerate() {
        let t = from + i as f32 / 60.0;
        assert!(v.length() < most, "it jumps at {t}: {v}");
    }
    for (i, w) in speeds.windows(2).enumerate() {
        let (t, by) = (from + (i + 1) as f32 / 60.0, (w[1] - w[0]).length());
        assert!(by < jerk, "its speed jumps at {t} by {by}");
    }
}

#[test]
fn the_point_ends_in_the_middle_and_stays() {
    let mut sc = scene();
    let (angle, at) = planet(&mut sc);
    let from = sc.time();
    sc.play(sc.camera().anim().zoom(6.0).follow(at));
    let there = sc.time();
    sc.wait(1.0);
    let dot = Dot(UP).on(&mut sc);
    sc.play(dot.anim().shift(RIGHT));
    sc.play(sc.camera().anim().zoom(0.5).roll(0.3));
    sc.play(sc.camera().anim().orbit(0.2, 0.7).fov(0.6));
    let to = sc.time();
    let tl = sc.finish();
    for t in times(there, to) {
        assert!(seen(&tl, angle, t).length() < PIXEL, "at {t}");
    }
    no_jumps(&tl, from, to, 12.0, 1.0);
}

#[test]
fn it_goes_straight_to_the_middle() {
    let mut sc = scene();
    let dot = Dot(Vec3::new(3.0, 2.0, 0.0)).on(&mut sc);
    sc.play(sc.camera().anim().zoom(8.0).follow(dot));
    let tl = sc.finish();
    let mut before = f32::INFINITY;
    for t in times(0.0, 1.0) {
        let camera = tl.frame_at(t).unwrap().camera;
        let p = camera.project(Vec3::new(3.0, 2.0, 0.0)).unwrap();
        let p = p.truncate();
        assert!(p.perp_dot(Vec2::new(3.0, 2.0)).abs() < 1e-3, "{p} at {t}");
        assert!(p.length() <= before + 1e-4, "{p} at {t}");
        before = p.length();
    }
    // the zoom is as even as without it
    let mut sc = scene();
    sc.play(sc.camera().anim().zoom(8.0));
    let alone = sc.finish();
    for t in times(0.0, 1.0) {
        let height = |tl: &Timeline| tl.frame_at(t).unwrap().camera.height;
        assert_eq!(height(&tl), height(&alone));
    }
}

#[test]
fn it_goes_as_move_to_does_to_what_is_still() {
    let p = Vec3::new(3.0, 2.0, 0.0);
    let focus = |follows: bool| {
        let mut sc = scene();
        let cam = sc.camera().anim().zoom(5.0);
        sc.play(if follows {
            cam.follow(p)
        } else {
            cam.move_to(p)
        });
        let tl = sc.finish();
        let focus = move |t| tl.frame_at(t).unwrap().camera.focus;
        times(0.0, 1.0).map(focus).collect::<Vec<_>>()
    };
    for (a, b) in focus(true).into_iter().zip(focus(false)) {
        assert!((a - b).length() < 1e-5, "{a} is not {b}");
    }
}

#[test]
fn from_a_point_to_another() {
    let mut sc = scene();
    let (angle, at) = planet(&mut sc);
    let dot = Dot(LEFT * 4.0).on(&mut sc);
    sc.play(sc.camera().anim().follow(dot));
    let from = sc.time();
    sc.play(sc.camera().anim().follow(at));
    let there = sc.time();
    sc.play(dot.anim().shift(UP * 3.0));
    let to = sc.time();
    let tl = sc.finish();
    no_jumps(&tl, from, to, 20.0, 1.5);
    for t in times(there, to) {
        assert!(seen(&tl, angle, t).length() < PIXEL);
    }
}

#[test]
fn let_go_with_each_one() {
    type LetGo = fn(AnimBuilder<Camera>, Handle<VItem>) -> AnimBuilder<Camera>;
    let ways: [(LetGo, Vec3, f32); 4] = [
        (|cam, _| cam.move_to(UP), UP, 2.0),
        (|cam, _| cam.reset(), ORIGIN, 8.0),
        (|cam, square| cam.frame(square, 0.5), LEFT * 2.0, 3.0),
        (|cam, _| cam.reset().move_to(RIGHT * 3.0), RIGHT * 3.0, 8.0),
    ];
    for (let_go, focus, height) in ways {
        let mut sc = scene();
        let (_, at) = planet(&mut sc);
        let square = Square(2.0).move_to(LEFT * 2.0).on(&mut sc);
        sc.play(sc.camera().anim().zoom(4.0).follow(at));
        sc.wait(0.5);
        let from = sc.time() - 0.2;
        sc.play(let_go(sc.camera().anim(), square).duration(1.5));
        sc.wait(1.0);
        let camera = *sc.get(sc.camera());
        assert!((camera.focus - focus).length() < 1e-5, "{}", camera.focus);
        assert!((camera.height - height).abs() < 1e-4);
        let to = sc.time();
        no_jumps(&sc.finish(), from, to, 14.0, 1.0);
    }
}

/// While the first animation is still coming, in the same `play` as the next.
#[test]
fn let_go_after_a_moment() {
    let mut sc = scene();
    let (_, at) = planet(&mut sc);
    let from = sc.time();
    let cam = sc.camera();
    sc.play(Succession((
        cam.anim().zoom(4.0).follow(at),
        cam.anim().reset(),
    )));
    assert_eq!(sc.get(cam).focus, ORIGIN);
    let to = sc.time();
    no_jumps(&sc.finish(), from, to, 14.0, 1.5);
}

#[test]
fn set_lets_it_go_if_it_changes_the_focus() {
    let mut sc = scene();
    let (_, at) = planet(&mut sc);
    let cam = sc.camera();
    sc.play(cam.anim().follow(at.clone()));
    sc.set(cam, |cam| cam.height = 4.0);
    let before = sc.get(cam).focus;
    sc.wait(1.0);
    let after = sc.get(cam).focus;
    assert!((after - before).length() > 1.0, "it still follows it");
    // from where it is now
    sc.set(cam, |cam| cam.focus += UP);
    assert!((sc.get(cam).focus - after - UP).length() < 1e-4);
    sc.wait(1.0);
    assert!((sc.get(cam).focus - after - UP).length() < 1e-4);
    // and so does a step of one's own
    sc.play(cam.anim().follow(at));
    sc.play(cam.anim().to(|cam| cam.focus = LEFT));
    sc.wait(1.0);
    assert_eq!(sc.get(cam).focus, LEFT);
}

/// The point is not in the middle, but always at the same place.
#[test]
fn a_shift_stays() {
    for together in [false, true] {
        let mut sc = scene();
        let (angle, at) = planet(&mut sc);
        let cam = sc.camera();
        if together {
            sc.play(cam.anim().zoom(2.0).follow(at).shift(UP));
        } else {
            sc.play(cam.anim().zoom(2.0).follow(at));
            sc.play(cam.anim().shift(UP));
        }
        let from = sc.time();
        sc.wait(2.0);
        let to = sc.time();
        sc.play(cam.anim().move_to(RIGHT));
        assert_eq!(sc.get(cam).focus, RIGHT);
        let tl = sc.finish();
        for t in times(from, to) {
            let at = seen(&tl, angle, t);
            assert!((at - Vec2::new(0.0, -2.0)).length() < PIXEL, "{at}");
        }
    }
}

/// Of two in the same builder, the last one counts.
#[test]
fn the_last_one_counts() {
    let mut sc = scene();
    let dot = Dot(UP).on(&mut sc);
    let cam = sc.camera();
    sc.play(cam.anim().move_to(LEFT).follow(dot));
    sc.play(dot.anim().shift(UP));
    assert!((sc.get(cam).focus - UP * 2.0).length() < 1e-5);
    sc.play(cam.anim().follow(dot).move_to(LEFT));
    sc.play(dot.anim().shift(UP));
    assert_eq!(sc.get(cam).focus, LEFT);
}

/// At coordinates that are not there yet, it waits where it was.
#[test]
fn a_point_that_is_nowhere() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    let at = Follow(move |cx| {
        let x = cx.value(x);
        if x > 0.5 { RIGHT * x } else { Vec3::NAN }
    });
    let cam = sc.camera();
    sc.set(cam, |cam| cam.focus = UP);
    sc.play(cam.anim().follow(at));
    assert_eq!(sc.get(cam).focus, UP);
    sc.set(x, |x| x.value = 2.0);
    assert_eq!(sc.get(cam).focus, RIGHT * 2.0);
    sc.set(x, |x| x.value = 0.0);
    sc.play(cam.anim().zoom(2.0));
    assert!(sc.get(cam).focus.is_finite());
}

/// What an updater of the scene does goes on top.
#[test]
fn an_updater_of_the_scene_too() {
    let mut sc = scene();
    let dot = Dot(RIGHT).on(&mut sc);
    let cam = sc.camera();
    sc.always(cam, |cam, _| cam.focus += UP);
    sc.play(cam.anim().follow(dot));
    assert!((sc.get(cam).focus - RIGHT - UP).length() < 1e-5);
    sc.clear_updaters(cam);
    sc.play(dot.anim().shift(RIGHT));
}

#[test]
fn in_a_group_with_a_time_of_its_own() {
    let mut sc = scene();
    let (angle, at) = planet(&mut sc);
    let dot = Dot(UP).on(&mut sc);
    let cam = sc.camera().anim().zoom(2.0).follow(at);
    sc.play((cam, dot.anim().shift(DOWN)).duration(3.0));
    let from = sc.time();
    sc.wait(1.0);
    let to = sc.time();
    let tl = sc.finish();
    no_jumps(&tl, 0.02, to, 8.0, 0.6);
    for t in times(from, to) {
        assert!(seen(&tl, angle, t).length() < PIXEL);
    }
}

#[test]
fn any_order_of_frames() {
    let film = || {
        let mut sc = scene();
        let (_, at) = planet(&mut sc);
        let cam = sc.camera();
        sc.play(cam.anim().zoom(2.0).follow(at));
        sc.wait(1.0);
        sc.play(cam.anim().reset());
        sc.finish()
    };
    let (tl, back) = (film(), film());
    let ts: Vec<f32> = times(0.0, 3.0).collect();
    let mut backwards: Vec<_> = (ts.iter().rev())
        .map(|t| back.frame_at(*t).unwrap().camera)
        .collect();
    backwards.reverse();
    for (t, camera) in ts.iter().zip(backwards) {
        assert_eq!(tl.frame_at(*t).unwrap().camera, camera);
    }
}

/// Going back to a point that it has left does not mix it with the others.
#[test]
fn many_points_one_after_another() {
    let mut sc = scene();
    let dots = [0, 1, 2, 3, 4, 5].map(|i| Dot(RIGHT * i as f32).on(&mut sc));
    let cam = sc.camera();
    for dot in dots.iter().chain(&dots) {
        sc.play(cam.anim().follow(*dot).duration(0.2));
    }
    for dot in dots {
        // and those that are left half way
        sc.play(cam.anim().follow(dot).duration(0.2).rate(|t: f32| t / 2.0));
        assert!(sc.get(cam).focus.is_finite());
    }
    sc.play(cam.anim().follow(dots[1]));
    assert!((sc.get(cam).focus - RIGHT).length() < 1e-5);
}

#[test]
#[should_panic(expected = "another scene")]
fn a_point_of_another_scene() {
    let mut other = scene();
    other.add(Dot(ORIGIN));
    let dot = other.add(Dot(ORIGIN));
    let mut sc = scene();
    sc.play(sc.camera().anim().follow(dot));
}
