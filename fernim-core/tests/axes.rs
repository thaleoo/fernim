//! `Axes`: where the coordinates are, where the axes cross, and range changes.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

const GRID: usize = 0;
const X: usize = 1;
const Y: usize = 2;
// children of each axis
const LINE: usize = 0;
const TICKS: usize = 1;
const NUMBERS: usize = 2;
const TIP: usize = 3;
const LABEL: usize = 4;

type B = AnimBuilder<Axes>;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn axes() -> Axes {
    Axes::new()
        .size(8.0, 5.0)
        .x_range(-3.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
}

/// Shapes as numbers.
fn shape(_: f64, _: usize) -> VItem {
    let mut s = VItem::from(Rectangle::new(0.2, 0.1));
    s.root_mut().fill(WHITE, 1.0).stroke(WHITE, 0.0);
    s
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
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
    let points = a.points.iter().zip(&b.points);
    for (p, q) in points.chain(a.marks.iter().zip(&b.marks)) {
        assert_close(*p, *q);
    }
    assert!(colors(a.stroke.paint.color(), b.stroke.paint.color()));
    assert!(colors(a.fill.paint.color(), b.fill.paint.color()));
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

fn part<'a>(a: &'a Axes, path: &[usize]) -> &'a VItem {
    path.iter().fold(a.root(), |v, i| &v.children[*i])
}

/// The number of the axis `axis` at the value `v`, and its opacity.
fn number(a: &Axes, axis: usize, v: f32) -> Option<&VItem> {
    let mut numbers = part(a, &[axis, NUMBERS]).children.iter();
    numbers.find(|n| {
        let (x, y) = a.p2c(n.center()).unwrap();
        ((if axis == X { x } else { y }) - v).abs() < 1e-2
    })
}

fn opacity(a: &Axes, axis: usize, v: f32) -> f32 {
    number(a, axis, v).map_or(0.0, |n| n.fill.opacity)
}

/// The height, in layout units, at which the x axis is drawn.
fn x_axis_height(a: &Axes) -> f32 {
    part(a, &[X, LINE]).center().y
}

fn y_axis_place(a: &Axes) -> f32 {
    part(a, &[Y, LINE]).center().x
}

// ---- Coordinates ----

#[test]
fn c2p_follows_the_axes() {
    assert_close(Axes::new().c2p(1.0, 1.0), RIGHT + UP);
    assert_close(Axes::default().c2p(-6.0, 3.0), LEFT * 6.0 + UP * 3.0);

    let mut a = axes();
    assert_close(a.c2p(0.0, 0.0), DOWN * 2.5);
    assert_close(a.c2p(3.0, 9.0), RIGHT * 4.0 + UP * 2.5);
    a.root_mut().shift(UP * 2.5);
    assert_close(a.c2p(0.0, 0.0), ORIGIN);
    a.root_mut().rotate_about(PI / 2.0, ORIGIN);
    assert_close(a.c2p(3.0, 0.0), UP * 4.0);
    a.root_mut().scale_about(2.0, ORIGIN);
    assert_close(a.c2p(3.0, 9.0), UP * 8.0 + LEFT * 10.0);
    let moved = a.root().center().x / 2.0;
    a.root_mut().stretch(0.5, 0);
    assert_close(a.c2p(3.0, 9.0), UP * 8.0 + LEFT * 5.0 + RIGHT * moved);
    let c = a.p2c(a.c2p(1.3, 4.0)).unwrap();
    assert!((c.0 - 1.3).abs() < 1e-4 && (c.1 - 4.0).abs() < 1e-4);
    a.root_mut().rotate_axis(PI / 2.0, UP, ORIGIN);
    assert_close(a.c2p(3.0, 9.0), UP * 8.0 + OUT * (5.0 - moved));
    let c = a.p2c(a.c2p(1.3, 4.0)).unwrap();
    assert!((c.0 - 1.3).abs() < 1e-4 && (c.1 - 4.0).abs() < 1e-4);
    a.set_x_range(0.0..=30.0, 10.0);
    assert_close(a.c2p(30.0, 9.0), UP * 8.0 + OUT * (5.0 - moved));
}

#[test]
fn collapsed_axes_have_no_coordinates() {
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(shape));
    sc.play(a.anim().shift(RIGHT + UP));
    sc.play(a.anim().scale(0.0));
    let place = sc.get(a).c2p(100.0, -3.0);
    assert!(place.is_finite());
    assert_eq!(sc.get(a).p2c(ORIGIN), None);
    sc.play(a.anim().x_range(2.0..=4.0, 1.0).y_range(-5.0..=-1.0, 1.0));
    assert!(all_finite(sc.get(a).root()));

    let mut a = axes().grid().numbers_with(shape);
    a.root_mut().marks[1].x = f32::NAN;
    a.set_y_range(-1.0..=1.0, 1.0);
    assert!(a.c2p(1.0, 1.0).is_finite());
    assert_eq!(a.p2c(ORIGIN), None);
    // flattened into a line
    let mut a = axes().grid().numbers_with(shape);
    a.root_mut().stretch(0.0, 0);
    a.set_y_range(-1.0..=1.0, 1.0);
    assert!(all_finite(a.root()));
    assert!(x_axis_height(&a).abs() < 1e-4);
}

#[test]
fn c2p_works_while_drawn() {
    let mut sc = scene();
    let all = [(); 3].map(|_| sc.add_hidden(axes()));
    sc.play((Create::new(all[0]), Write::new(all[1]), FadeIn::new(all[2])));
    let tl = sc.finish();
    for t in [0.0, 0.3, 0.7, 1.0] {
        for a in all {
            let a = tl.eval_item(a, t).unwrap();
            assert_close(a.c2p(3.0, 9.0), RIGHT * 4.0 + UP * 2.5);
        }
    }
}

#[test]
fn coord_map_has_both_ranges() {
    let m = axes().coord_map();
    assert_eq!((m.x_range(), m.y_range()), ((-3.0, 3.0), (0.0, 9.0)));
    assert_close(m.c2p(Vec3::new(3.0, 9.0, 0.0)), RIGHT * 4.0 + UP * 2.5);
}

// ---- What is drawn ----

#[test]
fn defaults_are_two_axes_with_ticks_and_tips() {
    let a = Axes::new();
    let root = a.root();
    assert_eq!(root.children.len(), 3);
    assert!(root.children[GRID].bounding_box().is_none());
    assert!(root.children[GRID].children.is_empty());
    for (axis, ticks) in [(X, 13), (Y, 7)] {
        let c = &root.children[axis].children;
        assert_eq!(c.len(), 4);
        assert_eq!(
            (c[LINE].stroke.paint.color(), c[LINE].stroke.width),
            (WHITE, 2.0)
        );
        assert_eq!(c[TICKS].children.len(), ticks);
        assert!(c[NUMBERS].children.is_empty());
        assert!(c[TIP].has_fill());
    }
    assert!((part(&a, &[X, TICKS]).height() - 0.2).abs() < 1e-5);
    assert!((part(&a, &[Y, TICKS]).width() - 0.2).abs() < 1e-5);
    // the tips stick out of the box
    assert!((part(&a, &[X, TIP]).left().x - 6.0).abs() < 1e-4);
    assert!((part(&a, &[Y, TIP]).bottom().y - 3.0).abs() < 1e-4);
}

#[test]
fn box_measures_the_range() {
    let a = Axes::new().tips(false).grid().size(7.0, 4.0);
    let (lo, hi) = a.root().bounding_box().unwrap();
    assert_close(lo, LEFT * 3.5 + DOWN * 2.0);
    assert_close(hi, RIGHT * 3.5 + UP * 2.0);
}

#[test]
fn setters_reach_both_axes() {
    let a = axes().stroke(RED, 3.0).tick_size(0.3);
    for axis in [X, Y] {
        let c = &a.root().children[axis].children;
        let t = &c[TICKS].children[0];
        assert_eq!((c[LINE].stroke.paint.color(), t.stroke.width), (RED, 3.0));
        assert_eq!(c[TIP].fill.paint.color(), RED);
        let length = t.width().max(t.height());
        assert!((length - 0.6).abs() < 1e-4);
    }
    let a = axes().ticks(false);
    assert!(part(&a, &[X, TICKS]).children.is_empty());
}

#[test]
fn axes_cross_at_zero_or_nearest_end() {
    for (y, height) in [
        ((-1.0, 1.0), 0.0),
        ((-1.0, 3.0), -1.25),
        ((0.0, 9.0), -2.5),
        ((2.0, 5.0), -2.5),
        ((-5.0, -2.0), 2.5),
    ] {
        let a = axes().y_range(y.0..=y.1, 1.0);
        assert!((x_axis_height(&a) - height).abs() < 1e-4, "{y:?}");
        let at = if height == 2.5 {
            -2.0
        } else {
            f32::max(y.0, 0.0)
        };
        assert!((a.c2p(0.0, at).y - height).abs() < 1e-4);
        // ticks go with it
        let t = &part(&a, &[X, TICKS]).children[1];
        assert_close(t.center(), a.c2p(-2.0, at));
    }
    let a = axes().x_range(1.0..=5.0, 1.0);
    assert!((y_axis_place(&a) + 4.0).abs() < 1e-4);
    let a = axes().x_range(-5.0..=-1.0, 1.0);
    assert!((y_axis_place(&a) - 4.0).abs() < 1e-4);
}

#[test]
fn numbers_go_below_and_to_the_left() {
    let a = axes()
        .y_range(-3.0..=3.0, 1.0)
        .tick_size(0.2)
        .numbers_with(shape);
    let n = number(&a, X, 2.0).unwrap();
    assert!((n.center().x - a.c2p(2.0, 0.0).x).abs() < 1e-4);
    assert!(n.top().y < -0.2 && n.top().y > -0.5);
    let n = number(&a, Y, -2.0).unwrap();
    assert!((n.center().y - a.c2p(0.0, -2.0).y).abs() < 1e-4);
    assert!(n.right().x < -0.2 && n.right().x > -0.5);
    // and turn with the axes
    let mut a = a;
    a.root_mut().rotate_about(PI / 2.0, ORIGIN);
    a.set_x_range(-2.0..=2.0, 1.0);
    let n = &part(&a, &[X, NUMBERS]).children[0];
    assert!((n.center().y + 4.0).abs() < 1e-4 && n.left().x > 0.2);
}

#[test]
fn numbers_can_be_excluded_per_axis() {
    let a = axes()
        .numbers_with(shape)
        .exclude_x([1.0])
        .exclude_y([3.0, 9.0]);
    assert!(number(&a, X, 1.0).is_none() && number(&a, X, 3.0).is_some());
    assert_eq!(part(&a, &[X, TICKS]).children.len(), 7);
    assert_eq!(part(&a, &[Y, NUMBERS]).children.len(), 1);
}

#[test]
fn zero_is_skipped_only_when_crossing_there() {
    let count = |x: (f32, f32), y: (f32, f32)| {
        let a = Axes::new()
            .x_range(x.0..=x.1, 1.0)
            .y_range(y.0..=y.1, 1.0)
            .numbers_with(shape);
        (
            part(&a, &[X, NUMBERS]).children.len(),
            part(&a, &[Y, NUMBERS]).children.len(),
        )
    };
    assert_eq!(count((-2.0, 2.0), (-1.0, 1.0)), (4, 2));
    assert_eq!(count((0.0, 2.0), (0.0, 1.0)), (2, 1));
    // the x axis is at y = 1, and there the 0 of x says something
    assert_eq!(count((-2.0, 2.0), (1.0, 2.0)), (5, 2));
    assert_eq!(count((1.0, 2.0), (-1.0, 1.0)), (2, 3));
    assert_eq!(count((-2.0, 2.0), (-3.0, -0.5)), (5, 3));
    // the ticks stay
    let a = Axes::new().numbers_with(shape);
    assert_eq!(part(&a, &[X, TICKS]).children.len(), 13);
}

#[test]
fn grid_is_behind_and_matches_ticks() {
    let a = axes().grid().x_range(-2.5..=3.0, 1.0);
    let grid = &a.root().children[GRID];
    let [columns, rows] = grid.children.as_slice() else {
        panic!("columns and rows");
    };
    assert_eq!(columns.children.len(), 6); // -2 to 3, an end of the range
    assert_eq!(rows.children.len(), 4);
    for (line, tick) in columns.children.iter().zip(&part(&a, &[X, TICKS]).children) {
        assert!((line.center().x - tick.center().x).abs() < 1e-4);
        assert!((line.height() - 5.0).abs() < 1e-4);
        assert!(line.stroke.width < 2.0);
        assert_eq!(line.stroke.paint.color(), columns.stroke.paint.color());
        assert_ne!(line.stroke.paint.color(), WHITE);
    }
    for (line, tick) in rows.children.iter().zip(&part(&a, &[Y, TICKS]).children) {
        assert!((line.center().y - tick.center().y).abs() < 1e-4);
        assert!((line.width() - 8.0).abs() < 1e-4);
    }
}

#[test]
fn the_grid_is_thinner_than_the_axes() {
    let width = |w: f32| {
        let a = axes().grid().stroke(WHITE, w);
        part(&a, &[GRID, 0]).children[0].stroke.width
    };
    assert_eq!((width(4.0), width(2.0), width(1.0)), (1.0, 1.0, 0.5));
}

#[test]
fn the_order_of_the_setters_does_not_matter() {
    let setters: [fn(Axes) -> Axes; 10] = [
        |a| a.x_range(-3.0..=3.0, 1.0),
        |a| a.y_range(0.0..=9.0, 3.0),
        |a| a.size(8.0, 5.0),
        |a| a.stroke(RED, 3.0),
        |a| a.tick_size(0.2),
        |a| a.grid(),
        |a| a.exclude_x([1.0]),
        |a| a.numbers_with(shape),
        |a| a.x_label_with(block(0.4, 1.0)),
        |a| a.y_label_with(block(1.0, 0.3)),
    ];
    let forward = setters.iter().fold(Axes::new(), |a, f| f(a));
    let backward = setters.iter().rev().fold(Axes::new(), |a, f| f(a));
    assert_eq!(forward.root(), backward.root());
    // also if it was drawn in between
    let drawn = setters.iter().fold(Axes::new(), |a, f| {
        a.root();
        f(a)
    });
    assert_eq!(forward.root(), drawn.root());
}

#[test]
fn extreme_sizes() {
    for (w, h) in [(1e6, 1e6), (1e-3, 1e-3), (1000.0, 0.01), (0.01, 1000.0)] {
        let mut a = axes().grid().numbers_with(shape).size(w, h);
        let near = |p: Vec3, q: Vec3| {
            let d = (p - q).abs();
            assert!(
                d.x <= 1e-5 * w && d.y <= 1e-5 * h,
                "{w} x {h}: {p} is not {q}"
            );
        };
        for _ in 0..2 {
            let (x, y) = (a.coord_map().x_range(), a.coord_map().y_range());
            near(a.c2p(x.1, y.1), Vec3::new(w / 2.0, h / 2.0, 0.0));
            let c = a.p2c(a.c2p(x.1, y.0)).unwrap();
            assert!((c.0 - x.1).abs() < 1e-3 && (c.1 - y.0).abs() < 1e-3);
            assert!(all_finite(a.root()));
            let line = &part(&a, &[X, LINE]).points;
            near(line[0], a.c2p(x.0, y.0.max(0.0)));
            near(line[3], a.c2p(x.1, y.0.max(0.0)));
            a.set_x_range(1.0..=5.0, 2.0);
            a.set_y_range(-4.0..=4.0, 1.0);
        }
    }
}

// ---- Labels ----

/// A shape as a label.
fn block(width: f32, height: f32) -> Rectangle {
    Rectangle::new(width, height)
}

/// How far `v` reaches towards `to`, one of the four directions.
fn edge(v: &VItem, to: Vec3) -> f32 {
    let (lo, hi) = v.bounding_box().unwrap();
    lo.dot(to).max(hi.dot(to))
}

/// Fails if a label is less than `gap` from the rest of the axes.
#[track_caller]
fn assert_labels_are_clear(a: &Axes, gap: f32) {
    for axis in [X, Y] {
        let (lo, hi) = part(a, &[axis, LABEL]).bounding_box().unwrap();
        for other in [X, Y] {
            for (i, piece) in part(a, &[other]).children[..=TIP].iter().enumerate() {
                for v in piece.family().iter().filter(|v| !v.points.is_empty()) {
                    let (l, h) = v.bounding_box().unwrap();
                    let away = (l - hi).max(lo - h);
                    assert!(
                        away.x.max(away.y) > gap,
                        "label of {axis} and child {i} of {other}: {lo}..{hi} and {l}..{h}"
                    );
                }
            }
        }
    }
}

#[test]
fn labels_go_past_the_tips() {
    let a = axes()
        .x_label_with(block(0.4, 0.2))
        .y_label_with(block(0.6, 0.3));
    let (x, y) = (part(&a, &[X, LABEL]), part(&a, &[Y, LABEL]));
    // the box ends at 4 and 2.5, and the tips are 0.25 long
    assert!((edge(x, LEFT) + 4.4).abs() < 1e-4, "{}", edge(x, LEFT));
    assert!((x.center().y + 2.5).abs() < 1e-4);
    assert!((edge(y, DOWN) + 2.9).abs() < 1e-4, "{}", edge(y, DOWN));
    assert!(y.center().x.abs() < 1e-4);
    assert!((x.width() - 0.4).abs() < 1e-4 && (y.height() - 0.3).abs() < 1e-4);

    let a = a.tips(false);
    assert!((edge(part(&a, &[X, LABEL]), LEFT) + 4.15).abs() < 1e-4);
    assert!((edge(part(&a, &[Y, LABEL]), DOWN) + 2.65).abs() < 1e-4);
    // only one of them
    let a = axes().y_label_with(block(0.6, 0.3));
    assert_eq!(part(&a, &[X]).children.len(), 4);
    assert_eq!(part(&a, &[Y]).children.len(), 5);
}

#[test]
fn labels_are_clear_of_numbers_and_tips() {
    /// Wide for the large values, and as tall as large digits.
    fn wide(v: f64, _: usize) -> VItem {
        VItem::from(block(0.2 + v.abs() as f32 * 0.02, 0.4))
    }
    let ranges = [
        ((0.0, 50.0), (0.0, 50.0)),   // the y axis is at the left end
        ((10.0, 60.0), (10.0, 60.0)), // also here
        ((-50.0, 50.0), (-50.0, 50.0)),
        ((-60.0, -10.0), (0.0, 50.0)), // at the right end
        ((0.0, 50.0), (-60.0, -10.0)), // the x axis is at the top
    ];
    for tips in [true, false] {
        for ticks in [true, false] {
            let a = Axes::new()
                .numbers_with(wide)
                .tips(tips)
                .ticks(ticks)
                .x_label_with(block(0.4, 1.0))
                .y_label_with(block(1.0, 0.3));
            for (x, y) in ranges {
                let built = a.clone().x_range(x.0..=x.1, 10.0).y_range(y.0..=y.1, 10.0);
                assert_labels_are_clear(&built, 0.04);
                let mut changed = a.clone();
                changed.root();
                changed.set_x_range(x.0..=x.1, 10.0);
                changed.set_y_range(y.0..=y.1, 10.0);
                assert_labels_are_clear(&changed, 0.04);
            }
        }
    }
}

#[test]
fn labels_are_clear_of_long_ticks() {
    // the axes cross at the top right corner, so their ticks reach past it
    for size in [0.1, 0.2, 0.5] {
        let a = Axes::new()
            .tips(false)
            .tick_size(size)
            .x_range(-5.0..=0.0, 1.0)
            .y_range(-5.0..=0.0, 1.0)
            .x_label_with(block(0.4, 0.2))
            .y_label_with(block(0.2, 0.3));
        assert_labels_are_clear(&a, 0.04);
        // without ticks their size does not matter
        let a = a.ticks(false);
        assert!((edge(part(&a, &[X, LABEL]), LEFT) + 6.15).abs() < 1e-4);
    }
}

#[test]
fn the_last_label_wins() {
    let once = axes()
        .x_label_with(block(0.4, 0.2))
        .y_label_with(block(0.6, 0.3));
    let twice = axes()
        .x_label_with(block(1.0, 1.0))
        .y_label_with(block(1.0, 1.0))
        .x_label_with(block(0.4, 0.2))
        .y_label_with(block(0.6, 0.3));
    assert_eq!(once.root(), twice.root());
}

#[test]
fn labels_stay_at_the_ends() {
    let labelled = || {
        axes()
            .x_label_with(block(0.4, 0.2))
            .y_label_with(block(0.6, 0.3))
    };
    let mut sc = scene();
    let a = sc.add(labelled());
    // both axes move: from the bottom to the middle, and to the left end
    let to = a.anim().y_range(-1.0..=1.0, 1.0).x_range(0.0..=4.0, 1.0);
    sc.play(to.rotate(PI / 2.0).shift(UP));
    let tl = sc.finish();
    for i in 0..=20 {
        let a = tl.eval_item(a, i as f32 / 20.0).unwrap();
        for (axis, distance) in [(X, 0.4 + 0.2), (Y, 0.4 + 0.15)] {
            let line = &part(&a, &[axis, LINE]).points;
            let along = (line[3] - line[0]).normalize();
            let label = part(&a, &[axis, LABEL]).center();
            assert_close(label, line[3] + along * distance);
        }
    }
    // turned, so x goes up and y to the left
    let end = tl.eval_item(a, 1.0).unwrap();
    assert_close(end.c2p(4.0, 0.0), end.c2p(0.0, 0.0) + UP * 8.0);
    let label = |axis| part(&end, &[axis, LABEL]).center();
    assert_close(label(X), end.c2p(4.0, 0.0) + UP * 0.6);
    assert_close(label(Y), end.c2p(0.0, 1.0) + LEFT * 0.55);
}

#[test]
fn a_label_that_only_one_has_appears_in_its_place() {
    let with = axes().x_label_with(Dot::new(ORIGIN));
    let place = part(&with, &[X, LABEL]).center();
    for t in [0.01, 0.5, 0.99] {
        let mid = axes().interpolate(&with, t);
        let label = part(&mid, &[X, LABEL]);
        assert_close(label.center(), place);
        assert!((label.fill.opacity - t).abs() < 1e-4);
    }
}

// ---- Range changes ----

#[test]
fn stretched_axes_change_their_range() {
    for (dim, k) in [(0, 0.5), (1, 3.0)] {
        let mut a = axes().y_range(-1.0..=1.0, 1.0).grid();
        let middle = a.root().center() * (1.0 - k);
        a.root_mut().stretch(k, dim).shift(UP);
        a.set_y_range(0.0..=2.0, 1.0);
        a.set_x_range(0.0..=4.0, 2.0);
        for (axis, ends) in [(X, [(0.0, 0.0), (4.0, 0.0)]), (Y, [(0.0, 0.0), (0.0, 2.0)])] {
            let line = &part(&a, &[axis, LINE]).points;
            assert_close(line[0], a.c2p(ends[0].0, ends[0].1));
            assert_close(line[3], a.c2p(ends[1].0, ends[1].1));
            let ticks = &part(&a, &[axis, TICKS]).children;
            assert_eq!(ticks.len(), 3);
            assert_close(ticks[0].center(), line[0]);
            assert_close(ticks[2].center(), line[3]);
            // stretched like everything else
            let across = if dim == axis - 1 { 1.0 } else { k };
            let t = ticks[0].width().max(ticks[0].height());
            assert!((t - 0.2 * across).abs() < 1e-4);
        }
        assert_close(a.c2p(4.0, 2.0), {
            let (w, h) = if dim == 0 { (k, 1.0) } else { (1.0, k) };
            let moved = if dim == 0 {
                RIGHT * middle.x
            } else {
                UP * middle.y
            };
            Vec3::new(4.0 * w, 2.5 * h + 1.0, 0.0) + moved
        });
    }
}

#[test]
fn an_extra_child_does_not_freeze_the_grid() {
    let mut a = axes().grid();
    a.root_mut().children[GRID].add(Dot::new(UP).into());
    a.set_x_range(0.0..=2.0, 1.0);
    assert_eq!(part(&a, &[GRID, 0]).children.len(), 3);
    assert_close(part(&a, &[GRID, 2]).center(), UP);
}

#[test]
fn axes_move_when_the_range_does() {
    let mut sc = scene();
    let from = axes().y_range(-1.0..=1.0, 1.0).numbers_with(shape);
    let a = sc.add(from.clone());
    sc.play(a.anim().y_range(0.0..=2.0, 1.0).rate(linear));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(a, 0.0).unwrap().root(), from.root());
    for t in [0.0, 0.1, 0.25, 0.5, 0.8, 1.0] {
        let a = tl.eval_item(a, t).unwrap();
        assert!((x_axis_height(&a) + 2.5 * t).abs() < 1e-4);
        assert!((x_axis_height(&a) - a.c2p(0.0, 0.0).y).abs() < 1e-4);
        assert!((part(&a, &[X, TIP]).center().y + 2.5 * t).abs() < 1e-4);
        let tick = &part(&a, &[X, TICKS]).children[0];
        assert_close(tick.center(), a.c2p(-3.0, 0.0));
        assert!(number(&a, X, 1.0).unwrap().top().y < x_axis_height(&a));
        // the box and the other axis do not move
        assert_eq!(a.root().marks, from.root().marks);
        assert_eq!(part(&a, &[Y, LINE]), part(&from, &[Y, LINE]));
    }
}

#[test]
fn both_ranges_at_once() {
    let start = axes().numbers_with(shape).grid();
    let end = start
        .clone()
        .x_range(-1.0..=5.0, 2.0)
        .y_range(-4.0..=-1.0, 0.5);
    let x = |b: B| b.x_range(-1.0..=5.0, 2.0);
    let y = |b: B| b.y_range(-4.0..=-1.0, 0.5);
    let run = |steps: &[&dyn Fn(B) -> B]| {
        let mut sc = scene();
        let a = sc.add(start.clone());
        for step in steps {
            sc.play(step(a.anim()).rate(linear));
        }
        assert_trees_close(sc.get(a).root(), end.root());
        let tl = sc.finish();
        [0.0, 0.3, 0.6, 1.0].map(|t| tl.eval_item(a, t).unwrap())
    };
    let xy = run(&[&|b| y(x(b))]);
    let yx = run(&[&|b| x(y(b))]);
    for (a, b) in xy.iter().zip(&yx) {
        assert_eq!(a.root(), b.root());
    }
    run(&[&x, &y]);
    run(&[&y, &x]);
    // of two for the same axis, the last one counts
    run(&[&|b| y(x(b.x_range(0.0..=1.0, 1.0)))]);

    let mut a = start.clone();
    a.set_y_range(-4.0..=-1.0, 0.5);
    a.set_x_range(-1.0..=5.0, 2.0);
    assert_trees_close(a.root(), end.root());
}

#[test]
fn ranges_combine_with_other_steps() {
    let steps: [fn(B) -> B; 5] = [
        |b| b.x_range(0.0..=10.0, 5.0),
        |b| b.shift(UP),
        |b| b.y_range(-9.0..=9.0, 3.0),
        |b| b.scale(0.5),
        |b| b.color(RED),
    ];
    let run = |order: [usize; 5]| {
        let mut sc = scene();
        let a = sc.add(axes().numbers_with(shape));
        let b = order.iter().fold(a.anim(), |b, i| steps[*i](b));
        sc.play(b.rate(linear));
        let tl = sc.finish();
        [0.0, 0.4, 1.0].map(|t| tl.eval_item(a, t).unwrap())
    };
    // shift before scale in all of them
    let first = run([0, 1, 2, 3, 4]);
    for order in [[1, 3, 4, 0, 2], [4, 2, 1, 0, 3], [2, 0, 4, 1, 3]] {
        for (a, b) in run(order).iter().zip(&first) {
            assert_eq!(a.root(), b.root());
        }
    }
    assert_eq!(first[2].coord_map().y_range(), (-9.0, 9.0));
    // the fades survive the color
    let n = number(&first[1], X, 1.0).unwrap();
    assert!((n.fill.opacity - 0.6).abs() < 1e-4);
}

#[test]
fn zero_fades_when_the_crossing_leaves_it() {
    type R = (f32, f32, f32);
    let changes: [[R; 2]; 5] = [
        [(-1.0, 1.0, 1.0), (2.0, 5.0, 1.0)],
        [(-3.0, 3.0, 1.0), (2.0, 5.0, 1.0)],
        [(-10.0, 10.0, 5.0), (2.0, 5.0, 1.0)],
        [(0.0, 4.0, 1.0), (-6.0, -3.0, 1.0)],
        // through 0 and out of it again
        [(-6.0, -3.0, 1.0), (3.0, 6.0, 1.0)],
    ];
    let reversed = changes.map(|[a, b]| [b, a]);
    for [from, to] in changes.into_iter().chain(reversed) {
        for axis in [X, Y] {
            let other = if axis == X { Y } else { X };
            let start = Axes::new().numbers_with(shape);
            let mut sc = scene();
            // one second, with the default rate
            let a = if axis == X {
                let a = sc.add(start.y_range(from.0..=from.1, from.2));
                sc.play(a.anim().y_range(to.0..=to.1, to.2));
                a
            } else {
                let a = sc.add(start.x_range(from.0..=from.1, from.2));
                sc.play(a.anim().x_range(to.0..=to.1, to.2));
                a
            };
            let tl = sc.finish();
            let shown = |r: R| if r.0 * r.1 > 0.0 { 1.0 } else { 0.0 };
            let mut before = shown(from);
            for i in 0..=60 {
                let a = tl.eval_item(a, i as f32 / 60.0).unwrap();
                let now = opacity(&a, axis, 0.0);
                assert!(
                    (now - before).abs() < 0.2,
                    "{from:?} to {to:?}: {before} to {now} in frame {i}"
                );
                // never on top of the other axis
                let (lo, hi) = match axis {
                    X => a.coord_map().y_range(),
                    _ => a.coord_map().x_range(),
                };
                assert!(now == 0.0 || lo > 0.0 || hi < 0.0);
                assert_eq!(opacity(&a, other, 0.0), 0.0);
                if i == 0 {
                    assert_eq!(now, shown(from));
                }
                before = now;
            }
            assert_eq!(before, shown(to));
        }
    }
}

#[test]
fn zero_is_never_over_the_other_axis_in_an_overshoot() {
    // the rate goes back to -0.1 first, and there the axes cross at 0
    let (from, to) = ((0.2, 5.0, 1.0), (4.0, 9.0, 1.0));
    let mirror = |r: (f32, f32, f32)| (-r.1, -r.0, r.2);
    for (from, to) in [(from, to), (mirror(from), mirror(to))] {
        let mut sc = scene();
        let start = Axes::new().numbers_with(shape);
        let a = sc.add(start.y_range(from.0..=from.1, from.2));
        sc.play(a.anim().y_range(to.0..=to.1, to.2).rate(ease_in_back));
        let tl = sc.finish();
        let mut before = 1.0;
        let mut crossed = false;
        for i in 0..=60 {
            let a = tl.eval_item(a, i as f32 / 60.0).unwrap();
            let now = opacity(&a, X, 0.0);
            let (lo, hi) = a.coord_map().y_range();
            if lo <= 0.0 && hi >= 0.0 {
                crossed = true;
                assert_eq!(now, 0.0, "frame {i}, {lo}..{hi}");
            }
            assert!((now - before).abs() < 0.3, "{before} to {now} in frame {i}");
            before = now;
        }
        assert!(crossed);
        assert_eq!(before, 1.0);
    }
}

#[test]
fn grid_lines_fade_inside_the_box() {
    let mut sc = scene();
    let a = sc.add(axes().grid().tips(false));
    sc.play(
        a.anim()
            .x_range(-5.5..=1.2, 1.0)
            .y_range(3.0..=20.0, 2.0)
            .rate(linear),
    );
    let tl = sc.finish();
    for i in 0..=200 {
        let a = tl.eval_item(a, i as f32 / 200.0).unwrap();
        let grid = &a.root().children[GRID];
        for group in &grid.children {
            assert!(!group.children.is_empty());
        }
        let (lo, hi) = grid.bounding_box().unwrap();
        assert!(lo.x > -4.0001 && hi.x < 4.0001 && lo.y > -2.5001 && hi.y < 2.5001);
    }
}

#[test]
fn styles_survive() {
    let mut sc = scene();
    let a = sc.add(axes().numbers_with(shape).grid());
    sc.play(a.x_axis().anim().color(RED).stroke_width(5.0));
    sc.play(a.part(&[GRID, 0]).anim().stroke_color(BLUE));
    sc.play(a.part(&[Y, NUMBERS, 0]).anim().color(GREEN));
    sc.remove(a.part(&[X, NUMBERS]));
    let shown = |tl: &Timeline, t: f32| {
        let items = tl.frame_at(t).unwrap().items;
        // the tip is the only red filled thing left
        let red = |v: &&VItem| {
            v.has_fill() && v.fill.paint.color().0 == RED.0 && v.fill.paint.color().1 == RED.1
        };
        items.iter().filter(red).count()
    };
    sc.play(a.anim().x_range(-5.0..=5.0, 2.5).y_range(-3.0..=6.0, 3.0));
    sc.set(a, |a| a.set_y_range(1.0..=5.0, 1.0));
    sc.wait(1.0);
    let now = sc.get(a);
    let x = &now.root().children[X].children;
    assert_eq!(
        (x[LINE].stroke.paint.color(), x[LINE].stroke.width),
        (RED, 5.0)
    );
    assert_eq!(x[TIP].fill.paint.color(), RED);
    assert_eq!(x[TICKS].children.len(), 5);
    for t in &x[TICKS].children {
        assert_eq!((t.stroke.paint.color(), t.stroke.width), (RED, 5.0));
    }
    let y = &now.root().children[Y].children;
    assert_eq!(
        (y[LINE].stroke.paint.color(), y[LINE].stroke.width),
        (WHITE, 2.0)
    );
    let grid = &now.root().children[GRID].children;
    assert!(
        grid[0]
            .children
            .iter()
            .all(|l| l.stroke.paint.color() == BLUE)
    );
    assert!(
        grid[1]
            .children
            .iter()
            .all(|l| l.stroke.paint.color() != BLUE)
    );
    assert_eq!(number(now, Y, 3.0).unwrap().fill.paint.color(), GREEN);
    assert_eq!(number(now, Y, 5.0).unwrap().fill.paint.color(), WHITE);
    let tl = sc.finish();
    for t in [3.5, 4.5] {
        assert_eq!(shown(&tl, t), 1, "at {t}");
    }
}

#[test]
fn an_axis_moved_on_its_own_stays_there() {
    let mut sc = scene();
    let start = axes().y_range(-1.0..=1.0, 1.0).numbers_with(shape);
    let a = sc.add(start.clone());
    sc.play(a.x_axis().anim().shift(DOWN * 0.5));
    sc.play(a.part(&[Y, TICKS]).anim().shift(LEFT));
    sc.play(a.anim().y_range(0.0..=2.0, 1.0).rate(linear));
    let tl = sc.finish();
    for (t, height) in [(2.0, 0.0), (2.5, -1.25), (3.0, -2.5)] {
        let a = tl.eval_item(a, t).unwrap();
        let mut free = start.clone();
        free.set_y_range(t - 3.0..=t - 1.0, 1.0);
        assert!((x_axis_height(&a) - (height - 0.5)).abs() < 1e-4);
        for p in [vec![X, TICKS, 0], vec![X, NUMBERS, 0], vec![X, TIP]] {
            let at = part(&free, &p).center() + DOWN * 0.5;
            assert_close(part(&a, &p).center(), at);
        }
        let ticks = &part(&a, &[Y, TICKS]).children;
        assert!(ticks.iter().all(|t| (t.center().x + 1.0).abs() < 1e-4));
        assert!(y_axis_place(&a).abs() < 1e-4);
        // the coordinates are those of the whole
        assert_close(a.c2p(0.0, 0.0), UP * height);
    }
}

#[test]
fn a_half_drawn_axis_moves_half_drawn() {
    let mut sc = scene();
    let min = sc.add(ValueTracker::new(-1.0));
    let a = sc.add_hidden(axes().y_range(-1.0..=1.0, 1.0));
    sc.always(a, move |a, cx| {
        a.set_y_range(cx.value(min)..=1.0, 0.5);
    });
    sc.play((
        Create::new(a).rate(linear),
        min.anim().value(0.0).rate(linear),
    ));
    let tl = sc.finish();
    let plain = {
        let mut sc = scene();
        let a = sc.add_hidden(axes().y_range(-1.0..=1.0, 1.0));
        sc.play(Create::new(a).rate(linear));
        sc.finish().eval_item(a, 0.5).unwrap()
    };
    let mid = tl.eval_item(a, 0.5).unwrap();
    let width = |a: &Axes| part(a, &[X, LINE]).width();
    assert!(width(&mid) < 7.9);
    assert!((width(&mid) - width(&plain)).abs() < 1e-4);
    assert!((x_axis_height(&mid) - mid.c2p(0.0, 0.0).y).abs() < 1e-4);
}

#[test]
fn a_range_change_halfway_through_create() {
    let mut sc = scene();
    let max = sc.add(ValueTracker::new(9.0));
    let start = axes().grid().numbers_with(shape);
    let a = sc.add_hidden(start.clone());
    let still = sc.add_hidden(start.clone());
    sc.always(a, move |a, cx| {
        a.set_y_range(-3.0..=cx.value(max), 3.0);
    });
    let grow = max.anim().value(15.0).rate(linear);
    sc.play((
        Create::new(a).rate(linear),
        Create::new(still).rate(linear),
        grow,
    ));
    let end = start.y_range(-3.0..=15.0, 3.0);
    let tl = sc.finish();
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let (a, still) = (tl.eval_item(a, t).unwrap(), tl.eval_item(still, t).unwrap());
        assert!(all_finite(a.root()));
        assert_close(a.c2p(3.0, 9.0 + 6.0 * t), RIGHT * 4.0 + UP * 2.5);
        // the lines are as drawn as without the change, and the rest is whole
        for axis in [X, Y] {
            let line = |a: &Axes| {
                let l = part(a, &[axis, LINE]);
                l.width() + l.height()
            };
            assert!((line(&a) - line(&still)).abs() < 1e-4);
        }
        assert!(part(&a, &[GRID, 1]).children.len() >= 5);
        for row in &part(&a, &[GRID, 1]).children {
            assert!((row.width() - 8.0).abs() < 1e-4);
        }
        assert!(part(&a, &[Y, NUMBERS]).children.len() >= 4);
    }
    assert_trees_close(tl.eval_item(a, 1.0).unwrap().root(), end.root());
}

#[test]
fn what_is_added_to_an_axis_follows_it() {
    let mut a = axes().y_range(-1.0..=1.0, 1.0);
    let end = part(&a, &[X, TIP]).right() + RIGHT * 0.3;
    a.root_mut().children[X].add(Dot::new(end).into());
    a.root_mut().add(Dot::new(UP).into());
    a.set_y_range(0.0..=2.0, 1.0);
    a.set_x_range(0.0..=1.0, 1.0);
    let label = part(&a, &[X, 4]).center();
    assert_close(label, part(&a, &[X, TIP]).right() + RIGHT * 0.3);
    assert_close(a.root().children[3].center(), UP);
}

#[test]
fn an_overshooting_rate_is_harmless() {
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(shape));
    let back = Rate::new(|t| if t < 1.0 { 3.0 * t - 1.0 } else { 1.0 });
    let b = a.anim().x_range(4.0..=4.1, 0.05).y_range(-90.0..=0.5, 10.0);
    sc.play(b.rate(back));
    let tl = sc.finish();
    for i in 0..=100 {
        let a = tl.eval_item(a, i as f32 / 100.0).unwrap();
        assert!(all_finite(a.root()));
        assert!(x_axis_height(&a).abs() < 2.5001);
    }
}

#[test]
fn get_matches_render() {
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(shape));
    let mut seen = Vec::new();
    let mut check = |sc: &mut Scene| {
        seen.push((sc.time(), sc.get(a).clone()));
        // the next step may change the state at once
        sc.wait(0.1);
    };
    check(&mut sc);
    sc.play(a.anim().x_range(-10.0..=10.0, 5.0).shift(UP));
    check(&mut sc);
    sc.play(a.y_axis().anim().color(YELLOW).shift(LEFT * 0.2));
    check(&mut sc);
    sc.play((
        a.x_axis().anim().stroke_width(6.0),
        a.part(&[GRID]).anim().stroke_color(TEAL),
    ));
    check(&mut sc);
    sc.set(a, |a| a.set_y_range(-2.0..=2.0, 0.5));
    sc.wait(0.5);
    check(&mut sc);
    sc.play(a.anim().rotate(0.4).y_range(1.0..=100.0, 25.0).scale(0.7));
    check(&mut sc);
    sc.play(Indicate::new(a));
    check(&mut sc);
    sc.play(a.part(&[X, NUMBERS]).anim().color(PINK));
    check(&mut sc);
    sc.play(a.anim().x_range(0.5..=2.5, 0.4));
    check(&mut sc);
    let max = sc.add(ValueTracker::new(3.0));
    sc.always(a, move |a, cx| {
        let max = cx.value(max);
        a.set_x_range(0.0..=max, 1.0);
    });
    sc.play(max.anim().value(7.0));
    check(&mut sc);
    sc.clear_updaters(a);
    sc.play(a.anim().scale(0.0));
    check(&mut sc);
    sc.play(a.anim().x_range(-1.0..=1.0, 1.0));
    check(&mut sc);
    let tl = sc.finish();
    for (t, state) in seen {
        assert_eq!(tl.eval_item(a, t).unwrap().root(), state.root(), "at {t}");
        assert_eq!(tl.eval_item(a, t).unwrap().coord_map(), state.coord_map());
    }
}

// ---- Interpolate ----

#[test]
fn interpolate_is_the_animation() {
    let start = axes().grid().numbers_with(shape);
    let mut end = start
        .clone()
        .x_range(0.0..=10.0, 5.0)
        .y_range(-9.0..=9.0, 3.0);
    end.root_mut().shift(UP);
    let mut sc = scene();
    let a = sc.add(start.clone());
    let b = a.anim().x_range(0.0..=10.0, 5.0).y_range(-9.0..=9.0, 3.0);
    sc.play(b.shift(UP).rate(linear));
    let tl = sc.finish();
    for t in [0.0, 0.3, 0.7, 1.0] {
        let got = start.interpolate(&end, t);
        assert_trees_close(got.root(), tl.eval_item(a, t).unwrap().root());
    }
    // and with different options
    let bare = Axes::new().tips(false);
    let mid = start.interpolate(&bare, 0.5);
    // a box of 10 x 5.5 that shows y from -1.5 to 6
    assert_close(mid.c2p(0.0, 0.0), DOWN * 1.65);
    assert!(all_finite(mid.root()));
}

#[test]
fn a_tip_that_only_one_has_grows_from_its_line() {
    let base = axes().numbers_with(shape);
    let (without, with) = (base.clone().tips(false), base);
    for (a, b) in [(&without, &with), (&with, &without)] {
        for t in [0.01, 0.5, 0.99] {
            let mid = a.interpolate(b, t);
            for axis in [X, Y] {
                let end = part(&mid, &[axis, LINE]).points[3];
                let tip = part(&mid, &[axis, TIP]);
                assert!(!tip.points.is_empty());
                for p in &tip.points {
                    assert!((*p - end).length() < 0.26, "{p} is far from {end}");
                }
                assert_eq!((tip.stroke.width, tip.fill.opacity), (0.0, 1.0));
            }
        }
    }
    let with = NumberLine::new().tip();
    let mid = NumberLine::new().interpolate(&with, 0.5);
    let tip = &mid.root().children[TIP];
    assert!(
        tip.points
            .iter()
            .all(|p| (*p - RIGHT * 6.0).length() < 0.13)
    );
}

// ---- Axes that are no longer axes ----

#[test]
fn a_tip_that_only_one_has_grows_in_its_place_in_a_transform() {
    for shown in [false, true] {
        let mut sc = scene();
        let a = sc.add(axes().tips(shown));
        let b = sc.add_hidden(axes().tips(!shown));
        let with_tips = axes();
        sc.play(Transform::new(a, b));
        let tl = sc.finish();
        for i in 1..10 {
            let now = tl.eval_item(a, i as f32 / 10.0).unwrap();
            for axis in [X, Y] {
                let (tip, whole) = (part(&now, &[axis, TIP]), part(&with_tips, &[axis, TIP]));
                assert_close(tip.center(), whole.center());
            }
        }
    }
}

#[test]
fn a_line_turned_into_an_axis_keeps_its_map() {
    let mut sc = scene();
    let l = sc.add(NumberLine::new());
    let a = sc.add(Axes::new());
    sc.play(Transform::new(l, a.x_axis()));
    let drawing = sc.get(l).root().clone();
    assert_eq!(drawing, *part(sc.get(a), &[X]));
    sc.play(l.anim().range(0.0..=20.0, 5.0));
    assert_eq!(*sc.get(l).root(), drawing);
    let tl = sc.finish();
    for t in [0.0, 0.5, 0.999, 1.0] {
        let l = tl.eval_item(l, t).unwrap();
        assert_close(l.n2p(0.0), ORIGIN);
        assert_close(l.n2p(3.0), RIGHT * 3.0);
    }
}

#[test]
fn an_axis_turned_into_a_line_is_left_alone() {
    for (axis, to) in [(X, X), (Y, X), (X, Y)] {
        let mut sc = scene();
        let a = sc.add(axes().numbers_with(shape));
        let l = sc.add(NumberLine::new().numbers_with(shape));
        let other = sc.add(axes().numbers_with(shape));
        if axis == to {
            sc.play(Transform::new(a.part(&[axis]), l));
        } else {
            // the marks of the two axes do not mean the same either
            sc.play(Transform::new(a.part(&[axis]), other.part(&[to])));
        }
        let drawing = part(sc.get(a), &[axis]).clone();
        sc.play(a.anim().x_range(0.0..=5.0, 1.0));
        sc.play(a.anim().y_range(-5.0..=5.0, 1.0));
        assert_eq!(*part(sc.get(a), &[axis]), drawing);
        assert_close(sc.get(a).c2p(5.0, 5.0), RIGHT * 4.0 + UP * 2.5);
        // the box stays, and its sides go from -3..3 to 0..5 and from 0..9 to -5..5
        let tl = sc.finish();
        for i in 0..=20 {
            let t = 1.0 + i as f32 / 10.0;
            let (x, y) = (smooth((t - 1.0).min(1.0)), smooth((t - 2.0).max(0.0)));
            let across = (1.0 - (-3.0 + 3.0 * x)) / (6.0 - x);
            let up = (1.0 - -5.0 * y) / (9.0 + y);
            let now = tl.eval_item(a, t).unwrap();
            let want = Vec3::new(8.0 * across - 4.0, 5.0 * up - 2.5, 0.0);
            assert_close(now.c2p(1.0, 1.0), want);
        }
    }
}

#[test]
fn axes_turned_into_a_line_with_digits_keep_their_map() {
    let digits = |_: f64, _: usize| vgroup![Square::new(0.1), Square::new(0.1)];
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(digits));
    let l = sc.add(NumberLine::new().numbers_with(digits));
    sc.play(Transform::new(a, l));
    let drawing = sc.get(a).root().clone();
    assert_eq!(drawing, *sc.get(l).root());
    sc.play(a.anim().x_range(0.0..=5.0, 1.0));
    assert_eq!(*sc.get(a).root(), drawing);
    let tl = sc.finish();
    for t in [0.0, 0.5, 0.999, 1.0] {
        let a = tl.eval_item(a, t).unwrap();
        assert_close(a.c2p(3.0, 9.0), RIGHT * 4.0 + UP * 2.5);
        assert_close(a.c2p(0.0, 0.0), DOWN * 2.5);
    }
}

#[test]
fn an_axis_turned_into_numbers_is_left_alone() {
    // a group of numbers has a mark more than the others, and children
    // without points
    let digits = |_: f64, _: usize| vgroup![Square::new(0.1), Square::new(0.1)];
    let mut sc = scene();
    let a = sc.add(axes().numbers_with(digits));
    let other = sc.add(axes().numbers_with(digits));
    sc.play(Transform::new(a.x_axis(), other.part(&[X, NUMBERS])));
    let drawing = part(sc.get(a), &[X]).clone();
    sc.play(a.anim().x_range(0.0..=5.0, 1.0));
    assert_eq!(*part(sc.get(a), &[X]), drawing);
}

#[test]
fn axes_turned_into_a_circle_keep_their_last_map() {
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(shape));
    let circle = sc.add_hidden(Circle::new(1.0));
    sc.play(a.anim().shift(UP));
    sc.play(Transform::new(a, circle));
    let end = RIGHT * 4.0 + UP * 3.5;
    assert_close(sc.get(a).c2p(3.0, 9.0), end);
    let drawing = sc.get(a).root().clone();
    sc.play(a.anim().x_range(0.0..=1.0, 1.0).y_range(-1.0..=1.0, 1.0));
    assert_eq!(*sc.get(a).root(), drawing);
    assert_close(sc.get(a).c2p(1.0, 1.0), end);
    sc.set(a, |a| a.set_x_range(0.0..=5.0, 1.0));
    assert_eq!(*sc.get(a).root(), drawing);
}

#[test]
fn one_axis_turned_into_something_else_is_left_alone() {
    let mut sc = scene();
    let a = sc.add(axes().grid().numbers_with(shape));
    let circle = sc.add_hidden(Circle::new(1.0));
    sc.play(Transform::new(a.x_axis(), circle));
    let drawing = sc.get(a).root().children[X].clone();
    sc.play(a.anim().x_range(1.0..=4.0, 1.0).y_range(-1.0..=1.0, 1.0));
    let a = sc.get(a);
    assert_eq!(a.root().children[X], drawing);
    assert_eq!(part(a, &[Y, TICKS]).children.len(), 3);
    assert!((y_axis_place(a) + 4.0).abs() < 1e-4);
}

#[test]
fn after_a_transform_into_other_axes_their_range_can_be_taken() {
    let other = axes().x_range(1.0..=5.0, 1.0).y_range(-1.0..=1.0, 1.0);
    let mut sc = scene();
    let a = sc.add(axes());
    let to = sc.add_hidden(other.clone());
    sc.play(Transform::new(a, to));
    sc.set(a, |a| {
        a.set_x_range(1.0..=5.0, 1.0);
        a.set_y_range(-1.0..=1.0, 1.0);
    });
    assert_trees_close(sc.get(a).root(), other.root());
}

// ---- Panics ----

#[test]
#[should_panic(expected = "fernim: ")]
fn reversed_range_panics() {
    let _ = Axes::new().y_range(1.0..=0.0, 1.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn zero_step_panics() {
    let mut sc = scene();
    let a = sc.add(Axes::new());
    let _ = a.anim().x_range(0.0..=1.0, 0.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn flat_size_panics() {
    let _ = Axes::new().size(5.0, 0.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn negative_tick_size_panics() {
    let _ = Axes::new().tick_size(-1.0);
}
