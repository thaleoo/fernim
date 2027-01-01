use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::EvalError;

fn scene60() -> Scene {
    Scene::new(SceneConfig {
        fps: 60,
        ..Default::default()
    })
}

/// A test animation defined outside the crate: moves a tracker to `to` in 2 s, linearly.
struct MoveTo(Handle<ValueTracker>, f32);

impl Animation for MoveTo {
    fn duration(&self) -> f32 {
        2.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let from = rec.state(self.0).value();
        let to = self.1;
        rec.animate(self.0, 0.0, 2.0, Rate::new(linear), move |a: f32| {
            ValueTracker::new(from + (to - from) * a)
        });
    }
}

/// Two overlapping MoveTo on the same item in a single `play`.
struct Twice(Handle<ValueTracker>);

impl Animation for Twice {
    fn duration(&self) -> f32 {
        2.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        rec.animate(self.0, 0.0, 2.0, Rate::new(linear), |a: f32| {
            ValueTracker::new(a)
        });
        rec.animate(self.0, 1.0, 1.0, Rate::new(linear), |a: f32| {
            ValueTracker::new(-a)
        });
    }
}

/// Two consecutive stretches (no overlap) on the same item.
struct TwoSteps(Handle<ValueTracker>);

impl Animation for TwoSteps {
    fn duration(&self) -> f32 {
        2.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        rec.animate(self.0, 0.0, 1.0, Rate::new(linear), |a: f32| {
            ValueTracker::new(a)
        });
        let mid = rec.state(self.0).value();
        rec.animate(self.0, 1.0, 1.0, Rate::new(linear), move |a: f32| {
            ValueTracker::new(mid + a)
        });
    }
}

/// Shows a hidden item, hides it at the end, and sets a state in the middle of another one.
struct ShowHide(Handle<VItem>, Handle<ValueTracker>);

impl Animation for ShowHide {
    fn duration(&self) -> f32 {
        1.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        assert_eq!(rec.start(), 1.0);
        rec.show(self.0, 0.0);
        rec.hide(self.0, 1.0);
        rec.set_state(self.1, 0.5, ValueTracker::new(7.0));
    }
}

/// Ends after the end of its `play`.
struct TooLong(Handle<ValueTracker>);

impl Animation for TooLong {
    fn duration(&self) -> f32 {
        1.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        rec.animate(self.0, 0.5, 1.0, Rate::new(linear), |a: f32| {
            ValueTracker::new(a)
        });
    }
}

#[test]
fn add_get_roundtrip() {
    let mut sc = Scene::new(Default::default());
    let h = sc.add(Square::new(1.0));
    assert!((sc.get(h).width() - 1.0).abs() < 1e-5);
}

#[test]
fn default_config() {
    let c = SceneConfig::default();
    assert_eq!((c.fps, c.width, c.height), (60, 1920, 1080));
    assert_eq!(c.background, BACKGROUND);
}

#[test]
fn wait_advances_and_frames() {
    let mut sc = scene60();
    sc.add(Circle::new(1.0));
    sc.wait(1.0);
    assert_eq!(sc.time(), 1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_count(), 60);
    assert_eq!(tl.frame_time(59), 59.0 / 60.0);
}

#[test]
fn custom_animation_moves_tracker() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.play(MoveTo(h, 10.0));
    assert_eq!(sc.time(), 2.0);
    assert_eq!(sc.value(h), 10.0);
    let tl = sc.finish();
    assert_eq!(tl.duration(), 2.0);
    assert!((tl.eval_item(h, 1.0).unwrap().value() - 5.0).abs() < 1e-5);
    assert_eq!(tl.eval_item(h, 2.0).unwrap().value(), 10.0);
}

#[test]
fn consecutive_animations_same_item_ok() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.play(TwoSteps(h));
    assert_eq!(sc.value(h), 2.0);
    let tl = sc.finish();
    assert!((tl.eval_item(h, 0.5).unwrap().value() - 0.5).abs() < 1e-5);
    assert!((tl.eval_item(h, 1.5).unwrap().value() - 1.5).abs() < 1e-5);
}

#[test]
fn hidden_item_not_in_frame() {
    let mut sc = scene60();
    let _h = sc.add_hidden(Square::new(1.0));
    sc.wait(1.0);
    assert!(sc.finish().frame_at(0.5).unwrap().items.is_empty());
}

#[test]
fn remove_hides_from_cursor() {
    let mut sc = scene60();
    let h = sc.add(Square::new(1.0));
    sc.wait(1.0);
    sc.remove(h);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_at(0.5).unwrap().items.len(), 1);
    assert_eq!(tl.frame_at(1.5).unwrap().items.len(), 0);
    assert!(tl.eval_item(h, 1.5).is_none());
}

#[test]
fn set_while_hidden_keeps_hidden_then_show_uses_new_state() {
    let mut sc = scene60();
    let h = sc.add(Square::new(1.0));
    sc.wait(1.0);
    sc.remove(h);
    sc.set(h, |v| v.stroke.width = 9.0);
    sc.wait(1.0);
    sc.show(h);
    sc.wait(1.0);
    assert_eq!(sc.get(h).stroke.width, 9.0);
    let tl = sc.finish();
    assert!(tl.eval_item(h, 1.5).is_none());
    assert_eq!(tl.eval_item(h, 2.5).unwrap().stroke.width, 9.0);
    assert_ne!(tl.eval_item(h, 0.5).unwrap().stroke.width, 9.0);
}

#[test]
fn set_records_hold_at_cursor() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(1.0));
    sc.wait(1.0);
    sc.set(h, |v| v.value = 3.0);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.5).unwrap().value(), 1.0);
    assert_eq!(tl.eval_item(h, 1.5).unwrap().value(), 3.0);
}

#[test]
fn recorder_show_hide_set_state() {
    let mut sc = scene60();
    let v = sc.add_hidden(Square::new(1.0));
    let t = sc.add(ValueTracker::new(0.0));
    sc.wait(1.0);
    sc.play(ShowHide(v, t));
    assert_eq!(sc.value(t), 7.0);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(v, 0.5).is_none());
    assert!(tl.eval_item(v, 1.5).is_some());
    assert!(tl.eval_item(v, 2.5).is_none());
    assert_eq!(tl.eval_item(t, 1.25).unwrap().value(), 0.0);
    assert_eq!(tl.eval_item(t, 1.75).unwrap().value(), 7.0);
}

#[test]
fn zero_duration_ok() {
    let mut sc = scene60();
    sc.add(Circle::new(1.0));
    sc.wait(0.0);
    let tl = sc.finish();
    assert_eq!(tl.duration(), 0.0);
    assert_eq!(tl.frame_count(), 0);
}

#[test]
#[should_panic(expected = "fernim: invalid duration")]
fn negative_wait_panics() {
    let mut sc = scene60();
    sc.wait(-1.0);
}

#[test]
#[should_panic(expected = "fernim: invalid duration")]
fn nan_wait_panics() {
    let mut sc = scene60();
    sc.wait(f32::NAN);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn foreign_handle_panics() {
    let mut sc1 = scene60();
    let sc2 = scene60();
    let h = sc1.add(Square::new(1.0));
    sc2.get(h);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn foreign_handle_in_timeline_panics() {
    let mut sc1 = scene60();
    let mut sc2 = scene60();
    let h = sc1.add(Square::new(1.0));
    sc2.add(Square::new(1.0));
    let _ = sc2.finish().eval_item(h, 0.0);
}

#[test]
#[should_panic(expected = "fernim: two animations target ValueTracker#0 at the same time")]
fn overlap_panics() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.play(Twice(h));
}

#[test]
#[should_panic(expected = "fernim: two animations target speed at the same time")]
fn overlap_panic_uses_custom_name() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.name(h, "speed");
    sc.play(Twice(h));
}

#[test]
#[should_panic(expected = "fernim: ")]
fn animation_past_play_end_panics() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.play(TooLong(h));
}

#[test]
fn frame_at_clamps() {
    let mut sc = scene60();
    sc.add(Circle::new(1.0));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_at(-1.0).unwrap().time, 0.0);
    assert_eq!(tl.frame_at(5.0).unwrap().time, 1.0);
    assert!(matches!(tl.frame_at(f32::NAN), Err(EvalError::InvalidTime)));
}

#[test]
fn z_order_stable() {
    let mut sc = scene60();
    let a = sc.add(Square::new(1.0));
    sc.set(a, |v| {
        v.z_index = 1;
        v.stroke.width = 1.0;
    });
    let b = sc.add(Square::new(1.0));
    sc.set(b, |v| v.stroke.width = 2.0);
    sc.wait(1.0);
    let f = sc.finish().frame_at(0.5).unwrap();
    assert_eq!(f.items.len(), 2);
    assert_eq!(f.items[0].stroke.width, 2.0);
    assert_eq!(f.items[1].stroke.width, 1.0);
}

#[test]
fn long_scene_frame_count_does_not_drift() {
    let mut sc = scene60();
    sc.add(Circle::new(1.0));
    for _ in 0..6000 {
        sc.wait(0.1);
    }
    assert!((sc.time() - 600.0).abs() < 1e-3);
    assert_eq!(sc.finish().frame_count(), 36000);
}

/// Ends just past the end of its `play`, within the rounding tolerance.
struct Overshoot(Handle<ValueTracker>, f32);

impl Animation for Overshoot {
    fn duration(&self) -> f32 {
        1.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let to = self.1;
        rec.animate(self.0, 0.0, 1.00005, Rate::new(linear), move |a: f32| {
            ValueTracker::new(to * a)
        });
    }
}

#[test]
fn overshoot_within_eps_is_clamped_to_play_end() {
    let mut sc = scene60();
    let h = sc.add(ValueTracker::new(0.0));
    sc.play(Overshoot(h, 4.0));
    assert_eq!(sc.time(), 1.0);
    sc.set(h, |v| v.value += 1.0);
    sc.play(Overshoot(h, 8.0));
    assert_eq!(sc.time(), 2.0);
    sc.set(h, |v| v.value += 1.0);
    let tl = sc.finish();
    assert_eq!(tl.duration(), 2.0);
    assert_eq!(tl.eval_item(h, 2.0).unwrap().value(), 9.0);
    // just before the end of each play the value is close to the animation's final state
    assert!((tl.eval_item(h, 0.9999).unwrap().value() - 4.0).abs() < 1e-2);
    assert!((tl.eval_item(h, 1.9999).unwrap().value() - 8.0).abs() < 1e-2);
}

/// Goes from 0 to 1 in as many stretches as it is told, each one as long as the others.
struct InStretches(Handle<ValueTracker>, f32, usize);

impl Animation for InStretches {
    fn duration(&self) -> f32 {
        self.1
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let each = self.1 / self.2 as f32;
        for i in 0..self.2 {
            let from = rec.state(self.0).value();
            let step = 1.0 / self.2 as f32;
            rec.animate(self.0, i as f32 * each, each, Rate::new(linear), move |a| {
                ValueTracker::new(from + step * a)
            });
        }
    }
}

/// Whatever the rounding of their times is, there is no gap between them, and they do not count
/// as two animations at once.
#[test]
fn stretches_that_are_one_after_another_join() {
    for start in [0.0, 0.1, 7.3, 1000.7] {
        for duration in [0.137, 1.1, 2.9, 61.7] {
            for n in [2, 3, 7, 30] {
                for is_inside in [false, true] {
                    let mut sc = Scene::new(SceneConfig::default());
                    let h = sc.add(ValueTracker::new(0.0));
                    sc.wait(start + 0.01);
                    let from = sc.time();
                    let all = InStretches(h, duration, n);
                    if is_inside {
                        sc.play(Succession((all, Wait(duration))).duration(duration));
                    } else {
                        sc.play(all);
                    }
                    let lasts = if is_inside { duration / 2.0 } else { duration };
                    let tl = sc.finish();
                    for i in 0..=200 {
                        let part = i as f32 / 200.0;
                        let got = tl.eval_item(h, from + part * lasts).unwrap().value();
                        assert!(
                            (got - part).abs() < 2e-3,
                            "{start} {duration} {n}: {got}, not {part}"
                        );
                    }
                }
            }
        }
    }
}
