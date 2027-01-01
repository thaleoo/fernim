//! Curves where a function of two variables is 0.

use fernim_core::prelude::*;

#[test]
fn a_circle_is_round() {
    let circle = ImplicitFunction(|x, y| x * x + y * y - 4.0).build();
    assert_eq!(circle.subpath_ranges().len(), 1);
    assert_eq!(circle.points.first(), circle.points.last());
    for i in 0..=1000 {
        let p = circle.point_from_proportion(i as f32 / 1000.0);
        assert!((p.length() - 2.0).abs() < 2e-4, "{p} is at {}", p.length());
    }
}

#[test]
fn a_line_goes_from_side_to_side() {
    let line = ImplicitFunction(|x, y| y - x / 2.0)
        .x_range(-2.0..=2.0)
        .build();
    let ends = [line.points[0], line.points[line.points.len() - 1]];
    let x = [ends[0].x.min(ends[1].x), ends[0].x.max(ends[1].x)];
    assert!(
        (x[0] + 2.0).abs() < 1e-5 && (x[1] - 2.0).abs() < 1e-5,
        "{ends:?}"
    );
}

#[test]
fn several_pieces_and_a_crossing() {
    let oval = |x: f32, y: f32| y * y - x * x * x + x;
    let cubic = ImplicitFunction(oval)
        .x_range(-2.0..=2.0)
        .y_range(-2.0..=2.0);
    assert_eq!(cubic.build().subpath_ranges().len(), 2);
    let two = ImplicitFunction(|x, y| (x - 0.013) * (y + 0.021)).build();
    // the lines go through the crossing or turn there, but none is lost
    let long: f32 = two
        .points
        .chunks_exact(4)
        .map(|c| c[0].distance(c[3]))
        .sum();
    assert!((long - (128.0 / 9.0 + 8.0)).abs() < 0.2, "{long}");
}

#[test]
fn a_jump_is_not_a_zero() {
    let pole = ImplicitFunction(|x, _| 1.0 / (x - 0.01)).build();
    assert!(pole.points.is_empty());
    let step = ImplicitFunction(|x, _| if x > 0.3 { 1.0 } else { -1.0 }).build();
    assert!(step.points.is_empty());
    // the zeros of the tangent and not its poles
    let tan = ImplicitFunction(|x, _| x.tan()).x_range(-4.0..=4.0).build();
    assert_eq!(tan.subpath_ranges().len(), 3);
    // where there is no number there is nothing, and what is next to it stays
    let half = ImplicitFunction(|x, y| y - x.sqrt()).build();
    assert!(half.left().x >= 0.0 && half.left().x < 0.12 && half.right().x > 7.0);
    let none = ImplicitFunction(|_, _| f32::NAN).build();
    assert!(none.points.is_empty());
}

#[test]
fn corners_with_straight_segments() {
    let diamond = |x: f32, y: f32| x.abs() + y.abs() - 1.0;
    let v = ImplicitFunction(diamond).smoothing(false).build();
    for p in &v.points {
        assert!((p.x.abs() + p.y.abs() - 1.0).abs() < 2e-2, "{p}");
    }
}

#[test]
fn on_axes_it_follows_them() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.0, 4.0);
    let axes = axes.on(&mut sc);
    let circle = axes.plot_implicit(|x, y| x * x + y * y - 1.0).on(&mut sc);
    assert!((sc.get(circle).root().width() - 4.0).abs() < 1e-2);
    assert!((sc.get(circle).root().height() - 2.0).abs() < 1e-2);
    let line = axes.plot_implicit(|x, y| x + y).on(&mut sc);
    sc.play(
        axes.anim()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(-4.0..=4.0, 1.0),
    );
    assert!((sc.get(circle).root().width() - 2.0).abs() < 1e-2);
    // it goes up to the new edges
    assert!((sc.get(line).root().width() - 8.0).abs() < 1e-2);
}

#[test]
fn on_a_logarithmic_axis() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes()
        .x_range(1.0..=1000.0, 1.0)
        .x_log()
        .y_range(0.0..=3.0, 1.0);
    let axes = axes.on(&mut sc);
    let curve = axes.plot_implicit(|x, y| y - x.log10()).on(&mut sc);
    let ends = [sc.get(axes).c2p(1.0, 0.0), sc.get(axes).c2p(1000.0, 3.0)];
    // a straight line, as it is seen
    for p in &sc.get(curve).root().points {
        let along = (*p - ends[0]).cross(ends[1] - ends[0]).length() / ends[0].distance(ends[1]);
        assert!(along < 1e-2, "{p}");
    }
}

#[test]
#[should_panic(expected = "between 2 and 4096")]
fn it_needs_cells() {
    let _ = ImplicitFunction(|x, _| x).samples(1);
}
