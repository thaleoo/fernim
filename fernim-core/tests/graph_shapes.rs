//! Shapes that explain a curve: areas, Riemann rectangles, tangents, secants
//! and lines to the axes.

mod curve;

use curve::bezier;
use fernim_core::prelude::*;

type F = fn(f32) -> f32;

const SQUARE: F = |x| x * x;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// Axes with x in -1..3 and y in -1..4, not in the middle of the scene. A unit
/// of x measures 2, and one of y measures 1.
fn axes_item() -> Axes {
    let mut axes = Axes::new()
        .x_range(-1.0..=3.0, 1.0)
        .y_range(-1.0..=4.0, 1.0)
        .size(8.0, 5.0);
    axes.root_mut().shift(Vec3::new(0.5, -0.25, 0.0));
    axes
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 2e-3, "{a} is not {b}");
}

/// The same tree and points, up to rounding.
#[track_caller]
fn assert_same(a: &VItem, b: &VItem) {
    assert_eq!(a.points.len(), b.points.len());
    assert_eq!(a.subpath_starts, b.subpath_starts);
    for (p, q) in a.points.iter().zip(&b.points) {
        assert_close(*p, *q);
    }
    assert_eq!(a.children.len(), b.children.len());
    for (x, y) in a.children.iter().zip(&b.children) {
        assert_same(x, y);
    }
}

fn all_finite(v: &VItem) -> bool {
    v.family()
        .iter()
        .all(|m| m.points.iter().all(|p| p.is_finite()))
}

/// Points along each subpath, in coordinates.
fn outlines(v: &VItem, axes: &Axes) -> Vec<Vec<(f32, f32)>> {
    let flat = |r| {
        let curves: &[Vec3] = &v.points[r];
        let steps = |c| (0..8).map(move |i| bezier(c, i as f32 / 8.0));
        curves.chunks_exact(4).flat_map(steps).collect::<Vec<_>>()
    };
    let coords = |p: Vec3| axes.p2c(p).unwrap();
    v.subpath_ranges()
        .into_iter()
        .map(|r| flat(r).into_iter().map(coords).collect())
        .collect()
}

/// The signed surface of `v`, in units of the axes.
fn surface(v: &VItem, axes: &Axes) -> f32 {
    let one = |pts: &Vec<(f32, f32)>| {
        let next = pts.iter().cycle().skip(1);
        let cross = pts.iter().zip(next).map(|(p, q)| p.0 * q.1 - q.0 * p.1);
        cross.sum::<f32>() / 2.0
    };
    outlines(v, axes).iter().map(one).sum()
}

/// Whether the non-zero rule fills the coordinates `(x, y)`.
fn fills(v: &VItem, axes: &Axes, (x, y): (f32, f32)) -> bool {
    let mut winding = 0;
    for pts in outlines(v, axes) {
        for (p, q) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            if (p.1 <= y) != (q.1 <= y) {
                let at = p.0 + (y - p.1) / (q.1 - p.1) * (q.0 - p.0);
                if at > x {
                    winding += if q.1 > p.1 { 1 } else { -1 };
                }
            }
        }
    }
    winding != 0
}

#[track_caller]
fn assert_ratio(a: f32, b: f32, tolerance: f32) {
    assert!((a / b - 1.0).abs() < tolerance, "{a} is not {b}");
}

/// First and last point of a line, in coordinates.
fn ends(v: &VItem, axes: &Axes) -> [(f32, f32); 2] {
    [v.points[0], *v.points.last().unwrap()].map(|p| axes.p2c(p).unwrap())
}

#[track_caller]
fn assert_ends(v: &VItem, axes: &Axes, expected: [(f32, f32); 2]) {
    for (a, b) in ends(v, axes).into_iter().zip(expected) {
        assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3);
    }
}

// ---- Areas ----

#[test]
fn area_is_the_region() {
    let axes = axes_item();
    let v: VItem = axes.area(SQUARE, 0.0..=2.0).into();
    assert_eq!(v.points[0], *v.points.last().unwrap());
    assert_ratio(surface(&v, &axes).abs(), 8.0 / 3.0, 0.01);
    for (x, y, inside) in [
        (1.5, 0.1, true),
        (1.5, 2.2, true),
        (1.5, 2.3, false),
        (1.5, -0.1, false),
        (2.1, 0.1, false),
        (-0.1, 0.005, false),
    ] {
        assert_eq!(fills(&v, &axes, (x, y)), inside, "({x}, {y})");
    }
    assert!(v.has_fill() && v.fill.opacity < 1.0 && !v.has_stroke());
}

#[test]
fn area_below_the_axis_and_reversed_bounds() {
    let axes = axes_item();
    let v: VItem = axes.area(|x| -x * x, 0.0..=2.0).into();
    assert_ratio(surface(&v, &axes).abs(), 8.0 / 3.0, 0.01);
    assert!(fills(&v, &axes, (1.5, -2.2)) && !fills(&v, &axes, (1.5, 0.1)));
    let back: VItem = axes.area(|x| -x * x, 2.0..=0.0).into();
    assert_eq!(v, back);
    // and on both sides of the axis
    let v: VItem = axes.area(|x| x, -1.0..=1.0).into();
    for (x, y, inside) in [
        (0.5, 0.4, true),
        (-0.5, -0.4, true),
        (0.5, -0.1, false),
        (-0.5, 0.1, false),
    ] {
        assert_eq!(fills(&v, &axes, (x, y)), inside, "({x}, {y})");
    }
}

#[test]
fn area_between_curves() {
    let axes = axes_item();
    let v: VItem = axes.area_between(|x| x, SQUARE, 0.0..=1.0).into();
    assert_eq!(v.points[0], *v.points.last().unwrap());
    assert_ratio(surface(&v, &axes).abs(), 1.0 / 6.0, 0.01);
    assert!(fills(&v, &axes, (0.5, 0.4)) && !fills(&v, &axes, (0.5, 0.2)));
    // they cross at 1
    let v: VItem = axes.area_between(|x| x, SQUARE, 0.0..=1.5).into();
    assert!(fills(&v, &axes, (0.5, 0.4)) && fills(&v, &axes, (1.4, 1.7)));
}

#[test]
fn areas_are_cut_where_there_is_no_function() {
    let axes = axes_item();
    // sqrt starts at 0
    let v: VItem = axes.area(|x| x.sqrt(), -1.0..=1.0).into();
    assert_eq!(v.subpath_ranges().len(), 1);
    assert_ratio(surface(&v, &axes).abs(), 2.0 / 3.0, 0.01);
    // each function has its own domain
    let (f, g): (F, F) = (|x| x.sqrt(), |x| -(1.0 - x).sqrt());
    let v: VItem = axes.area_between(f, g, -1.0..=3.0).into();
    assert_eq!(v.subpath_ranges().len(), 1);
    assert_ratio(surface(&v, &axes).abs(), 4.0 / 3.0, 0.01);
    // a jump
    let step: F = |x| if x < 1.0 { 1.0 } else { 2.0 };
    let v: VItem = axes.area(step, 0.0..=2.0).discontinuities([1.0]).into();
    assert_eq!(v.subpath_ranges().len(), 2);
    assert_ratio(surface(&v, &axes).abs(), 3.0, 0.001);
    let v: VItem = axes.area(|_| f32::NAN, 0.0..=2.0).into();
    assert!(v.points.is_empty());
}

#[test]
fn area_options() {
    let axes = axes_item();
    let bounds = (0.0, 2.0);
    let v: VItem = axes.area(SQUARE, bounds).stroke(RED, 3.0).into();
    assert_eq!((v.stroke.paint.color(), v.stroke.width), (RED, 3.0));
    // two edges of n - 1 curves and two sides
    let curves = |v: &VItem| v.points.len() / 4;
    assert_eq!(curves(&v), 2 * 199 + 2);
    let v: VItem = axes.area(SQUARE, bounds).samples(3).into();
    assert_eq!(curves(&v), 2 * 2 + 2);
    // straight between samples: two trapezoids
    let v: VItem = axes.area(SQUARE, bounds).samples(3).smoothing(false).into();
    assert_ratio(surface(&v, &axes).abs(), 3.0, 1e-4);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn area_with_one_sample() {
    let _ = axes_item().area(SQUARE, 0.0..=1.0).samples(1);
}

// ---- Riemann ----

/// Left, right, bottom and top of a rectangle, in coordinates.
fn sides(v: &VItem, axes: &Axes) -> [f32; 4] {
    let (lo, hi) = v.bounding_box().unwrap();
    let ((l, b), (r, t)) = (axes.p2c(lo).unwrap(), axes.p2c(hi).unwrap());
    [l, r, b, t]
}

#[test]
fn riemann_rectangles() {
    let axes = axes_item();
    let bounds = (0.0, 2.0);
    for (side, xs) in [
        (RiemannSide::Left, [0.0, 0.5, 1.0, 1.5]),
        (RiemannSide::Mid, [0.25, 0.75, 1.25, 1.75]),
        (RiemannSide::Right, [0.5, 1.0, 1.5, 2.0]),
    ] {
        let v: VItem = axes.riemann(SQUARE, bounds, 4).side(side).into();
        assert!(v.points.is_empty());
        assert_eq!(v.children.len(), 4);
        for (i, (r, x)) in v.children.iter().zip(xs).enumerate() {
            assert_eq!(r.points[0], *r.points.last().unwrap());
            let left = i as f32 * 0.5;
            let expected = [left, left + 0.5, 0.0, x * x];
            for (a, b) in sides(r, &axes).into_iter().zip(expected) {
                assert!((a - b).abs() < 1e-3, "{side:?}, {i}: {a} is not {b}");
            }
            assert!(r.has_fill() && r.fill.opacity < 1.0 && r.has_stroke());
        }
    }
    // left is the default, and the order of the bounds does not matter
    let v: VItem = axes.riemann(SQUARE, bounds, 4).into();
    let left: VItem = axes
        .riemann(SQUARE, bounds, 4)
        .side(RiemannSide::Left)
        .into();
    let back: VItem = axes.riemann(SQUARE, 2.0..=0.0, 4).into();
    assert_eq!((&v, &v), (&left, &back));
    // the sum goes to the integral
    let v: VItem = axes.riemann(SQUARE, bounds, 200).into();
    let sum: f32 = v.children.iter().map(|r| surface(r, &axes).abs()).sum();
    assert_ratio(sum, 8.0 / 3.0, 0.01);
    // below the axis
    let v: VItem = axes.riemann(|_| -1.0, bounds, 1).into();
    let [_, _, b, t] = sides(&v.children[0], &axes);
    assert!((b + 1.0).abs() < 1e-3 && t.abs() < 1e-3);
}

#[test]
fn riemann_colors() {
    let axes = axes_item();
    let sum = || axes.riemann(SQUARE, 0.0..=2.0, 3);
    let v: VItem = sum().gradient(RED, BLUE).into();
    let colors: Vec<_> = v.children.iter().map(|r| r.fill.paint.color()).collect();
    assert_eq!(colors, [RED, RED.lerp(BLUE, 0.5), BLUE]);
    let v: VItem = sum().fill(GREEN, 0.25).stroke(RED, 3.0).into();
    for r in &v.children {
        assert_eq!((r.fill.paint.color(), r.fill.opacity), (GREEN, 0.25));
        assert_eq!((r.stroke.paint.color(), r.stroke.width), (RED, 3.0));
    }
}

#[test]
fn a_rectangle_without_a_height_is_empty() {
    let axes = axes_item();
    let v: VItem = axes.riemann(|x| 1.0 / x, 0.0..=2.0, 4).into();
    assert_eq!(v.children.len(), 4);
    assert!(v.children[0].points.is_empty() && !v.children[1].points.is_empty());
}

#[test]
#[should_panic(expected = "fernim: ")]
fn no_rectangles() {
    let _ = axes_item().riemann(SQUARE, 0.0..=1.0, 0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn too_many_rectangles() {
    let _ = axes_item().riemann(SQUARE, 0.0..=1.0, usize::MAX);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn area_with_empty_bounds() {
    let _ = axes_item().area(SQUARE, 1.0..=1.0);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn area_with_infinite_bounds() {
    let _ = axes_item().area(SQUARE, 0.0..=f32::INFINITY);
}

// ---- Tangents and secants ----

/// Length of a line and its slope, both on screen.
fn on_screen(v: &VItem) -> (f32, f32) {
    let d = *v.points.last().unwrap() - v.points[0];
    (d.length(), d.y / d.x)
}

fn middle(v: &VItem) -> Vec3 {
    (v.points[0] + *v.points.last().unwrap()) / 2.0
}

#[test]
fn tangent_and_secant() {
    let axes = axes_item();
    let v: VItem = axes.tangent(SQUARE, 1.0).length(2.5).into();
    let (length, slope) = on_screen(&v);
    // 2 in coordinates, where a unit of x is twice one of y
    assert!((length - 2.5).abs() < 1e-4 && (slope - 1.0).abs() < 1e-3);
    assert_close(middle(&v), axes.c2p(1.0, 1.0));

    let v: VItem = axes.secant(SQUARE, 0.0, 2.0).length(3.5).into();
    let (length, slope) = on_screen(&v);
    assert!((length - 3.5).abs() < 1e-4 && (slope - 1.0).abs() < 1e-3);
    assert_close(middle(&v), axes.c2p(1.0, 2.0));
    let back: VItem = axes.secant(SQUARE, 2.0, 0.0).length(3.5).into();
    assert_eq!(v, back);

    // by default it goes 1.5 beyond both points
    let v: VItem = axes.secant(SQUARE, 0.0, 2.0).into();
    let apart = axes.c2p(0.0, 0.0).distance(axes.c2p(2.0, 4.0));
    assert!((on_screen(&v).0 - apart - 3.0).abs() < 1e-3);
    let v: VItem = axes.tangent(SQUARE, 1.0).into();
    assert!((on_screen(&v).0 - 3.0).abs() < 1e-4);

    // a secant through one point is the tangent
    let tangent: VItem = axes.tangent(SQUARE, 1.5).into();
    let secant: VItem = axes.secant(SQUARE, 1.5, 1.5).into();
    assert_eq!(tangent, secant);
    // and gets there without jumps, although the difference is lost to rounding
    let mut gap = 0.1;
    while gap > 1e-7 {
        let v: VItem = axes.secant(SQUARE, 1.5, 1.5 + gap).length(3.0).into();
        let slope = on_screen(&v).1;
        assert!((slope - 1.5).abs() < 0.5 * gap + 1e-3, "{gap}: {slope}");
        gap /= 1.5;
    }
}

#[test]
fn the_slope_is_that_of_the_function() {
    let axes = axes_item();
    let cases: [(F, f32, f32); 3] = [
        (|x| x * x * x, 0.7, 3.0 * 0.49),
        (f32::sin, 0.4, 0.4f32.cos()),
        (f32::exp, 1.0, 1f32.exp()),
    ];
    for (f, x, slope) in cases {
        let [a, b] = ends(&axes.tangent(f, x).into(), &axes);
        assert_ratio((b.1 - a.1) / (b.0 - a.0), slope, 5e-4);
    }
}

#[test]
fn tangent_on_rotated_axes() {
    let mut axes = axes_item();
    axes.root_mut().rotate_about(1.0, ORIGIN);
    let v: VItem = axes.tangent(SQUARE, 1.0).length(2.0).into();
    let [a, b] = ends(&v, &axes);
    assert!(((b.1 - a.1) / (b.0 - a.0) - 2.0).abs() < 1e-3);
    assert!((on_screen(&v).0 - 2.0).abs() < 1e-4);
}

#[test]
fn tangent_in_a_narrow_range() {
    let axes = axes_item().x_range(1.0..=1.0001, 0.0001);
    let v: VItem = axes.tangent(|x| x * 1000.0, 1.00005).into();
    let [a, b] = ends(&v, &axes);
    assert_ratio((b.1 - a.1) / (b.0 - a.0), 1000.0, 0.02);
}

#[test]
fn tangent_at_the_edge_of_the_domain() {
    let axes = axes_item();
    // only one side has values
    let f: F = |x| if x < 0.0 { f32::NAN } else { x };
    let v: VItem = axes.tangent(f, 0.0).into();
    assert!((on_screen(&v).1 - 0.5).abs() < 1e-3);
    // nothing to touch
    for v in [
        axes.tangent(|x| x.ln(), -1.0),
        axes.secant(|x| x.ln(), -1.0, 1.0),
        axes.tangent(SQUARE, f32::NAN),
    ] {
        assert!(VItem::from(v).points.is_empty());
    }
}

#[test]
#[should_panic(expected = "fernim: ")]
fn tangent_without_length() {
    let _ = axes_item().tangent(SQUARE, 0.0).length(0.0);
}

// ---- Lines to the axes ----

#[test]
fn lines_to_the_axes() {
    let axes = axes_item();
    let v: VItem = axes.vertical_line(2.0, 3.0).stroke(RED, 1.5).into();
    assert_ends(&v, &axes, [(2.0, 3.0), (2.0, 0.0)]);
    assert_eq!((v.stroke.paint.color(), v.stroke.width), (RED, 1.5));
    let v: VItem = axes.horizontal_line(2.0, 3.0).into();
    assert_ends(&v, &axes, [(2.0, 3.0), (0.0, 3.0)]);

    // the axes are at the ends nearest to 0
    let axes = axes.x_range(1.0..=5.0, 1.0).y_range(-6.0..=-1.0, 1.0);
    let v: VItem = axes.vertical_line(2.0, -3.0).into();
    assert_ends(&v, &axes, [(2.0, -3.0), (2.0, -1.0)]);
    let v: VItem = axes.horizontal_line(2.0, -3.0).into();
    assert_ends(&v, &axes, [(2.0, -3.0), (1.0, -3.0)]);

    let v: VItem = axes.vertical_line(2.0, f32::NAN).dashed().into();
    assert!(v.points.is_empty());
}

#[test]
fn dashed_lines() {
    let axes = axes_item();
    let v: VItem = axes.vertical_line(2.0, 3.0).dashed().into();
    // 3 units on screen with a dash every 0.2
    let dashes = v.subpath_ranges();
    assert_eq!(dashes.len(), 15);
    assert_eq!(v.points[0], axes.c2p(2.0, 3.0));
    for r in dashes {
        let (a, b) = (v.points[r.start], v.points[r.end - 1]);
        assert!((a.y - b.y - 0.1).abs() < 1e-3 && (a.x - b.x).abs() < 1e-4);
    }
    // an empty dash at the foot would blink as the line grows
    for y in [1.4, 1.6000001, 2.6, 2.8000002, 3.0001] {
        let v: VItem = axes.vertical_line(2.0, y).dashed().into();
        let dash = |r: std::ops::Range<usize>| v.points[r.start] - v.points[r.end - 1];
        let shortest = v.subpath_ranges().into_iter().map(|r| dash(r).length());
        assert!(shortest.fold(f32::MAX, f32::min) > 1.9e-4, "{y}");
    }
    // from very far, or on the axis
    let v: VItem = axes.vertical_line(2.0, 1e30).dashed().into();
    assert!(all_finite(&v) && v.points.len() < 10_000);
    let v: VItem = axes.vertical_line(2.0, 0.0).dashed().into();
    assert_eq!(v.points, [axes.c2p(2.0, 0.0); 4]);
}

// ---- Following ----

type Attached = fn(&mut Scene, Handle<Axes>) -> Handle<Graph>;
type Loose = fn(&Axes) -> VItem;

/// Each shape that is drawn again, attached and loose.
fn shapes() -> [(&'static str, Attached, Loose); 6] {
    [
        (
            "area",
            |sc, axes| sc.add(axes.area(SQUARE, 0.0..=2.0)),
            |axes| axes.area(SQUARE, 0.0..=2.0).into(),
        ),
        (
            "area between",
            |sc, axes| sc.add(axes.area_between(SQUARE, |x| x, 0.0..=2.0)),
            |axes| axes.area_between(SQUARE, |x| x, 0.0..=2.0).into(),
        ),
        (
            "riemann",
            |sc, axes| sc.add(axes.riemann(SQUARE, 0.5..=2.0, 5)),
            |axes| axes.riemann(SQUARE, 0.5..=2.0, 5).into(),
        ),
        (
            "vertical",
            |sc, axes| sc.add(axes.vertical_line(2.0, 3.0)),
            |axes| axes.vertical_line(2.0, 3.0).into(),
        ),
        (
            "horizontal",
            |sc, axes| sc.add(axes.horizontal_line(2.0, 3.0)),
            |axes| axes.horizontal_line(2.0, 3.0).into(),
        ),
        (
            "dashed",
            |sc, axes| sc.add(axes.vertical_line(2.0, 3.0).dashed()),
            |axes| axes.vertical_line(2.0, 3.0).dashed().into(),
        ),
    ]
}

#[test]
fn they_follow_the_axes() {
    for (name, attached, loose) in shapes() {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        assert_eq!(sc.get(h).root(), &loose(sc.get(axes)), "{name}");
        // the x axis goes to the bottom of the box, and the y axis to the left
        sc.play(axes.anim().x_range(0.5..=4.5, 1.0).y_range(1.0..=9.0, 2.0));
        // and to the other sides, while the axes move
        let range = axes.anim().x_range(-5.0..=-1.0, 1.0);
        sc.play(range.y_range(-6.0..=-2.0, 1.0).shift(UP).rotate(0.5));
        sc.play(axes.anim().x_range(-1.0..=3.0, 1.0).scale(0.5));
        sc.play(axes.anim().y_range(-1.0..=4.0, 1.0));
        assert_same(sc.get(h).root(), &loose(sc.get(axes)));
        let tl = sc.finish();
        for i in 0..=80 {
            let t = i as f32 / 20.0;
            let (v, now) = (tl.eval_item(h, t).unwrap(), tl.eval_item(axes, t).unwrap());
            assert_same(v.root(), &loose(&now));
        }
    }
}

/// Areas, rectangles and lines end on the x axis when it is not at 0, both if
/// they are made there and if it has moved.
#[test]
fn they_end_on_the_axis() {
    let below: F = |x| -x * x;
    for (y, f) in [((1.0, 6.0), SQUARE), ((-6.0, -1.0), below)] {
        // the axis is at 1 or at -1
        let base = f(1.0);
        for moved in [false, true] {
            let mut sc = scene();
            let axes = if moved {
                axes_item()
            } else {
                axes_item().y_range(y.0..=y.1, 1.0)
            };
            let axes = sc.add(axes);
            let area = sc.add(axes.area(f, 1.0..=2.0));
            let sum = sc.add(axes.riemann(f, 1.0..=2.0, 4).side(RiemannSide::Right));
            let line = sc.add(axes.vertical_line(2.0, f(2.0)));
            if moved {
                sc.play(axes.anim().y_range(y.0..=y.1, 1.0));
            }
            let now = sc.get(axes);
            // the integral of x² - 1
            let area = surface(sc.get(area).root(), now).abs();
            assert_ratio(area, 4.0 / 3.0, 0.01);
            for (i, r) in sc.get(sum).root().children.iter().enumerate() {
                let height = f(1.0 + (i + 1) as f32 / 4.0);
                let [_, _, b, t] = sides(r, now);
                assert!((b - base.min(height)).abs() < 1e-3, "{b}");
                assert!((t - base.max(height)).abs() < 1e-3, "{t}");
            }
            let expected = [(2.0, f(2.0)), (2.0, base)];
            assert_ends(sc.get(line).root(), now, expected);
        }
    }
}

#[test]
fn tangents_and_secants_follow() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let tangent = sc.add(axes.tangent(SQUARE, 1.0).length(2.0));
    let secant = sc.add(axes.secant(SQUARE, 0.0, 2.0));
    let before = ends(sc.get(tangent).root(), sc.get(axes));
    let zoom = axes
        .anim()
        .x_range(-2.0..=6.0, 1.0)
        .y_range(1.0..=21.0, 5.0);
    sc.play(zoom);
    let now = sc.get(axes);
    // the same coordinates as before, so that it is as long as the axes make it
    assert_ends(sc.get(tangent).root(), now, before);
    for (h, x, y) in [(tangent, 1.0, 1.0), (secant, 1.0, 2.0)] {
        let v = sc.get(h).root();
        assert_close(middle(v), now.c2p(x, y));
        let [a, b] = ends(v, now);
        assert!(((b.1 - a.1) / (b.0 - a.0) - 2.0).abs() < 1e-2);
    }
}

#[test]
fn own_edits_are_kept() {
    for (name, attached, loose) in shapes() {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        sc.play(h.anim().color(RED).shift(UP));
        sc.set(h, |g| {
            g.root_mut().fill(GREEN, 0.7).stroke(YELLOW, 6.0);
        });
        sc.play(axes.anim().x_range(1.0..=5.0, 1.0).y_range(1.0..=6.0, 1.0));
        let mut expected = loose(sc.get(axes));
        expected.root_mut().shift(UP);
        let v = sc.get(h).root();
        assert_same(v, &expected);
        for m in v.family() {
            assert_eq!(
                (m.fill.paint.color(), m.fill.opacity),
                (GREEN, 0.7),
                "{name}"
            );
            assert_eq!((m.stroke.paint.color(), m.stroke.width), (YELLOW, 6.0));
        }
    }
}

#[test]
fn edits_after_a_change_of_range_start_from_what_is_seen() {
    for (name, attached, loose) in shapes() {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        let range = axes.anim().x_range(1.0..=5.0, 1.0).y_range(1.0..=6.0, 1.0);
        let turn = h.anim().rotate(0.3).rate(linear).boxed();
        sc.play(Succession::new(vec![range.boxed(), turn]));
        let tl = sc.finish();
        let seen = loose(&tl.eval_item(axes, 1.0).unwrap());
        for t in [1.0, 1.02] {
            let v = tl.eval_item(h, t).unwrap();
            let pairs = v.root().family().into_iter().zip(seen.family());
            for (a, b) in pairs.filter(|(_, b)| !b.points.is_empty()) {
                let marks = |v: &VItem| {
                    let ends = [v.points[0], *v.points.last().unwrap()];
                    [ends[0], ends[1], v.top(), v.bottom(), v.left()]
                };
                for (p, q) in marks(a).into_iter().zip(marks(b)) {
                    assert!((p - q).length() < 0.06, "{name}: {q} jumps to {p}");
                }
            }
        }
    }
}

#[test]
fn gradient_survives_a_change_of_range() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let sum = sc.add(axes.riemann(SQUARE, 0.0..=2.0, 3).gradient(RED, BLUE));
    sc.play(axes.anim().y_range(1.0..=6.0, 1.0));
    let colors = sc
        .get(sum)
        .root()
        .children
        .iter()
        .map(|r| r.fill.paint.color());
    let expected = [RED, RED.lerp(BLUE, 0.5), BLUE];
    assert_eq!(colors.collect::<Vec<_>>(), expected);
}

#[test]
fn a_change_of_range_while_they_are_drawn() {
    for (name, attached, loose) in shapes() {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        let range = axes.anim().y_range(1.0..=6.0, 1.0).x_range(1.0..=5.0, 1.0);
        sc.play((Create::new(h), range));
        let tl = sc.finish();
        for i in 1..20 {
            let v = tl.eval_item(h, i as f32 / 20.0).unwrap();
            let now = tl.eval_item(axes, i as f32 / 20.0).unwrap();
            let whole = loose(&now);
            assert!(all_finite(v.root()));
            for (a, b) in v.root().family().iter().zip(whole.family()) {
                // all but the curve that is cut are where they will be, which
                // near the axis is not where stretching takes them
                assert!(a.points.len() <= b.points.len(), "{name}");
                let uncut = a.points.len().saturating_sub(3);
                for (p, q) in a.points[..uncut].iter().zip(&b.points) {
                    assert_close(*p, *q);
                }
            }
        }
    }
}

/// Straight lines of one curve, for which half a line, moved, is the same as
/// the line scaled by 0.5.
fn straight() -> [(&'static str, Attached, Loose); 5] {
    [
        (
            "tangent",
            |sc, axes| sc.add(axes.tangent(SQUARE, 1.0)),
            |axes| axes.tangent(SQUARE, 1.0).into(),
        ),
        (
            "secant",
            |sc, axes| sc.add(axes.secant(SQUARE, 0.0, 1.0)),
            |axes| axes.secant(SQUARE, 0.0, 1.0).into(),
        ),
        (
            "vertical",
            |sc, axes| sc.add(axes.vertical_line(2.0, 3.0)),
            |axes| axes.vertical_line(2.0, 3.0).into(),
        ),
        (
            "horizontal",
            |sc, axes| sc.add(axes.horizontal_line(2.0, 3.0)),
            |axes| axes.horizontal_line(2.0, 3.0).into(),
        ),
        (
            "plot",
            |sc, axes| sc.add(axes.plot(|x| x).samples(2).smoothing(false)),
            |axes| axes.plot(|x| x).samples(2).smoothing(false).into(),
        ),
    ]
}

#[test]
fn scaled_lines_only_stretch() {
    for (name, attached, _) in straight() {
        for attach_later in [false, true] {
            let mut sc = scene();
            let axes = sc.add(axes_item());
            let h = attached(&mut sc, axes);
            if attach_later {
                sc.detach(h);
            }
            sc.play(h.anim().scale(0.5));
            if attach_later {
                sc.attach(h, axes);
            }
            let before = ends(sc.get(h).root(), sc.get(axes));
            sc.play(axes.anim().x_range(1.0..=5.0, 1.0).y_range(1.0..=6.0, 1.0));
            let after = ends(sc.get(h).root(), sc.get(axes));
            for (a, b) in after.into_iter().zip(before) {
                let far = (a.0 - b.0).abs().max((a.1 - b.1).abs());
                assert!(far < 1e-3, "{name}: {a:?} is not {b:?}");
            }
        }
    }
}

/// `edit` makes the line shorter, which is not to draw a part of it.
#[track_caller]
fn assert_only_stretched_after(edit: impl Fn(Handle<Axes>, Handle<Graph>) -> AnimBuilder<Graph>) {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let line = sc.add(axes.vertical_line(2.0, 3.0));
    sc.play(edit(axes, line));
    let before = ends(sc.get(line).root(), sc.get(axes));
    // twice: what the first change leaves is still an edited line
    for y in [1.0, 2.0] {
        sc.play(axes.anim().y_range(y..=5.0 + y, 1.0));
        assert_ends(sc.get(line).root(), sc.get(axes), before);
    }
}

#[test]
fn a_shortened_line_only_stretches() {
    assert_only_stretched_after(|axes, l| l.anim().put_end_on(axes.at(2.0, 1.0)));
    assert_only_stretched_after(|axes, l| l.anim().put_start_on(axes.at(2.0, 1.0)));
    assert_only_stretched_after(|_, l| l.anim().scale(0.5).shift(UP));
    assert_only_stretched_after(|_, l| l.anim().scale(0.5).shift(UP * 0.75));
}

/// The other changes of range, which do not draw the line again, keep what is
/// known of it.
#[test]
fn a_line_is_known_after_it_is_stretched() {
    for (_, attached, loose) in straight().into_iter().skip(2) {
        for by in [ORIGIN, UP] {
            let mut sc = scene();
            let axes = sc.add(axes_item());
            let h = attached(&mut sc, axes);
            sc.play(h.anim().shift(by));
            sc.play(axes.anim().y_range(-2.0..=3.0, 1.0));
            sc.play(axes.anim().shift(RIGHT).rotate(0.2));
            sc.play(axes.anim().rotate(-0.2));
            sc.play(axes.anim().x_range(1.0..=5.0, 1.0).y_range(1.0..=6.0, 1.0));
            let mut expected = loose(sc.get(axes));
            expected.root_mut().shift(by);
            for (p, q) in sc.get(h).root().points.iter().zip(&expected.points) {
                assert_close(*p, *q);
            }
        }
    }
}

/// Shortened when its axis has moved away, it goes through what it was before.
#[test]
fn a_line_shortened_after_its_axis_moves_away() {
    let mut sc = scene();
    let axes = sc.add(axes_item().y_range(1.0..=6.0, 1.0));
    let line = sc.add(axes.vertical_line(2.0, 4.0));
    let end = line.anim().put_end_on(axes.at(2.0, 2.0)).rate(linear);
    let range = axes.anim().y_range(-1.0..=4.0, 1.0);
    sc.play(Succession::new(vec![range.boxed(), end.boxed()]));
    sc.wait(0.5);
    let tl = sc.finish();
    let now = tl.eval_item(axes, 1.0).unwrap();
    for i in 0..=125 {
        let t = i as f32 / 100.0;
        let v = tl.eval_item(line, 1.0 + t).unwrap();
        let foot = 2.0 * t.min(1.0);
        assert_ends(v.root(), &now, [(2.0, 4.0), (2.0, foot)]);
    }
}

#[test]
fn areas_reach_a_pole_out_of_the_frame() {
    let axes = axes_item();
    let fs: [F; 3] = [|x| 1.0 / x, |x| 1.0 / (x * x), |x| 1.0 / x.sqrt()];
    for f in fs {
        let v: VItem = axes.area(f, 0.0..=1.0).into();
        assert!(v.top().y > 100.0, "{}", v.top().y);
        assert!((v.left().x - axes.c2p(0.0, 0.0).x).abs() < 1e-3);
    }
}

#[test]
fn half_drawn_lines_are_cut_in_proportion() {
    let shifts = [ORIGIN, UP];
    for ((name, attached, loose), by) in straight()
        .into_iter()
        .flat_map(|s| shifts.map(|by| (s, by)))
    {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        sc.set(h, |g| {
            g.root_mut().shift(by);
        });
        // the height of a unit does not change, so the shift is always `by`
        let range = axes.anim().x_range(1.0..=5.0, 1.0).y_range(1.0..=6.0, 1.0);
        sc.play((Create::new(h).rate(linear), range));
        let tl = sc.finish();
        for i in 1..20 {
            let t = i as f32 / 20.0;
            let now = tl.eval_item(axes, t).unwrap();
            let v = tl.eval_item(h, t).unwrap().root().clone();
            // a tangent is only stretched, so its length is not that of a new one
            let [a, b] = if matches!(name, "tangent" | "secant") {
                let start = tl.eval_item(axes, 0.0).unwrap();
                ends(&loose(&start), &start).map(|(x, y)| now.c2p(x, y))
            } else {
                let whole = loose(&now);
                [whole.points[0], whole.points[3]]
            };
            let [a, b] = [a + by, b + by];
            assert_close(v.points[0], a);
            let part = (v.points[3] - a).length() / (b - a).length();
            assert!((part - t).abs() < 2e-3, "{name}: {part} is not {t}");
        }
    }
}

#[test]
fn they_grow_with_the_axes() {
    for (name, attached, loose) in shapes() {
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let h = attached(&mut sc, axes);
        sc.play(GrowFromCenter::new(axes));
        assert_same(sc.get(h).root(), &loose(sc.get(axes)));
        sc.play(axes.anim().scale(0.0));
        let tl = sc.finish();
        for i in 0..=40 {
            let v = tl.eval_item(h, i as f32 / 20.0).unwrap();
            assert!(all_finite(v.root()), "{name}");
        }
        let end = tl.eval_item(h, 2.0).unwrap();
        assert!(end.root().width() < 1e-3 && end.root().height() < 1e-3);
    }
}

#[test]
fn moving_tangent() {
    let mut sc = scene();
    let axes = sc.add(axes_item());
    let x = sc.add(ValueTracker::new(-0.5));
    let line = sc.add(VItem::empty());
    sc.always_redraw(line, move |cx| {
        let x = cx.value(x);
        cx.get(axes)
            .tangent(SQUARE, x)
            .length(2.0)
            .stroke(YELLOW, 3.0)
    });
    sc.play(x.anim().value(1.5).rate(linear));
    let tl = sc.finish();
    let axes = tl.eval_item(axes, 0.0).unwrap();
    for i in 0..=10 {
        let v = tl.eval_item(line, i as f32 / 10.0).unwrap();
        let x = -0.5 + 0.2 * i as f32;
        assert_close(middle(&v), axes.c2p(x, x * x));
        let (length, slope) = on_screen(&v);
        assert!((length - 2.0).abs() < 1e-3 && (slope - x).abs() < 1e-3);
        assert_eq!((v.stroke.paint.color(), v.stroke.width), (YELLOW, 3.0));
    }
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
        let mut sc = scene();
        let axes = sc.add(axes_item());
        let all = [
            sc.add(axes.area(f, -1.0..=1.0)),
            sc.add(axes.area_between(f, |x| x, -1.0..=1.0)),
            sc.add(axes.riemann(f, -1.0..=1.0, 4)),
            sc.add(axes.tangent(f, 0.0)),
            sc.add(axes.tangent(f, 0.5)),
            sc.add(axes.secant(f, -1.0, 1.0)),
            sc.add(axes.vertical_line(1.0, f(1.0)).dashed()),
            sc.add(axes.horizontal_line(f(1.0), 1.0)),
        ];
        sc.play(axes.anim().y_range(1.0..=2.0, 1.0).scale(3.0));
        let tl = sc.finish();
        for h in all {
            for i in 0..=5 {
                let v = tl.eval_item(h, i as f32 / 5.0).unwrap();
                assert!(all_finite(v.root()));
            }
        }
    }
}
