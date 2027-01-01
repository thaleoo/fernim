//! `spin`: vectors that go on turning by themselves.

use fernim_core::anim::Clear;
use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::scene::{Inset, InsetView};
use fernim_core::timeline::{Frame, Timeline};
use fernim_fourier::*;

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

#[track_caller]
fn assert_close(a: Vec3, b: Vec3, by: f32) {
    assert!(a.distance(b) <= by, "{a} is not {b}");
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

/// A figure whose vectors go far, and the turn.
fn figure() -> VItem {
    Polygon([UP * 2.0, DL * 1.5, RIGHT * 2.0, LEFT * 2.0, DR * 1.5]).build()
}

/// The tip of some epicycles of `figure` with `n` vectors is where it has to be at `turn`.
#[track_caller]
fn assert_turn(arms: &Epicycles, n: usize, turn: f32) {
    assert_close(arms.tip(), fourier_series(&figure(), n).at(turn), 1e-3);
}

#[test]
fn epicycles_go_on_too() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 20));
    sc.play(arms.spin(0.3));
    sc.wait(2.0);
    sc.play(arms.spin(0.05));
    assert_turn(sc.get(arms), 20, 0.15 + 0.6 + 0.175);
    sc.play(arms.spin_until(1.5));
    assert_turn(sc.get(arms), 20, 1.5);
    let end = sc.time();
    sc.wait(1.0);
    let tl = sc.finish();
    assert_turn(&tl.eval_item(arms, 2.0).unwrap(), 20, 0.45);
    assert_turn(&tl.eval_item(arms, end + 0.5).unwrap(), 20, 1.5);
}

#[test]
fn from_rest_a_turn_lasts_eight_seconds() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 5));
    sc.play(arms.spin_until(1.0));
    assert_eq!(sc.time(), 8.0);
    sc.play(arms.spin_until(0.5));
    assert_eq!(sc.time(), 12.0);
    assert_turn(sc.get(arms), 5, 0.5);
    sc.play(arms.spin_until(2.5).duration(3.0));
    assert_eq!(sc.time(), 15.0);
}

#[test]
fn after_a_wait_inside_a_group() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(3.0));
    let arms = sc.add(Epicycles(&figure(), 10).turn(0.2));
    sc.play((
        Succession((Wait(1.5), x.run_until(8.0))),
        Succession((Wait(0.5), arms.spin(0.4))),
        Wait(4.0),
    ));
    let tl = sc.finish();
    assert_eq!(value(&tl, x, 1.4), 3.0);
    assert_near(value(&tl, x, 2.0), 5.5, 1e-4);
    assert_eq!(value(&tl, x, 2.5), 8.0);
    assert_turn(&tl.eval_item(arms, 0.4).unwrap(), 10, 0.2);
    assert_turn(&tl.eval_item(arms, 1.5).unwrap(), 10, 0.4);
    assert_turn(&tl.eval_item(arms, 4.0).unwrap(), 10, 1.4);
    assert_smooth(&tl, x, 40.0);
}

#[test]
fn with_other_animations_of_the_same_item() {
    for spin_first in [true, false] {
        let mut sc = scene();
        let arms = Epicycles(&figure(), 30).vectors(3).on(&mut sc);
        let both = |sc: &mut Scene, spin: Box<dyn Animation>, other: Box<dyn Animation>| {
            if spin_first {
                sc.play((spin, other));
            } else {
                sc.play((other, spin));
            }
        };
        both(&mut sc, arms.spin(0.2).boxed(), FadeIn(arms).boxed());
        assert_turn(sc.get(arms), 3, 0.1);
        let more = arms.anim().vectors(30);
        both(&mut sc, arms.spin(0.4).boxed(), more.boxed());
        assert_turn(sc.get(arms), 30, 0.4);
        let shift = arms.anim().shift(RIGHT);
        both(&mut sc, arms.spin(0.2).boxed(), shift.boxed());
        let there = fourier_series(&figure(), 30).at(0.7) + RIGHT;
        assert_close(sc.get(arms).tip(), there, 1e-3);
        both(&mut sc, arms.spin(0.0).boxed(), FadeOut(arms).boxed());
        let tl = sc.finish();
        let faded = tl.eval_item(arms, 0.5).unwrap();
        let alpha = |arms: &Epicycles| arms.root().children[0].children[1].stroke.paint.color().3;
        let whole = alpha(&tl.eval_item(arms, 1.5).unwrap());
        assert_near(alpha(&faded), whole / 2.0, 1e-3);
        let turned = 0.2 * (0.125 - 0.0625 / 2.0);
        assert_turn(&faded, 3, turned);
        let gone = tl.eval_item(arms, 3.5).unwrap();
        assert_near(alpha(&gone), whole / 2.0, 1e-3);
        assert!(tl.eval_item(arms, 4.0).is_none());
    }
}

/// The box around each of the first `n` children of `v`.
fn boxes(v: &VItem, n: usize) -> Vec<(Vec3, Vec3)> {
    let children = v.children.iter().take(n);
    children.filter_map(VItem::bounding_box).collect()
}

fn farthest(a: &[(Vec3, Vec3)], b: &[(Vec3, Vec3)]) -> f32 {
    let far = |(a, b): (&(Vec3, Vec3), &(Vec3, Vec3))| a.0.distance(b.0).max(a.1.distance(b.1));
    a.iter().zip(b).map(far).fold(0.0, f32::max)
}

/// The drawing goes to the other one from where it is, and the tip goes on.
#[test]
fn transformed_while_it_turns() {
    const N: usize = 10;
    let others: [fn(&mut Scene) -> Handle<VItem>; 3] = [
        |sc| Circle(1.0).move_to(RIGHT * 2.0).on(sc),
        |sc| vgroup![Square(1.0), Circle(0.5).shift(UP)].on(sc),
        // one for each vector, so that it still looks like some epicycles
        |sc| {
            let pair = |i| vgroup![Circle(0.2), Square(0.2)].shift(RIGHT * i as f32 * 0.3);
            VItem::group((0..N).map(pair).collect()).on(sc)
        },
    ];
    for (i, other) in others.into_iter().enumerate() {
        for replace in [false, true] {
            let mut sc = scene();
            let arms = sc.add(Epicycles(&figure(), N));
            let curve = sc.add(arms.curve());
            let to = other(&mut sc);
            sc.play(arms.spin(0.1));
            sc.wait(3.0);
            let start = sc.time() + 1.0;
            if replace {
                sc.play(Succession((Wait(1.0), ReplacementTransform(arms, to))));
            } else {
                sc.play(Succession((Wait(1.0), Transform(arms, to))));
            }
            sc.wait(1.0);
            let tl = sc.finish();
            let root = |t: f32| tl.eval_item(arms, t).unwrap().root().clone();
            let mut before = boxes(&root(start - 0.5), N);
            for k in 0..90 {
                let t = start - 0.5 + (k + 1) as f32 / 60.0;
                if t >= start + 0.999 {
                    break;
                }
                let now = boxes(&root(t), N);
                assert_eq!(now.len(), before.len());
                let far = farthest(&now, &before);
                assert!(far < 0.15, "{i}, {replace}: {far} at {t}");
                before = now;
            }
            if replace {
                assert!(tl.eval_item(arms, start + 1.5).is_none());
            } else {
                let end = tl.eval_item(arms, start + 1.5).unwrap();
                let to = tl.eval_item(to, 0.0);
                assert!(to.is_none());
                assert!(farthest(&boxes(end.root(), N), &before) < 0.1);
                // the tip and the curve go on
                assert_turn(&end, N, 0.05 + 0.1 * (start + 0.5));
                let line = tl.eval_item(curve, start + 1.5).unwrap();
                assert_close(*line.points.last().unwrap(), end.tip(), 1e-4);
            }
        }
    }
}

/// What turns by itself comes out of something else where it is when that ends.
#[test]
fn something_else_turns_into_it() {
    let mut sc = scene();
    let square = sc.add(Square(2.0).build());
    let arms = Epicycles(&figure(), 10).on(&mut sc);
    sc.play(arms.spin(0.3));
    sc.wait(1.0);
    sc.play(ReplacementTransform(square, arms));
    let end = sc.time();
    sc.wait(1.0);
    let tl = sc.finish();
    let last = tl.eval_item(square, end - 1e-3).unwrap();
    let first = tl.eval_item(arms, end).unwrap();
    assert_turn(&first, 10, 0.15 + 0.3 * 2.0);
    let far = farthest(&boxes(&last, 10), &boxes(first.root(), 10));
    assert!(far < 0.02, "{far}");
}

/// A `Transform` into others like these leaves their drawing, until something draws again.
#[test]
fn after_a_transform_it_can_be_drawn_again() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 6));
    let other = Epicycles(&Square(3.0).build(), 6).on(&mut sc);
    sc.play(arms.spin(0.2));
    sc.play(Transform(arms, other));
    let still = boxes(sc.get(other).root(), 6);
    assert!(farthest(&boxes(sc.get(arms).root(), 6), &still) < 1e-4);
    sc.play(arms.spin(0.0));
    assert!(farthest(&boxes(sc.get(arms).root(), 6), &still) < 1e-4);
    sc.play(arms.anim().turn(1.0));
    let own = Epicycles(&figure(), 6).turn(1.0);
    let far = farthest(&boxes(sc.get(arms).root(), 6), &boxes(own.root(), 6));
    assert!(far < 1e-3, "{far}");
    sc.play(arms.spin(0.5));
    let own = own.turn(1.25);
    let far = farthest(&boxes(sc.get(arms).root(), 6), &boxes(own.root(), 6));
    assert!(far < 1e-3, "{far}");
}

#[test]
fn hidden_and_shown_again() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 10));
    sc.play(arms.spin(0.2));
    sc.play(FadeOut(arms));
    sc.wait(1.0);
    sc.show(arms);
    assert_turn(sc.get(arms), 10, 0.5);
    sc.wait(1.0);
    sc.remove(arms);
    sc.wait(0.5);
    sc.play((FadeIn(arms), arms.spin_until(1.0)));
    assert_turn(sc.get(arms), 10, 1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(arms, 2.5).is_none());
    assert_turn(&tl.eval_item(arms, 3.5).unwrap(), 10, 0.6);
    assert_turn(&tl.eval_item(arms, 4.6).unwrap(), 10, 0.82);
}

/// To make it turn does not show it, and `Clear` does not stop it.
#[test]
fn out_of_sight() {
    let mut sc = scene();
    let arms = Epicycles(&figure(), 10).on(&mut sc);
    sc.play(arms.spin(0.2));
    sc.show(arms);
    sc.play((Clear().duration(1.0), arms.spin(0.4)));
    sc.wait(0.5);
    sc.play(FadeIn(arms));
    assert_turn(sc.get(arms), 10, 0.1 + 0.3 + 0.2 + 0.4);
    let tl = sc.finish();
    for (t, is_seen) in [(0.5, false), (1.5, true), (2.2, false), (3.0, true)] {
        assert_eq!(tl.frame_at(t).unwrap().items.is_empty(), !is_seen, "{t}");
    }
}

#[test]
fn once_stopped_it_is_as_any_other() {
    let stop: [fn(&mut Scene, Handle<ValueTracker>); 2] = [
        |sc, x| {
            sc.play(x.run(0.0));
            sc.wait(0.5);
        },
        |sc, x| sc.play(x.run_until(2.0)),
    ];
    for stop in stop {
        let mut sc = scene();
        let x = sc.add(ValueTracker(0.0));
        sc.play(x.run(2.0));
        stop(&mut sc, x);
        assert_eq!(sc.value(x), 2.0);
        sc.set(x, |x| x.value += 1.0);
        assert_eq!(sc.value(x), 3.0);
        sc.play(x.anim().increment(1.0));
        assert_eq!(sc.value(x), 4.0);
        sc.play(x.run(1.0));
        sc.play(x.run(0.0));
        sc.play(x.anim().value(1.0));
        assert_eq!(sc.value(x), 1.0);
        sc.play(x.run(1.0));
        sc.play(x.run(0.0));
        let before = sc.time();
        sc.always(x, |x, _| x.value *= 10.0);
        assert_eq!(sc.value(x), 20.0);
        sc.clear_updaters(x);
        sc.wait(1.0);
        let tl = sc.finish();
        assert_eq!(value(&tl, x, before - 1e-3), 2.0);
        assert_eq!(value(&tl, x, before), 20.0);
    }
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 10));
    sc.play(arms.spin_until(1.0));
    sc.play(arms.anim().turn(1.5));
    assert_turn(sc.get(arms), 10, 1.5);
    sc.play(arms.spin(0.3).until(2.0));
    sc.play(arms.spin(0.0));
    sc.set(arms, |arms| arms.set_turn(0.25));
    sc.wait(1.0);
    assert_turn(sc.get(arms), 10, 0.25);
}

/// What leaves the value as it is does not stop it, and is no error.
#[test]
fn what_does_not_change_the_value() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    let arms = sc.add(Epicycles(&figure(), 10));
    sc.play((x.run(1.0), arms.spin(0.3)));
    sc.set(x, |_| {});
    sc.set(arms, |arms| {
        arms.root_mut().shift(RIGHT);
    });
    // a rate that ends halfway, which is rounded
    let halfway = |t: f32| 0.3 * t;
    let both = (x.anim().to(|_| {}), arms.anim().opacity(0.5));
    sc.play((both.0.rate(halfway), both.1.rate(halfway)));
    sc.wait(1.0);
    assert_near(sc.value(x), 2.5, 1e-5);
    let there = fourier_series(&figure(), 10).at(0.75) + RIGHT;
    assert_close(sc.get(arms).tip(), there, 1e-3);
}

#[test]
fn backwards() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 10));
    let curve = sc.add(arms.curve());
    sc.play(arms.spin(-0.2));
    sc.wait(1.0);
    assert_turn(sc.get(arms), 10, -0.3);
    sc.play(arms.spin_until(-1.0));
    assert_turn(sc.get(arms), 10, -1.0);
    assert_near(sc.time(), 2.0 + 0.7 / 0.2 + 0.5, 1e-4);
    let x = sc.add(ValueTracker(0.0));
    sc.play(x.run(-2.0).until(-3.0));
    assert_eq!(sc.value(x), -3.0);
    let tl = sc.finish();
    let line = tl.eval_item(curve, 1.7).unwrap();
    let tip = tl.eval_item(arms, 1.7).unwrap().tip();
    assert_close(*line.points.last().unwrap(), tip, 1e-5);
}

#[test]
fn any_order_of_frames() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 20).vectors(5));
    sc.add(arms.curve());
    sc.play((arms.spin(0.3), arms.anim().vectors(20)));
    sc.wait(1.0);
    sc.play(arms.spin_until(1.0));
    sc.play(FadeOut(arms));
    let tl = sc.finish();
    let times: Vec<f32> = (0..13).map(|k| k as f32 * tl.duration() / 12.0).collect();
    let frames: Vec<Frame> = times.iter().map(|t| tl.frame_at(*t).unwrap()).collect();
    for k in 0..40 {
        let k = 7 * k % times.len();
        assert_eq!(tl.frame_at(times[k]).unwrap(), frames[k], "{k}");
    }
}

/// The curve, an updater and an inset find the tip where it is.
#[test]
fn what_follows_the_tip() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 20));
    let curve = sc.add(arms.curve());
    let dot = sc.add(Dot(ORIGIN));
    let tip = arms.tip();
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&tip));
    });
    let lens: Handle<InsetView> = sc.add(Inset(4.0, 3.0).look_at(arms.tip(), 0.6));
    sc.play((arms.spin(0.3), arms.anim().shift(UP)));
    sc.wait(1.0);
    sc.play(arms.spin_until(1.2));
    sc.wait(0.5);
    let tl = sc.finish();
    for k in 0..=30 {
        let t = k as f32 / 30.0 * tl.duration();
        let tip = tl.eval_item(arms, t).unwrap().tip();
        assert_close(tl.eval_item(dot, t).unwrap().center(), tip, 1e-4);
        if let Some(end) = tl.eval_item(curve, t).unwrap().points.last() {
            assert_close(*end, tip, 1e-4);
        }
        let view = tl.eval_item(lens, t).unwrap();
        let Kind::View { camera, .. } = view.root().kind else {
            panic!("it is a view");
        };
        assert_close(camera.focus, tip, 1e-4);
    }
}

#[test]
fn tip_of_a_few() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 20).vectors(10));
    let dots = [0, 4, 10, 15, 20, 1000].map(|n| {
        let (dot, tip) = (sc.add(Dot(ORIGIN)), arms.tip_of(n));
        sc.always(dot, move |dot, cx| {
            dot.move_to(cx.at(&tip));
        });
        (n, dot)
    });
    sc.play((arms.spin(0.4), arms.anim().shift(UP)));
    let check = |sc: &Scene, turn: f32, shown: usize| {
        for (n, dot) in dots {
            let want = match n.min(shown) {
                0 => fourier_series(&figure(), 1).center,
                n => fourier_series(&figure(), n).at(turn),
            };
            assert_close(sc.get(dot).center(), want + UP, 1e-3);
        }
    };
    check(&sc, 0.2, 10);
    sc.play(arms.anim().vectors(20));
    check(&sc, 0.6, 20);
}

/// The vectors go with the axes that they are pinned to, and nothing jumps when they stop.
#[test]
fn linked_to_axes() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let arms = sc.add(Epicycles(&figure(), 10).attach(axes));
    let pinned = sc.add(Epicycles(&figure(), 10).pin(axes.at(1.0, 1.0)));
    sc.play((arms.spin(0.2), pinned.spin(0.2)));
    sc.play(axes.anim().scale(0.5).shift(UP));
    // it is the same when their places are recorded, at the start of what comes next
    let tips = |sc: &Scene| [arms, pinned].map(|h| sc.get(h).tip());
    let before = tips(&sc);
    sc.set(sc.camera(), |_| {});
    for (now, before) in tips(&sc).into_iter().zip(before) {
        assert_close(now, before, 1e-4);
    }
    sc.play((arms.spin(0.0), pinned.spin(0.0), axes.anim().shift(RIGHT)));
    let before = tips(&sc);
    let (map, at) = (sc.get(axes).clone(), fourier_series(&figure(), 10).at(0.4));
    // the axes had one unit for each number before they were scaled
    let unit = Axes().c2p(1.0, 1.0);
    let want = map.c2p(at.x / unit.x, at.y / unit.y);
    assert_close(before[0], want, 1e-3);
    sc.play(Wait(0.5));
    for (h, before) in [arms, pinned].into_iter().zip(before) {
        assert_close(sc.get(h).tip(), before, 1e-4);
    }
    let end = sc.time();
    let tl = sc.finish();
    for (h, before) in [arms, pinned].into_iter().zip(before) {
        let step = |t: f32| tl.eval_item(h, t).unwrap().tip();
        assert_close(step(end - 0.5 - 1e-4), before, 1e-3);
        assert_close(step(end), before, 1e-4);
    }
}

/// What is said of some vectors stays while they turn.
#[test]
fn a_part_of_it_changes_its_color() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 10));
    sc.play(arms.spin(0.2));
    sc.play(arms.part(&[0, 1]).anim().color(RED));
    sc.play(arms.spin(0.0));
    sc.play(Wait(0.5));
    assert_turn(sc.get(arms), 10, 0.4);
    let one = &sc.get(arms).root().children[0].children[1];
    assert_eq!(one.stroke.paint, RED.into());
    let want = Epicycles(&figure(), 10).turn(0.4);
    assert_close(
        one.points[0],
        want.root().children[0].children[1].points[0],
        1e-4,
    );
}

/// Ten minutes later it goes on as evenly as at the start.
#[test]
fn a_long_scene() {
    let mut sc = scene();
    let x = sc.add(ValueTracker(0.0));
    let arms = sc.add(Epicycles(&Circle(2.0).build(), 1));
    sc.play((x.run(1.0), arms.spin(0.3)));
    for _ in 0..1200 {
        sc.wait(0.4995);
    }
    sc.play(arms.spin_until(200.0));
    let tl = sc.finish();
    let angle = |k: usize| {
        let tip = tl.eval_item(arms, tl.frame_time(k)).unwrap().tip();
        f64::from(tip.y).atan2(tip.x.into()) / std::f64::consts::TAU
    };
    let mut before = angle(35_000);
    for k in 35_001..35_600 {
        let now = angle(k);
        let step = (now - before).rem_euclid(1.0);
        assert!((step - 0.3 / 60.0).abs() < 4e-5, "{step} at {k}");
        before = now;
    }
    let end = tl.eval_item(arms, tl.duration()).unwrap().tip();
    assert_close(end, RIGHT * 2.0, 0.01);
}

#[test]
#[should_panic(expected = "fernim: Epicycles#0 cannot spin until inf")]
fn a_goal_that_is_not_finite() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play(arms.spin(1.0).until(f32::INFINITY));
}

#[test]
#[should_panic(expected = "fernim: Epicycles#0 cannot spin until NaN")]
fn another_goal_that_is_not_finite() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play(arms.spin_until(f32::NAN));
}

#[test]
#[should_panic(expected = "stop it before with `spin(0.0)`")]
fn a_goal_on_the_other_side() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play(arms.spin(-1.0));
    sc.play(arms.spin_until(1.0));
}

#[test]
#[should_panic(expected = "fernim: Epicycles#0 spins by itself, and `turn` cannot change it")]
fn turn_while_it_spins() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play(arms.spin(1.0));
    sc.play(arms.anim().turn(3.0));
}

#[test]
#[should_panic(expected = "fernim: Epicycles#0 spins by itself, and `set` cannot change it")]
fn set_while_it_spins() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play(arms.spin(1.0));
    sc.set(arms, |arms| arms.set_turn(3.0));
}

/// In the same `play` it does not matter which one is written first.
#[test]
#[should_panic(expected = "fernim: Epicycles#0 spins by itself, and `turn` cannot change it")]
fn turn_and_spin_at_once() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play((arms.anim().turn(3.0), arms.spin(1.0)));
}

#[test]
#[should_panic(expected = "fernim: Epicycles#0 spins by itself, and `turn` cannot change it")]
fn spin_and_turn_at_once() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play((arms.spin(1.0), arms.anim().turn(3.0)));
}

#[test]
#[should_panic(expected = "fernim: two animations target the turn of Epicycles#0 at the same time")]
fn two_spins_at_once() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&figure(), 3));
    sc.play((arms.spin(1.0), arms.spin_until(3.0)));
}
