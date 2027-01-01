//! Curves whose function is a text.

use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn points(sc: &Scene, h: Handle<Graph>) -> Vec<Vec3> {
    sc.get(h).root().points.clone()
}

#[test]
fn it_is_the_curve_of_the_same_function() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0));
    let by_hand = sc.add(axes.plot(|x| x * x));
    let by_text = sc.add(axes.plot_expr("x^2"));
    assert_eq!(points(&sc, by_text), points(&sc, by_hand));
}

#[test]
fn it_goes_with_the_axes_and_is_sampled_again() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0));
    let by_hand = sc.add(axes.plot(|x| x * x));
    let by_text = sc.add(axes.plot_expr("x^2"));
    sc.play(
        axes.anim()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(0.0..=16.0, 4.0),
    );
    assert_eq!(points(&sc, by_text), points(&sc, by_hand));
    assert_eq!(sc.get(by_text).expr().unwrap().as_str(), "x^2");
}

#[test]
fn it_works_on_a_plane_and_on_loose_axes() {
    let mut sc = scene();
    let plane = sc.add(NumberPlane());
    let curve = sc.add(plane.plot_expr("sin(x)"));
    let loose: VItem = sc.get(plane).plot_expr("sin(x)").into();
    assert_eq!(loose.points, points(&sc, curve));
    assert_eq!(
        sc.get(plane)
            .plot_expr("sin(x)")
            .into_item()
            .expr()
            .unwrap()
            .as_str(),
        "sin(x)"
    );
}

#[test]
fn it_takes_the_options_of_any_curve() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let curve = sc.add(
        axes.plot_expr("1/x")
            .discontinuities([0.0])
            .domain(-2.0..=2.0),
    );
    assert_eq!(sc.get(curve).root().subpath_ranges().len(), 2);
    // cut where it has no value, as with a closure
    let root = sc.add(axes.plot_expr("sqrt(x)"));
    let start = points(&sc, root)[0];
    assert!(
        (start - sc.get(axes).c2p(0.0, 0.0)).length() < 1e-2,
        "{start}"
    );
}

#[test]
fn it_takes_a_text_or_a_formula_already_read() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let read = Expr::parse("x^3").unwrap();
    let a = sc.add(axes.plot_expr("x^3"));
    let b = sc.add(axes.plot_expr(String::from("x^3")));
    let c = sc.add(axes.plot_expr(read.clone()));
    assert_eq!(points(&sc, a), points(&sc, b));
    assert_eq!(points(&sc, a), points(&sc, c));
    assert_eq!(axes.plot_expr("x^3").expr(), Some(&read));
}

#[test]
fn a_closure_has_no_text() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    assert!(axes.plot(f32::sin).expr().is_none());
    let curve = sc.add(axes.plot(f32::sin));
    let area = sc.add(axes.area(f32::sin, 0.0..=1.0));
    assert!(sc.get(curve).expr().is_none());
    assert!(sc.get(area).expr().is_none());
}

/// As the function itself, which is what is sampled if the range changes.
#[test]
fn the_text_goes_with_the_function() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let curve = sc.add(axes.plot_expr("x"));
    let half = sc.get(axes).plot_expr("x/2").into_item();
    let text = |g: &Graph| g.expr().unwrap().as_str().to_owned();
    assert_eq!(text(&sc.get(curve).interpolate(&half, 0.5)), "x");
    assert_eq!(text(&sc.get(curve).interpolate(&half, 1.0)), "x/2");
    // it only changes how it looks
    sc.play(Transform(curve, half));
    assert_eq!(text(sc.get(curve)), "x");
}

#[test]
fn a_formula_is_a_function_for_the_other_shapes() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let f = Expr::parse("x^2 / 4").unwrap();
    let by_text = sc.add(axes.area(f.to_fn(), 0.0..=2.0));
    let by_hand = sc.add(axes.area(|x| x * x / 4.0, 0.0..=2.0));
    assert_eq!(points(&sc, by_text), points(&sc, by_hand));
}

#[test]
#[should_panic(expected = "did you mean `sqrt`")]
fn a_mistake_in_the_text_panics_with_the_reason() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let _ = axes.plot_expr("sqr(x)");
}

/// The panic says the line of the scene and not one of fernim.
#[test]
fn a_mistake_is_where_it_was_written() {
    let file = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let (seen, me) = (file.clone(), std::thread::current().id());
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == me {
            *seen.lock().unwrap() = info.location().unwrap().file().to_owned();
        } else {
            before(info);
        }
    }));
    let made = std::panic::catch_unwind(|| {
        let _ = Axes().plot_expr("x +");
    });
    assert!(made.is_err());
    assert!(file.lock().unwrap().ends_with("plot_expr.rs"));
}
