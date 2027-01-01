//! `run` and `spin`: what goes on by itself.

use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn value(tl: &Timeline, x: Handle<ValueTracker>, t: f32) -> f32 {
    tl.eval_item(x, t).unwrap().value()
}

#[track_caller]
fn assert_near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// How often the speed is measured.
const STEP: f32 = 1.0 / 128.0;

/// The speed of `f` at each step over `[0, end]`.
fn speeds(f: impl Fn(f32) -> f32, end: f32) -> Vec<f32> {
    let at: Vec<f32> = (0..=(end / STEP) as usize)
        .map(|k| f(k as f32 * STEP))
        .collect();
    at.windows(2).map(|w| (w[1] - w[0]) / STEP).collect()
}

/// The speed of `x` never changes by more than `most` in a second, not even for an instant.
#[track_caller]
fn assert_smooth(tl: &Timeline, x: Handle<ValueTracker>, most: f32) {
    let speeds = speeds(|t| value(tl, x, t), tl.duration());
    for (k, w) in speeds.windows(2).enumerate() {
        let (by, at) = ((w[1] - w[0]).abs(), k as f32 * STEP);
        assert!(
            by <= most * STEP + 2e-3,
            "from {} to {} at {at}",
            w[0],
            w[1]
        );
    }
}

/// How much the speed changes in a second, in the mean, in the fastest change that is needed to
/// go `far` in `seconds` from `speed`.
fn steepest(speed: f32, far: f32, seconds: f32) -> f32 {
    let (far, speed) = (far.abs(), speed.abs());
    let ramp = (seconds / 2.0).min(1.0);
    let cruise = far / (seconds - ramp);
    // if it stops on the way
    let ramp = if speed > 0.0 {
        ramp.min(2.0 * far / speed)
    } else {
        ramp
    };
    speed.max(cruise) / ramp
}

#[test]
fn it_goes_on_during_waits_and_plays() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(1.0));
    let dot = sc.add(Dot(ORIGIN));
    sc.play(x.run(2.0));
    assert_near(sc.value(x), 2.0, 1e-5);
    sc.wait(2.0);
    assert_near(sc.value(x), 6.0, 1e-5);
    sc.play(dot.anim().shift(UP));
    assert_near(sc.value(x), 8.0, 1e-5);
    sc.play(x.run(0.0));
    assert_near(sc.value(x), 9.0, 1e-5);
    sc.wait(1.0);
    assert_near(sc.value(x), 9.0, 1e-5);
    let tl = sc.finish();
    for (t, want) in [(0.0, 1.0), (1.5, 3.0), (3.5, 7.0), (4.0, 8.0), (5.5, 9.0)] {
        assert_near(value(&tl, x, t), want, 1e-5);
    }
}

#[test]
fn speed_is_continuous() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.wait(0.5);
    sc.play(x.run(2.0));
    sc.wait(0.3);
    sc.play(x.run(0.5).duration(0.7));
    sc.play(x.run(3.0));
    sc.play(x.run(1.0).until(9.0));
    sc.play(x.run_until(12.0));
    sc.wait(0.4);
    sc.play(x.run_until(13.0));
    sc.play(x.run_until(10.0).duration(3.0));
    sc.play(x.run(-1.0));
    sc.play(x.run(1.5).duration(2.0));
    sc.play(x.run_until(20.0).duration(4.0));
    sc.wait(0.5);
    assert_eq!(sc.value(x), 20.0);
    assert_smooth(&sc.finish(), x, 13.0);
}

#[test]
fn a_change_averages_both_speeds() {
    for (from, to, seconds) in [(0.0, 3.0, 1.0), (3.0, 1.0, 2.5), (2.0, -2.0, 1.0)] {
        let mut sc = scene();
        let x = sc.add(ValueTracker(0.0));
        sc.play(x.run(from));
        let (start, before) = (sc.time(), sc.value(x));
        sc.play(x.run(to).duration(seconds));
        assert_eq!(sc.time(), start + seconds);
        let gone = sc.value(x) - before;
        assert_near(gone, (from + to) / 2.0 * seconds, 1e-5);
        // it is symmetric: in the middle it has the mean of both
        let tl = sc.finish();
        let middle = start + seconds / 2.0;
        let speed = (value(&tl, x, middle + 0.01) - value(&tl, x, middle - 0.01)) / 0.02;
        assert_near(speed, (from + to) / 2.0, 1e-2);
    }
}

#[test]
fn until_arrives_with_that_speed() {
    // the speed before, the one it arrives with, how far, and the duration if it is told
    let cases = [
        (0.3, 0.05, 1.0, None),
        (0.3, 0.05, 0.1, None),
        (0.0, 2.0, 1.0, None),
        (1.0, 0.0, 0.2, None),
        (1.0, 1.0, 5.0, None),
        (-1.0, -0.5, -3.0, None),
        (0.3, 0.05, 1.0, Some(9.0)),
        (0.3, 0.05, 1.0, Some(0.5)),
    ];
    for (from, to, far, told) in cases {
        let mut sc = scene();
        let x = sc.add(ValueTracker(0.0));
        sc.play(x.run(from));
        let (start, goal) = (sc.time(), sc.value(x) + far);
        let run = x.run(to).until(goal);
        match told {
            Some(seconds) => sc.play(run.duration(seconds)),
            None => sc.play(run),
        }
        let want = told.unwrap_or(2.0 * far / (from + to));
        assert_near(sc.time() - start, want, 1e-4);
        assert_eq!(sc.value(x), goal);
        sc.wait(1.0);
        assert_near(sc.value(x), goal + to, 1e-5);
        assert_smooth(&sc.finish(), x, 1.5 * steepest(from, far, want));
    }
}

#[test]
fn run_until_ends_exactly_there() {
    let goal = 7.3f32;
    // the speed before, how far, the duration that is told, and the one that it takes
    let cases = [
        (0.0, 3.0, None, 1.0),
        (0.0, -3.0, None, 1.0),
        (0.0, 3.0, Some(5.0), 5.0),
        (0.0, 0.0, None, 1.0),
        // at the speed that it has, braking in the last second
        (2.0, 10.0, None, 5.5),
        (2.0, 1.5, None, 1.25),
        (2.0, 1.0, None, 1.0),
        // there is no room for a whole second
        (2.0, 0.25, None, 0.25),
        (2.0, 10.0, Some(2.0), 2.0),
        (2.0, 10.0, Some(0.5), 0.5),
        // too much time: it stops on the way, and does not go back
        (2.0, 1.0, Some(20.0), 20.0),
        (2.0, 0.1, Some(3.0), 3.0),
        (-1.0, -4.0, None, 4.5),
    ];
    for (speed, far, told, want) in cases {
        let mut sc = scene();
        let x = sc.add(ValueTracker(goal - far - speed / 2.0));
        if speed != 0.0 {
            sc.play(x.run(speed));
        }
        let start = sc.time();
        match told {
            Some(seconds) => sc.play(x.run_until(goal).duration(seconds)),
            None => sc.play(x.run_until(goal)),
        }
        assert_near(sc.time() - start, want, 1e-4);
        assert_eq!(sc.value(x), goal);
        let end = sc.time();
        sc.wait(1.0);
        assert_eq!(sc.value(x), goal);
        let tl = sc.finish();
        assert_eq!(value(&tl, x, end), goal);
        assert_smooth(&tl, x, 1.5 * steepest(speed, far, want));
        let back = speeds(|t| value(&tl, x, t), tl.duration());
        let is_forward = back.iter().all(|v| v * (far + speed).signum() >= -1e-3);
        assert!(is_forward, "{speed}, {far}, {told:?}");
    }
    // the last second is the only one in which the speed changes
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(2.0));
    sc.play(x.run_until(2.5));
    let tl = sc.finish();
    assert_near(tl.duration(), 2.25, 1e-5);
    assert_near(value(&tl, x, 1.25), 1.5, 1e-4);
}

#[test]
fn in_a_stretched_group() {
    for seconds in [0.7, 1.0, 3.0, 12.0] {
        let mut sc = scene();
        let x = sc.add(ValueTracker(0.0));
        let dot = sc.add(Dot(ORIGIN));
        sc.play(x.run(1.0));
        let until = x.run_until(6.0);
        sc.play((until, dot.anim().shift(UP)).duration(seconds));
        assert_near(sc.time(), 1.0 + seconds, 1e-5);
        assert_eq!(sc.value(x), 6.0);
        sc.play((x.run(2.0), Wait(2.0)).duration(seconds));
        assert_near(sc.value(x), 6.0 + 1.5 * seconds, 1e-4);
        let goal = sc.value(x) + 4.0;
        sc.play((x.run(1.0).until(goal), Wait(0.1)).duration(seconds));
        assert_near(sc.value(x), goal, 1e-5);
        assert_smooth(&sc.finish(), x, 100.0);
    }
}

#[test]
fn after_another_in_a_succession() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(Succession((
        x.run(2.0),
        Wait(0.5),
        x.run_until(5.0).duration(3.0),
        x.anim().value(4.0),
        x.run(-1.0),
    )));
    assert_near(sc.value(x), 3.5, 1e-5);
    sc.wait(1.0);
    let tl = sc.finish();
    for (t, want) in [(1.5, 2.0), (4.5, 5.0), (5.5, 4.0), (6.5, 3.5), (7.5, 2.5)] {
        assert_near(value(&tl, x, t), want, 1e-4);
    }
    assert_smooth(&tl, x, 30.0);
}

/// An animation of one's own that gives a value at once.
struct Put(Handle<ValueTracker>, f32);

impl Animation for Put {
    fn duration(&self) -> f32 {
        0.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        rec.set_state(self.0, 0.0, ValueTracker(self.1));
    }
}

/// In the same `play` too, and with animations that do not say that they change the value.
#[test]
fn once_stopped_anything_can_change_it() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    let until = |value: f32| x.run_until(value).duration(1.0);
    sc.play(Succession((
        until(5.0),
        x.anim().to(|x| x.value += 4.0),
        until(1.0),
        Put(x, 3.0),
        Wait(1.0),
        until(4.0),
        x.anim().value(6.0).rate(there_and_back),
        x.run(2.0),
    )));
    assert_eq!(sc.value(x), 5.0);
    sc.wait(1.0);
    let tl = sc.finish();
    let want = [
        (1.0, 5.0),
        (1.5, 7.0),
        (2.0, 9.0),
        (3.0, 3.0),
        (4.0, 3.0),
        (5.0, 4.0),
        (5.5, 6.0),
        (6.0, 4.0),
        (7.0, 5.0),
        (8.0, 7.0),
    ];
    for (t, want) in want {
        assert_near(value(&tl, x, t), want, 1e-4);
    }
}

/// `sc.get` gives the same just before and after the value is handed back to the item, also with
/// updaters on top of it, whichever was first.
#[test]
fn nothing_jumps_when_it_is_handed_back() {
    for updater_first in [true, false] {
        let mut sc = scene();
        let x = sc.add(ValueTracker(0.0));
        let on_top = |sc: &mut Scene| sc.always(x, |x, _| x.value += 100.0);
        if updater_first {
            on_top(&mut sc);
        }
        sc.play(x.run(1.0));
        if !updater_first {
            on_top(&mut sc);
        }
        assert_near(sc.value(x), 100.5, 1e-4);
        sc.play(x.run(0.0));
        let before = sc.value(x);
        assert_near(before, 101.0, 1e-4);
        sc.always(sc.camera(), |_, _| {});
        assert_eq!(sc.value(x), before);
        sc.wait(0.5);
        let tl = sc.finish();
        assert_eq!(value(&tl, x, 2.0f32.next_down()), before);
        assert_eq!(value(&tl, x, 2.2), before);
    }
}

// ---- Errors ----

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 cannot run at NaN per second")]
fn a_speed_that_is_not_finite() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(f32::NAN));
}

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 cannot run until 1: it is at 2")]
fn a_goal_that_was_passed() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(4.0));
    sc.play(x.run_until(1.0));
}

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 cannot run until 1: it is at 0")]
fn until_with_a_speed_to_the_other_side() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(-1.0).until(1.0));
}

#[test]
#[should_panic(expected = "use `run_until`")]
fn until_without_any_speed() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(0.0).until(1.0));
}

#[test]
#[should_panic(expected = "stop it before with `run(0.0)`")]
fn set_value_while_it_runs() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(1.0));
    sc.wait(1.0);
    sc.play(x.anim().value(3.0));
}

#[test]
#[should_panic(expected = "runs by itself, and another animation cannot change it")]
fn to_while_it_runs() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(1.0));
    sc.play(x.anim().to(|x| x.value = 9.0));
}

#[test]
#[should_panic(expected = "runs by itself, and another animation cannot change it")]
fn to_and_run_at_once() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play((x.anim().to(|x| x.value = 9.0), x.run(1.0)));
}

#[test]
#[should_panic(expected = "runs by itself, and another animation cannot change it")]
fn to_after_it_runs() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    let later = Succession((Wait(2.0), x.anim().to(|x| x.value = 9.0)));
    sc.play((later, x.run(1.0)));
}

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 cannot run while it is simulated")]
fn run_while_it_is_simulated() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.simulate(x, |x, _, dt| x.value += dt);
    sc.play(x.run(1.0));
}

#[test]
#[should_panic(expected = "fernim: ValueTracker#0 cannot be simulated while it runs by itself")]
fn simulated_while_it_runs() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(1.0));
    sc.simulate(x, |x, _, dt| x.value += dt);
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn of_another_scene() {
    let mut other = scene();
    other.add(Dot(ORIGIN));
    let x = other.add(ValueTracker(0.0));
    scene().play(x.run(1.0));
}
