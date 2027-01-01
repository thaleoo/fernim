//! Logarithmic axes and number lines, and what is drawn on them.

use fernim_core::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

const X_AXIS: usize = 1;
const TICKS: usize = 1;
const NUMBERS: usize = 2;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn near(p: Vec3, q: Vec3) -> bool {
    p.distance(q) < 1e-3
}

/// A number whose width says which one it is.
fn numbered(axes: Axes) -> Axes {
    axes.numbers_with(|v, decimals| {
        Rect(0.1 + decimals as f32 * 0.01, 0.1 + v as f32 * 1e-6).into()
    })
}

fn message(f: impl FnOnce()) -> String {
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it has to panic");
    match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e.downcast::<&str>().unwrap().to_string(),
    }
}

/// Where the ticks of an axis are along x, with their height.
fn ticks(axis: &VItem) -> Vec<(f32, f32)> {
    let of = |t: &VItem| (t.center().x, t.height());
    axis.children[TICKS].children.iter().map(of).collect()
}

#[test]
fn powers_are_at_the_same_distance() {
    let axes = Axes().x_log().x_range(0.01..=10_000.0, 1.0);
    let x = |x| axes.c2p(x, 0.0).x;
    for (i, power) in [0.01, 0.1, 1.0, 10.0, 100.0, 1000.0, 10_000.0]
        .into_iter()
        .enumerate()
    {
        assert!((x(power) - (-6.0 + 2.0 * i as f32)).abs() < 1e-4, "{power}");
    }
    assert!((x(20.0) - x(2.0) - 2.0).abs() < 1e-4);
    let (back, _) = axes.p2c(axes.c2p(345.0, 2.0)).unwrap();
    assert!((back - 345.0).abs() < 0.05, "{back}");
    assert_eq!(axes.coord_map().x_range(), (0.01, 10_000.0));
}

#[test]
fn the_scale_and_the_range_go_in_any_order() {
    let a = Axes().x_log().x_range(1.0..=100.0, 1.0);
    let b = Axes().x_range(1.0..=100.0, 1.0).x_log();
    assert_eq!(a.coord_map(), b.coord_map());
    assert_eq!(Axes().x_log().coord_map().x_range(), (1.0, 1000.0));
    assert_eq!(Axes().y_log_base(2.0).coord_map().y_range(), (1.0, 8.0));
    assert_eq!(Axes().y_log().coord_map().x_range(), (-6.0, 6.0));
}

#[test]
fn what_has_no_place_says_so() {
    let zero = message(|| drop(Axes().x_log().x_range(0.0..=10.0, 1.0)));
    assert!(
        zero.contains("no place for 0 nor for negative numbers, got 0..10"),
        "{zero}"
    );
    let after = message(|| drop(Axes().x_range(-1.0..=10.0, 1.0).x_log()));
    assert!(after.contains("no place for 0"), "{after}");
    let step = message(|| drop(Axes().y_log().y_range(1.0..=100.0, 0.5)));
    assert!(step.contains("how many powers there are"), "{step}");
    let wide = message(|| drop(NumberLine().log().range(1.0..=100.0, 10.0)));
    assert!(wide.contains("how many powers there are"), "{wide}");
    let base = message(|| drop(Axes().x_log_base(1.0)));
    assert!(base.contains("greater than 1, got 1"), "{base}");
    let mut sc = scene();
    let axes = Axes().x_log().on(&mut sc);
    let later = message(|| sc.play(axes.anim().x_range(-5.0..=10.0, 1.0)));
    assert!(later.contains("no place for 0"), "{later}");
    let pinned = message(|| _ = Dot(ORIGIN).pin(axes.at(0.0, 1.0)).on(&mut sc));
    assert!(
        pinned.contains("there is something at (0, 1, 0)"),
        "{pinned}"
    );
    // the coordinates are not an error: they are nowhere
    assert!(Axes().x_log().c2p(0.0, 1.0).is_nan());
}

#[test]
fn there_are_smaller_ticks_between_powers() {
    let axes = Axes().x_log().x_range(1.0..=100.0, 1.0).size(8.0, 4.0);
    let ticks = ticks(&axes.root().children[X_AXIS]);
    let tall = |t: &&(f32, f32)| t.1 > 0.19;
    assert_eq!(ticks.iter().filter(tall).count(), 3);
    assert_eq!(ticks.len(), 3 + 16);
    let of_two = axes.c2p(2.0, 0.0).x;
    assert!(
        ticks
            .iter()
            .any(|t| (t.0 - of_two).abs() < 1e-4 && !tall(&t))
    );
    // without room, only the powers
    let narrow = Axes().x_log().x_range(1.0..=1e20, 1.0).size(8.0, 4.0);
    assert_eq!(
        narrow.root().children[X_AXIS].children[TICKS]
            .children
            .len(),
        21
    );
}

#[test]
fn with_steps_of_several_powers_the_others_are_small() {
    let axes = Axes().x_log().x_range(1.0..=1e9, 3.0);
    let ticks = ticks(&axes.root().children[X_AXIS]);
    assert_eq!(ticks.len(), 10);
    assert_eq!(ticks.iter().filter(|t| t.1 > 0.19).count(), 4);
}

#[test]
fn numbers_are_those_of_the_powers() {
    use std::sync::{Arc, Mutex};
    let seen = Arc::new(Mutex::new(Vec::new()));
    let write = Arc::clone(&seen);
    let axes = Axes()
        .x_log()
        .x_range(0.01..=100.0, 1.0)
        .y_range(1.0..=2.0, 1.0);
    let axes = axes.numbers_with(move |v, decimals| {
        write.lock().unwrap().push(format!("{v:.decimals$}"));
        Rect(0.1, 0.1).into()
    });
    let numbers = |i: usize| axes.root().children[i].children[NUMBERS].children.len();
    assert_eq!(numbers(X_AXIS), 5);
    let seen = seen.lock().unwrap();
    for n in ["0.01", "0.1", "1", "10", "100"] {
        assert!(seen.iter().any(|s| s == n), "{n} in {seen:?}");
    }
    // 1 is at the place 0, and is not the number where the axes cross
    let axes = numbered(Axes().x_log().x_range(1.0..=100.0, 1.0));
    assert_eq!(
        axes.root().children[X_AXIS].children[NUMBERS]
            .children
            .len(),
        3
    );
    let axes = numbered(Axes().x_log().x_range(1.0..=100.0, 1.0).exclude_x([10.0]));
    assert_eq!(
        axes.root().children[X_AXIS].children[NUMBERS]
            .children
            .len(),
        2
    );
}

#[test]
fn the_other_axis_is_at_the_first_number() {
    let axes = Axes().x_log().x_range(10.0..=1000.0, 1.0);
    let line = &axes.root().children[2].children[0];
    assert!((line.center().x + 6.0).abs() < 1e-4);
}

#[test]
fn a_power_is_a_straight_line() {
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(1.0..=100.0, 1.0)
        .y_range(1.0..=10_000.0, 1.0);
    let curve: VItem = axes.plot(|x| x * x).into();
    let (start, end) = (curve.points[0], *curve.points.last().unwrap());
    assert!(near(start, axes.c2p(1.0, 1.0)) && near(end, axes.c2p(100.0, 10_000.0)));
    let along = (end - start).normalize();
    for p in &curve.points {
        assert!((*p - start).cross(along).length() < 1e-3, "{p}");
    }
}

#[test]
fn curves_are_where_their_numbers_are() {
    // between the samples too, with much of the curve in the first power
    let axes = Axes()
        .x_log()
        .x_range(0.01..=1000.0, 1.0)
        .y_range(-1.0..=1.0, 1.0);
    let f = |x: f32| x.ln().sin();
    let curve: VItem = axes.plot(f).into();
    for i in 0..=200 {
        let p = curve.point_from_proportion(i as f32 / 200.0);
        let (x, y) = axes.p2c(p).unwrap();
        assert!((f(x) - y).abs() < 2e-3, "{x}: {y}");
    }
}

#[test]
fn what_is_not_positive_is_a_gap() {
    let axes = Axes()
        .y_log()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(0.1..=10.0, 1.0);
    let curve: VItem = axes.plot(|x| x).into();
    assert!(!curve.points.is_empty() && curve.points.iter().all(|p| p.is_finite()));
    assert!(curve.points.iter().all(|p| p.x > -1e-3));
    let none: VItem = axes.plot(|_| -1.0).into();
    assert!(none.points.is_empty());
    // a domain that starts at 0 does it with the axis
    let axes = Axes().x_log().x_range(1.0..=100.0, 1.0);
    let curve: VItem = axes.plot(|x| x.log10()).domain(0.0..=100.0).into();
    assert!(
        near(curve.points[0], axes.c2p(1.0, 0.0)),
        "{}",
        curve.points[0]
    );
}

#[test]
fn everything_goes_with_the_ranges() {
    let mut sc = scene();
    let axes = Axes()
        .x_log()
        .y_log()
        .y_range(1.0..=1000.0, 1.0)
        .on(&mut sc);
    let curve = axes.plot(|x| 2.0 * x).on(&mut sc);
    let area = axes.area(|x| x, 2.0..=50.0).on(&mut sc);
    let tangent = axes.tangent(|x| x * x, 5.0).length(2.0).on(&mut sc);
    let dot = Dot(ORIGIN).pin(axes.at(20.0, 40.0)).on(&mut sc);
    sc.play(
        axes.anim()
            .x_range(0.1..=100.0, 1.0)
            .y_range(0.1..=1e4, 1.0),
    );
    let now = sc.get(axes);
    assert!(near(sc.get(dot).center(), now.c2p(20.0, 40.0)));
    let points = &sc.get(curve).root().points;
    assert!(near(points[0], now.c2p(0.1, 0.2)));
    assert!(near(*points.last().unwrap(), now.c2p(100.0, 200.0)));
    assert!(near(sc.get(tangent).root().center(), now.c2p(5.0, 25.0)));
    // the area goes down to the axis, which is now lower
    let low = sc
        .get(area)
        .root()
        .points
        .iter()
        .map(|p| p.y)
        .fold(f32::MAX, f32::min);
    assert!((low - now.c2p(1.0, 0.1).y).abs() < 1e-3);
}

#[test]
fn halfway_through_a_change_it_is_even_in_powers() {
    let mut sc = scene();
    let axes = Axes().x_log().x_range(1.0..=100.0, 1.0).on(&mut sc);
    sc.play(
        axes.anim()
            .x_range(1.0..=10_000.0, 1.0)
            .rate(Rate::new(|a| a / 2.0)),
    );
    let (lo, hi) = sc.get(axes).coord_map().x_range();
    assert!(
        (lo - 1.0).abs() < 1e-3 && (hi - 1000.0).abs() < 0.5,
        "{lo} {hi}"
    );
}

#[test]
fn a_tangent_touches_the_curve_that_is_seen() {
    let axes = Axes()
        .x_log()
        .x_range(1.0..=100.0, 1.0)
        .y_range(0.0..=100.0, 25.0);
    // a straight line of numbers is a curve here
    let line: VItem = axes.tangent(|x| x, 40.0).length(1.0).into();
    let (a, b) = (line.points[0], *line.points.last().unwrap());
    let (p, q) = (axes.c2p(39.9, 39.9), axes.c2p(40.1, 40.1));
    assert!(near((a + b) / 2.0, axes.c2p(40.0, 40.0)));
    assert!((b - a).normalize().dot((q - p).normalize()) > 0.9999);
    let secant: VItem = axes.secant(|x| x, 2.0, 60.0).into();
    let (a, b) = (secant.points[0], *secant.points.last().unwrap());
    let (p, q) = (axes.c2p(2.0, 2.0), axes.c2p(60.0, 60.0));
    assert!((p - a).cross(b - a).length() < 1e-3 && (q - a).cross(b - a).length() < 1e-3);
}

#[test]
fn rectangles_start_at_the_axis() {
    let axes = Axes()
        .y_log()
        .x_range(0.0..=4.0, 1.0)
        .y_range(1.0..=100.0, 1.0);
    let sum: VItem = axes.riemann(|x| 10f32.powf(x / 2.0), 0.0..=4.0, 4).into();
    let first = &sum.children[1];
    assert!(
        (first.height() - 6.0 / 4.0).abs() < 1e-3,
        "{}",
        first.height()
    );
    let axes = Axes().x_log().x_range(1.0..=10.0, 1.0);
    let sum: VItem = axes.riemann(|_| 1.0, 0.0..=10.0, 10).into();
    assert!(sum.children[0].points.is_empty() && !sum.children[1].points.is_empty());
}

#[test]
fn fields_go_where_their_numbers_do() {
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(1.0..=100.0, 1.0)
        .y_range(1.0..=100.0, 1.0);
    // x and y grow at the same relative rate
    let field: VItem = axes.vector_field(|x, y| (x, y)).into();
    let map = axes.coord_map();
    let way = map.c2p(Vec3::new(10.0, 10.0, 0.0)) - map.c2p(Vec3::new(1.0, 1.0, 0.0));
    for arrow in &field.children {
        // the longest side of an arrow is its shaft
        let p = &arrow.points;
        let far = p
            .chunks(4)
            .map(|c| c[3] - c[0])
            .max_by(|a, b| a.length().total_cmp(&b.length()));
        let part = far.unwrap().normalize().dot(way.normalize()).abs();
        assert!(part > 0.999, "{part}");
    }
    let lines: VItem = axes.stream_lines(|x, y| (x, y)).into();
    assert!(!lines.children.is_empty());
    for line in &lines.children {
        let (a, b) = (line.points[0], *line.points.last().unwrap());
        assert!((b - a).normalize().dot(way.normalize()) > 0.999);
    }
}

#[test]
fn a_line_and_the_axes_in_space() {
    let line = NumberLine()
        .log_base(2.0)
        .range(1.0..=16.0, 1.0)
        .length(8.0);
    assert!((line.n2p(2.0).x + 2.0).abs() < 1e-4);
    assert_eq!(line.root().children[TICKS].children.len(), 5);
    let axes = Axes3D().z_log().z_range(1.0..=100.0, 1.0);
    assert!(near(axes.c2p(0.0, 0.0, 10.0), Vec3::ZERO));
    let (_, _, z) = axes.p2c(Vec3::ZERO).unwrap();
    assert!((z - 10.0).abs() < 1e-3);
}

#[test]
fn a_surface_is_even_as_it_is_seen() {
    let axes = Axes3D().x_log().y_log().z_log();
    let axes = axes
        .x_range(1.0..=100.0, 1.0)
        .y_range(1.0..=100.0, 1.0)
        .z_range(1.0..=1e4, 1.0);
    let map = axes.coord_map();
    // a plane, with the same number of points on each side of 10
    let dots: VItem = axes
        .plot_surface(|x, y| x * y)
        .resolution(8, 8)
        .dots()
        .into();
    let points: Vec<Vec3> = dots
        .family()
        .iter()
        .flat_map(|v| v.points.clone())
        .collect();
    assert!(!points.is_empty());
    let count = |side: f32| points.iter().filter(|p| p.x * side > 1e-3).count();
    assert_eq!(count(-1.0), count(1.0));
    for p in &points {
        let c = map.p2c(*p).unwrap();
        assert!((c.x * c.y / c.z - 1.0).abs() < 1e-2, "{c}");
    }
}

#[test]
fn lines_to_the_axes_end_at_them() {
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(1.0..=100.0, 1.0)
        .y_range(0.1..=10.0, 1.0);
    let line: VItem = axes.vertical_line(10.0, 5.0).into();
    assert!(near(*line.points.last().unwrap(), axes.c2p(10.0, 0.1)));
    let line: VItem = axes.horizontal_line(10.0, 5.0).into();
    assert!(near(*line.points.last().unwrap(), axes.c2p(1.0, 5.0)));
    let none: VItem = axes.vertical_line(0.0, 5.0).dashed().into();
    assert!(none.points.is_empty());
}

#[test]
fn bases_that_are_not_ten() {
    let e = std::f32::consts::E;
    let line = NumberLine().log_base(e).range(1.0..=e.powi(3), 1.0);
    assert_eq!(line.root().children[TICKS].children.len(), 4);
    let line = NumberLine().log_base(3.0).range(1.0 / 9.0..=81.0, 2.0);
    let ticks = &line.root().children[TICKS].children;
    assert_eq!(ticks.iter().filter(|t| t.height() > 0.19).count(), 4);
}

#[test]
fn a_plane_has_a_unit_for_each_power() {
    let plane = NumberPlane().x_log().x_range(1.0..=1e4, 1.0);
    assert!((plane.c2p(100.0, 0.0) - plane.c2p(10.0, 0.0) - Vec3::X).length() < 1e-4);
    let faded = Axes().x_log().x_range(1.0..=100.0, 1.0).faded_lines(1);
    let grid = &faded.root().children[0];
    assert_eq!(
        (
            grid.children[0].children.len(),
            grid.children[2].children.len()
        ),
        (3, 16)
    );
}

#[test]
fn linear_axes_turn_into_logarithmic_ones() {
    let (from, to) = (
        numbered(Axes().x_range(1.0..=100.0, 33.0)),
        numbered(Axes().x_log().x_range(1.0..=100.0, 1.0)),
    );
    for i in 0..=10 {
        let axes = from.interpolate(&to, i as f32 / 10.0);
        let family = axes.root().family();
        assert!(
            family
                .iter()
                .all(|v| v.points.iter().all(|p| p.is_finite())),
            "{i}"
        );
    }
    let mut sc = scene();
    let axes = from.on(&mut sc);
    let curve = axes.plot(|x| x / 50.0).on(&mut sc);
    sc.set(axes, |a| *a = to);
    let now = sc.get(axes);
    assert!(near(now.c2p(10.0, 0.0), Vec3::ZERO));
    let p = sc.get(curve).root().point_from_proportion(0.5);
    let (x, y) = now.p2c(p).unwrap();
    assert!((x / 50.0 - y).abs() < 2e-3, "{x} {y}");
}
