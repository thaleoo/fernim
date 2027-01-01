//! A whole scene with the short forms of the API: several items in one animation, one that is
//! drawn again, and the same names to place an item and to animate it.

use fernim_core::prelude::*;

#[test]
fn a_secant_that_becomes_a_tangent() {
    let mut scene = Scene::new(SceneConfig::default());
    let sc = &mut scene;
    let f = |x: f32| x * x;

    sc.next_slide().name("curve");
    let axes = Axes()
        .x_range(-1.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .on(sc);
    let curve = axes.plot(f).color(BLUE).stroke_width(5.0).on(sc);
    sc.play(Create((axes, curve)));

    sc.next_slide().name("secant");
    let h = ValueTracker(1.5).on(sc);
    let line = Redraw(move |cx| {
        let h = cx.value(h);
        cx.get(axes).secant(f, 1.0, 1.0 + h).stroke(YELLOW, 4.0)
    })
    .on(sc);
    sc.play(Create(line));
    sc.play(h.anim().value(0.01).duration(3.0));

    sc.next_slide().name("square");
    let square = Square(1.0)
        .color(GREEN)
        .fill_opacity(0.5)
        .to_edge(LEFT, 0.5)
        .on(sc);
    let dot = Dot(ORIGIN).next_to(square, UP, 0.2).on(sc);
    sc.play(FadeIn((square, dot)));
    sc.play(square.anim().to_edge(DOWN, 0.5).fit_width(2.0));
    sc.play(FadeOut((axes, curve, line, square, dot)));

    let tl = scene.finish();
    assert_eq!(tl.duration(), 8.0);
    let slides: Vec<_> = tl
        .slides()
        .iter()
        .map(|s| (s.name.as_deref().unwrap(), s.frames.start))
        .collect();
    assert_eq!(slides, [("curve", 0), ("secant", 60), ("square", 300)]);

    // the line goes through the point at 1, and at the end its slope is that of the curve
    let slope = |t: f32| {
        let axes = tl.eval_item(axes, t).unwrap();
        let line = tl.eval_item(line, t).unwrap();
        let ends = [line.root().points[0], *line.root().points.last().unwrap()];
        let [a, b] = ends.map(|p| axes.p2c(p).unwrap());
        (b.1 - a.1) / (b.0 - a.0)
    };
    assert!((slope(2.0) - 3.5).abs() < 1e-2, "{}", slope(2.0));
    assert!((slope(5.0) - 2.01).abs() < 1e-2, "{}", slope(5.0));

    // all of it fades, also what is drawn again
    let alpha = tl.eval_item(line, 7.5).unwrap();
    assert!((alpha.root().stroke.paint.color().3 - 0.5).abs() < 1e-3);
    assert!(tl.eval_item(line, 7.99).is_some());
    assert!(tl.frame_at(8.0).unwrap().items.is_empty());
}
