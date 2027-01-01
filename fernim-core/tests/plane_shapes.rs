//! Areas, tangents and fields on a `PolarPlane` and a `ComplexPlane`.

use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The plane with a unit of the scene for each one of `r`.
fn polar() -> PolarPlane {
    PolarPlane().radius(3.0).size(6.0)
}

fn near(p: Vec3, q: Vec3) -> bool {
    p.distance(q) < 2e-3
}

/// What the outline of an item has inside, counting each turn, by Green's formula.
fn area(v: &VItem) -> f32 {
    let of_part = |range: std::ops::Range<usize>| {
        let mut points = Vec::new();
        for curve in v.points[range].chunks_exact(4) {
            let at = |t: f32| {
                let s = 1.0 - t;
                let [a, b, c, d] = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                curve[0] * a + curve[1] * b + curve[2] * c + curve[3] * d
            };
            points.extend((0..64).map(|i| at(i as f32 / 64.0)));
        }
        let next = points.iter().cycle().skip(1);
        let pairs = points.iter().zip(next);
        pairs.map(|(p, q)| p.x * q.y - p.y * q.x).sum::<f32>() / 2.0
    };
    let own: f32 = v.subpath_ranges().into_iter().map(of_part).sum();
    own + v.children.iter().map(area).sum::<f32>()
}

fn drawn(graph: impl Into<VItem>) -> VItem {
    graph.into()
}

/// The direction of a line, from 0 to half a turn.
fn slant(v: &VItem) -> f32 {
    let way = v.points[3] - v.points[0];
    way.y.atan2(way.x).rem_euclid(PI)
}

fn is_angle(a: f32, b: f32) -> bool {
    let off = (a - b).rem_euclid(PI);
    off.min(PI - off) < 2e-3
}

#[test]
fn an_area_is_what_the_ray_sweeps() {
    let plane = polar();
    let whole = drawn(plane.area(|_| 1.0, 0.0..=TAU));
    assert!((area(&whole) - PI).abs() < 1e-3, "{}", area(&whole));
    let quarter = drawn(plane.area(|_| 2.0, 0.0..=PI / 2.0));
    assert!((area(&quarter) - PI).abs() < 1e-3);
    // the cardioid, of area 3π/2, and a petal of a rose, of π/12
    let heart = drawn(plane.area(|a| 1.0 + a.cos(), 0.0..=TAU));
    assert!((area(&heart) - 1.5 * PI).abs() < 2e-3);
    let petal = drawn(plane.area(|a| (3.0 * a).cos(), -PI / 6.0..=PI / 6.0));
    assert!((area(&petal) - PI / 12.0).abs() < 1e-3);
    // the bounds can come in any order
    let back = drawn(plane.area(|_| 2.0, (PI / 2.0, 0.0)));
    assert!((area(&back) - PI).abs() < 1e-3);
}

#[test]
fn a_negative_r_is_on_the_other_side() {
    let v = drawn(polar().area(|_| -2.0, 0.0..=PI / 2.0));
    assert!((area(&v) - PI).abs() < 1e-3);
    assert!(near(v.left(), Vec3::new(-2.0, -1.0, 0.0)));
    assert!(v.points.iter().all(|p| p.x < 1e-3 && p.y < 1e-3));
}

#[test]
fn a_whole_turn_has_no_seam() {
    let plane = polar();
    let circle = drawn(plane.area(|_| 1.0, 0.0..=TAU));
    assert_eq!(circle.subpath_ranges().len(), 1);
    let on_it = |p: &Vec3, r: f32| (p.length() - r).abs() < 2e-3;
    assert!(circle.points.iter().all(|p| on_it(p, 1.0)));
    let ring = drawn(plane.area_between(|_| 2.0, |_| 1.0, 0.0..=TAU));
    assert_eq!(ring.subpath_ranges().len(), 2);
    assert!(ring.points.iter().all(|p| on_it(p, 1.0) || on_it(p, 2.0)));
    assert!((area(&ring) - 3.0 * PI).abs() < 3e-3);
    // a part of it is one shape with its two sides
    let part = drawn(plane.area_between(|_| 2.0, |_| 1.0, 0.0..=PI));
    assert_eq!(part.subpath_ranges().len(), 1);
    assert!((area(&part) - 1.5 * PI).abs() < 2e-3);
}

#[test]
fn nothing_is_filled_where_there_is_no_curve() {
    let plane = polar();
    let half = |a: f32| if a < PI { 1.0 } else { f32::NAN };
    let v = drawn(plane.area(half, 0.0..=TAU));
    assert!((area(&v) - PI / 2.0).abs() < 2e-2, "{}", area(&v));
    let none = drawn(plane.area(|_| f32::NAN, 0.0..=TAU));
    assert!(none.points.is_empty());
}

#[test]
fn riemann_has_sectors() {
    let plane = polar();
    let v = drawn(plane.riemann(|_| 2.0, 0.0..=PI, 5));
    assert_eq!(v.children.len(), 5);
    assert!((area(&v) - 2.0 * PI).abs() < 1e-3);
    for (i, sector) in v.children.iter().enumerate() {
        assert!((area(sector) - 2.0 * PI / 5.0).abs() < 1e-3, "{i}");
        assert!(near(sector.points[0], ORIGIN));
    }
    // more of them are nearer to the area
    let off = |n| {
        let side = RiemannSide::Mid;
        let all = plane.riemann(|a| 1.0 + a.cos(), 0.0..=PI, n).side(side);
        (area(&drawn(all)) - 0.75 * PI).abs()
    };
    assert!(off(3) < 0.2 && off(40) < 2e-3, "{} {}", off(3), off(40));
    let left = drawn(plane.riemann(|a| a, 0.0..=2.0, 2));
    assert!(area(&left.children[0]).abs() < 1e-4); // r = 0
    assert!((area(&left.children[1]) - 0.5).abs() < 1e-3);
}

#[test]
fn a_tangent_touches_the_curve_that_is_seen() {
    let plane = polar();
    // that of a circle is across the ray
    for i in 0..12 {
        let angle = i as f32 * TAU / 12.0;
        let v = drawn(plane.tangent(|_| 2.0, angle).length(1.0));
        assert!(near(v.center(), plane.c2p(2.0, angle)));
        assert!(is_angle(slant(&v), angle + PI / 2.0), "{i}");
        assert!((v.points[0].distance(v.points[3]) - 1.0).abs() < 1e-3);
    }
    // r = 1 / cos(angle) is the line x = 1
    let v = drawn(plane.tangent(|a| 1.0 / a.cos(), 0.7));
    assert!(v.points.iter().all(|p| (p.x - 1.0).abs() < 1e-3));
    // the cardioid: a horizontal one at 60 degrees
    let v = drawn(plane.tangent(|a| 1.0 + a.cos(), PI / 3.0));
    assert!(is_angle(slant(&v), 0.0));
}

#[test]
fn through_the_center_it_is_the_ray() {
    let plane = polar();
    // the tip of a cardioid, and around it
    for angle in [PI, PI + 1e-3, PI - 2e-3, PI + 5e-3] {
        let v = drawn(plane.tangent(|a| 1.0 + a.cos(), angle));
        let off = slant(&v).min(PI - slant(&v));
        assert!(off < 0.02, "{angle}: {off}");
    }
    let rose = drawn(plane.tangent(|a| 2.0 * (2.0 * a).cos(), PI / 4.0));
    assert!(near(rose.center(), ORIGIN));
    assert!(is_angle(slant(&rose), PI / 4.0));
    let other = drawn(plane.tangent(|a| 2.0 * (2.0 * a).cos(), 3.0 * PI / 4.0));
    assert!(is_angle(slant(&other), 3.0 * PI / 4.0));
}

#[test]
fn a_secant_goes_through_both_points() {
    let plane = polar();
    let v = drawn(plane.secant(|_| 2.0, 0.0, PI / 2.0));
    assert!(near(v.center(), Vec3::new(1.0, 1.0, 0.0)));
    assert!(is_angle(slant(&v), 3.0 * PI / 4.0));
    let long = 8f32.sqrt() + 3.0;
    assert!((v.points[0].distance(v.points[3]) - long).abs() < 1e-3);
    // the same place after a turn, or the same angle: the tangent
    for other in [TAU, 0.0, 1e-4] {
        let v = drawn(plane.secant(|_| 2.0, 0.0, other));
        assert!(near(v.center(), RIGHT * 2.0));
        assert!(is_angle(slant(&v), PI / 2.0), "{other}");
    }
}

#[test]
fn the_shapes_follow_the_polar_plane() {
    let mut sc = scene();
    let plane = polar().on(&mut sc);
    let heart = |a: f32| 1.0 + a.cos();
    let inside = plane.area(heart, 0.0..=TAU).on(&mut sc);
    let sum = plane.riemann(heart, 0.0..=PI, 6).on(&mut sc);
    let line = plane.tangent(heart, 1.0).on(&mut sc);
    sc.play(plane.anim().radius(6.0).shift(RIGHT));
    let quarter = 0.25 * 1.5 * PI;
    assert!((area(sc.get(inside).root()) - quarter).abs() < 2e-3);
    assert_eq!(sc.get(sum).root().children.len(), 6);
    let at = sc.get(plane).c2p(heart(1.0), 1.0);
    assert!(near(sc.get(line).root().center(), at));
}

#[test]
fn text_gives_the_same_shapes() {
    let plane = polar();
    let (f, g) = ("1 + cos(x)", "0.5");
    let (ff, gg) = (|a: f32| 1.0 + a.cos(), |_: f32| 0.5);
    let pairs = [
        (
            drawn(plane.area_expr(f, 0.0..=2.0)),
            drawn(plane.area(ff, 0.0..=2.0)),
        ),
        (
            drawn(plane.area_between_expr(f, g, 0.0..=2.0)),
            drawn(plane.area_between(ff, gg, 0.0..=2.0)),
        ),
        (
            drawn(plane.riemann_expr(f, 0.0..=2.0, 4)),
            drawn(plane.riemann(ff, 0.0..=2.0, 4)),
        ),
        (
            drawn(plane.tangent_expr(f, 1.0)),
            drawn(plane.tangent(ff, 1.0)),
        ),
        (
            drawn(plane.secant_expr(f, 1.0, 2.0)),
            drawn(plane.secant(ff, 1.0, 2.0)),
        ),
    ];
    for (i, (a, b)) in pairs.iter().enumerate() {
        assert!(!a.points.is_empty() || !a.children.is_empty(), "{i}");
        let all = |v: &VItem| -> Vec<Vec3> {
            let inner = v.children.iter().flat_map(|c| c.points.clone());
            v.points.iter().copied().chain(inner).collect()
        };
        let (a, b) = (all(a), all(b));
        assert_eq!(a.len(), b.len(), "{i}");
        assert!(a.iter().zip(&b).all(|(p, q)| near(*p, *q)), "{i}");
    }
}

#[test]
fn a_path_of_numbers_has_tangents() {
    let plane = ComplexPlane();
    let circle = |t: f32| Complex::polar(2.0, t);
    for t in [0.0, 1.0, 4.0, 40.0] {
        let v = drawn(plane.tangent(circle, t));
        assert!(near(v.center(), plane.c2p(circle(t))));
        assert!(is_angle(slant(&v), t + PI / 2.0), "{t}");
    }
    // z² doubles the angles at 0 and keeps them elsewhere
    let image = |t: f32| (Complex::new(1.0, 0.0) + t * Complex::I).powi(2);
    assert!(is_angle(slant(&drawn(plane.tangent(image, 0.0))), PI / 2.0));
    let v = drawn(plane.secant(circle, 0.0, PI / 2.0));
    assert!(near(v.center(), Vec3::new(1.0, 1.0, 0.0)));
    let v = drawn(plane.secant(circle, 0.0, TAU));
    assert!(is_angle(slant(&v), PI / 2.0));
}

#[test]
fn a_number_has_its_two_parts() {
    let mut sc = scene();
    let plane = ComplexPlane().on(&mut sc);
    let z = Complex::new(3.0, -2.0);
    let im = plane.vertical_line(z).on(&mut sc);
    let re = plane.horizontal_line(z).dashed().on(&mut sc);
    sc.play(plane.anim().shift(UP));
    let (im, re) = (sc.get(im), sc.get(re));
    assert!((im.root().height() - 2.0).abs() < 1e-3);
    assert!(near(im.root().top(), Vec3::new(3.0, 1.0, 0.0)));
    assert!(near(re.root().right(), Vec3::new(3.0, -1.0, 0.0)));
    let real = drawn(ComplexPlane().horizontal_line(2.0));
    assert!((real.width() - 2.0).abs() < 1e-3);
}

/// The middle of each arrow that is seen, and where it goes.
fn arrows(v: &VItem) -> Vec<(Vec3, Vec3)> {
    let seen = v.children.iter().filter(|a| !a.points.is_empty());
    // the back of the shaft has two corners, and the tip is the fifth
    let ends = seen.map(|a| ((a.points[0] + a.points[4]) / 2.0, a.points[16]));
    ends.map(|(a, b)| ((a + b) / 2.0, b - a)).collect()
}

#[test]
fn a_polar_field_goes_out_and_along() {
    let plane = polar();
    let out = arrows(&drawn(plane.vector_field(|r, _| (r, 0.0))));
    assert!(out.len() > 50);
    for (at, way) in &out {
        assert!(at.length() < 3.01, "{at}"); // none is out of the circle
        assert!(at.normalize().dot(way.normalize()) > 0.999, "{at}: {way}");
    }
    let around = arrows(&drawn(plane.vector_field(|_, _| (0.0, 1.0))));
    for (at, way) in &around {
        let across = Vec3::new(-at.y, at.x, 0.0).normalize();
        assert!(across.dot(way.normalize()) > 0.999, "{at}: {way}");
    }
    // of the same magnitude everywhere, so all as long
    let longs: Vec<f32> = around.iter().map(|a| a.1.length()).collect();
    let (min, max) = longs
        .iter()
        .fold((9.0_f32, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
    assert!(max - min < 1e-3, "{min} {max}");
}

#[test]
fn the_center_has_an_arrow_if_the_field_has_one_there() {
    let plane = polar();
    let at_center = |f: fn(f32, f32) -> (f32, f32)| {
        let v = drawn(plane.vector_field(f).count([3, 3]));
        arrows(&v).into_iter().find(|a| a.0.length() < 0.2)
    };
    // to the right everywhere
    let (_, way) = at_center(|_, a| (a.cos(), -a.sin())).unwrap();
    assert!(way.normalize().dot(RIGHT) > 0.999);
    assert!(at_center(|_, _| (1.0, 0.0)).is_none());
    assert!(at_center(|r, _| (1.0 / (r * r), 0.0)).is_none());
}

#[test]
fn a_polar_field_follows_its_plane() {
    let mut sc = scene();
    let plane = polar().on(&mut sc);
    let field = plane.vector_field(|r, _| (0.0, r)).on(&mut sc);
    let before = sc.get(field).root().children.len();
    sc.play(plane.anim().radius(1.0).shift(RIGHT));
    let root = sc.get(field).root().clone();
    assert_eq!(root.children.len(), before);
    for (at, way) in arrows(&root) {
        let at = at - RIGHT;
        assert!(at.length() < 3.01);
        assert!(at.normalize_or_zero().dot(way.normalize()).abs() < 1e-2);
    }
}

#[test]
fn polar_lines_are_those_of_the_field() {
    let plane = polar();
    let lines = drawn(plane.stream_lines(|r, _| (0.0, r)));
    assert!(lines.children.len() > 3);
    for line in &lines.children {
        let r = line.points[0].length();
        assert!(r < 3.01);
        let off = line.points.iter().map(|p| (p.length() - r).abs());
        assert!(off.fold(0.0, f32::max) < 1e-2, "a circle of {r}");
    }
    for line in drawn(plane.stream_lines(|_, _| (1.0, 0.0))).children {
        let way = (line.points[line.points.len() - 1] - line.points[0]).normalize();
        assert!(line.points.iter().all(|p| p.cross(way).length() < 1e-2));
    }
}

#[test]
fn a_complex_field_is_a_function_of_a_number() {
    let plane = ComplexPlane();
    let turn = arrows(&drawn(plane.vector_field(|z| z * Complex::I)));
    assert!(turn.len() > 100);
    for (at, way) in turn {
        let across = Vec3::new(-at.y, at.x, 0.0).normalize();
        assert!(across.dot(way.normalize()) > 0.999);
    }
    let same = drawn(Axes::number_plane().vector_field(|x, y| (x * x - y * y, 2.0 * x * y)));
    let square = drawn(plane.vector_field(|z| z * z));
    assert_eq!(same.children.len(), square.children.len());
    for (a, b) in arrows(&same).iter().zip(arrows(&square)) {
        assert!(near(a.0, b.0) && near(a.1, b.1));
    }
    let mut sc = scene();
    let plane = ComplexPlane().on(&mut sc);
    let lines = plane.stream_lines(|z| z * z - 1.0).on(&mut sc);
    sc.play(lines.flow(1.0));
    sc.wait(1.0);
    assert!(sc.get(lines).root().children.len() > 10);
}

#[test]
fn a_field_of_the_planes_takes_things_with_it() {
    let mut sc = scene();
    let plane = polar().on(&mut sc);
    let dot = Dot(plane.at(2.0, 0.0)).on(&mut sc);
    // a turn of a radian each second, whatever the distance
    sc.play(plane.phase_flow(dot, |r, _| (0.0, r)).duration(2.0));
    assert!(near(sc.get(dot).center(), plane_point(2.0, 2.0)));
    let numbers = ComplexPlane().on(&mut sc);
    let dot = Dot(numbers.at(1.0)).on(&mut sc);
    sc.play(numbers.phase_flow(dot, |z| z * Complex::I).duration(PI));
    assert!(near(sc.get(dot).center(), LEFT));
}

fn plane_point(r: f32, angle: f32) -> Vec3 {
    Vec3::new(r * angle.cos(), r * angle.sin(), 0.0)
}
