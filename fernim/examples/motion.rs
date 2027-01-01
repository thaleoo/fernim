//! Three scenes with things that move along paths, bend and are highlighted.
//!
//! cargo run -p fernim --example motion -- --list
//! cargo run -p fernim --example motion -- paths -q preview

use fernim::prelude::*;
use fernim::recipes::*;

/// A dot goes along a curve, in an arc and in an orbit, and leaves a trace.
#[scene]
fn paths(sc: &mut Scene) {
    let title = sc.add(Title("Along a curve").side(UL));
    let axes = sc.add(Axes().numbers());
    let curve = axes.plot(f32::sin).stroke(BLUE, 4.0).on(sc);
    let dot = sc.add(Dot(ORIGIN).pin(axes.at(-6.0, 0.28)));
    let trail = sc.add(dot.trace().stroke(YELLOW, 4.0));
    // With the same duration and rate, the dot goes at the tip of the curve.
    sc.play((Create(curve), MoveAlongPath(dot, curve)).duration(3.0));
    sc.play((Flash(dot), FadeOut(trail)));

    sc.play(title.retitle("In an arc"));
    sc.play(dot.anim().move_to(axes.at(0.0, 2.0)).path_arc(PI / 2.0));
    sc.play(Circumscribe(dot));
    sc.play(FadeOut((axes, curve, dot)));

    sc.play(title.retitle("Changing places"));
    let square = Square(1.4).fill(RED, 0.8).shift(LEFT * 2.6).on(sc);
    let circle = Circle(0.8).fill(GREEN, 0.8).shift(RIGHT * 2.6).on(sc);
    sc.play(FadeIn((square, circle)));
    sc.play(Swap(square, circle).duration(1.5));
    sc.play(Swap(square, circle).path_arc(PI).duration(1.5));
    sc.play(FadeOut((square, circle)));

    sc.play(title.retitle("An orbit"));
    let star = LEFT * 1.5;
    let planet = Dot(RIGHT * 3.0).radius(0.12).color(BLUE).on(sc);
    sc.play((FadeIn(Dot(star).radius(0.35).color(YELLOW)), FadeIn(planet)));
    sc.add(planet.trace().stroke(BLUE, 5.0).last(2.0));
    // The function that moves the planet keeps its speed.
    let mut speed = UP * 1.2;
    sc.substeps(8);
    sc.simulate(planet, move |planet, _, dt| {
        let away = planet.center() - star;
        speed -= away * 16.0 / away.length().powi(3) * dt;
        planet.shift(speed * dt);
    });
    sc.wait(9.0);
}

/// A grid of 6 by 6 units.
fn grid() -> VItem {
    let line = |i: i32, along: Vec3, across: Vec3, color| {
        let middle = across * i as f32;
        Line(middle - along * 3.0, middle + along * 3.0)
            .stroke(color, 3.0)
            .build()
    };
    let columns = (-3..=3).map(|i| line(i, UP, RIGHT, BLUE));
    let rows = (-3..=3).map(|i| line(i, RIGHT, UP, TEAL));
    Group(columns.chain(rows))
}

/// A grid and a line that change shape, and figures that grow.
#[scene]
fn bend(sc: &mut Scene) {
    let title = sc.add(Title("A matrix").side(UL));
    let plane = grid().on(sc);
    let matrix = Tex("mat(1, 1; 0, 1)")
        .font_size(56.0)
        .move_to((-5.3, 1.6))
        .on(sc);
    sc.play((Create(plane), FadeIn(matrix)));
    sc.play(
        plane
            .anim()
            .apply_matrix([[1.0, 1.0], [0.0, 1.0]])
            .duration(2.0),
    );
    sc.wait(0.5);
    sc.play((
        plane.anim().apply_matrix([[1.0, -1.0], [0.0, 1.0]]),
        FadeOut(matrix),
    ));

    sc.play(title.retitle("A wave"));
    sc.play(ApplyWave(plane).amplitude(0.5));

    sc.play(title.retitle("The function $z^2$"));
    let z2 = |p: Vec3| Vec3::new(p.x * p.x - p.y * p.y, 2.0 * p.x * p.y, 0.0) / 6.0;
    sc.play(plane.anim().apply_fn(z2).duration(3.0));
    sc.wait(0.5);
    sc.play(FadeOut(plane));

    sc.play(title.retitle("A line that bends"));
    let line = Line(LEFT * 6.0, RIGHT * 6.0)
        .stroke(YELLOW, 6.0)
        .shift(DOWN * 0.6)
        .on(sc);
    sc.play(Create(line));
    // An arc as long as the line, which at the end is a circle. `k` is its curvature.
    let roll = |p: Vec3, t: f32| {
        let k = (t * TAU / 12.0).max(1e-4);
        let arc = Vec3::new((k * p.x).sin(), 1.0 - (k * p.x).cos(), 0.0) / k;
        arc + UP * p.y + DOWN * 1.5 * t
    };
    sc.play(Homotopy(line, roll).duration(3.0));
    sc.play(FadeOut(line));

    sc.play(title.retitle("Growing"));
    let corner = (-6.0, -2.5);
    let triangle = Triangle(1.6).fill(YELLOW, 0.8).shift(LEFT * 3.5);
    sc.play((
        FadeIn(Dot(corner)).duration(0.3),
        GrowFromPoint(triangle, corner)
            .rate(ease_out_elastic)
            .duration(1.5),
    ));
    let bars = [(1.0, 1.5), (2.2, 3.0), (3.4, 4.5), (4.6, 2.5)].map(|(x, height)| {
        let bar = Rectangle(0.9, height).fill(BLUE, 0.8);
        GrowFromEdge(bar.next_to((x, -2.5), UP, 0.0), DOWN)
            .rate(ease_out_bounce)
            .duration(1.2)
    });
    sc.play(LaggedStart(bars, 0.2));
    sc.wait(0.8);
}

/// Highlights `item` in five ways, one after another. The flash of light goes along
/// `outline`.
fn highlight<T: Visual, O: Visual>(sc: &mut Scene, item: &Target<T>, outline: &Target<O>) {
    let ways = [
        ("A box", Circumscribe(item).duration(1.5).boxed()),
        ("Some rays", Flash(item).boxed()),
        ("A spotlight", FocusOn(item).opacity(0.35).boxed()),
        (
            "A flash of light",
            ShowPassingFlash(outline).duration(1.5).boxed(),
        ),
        ("A wave", ApplyWave(item).boxed()),
    ];
    for (name, way) in ways {
        let name = Text(name)
            .font_size(40.0)
            .color(YELLOW)
            .to_edge(DOWN, 0.3)
            .fixed()
            .on(sc);
        sc.play((FadeIn(name).duration(0.3), way));
        sc.play(FadeOut(name).duration(0.3));
    }
}

/// The five highlights on a part of a formula, a curve and a sphere, and one on something
/// that does not stop.
#[scene]
fn highlights(sc: &mut Scene) {
    let title = sc.add(Title("A formula").side(UL));
    let formula = Tex("e^(i pi) + 1 = 0").font_size(150.0).on(sc);
    sc.play(Write(formula));
    let power = formula.select("e^(i pi)");
    highlight(sc, &power, &power);
    sc.play(FadeOut(formula));

    sc.play(title.retitle("A plot"));
    let axes = Axes().size(11.0, 5.0).on(sc);
    let curve = axes.plot(|x| 2.0 * x.sin()).stroke(BLUE, 5.0).on(sc);
    sc.play(Create((axes, curve)));
    let whole = curve.into_target();
    highlight(sc, &whole, &whole);
    sc.play(FadeOut(curve));

    sc.play(title.retitle("A sphere"));
    let sphere = Sphere(1.5).fill(BLUE, 1.0).on(sc);
    let equator = Circle(1.52).stroke(WHITE, 3.0).on(sc);
    let tilt = sc.camera().anim().orbit(45.0 * DEGREES, 65.0 * DEGREES);
    sc.play((tilt, Create(sphere), Create(equator)));
    highlight(sc, &sphere.into_target(), &equator.into_target());

    sc.play(title.retitle("Something that moves"));
    let moon = Dots([RIGHT * 3.0]).radius(10.0).fill(YELLOW, 1.0).on(sc);
    sc.always(moon, |moon, cx| {
        moon.rotate_about(cx.t_local(), ORIGIN);
    });
    sc.add(moon.trace().stroke(YELLOW, 3.0).last(1.0));
    sc.play(FadeIn(moon));
    for _ in 0..3 {
        sc.play(Flash(moon).lines(8));
        sc.wait(0.5);
    }
}

fn main() {
    fernim::run();
}
