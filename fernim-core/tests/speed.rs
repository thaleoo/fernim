//! `ChangeSpeed`.

use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Slow in the middle: 0.4 s, 0.1 / 0.55, 0.1 / 0.1 and the same back.
const SLOW: [(f32, f32); 4] = [(0.4, 1.0), (0.45, 0.1), (0.55, 0.1), (0.6, 1.0)];
const SLOW_LASTS: f32 = 0.4 + 0.05 / 0.55 + 1.0 + 0.05 / 0.55 + 0.4;

fn x(tl: &Timeline, h: Handle<VItem>, t: f32) -> f32 {
    tl.eval_item(h, t).unwrap().center().x
}

#[track_caller]
fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-4, "{got} is not {want}");
}

#[test]
fn it_slows_down_where_it_says() {
    let mut sc = scene();
    let dot = sc.add(Square(1.0));
    sc.play(ChangeSpeed(dot.anim().shift(RIGHT).rate(linear), SLOW));
    near(sc.time(), SLOW_LASTS);
    let tl = sc.finish();
    near(x(&tl, dot, 0.0), 0.0);
    near(x(&tl, dot, 0.2), 0.2);
    near(x(&tl, dot, 0.4), 0.4);
    near(x(&tl, dot, SLOW_LASTS / 2.0), 0.5);
    near(x(&tl, dot, SLOW_LASTS / 2.0 + 0.2), 0.52);
    near(x(&tl, dot, SLOW_LASTS - 0.4), 0.6);
    near(x(&tl, dot, SLOW_LASTS), 1.0);
}

/// What is inside of groups in groups, with durations of their own, is where it would be without
/// the change of speed at the instant that corresponds to it.
#[test]
fn everything_inside_goes_together() {
    let play = |sc: &mut Scene, change: bool| {
        let items = [UP, ORIGIN, DOWN].map(|p| sc.add(Square(1.0).shift(p)));
        let [a, b, c] = items;
        let group = (
            LaggedStart(
                (
                    a.anim().shift(RIGHT),
                    Succession((
                        b.anim().shift(RIGHT).duration(0.3),
                        Wait(0.21),
                        b.anim().shift(RIGHT).rate(ease_out_back),
                    )),
                    Indicate(c),
                ),
                0.37,
            )
            .duration(1.7),
            Flash(c),
        );
        if change {
            // at half of the speed from the start
            sc.play(ChangeSpeed(group, [(0.0, 0.5), (1.0, 0.5)]));
        } else {
            sc.play(group);
        }
        items
    };
    let (mut plain, mut slow) = (scene(), scene());
    let (h, g) = (play(&mut plain, false), play(&mut slow, true));
    near(slow.time(), 2.0 * plain.time());
    let (plain, slow) = (plain.finish(), slow.finish());
    for k in 0..=170 {
        let t = k as f32 / 100.0;
        for (h, g) in h.into_iter().zip(g) {
            let (a, b) = (
                plain.eval_item(h, t).unwrap(),
                slow.eval_item(g, 2.0 * t).unwrap(),
            );
            assert!((a.center() - b.center()).length() < 1e-3, "at {t}");
            near(a.width(), b.width());
        }
        let drawn = |tl: &Timeline, t: f32| tl.frame_at(t).unwrap().items.len();
        assert_eq!(drawn(&plain, t), drawn(&slow, 2.0 * t), "at {t}");
    }
}

#[test]
fn a_change_inside_of_another_one() {
    let mut sc = scene();
    let a = sc.add(Square(1.0));
    let half = [(0.0, 0.5)];
    let inner = ChangeSpeed(a.anim().shift(RIGHT).rate(linear), half);
    sc.play(ChangeSpeed(Succession((Wait(1.0), inner)), half).duration(12.0));
    near(sc.time(), 12.0);
    let tl = sc.finish();
    for (t, want) in [(4.0, 0.0), (6.0, 0.25), (8.0, 0.5), (12.0, 1.0)] {
        near(x(&tl, a, t), want);
    }
}

#[test]
fn it_starts_where_it_is_played() {
    let mut sc = scene();
    let a = sc.add(Square(1.0));
    sc.wait(2.0);
    let slow = ChangeSpeed(a.anim().shift(RIGHT).rate(linear), SLOW);
    sc.play(Succession((Wait(0.5), slow, a.anim().shift(RIGHT))));
    near(sc.time(), 2.0 + 0.5 + SLOW_LASTS + 1.0);
    let tl = sc.finish();
    near(x(&tl, a, 2.5), 0.0);
    near(x(&tl, a, 2.5 + SLOW_LASTS / 2.0), 0.5);
    near(x(&tl, a, 2.5 + SLOW_LASTS), 1.0);
}

/// Many steps of all durations, one after another: no two of them overlap by the rounding, and
/// there is always one of the two circles.
#[test]
fn steps_share_their_instants() {
    for i in 0..400 {
        let d = 0.1 + i as f32 * 5.5 / 399.0;
        let mut sc = scene();
        let [a, b] = [1.0, 2.0].map(|r| Circle(r).build());
        let [a, b] = [sc.add(a), sc.add_hidden(b)];
        let steps = [
            Wait(d).boxed(),
            ReplacementTransform(a, b).duration(1.3 * d).boxed(),
            b.anim().shift(UP).duration(d).boxed(),
            b.anim().shift(UP).duration(0.3 * d).boxed(),
        ];
        sc.play(ChangeSpeed(
            Succession(steps.into_iter().collect::<Vec<_>>()),
            [(0.13, 1.0), (0.31, 0.17), (0.47, 3.0), (0.9, 0.6)],
        ));
        assert!((sc.get(b).center() - UP * 2.0).length() < 1e-4);
        let tl = sc.finish();
        for k in 0..tl.frame_count() {
            let t = tl.frame_time(k);
            let seen = [a, b].map(|h| tl.eval_item(h, t).is_some());
            assert_eq!(seen.into_iter().filter(|s| *s).count(), 1, "{d}, {t}");
        }
    }
}

/// `in_scene` gives the instants of an animation of one's own.
#[test]
fn an_animation_knows_when_things_are() {
    struct Times(Handle<ValueTracker>, Handle<ValueTracker>);
    impl Animation for Times {
        fn duration(&self) -> f32 {
            1.0
        }
        fn record(self: Box<Self>, rec: &mut Recorder) {
            let (start, end) = (rec.start(), rec.start() + rec.in_scene(1.0));
            rec.set_state(self.0, 1.0, ValueTracker(start));
            rec.set_state(self.1, 1.0, ValueTracker(end));
        }
    }
    let mut sc = scene();
    let [start, end] = [0.0, 0.0].map(|v| sc.add(ValueTracker(v)));
    sc.play(ChangeSpeed(
        Succession((Wait(1.0), Times(start, end), Wait(2.0))),
        [(0.25, 1.0), (0.25, 0.5)],
    ));
    near(sc.value(start), 1.0);
    near(sc.value(end), 3.0);
    near(sc.time(), 7.0);
}

/// Trackers change at that speed, and updaters see the time of the scene.
#[test]
fn updaters_keep_the_time_of_the_scene() {
    let mut sc = scene();
    let v = sc.add(ValueTracker(0.0));
    let clock = sc.add(Square(1.0));
    sc.always(clock, move |s, cx| {
        s.move_to(Vec3::new(cx.t(), cx.value(v), 0.0));
    });
    let grow = v.anim().value(1.0).rate(linear);
    sc.play(ChangeSpeed(grow, [(0.0, 0.5)]));
    let half = sc.finish().eval_item(clock, 1.0).unwrap().center();
    assert!((half - Vec3::new(1.0, 0.5, 0.0)).length() < 1e-4, "{half}");
}

#[test]
fn without_time_it_does_nothing_strange() {
    let mut sc = scene();
    let a = sc.add(Square(1.0));
    sc.play(ChangeSpeed(a.anim().shift(UP).duration(0.0), SLOW));
    sc.play(ChangeSpeed(a.anim().shift(UP), SLOW).duration(0.0));
    assert_eq!(sc.time(), 0.0);
    assert!((sc.get(a).center() - UP * 2.0).length() < 1e-5);
}

#[test]
#[should_panic(expected = "a speed must be finite and positive")]
fn a_speed_of_zero_would_never_end() {
    let _ = ChangeSpeed(Wait(1.0), [(0.5, 0.0)]);
}

#[test]
#[should_panic(expected = "in order")]
fn the_fractions_go_in_order() {
    let _ = ChangeSpeed(Wait(1.0), [(0.5, 1.0), (0.4, 1.0)]);
}
