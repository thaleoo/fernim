//! `NumberLine`: where its coordinates are, its ticks and numbers, and range changes.

use fernim_core::prelude::*;
use std::sync::{Arc, Mutex};

const LINE: usize = 0;
const TICKS: usize = 1;
const NUMBERS: usize = 2;
const TIP: usize = 3;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn line(min: f32, max: f32, step: f32) -> NumberLine {
    NumberLine::new().range(min..=max, step).length(5.0)
}

/// Shapes as numbers: the width tells the value apart.
fn shape(v: f64, _decimals: usize) -> VItem {
    let mut s = VItem::from(Rectangle::new(0.1 + 0.001 * v.abs() as f32, 0.1));
    s.root_mut().fill(WHITE, 1.0).stroke(WHITE, 0.0);
    s
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

/// Value and opacity of every tick.
fn ticks(l: &NumberLine) -> Vec<(f32, f32)> {
    let ticks = &l.root().children[TICKS].children;
    ticks
        .iter()
        .map(|t| (l.p2n(t.center()).unwrap(), t.stroke.paint.color().3))
        .collect()
}

#[track_caller]
fn assert_ticks(l: &NumberLine, expected: &[(f32, f32)]) {
    let got = ticks(l);
    let same =
        |(a, b): (&(f32, f32), &(f32, f32))| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
    assert!(
        got.len() == expected.len() && got.iter().zip(expected).all(same),
        "got {got:?}\nexpected {expected:?}"
    );
}

#[track_caller]
fn assert_trees_close(a: &VItem, b: &VItem) {
    let near = |x: f32, y: f32| (x - y).abs() < 1e-4;
    let colors = |x: Color, y: Color| {
        let (x, y) = (x.to_array(), y.to_array());
        x.iter().zip(&y).all(|(x, y)| near(*x, *y))
    };
    assert_eq!(a.points.len(), b.points.len());
    assert_eq!(a.children.len(), b.children.len());
    assert_eq!(a.marks.len(), b.marks.len());
    for (p, q) in a.points.iter().zip(&b.points) {
        assert_close(*p, *q);
    }
    for (p, q) in a.marks.iter().zip(&b.marks) {
        assert_close(*p, *q);
    }
    assert!(
        colors(a.stroke.paint.color(), b.stroke.paint.color()),
        "{a:?}\n{b:?}"
    );
    assert!(
        colors(a.fill.paint.color(), b.fill.paint.color()),
        "{a:?}\n{b:?}"
    );
    assert!(near(a.stroke.width, b.stroke.width));
    assert!(near(a.fill.opacity, b.fill.opacity));
    for (x, y) in a.children.iter().zip(&b.children) {
        assert_trees_close(x, y);
    }
}

fn all_finite(v: &VItem) -> bool {
    v.family()
        .iter()
        .all(|i| i.points.iter().chain(&i.marks).all(|p| p.is_finite()))
}

// ---- Coordinates ----

#[test]
fn n2p_follows_the_line() {
    let mut l = line(0.0, 10.0, 1.0);
    assert_close(l.n2p(0.0), LEFT * 2.5);
    assert_close(l.n2p(10.0), RIGHT * 2.5);
    l.root_mut().rotate_about(PI / 2.0, ORIGIN);
    assert_close(l.n2p(10.0), UP * 2.5);
    l.root_mut().scale_about(2.0, ORIGIN);
    assert_close(l.n2p(0.0), DOWN * 5.0);
    l.root_mut().shift(RIGHT);
    assert_close(l.n2p(10.0), RIGHT + UP * 5.0);
    assert_close(l.n2p(5.0), RIGHT);
    assert!((l.p2n(l.n2p(3.7)).unwrap() - 3.7).abs() < 1e-4);
}

#[test]
fn a_point_off_the_line_projects_onto_it() {
    let l = line(0.0, 10.0, 1.0);
    assert!((l.p2n(UP * 3.0 + RIGHT * 0.5).unwrap() - 6.0).abs() < 1e-4);
}

#[test]
fn p2n_is_the_nearest_point_of_a_stretched_line() {
    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut().rotate_about(PI / 4.0, ORIGIN).stretch(2.0, 0);
    let (a, b) = (l.n2p(0.0), l.n2p(10.0));
    let across = Vec3::new(a.y - b.y, b.x - a.x, 0.0);
    assert!((l.p2n(l.n2p(3.0) + across * 0.4).unwrap() - 3.0).abs() < 1e-4);

    // flat, but still a line
    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut().stretch(0.0, 1);
    assert!((l.p2n(RIGHT + UP).unwrap() - 7.0).abs() < 1e-4);
}

#[test]
fn n2p_works_while_drawn() {
    let mut sc = scene();
    let a = sc.add_hidden(line(0.0, 10.0, 1.0).tip());
    let b = sc.add_hidden(line(0.0, 10.0, 1.0));
    let dots = [a, b].map(|l| {
        let dot = sc.add(Dot::new(ORIGIN));
        sc.always(dot, move |dot, cx| {
            let end = cx.get(l).n2p(10.0);
            dot.move_to(end);
        });
        dot
    });
    sc.play((Create::new(a), Write::new(b)));
    let tl = sc.finish();
    for t in [0.0, 0.3, 0.5, 0.8, 1.0] {
        for dot in dots {
            assert_close(tl.eval_item(dot, t).unwrap().center(), RIGHT * 2.5);
        }
    }
}

#[test]
fn coord_map_has_the_range_and_the_plane() {
    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut().scale_about(2.0, ORIGIN);
    let m = l.coord_map();
    assert_eq!(m.x_range(), (0.0, 10.0));
    assert_close(m.c2p(Vec3::new(10.0, 1.0, 0.0)), Vec3::new(5.0, 2.0, 0.0));
    // the third axis is the normal, scaled by the mean of 1 and 2
    assert_close(m.c2p(Vec3::new(5.0, 0.0, 2.0)), OUT * 3.0);
    let c = Vec3::new(1.0, -2.0, 3.0);
    assert_close(m.p2c(m.c2p(c)).unwrap(), c);
}

#[test]
fn a_collapsed_line_has_no_coordinates() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.set(l, |l| {
        l.root_mut().shift(RIGHT * 3.3 + UP);
    });
    sc.play(l.anim().scale(0.0));
    let place = sc.get(l).root().center();
    assert_close(sc.get(l).n2p(7.0), place);
    assert_close(sc.get(l).n2p(-1e30), place);
    assert_eq!(sc.get(l).p2n(ORIGIN), None);
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    assert!(all_finite(sc.get(l).root()));

    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut().marks[1].x = f32::NAN;
    assert!(l.n2p(3.0).is_finite());
    assert_eq!(l.p2n(ORIGIN), None);
    l.set_range(0.0..=1.0, 0.5);
    assert!(l.n2p(3.0).is_finite());
    assert!(l.root().children[TICKS].children.iter().all(all_finite));
}

#[test]
fn coordinates_far_from_the_range_are_finite() {
    let l = line(0.0, 1e-30, 1e-31);
    assert!(l.n2p(1e30).is_finite());
}

// ---- Ticks and numbers ----

#[test]
fn ticks_are_exact() {
    let l = line(-1.0, 2.5, 0.4);
    let expected = [-0.8, -0.4, 0.0, 0.4, 0.8, 1.2, 1.6, 2.0, 2.4].map(|v| (v, 1.0));
    assert_ticks(&l, &expected);

    let l = line(0.0, 1000.0, 0.1);
    let t = &l.root().children[TICKS].children;
    assert_eq!(t.len(), 10_001);
    assert_eq!(t[10_000].center(), RIGHT * 2.5);

    assert_ticks(&line(3.0, 7.0, 2.0), &[(4.0, 1.0), (6.0, 1.0)]);
    assert_ticks(&line(-7.0, -3.0, 2.0), &[(-6.0, 1.0), (-4.0, 1.0)]);
    // no multiple of the step in range
    assert_ticks(&line(1.0, 2.0, 5.0), &[]);
}

#[test]
fn a_step_computed_in_f32_still_reaches_the_end() {
    assert_eq!(ticks(&line(0.0, 100.0, 1.0 / 3.0)).len(), 301);
    assert_eq!(ticks(&line(-TAU, TAU, PI / 2.0)).len(), 9);
    assert_eq!(ticks(&line(0.0, 300.0, 0.1 + 0.2)).len(), 1001);
}

/// The arguments the numbers of `l` are asked with.
fn calls(l: NumberLine) -> Vec<(f64, usize)> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let l = l.numbers_with(move |v, d| {
        s.lock().unwrap().push((v, d));
        shape(v, d)
    });
    let drawn = l.root().children[NUMBERS].children.len();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(drawn, seen.len());
    seen
}

#[test]
fn numbers_get_value_and_decimals() {
    let got = calls(line(0.0, 1.0, 0.5));
    assert_eq!(got, [(0.0, 1), (0.5, 1), (1.0, 1)]);
    let got = calls(line(0.0, 0.5, 0.25));
    assert_eq!(got, [(0.0, 2), (0.25, 2), (0.5, 2)]);
    let got = calls(line(100.0, 200.0, 100.0));
    assert_eq!(got, [(100.0, 0), (200.0, 0)]);
    // exact decimals, not 0.30000000000000004, and no negative zero
    let got = calls(line(-0.1, 0.3, 0.1));
    assert_eq!(got, [(-0.1, 1), (0.0, 1), (0.1, 1), (0.2, 1), (0.3, 1)]);
    assert!(got[1].0.is_sign_positive());
    let got = calls(line(0.0, 0.3, 0.1).exclude([0.0, 0.2]));
    assert_eq!(got, [(0.1, 1), (0.3, 1)]);
}

#[test]
fn exclude_finds_numbers_far_from_zero() {
    let count = |min, max, step, out: f32| {
        let l = line(min, max, step).numbers_with(shape).exclude([out]);
        l.root().children[NUMBERS].children.len()
    };
    assert_eq!(count(1000.0, 1001.0, 0.001, 1000.123), 1000);
    assert_eq!(count(99_999.0, 100_000.0, 0.1, 99_999.9), 10);
}

#[test]
fn excluding_zero_keeps_the_small_numbers_in_a_zoom() {
    let a = line(0.0, 10.0, 1.0).numbers_with(shape).exclude([0.0]);
    let b = a.clone().range(0.0..=1e7, 1e6);
    let shown = number_opacities(&a.interpolate(&b, 1e-8));
    assert_eq!(shown.len(), 10);
    assert!((shown[0].0 - 1.0).abs() < 1e-3 && shown[0].1 > 0.99);
    // nor is the tick at 1 taken for a multiple of 1e6
    let mid = a.interpolate(&b, 1.5e-6);
    assert!(opacity_at(&mid, 1.0) < 1.0);
}

#[test]
fn only_values_of_the_ranges_are_asked_for() {
    // a function may have nothing to draw past the ends
    let f = |v: f64, _: usize| {
        assert!((0.0..=11.5).contains(&v), "{v} is in neither range");
        shape(v, 0)
    };
    let a = line(0.5, 6.5, 1.0).numbers_with(f);
    let b = a.clone().range(0.0..=11.5, 2.0);
    for i in 0..=100 {
        for (a, b) in [(&a, &b), (&b, &a)] {
            let l = a.interpolate(b, i as f32 / 100.0);
            assert!(!l.root().children[NUMBERS].children.is_empty());
        }
    }
}

#[test]
fn excluding_a_number_keeps_its_tick() {
    let l = line(0.0, 2.0, 1.0).numbers_with(shape).exclude([1.0]);
    assert_eq!(l.root().children[NUMBERS].children.len(), 2);
    assert_eq!(l.root().children[TICKS].children.len(), 3);
}

#[test]
fn numbers_go_below_and_turn_with_the_line() {
    let mut l = line(0.0, 10.0, 5.0).tick_size(0.2).numbers_with(shape);
    let n = &l.root().children[NUMBERS].children[2];
    assert!((n.center().x - 2.5).abs() < 1e-4);
    assert!(n.top().y < -0.2);
    l.root_mut().rotate_about(PI / 2.0, ORIGIN);
    l.set_range(0.0..=20.0, 5.0);
    let n = &l.root().children[NUMBERS].children[4];
    assert!((n.center().y - 2.5).abs() < 1e-4);
    assert!(n.left().x > 0.2);
}

#[test]
fn the_label_is_at_the_end() {
    let label = |l: &NumberLine| l.root().children[4].clone();
    let block = || Rectangle::new(0.4, 1.0);
    // without numbers it is centered on the line
    let l = NumberLine::new().label_with(block());
    assert_close(label(&l).center(), RIGHT * (6.0 + 0.15 + 0.2));
    let l = l.tip();
    assert_close(label(&l).center(), RIGHT * (6.25 + 0.15 + 0.2));

    // with them it does not reach down to where they start
    let numbered = l.numbers_with(shape).tick_size(0.2);
    assert!((label(&numbered).bottom().y + 0.3).abs() < 1e-4);
    // the order of the setters does not matter
    let other = NumberLine::new()
        .tick_size(0.2)
        .numbers_with(shape)
        .tip()
        .label_with(block());
    assert_eq!(numbered.root(), other.root());

    let mut moved = numbered.clone();
    moved.root_mut().rotate_about(PI / 2.0, ORIGIN);
    moved.set_range(0.0..=1000.0, 100.0);
    let mut expected = label(&numbered);
    expected.root_mut().rotate_about(PI / 2.0, ORIGIN);
    assert_close(label(&moved).center(), expected.center());
}

#[test]
fn a_tall_label_is_clear_of_numbers_that_come_later() {
    // no multiple of the step is in the first range
    let mut l = NumberLine::new()
        .range(0.2..=0.8, 1.0)
        .numbers_with(shape)
        .label_with(Rectangle::new(0.4, 1.0));
    assert!(l.root().children[NUMBERS].children.is_empty());
    l.set_range(0.0..=100.0, 50.0);
    let top = l.root().children[NUMBERS].children[2].top().y;
    assert!(l.root().children[4].bottom().y > top + 0.04);
}

#[test]
fn the_children_are_fixed() {
    let bare = line(0.0, 1.0, 1.0).ticks(false);
    let c = &bare.root().children;
    assert_eq!(c.len(), 4);
    assert_eq!(c[LINE].points.len(), 4);
    assert!(c[TICKS].children.is_empty() && c[NUMBERS].children.is_empty());
    assert!(c[TIP].bounding_box().is_none());

    let l = line(0.0, 1.0, 1.0).tip().stroke(RED, 3.0).tick_size(0.3);
    let c = &l.root().children;
    assert_eq!(
        (c[LINE].stroke.paint.color(), c[LINE].stroke.width),
        (RED, 3.0)
    );
    let t = &c[TICKS].children[0];
    assert_eq!((t.stroke.paint.color(), t.stroke.width), (RED, 3.0));
    assert!((t.height() - 0.6).abs() < 1e-4);
    // the tip sticks out of the range
    assert!((c[LINE].right().x - 2.5).abs() < 1e-4);
    assert!((c[TIP].left().x - 2.5).abs() < 1e-4);
    assert!(c[TIP].has_fill());
    assert_eq!(c[TIP].fill.paint.color(), RED);
}

#[test]
fn the_defaults_are_those_of_the_spec() {
    let l = NumberLine::new();
    assert_close(l.n2p(-6.0), LEFT * 6.0);
    assert_close(l.n2p(1.0), RIGHT);
    let c = &l.root().children;
    assert_eq!(
        (c[LINE].stroke.paint.color(), c[LINE].stroke.width),
        (WHITE, 2.0)
    );
    assert_eq!(c[TICKS].children.len(), 13);
    assert!((c[TICKS].height() - 0.2).abs() < 1e-5);
    assert!(c[NUMBERS].children.is_empty() && c[TIP].points.is_empty());
}

// ---- Range changes ----

#[test]
fn range_animation_phases() {
    let mut sc = scene();
    let from = line(0.0, 10.0, 1.0).numbers_with(shape).tip();
    let l = sc.add(from.clone());
    sc.play(l.anim().range(0.0..=20.0, 5.0).rate(linear));
    let to = from.clone().range(0.0..=20.0, 5.0);
    assert_eq!(sc.get(l).root(), to.root());
    let tl = sc.finish();
    assert_eq!(tl.eval_item(l, 0.0).unwrap().root(), from.root());
    assert_eq!(tl.eval_item(l, 1.0).unwrap().root(), to.root());

    let mid = tl.eval_item(l, 0.5).unwrap();
    assert_eq!(mid.coord_map().x_range(), (0.0, 15.0));
    let expected: Vec<(f32, f32)> = (0..=15)
        .map(|k| (k as f32, if k % 5 == 0 { 1.0 } else { 0.5 }))
        .collect();
    assert_ticks(&mid, &expected);
    let numbers = &mid.root().children[NUMBERS].children;
    let opacities: Vec<f32> = numbers.iter().map(|n| n.fill.opacity).collect();
    assert_eq!(numbers.len(), 16);
    assert!(opacities.iter().zip(&expected).all(|(o, e)| *o == e.1));
    for t in [0.25, 0.5, 0.75] {
        let l = tl.eval_item(l, t).unwrap();
        assert_eq!(l.root().children[LINE], from.root().children[LINE]);
        assert_eq!(l.root().children[TIP], from.root().children[TIP]);
        assert_eq!(l.root().marks, from.root().marks);
    }
}

/// The opacity of the tick at `v`, 0 if there is none.
fn opacity(ticks: &[(f32, f32)], v: f32) -> f32 {
    let found = ticks.iter().find(|t| (t.0 - v).abs() < 1e-3);
    found.map_or(0.0, |t| t.1)
}

fn opacity_at(l: &NumberLine, v: f32) -> f32 {
    opacity(&ticks(l), v)
}

#[test]
fn ticks_fade_near_the_ends() {
    for (from, to) in [
        ((0.0, 10.0, 1.0), (0.0, 20.0, 5.0)),
        ((0.0, 20.0, 5.0), (0.0, 10.0, 1.0)),
        ((0.0, 10.0, 1.0), (0.0, 20.0, 1.0)),
        ((-3.0, 9.9, 1.0), (2.0, 20.3, 1.0)),
        ((0.0, 10.0, 2.0), (20.0, 30.0, 2.0)),
        ((0.0, 10.0, 1.0), (0.0, 10.0, 0.5)),
    ] {
        let mut sc = scene();
        let l = sc.add(line(from.0, from.1, from.2));
        sc.play(l.anim().range(to.0..=to.1, to.2).rate(linear));
        let tl = sc.finish();
        let n = 1000;
        let mut before = ticks(&tl.eval_item(l, 0.0).unwrap());
        for i in 1..=n {
            let now = ticks(&tl.eval_item(l, i as f32 / n as f32).unwrap());
            // every tick changes little from one frame to the next
            for half in -10..=62 {
                let v = half as f32 * 0.5;
                let (a, b) = (opacity(&before, v), opacity(&now, v));
                assert!(
                    (a - b).abs() < 0.15,
                    "{from:?} to {to:?}: tick {v} goes from {a} to {b} in frame {i}"
                );
            }
            before = now;
        }
    }
}

#[test]
fn an_overshooting_rate_is_harmless() {
    for to in [(4.0, 4.1, 0.05), (0.0, 1000.0, 100.0)] {
        let mut sc = scene();
        let l = sc.add(line(0.0, 10.0, 1.0));
        let back = Rate::new(|t| if t < 1.0 { 3.0 * t - 1.0 } else { 1.0 });
        sc.play(l.anim().range(to.0..=to.1, to.2).rate(back));
        let tl = sc.finish();
        for i in 0..=100 {
            let l = tl.eval_item(l, i as f32 / 100.0).unwrap();
            let (lo, hi) = l.coord_map().x_range();
            assert!(lo < hi, "{lo}..{hi}");
            assert!(all_finite(l.root()));
        }
    }
}

/// Value and opacity of every number that `f` drew as a rectangle.
fn number_opacities(l: &NumberLine) -> Vec<(f32, f32)> {
    let numbers = &l.root().children[NUMBERS].children;
    numbers
        .iter()
        .map(|n| (l.p2n(n.center()).unwrap(), n.fill.opacity))
        .collect()
}

#[test]
fn numbers_do_not_pile_up_in_a_zoom() {
    let small = (0.0, 10.0, 1.0);
    for (small, large) in [
        (small, (0.0, 100.0, 10.0)),
        (small, (0.0, 1000.0, 100.0)),
        (small, (0.0, 1e9, 1e8)),
        ((5.0, 15.0, 1.0), (5.0, 105.0, 10.0)),
        ((5.0, 15.0, 1.0), (5.0, 10_005.0, 1000.0)),
    ] {
        for (from, to) in [(small, large), (large, small)] {
            let mut sc = scene();
            let l = sc.add(line(from.0, from.1, from.2).numbers_with(shape));
            sc.play(l.anim().range(to.0..=to.1, to.2).rate(linear));
            let tl = sc.finish();
            for i in 0..=1000 {
                let l = tl.eval_item(l, i as f32 / 1000.0).unwrap();
                let numbers = number_opacities(&l);
                let clear = numbers.iter().filter(|n| n.1 >= 0.4).count();
                assert!(numbers.len() <= 45, "frame {i}: {} numbers", numbers.len());
                assert!(
                    (1..=40).contains(&clear),
                    "frame {i}: {clear} clear numbers"
                );
                assert!(ticks(&l).iter().any(|t| t.1 > 0.9), "frame {i}");
            }
        }
    }
}

#[test]
fn a_text_that_changes_never_overlaps_the_old_one() {
    // the texts are told apart by the height
    let f = |_: f64, d: usize| {
        let mut s = VItem::from(Rectangle::new(0.1, 0.1 + d as f32));
        s.root_mut().fill(WHITE, 1.0);
        s
    };
    let mut sc = scene();
    let l = sc.add(line(0.0, 2.0, 1.0).numbers_with(f));
    sc.play(l.anim().range(0.0..=2.0, 0.5).rate(linear));
    let tl = sc.finish();
    // (is it the new text?, opacity) of the numbers at `v`
    let at = |t: f32, v: f32| -> Vec<(bool, f32)> {
        let l = tl.eval_item(l, t).unwrap();
        assert_eq!(opacity_at(&l, 1.0), 1.0, "the tick stays");
        let numbers = l.root().children[NUMBERS].children.iter();
        numbers
            .filter(|n| (l.p2n(n.center()).unwrap() - v).abs() < 1e-3)
            .map(|n| (n.height() > 0.5, n.fill.opacity))
            .collect()
    };
    assert_eq!(at(0.0, 1.0), [(false, 1.0)]);
    assert_eq!(at(0.25, 1.0), [(false, 0.5)]);
    assert_eq!(at(0.5, 1.0), []);
    assert_eq!(at(0.75, 1.0), [(true, 0.5)]);
    assert_eq!(at(1.0, 1.0), [(true, 1.0)]);
    // a number that is new just fades in
    assert_eq!(at(0.25, 0.5), [(true, 0.25)]);
}

#[test]
fn style_and_place_survive_a_range_change() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).tip().numbers_with(shape));
    sc.play(l.anim().rotate(0.7).shift(UP + RIGHT).color(RED));
    sc.play(l.anim().stroke_width(5.0).fill_opacity(0.5));
    let before = sc.get(l).clone();
    sc.set(l, |l| l.set_range(-1.0..=1.0, 0.5));
    let after = sc.get(l);
    assert_close(after.n2p(-1.0), before.n2p(0.0));
    assert_close(after.n2p(1.0), before.n2p(10.0));
    assert_eq!(after.root().marks, before.root().marks);
    let (a, b) = (&after.root().children, &before.root().children);
    assert_eq!(a[LINE], b[LINE]);
    assert_eq!(a[TIP], b[TIP]);
    assert_eq!(a[TICKS].children.len(), 5);
    for i in [TICKS, NUMBERS] {
        for piece in a[i].children.iter().chain([&a[i]]) {
            assert_eq!(piece.stroke.paint.color(), RED);
            assert_eq!(piece.stroke.width, 5.0);
            assert_eq!(piece.fill.paint.color(), RED);
            assert_eq!(piece.fill.opacity, 0.5);
        }
    }
}

#[test]
fn numbers_keep_their_own_colors() {
    let f = |v: f64, _: usize| {
        let mut s = VItem::from(Square::new(0.1));
        s.root_mut().fill(if v < 0.0 { BLUE } else { GREEN }, 1.0);
        s
    };
    let fills = |l: &NumberLine| -> Vec<Color> {
        let numbers = &l.root().children[NUMBERS].children;
        numbers.iter().map(|n| n.fill.paint.color()).collect()
    };
    let mut l = line(-1.0, 1.0, 1.0).numbers_with(f);
    l.set_range(-2.0..=0.0, 1.0);
    assert_eq!(fills(&l), [BLUE, BLUE, GREEN]);
    l.set_range(0.0..=1.0, 1.0);
    assert_eq!(fills(&l), [GREEN, GREEN]);
    l.root_mut().fill(RED, 1.0);
    l.set_range(-1.0..=1.0, 1.0);
    assert_eq!(fills(&l), [RED, RED, RED]);
}

/// A yellow 0 and white numbers.
fn yellow_zero(v: f64, _: usize) -> VItem {
    let mut s = VItem::from(Square::new(0.1));
    s.root_mut()
        .fill(if v == 0.0 { YELLOW } else { WHITE }, 1.0)
        .stroke(WHITE, 0.0);
    s
}

/// The fill of the number at `v`.
#[track_caller]
fn fill_at(l: &NumberLine, v: f32) -> Color {
    let mut numbers = l.root().children[NUMBERS].children.iter();
    let n = numbers.find(|n| (l.p2n(n.center()).unwrap() - v).abs() < 1e-2);
    n.expect("no such number").fill.paint.color()
}

fn color_distance(a: Color, b: Color) -> f32 {
    let (a, b) = (a.to_array(), b.to_array());
    a.iter()
        .zip(&b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_color_and_a_range_at_once_do_not_jump() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(yellow_zero));
    let steps = l.anim().color(RED).range(-10.0..=10.0, 1.0);
    sc.play(steps.rate(linear));
    let tl = sc.finish();
    let at = |t| tl.eval_item(l, t).unwrap();
    for v in 0..=9 {
        let v = v as f32;
        let (a, b) = (fill_at(&at(0.0), v), fill_at(&at(0.001), v));
        assert!(color_distance(a, b) < 0.01, "{v}: {a:?} to {b:?}");
    }
    let end = at(1.0);
    let numbers = &end.root().children[NUMBERS].children;
    assert_eq!(numbers.len(), 21);
    assert!(numbers.iter().all(|n| n.fill.paint.color() == RED));
}

#[test]
fn an_old_color_does_not_come_back() {
    let mut sc = scene();
    let l = sc.add(line(-1.0, 10.0, 1.0).numbers_with(yellow_zero));
    assert_eq!(fill_at(sc.get(l), 0.0), YELLOW);
    sc.play(l.anim().color(RED));
    sc.play(l.anim().color(WHITE));
    // the text of 0 changes too
    sc.play(l.anim().range(-1.0..=1.0, 0.5).rate(linear));
    assert_eq!(fill_at(sc.get(l), 0.0), WHITE);
    let tl = sc.finish();
    for t in [2.0, 2.001] {
        assert_eq!(fill_at(&tl.eval_item(l, t).unwrap(), 0.0), WHITE);
    }
}

#[test]
fn a_single_number_keeps_its_style() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.play(l.part(&[NUMBERS, 5]).anim().color(BLUE));
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    assert_eq!(fill_at(sc.get(l), 5.0), BLUE);
    assert_eq!(fill_at(sc.get(l), 10.0), WHITE);
}

#[test]
fn numbers_replaced_by_a_transform_are_new() {
    let with_yellow_five = |min, max, step| {
        line(min, max, step).numbers_with(|v, _| {
            let mut s = VItem::from(Square::new(0.1));
            s.root_mut()
                .fill(if v == 5.0 { YELLOW } else { WHITE }, 1.0);
            s
        })
    };
    // as many numbers and in the same places, or other numbers
    for range in [(2.0, 12.0, 1.0), (0.0, 20.0, 2.0), (4.0, 12.0, 1.0)] {
        let mut sc = scene();
        let l = sc.add(with_yellow_five(0.0, 10.0, 1.0));
        let m = sc.add_hidden(with_yellow_five(range.0, range.1, range.2));
        sc.play(Transform::new(l, m));
        sc.play(l.anim().shift(UP).rotate(0.3).scale(1.5));
        sc.play(l.anim().range(2.0..=12.0, 1.0));
        for v in 2..=12 {
            let expected = if v == 5 { YELLOW } else { WHITE };
            assert_eq!(
                fill_at(sc.get(l), v as f32),
                expected,
                "{v} after {range:?}"
            );
        }
    }
    // the same numbers with other colors are not new
    let mut sc = scene();
    let l = sc.add(with_yellow_five(0.0, 10.0, 1.0));
    let mut other = with_yellow_five(0.0, 10.0, 1.0);
    other.root_mut().children[NUMBERS].children[3]
        .root_mut()
        .root_mut()
        .fill(BLUE, 1.0);
    let m = sc.add_hidden(other);
    sc.play(Transform::new(l, m));
    sc.play(l.anim().range(2.0..=12.0, 1.0));
    assert_eq!(fill_at(sc.get(l), 3.0), BLUE);
}

#[test]
fn numbers_that_differ_only_in_the_last_are_new() {
    for (last, other) in [(5.0, 10.0), (1.0, 2.0)] {
        let numbered = |max: f32, step: f32| {
            line(0.0, max, step).numbers_with(move |v, _| {
                let mut s = VItem::from(Square::new(0.1));
                s.root_mut()
                    .fill(if v as f32 == last { YELLOW } else { WHITE }, 1.0);
                s
            })
        };
        let mut sc = scene();
        let l = sc.add(numbered(last, last));
        let m = sc.add_hidden(numbered(other, other));
        sc.play(Transform::new(l, m));
        sc.play(l.anim().range(0.0..=other, last));
        assert_eq!(fill_at(sc.get(l), last), YELLOW, "{last}");
        assert_eq!(fill_at(sc.get(l), other), WHITE, "{other}");
    }
}

#[test]
fn a_moved_line_still_knows_its_numbers() {
    let mut l = line(0.0, 10.0, 1.0).numbers_with(shape);
    l.root_mut().children[NUMBERS].children[4]
        .root_mut()
        .root_mut()
        .fill(BLUE, 1.0);
    for _ in 0..100 {
        let v = l.root_mut();
        v.rotate_about(0.3, RIGHT * 3.0).stretch(1.01, 0).shift(UP);
    }
    // one number moved by hand does not change the others
    l.root_mut().children[NUMBERS].children[2]
        .root_mut()
        .shift(DOWN);
    l.set_range(0.0..=8.0, 1.0);
    assert_eq!(
        l.root().children[NUMBERS].children[4].fill.paint.color(),
        BLUE
    );
}

#[test]
fn numbers_with_several_children_keep_each_style() {
    // one child per character, the first one green
    let f = |v: f64, d: usize| {
        let len = format!("{v:.d$}").len();
        let mut g = VItem::group(vec![Square::new(0.1).into(); len]);
        g.root_mut().arrange(RIGHT, 0.02);
        g.root_mut().fill(WHITE, 1.0);
        g.children[0].root_mut().root_mut().fill(GREEN, 1.0);
        g
    };
    let fills = |l: &NumberLine, i: usize| -> Vec<Color> {
        let n = &l.root().children[NUMBERS].children[i];
        n.children.iter().map(|c| c.fill.paint.color()).collect()
    };
    let mut sc = scene();
    let l = sc.add(line(8.0, 12.0, 1.0).numbers_with(f));
    sc.play(l.part(&[NUMBERS, 2, 1]).anim().color(BLUE));
    assert_eq!(fills(sc.get(l), 2), [GREEN, BLUE]);
    sc.play(l.anim().range(8.0..=14.0, 2.0).rate(linear));
    assert_eq!(fills(sc.get(l), 1), [GREEN, BLUE]);
    assert_eq!(fills(sc.get(l), 3), [GREEN, WHITE]);
    // 10 becomes 10.0: the pieces it did not have repeat the first one
    sc.play(l.anim().range(9.0..=11.0, 0.5).rate(linear));
    assert_eq!(fills(sc.get(l), 2), [GREEN, BLUE, GREEN, GREEN]);
    assert_eq!(fills(sc.get(l), 1), [GREEN, WHITE, WHITE]);
    let tl = sc.finish();
    let mid = tl.eval_item(l, 1.5).unwrap();
    for (n, faded) in mid.root().children[NUMBERS]
        .children
        .iter()
        .zip([0, 1, 0, 1, 0])
    {
        let expected = if faded == 1 { 0.5 } else { 1.0 };
        assert!(n.children.iter().all(|c| c.fill.opacity == expected));
    }
}

#[test]
fn an_opacity_set_on_half_faded_numbers_is_kept() {
    let half = Rate::new(|t| 0.5 * t);
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.play(l.anim().range(0.0..=20.0, 5.0).rate(half));
    let faded = number_opacities(sc.get(l))[1];
    assert!((faded.0 - 1.0).abs() < 1e-3 && faded.1 == 0.5);
    let mut again = scene();
    let plain = again.add(sc.get(l).clone());
    again.play(plain.anim().range(0.0..=10.0, 1.0));
    assert!(
        number_opacities(again.get(plain))
            .iter()
            .all(|n| n.1 == 1.0)
    );

    sc.play(l.anim().fill_opacity(0.4));
    sc.play(l.anim().range(0.0..=10.0, 1.0));
    let opacities = number_opacities(sc.get(l));
    assert!(
        opacities.iter().all(|n| (n.1 - 0.4).abs() < 1e-4),
        "{opacities:?}"
    );
}

#[test]
fn a_group_moved_on_its_own_stays_there() {
    for group in [TICKS, NUMBERS] {
        let mut sc = scene();
        let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
        sc.play(l.part(&[group]).anim().shift(DOWN * 0.5));
        let place = |l: &NumberLine| l.root().children[group].children[0].center();
        let before = place(sc.get(l));
        sc.play(l.anim().range(0.0..=20.0, 5.0).rate(linear));
        assert_close(place(sc.get(l)), before);
        // and it keeps following the line
        sc.set(l, |l| {
            l.root_mut().shift(UP);
            l.set_range(0.0..=10.0, 1.0);
        });
        assert_close(place(sc.get(l)), before + UP);
        let tl = sc.finish();
        for t in [1.0, 1.001, 1.5] {
            assert_close(place(&tl.eval_item(l, t).unwrap()), before);
        }
    }
}

#[test]
fn a_style_set_on_the_ticks_lasts() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0));
    let ticks = l.part(&[TICKS]);
    sc.play(ticks.anim().stroke_color(BLUE).stroke_width(7.0));
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    let c = &sc.get(l).root().children;
    for t in &c[TICKS].children {
        assert_eq!((t.stroke.paint.color(), t.stroke.width), (BLUE, 7.0));
    }
    assert_eq!(c[LINE].stroke.paint.color(), WHITE);
}

#[test]
fn match_style_lasts() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    let like = VItem::from(Square::new(1.0).stroke(RED, 3.0).fill(BLUE, 0.5));
    let steps = l.anim().match_style(&like).range(0.0..=20.0, 5.0);
    sc.play(steps);
    for i in [TICKS, NUMBERS] {
        let pieces = &sc.get(l).root().children[i].children;
        assert_eq!(pieces.len(), 5);
        for p in pieces {
            assert_eq!((p.stroke.paint.color(), p.stroke.width), (RED, 3.0));
            assert_eq!((p.fill.paint.color(), p.fill.opacity), (BLUE, 0.5));
        }
    }
}

#[test]
fn removed_numbers_stay_removed() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.remove(l.part(&[NUMBERS]));
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [0.5, 1.5] {
        let items = tl.frame_at(t).unwrap().items;
        assert!(items.iter().all(|v| !v.has_fill()), "a number shows at {t}");
        assert!(items.iter().any(|v| v.has_stroke()));
    }
}

#[test]
fn a_range_that_changes_during_fade_in_fades_too() {
    let mut sc = scene();
    let max = sc.add(ValueTracker::new(10.0));
    let l = sc.add_hidden(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.always(l, move |l, cx| {
        l.set_range(0.0..=cx.value(max), 1.0);
    });
    let grow = max.anim().value(20.0).rate(linear);
    sc.play((FadeIn::new(l).rate(linear), grow));
    let tl = sc.finish();
    let mid = tl.eval_item(l, 0.5).unwrap();
    assert_eq!(ticks(&mid).len(), 16);
    assert!(ticks(&mid).iter().all(|t| t.1 == 0.5));
    assert!(number_opacities(&mid).iter().all(|n| n.1 == 0.5));
}

#[test]
fn ticks_follow_a_stretched_line_out_of_the_plane() {
    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut()
        .stretch(2.0, 0)
        .stretch(3.0, 1)
        .rotate_axis(PI / 2.0, UP, ORIGIN);
    l.set_range(0.0..=2.0, 1.0);
    assert_close(l.n2p(2.0), IN * 5.0);
    let t = &l.root().children[TICKS].children[2];
    assert_close(t.center(), IN * 5.0);
    assert!((t.height() - 0.6).abs() < 1e-4);
}

#[test]
fn range_combines_with_other_steps() {
    type B = AnimBuilder<NumberLine>;
    let range = |b: B| b.range(-5.0..=20.0, 5.0);
    let shift = |b: B| b.shift(UP);
    let scale = |b: B| b.scale(1.5);
    let color = |b: B| b.color(RED);
    let orders: [&dyn Fn(B) -> B; 4] = [
        &|b| color(scale(shift(range(b)))),
        &|b| range(color(scale(shift(b)))),
        &|b| color(range(scale(shift(b)))),
        &|b| color(scale(range(shift(b)))),
    ];
    let start = line(0.0, 10.0, 1.0).numbers_with(shape);
    let runs = orders.map(|order| {
        let mut sc = scene();
        let l = sc.add(start.clone());
        sc.play(order(l.anim()).rate(linear));
        let tl = sc.finish();
        [0.0, 0.3, 0.5, 1.0].map(|t| tl.eval_item(l, t).unwrap())
    });
    for run in &runs[1..] {
        for (a, b) in run.iter().zip(&runs[0]) {
            assert_eq!(a.root(), b.root());
        }
    }
    // the fades survive the change of color
    let mid = &runs[0][2];
    assert_eq!(mid.coord_map().x_range(), (-2.5, 15.0));
    assert_eq!(opacity_at(mid, 3.0), 0.5);
    assert_eq!(opacity_at(mid, 5.0), 1.0);
    let end = &runs[0][3];
    let mut built = start.range(-5.0..=20.0, 5.0);
    let c = line(0.0, 10.0, 1.0).numbers_with(shape).root().center();
    built.root_mut().shift(UP).scale_about(1.5, c + UP);
    for v in built.root_mut().children.iter_mut() {
        v.stroke.paint = RED.into();
        v.fill.paint = RED.into();
        for v in &mut v.children {
            v.stroke.paint = RED.into();
            v.fill.paint = RED.into();
        }
    }
    for (a, b) in end.root().children.iter().zip(&built.root().children) {
        assert_trees_close(a, b);
    }
}

#[test]
fn two_ranges_in_a_row_keep_the_style() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    sc.play(l.anim().range(-3.0..=3.0, 1.0));
    let expected = line(-3.0, 3.0, 1.0).numbers_with(shape);
    assert_eq!(sc.get(l).root(), expected.root());
    // two in the same builder: straight to the last one
    let steps = l.anim().range(0.0..=20.0, 5.0).range(0.0..=1.0, 0.5);
    sc.play(steps.rate(linear));
    let expected = line(0.0, 1.0, 0.5).numbers_with(shape);
    assert_eq!(sc.get(l).root(), expected.root());
    let alone = line(-3.0, 3.0, 1.0).numbers_with(shape);
    let tl = sc.finish();
    for t in [0.3, 0.8] {
        let mut sc = scene();
        let l2 = sc.add(alone.clone());
        sc.play(l2.anim().range(0.0..=1.0, 0.5).rate(linear));
        let (a, b) = (tl.eval_item(l, 2.0 + t), sc.finish().eval_item(l2, t));
        assert_trees_close(a.unwrap().root(), b.unwrap().root());
    }
}

#[test]
fn a_range_change_left_halfway_keeps_the_style() {
    let half = || Rate::new(|t| 0.5 * t);
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    // tick 0 stays and tick 1 is left at half opacity
    sc.play(l.anim().range(-20.0..=20.0, 5.0).rate(half()));
    assert_eq!(opacity_at(sc.get(l), 1.0), 0.5);
    assert_eq!(sc.get(l).coord_map().x_range(), (-10.0, 15.0));
    sc.play(l.anim().color(RED));
    sc.play(l.anim().range(1.0..=4.0, 1.0));
    let l = sc.get(l);
    assert_ticks(l, &[(1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0)]);
    for i in [TICKS, NUMBERS] {
        for piece in &l.root().children[i].children {
            assert_eq!(piece.stroke.paint.color(), RED);
            assert_eq!(piece.fill.paint.color(), RED);
        }
    }
    let numbers = &l.root().children[NUMBERS].children;
    assert!(numbers.iter().all(|n| n.fill.opacity == 1.0));
}

#[test]
fn range_changes_while_drawn_keep_the_line_half_drawn() {
    let mut sc = scene();
    let max = sc.add(ValueTracker::new(10.0));
    let l = sc.add_hidden(line(0.0, 10.0, 1.0));
    sc.always(l, move |l, cx| {
        l.set_range(0.0..=cx.value(max), 1.0);
    });
    sc.play((
        Create::new(l).rate(linear),
        max.anim().value(20.0).rate(linear),
    ));
    let tl = sc.finish();
    let mid = tl.eval_item(l, 0.5).unwrap();
    assert!((mid.root().children[LINE].right().x).abs() < 1e-4);
    assert_close(mid.n2p(15.0), RIGHT * 2.5);
}

// ---- Interpolate ----

#[test]
fn interpolate_is_the_animation() {
    let a = line(0.0, 10.0, 1.0).numbers_with(shape);
    let mut b = line(0.0, 20.0, 5.0).numbers_with(shape);
    b.root_mut().shift(UP).stroke(RED, 6.0);
    let mut sc = scene();
    let l = sc.add(a.clone());
    let steps = l.anim().range(0.0..=20.0, 5.0).shift(UP);
    sc.play(steps.stroke_color(RED).stroke_width(6.0).rate(linear));
    let tl = sc.finish();
    for t in [0.0, 0.3, 0.5, 0.9, 1.0] {
        let got = a.interpolate(&b, t);
        assert_trees_close(got.root(), tl.eval_item(l, t).unwrap().root());
    }
    assert_eq!(a.interpolate(&b, 0.0).root(), a.root());
    assert_eq!(a.interpolate(&b, 1.0).root(), b.root());
}

#[test]
fn simulated_ranges_are_smooth() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0));
    sc.simulate(l, |l, _, dt| {
        let max = l.coord_map().x_range().1;
        l.set_range(0.0..=max + 6.0 * dt, 1.0);
    });
    sc.wait(1.0);
    let tl = sc.finish();
    // between two samples
    let max = tl.eval_item(l, 0.508).unwrap().coord_map().x_range().1;
    assert!((max - 13.048).abs() < 1e-2, "{max}");
}

// ---- A line that is no longer a line ----

#[test]
fn a_line_turned_into_a_circle_keeps_its_last_map() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0).numbers_with(shape));
    let circle = sc.add_hidden(Circle::new(1.0));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |dot, cx| {
        let p = cx.get(l).n2p(10.0);
        dot.move_to(p);
    });
    sc.play(l.anim().shift(UP));
    sc.play(Transform::new(l, circle));
    let end = RIGHT * 2.5 + UP;
    assert_close(sc.get(l).n2p(10.0), end);
    assert!((sc.get(l).p2n(end).unwrap() - 10.0).abs() < 1e-4);
    let drawing = sc.get(l).root().clone();
    assert_eq!(drawing, sc.get(circle).clone());

    // the range changes, the drawing does not
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    assert_eq!(*sc.get(l).root(), drawing);
    assert_close(sc.get(l).n2p(20.0), end);
    sc.set(l, |l| l.set_range(0.0..=10.0, 1.0));
    assert_eq!(*sc.get(l).root(), drawing);
    // what is drawn now moves, and the last map stays
    sc.play(l.anim().shift(DOWN));
    assert_close(sc.get(l).n2p(10.0), end);
    let tl = sc.finish();
    for t in [1.0, 1.25, 1.5, 1.99, 2.0, 2.0001, 4.0] {
        if t <= 2.0 || t >= 3.0 {
            assert_close(tl.eval_item(dot, t).unwrap().center(), end);
        }
    }
}

#[test]
fn a_range_change_during_a_transform_leaves_the_morph_alone() {
    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0));
    let plain = sc.add(line(0.0, 10.0, 1.0));
    let circle = sc.add_hidden(Circle::new(1.0));
    sc.play((Transform::new(l, circle), Transform::new(plain, circle)));
    sc.always(l, |l, _| l.set_range(0.0..=2.0, 1.0));
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [0.5, 1.5] {
        let (a, b) = (tl.eval_item(l, t), tl.eval_item(plain, t));
        assert_eq!(a.unwrap().root(), b.unwrap().root());
    }

    let mut sc = scene();
    let l = sc.add(line(0.0, 10.0, 1.0));
    let plain = sc.add(line(0.0, 10.0, 1.0));
    let circle = sc.add_hidden(Circle::new(1.0));
    sc.always(l, |l, _| l.set_range(0.0..=2.0, 1.0));
    sc.play((Transform::new(l, circle), Transform::new(plain, circle)));
    let tl = sc.finish();
    let (a, b) = (tl.eval_item(l, 0.5), tl.eval_item(plain, 0.5));
    assert_eq!(a.unwrap().root(), b.unwrap().root());
}

#[test]
fn extra_children_are_left_alone() {
    let mut l = line(0.0, 10.0, 1.0);
    l.root_mut().add(Dot::new(UP).into());
    l.root_mut().shift(RIGHT);
    l.set_range(0.0..=2.0, 1.0);
    assert_eq!(l.root().children.len(), 5);
    assert_close(l.root().children[4].center(), UP + RIGHT);
    assert_close(l.n2p(2.0), RIGHT * 3.5);
    assert_eq!(l.root().children[TICKS].children.len(), 3);
}

// ---- Panics ----

#[test]
#[should_panic(expected = "fernim: ")]
fn reversed_range_panics() {
    let _ = NumberLine::new().range(1.0..=1.0, 1.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn infinite_range_panics() {
    let _ = NumberLine::new().range(0.0..=f32::INFINITY, 1.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn zero_step_panics() {
    NumberLine::new().set_range(0.0..=1.0, 0.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn nan_step_panics() {
    let mut sc = scene();
    let l = sc.add(NumberLine::new());
    let _ = l.anim().range(0.0..=1.0, f32::NAN);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn too_many_ticks_panic() {
    let _ = NumberLine::new().range(0.0..=100_000.0, 1.0);
}

#[test]
fn the_most_ticks_allowed() {
    let l = NumberLine::new().range(1.0..=100_000.0, 1.0);
    assert_eq!(l.root().children[TICKS].children.len(), 100_000);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn zero_length_panics() {
    let _ = NumberLine::new().length(0.0);
}
