//! `PolarPlane` and `ComplexPlane`, and what is drawn on them.

use fernim_core::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

const GRID: usize = 0;
const CIRCLES: usize = 0;
const RAYS: usize = 1;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn near(p: Vec3, q: Vec3) -> bool {
    p.distance(q) < 1e-3
}

fn message(f: impl FnOnce()) -> String {
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it has to panic");
    match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e.downcast::<&str>().unwrap().to_string(),
    }
}

/// The radius of each circle, all around.
fn radii(plane: &PolarPlane) -> Vec<f32> {
    let circles = &plane.root().children[GRID].children[CIRCLES].children;
    let radius = |c: &VItem| {
        let r = c.points[0].length();
        for i in 0..32 {
            let p = c.point_from_proportion(i as f32 / 31.0);
            assert!((p.length() - r).abs() < 1e-3 * r);
        }
        r
    };
    circles.iter().map(radius).collect()
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

#[test]
fn coordinates_go_and_come_back() {
    let plane = PolarPlane();
    assert!(near(plane.c2p(2.0, PI / 2.0), UP * 2.0));
    assert!(near(plane.c2p(-1.0, 0.0), LEFT)); // the other side
    assert!(near(plane.c2p(5.0, PI), LEFT * 5.0)); // out of it
    let (r, angle) = plane.p2c(DOWN).unwrap();
    assert!((r - 1.0).abs() < 1e-5 && (angle - 1.5 * PI).abs() < 1e-5);

    let mut plane = PolarPlane().radius(10.0).size(4.0);
    plane.root_mut().rotate(PI / 2.0).shift(RIGHT);
    assert!(near(plane.c2p(10.0, 0.0), RIGHT + UP * 2.0));
    let (r, angle) = plane.p2c(plane.c2p(7.0, 1.0)).unwrap();
    assert!((r - 7.0).abs() < 1e-3 && (angle - 1.0).abs() < 1e-3);
    let map = plane.coord_map();
    assert_eq!((map.x_range(), map.y_range()), ((0.0, 10.0), (0.0, TAU)));
}

#[test]
fn it_has_a_circle_for_each_step_and_its_rays() {
    assert!(same(&radii(&PolarPlane()), &[1.0, 2.0, 3.0]));
    let plane = PolarPlane().radius(2.0).step(0.5).size(8.0);
    assert!(same(&radii(&plane), &[1.0, 2.0, 3.0, 4.0]));

    let plane = PolarPlane().rays(8).faded_lines(1);
    let grid = &plane.root().children[GRID].children;
    let count: Vec<usize> = grid.iter().map(|g| g.children.len()).collect();
    assert_eq!(count, [3, 8, 3, 8]);
    let end = |ray: &VItem| *ray.points.last().unwrap();
    for (k, ray) in grid[RAYS].children.iter().enumerate() {
        assert!(near(ray.points[0], ORIGIN));
        assert!(near(end(ray), plane.c2p(3.0, k as f32 * TAU / 8.0)));
    }
    assert!(near(end(&grid[3].children[0]), plane.c2p(3.0, TAU / 16.0)));
    assert!(near(grid[2].children[0].points[0], RIGHT * 0.5));
}

#[test]
fn the_angles_go_around_without_touching_it() {
    let plane = PolarPlane().angles_with(|k, n| {
        assert_eq!(n, 12);
        Rect(0.4 + 0.05 * k as f32, 0.3).into()
    });
    let angles = &plane.root().children[2].children;
    assert_eq!(angles.len(), 12);
    for (k, a) in angles.iter().enumerate() {
        assert!((a.width() - 0.4 - 0.05 * k as f32).abs() < 1e-4);
        // in the direction of its ray
        let (_, angle) = plane.p2c(a.center()).unwrap();
        let off = (angle - k as f32 * TAU / 12.0).sin().abs();
        assert!(off < 1e-3, "{k}: {off}");
        let nearest = a.points.iter().map(|p| p.length()).fold(f32::MAX, f32::min);
        assert!(nearest > 3.1, "{k}: {nearest}");
    }
}

#[test]
fn another_radius_keeps_its_place_and_its_colors() {
    let mut sc = scene();
    let plane = sc.add(PolarPlane());
    sc.play(plane.anim().shift(RIGHT * 2.0));
    sc.play(plane.part(&[GRID, CIRCLES]).anim().color(RED));
    let before = sc.get(plane).root().bounding_box().unwrap();
    sc.play(plane.anim().radius(30.0));
    let after = sc.get(plane).clone();
    let (lo, hi) = after.root().bounding_box().unwrap();
    assert!(near(lo, before.0) && near(hi, before.1));
    let circles = &after.root().children[GRID].children[CIRCLES].children;
    assert_eq!(circles.len(), 3); // 10, 20, 30
    assert!(circles.iter().all(|c| c.stroke.paint == RED.into()));
    assert!(near(circles[0].points[0], RIGHT * 3.0));
    assert!(near(after.c2p(30.0, PI), RIGHT * 2.0 + LEFT * 3.0));

    let mut at_once = PolarPlane();
    at_once.root_mut().shift(RIGHT * 2.0);
    at_once.set_radius(30.0);
    assert_eq!(at_once.coord_map(), after.coord_map());

    // on the way there are circles of both, inside of it
    let tl = sc.finish();
    for k in 0..tl.frame_count() {
        let frame = tl.frame_at(tl.frame_time(k)).unwrap();
        assert!(!frame.items.is_empty());
    }
}

#[test]
fn a_curve_is_r_for_each_angle() {
    let plane = PolarPlane().shift(UP);
    let curve = plane.plot(|t| 1.0 + t.cos()).into_item();
    let points = &curve.root().points;
    assert!(near(points[0], UP + RIGHT * 2.0) && near(*points.last().unwrap(), points[0]));
    for p in points.iter().step_by(4) {
        let (r, angle) = plane.p2c(*p).unwrap();
        assert!((r - 1.0 - angle.cos()).abs() < 2e-3, "{r} at {angle}");
    }
    // where r is negative it is on the other side
    let circle = plane.plot(|t| 2.0 * t.cos()).into_item();
    assert!((circle.root().width() - 2.0).abs() < 1e-2);
    assert!(near(circle.root().center(), UP + RIGHT));
    // the same from text and from (r, angle)
    let text = plane.plot_expr("2 cos(x)").into_item();
    let close = |a: &VItem| {
        let mut pairs = a.points.iter().zip(&circle.root().points);
        a.points.len() == circle.root().points.len() && pairs.all(|(p, q)| near(*p, *q))
    };
    assert!(close(text.root()));
    assert_eq!(text.expr().unwrap().as_str(), "2 cos(x)");
    let pairs = plane.parametric(|t| (2.0 * t.cos(), t), 0.0..=TAU);
    assert!(close(pairs.into_item().root()));
}

#[test]
fn what_is_on_it_follows_its_radius() {
    let mut sc = scene();
    let plane = sc.add(PolarPlane());
    let curve = sc.add(plane.plot(|_| 3.0));
    let dot = sc.add(Dot(plane.at(3.0, PI / 2.0)).color(RED).radius(0.2));
    assert!(near(sc.get(dot).center(), UP * 3.0));
    assert!((sc.get(dot).width() - 0.4).abs() < 1e-3);
    sc.play(plane.anim().radius(6.0));
    assert!((sc.get(curve).root().width() - 3.0).abs() < 1e-2);
    assert!(near(sc.get(dot).center(), UP * 1.5));
    assert!((sc.get(dot).width() - 0.4).abs() < 1e-3); // as large as it was
    sc.play((
        plane.anim().shift(LEFT),
        dot.anim().move_to(plane.at(6.0, 0.0)),
    ));
    assert!(near(sc.get(dot).center(), RIGHT * 2.0));
}

#[test]
fn between_two_polar_planes() {
    let a = PolarPlane();
    let b = PolarPlane().radius(6.0).rays(8).size(4.0);
    assert_eq!(a.interpolate(&b, 0.0).coord_map(), a.coord_map());
    assert_eq!(a.interpolate(&b, 1.0).coord_map(), b.coord_map());
    let half = a.interpolate(&b, 0.5).coord_map();
    assert_eq!(half.x_range(), (0.0, 4.5));
    assert!(near(half.c2p(RIGHT * 4.5), RIGHT * 2.5));

    let mut sc = scene();
    let plane = sc.add(a);
    let other = sc.add_hidden(b);
    sc.play(ReplacementTransform(plane, other));
    let circle = Circle(1.0).on(&mut sc);
    sc.play(ReplacementTransform(other, circle));
    let tl = sc.finish();
    for k in 0..tl.frame_count() {
        tl.frame_at(tl.frame_time(k)).unwrap();
    }
}

#[test]
fn a_polar_plane_that_cannot_be() {
    for radius in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let say = message(|| _ = PolarPlane().radius(radius));
        assert!(say.contains("radius of a PolarPlane"), "{say}");
    }
    assert!(message(|| _ = PolarPlane().rays(0)).contains("rays"));
    assert!(message(|| _ = PolarPlane().step(0.0)).contains("step"));
    assert!(message(|| _ = PolarPlane().size(-1.0)).contains("size"));
    assert!(message(|| _ = PolarPlane().faded_lines(100)).contains("99"));
}

#[test]
fn the_complex_plane_takes_complex_numbers() {
    let plane = ComplexPlane();
    let z = Complex::new(1.0, 2.0);
    assert!(near(plane.c2p(z), Vec3::new(1.0, 2.0, 0.0)));
    assert!(near(plane.c2p(-3.0), LEFT * 3.0)); // a real one
    assert!((plane.p2c(UP).unwrap() - Complex::I).abs() < 1e-5);
    // it is a NumberPlane
    assert_eq!(plane.root().points, NumberPlane().root().points);
    assert_eq!(plane.coord_map(), NumberPlane().coord_map());

    let mut sc = scene();
    let plane = sc.add(plane);
    let dot = sc.add(Dot(plane.at(z)));
    let circle = plane.parametric(|t| Complex::polar(2.0, t), 0.0..=TAU);
    let circle = sc.add(circle);
    let zoom = plane.anim().x_range(-16.0..=16.0, 2.0);
    sc.play(zoom.y_range(-8.0..=8.0, 2.0));
    assert!(near(sc.get(dot).center(), Vec3::new(0.5, 1.0, 0.0)));
    assert!((sc.get(circle).root().width() - 2.0).abs() < 1e-2);
    sc.play(dot.anim().move_to(plane.at(z * z))); // -3 + 4i
    assert!(near(sc.get(dot).center(), Vec3::new(-1.5, 2.0, 0.0)));
}

#[test]
fn its_numbers_are_complex() {
    let plane = ComplexPlane().numbers_with(|z, _| {
        assert!(z.re == 0.0 || z.im == 0.0);
        // the imaginary ones are tall
        Rect(0.1 + z.re.abs() * 0.01, 0.1 + z.im.abs() * 0.01).into()
    });
    let numbers = |axis: usize| &plane.root().children[axis].children[2].children;
    assert_eq!((numbers(1).len(), numbers(2).len()), (16, 8));
    assert!((numbers(1)[0].width() - 0.18).abs() < 1e-4);
    assert!((numbers(1)[0].height() - 0.1).abs() < 1e-4);
    assert!((numbers(2)[0].height() - 0.14).abs() < 1e-4);
}

#[test]
fn a_dot_at_some_coordinates_or_at_a_point() {
    // both kinds in the same function, and a generic one
    fn at(p: impl Into<fernim_core::item::Point>) -> VItem {
        Dot(p).build()
    }
    assert!(near(at((1.0, 2.0)).center(), Vec3::new(1.0, 2.0, 0.0)));
    let mut sc = scene();
    let axes = Axes().on(&mut sc);
    let dot = Dot(axes.at(2.0, 1.0)).color(BLUE).on(&mut sc);
    sc.play((Create(axes), FadeIn(dot)));
    sc.play(axes.anim().x_range(-12.0..=12.0, 2.0));
    assert!(near(sc.get(dot).center(), RIGHT + UP));
    let pinned = Dot(ORIGIN).pin(axes.at(2.0, 1.0)).on(&mut sc);
    assert!(near(sc.get(pinned).center(), sc.get(dot).center()));
}
