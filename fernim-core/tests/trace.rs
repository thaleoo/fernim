//! `Trace` and `Handle::trace`.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::timeline::{EvalError, Frame, Timeline};

const FPS: f32 = 60.0;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A scene with few frames, so that what happens between them matters.
fn coarse(fps: u32) -> Scene {
    Scene::new(SceneConfig {
        fps,
        ..SceneConfig::default()
    })
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

/// The corners of the trace at `t`. Checks that it is one line of straight pieces.
#[track_caller]
fn corners(tl: &Timeline, trail: Handle<VItem>, t: f32) -> Vec<Vec3> {
    let v = tl.eval_item(trail, t).expect("the trace is visible");
    corners_of(&v)
}

#[track_caller]
fn corners_of(v: &VItem) -> Vec<Vec3> {
    assert!(v.points.iter().all(|p| p.is_finite()), "{:?}", v.points);
    assert_eq!(v.subpath_starts, [0]);
    let mut out: Vec<Vec3> = v.points.first().copied().into_iter().collect();
    for c in v.points.chunks(4) {
        assert_eq!(c[0], *out.last().unwrap(), "it is broken");
        assert!(c[0] != c[3], "a piece without length at {}", c[0]);
        near(c[1], c[0].lerp(c[3], 1.0 / 3.0));
        near(c[2], c[0].lerp(c[3], 2.0 / 3.0));
        out.push(c[3]);
    }
    out
}

fn length(corners: &[Vec3]) -> f32 {
    corners.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// How far `p` is from the line through `corners`.
fn off(corners: &[Vec3], p: Vec3) -> f32 {
    let to_piece = |w: &[Vec3]| {
        let way = w[1] - w[0];
        let x = (p - w[0]).dot(way) / way.length_squared();
        p.distance(w[0] + way * x.clamp(0.0, 1.0))
    };
    corners
        .windows(2)
        .map(to_piece)
        .fold(f32::INFINITY, f32::min)
}

fn center<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> Vec3 {
    tl.eval_item(h, t).expect("visible").root().center()
}

/// Instants from `from` to `to`: frames, and others between them.
fn instants(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) * 97.0) as usize;
    let odd = (0..=n).map(move |i| from + (to - from) * i as f32 / n as f32);
    let frames = (0..=(to * FPS) as usize).map(|k| k as f32 / FPS);
    odd.chain(frames.filter(move |t| (from..=to).contains(t)))
}

/// At every instant the trace ends exactly at the center of `h`, and has nothing that `h`
/// has not gone through yet, according to `place`, which goes on to the right all the time.
#[track_caller]
fn check_end<T: Visual>(tl: &Timeline, trail: Handle<VItem>, h: Handle<T>, (from, to): (f32, f32)) {
    for t in instants(from, to) {
        let (now, line) = (center(tl, h, t), corners(tl, trail, t));
        let Some(end) = line.last() else {
            assert!(t < from + 0.1, "nothing at {t}");
            continue;
        };
        assert_eq!(*end, now, "at {t}");
        let ahead = line.iter().find(|p| p.x > now.x);
        assert_eq!(ahead, None, "at {t}, with the item at {now}");
        for w in line.windows(2) {
            assert!(w[0].x < w[1].x, "it goes back at {t}: {w:?}");
        }
    }
}

// ---- what it follows ----

#[test]
fn trace_follows_an_animation() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(RIGHT * 2.0));
    let trail = sc.add(dot.trace().stroke(YELLOW, 3.0));
    sc.play(dot.anim().rotate_about(PI, ORIGIN));
    sc.play(dot.anim().shift(DOWN));
    let tl = sc.finish();

    let v = tl.eval_item(trail, 2.0).unwrap();
    assert_eq!(v.stroke, Stroke::new(YELLOW, 3.0));
    assert!(!v.has_fill());
    let line = corners_of(&v);
    near(line[0], RIGHT * 2.0);
    near(*line.last().unwrap(), LEFT * 2.0 + DOWN);
    // a sample per frame: half a circle and a line
    let arc = line.iter().filter(|p| p.y >= 0.0);
    for p in arc.clone() {
        assert!((p.length() - 2.0).abs() < 1e-3, "{p}");
    }
    assert!(arc.count() > 40);
    assert!((length(&line) - (2.0 * PI + 1.0)).abs() < 0.01);
    assert_eq!(corners(&tl, trail, 0.0), []);
}

#[test]
fn trace_of_an_updater_and_of_a_simulation() {
    // the simulation goes before the traces, after them, or between both
    for order in 0..3 {
        let mut sc = scene();
        let x = sc.add(ValueTracker::new(0.0));
        let by_updater = sc.add(Dot::new(ORIGIN));
        let by_simulation = sc.add(Dot::new(ORIGIN));
        let simulate = |sc: &mut Scene| {
            sc.simulate(x, |x, _, dt| x.value += (1.0 + x.value) * dt);
            sc.simulate(by_simulation, move |d, cx, dt| {
                d.shift(RIGHT * (1.0 + cx.get(x).value) * dt);
            });
        };
        let follow = move |sc: &mut Scene| {
            sc.always(by_updater, move |d, cx| {
                let x = cx.get(x).value;
                d.move_to(Vec3::new(x, x * x, 0.0));
            });
        };
        if order == 0 {
            simulate(&mut sc);
        }
        follow(&mut sc);
        let a = sc.add(by_updater.trace());
        if order == 1 {
            simulate(&mut sc);
        }
        let b = sc.add(by_simulation.trace());
        if order == 2 {
            simulate(&mut sc);
        }
        sc.wait(1.0);
        let tl = sc.finish();
        check_end(&tl, a, by_updater, (0.0, 1.0));
        check_end(&tl, b, by_simulation, (0.0, 1.0));
        // each corner is where the item is in a frame
        for (trail, h) in [(a, by_updater), (b, by_simulation)] {
            let line = corners(&tl, trail, 1.0);
            assert_eq!(line.len(), 61, "order {order}");
            for (k, p) in line.iter().enumerate() {
                near(*p, center(&tl, h, k as f32 / FPS));
            }
        }
    }
}

#[test]
fn trace_ends_exactly_at_the_item() {
    let mut sc = coarse(10);
    sc.wait(0.33);
    let dot = sc.add(Dot::new(LEFT * 3.0));
    let early = sc.add(dot.trace());
    let body = sc.add(Dot::new(LEFT * 3.0));
    let before = sc.add(body.trace());
    // out of the grid of the frames
    sc.wait(0.04);
    let sim = sc.simulate(body, |b, cx, dt| {
        b.shift(RIGHT * (1.0 + 3.0 * cx.t_local()) * dt);
    });
    let after = sc.add(body.trace());
    sc.play(dot.anim().shift(RIGHT * 5.0).duration(1.01));
    sc.stop_simulation(sim);
    let tl = sc.finish();
    check_end(&tl, early, dot, (0.37, 1.35));
    check_end(&tl, before, body, (0.37, 1.35));
    check_end(&tl, after, body, (0.37, 1.35));
    // and the item has been at every corner
    for (trail, h) in [(early, dot), (before, body), (after, body)] {
        let way: Vec<Vec3> = instants(0.37, 1.38).map(|t| center(&tl, h, t)).collect();
        for p in corners(&tl, trail, 1.35) {
            let nearest = way.iter().map(|q| q.distance(p)).fold(9.0, f32::min);
            assert!(nearest < 0.05, "it was never at {p}");
        }
    }
}

/// The places where the item was in the frames are corners of the trace from then on, so it
/// does not tremble behind the item.
#[test]
fn what_is_drawn_does_not_move() {
    let mut sc = coarse(10);
    sc.wait(0.33);
    let dot = sc.add(Dot::new(RIGHT * 2.0));
    let body = sc.add(Dot::new(RIGHT * 2.0));
    let trails = [sc.add(dot.trace()), sc.add(body.trace())];
    sc.simulate(body, |b, _, dt| {
        b.rotate_about(2.0 * dt, ORIGIN);
    });
    sc.play(dot.anim().rotate_about(3.0, ORIGIN).duration(1.5));
    let tl = sc.finish();
    let mut drawn = [vec![], vec![]];
    for k in 4..18 {
        let t = tl.frame_time(k);
        for (i, h) in [dot, body].into_iter().enumerate() {
            drawn[i].push(center(&tl, h, t));
            let line = corners(&tl, trails[i], t);
            if line.is_empty() {
                continue; // it has not moved yet
            }
            for p in &drawn[i] {
                let far = line.iter().map(|q| q.distance(*p)).fold(9.0, f32::min);
                assert!(far < 1.1e-4, "{p} is not a corner any more at {t}: {far}");
            }
        }
    }
}

#[test]
fn trace_starts_when_added() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let go = |to| dot.anim().move_to(to).duration(2.0).rate(linear);
    sc.play(go(RIGHT * 2.0));
    let trail = sc.add(dot.trace());
    // hidden, it goes on by itself
    let hidden = sc.add_hidden(dot.trace());
    sc.play(go(RIGHT * 2.0 + UP * 2.0));
    sc.show(hidden);
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(trail, 1.9).is_none());
    assert_eq!(corners(&tl, trail, 2.0), []);
    assert!((length(&corners(&tl, trail, 3.0)) - 1.0).abs() < 1e-3);
    for h in [trail, hidden] {
        let line = corners(&tl, h, 4.5);
        near(line[0], RIGHT * 2.0);
        assert!((length(&line) - 2.0).abs() < 1e-3);
    }
}

/// Several points, also of items that move each other.
#[test]
fn trace_of_a_function() {
    let mut sc = scene();
    let a = sc.add(Dot::new(LEFT));
    let b = sc.add(Dot::new(RIGHT));
    sc.always(b, move |b, cx| {
        b.shift(UP * cx.get(a).center().x);
    });
    let point = move |cx: &mut UpdateCx| cx.get(a).center().lerp(cx.get(b).center(), 0.5);
    let trail = sc.add(Trace::new(point).stroke(RED, 2.0));
    sc.play(a.anim().shift(RIGHT * 2.0));
    let tl = sc.finish();
    for t in instants(0.2, 1.0) {
        let line = corners(&tl, trail, t);
        let want = center(&tl, a, t).lerp(center(&tl, b, t), 0.5);
        assert_eq!(*line.last().unwrap(), want);
        near(line[0], DOWN * 0.5);
    }
    assert_eq!(
        tl.eval_item(trail, 1.0).unwrap().stroke,
        Stroke::new(RED, 2.0)
    );
}

#[test]
fn trace_of_a_part_of_a_group_that_moves() {
    let mut sc = scene();
    let g = sc.add(vgroup![
        Square::new(1.0),
        Dot::new(RIGHT * 2.0),
        Dot::new(LEFT)
    ]);
    let one = sc.add(g.part(&[1]).trace());
    let handle = sc.resolve(g.part(&[1]));
    let same = sc.add(handle.trace());
    let both = sc.add(g.parts(&[&[1], &[2]]).trace());
    sc.play(g.anim().rotate_about(PI / 2.0, ORIGIN));
    sc.play((
        g.part(&[1]).anim().shift(UP),
        g.part(&[2]).anim().shift(DOWN),
    ));
    let tl = sc.finish();
    for t in instants(0.2, 2.0) {
        let part = tl.eval_item(handle, t).unwrap().center();
        assert_eq!(*corners(&tl, one, t).last().unwrap(), part);
        assert_eq!(corners(&tl, one, t), corners(&tl, same, t));
    }
    let line = corners(&tl, one, 2.0);
    near(line[0], RIGHT * 2.0);
    near(*line.last().unwrap(), UP * 3.0);
    assert!((length(&line) - (PI + 1.0)).abs() < 1e-2);
    near(corners(&tl, both, 1.0)[0], RIGHT * 0.5);
}

/// A part that is not there for a while leaves what was drawn.
#[test]
fn trace_of_a_part_that_disappears() {
    let mut sc = scene();
    let g = sc.add(vgroup![Dot::new(ORIGIN), Dot::new(RIGHT)]);
    let trail = sc.add(g.part(&[1]).trace());
    sc.play(g.part(&[1]).anim().shift(UP));
    sc.set(g, |g| g.children.truncate(1));
    sc.wait(1.0);
    let tl = sc.finish();
    let line = corners(&tl, trail, 1.5);
    near(line[0], RIGHT);
    near(*line.last().unwrap(), UR);
}

#[test]
fn trace_and_axes_that_move() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(-2.0, 1.0)));
    let trail = sc.add(dot.trace());
    let to = |x, y| dot.anim().move_to(axes.at(x, y));
    sc.play(to(2.0, 1.0));
    let first = sc.get(dot).center();
    // both at once
    sc.play((axes.anim().x_range(0.0..=4.0, 1.0).shift(UP), to(3.0, 2.0)));
    sc.play(axes.anim().shift(DOWN * 2.0));
    let tl = sc.finish();

    let before = corners(&tl, trail, 1.0);
    near(*before.last().unwrap(), first);
    for t in instants(0.2, 3.0) {
        let line = corners(&tl, trail, t);
        assert_eq!(*line.last().unwrap(), center(&tl, dot, t));
        if t > 1.0 {
            // what was drawn stays when the axes change
            assert!(off(&line, first) < 1e-4);
            for p in &before {
                assert!(off(&line, *p) < 1e-4, "{p} at {t}");
            }
        }
    }
}

// ---- only the last seconds ----

#[test]
fn last_seconds_only() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace().last(0.5));
    let go = |by| dot.anim().shift(by).duration(2.0).rate(linear);
    sc.play(go(RIGHT * 4.0));
    sc.play(go(UP * 4.0));
    let tl = sc.finish();
    for t in instants(0.02, 4.0) {
        let line = corners(&tl, trail, t);
        assert_eq!(*line.last().unwrap(), center(&tl, dot, t));
        // the tail is where the item was, and not at a sample
        near(line[0], center(&tl, dot, (t - 0.5).max(0.0)));
        let want = 2.0 * t.min(0.5);
        let got = length(&line);
        assert!((got - want).abs() < 1e-3, "{got} is not {want} at {t}");
    }
}

/// While the item is still the tail comes to it, and the time that it was still counts when
/// it goes on.
#[test]
fn the_tail_goes_on_while_the_item_is_still() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace().last(1.0));
    let go = || dot.anim().shift(RIGHT * 2.0).rate(linear);
    sc.play(go());
    sc.wait(3.0);
    sc.play(go());
    sc.wait(2.0);
    let tl = sc.finish();
    let length = |t| length(&corners(&tl, trail, t));
    for t in instants(0.02, 7.0) {
        let want = match t {
            t if t < 1.0 => 2.0 * t,
            t if t < 2.0 => 2.0 * (2.0 - t),
            t if t < 4.0 => 0.0,
            t if t < 5.0 => 2.0 * (t - 4.0),
            t => 2.0 * (6.0 - t).max(0.0),
        };
        let got = length(t);
        assert!((got - want).abs() < 1e-3, "{got} is not {want} at {t}");
    }
    assert_eq!(corners(&tl, trail, 2.5), []);
    assert_eq!(corners(&tl, trail, 7.0), []);
}

#[test]
fn last_can_be_less_than_a_frame() {
    let mut sc = coarse(10);
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace().last(0.03));
    sc.play(dot.anim().shift(RIGHT * 10.0).rate(linear));
    let tl = sc.finish();
    for t in instants(0.1, 1.0) {
        let line = corners(&tl, trail, t);
        assert!((length(&line) - 0.3).abs() < 1e-3, "{line:?} at {t}");
    }
}

#[test]
fn last_must_be_positive() {
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let made = std::panic::catch_unwind(|| Trace::new(|_| ORIGIN).last(bad));
        let message = made.err().expect("it panics");
        let message = message.downcast_ref::<String>().unwrap();
        assert!(message.starts_with("fernim: "), "{message}");
    }
}

// ---- its own animations ----

#[test]
fn trace_can_fade_and_change_color_while_it_grows() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace().stroke(YELLOW, 4.0));
    let go = || dot.anim().shift(RIGHT).rate(linear);
    sc.play((go(), trail.anim().color(RED).rate(linear)));
    // moving it does nothing
    sc.play((go(), trail.anim().shift(UP * 3.0).scale(2.0)));
    sc.play((go(), FadeOut::new(trail).rate(linear)));
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t| tl.eval_item(trail, t).unwrap();
    assert_eq!(at(0.5).stroke.paint, YELLOW.lerp(RED, 0.5).into());
    assert_eq!(at(1.0).stroke.paint, RED.into());
    assert!((at(2.5).stroke.paint.color().3 - 0.5).abs() < 1e-3);
    for t in [0.5, 1.0, 1.7, 2.0, 2.5] {
        let line = corners(&tl, trail, t);
        near(line[0], ORIGIN);
        near(*line.last().unwrap(), RIGHT * t);
        assert!((length(&line) - t).abs() < 1e-3);
    }
    assert!(tl.eval_item(trail, 3.0).is_none());
}

/// Given to an animation, it is added when the `play` begins and shown as it grows.
#[test]
fn trace_by_value() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let go = || dot.anim().shift(RIGHT * 2.0).rate(linear);
    sc.play(go());
    let line = dot.trace().stroke(BLUE, 4.0).into_target();
    sc.play((go(), Create::new(&line)));
    sc.play((go(), Write::new(dot.trace()), FadeIn::new(dot.trace())));
    sc.play(FadeOut::new(&line));
    let trail = sc.resolve(line);
    let tl = sc.finish();
    for t in [1.3, 1.9, 2.6] {
        let line = corners(&tl, trail, t);
        near(line[0], RIGHT * 2.0);
        near(*line.last().unwrap(), RIGHT * 2.0 * t);
    }
    assert!(tl.eval_item(trail, 1.0).is_some());
    // the dot and the three lines
    assert_eq!(tl.frame_at(2.5).unwrap().items.len(), 4);
}

#[test]
fn two_traces_of_an_item() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let all = dot.trace();
    let a = sc.add(all.clone());
    sc.play(dot.anim().shift(RIGHT).rate(linear));
    // the same description, later
    let b = sc.add(all);
    let c = sc.add(dot.trace().last(0.25));
    sc.play(dot.anim().shift(RIGHT).rate(linear));
    let tl = sc.finish();
    for (h, want) in [(a, 2.0), (b, 1.0), (c, 0.25)] {
        let got = length(&corners(&tl, h, 2.0));
        assert!((got - want).abs() < 1e-3, "{got} is not {want}");
    }
}

/// Whatever it turns into, its points are curves.
#[test]
fn trace_that_turns_into_something_else() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.play((
        dot.anim().shift(RIGHT),
        Transform::new(trail, Sphere::new(1.0)),
    ));
    sc.wait(0.5);
    let tl = sc.finish();
    let v = tl.eval_item(trail, 1.5).unwrap();
    assert_eq!(v.kind, Kind::Curves);
    assert!((length(&corners_of(&v)) - 1.0).abs() < 1e-3);
}

#[test]
fn while_recording_it_is_empty_and_clearing_erases_it() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.play(dot.anim().shift(RIGHT));
    assert!(sc.get(trail).points.is_empty());
    sc.clear_updaters(trail);
    sc.play(dot.anim().shift(RIGHT));
    let tl = sc.finish();
    assert!((length(&corners(&tl, trail, 0.99)) - 1.0).abs() < 1e-2);
    assert_eq!(corners(&tl, trail, 1.0), []);
    assert_eq!(corners(&tl, trail, 1.5), []);
}

// ---- when the item does something else ----

#[test]
fn still_item_adds_nothing() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(RIGHT));
    let still = sc.add(Dot::new(LEFT));
    let nothing = sc.add(still.trace());
    let trail = sc.add(dot.trace());
    let go = |by| dot.anim().shift(by).duration(0.5).rate(linear);
    sc.wait(3.0);
    sc.play(go(UP));
    sc.wait(3.0);
    sc.play(go(RIGHT));
    let tl = sc.finish();
    assert_eq!(corners(&tl, nothing, 7.0), []);
    assert_eq!(corners(&tl, trail, 3.0), []);
    let moved = corners(&tl, trail, 3.5).len();
    assert!((30..=32).contains(&moved), "{moved}");
    // nothing more while it is still, and the corner is where it stopped
    assert_eq!(corners(&tl, trail, 6.5).len(), moved);
    let line = corners(&tl, trail, 6.51);
    assert_eq!(line.len(), moved + 1);
    near(line[moved - 1], UR);
    let line = corners(&tl, trail, 7.0);
    assert!((length(&line) - 2.0).abs() < 1e-4);
}

/// It goes from where the item was just before to where it is just after.
#[test]
fn jump_draws_a_line() {
    // on a frame, and between two
    for moment in [1.0, 0.93] {
        let mut sc = coarse(10);
        let dot = sc.add(Dot::new(ORIGIN));
        let trail = sc.add(dot.trace());
        let short = sc.add(dot.trace().last(0.5));
        sc.play(dot.anim().shift(RIGHT * 3.0).duration(moment).rate(linear));
        sc.set(dot, |d| {
            d.move_to(UP * 2.0);
        });
        sc.play(dot.anim().shift(LEFT).rate(linear));
        let tl = sc.finish();

        let before = corners(&tl, trail, moment - 0.001);
        assert!((length(&before) - 3.0).abs() < 0.01);
        assert!(before.iter().all(|p| p.y.abs() < 1e-4), "{before:?}");
        for t in instants(moment, moment + 1.0) {
            let line = corners(&tl, trail, t);
            assert!(off(&line, RIGHT * 3.0) < 1e-4, "{line:?}");
            assert!(off(&line, RIGHT * 1.5 + UP) < 1e-4, "{line:?}");
            let want = 3.0 + 13f32.sqrt() + (t - moment);
            assert!((length(&line) - want).abs() < 1e-3, "{line:?} at {t}");
            assert_eq!(*line.last().unwrap(), center(&tl, dot, t));
        }
        // it is not in the last piece once it is old enough
        let line = corners(&tl, short, moment + 0.49);
        assert!(off(&line, RIGHT * 1.5 + UP) < 1e-4, "{line:?}");
        let line = corners(&tl, short, moment + 0.51);
        assert!((length(&line) - 0.5).abs() < 1e-3, "{line:?}");
    }
}

/// The result of a simulation goes back to the start when another one begins, also when that
/// is not on a frame.
#[test]
fn simulation_that_stops_and_starts_again() {
    // sums of 0.07 are rounded up or down when they become the times of the segments
    let sums = (2..=12).map(|n| vec![0.07; n]);
    for waits in sums.chain([vec![0.3], vec![0.35]]) {
        let mut sc = coarse(10);
        let dot = sc.add(Dot::new(ORIGIN));
        let trail = sc.add(dot.trace());
        let sim = sc.simulate(dot, |d, _, dt| {
            d.shift(RIGHT * 10.0 * dt);
        });
        waits.iter().for_each(|w| sc.wait(*w));
        sc.stop_simulation(sim);
        let moment = sc.time();
        sc.simulate(dot, |d, _, dt| {
            d.shift(UP * 10.0 * dt);
        });
        sc.wait(0.5);
        let tl = sc.finish();
        let before = corners(&tl, trail, moment - 0.001);
        assert!((length(&before) - 10.0 * (moment - 0.001)).abs() < 1e-3);
        for t in instants(moment, moment + 0.5) {
            let line = corners(&tl, trail, t);
            for p in before.iter().chain([&ORIGIN]) {
                assert!(off(&line, *p) < 1e-4, "{p} is not in {line:?} at {t}");
            }
            assert!(off(&line, RIGHT * 10.0 * moment) < 1e-3, "{line:?} at {t}");
            // there, back, and up
            let want = 20.0 * moment + 10.0 * (t - moment);
            assert!((length(&line) - want).abs() < 3e-3, "{line:?} at {t}");
        }
    }
}

/// It starts and stops between two frames, so the tail has to know when.
#[test]
fn tail_of_a_simulation_that_starts_and_stops() {
    let mut sc = coarse(10);
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace().last(0.2));
    sc.wait(0.45);
    let sim = sc.simulate(dot, |d, _, dt| {
        d.shift(RIGHT * 10.0 * dt);
    });
    sc.wait(0.32);
    sc.stop_simulation(sim);
    sc.wait(0.6);
    let tl = sc.finish();
    for t in instants(0.2, 1.3) {
        let line = corners(&tl, trail, t);
        let from = center(&tl, dot, t - 0.2);
        let want = center(&tl, dot, t).distance(from);
        assert!((length(&line) - want).abs() < 1e-3, "{line:?} at {t}");
    }
}

/// A corner between two frames is not cut.
#[test]
fn corners_are_where_the_animations_end() {
    let mut sc = coarse(10);
    let g = sc.add(vgroup![Dot::new(ORIGIN), Dot::new(UP)]);
    let whole = sc.add(g.part(&[0]).trace());
    let go = |by| g.part(&[0]).anim().shift(by).duration(0.33).rate(linear);
    sc.play(go(RIGHT));
    sc.play(go(UP));
    sc.play(go(LEFT));
    let tl = sc.finish();
    let line = corners(&tl, whole, 0.98);
    for p in [RIGHT, UR] {
        assert!(off(&line, p) < 1e-4, "{line:?}");
    }
}

#[test]
fn hidden_item_leaves_a_trace() {
    let mut sc = scene();
    let dot = sc.add_hidden(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.always(dot, |d, cx| {
        d.shift(RIGHT * cx.t());
    });
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(tl.eval_item(dot, 0.5).is_none());
    assert!((length(&corners(&tl, trail, 0.5)) - 0.5).abs() < 1e-4);
}

#[test]
fn the_trace_stays_without_the_item() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let faded = sc.add(Dot::new(UP));
    let trails = [sc.add(dot.trace()), sc.add(faded.trace())];
    let go = |h: Handle<VItem>| h.anim().shift(RIGHT);
    sc.play((go(dot), go(faded)));
    sc.remove(dot);
    sc.play(FadeOut::new(faded));
    sc.wait(1.0);
    let tl = sc.finish();
    for trail in trails {
        let line = corners(&tl, trail, 3.0);
        assert!((length(&line) - 1.0).abs() < 1e-4, "{line:?}");
        assert_eq!(line, corners(&tl, trail, 1.0));
    }
}

/// An item that has turned into another one goes back, hidden, to where it was. The trace
/// does not go with it.
#[test]
fn an_item_that_is_replaced_leaves_its_trace() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN).fixed());
    let trail = sc.add(dot.trace());
    let there = Dot::new(RIGHT * 3.0).fixed();
    sc.play(ReplacementTransform::new(dot, there));
    sc.wait(1.0);
    sc.set(dot, |d| {
        d.move_to(UP);
    });
    sc.show(dot);
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [1.0, 1.01, 1.5, 1.99] {
        let v = tl.eval_item(trail, t).unwrap();
        assert_eq!(v.placement, Some(Placement::Screen));
        let line = corners_of(&v);
        assert!((length(&line) - 3.0).abs() < 1e-3, "{line:?} at {t}");
        near(*line.last().unwrap(), RIGHT * 3.0);
    }
    near(*corners(&tl, trail, 2.5).last().unwrap(), UP);
}

/// The same with parts: one that is replaced, one that is inside of it, and one that is not.
#[test]
fn a_part_that_is_replaced_leaves_its_trace() {
    let mut sc = scene();
    let inner = vgroup![Dot::new(RIGHT), Dot::new(RIGHT + UP)];
    let g = sc.add(vgroup![Dot::new(LEFT), inner]);
    let handle = sc.resolve(g.part(&[1]));
    let trails = [
        sc.add(g.part(&[1]).trace()),
        sc.add(handle.trace()),
        sc.add(g.part(&[1, 0]).trace()),
        sc.add(g.parts(&[&[1, 0], &[1, 1]]).trace()),
    ];
    let other = sc.add(g.part(&[0]).trace());
    let there = Square::new(0.5).shift(RIGHT * 4.0);
    sc.play(ReplacementTransform::new(g.part(&[1]), there));
    sc.play(g.part(&[0]).anim().shift(DOWN * 2.0));
    // it is shown again by itself, and the second time by an animation
    sc.show(handle);
    sc.wait(0.5);
    let there = Square::new(0.5).shift(RIGHT * 4.0);
    sc.play(ReplacementTransform::new(handle, there));
    sc.play(handle.anim().shift(UP * 3.0));
    let tl = sc.finish();

    let ends = trails.map(|h| *corners(&tl, h, 1.0).last().unwrap());
    for (i, (h, end)) in trails.into_iter().zip(ends).enumerate() {
        assert!(end.x > 3.5, "{i}: {end}");
        for t in [1.0, 1.01, 1.5, 1.99] {
            assert_eq!(*corners(&tl, h, t).last().unwrap(), end, "{i} at {t}");
        }
        let again = *corners(&tl, h, 2.2).last().unwrap();
        assert!((again.x - 1.0).abs() < 1e-4, "{i}: {again}");
        let last = *corners(&tl, h, 4.5).last().unwrap();
        near(
            last,
            center(&tl, handle, 4.5) + again - center(&tl, handle, 2.2),
        );
    }
    near(*corners(&tl, other, 2.0).last().unwrap(), LEFT + DOWN * 2.0);
}

/// A part does not stop because one that is inside of it was replaced.
#[test]
fn what_contains_a_replaced_part_goes_on() {
    let mut sc = scene();
    let g = sc.add(vgroup![Dot::new(LEFT), Dot::new(RIGHT)]);
    let trail = sc.add(g.trace());
    sc.play(ReplacementTransform::new(g.part(&[1]), Dot::new(RIGHT)));
    sc.play(g.anim().shift(UP));
    let tl = sc.finish();
    near(*corners(&tl, trail, 2.0).last().unwrap(), UP);
}

/// `Uncreate` hides the item and gives it back its shape. The trace stays where the last of
/// it was seen, until the item is shown again.
#[test]
fn an_item_that_is_undrawn_leaves_its_trace() {
    let mut sc = scene();
    let line = sc.add(Line::new(ORIGIN, RIGHT * 4.0));
    let g = sc.add(vgroup![Dot::new(DOWN), Line::new(ORIGIN, RIGHT * 4.0)]);
    let trails = [sc.add(line.trace()), sc.add(g.part(&[1]).trace())];
    sc.play((Uncreate::new(line), Uncreate::new(g.part(&[1]))));
    sc.wait(1.0);
    sc.show(line);
    sc.show(g.part(&[1]));
    sc.play((line.anim().shift(UP), g.anim().shift(UP)));
    let tl = sc.finish();
    for trail in trails {
        for t in [1.0, 1.5, 1.99] {
            let line = corners(&tl, trail, t);
            near(line[0], RIGHT * 2.0);
            assert!(line.last().unwrap().length() < 1e-2, "{t}: {line:?}");
            assert!((length(&line) - 2.0).abs() < 1e-2, "{t}: {line:?}");
        }
        near(*corners(&tl, trail, 3.0).last().unwrap(), UR + RIGHT);
    }
}

/// What fades out does not move, so its trace has nothing to stop at.
#[test]
fn an_item_that_has_faded_out_goes_on() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.play(FadeOut::new(dot));
    sc.set(dot, |d| {
        d.shift(RIGHT);
    });
    let tl = sc.finish();
    assert!(corners(&tl, trail, 0.99).len() < 2);
    near(*corners(&tl, trail, 1.0).last().unwrap(), RIGHT);
}

/// An item without points has no center, although `center` says the origin.
#[test]
fn an_item_without_points_is_nowhere() {
    let mut sc = scene();
    let dot = sc.add_hidden(Dot::new(RIGHT * 3.0));
    let trail = sc.add(dot.trace());
    sc.play(Create::new(dot));
    sc.play(dot.anim().shift(UP));
    let tl = sc.finish();
    for t in instants(0.0, 2.0) {
        let line = corners(&tl, trail, t);
        assert!(line.iter().all(|p| p.x > 2.9), "{line:?} at {t}");
    }
    near(*corners(&tl, trail, 2.0).last().unwrap(), RIGHT * 3.0 + UP);
}

#[test]
fn positions_that_are_not_finite_are_left_out() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        // in the middle, at the start and at the end
        for (from, to) in [(0.4, 0.6), (-1.0, 0.3), (0.7, 2.0)] {
            let mut sc = scene();
            let is_bad = move |t: f32| t > from && t < to;
            let place = move |t: f32| Vec3::new(if is_bad(t) { bad } else { t }, 0.0, 0.0);
            let dot = sc.add(Dot::new(ORIGIN));
            sc.always(dot, move |d, cx| {
                d.move_to(place(cx.t()));
            });
            let facing = sc.add(Dot::new(ORIGIN).facing());
            sc.always(facing, move |d, cx| {
                let by = place(cx.t());
                d.shift(by);
            });
            let trails = [
                sc.add(dot.trace()),
                sc.add(Trace::new(move |cx| place(cx.t()))),
                sc.add(facing.trace()),
            ];
            let short = sc.add(dot.trace().last(0.1));
            sc.wait(1.0);
            let tl = sc.finish();
            for t in instants(0.0, 1.0) {
                // what was drawn before stays, and then it goes on
                let begin = if from < 0.0 { to } else { 0.0 };
                let end = if is_bad(t) { from.max(begin) } else { t };
                for trail in trails {
                    let v = tl.eval_item(trail, t).unwrap();
                    assert!(v.pivot.is_none_or(|p| p.is_finite()));
                    let got = length(&corners_of(&v));
                    let want = (end - begin).max(0.0);
                    assert!((got - want).abs() < 0.02, "{got} is not {want} at {t}");
                }
                let got = length(&corners(&tl, short, t));
                assert!(got <= 0.1 + 1e-4, "{got} at {t}");
            }
        }
    }
}

/// The center of a surface with holes is that of the rest.
#[test]
fn trace_of_a_surface_with_holes() {
    let mut sc = scene();
    let hole = |x: f32, y: f32| {
        let z = if x > 0.4 { f32::NAN } else { 0.0 };
        Vec3::new(x, y, z)
    };
    let s = sc.add(Surface::new(hole));
    let trail = sc.add(s.trace());
    sc.play(s.anim().shift(UP * 2.0));
    let tl = sc.finish();
    assert!((length(&corners(&tl, trail, 1.0)) - 2.0).abs() < 1e-3);
}

// ---- where it is ----

fn placement(tl: &Timeline, h: Handle<VItem>, t: f32) -> Placement {
    let index = {
        let v = tl.eval_item(h, t).unwrap();
        let items = tl.frame_at(t).unwrap().items;
        let found = items.into_iter().find(|i| i.stroke == v.stroke);
        found.expect("it is drawn")
    };
    index.placement.unwrap()
}

#[test]
fn fixed_item_leaves_a_fixed_trace() {
    let mut sc = scene();
    let world = sc.add(Dot::new(ORIGIN));
    let fixed = sc.add(Dot::new(ORIGIN).fixed());
    // the parts inherit it
    let group = sc.add(vgroup![Square::new(1.0), Dot::new(RIGHT)].fixed());
    let part = group.part(&[1]);
    let traces = [
        (world.trace(), Placement::World),
        (fixed.trace(), Placement::Screen),
        (part.trace(), Placement::Screen),
        (group.parts(&[&[1]]).trace(), Placement::Screen),
        (Trace::new(|cx| RIGHT * cx.t()), Placement::World),
    ];
    let mut trails = Vec::new();
    for (i, (trace, want)) in traces.into_iter().enumerate() {
        trails.push((sc.add(trace.stroke(BLUE, 7.0 + i as f32)), want));
    }
    let own = sc.add(Trace::new(|cx| RIGHT * cx.t()).stroke(BLUE, 20.0));
    sc.set(own, |v| v.placement = Some(Placement::Screen));
    trails.push((own, Placement::Screen));
    let camera = sc.camera();
    sc.play((
        world.anim().shift(RIGHT),
        fixed.anim().shift(RIGHT),
        group.anim().shift(RIGHT),
        camera.anim().zoom(2.0),
    ));
    let tl = sc.finish();
    for t in [0.5, 1.0] {
        for (h, want) in &trails {
            assert_eq!(placement(&tl, *h, t), *want, "{:?}", tl.eval_item(*h, t));
        }
    }
}

/// Where the center of `h`, which faces the camera from `pivot`, is seen in the frame.
fn seen(tl: &Timeline, h: Handle<VItem>, pivot: Vec3, t: f32) -> Vec2 {
    let from = tl.frame_at(t).unwrap().camera.project(pivot).unwrap();
    from.truncate() + (center(tl, h, t) - pivot).truncate()
}

/// Its trace is a line in the scene, through the places where its center is seen.
#[test]
fn trace_of_an_item_that_faces_the_camera() {
    let mut sc = scene();
    let camera = sc.camera();
    sc.set(camera, |c| {
        (c.height, c.theta, c.phi, c.fov) = (3.0, 0.5, 1.0, 0.8);
    });
    let whole = sc.add(Square::new(0.5).shift(RIGHT).facing());
    let group = sc.add(vgroup![Dot::new(LEFT), Dot::new(UR)].facing());
    let part = sc.resolve(group.part(&[1]));
    let trails = [sc.add(whole.trace()), sc.add(part.trace())];
    let go = |by| (whole.anim().shift(by), group.anim().shift(by));
    sc.play(go(UP * 2.0 + OUT));
    sc.play((whole.anim().shift(LEFT), part.anim().shift(DOWN * 0.5)));
    // from here on the camera moves too
    sc.play((go(DOWN), camera.anim().zoom(0.5).orbit(0.5, -0.4)));
    let tl = sc.finish();

    let mut before: [Vec<Vec3>; 2] = Default::default();
    for t in instants(0.2, 3.0) {
        for (i, h) in [whole, part].into_iter().enumerate() {
            let v = tl.eval_item(trails[i], t).unwrap();
            assert_eq!(v.placement, Some(Placement::World));
            let end = *corners_of(&v).last().unwrap();
            let pivot = tl.eval_item([whole, group][i], t).unwrap().pivot.unwrap();
            let at = tl.frame_at(t).unwrap().camera.project(end).unwrap();
            let want = seen(&tl, h, pivot, t);
            assert!((at.truncate() - want).length() < 1e-4, "{at} at {t}");
            if i == 0 {
                near(end, center(&tl, h, t));
            }
        }
    }
    // what is drawn stays where it was in the scene
    for t in (12..=180).map(|k| tl.frame_time(k)) {
        for i in 0..2 {
            let line = corners(&tl, trails[i], t);
            for p in &before[i] {
                assert!(off(&line, *p) < 1.1e-4, "{p} moved at {t}");
            }
            before[i].push(*line.last().unwrap());
        }
    }
    assert!(before[0].len() > 100);
}

/// Several that face the camera, each from its own place, are around the middle of them.
#[test]
fn trace_of_several_items_that_face_the_camera() {
    let mut sc = scene();
    sc.set(sc.camera(), |c| c.height = 2.0);
    let g = sc.add(vgroup![
        Dot::new(LEFT).facing(),
        Dot::new(RIGHT * 3.0).facing()
    ]);
    let trail = sc.add(g.parts(&[&[0], &[1]]).trace());
    sc.play(g.anim().shift(UP));
    let tl = sc.finish();
    let line = corners(&tl, trail, 1.0);
    near(line[0], RIGHT);
    near(*line.last().unwrap(), UR);
}

/// The trace of a whole item does not depend on the camera, so the camera can follow it.
#[test]
fn camera_that_follows_a_trace() {
    let mut sc = scene();
    let label = sc.add(Square::new(0.5).facing());
    let trail = sc.add(label.trace());
    sc.always(sc.camera(), move |c, cx| {
        c.focus = cx.get(trail).points.last().copied().unwrap_or(ORIGIN);
    });
    sc.play(label.anim().shift(RIGHT * 2.0));
    let tl = sc.finish();
    near(tl.frame_at(1.0).unwrap().camera.focus, RIGHT * 2.0);
}

// ---- the samples ----

#[test]
fn substeps_make_it_finer() {
    let far = |substeps: u32| {
        let mut sc = coarse(10);
        sc.substeps(substeps);
        let speed = 3.0;
        let by_updater = sc.add(Dot::new(RIGHT * 2.0));
        let by_simulation = sc.add(Dot::new(RIGHT * 2.0));
        sc.simulate(by_simulation, move |d, _, dt| {
            d.rotate_about(speed * dt, ORIGIN);
        });
        sc.always(by_updater, move |d, cx| {
            d.rotate_about(speed * cx.t(), ORIGIN);
        });
        let trails = [by_updater.trace(), by_simulation.trace()].map(|t| sc.add(t));
        sc.wait(1.5);
        let tl = sc.finish();
        // how far from the circle the middle of its pieces is
        trails.map(|h| {
            let line = corners(&tl, h, 1.5);
            let middles = line.windows(2).map(|w| (w[0] + w[1]) / 2.0);
            middles.map(|p| 2.0 - p.length()).fold(0.0, f32::max)
        })
    };
    let ([updater, simulation], eight) = (far(1), far(8));
    // where the updater puts it between two frames is known, and not where the simulation does
    assert!(updater < 0.001, "{updater}");
    assert!(simulation > 0.02, "{simulation}");
    assert!(eight.iter().all(|far| *far < 0.001), "{eight:?}");
}

/// The trace until 1.5 s of a point that goes twice around a circle in each second.
fn around(fps: u32) -> Vec<Vec3> {
    let mut sc = coarse(fps);
    let dot = sc.add(Dot::new(RIGHT * 2.0));
    let trail = sc.add(dot.trace());
    let turn = dot.anim().rotate_about(TAU * 3.0, ORIGIN);
    sc.play(turn.duration(1.5).rate(linear));
    corners(&sc.finish(), trail, 1.5)
}

/// With 10 frames in each second there would be five straight lines in each turn.
#[test]
fn a_curve_does_not_depend_on_the_frames() {
    for fps in [10, 30, 60] {
        let line = around(fps);
        for w in line.windows(2) {
            let middle = (w[0] + w[1]) / 2.0;
            assert!(2.0 - middle.length() < 5e-4, "{middle} with {fps} fps");
            assert!((w[0].length() - 2.0).abs() < 1e-4);
        }
        assert!((length(&line) - 6.0 * TAU).abs() < 0.02);
        assert!(line.len() < 1000, "{} with {fps} fps", line.len());
    }
}

/// What goes straight has no more places than frames, though it does not go evenly.
#[test]
fn a_straight_line_has_no_more_places() {
    let mut sc = coarse(10);
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.play(dot.anim().shift(UR * 3.0).duration(2.0));
    let line = corners(&sc.finish(), trail, 2.0);
    assert!(line.len() <= 21, "{}", line.len());
}

/// The point turns back between two frames, at 0.25 s, 0.75 s...
#[test]
fn a_corner_between_two_frames_stays() {
    let mut sc = coarse(10);
    let up = |t: f32| 1.0 - ((t * 2.0 - 0.5).rem_euclid(2.0) - 1.0).abs();
    let place = move |t: f32| Vec3::new(t, up(t), 0.0);
    let trail = sc.add(Trace::new(move |cx| place(cx.t())));
    sc.wait(3.0);
    let line = corners(&sc.finish(), trail, 3.0);
    for k in 0..6 {
        let corner = place(0.25 + 0.5 * k as f32);
        assert!(off(&line, corner) < 2e-3, "{corner} in {line:?}");
    }
    // and all of it is where the point has been
    line.iter().for_each(|p| near(*p, place(p.x)));
}

/// In each frame it is in the middle, and also half way to the next one.
#[test]
fn a_wave_as_long_as_a_frame_is_seen() {
    let mut sc = coarse(10);
    let place = |t: f32| Vec3::new(t, 0.2 * (t * 10.0 * TAU).sin(), 0.0);
    let trail = sc.add(Trace::new(move |cx| place(cx.t())));
    sc.wait(1.0);
    let line = corners(&sc.finish(), trail, 1.0);
    for t in instants(0.0, 1.0) {
        assert!(off(&line, place(t)) < 1e-3, "at {t}");
    }
}

/// A simulation that starts between two frames has its steps between those of the scene.
#[test]
fn a_simulation_between_frames_does_not_send_it_back() {
    let mut sc = coarse(10);
    sc.wait(0.033);
    let x = sc.add(ValueTracker::new(0.0));
    sc.simulate(x, |x, cx, dt| x.value += (1.0 + cx.t()) * dt);
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |d, cx| {
        let (x, t) = (cx.get(x).value, cx.t());
        d.move_to(Vec3::new(x, (t * 9.0).sin(), 0.0));
    });
    let trail = sc.add(dot.trace());
    sc.wait(2.0);
    let tl = sc.finish();
    let line = corners(&tl, trail, 2.0);
    assert!(line.windows(2).all(|w| w[0].x < w[1].x), "{line:?}");
    for t in instants(0.1, 2.0) {
        let now = center(&tl, dot, t);
        assert!(off(&line, now) < 2e-3, "{now} at {t}");
    }
}

#[test]
fn frames_in_any_order_are_equal() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let body = sc.add(Dot::new(ORIGIN));
    let trails = [sc.add(dot.trace()), sc.add(body.trace().last(0.3))];
    sc.simulate(body, |b, cx, dt| {
        b.shift(Vec3::new(1.0, cx.t().cos(), 0.0) * dt);
    });
    sc.play(dot.anim().rotate_about(2.0, UP).duration(2.0));
    let tl = sc.finish();
    let times: Vec<f32> = (0..tl.frame_count()).map(|k| tl.frame_time(k)).collect();
    let forward: Vec<Frame> = times.iter().map(|t| tl.frame_at(*t).unwrap()).collect();
    let mut backward: Vec<Frame> = times
        .iter()
        .rev()
        .map(|t| tl.frame_at(*t).unwrap())
        .collect();
    backward.reverse();
    for (trail, places) in trails.into_iter().zip([80, 18]) {
        assert!(corners(&tl, trail, 1.5).len() > places);
    }
    assert!(forward == backward);
    std::thread::scope(|s| {
        for part in 0..3 {
            let (tl, times, forward) = (&tl, &times, &forward);
            s.spawn(move || {
                for k in (part..times.len()).step_by(3) {
                    assert!(tl.frame_at(times[k]).unwrap() == forward[k]);
                }
            });
        }
    });
}

/// Neither the duration of the scene nor that of the trace can be a problem.
#[test]
fn scenes_without_time() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let trail = sc.add(dot.trace());
    sc.play(dot.anim().shift(RIGHT).duration(0.0));
    let tl = sc.finish();
    assert_eq!(corners(&tl, trail, 0.0), []);
}

#[test]
fn a_trace_of_itself_is_a_cycle() {
    let mut sc = scene();
    let first = Trace::new(|_| ORIGIN).into_target();
    let trail = sc.resolve(&first);
    let other = sc.add(Trace::new(move |cx| {
        cx.get(trail).center() + RIGHT * cx.t()
    }));
    sc.always(trail, move |v, cx| {
        v.shift(cx.get(other).center());
    });
    sc.show(trail);
    sc.wait(0.5);
    let tl = sc.finish();
    assert!(matches!(tl.frame_at(0.3), Err(EvalError::Cycle { .. })));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn an_item_of_another_scene_panics() {
    let mut other = scene();
    let dot = other.add(Dot::new(ORIGIN));
    scene().add(dot.trace());
}
