//! A camera that turns by itself: `spin` and `spin_until`.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use std::f32::consts::TAU;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// How far two angles are, in whatever turn each one is.
fn apart(a: f32, b: f32) -> f32 {
    let turns = (a - b) / TAU;
    ((turns - turns.round()) * TAU).abs()
}

/// The camera at each of `n` instants of the timeline.
fn cameras(tl: &Timeline, n: usize) -> Vec<Camera> {
    let at = |i: usize| tl.duration() * i as f32 / n as f32;
    (0..=n)
        .map(|i| tl.frame_at(at(i)).unwrap().camera)
        .collect()
}

/// The largest change of speed of the turn between frames, in turns per second.
fn jerk(tl: &Timeline) -> f32 {
    let n = (tl.duration() * 60.0).round() as usize;
    let cams = cameras(tl, n);
    let speed = |w: &[Camera]| {
        let turns = (w[1].theta - w[0].theta) / TAU;
        (turns - turns.round()) * 60.0
    };
    let speeds: Vec<f32> = cams.windows(2).map(speed).collect();
    speeds
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn it_goes_on_during_plays_and_waits() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.1)); // 0.05 turns
    sc.wait(2.0); // 0.2
    let dot = sc.add(Dot(ORIGIN));
    sc.play(dot.anim().shift(RIGHT)); // 0.1
    assert!(apart(sc.get(cam).theta, 0.35 * TAU) < 1e-4);
    sc.play(cam.spin(0.0)); // 0.05
    sc.wait(1.0);
    assert!(apart(sc.get(cam).theta, 0.4 * TAU) < 1e-4);
    let tl = sc.finish();
    assert!(apart(tl.frame_at(3.0).unwrap().camera.theta, 0.25 * TAU) < 1e-4);
    assert!(jerk(&tl) < 0.005, "{}", jerk(&tl));
}

#[test]
fn the_other_steps_work_meanwhile() {
    let mut sc = scene();
    let cam = sc.camera();
    let dot = sc.add(Dot(RIGHT));
    sc.play((cam.spin(0.2), cam.anim().orbit_by(0.0, 60.0 * DEGREES)));
    sc.play(cam.anim().zoom(2.0).follow(dot).fov(0.5).roll(0.1));
    sc.play(dot.anim().shift(UP));
    let now = *sc.get(cam);
    assert!(apart(now.theta, 0.5 * TAU) < 1e-4);
    assert_eq!((now.phi, now.height), (60.0 * DEGREES, 4.0));
    assert!((now.focus - (RIGHT + UP)).length() < 1e-4);
    assert!(jerk(&sc.finish()) < 0.01);
}

#[test]
fn orbit_by_goes_on_top() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.1));
    sc.play(cam.anim().orbit_by(0.25 * TAU, 0.3));
    assert!(apart(sc.get(cam).theta, 0.4 * TAU) < 1e-4);
    sc.wait(1.0); // and it goes on turning
    assert!(apart(sc.get(cam).theta, 0.5 * TAU) < 1e-4);
    assert!((sc.get(cam).phi - 0.3).abs() < 1e-5);
}

#[test]
fn orbit_and_reset_stop_it_without_jumps() {
    for reset in [false, true] {
        let mut sc = scene();
        let cam = sc.camera();
        sc.play(cam.spin(0.3));
        sc.wait(8.0); // more than two turns
        let anim = cam.anim();
        let (anim, end) = if reset {
            (anim.reset(), 0.0)
        } else {
            (anim.orbit(1.0, 0.5), 1.0)
        };
        sc.play(anim.duration(2.0));
        assert!(apart(sc.get(cam).theta, end) < 1e-4, "{reset}");
        sc.wait(1.0);
        assert!(apart(sc.get(cam).theta, end) < 1e-4, "{reset}");
        let tl = sc.finish();
        assert!(jerk(&tl) < 0.05, "{reset}: {}", jerk(&tl));
        // by the short way: it never goes faster than what half a turn needs
        let cams = cameras(&tl, 660);
        let fastest = cams.windows(2).map(|w| apart(w[0].theta, w[1].theta));
        assert!(fastest.fold(0.0, f32::max) * 60.0 / TAU < 1.0);
    }
}

#[test]
fn after_it_has_stopped_reset_goes_the_short_way() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.5));
    sc.wait(6.0);
    sc.play(cam.spin(0.0)); // 3.5 turns
    sc.play(cam.spin_until(4.1).duration(2.0));
    let t = sc.time();
    sc.play(cam.anim().reset());
    let tl = sc.finish();
    let half = tl.frame_at(t + 0.5).unwrap().camera.theta;
    assert!((half - 0.05 * TAU).abs() < 1e-3, "{half}");
    assert_eq!(tl.frame_at(t + 1.0).unwrap().camera, Camera::default());
}

#[test]
fn until_a_turn() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.25));
    sc.play(cam.spin_until(1.0));
    // 0.125 turns in the first second, and then 0.875 at 0.25 per second and half a second more
    assert!((sc.time() - (1.0 + 3.5 + 0.5)).abs() < 1e-4);
    assert!(apart(sc.get(cam).theta, 0.0) < 1e-4);
    sc.play(cam.spin(0.1).until(0.05));
    assert!(apart(sc.get(cam).theta, 0.05 * TAU) < 1e-4);
}

#[test]
fn a_long_one_is_as_smooth_as_a_short_one() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.02));
    sc.wait(900.0);
    let tl = sc.finish();
    let speed = |t: f32| {
        let at = |t: f32| tl.frame_at(t).unwrap().camera.theta;
        apart(at(t + 1.0), at(t)) / TAU
    };
    for t in [10.0, 450.0, 890.0] {
        assert!((speed(t) - 0.02).abs() < 1e-4, "{t}: {}", speed(t));
    }
}

#[test]
fn a_frame_does_not_depend_on_the_others() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.3));
    sc.play(cam.anim().orbit_by(1.0, 0.2));
    sc.play(cam.anim().reset());
    let tl = sc.finish();
    let there: Vec<Camera> = cameras(&tl, 90);
    let back = (0..=90).rev().map(|i| tl.duration() * i as f32 / 90.0);
    let mut back: Vec<Camera> = back.map(|t| tl.frame_at(t).unwrap().camera).collect();
    back.reverse();
    assert_eq!(there, back);
}

#[test]
fn frame_fits_what_is_seen_when_it_ends() {
    let mut sc = scene();
    let cam = sc.camera();
    let line = sc.add(Line(LEFT * 3.0, RIGHT * 3.0));
    sc.play(cam.spin(0.25)); // an eighth of a turn, and the next one ends at three
    sc.play(cam.anim().frame(line, 0.5));
    let still = {
        let mut sc = scene();
        let cam = sc.camera();
        let line = sc.add(Line(LEFT * 3.0, RIGHT * 3.0));
        sc.set(cam, |cam| cam.theta = 0.375 * TAU);
        sc.play(cam.anim().frame(line, 0.5));
        sc.get(cam).height
    };
    assert!((sc.get(cam).height - still).abs() < 1e-3);
}

#[test]
#[should_panic(expected = "stop it before")]
fn a_closure_cannot_turn_it_meanwhile() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play(cam.spin(0.1));
    sc.set(cam, |cam| cam.theta = 1.0);
}

#[test]
#[should_panic(expected = "at the same time")]
fn two_at_once() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.play((cam.spin(0.1), cam.spin(0.2)));
}
