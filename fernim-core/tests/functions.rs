use fernim_core::prelude::*;

fn assert_valid(v: &VItem) {
    assert!(v.points.iter().all(|p| p.is_finite()));
    assert_eq!(v.points.len() % 4, 0);
}

#[test]
fn tan_with_discontinuity_has_two_subpaths() {
    let v = FunctionGraph::new(|x| x.tan())
        .x_range(0.0..=PI)
        .discontinuities([PI / 2.0])
        .build();
    assert_eq!(v.subpath_ranges().len(), 2);
    assert_valid(&v);
}

#[test]
#[should_panic(expected = "a curve needs between 2 and 1000000 samples, got 1")]
fn one_sample_panics() {
    let _ = FunctionGraph(|x| x).samples(1);
}

#[test]
#[should_panic(expected = "a curve needs between 2 and 1000000 samples, got 1000001")]
fn too_many_samples_panic() {
    let _ = ParametricFunction(|t| Vec3::new(t, 0.0, 0.0)).samples(1_000_001);
}

#[test]
fn it_has_the_samples_that_it_is_told() {
    let v = FunctionGraph(|x| x).x_range(0.0..=3.0).samples(31).build();
    assert_eq!(v.points.len() / 4, 30);
    assert!((v.points[3].x - 0.1).abs() < 1e-5);
    let v = ParametricFunction(|t| Vec3::new(t, 0.0, 0.0)).build();
    assert_eq!(v.points.len() / 4, 199);
}

#[test]
fn every_way_to_say_a_range() {
    let graph = || FunctionGraph(f32::sin);
    let v = graph().x_range(0.0..=3.0).build();
    assert_eq!(graph().x_range(0.0..3.0).build(), v);
    assert_eq!(graph().x_range((0.0, 3.0)).build(), v);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn reversed_range_panics() {
    let _ = FunctionGraph::new(|x| x).x_range(2.0..=-2.0);
}

#[test]
fn graph_endpoints_are_exact() {
    let v = FunctionGraph::new(|x| x.sin()).x_range(-3.0..=3.0).build();
    assert_eq!(v.points[0].x, -3.0);
    assert_eq!(v.points.last().unwrap().x, 3.0);
}

#[test]
fn circle_closes() {
    let v = ParametricFunction::new(|t| Vec3::new(t.cos(), t.sin(), 0.0))
        .t_range(0.0..=TAU)
        .build();
    assert!((v.points[0] - *v.points.last().unwrap()).length() < 1e-4);
}

#[test]
fn non_finite_samples_break_the_curve() {
    let v = FunctionGraph::new(|x| x.ln()).x_range(-1.0..=2.0).build();
    assert!(!v.points.is_empty());
    assert_valid(&v);
    assert!(v.points.iter().all(|p| p.x > 0.0));
}

#[test]
fn undeclared_poles_stay_finite() {
    let v = FunctionGraph::new(|x| 1.0 / x)
        .x_range(-1.0..=1.0)
        .samples(9)
        .build();
    assert_valid(&v);
    assert_eq!(v.subpath_ranges().len(), 2);
}

#[test]
#[should_panic(expected = "needs finite ends")]
fn infinite_range_panics() {
    let _ = ParametricFunction::new(|t| Vec3::new(t, 0.0, 0.0)).t_range(0.0..=f32::INFINITY);
}

#[test]
fn a_discontinuity_at_an_end_leaves_out_the_value_after_the_jump() {
    let steps = FunctionGraph::new(f32::floor).x_range(-3.0..=3.0);
    let v = steps.discontinuities((-3..=3).map(|x| x as f32)).build();
    assert_eq!(v.subpath_ranges().len(), 6);
    assert_eq!((v.bottom().y, v.top().y), (-3.0, 2.0));
}

#[test]
fn discontinuities_come_from_any_iterator() {
    let poles = || (-1..=1).map(|k| PI * k as f32);
    let v = FunctionGraph::new(|x| 1.0 / x.tan())
        .x_range(-4.0..=4.0)
        .discontinuities(poles())
        .build();
    assert_eq!(v.subpath_ranges().len(), 4);
    let v = ParametricFunction::new(|t| Vec3::new(t, 1.0 / t.tan(), 0.0))
        .t_range(-4.0..=4.0)
        .discontinuities(poles())
        .build();
    assert_eq!(v.subpath_ranges().len(), 4);
}
