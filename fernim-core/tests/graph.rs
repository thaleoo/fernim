//! Curves drawn on axes, loose and attached.

mod curve;

use fernim_core::coords::CoordChange;
use fernim_core::item::RenderList;
use fernim_core::timeline::Timeline;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fernim_core::prelude::*;

type F = fn(f32) -> f32;

const SQUARE: F = |x| x * x;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Axes with x in -2..2 and y in 0..4, not in the middle of the scene.
fn axes_item() -> Axes {
    let mut axes = Axes::new()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(0.0..=4.0, 1.0)
        .size(8.0, 5.0);
    axes.root_mut().shift(Vec3::new(0.5, -0.25, 0.0));
    axes
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 2e-3, "{a} is not {b}");
}

fn anchors(v: &VItem) -> Vec<Vec3> {
    let mut out = Vec::new();
    for r in v.subpath_ranges() {
        out.push(v.points[r.start]);
        out.extend(v.points[r].chunks_exact(4).map(|c| c[3]));
    }
    out
}

fn all_finite(v: &VItem) -> bool {
    v.points.iter().all(|p| p.is_finite())
}

/// Every anchor of `v`, once moved back by `shift`, is on the graph of `f`.
/// Far from the box, where `f32` gives less, the error is relative.
#[track_caller]
fn assert_on(v: &VItem, axes: &Axes, f: F, shift: Vec3) {
    assert!(!v.points.is_empty());
    for p in anchors(v) {
        let p = p - shift;
        let (x, y) = axes.p2c(p).unwrap();
        // The distance to the graph, not the difference of heights: next to a
        // pole the rounding of x is a long way up.
        let near = [-1e-5, 0.0, 1e-5].map(|d| f(x + d));
        let (lo, hi) = (
            near.iter().copied().fold(f32::MAX, f32::min),
            near.iter().copied().fold(f32::MIN, f32::max),
        );
        let slack = 1e-3 + 1e-4 * y.abs();
        assert!(y > lo - slack && y < hi + slack, "({x}, {y}): {lo}..{hi}");
    }
}

/// `v` is the graph of `f` over the whole range, moved by `shift`.
#[track_caller]
fn assert_graph(v: &VItem, axes: &Axes, f: F, shift: Vec3) {
    assert_on(v, axes, f, shift);
    let (lo, hi) = axes.coord_map().x_range();
    assert_close(v.points[0], axes.c2p(lo, f(lo)) + shift);
    assert_close(*v.points.last().unwrap(), axes.c2p(hi, f(hi)) + shift);
}

/// Attached graph of `f` on the axes of `axes_item`.
fn plotted(f: F) -> (Scene, Handle<Axes>, Handle<Graph>) {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let curve = sc.add(axes.plot(f).stroke(BLUE, 3.0));
    (sc, axes, curve)
}

/// The curve and the axes at `n + 1` times.
fn frames(tl: &Timeline, axes: Handle<Axes>, curve: Handle<Graph>, n: usize) -> Vec<(VItem, Axes)> {
    (0..=n)
        .map(|i| tl.duration() * i as f32 / n as f32)
        .map(|t| {
            let v = tl.eval_item(curve, t).unwrap().root().clone();
            (v, tl.eval_item(axes, t).unwrap())
        })
        .collect()
}

// ---- Drawing ----

#[test]
fn plot_passes_through_the_function() {
    let axes = axes_item();
    let v: VItem = axes.plot(SQUARE).stroke(RED, 5.0).into();
    assert_eq!(anchors(&v).len(), 200);
    assert_graph(&v, &axes, SQUARE, ORIGIN);
    assert_eq!((v.stroke.paint.color(), v.stroke.width), (RED, 5.0));
    assert!(!v.has_fill());
    let few: VItem = axes.plot(SQUARE).samples(11).fill(BLUE, 0.5).into();
    assert_eq!(anchors(&few).len(), 11);
    assert_eq!((few.fill.paint.color(), few.fill.opacity), (BLUE, 0.5));
    // both kinds of curve are the same
    let mut sc = scene();
    let axes = sc.add(axes);
    let attached = sc.add(axes.plot(SQUARE).stroke(RED, 5.0));
    assert_eq!(sc.get(attached).root(), &v);
}

#[test]
fn parametric_curves() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let circle = |t: f32| (t.cos(), 2.0 + t.sin());
    let v: VItem = sc.get(axes).parametric(circle, 0.0..=TAU).into();
    let h = sc.add(axes.parametric(circle, 0.0..=TAU));
    assert_eq!(sc.get(h).root(), &v);
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let now = sc.get(axes).clone();
    assert_eq!(anchors(&v).len(), 200);
    for p in anchors(sc.get(h).root()) {
        let (x, y) = now.p2c(p).unwrap();
        assert!((x.hypot(y - 2.0) - 1.0).abs() < 1e-3);
    }
}

#[test]
fn smoothing_can_be_turned_off() {
    let axes = axes_item();
    let v: VItem = axes.plot(SQUARE).samples(3).smoothing(false).into();
    for c in v.points.chunks_exact(4) {
        assert_close(c[1], c[0].lerp(c[3], 1.0 / 3.0));
    }
}

// ---- Following ----

#[test]
fn plot_follows_the_range() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    let grow = axes.anim().x_range(-4.0..=4.0, 1.0);
    sc.play(grow.y_range(0.0..=16.0, 4.0));
    sc.play(axes.anim().x_range(1.0..=1.5, 0.1).shift(UP).rotate(0.4));
    assert_graph(sc.get(curve).root(), sc.get(axes), SQUARE, ORIGIN);
    let tl = sc.finish();
    for (v, axes) in frames(&tl, axes, curve, 20) {
        assert_eq!(anchors(&v).len(), 200);
        assert_graph(&v, &axes, SQUARE, ORIGIN);
        assert_eq!((v.stroke.paint.color(), v.stroke.width), (BLUE, 3.0));
    }
}

#[test]
fn a_fixed_domain_stays() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let curve = sc.add(axes.plot(SQUARE).domain(0.0..=1.0));
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let tl = sc.finish();
    for (v, axes) in frames(&tl, axes, curve, 10) {
        assert_on(&v, &axes, SQUARE, ORIGIN);
        assert_close(v.points[0], axes.c2p(0.0, 0.0));
        assert_close(*v.points.last().unwrap(), axes.c2p(1.0, 1.0));
    }
}

#[test]
fn the_function_is_only_called_for_a_new_range() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let f = move |x| {
        count.fetch_add(1, Ordering::Relaxed);
        x * x
    };
    let curve = sc.add(axes.plot(f.clone()));
    let built = calls.load(Ordering::Relaxed);
    sc.play(axes.anim().y_range(0.0..=8.0, 1.0).scale(0.5).rotate(1.0));
    let tl = sc.finish();
    for (v, axes) in frames(&tl, axes, curve, 10) {
        assert_graph(&v, &axes, SQUARE, ORIGIN);
    }
    assert_eq!(calls.load(Ordering::Relaxed), built);
    // nor for that if the curve has its own
    let mut sc = scene();
    let axes = sc.add(axes_item());
    sc.add(axes.plot(f).domain(0.0..=1.0));
    let built = calls.load(Ordering::Relaxed);
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    sc.finish().frame_at(0.5).unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), built);
}

#[test]
fn a_loose_curve_attached_later_follows_too() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let loose = sc.get(axes).plot(SQUARE);
    let curve = sc.add(loose);
    sc.attach(curve, axes);
    sc.play(axes.anim().x_range(-3.0..=1.0, 1.0));
    assert_graph(sc.get(curve).root(), sc.get(axes), SQUARE, ORIGIN);
}

/// Rounding does not make a curve look edited.
#[test]
fn it_still_samples_after_many_changes_of_place() {
    let fs: [F; 3] = [|x| x.exp(), |x| x.sin(), |x| 1.0 / x];
    for f in fs {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let curve = sc.add(axes.plot(f).discontinuities([0.0]));
        for i in 0..60 {
            let a = i as f32 * 0.37;
            let by = Vec3::new(a.sin(), a.cos(), 0.0) * 0.3;
            sc.play(axes.anim().shift(by).rotate(a.cos()));
        }
        // a thousand times higher
        sc.play(axes.anim().y_range(0.0..=0.004, 0.001));
        sc.play(axes.anim().y_range(0.0..=4.0, 1.0));
        sc.play(axes.anim().x_range(-3.0..=3.0, 1.0));
        let (v, axes) = (sc.get(curve).root(), sc.get(axes));
        assert_close(v.points[0], axes.c2p(-3.0, f(-3.0)));
        assert_close(*v.points.last().unwrap(), axes.c2p(3.0, f(3.0)));
        // far away, on axes that are rotated, x is lost to rounding
        let near = anchors(v).into_iter().filter(|p| p.length() < 50.0);
        for p in near {
            let (x, y) = axes.p2c(p).unwrap();
            assert!((y - f(x)).abs() < 1e-3 * (1.0 + y * y));
        }
    }
}

#[test]
fn a_large_zoom_does_not_enlarge_rounding() {
    // It starts in the middle of the range: the corners of the axes are exact.
    let f: F = |x| if x < 0.0 { f32::NAN } else { 1.0 };
    let mut sc = scene();
    let axes = sc.add(axes_item().x_range(-2e5..=2e5, 1e5));
    let curve = sc.add(axes.plot(f));
    sc.play(axes.anim().shift(RIGHT * 10.0));
    for i in 0..20 {
        sc.play(axes.anim().rotate(0.1 * i as f32));
    }
    sc.play(axes.anim().x_range(-2.0..=2.0, 1.0));
    let end = *sc.get(curve).root().points.last().unwrap();
    assert_close(end, sc.get(axes).c2p(2.0, 1.0));
}

// ---- Own edits ----

#[test]
fn own_edits_are_kept() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    sc.play(curve.anim().shift(UP).color(RED).stroke_width(7.0));
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let tl = sc.finish();
    for (v, axes) in &frames(&tl, axes, curve, 20)[10..] {
        assert_graph(v, axes, SQUARE, UP);
        assert_eq!((v.stroke.paint.color(), v.stroke.width), (RED, 7.0));
    }
}

#[test]
fn a_shift_during_the_change_of_range() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    // the shift is made in the old axes, where a unit is twice as wide
    let range = axes.anim().x_range(-4.0..=4.0, 1.0);
    sc.play((range, curve.anim().shift(RIGHT + UP)));
    let v = sc.get(curve).root();
    assert_graph(v, sc.get(axes), SQUARE, RIGHT * 0.5 + UP);
}

#[test]
fn straight_lines_and_constants() {
    let fs: [F; 3] = [|_| 2.0, |x| x, |_| 0.0];
    for f in fs {
        for by in [UP, RIGHT, Vec3::new(-1.0, 0.5, 0.0)] {
            let (mut sc, axes, curve) = plotted(f);
            sc.play(curve.anim().shift(by));
            sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
            // the shift is one of coordinates too
            let by = Vec3::new(by.x / 2.0, by.y, 0.0);
            assert_graph(sc.get(curve).root(), sc.get(axes), f, by);
        }
        // a line that is half as long is not the whole graph any more
        let (mut sc, axes, curve) = plotted(f);
        sc.play(curve.anim().scale(0.5));
        let before = sc.get(curve).root().clone();
        sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
        let width = sc.get(curve).root().width();
        assert!((width - before.width() / 2.0).abs() < 1e-3);
    }
}

/// After the change each point is where its coordinates are.
#[track_caller]
fn assert_only_stretches(mut sc: Scene, axes: Handle<Axes>, curve: Handle<Graph>) {
    let (before, map) = (sc.get(curve).root().clone(), sc.get(axes).coord_map());
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let (after, now) = (sc.get(curve).root(), sc.get(axes).coord_map());
    assert_eq!(before.points.len(), after.points.len());
    for (p, q) in before.points.iter().zip(&after.points) {
        assert_close(*q, now.c2p(map.p2c(*p).unwrap()));
    }
}

#[test]
fn a_transformed_curve_only_stretches() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    let other = sc.add_hidden(axes.plot(|x| 1.0 + x.sin()));
    sc.play(Transform::new(curve, other));
    assert_only_stretches(sc, axes, curve);
}

#[test]
fn a_rotated_or_scaled_curve_only_stretches() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    sc.play(curve.anim().rotate(0.3));
    assert_only_stretches(sc, axes, curve);
    let (mut sc, axes, curve) = plotted(SQUARE);
    sc.play(curve.anim().scale(1.1));
    assert_only_stretches(sc, axes, curve);
}

#[test]
fn a_replacement_follows_with_its_own_function() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    let line = sc.add_hidden(axes.plot(|x| x).stroke(RED, 2.0));
    sc.play(ReplacementTransform::new(curve, line));
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    assert_graph(sc.get(line).root(), sc.get(axes), |x| x, ORIGIN);
    let tl = sc.finish();
    assert!(tl.eval_item(curve, 1.5).is_none());
    let (v, now) = (tl.eval_item(line, 1.5), tl.eval_item(axes, 1.5));
    assert_graph(v.unwrap().root(), &now.unwrap(), |x| x, ORIGIN);
}

#[test]
fn a_change_of_range_while_it_is_drawn() {
    type Draw = fn(Handle<Graph>) -> Box<dyn Animation>;
    let draw: [Draw; 4] = [
        |h| Box::new(Create::new(h).rate(linear)),
        |h| Box::new(Write::new(h).rate(linear)),
        |h| Box::new(Uncreate::new(h).rate(linear)),
        |h| Box::new(Create::new(h).duration(0.4).rate(linear)),
    ];
    for (i, draw) in draw.into_iter().enumerate() {
        for by in [ORIGIN, UP] {
            let (mut sc, axes, curve) = plotted(SQUARE);
            sc.set(curve, |c| {
                c.root_mut().shift(by);
            });
            let range = axes.anim().x_range(-4.0..=4.0, 1.0).rate(linear);
            sc.play((draw(curve), range));
            let tl = sc.finish();
            for k in 1..100 {
                let t = k as f32 / 100.0;
                let v = tl.eval_item(curve, t).unwrap().root().clone();
                let now = tl.eval_item(axes, t).unwrap();
                let part = match i {
                    0 => t,
                    1 => (2.0 * t).min(1.0),
                    2 => 1.0 - t,
                    _ => (t / 0.4).min(1.0),
                };
                // it always starts at the end of the range, and has got as
                // far as it would with the axes still
                let (lo, hi) = now.coord_map().x_range();
                assert_close(v.points[0], now.c2p(lo, lo * lo) + by);
                let end = now.p2c(*v.points.last().unwrap() - by).unwrap();
                let x = lo + (hi - lo) * part;
                assert!((end.0 - x).abs() < 1e-2, "{} is not {x}", end.0);
                assert!((end.1 - end.0 * end.0).abs() < 1e-2);
            }
        }
    }
}

// ---- Morphs ----

#[track_caller]
fn assert_same_points(a: &VItem, b: &VItem) {
    assert_eq!(a.points.len(), b.points.len());
    for (p, q) in a.points.iter().zip(&b.points) {
        assert!((*p - *q).length() < 1e-3, "{p} is not {q}");
    }
}

/// `x²`, a hidden `1 + sin x`, and the animation of the first into the second,
/// which may replace it.
fn morphing(replace: bool) -> (Scene, Handle<Axes>, [Handle<Graph>; 2], Box<dyn Animation>) {
    let (mut sc, axes, a) = plotted(SQUARE);
    let b = sc.add_hidden(axes.plot(|x| 1.0 + x.sin()));
    let morph = if replace {
        ReplacementTransform::new(a, b).rate(linear).boxed()
    } else {
        Transform::new(a, b).rate(linear).boxed()
    };
    (sc, axes, [a, b], morph)
}

/// The curves are continuous at the start of the morph and at its end, which
/// is also what is seen of the second one.
#[track_caller]
fn assert_smooth_morph(
    sc: Scene,
    axes: Handle<Axes>,
    [a, b]: [Handle<Graph>; 2],
    replace: bool,
    from: f32,
) {
    let seen = sc.get(b).root().clone();
    if !replace {
        assert_same_points(sc.get(a).root(), &seen);
    }
    let tl = sc.finish();
    let at = |h: Handle<Graph>, t| tl.eval_item(h, t).unwrap().root().clone();
    // no farther than the morph and the zoom take it in that time
    let (before, after) = (at(a, from), at(a, from + 1e-3));
    let start = tl.eval_item(axes, from).unwrap();
    assert_graph(&before, &start, SQUARE, ORIGIN);
    assert_eq!(before.points.len(), after.points.len());
    for (p, q) in before.points.iter().zip(&after.points) {
        assert!((*p - *q).length() < 0.03, "{p} jumps to {q}");
    }
    let until = from + 1.0;
    assert_same_points(&at(a, until - 1e-5), &seen);
    assert_same_points(&at(if replace { b } else { a }, until), &seen);
}

#[test]
fn a_morph_after_a_change_of_range_in_the_same_play() {
    for replace in [false, true] {
        let (mut sc, axes, curves, morph) = morphing(replace);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(Succession::new(vec![range, morph, Wait(0.5).boxed()]));
        assert_graph(
            sc.get(curves[1]).root(),
            sc.get(axes),
            |x| 1.0 + x.sin(),
            ORIGIN,
        );
        assert_smooth_morph(sc, axes, curves, replace, 1.0);
    }
}

#[test]
fn a_morph_during_a_change_of_range_written_before_it() {
    for replace in [false, true] {
        let (mut sc, axes, curves, morph) = morphing(replace);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(vec![range, morph]);
        sc.wait(0.5);
        assert_smooth_morph(sc, axes, curves, replace, 0.0);
    }
}

/// The curve `f` as it is on `axes` at `t`.
fn drawn_at(tl: &Timeline, axes: Handle<Axes>, f: F, t: f32) -> VItem {
    tl.eval_item(axes, t).unwrap().plot(f).into()
}

#[test]
fn a_morph_shorter_than_the_change_of_range_ends_in_the_other_curve() {
    for replace in [false, true] {
        let (mut sc, axes, [a, b], morph) = morphing(replace);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0);
        sc.play((range.duration(2.0).rate(linear), morph));
        let tl = sc.finish();
        let seen = drawn_at(&tl, axes, |x| 1.0 + x.sin(), 1.0);
        let last = tl.eval_item(a, 1.0 - 1e-5).unwrap();
        assert_same_points(last.root(), &seen);
        let next = tl.eval_item(if replace { b } else { a }, 1.0).unwrap();
        assert_same_points(next.root(), &seen);
        if replace {
            let end = drawn_at(&tl, axes, |x| 1.0 + x.sin(), 2.0);
            assert_same_points(tl.eval_item(b, 2.0).unwrap().root(), &end);
        }
    }
}

#[test]
fn a_morph_before_a_change_of_range_does_not_see_it() {
    for replace in [false, true] {
        let (mut sc, axes, [a, b], morph) = morphing(replace);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).rate(linear).boxed();
        let later = Succession::new(vec![Wait(1.0).boxed(), range]);
        sc.play(vec![later.boxed(), morph]);
        let tl = sc.finish();
        let seen = drawn_at(&tl, axes, |x| 1.0 + x.sin(), 1.0);
        assert_same_points(tl.eval_item(a, 1.0 - 1e-5).unwrap().root(), &seen);
        let next = tl.eval_item(if replace { b } else { a }, 1.0).unwrap();
        assert_same_points(next.root(), &seen);
    }
}

// ---- Edits after a change of range in the same play ----

type Edit = fn(Handle<Graph>) -> Box<dyn Animation>;

/// Between `from` and `to` no point of the curve goes far in a millisecond.
#[track_caller]
fn assert_no_jumps(tl: &Timeline, curve: Handle<Graph>, from: f32, to: f32) {
    let at = |t| tl.eval_item(curve, t).unwrap().root().clone();
    let steps = ((to - from) / 1e-3).round() as usize;
    let mut last = at(from);
    for i in 1..=steps {
        let t = from + (to - from) * i as f32 / steps as f32;
        let v = at(t);
        assert_eq!(v.points.len(), last.points.len());
        for (p, q) in last.points.iter().zip(&v.points) {
            assert!((*p - *q).length() < 0.1, "at {t}: {p} jumps to {q}");
        }
        last = v;
    }
}

/// `x²` is seen whole at 1, when an edit starts, and nothing jumps there.
#[track_caller]
fn assert_starts_as_seen(tl: &Timeline, axes: Handle<Axes>, curve: Handle<Graph>) {
    let v = tl.eval_item(curve, 1.0).unwrap();
    let start = tl.eval_item(axes, 1.0).unwrap();
    assert_graph(v.root(), &start, SQUARE, ORIGIN);
    assert_no_jumps(tl, curve, 0.95, 1.3);
}

#[test]
fn an_edit_after_a_change_of_range_starts_from_what_is_seen() {
    let edits: [Edit; 7] = [
        |h| h.anim().rotate(0.3).boxed(),
        |h| h.anim().scale(1.5).boxed(),
        |h| h.anim().put_start_on(ORIGIN).boxed(),
        |h| h.anim().put_end_on(ORIGIN).boxed(),
        |h| {
            let bend = |_: &Graph, a: f32, out: &mut Graph| {
                out.root_mut().stretch(1.0 + a, 1);
            };
            h.anim().op(bend).boxed()
        },
        |h| h.anim().color(RED).shift(UP).scale(0.5).boxed(),
        |h| Indicate::new(h).boxed(),
    ];
    for edit in edits {
        // once the range has changed
        let (mut sc, axes, curve) = plotted(SQUARE);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(Succession::new(vec![range, edit(curve)]));
        assert_starts_as_seen(&sc.finish(), axes, curve);
        // while it changes
        let (mut sc, axes, curve) = plotted(SQUARE);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0);
        let later = Succession::new(vec![Wait(1.0).boxed(), edit(curve)]);
        sc.play((range.duration(2.0).rate(linear), later));
        assert_starts_as_seen(&sc.finish(), axes, curve);
    }
}

/// These divide the curve, so its points are others, but in the same place.
#[test]
fn a_deformation_after_a_change_of_range_starts_from_what_is_seen() {
    let edits: [Edit; 2] = [
        |h| Homotopy::new(h, |p, t| p * (1.0 + t)).boxed(),
        |h| ApplyWave::new(h).boxed(),
    ];
    for edit in edits {
        let (mut sc, axes, curve) = plotted(SQUARE);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(Succession::new(vec![range, edit(curve)]));
        let tl = sc.finish();
        let at = |t| tl.eval_item(curve, t).unwrap().root().clone();
        let start = tl.eval_item(axes, 1.0).unwrap();
        for t in [1.0 - 1e-3, 1.0, 1.0 + 1e-3] {
            let v = at(t);
            let (first, last) = (v.points[0], *v.points.last().unwrap());
            assert!((first - start.c2p(-4.0, 16.0)).length() < 0.05, "{t}");
            assert!((last - start.c2p(4.0, 16.0)).length() < 0.05, "{t}");
            for p in anchors(&v) {
                let x = start.coord_map().p2c(p).unwrap().x;
                assert!((p - start.c2p(x, SQUARE(x))).length() < 0.05, "{t}: {p}");
            }
        }
    }
}

#[test]
fn a_highlight_or_growth_after_a_change_of_range_ends_in_the_curve() {
    let edits: [Edit; 4] = [
        |h| Indicate::new(h).boxed(),
        |h| GrowFromCenter::new(h).boxed(),
        |h| GrowFromEdge::new(h, DOWN).boxed(),
        |h| ApplyWave::new(h).duration(1.0).boxed(),
    ];
    for edit in edits {
        let (mut sc, axes, curve) = plotted(SQUARE);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(Succession::new(vec![range, edit(curve)]));
        sc.play(axes.anim().x_range(-1.0..=1.0, 1.0));
        // it is still the curve of its function
        assert_graph(sc.get(curve).root(), sc.get(axes), SQUARE, ORIGIN);
        let tl = sc.finish();
        let end = tl.eval_item(curve, 2.0).unwrap();
        assert_graph(
            end.root(),
            &tl.eval_item(axes, 2.0).unwrap(),
            SQUARE,
            ORIGIN,
        );
        assert_no_jumps(&tl, curve, 1.5, 2.05);
    }
}

#[test]
fn a_color_or_a_shift_does_not_stop_the_sampling() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    let range = axes.anim().x_range(-4.0..=4.0, 1.0).duration(3.0);
    let edits = vec![
        Wait(1.0).boxed(),
        curve.anim().color(RED).stroke_width(6.0).boxed(),
        curve.anim().shift(UP).rate(linear).boxed(),
    ];
    sc.play((range, Succession::new(edits)));
    let tl = sc.finish();
    for i in 0..=30 {
        let t = i as f32 / 10.0;
        let (v, now) = (tl.eval_item(curve, t), tl.eval_item(axes, t).unwrap());
        let up = UP * (t - 2.0).max(0.0);
        assert_graph(v.unwrap().root(), &now, SQUARE, up);
    }
}

/// Moved along itself, `y = x` is also the same line in other ranges.
#[test]
fn a_line_that_is_edited_after_the_ranges_slide_along_it() {
    let line: F = |x| x;
    for n in [2, 200] {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = sc.add(axes.plot(line).samples(n).smoothing(false));
        let slide = axes.anim().x_range(0.0..=4.0, 1.0).y_range(2.0..=6.0, 1.0);
        let turn = h.anim().rotate(0.3).rate(linear);
        sc.play(Succession::new(vec![slide.boxed(), turn.boxed()]));
        let tl = sc.finish();
        let now = tl.eval_item(axes, 1.0).unwrap();
        let v = tl.eval_item(h, 1.001).unwrap();
        assert!((v.root().points[0] - now.c2p(0.0, 0.0)).length() < 0.01);
        let end = *v.root().points.last().unwrap();
        assert!((end - now.c2p(4.0, 4.0)).length() < 0.01);
    }
}

/// The two ends of the curve at `t`.
fn ends_at(tl: &Timeline, curve: Handle<Graph>, t: f32) -> [Vec3; 2] {
    let v = tl.eval_item(curve, t).unwrap();
    [v.root().points[0], *v.root().points.last().unwrap()]
}

/// An edit after the range has doubled goes through the old drawing, or ends in
/// it. That is a coincidence: it is not drawn again.
#[test]
fn an_edit_that_meets_the_old_drawing_goes_on() {
    let fs: [F; 4] = [|x| x, |_| 1.0, |_| 0.0, |x| x / 2.0 + 1.0];
    for f in fs {
        for both in [false, true] {
            for grow in [false, true] {
                let mut sc = scene();
                let axes = sc.add(Axes::new());
                let curve = sc.add(axes.plot(f));
                let mut range = axes.anim().x_range(-12.0..=12.0, 1.0);
                if both {
                    range = range.y_range(-6.0..=6.0, 1.0);
                }
                let edit = if grow {
                    GrowFromCenter::new(curve).rate(linear).boxed()
                } else {
                    curve.anim().scale(0.5).rate(linear).boxed()
                };
                sc.play(Succession::new(vec![range.boxed(), edit]));
                sc.wait(0.5);
                let tl = sc.finish();
                let seen = drawn_at(&tl, axes, f, 1.0);
                let whole = [seen.points[0], *seen.points.last().unwrap()];
                let middle = (whole[0] + whole[1]) / 2.0;
                for i in 1..=100 {
                    let a = i as f32 / 100.0;
                    let k = if grow { a } else { 1.0 - a / 2.0 };
                    for (p, q) in ends_at(&tl, curve, 1.0 + a).into_iter().zip(whole) {
                        assert_close(p, middle + (q - middle) * k);
                    }
                }
                let last = ends_at(&tl, curve, 2.4);
                let k = if grow { 1.0 } else { 0.5 };
                assert_close(last[1], middle + (whole[1] - middle) * k);
            }
        }
    }
}

/// `Indicate` and `GrowFromCenter` leave the curve as it was, so it goes on
/// being sampled.
#[test]
fn a_line_is_still_sampled_after_a_highlight() {
    let edits: [Edit; 4] = [
        |h| Indicate::new(h).boxed(),
        |h| GrowFromCenter::new(h).boxed(),
        |h| GrowFromEdge::new(h, DOWN).boxed(),
        |h| ApplyWave::new(h).duration(1.0).boxed(),
    ];
    for edit in edits {
        let (mut sc, axes, curve) = plotted(|x| x);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        sc.play(Succession::new(vec![range, edit(curve)]));
        sc.play(axes.anim().x_range(-1.0..=1.0, 1.0));
        assert_graph(sc.get(curve).root(), sc.get(axes), |x| x, ORIGIN);
    }
}

#[test]
fn an_edit_made_out_of_the_range_does_not_lose_the_curve() {
    let root: F = |x| x.sqrt();
    let edit = |curve: Handle<Graph>| curve.anim().rotate(0.3).boxed();
    let start = || {
        let mut sc = scene();
        let axes = sc.add(axes_item().x_range(-1.0..=3.0, 1.0));
        let curve = sc.add(axes.plot(root));
        (sc, axes, curve)
    };
    let (mut sc, axes, curve) = start();
    sc.play(Succession::new(vec![
        axes.anim().x_range(-4.0..=-1.0, 1.0).boxed(),
        edit(curve),
        axes.anim().x_range(-1.0..=3.0, 1.0).boxed(),
    ]));
    let (mut still, _, other) = start();
    still.play(edit(other));
    assert_same_points(sc.get(curve).root(), still.get(other).root());
}

/// An item of the user made from a graph.
#[derive(Clone)]
struct Named(Graph);

impl Item for Named {
    fn render(&self, out: &mut RenderList) {
        self.0.render(out);
    }
}

impl Visual for Named {
    fn root(&self) -> &VItem {
        self.0.root()
    }
    fn root_mut(&mut self) -> &mut VItem {
        self.0.root_mut()
    }
    fn follow(&mut self, change: &CoordChange) {
        self.0.follow(change);
    }
}

#[test]
fn a_line_inside_another_item_is_edited_from_what_is_seen() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let line = sc.get(axes).plot(|x| x).smoothing(false);
    let h = sc.add(Named(line.into()).attach(axes));
    let slide = axes.anim().x_range(0.0..=4.0, 1.0).y_range(2.0..=6.0, 1.0);
    let turn = h.anim().rotate(0.3).rate(linear);
    sc.play(Succession::new(vec![slide.boxed(), turn.boxed()]));
    let tl = sc.finish();
    let now = tl.eval_item(axes, 1.0).unwrap();
    let v = tl.eval_item(h, 1.001).unwrap();
    assert!((v.root().points[0] - now.c2p(0.0, 0.0)).length() < 0.01);
    let end = *v.root().points.last().unwrap();
    assert!((end - now.c2p(4.0, 4.0)).length() < 0.01);
}

/// An item of the user with a graph as a child, which follows as a graph.
#[derive(Clone)]
struct Framed {
    root: VItem,
    graph: Graph,
}

impl Item for Framed {
    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }
}

impl Visual for Framed {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
    fn follow(&mut self, change: &CoordChange) {
        let mut graph = self.graph.clone();
        *graph.root_mut() = self.root.children[0].clone();
        graph.follow(change);
        self.root.children[0] = graph.root().clone();
    }
}

#[test]
fn a_line_that_is_a_child_of_another_item_is_edited_from_what_is_seen() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let graph: Graph = sc.get(axes).plot(|x| x).smoothing(false).into();
    let root = VItem::group(vec![graph.root().clone()]);
    let h = sc.add(Framed { root, graph }.attach(axes));
    let slide = axes.anim().x_range(0.0..=4.0, 1.0).y_range(2.0..=6.0, 1.0);
    let turn = h.anim().rotate(0.3).rate(linear);
    sc.play(Succession::new(vec![slide.boxed(), turn.boxed()]));
    let tl = sc.finish();
    let now = tl.eval_item(axes, 1.0).unwrap();
    let v = tl.eval_item(h, 1.001).unwrap();
    let points = &v.root().children[0].points;
    assert!((points[0] - now.c2p(0.0, 0.0)).length() < 0.01);
    assert!((*points.last().unwrap() - now.c2p(4.0, 4.0)).length() < 0.01);
}

/// Growing and coming back stops the sampling only after a change of range in
/// the same `play`.
#[test]
fn an_edit_that_undoes_itself() {
    for together in [false, true] {
        let (mut sc, axes, curve) = plotted(SQUARE);
        let range = axes.anim().x_range(-4.0..=4.0, 1.0).boxed();
        let edit = curve.anim().scale(1.5).rate(there_and_back).boxed();
        if together {
            sc.play(Succession::new(vec![range, edit]));
        } else {
            sc.play(range);
            sc.play(edit);
        }
        sc.play(axes.anim().x_range(-6.0..=6.0, 1.0));
        let x = if together { 4.0 } else { 6.0 };
        let end = *sc.get(curve).root().points.last().unwrap();
        assert_close(end, sc.get(axes).c2p(x, x * x));
    }
}

/// The first half of a line is not the line half drawn if it is what something
/// has turned into.
#[test]
fn a_line_that_becomes_its_beginning_only_stretches() {
    for together in [false, true] {
        for graph in [false, true] {
            let mut sc = scene();
            let axes = sc.add(axes_item());
            let line = |x| (x, x);
            let a = sc.add(axes.plot(|x| x).samples(2).smoothing(false));
            let morph = if graph {
                let b = axes.parametric(line, -2.0..=0.0);
                let b = sc.add_hidden(b.samples(2).smoothing(false));
                Transform::new(a, b).boxed()
            } else {
                let now = sc.get(axes);
                let half = Line::new(now.c2p(-2.0, -2.0), now.c2p(0.0, 0.0));
                let b = sc.add_hidden(half.attach(axes));
                Transform::new(a, b).boxed()
            };
            let range = axes.anim().x_range(-4.0..=4.0, 1.0);
            if together {
                sc.play((range, morph));
            } else {
                sc.play(morph);
                sc.play(range);
            }
            sc.wait(0.5);
            let end = sc.time();
            let tl = sc.finish();
            for i in 0..=50 {
                let t = end * i as f32 / 50.0;
                let now = tl.eval_item(axes, t).unwrap();
                let [start, end] = ends_at(&tl, a, t).map(|p| now.p2c(p).unwrap());
                assert!(
                    (start.0 + 2.0).abs() < 1e-3,
                    "{together}, {graph}, {t}: {start:?}"
                );
                let done = !together && t >= 1.0 || t > 1.0;
                assert!(!done || end.0.abs() < 1e-3, "{end:?}");
            }
        }
    }
}

// ---- Poles and domains ----

/// No subpath of `v` crosses `x`.
#[track_caller]
fn assert_broken_at(v: &VItem, axes: &Axes, x: f32) {
    for r in v.subpath_ranges() {
        let xs = v.points[r].iter().map(|p| axes.p2c(*p).unwrap().0);
        let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
        assert!(lo > x - 1e-4 || hi < x + 1e-4, "{lo}..{hi} crosses {x}");
    }
}

#[test]
fn poles_break_the_curve() {
    let mut sc = scene();
    let axes = sc.add(axes_item().x_range(0.5..=2.0, 0.5));
    let curve = sc.add(axes.plot(|x| 1.0 / x).discontinuities([0.0]));
    assert_eq!(sc.get(curve).root().subpath_ranges().len(), 1);
    sc.play(axes.anim().x_range(-3.0..=2.0, 1.0));
    sc.play(axes.anim().x_range(-5.0..=7.0, 1.0));
    assert_eq!(sc.get(curve).root().subpath_ranges().len(), 2);
    let tl = sc.finish();
    for (v, axes) in frames(&tl, axes, curve, 60) {
        assert!(all_finite(&v));
        assert_broken_at(&v, &axes, 0.0);
        assert_on(&v, &axes, |x| 1.0 / x, ORIGIN);
    }
}

#[test]
fn no_streaks_next_to_a_pole() {
    // the first samples after the pole go from 10000 to 50 to 25
    let axes = axes_item();
    let v: VItem = axes.plot(|x| 1.0 / x).discontinuities([0.0]).into();
    let zero = axes.c2p(0.0, 0.0).y;
    let right = v.subpath_ranges()[1].clone();
    for c in v.points[right].chunks_exact(4) {
        for i in 0..=10 {
            let p = curve::bezier(c, i as f32 / 10.0);
            assert!(p.y > zero, "{p} is below the axis");
        }
    }
}

/// Along each subpath of `v`, the samples never go down.
#[track_caller]
fn assert_rises(v: &VItem, axes: &Axes, subpaths: usize) {
    assert_eq!(v.subpath_ranges().len(), subpaths);
    for r in v.subpath_ranges() {
        let samples = v.points[r].iter().step_by(4);
        let ys: Vec<f32> = samples.map(|p| axes.p2c(*p).unwrap().1).collect();
        for y in ys.windows(2) {
            assert!(y[1] >= y[0] - 1e-3 * (1.0 + y[0].abs()), "{y:?}");
        }
    }
}

#[test]
fn discontinuities_at_the_ends_of_the_range() {
    // `tan` changes its sign just at the end, and `floor` goes up a step
    let (left, right) = (-PI / 2.0, PI / 2.0);
    let mut axes = axes_item().x_range(left..=right, 1.0);
    let v: VItem = axes.plot(f32::tan).discontinuities([left, right]).into();
    assert_rises(&v, &axes, 1);
    axes = axes_item().x_range(-3.0..=3.0, 1.0);
    let steps = (-3..=3).map(|i| i as f32);
    let v: VItem = axes.plot(f32::floor).discontinuities(steps).into();
    assert_eq!(v.subpath_ranges().len(), 6);
    for r in v.subpath_ranges() {
        let y = v.points[r.start].y;
        assert!(v.points[r].iter().all(|p| (p.y - y).abs() < 1e-4));
    }
}

#[test]
fn a_change_of_range_that_ends_at_a_discontinuity() {
    let (left, right) = (-PI / 2.0, PI / 2.0);
    for start in [1.0, 2.0] {
        let mut sc = scene();
        let axes = sc.add(axes_item().x_range(-start..=start, 1.0));
        let curve = sc.add(axes.plot(f32::tan).discontinuities([left, right]));
        sc.play(axes.anim().x_range(left..=right, 1.0));
        let tl = sc.finish();
        let end = tl.eval_item(curve, 1.0).unwrap();
        assert_rises(end.root(), &tl.eval_item(axes, 1.0).unwrap(), 1);
        for (v, axes) in frames(&tl, axes, curve, 40) {
            assert!(all_finite(&v));
            for x in [left, right] {
                assert_broken_at(&v, &axes, x);
            }
        }
    }
}

#[test]
fn the_domain_of_the_function_is_followed_to_its_edge() {
    let fs: [F; 2] = [|x| x.ln(), |x| x.sqrt()];
    for (i, f) in fs.into_iter().enumerate() {
        let mut sc = scene();
        let axes = sc.add(axes_item().x_range(-1.0..=3.0, 1.0));
        let curve = sc.add(axes.plot(f));
        sc.play(axes.anim().x_range(-4.0..=7.0, 1.0));
        let tl = sc.finish();
        for (v, axes) in frames(&tl, axes, curve, 30) {
            assert!(all_finite(&v));
            assert_eq!(v.subpath_ranges().len(), 1);
            let (x, y) = axes.p2c(v.points[0]).unwrap();
            assert!((-1e-5..1e-3).contains(&x), "{x}");
            assert!(i == 0 || y < 0.02, "{y}");
        }
    }
}

#[test]
fn a_shift_made_out_of_the_range_is_kept() {
    let mut sc = scene();
    let axes = sc.add(axes_item().x_range(-3.0..=-1.0, 1.0));
    let curve = sc.add(axes.plot(|x| x.sqrt()));
    sc.play(curve.anim().shift(UP));
    sc.play(axes.anim().x_range(-3.0..=4.0, 1.0));
    let end = *sc.get(curve).root().points.last().unwrap();
    assert_close(end, sc.get(axes).c2p(4.0, 2.0) + UP);
}

/// The tail of `ln` goes down for ever. Where it is cut must not depend on
/// where the samples are, or it would move from frame to frame.
#[test]
fn the_tail_of_a_logarithm_stays() {
    // next to 0 and where `f32` has fewer numbers
    let fs: [(F, f32); 4] = [
        (|x| x.atanh(), -1.0),
        (|x| x.ln(), 0.0),
        (|x| (x - 1.0).ln(), 1.0),
        (|x| (x - 50.0).ln(), 50.0),
    ];
    for (f, edge) in fs {
        let mut sc = scene();
        let axes = sc.add(axes_item().x_range(edge - 1.0..=edge + 3.0, 1.0));
        let curve = sc.add(axes.plot(f));
        sc.play(axes.anim().x_range(edge - 2.0..=edge + 7.0, 1.0));
        let tl = sc.finish();
        let first = |(v, axes): (VItem, Axes)| axes.p2c(v.points[0]).unwrap().1;
        let ys = frames(&tl, axes, curve, 60).into_iter().map(first);
        let ys: Vec<f32> = ys.collect();
        let jumps = ys.windows(2).map(|w| (w[1] - w[0]).abs());
        let jump = jumps.fold(0.0, f32::max);
        assert!(jump < 0.05, "{edge}: {jump}: {ys:?}");
        assert!(ys.iter().all(|y| *y < -6.0));
    }
}

/// Its center is where it is scaled from, so the tail cannot go very far.
#[test]
fn a_logarithm_is_not_very_tall() {
    let v: VItem = Axes::new().plot(|x| x.ln()).into();
    assert!((10.0..15.0).contains(&v.height()), "{}", v.height());
}

/// The first point is a hundred-thousandth to the right of 0, on any range that
/// is not very narrow: out of the frame, and not too far.
#[test]
fn a_logarithm_ends_near_the_frame_on_any_scale() {
    let first = |v: &VItem, axes: &Axes| axes.p2c(v.points[0]).unwrap().1;
    let near = |y: f32, want: f32| (y / want - 1.0).abs() < 0.01;
    // ln(1e-5), log2(1e-5) and 1 / 1e-5
    let ends: [(F, f32); 3] = [
        (|x| x.ln(), -11.513),
        (|x| x.log2(), -16.61),
        (|x| 1.0 / x, 1e5),
    ];
    for (f, want) in ends {
        for width in [12.0, 1e4, 1e6, 1e7, 1e9] {
            let axes = Axes::new().x_range(0.0..=width, width / 5.0);
            let v: VItem = axes.plot(f).into();
            let y = first(&v, &axes);
            assert!(near(y, want), "{width}: {y} is not {want}");
        }
        let mut sc = scene();
        let axes = sc.add(Axes::new().x_range(0.0..=1e5, 2e4));
        let curve = sc.add(axes.plot(f));
        sc.play(axes.anim().x_range(0.0..=1e7, 2e6));
        let tl = sc.finish();
        for (v, axes) in frames(&tl, axes, curve, 60) {
            let y = first(&v, &axes);
            assert!(near(y, want), "{y} is not {want}");
        }
    }
    // The width of x and the size of y have nothing to do with each other.
    let v: VItem = Axes::new().plot(|x| 1e-5 * x.ln()).into();
    let y = first(&v, &Axes::new());
    assert!(near(y, -11.513e-5), "{y}");
}

#[test]
fn a_pole_at_the_edge_of_the_range_goes_far_and_moves_smoothly() {
    let mut sc = scene();
    let axes = sc.add(axes_item().x_range(0.0..=1.0, 1.0));
    let curve = sc.add(axes.plot(|x| 1.0 / x));
    sc.play(axes.anim().x_range(0.0..=4.0, 1.0));
    let tl = sc.finish();
    let ys = frames(&tl, axes, curve, 60).into_iter();
    let ys: Vec<f32> = ys
        .map(|(v, axes)| axes.p2c(v.points[0]).unwrap().1)
        .collect();
    assert!(ys.iter().all(|y| *y > 1e5), "{ys:?}");
    assert!(
        ys.windows(2)
            .all(|w| w[1] / w[0] > 0.8 && w[1] <= w[0] * 1.01),
        "{ys:?}"
    );
}

#[test]
fn a_curve_starts_exactly_at_the_edge_of_its_domain() {
    let axes = axes_item();
    let v: VItem = axes.plot(|x| x.sqrt()).into();
    assert!((v.points[0] - axes.c2p(0.0, 0.0)).length() < 1e-6);
    let steep: [F; 3] = [|x| x.powf(0.25), |x| x.powf(0.2), |x| 1e-5 * x.powf(0.2)];
    for f in steep {
        let v: VItem = Axes::new().plot(f).into();
        assert!((v.points[0] - ORIGIN).length() < 1e-6, "{}", v.points[0]);
    }
    for f in [steep[0], steep[1], |x| x.sqrt()] {
        let axes = Axes::new().x_range(0.0..=1e7, 1e6).y_range(0.0..=1e3, 1e2);
        let v: VItem = axes.plot(f).into();
        assert!((v.points[0] - axes.c2p(0.0, 0.0)).length() < 1e-6);
    }
    let v: VItem = axes.plot(|x| (1.0 - x).sqrt()).into();
    assert!((*v.points.last().unwrap() - axes.c2p(1.0, 0.0)).length() < 1e-3);
}

#[test]
fn a_curve_that_was_out_of_the_range_appears() {
    let mut sc = scene();
    let axes = sc.add(axes_item().x_range(-3.0..=-1.0, 1.0));
    let curve = sc.add(axes.plot(|x| x.sqrt()));
    assert!(sc.get(curve).root().points.is_empty());
    sc.play(axes.anim().x_range(-3.0..=4.0, 1.0));
    let end = *sc.get(curve).root().points.last().unwrap();
    assert_close(end, sc.get(axes).c2p(4.0, 2.0));
}

#[test]
fn huge_values_stay_finite() {
    let fs: [F; 4] = [
        |x| x.signum() * f32::MAX,
        |x| 1.0 / x,
        |x| (x * 80.0).exp(),
        |_| f32::NAN,
    ];
    for f in fs {
        let (mut sc, axes, curve) = plotted(f);
        sc.play(axes.anim().x_range(-4.0..=4.0, 1.0).scale(3.0));
        let tl = sc.finish();
        for (v, _) in frames(&tl, axes, curve, 10) {
            assert!(all_finite(&v));
            assert!(v.height().is_finite() && v.center().is_finite());
        }
    }
}

// ---- Overshoot, collapsed axes ----

#[test]
fn overshoot_and_collapsed_axes() {
    let (mut sc, axes, curve) = plotted(SQUARE);
    let range = axes.anim().x_range(-0.1..=0.1, 0.1);
    sc.play(range.rate(ease_in_out_back));
    sc.play(GrowFromCenter::new(axes));
    sc.play(axes.anim().x_range(-3.0..=3.0, 1.0).scale(0.0));
    let tl = sc.finish();
    for (v, _) in frames(&tl, axes, curve, 60) {
        assert!(all_finite(&v));
    }
    let shrunk = tl.eval_item(curve, 3.0).unwrap();
    assert!(shrunk.root().width() < 1e-3);
    let whole = (tl.eval_item(curve, 2.0), tl.eval_item(axes, 2.0));
    assert_graph(whole.0.unwrap().root(), &whole.1.unwrap(), SQUARE, ORIGIN);
}

// ---- Loose curves ----

#[test]
fn loose_curves() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let loose = sc.get(axes).plot(SQUARE);
    let loose = sc.add(loose);
    let redrawn = sc.add(VItem::empty());
    sc.always_redraw(redrawn, move |cx| cx.get(axes).plot(SQUARE));
    let before = sc.get(loose).root().clone();
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    assert_eq!(sc.get(loose).root(), &before);
    assert_graph(sc.get(redrawn), sc.get(axes), SQUARE, ORIGIN);
    let tl = sc.finish();
    let now = tl.eval_item(axes, 0.5).unwrap();
    assert_graph(&tl.eval_item(redrawn, 0.5).unwrap(), &now, SQUARE, ORIGIN);
}

#[test]
fn graphs_can_be_interpolated() {
    let axes = axes_item();
    let a: Graph = axes.plot(|_| 0.0).into();
    let b: Graph = axes.plot(|_| 2.0).into();
    let mid = a.interpolate(&b, 0.5);
    assert_graph(mid.root(), &axes, |_| 1.0, ORIGIN);
}

// ---- Panics ----

#[test]
#[should_panic(expected = "fernim: ")]
fn reversed_x_range() {
    let _ = axes_item().plot(SQUARE).domain(1.0..=0.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn infinite_x_range() {
    let _ = axes_item().plot(SQUARE).domain(0.0..=f32::INFINITY);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn empty_parameter_range() {
    let _ = axes_item().parametric(|t| (t, t), 1.0..=1.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn one_sample() {
    let _ = axes_item().plot(SQUARE).samples(1);
}
