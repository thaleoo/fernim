//! A plane with polar coordinates, and the plane of the complex numbers.
//!
//! cargo run -p fernim --example polar_complex -- --list
//! cargo run -p fernim --example polar_complex -- polar -q preview

use fernim::prelude::*;

/// A curve drawn by a ray that turns, and then others on the same plane.
#[scene]
fn polar(sc: &mut Scene) {
    let plane = PolarPlane().numbers().on(sc);
    sc.play(Create(plane).duration(2.0));

    let formula = Tex("r = 1 + cos theta").color(YELLOW).to_edge(UL, 0.6);
    let formula = formula.on(sc);
    sc.play(Write(formula));

    // the ray at an angle, up to the curve
    let r = |angle: f32| 1.0 + angle.cos();
    let angle = sc.add(ValueTracker(0.0));
    let ray = Redraw(move |cx| {
        let (plane, angle) = (cx.get(plane), cx.get(angle).value);
        Line(plane.c2p(0.0, angle), plane.c2p(r(angle), angle)).stroke(RED, 4.0)
    });
    let tip = Redraw(move |cx| {
        let (plane, angle) = (cx.get(plane), cx.get(angle).value);
        Dot(plane.c2p(r(angle), angle)).color(RED)
    });
    let (ray, tip) = (ray.on(sc), tip.on(sc));
    let cardioid = plane.plot(r).stroke(YELLOW, 5.0).on(sc);
    sc.play((Create(ray), FadeIn(tip)));
    let turn = (angle.anim().value(TAU), Create(cardioid));
    sc.play(turn.duration(4.0).rate(linear));
    sc.play(FadeOut((ray, tip)));

    let rose = plane.plot(|t| 2.5 * (4.0 * t).cos());
    let rose = rose.stroke(TEAL, 5.0).fill(TEAL, 0.25).on(sc);
    let next = Tex("r = 5/2 cos(4 theta)").color(TEAL).to_edge(UL, 0.6);
    sc.play((
        ReplacementTransform(cardioid, rose),
        Transform(formula, next),
    ));
    sc.wait(0.6);

    // the plane goes farther, and what is on it with it
    let spiral = plane.plot(|t| t / PI).domain(0.0..=6.0 * PI);
    let spiral = spiral.stroke(ORANGE, 5.0).on(sc);
    let last = Tex("r = theta / pi").color(ORANGE).to_edge(UL, 0.6);
    sc.play((
        plane.anim().radius(6.0).duration(2.0),
        FadeOut(rose),
        Transform(formula, last),
        Create(spiral).duration(3.0),
    ));
    sc.wait(1.0);
}

/// The fifth roots of 1, and a product that turns and grows.
#[scene]
fn roots(sc: &mut Scene) {
    let plane = ComplexPlane()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(9.6, 6.4)
        .faded_lines(1)
        .numbers()
        .shift(RIGHT * 1.6)
        .on(sc);
    sc.play(Create(plane).duration(1.5));

    let circle = plane.parametric(|t| Complex::polar(1.0, t), 0.0..=TAU);
    let circle = circle.stroke(GRAY, 3.0).on(sc);
    let roots = [0, 1, 2, 3, 4].map(|k| Complex::polar(1.0, k as f32 * TAU / 5.0));
    let dots = roots.map(|z| Dot(plane.at(z)).color(YELLOW).radius(0.12).on(sc));
    let formula = Tex("z^5 = 1").to_edge(UL, 0.6);
    let formula = formula.on(sc);
    sc.play((Create(circle), Write(formula)));
    sc.play(LaggedStart(dots.map(FadeIn), 0.2));
    sc.wait(0.6);

    // each one times 1 + i: an eighth of a turn, and longer
    let by = Complex::new(1.0, 1.0);
    let next = Tex("(1 + i) z").to_edge(UL, 0.6);
    let moves = [0, 1, 2, 3, 4].map(|k| dots[k].anim().move_to(plane.at(roots[k] * by)));
    sc.play((moves.duration(2.0), Transform(formula, next)));
    sc.wait(1.0);
}

/// The four ways of moving a complex number, and where its square goes meanwhile.
#[scene]
fn tracker(sc: &mut Scene) {
    let plane = ComplexPlane()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.1, 5.4)
        .faded_lines(1)
        .numbers()
        .shift(UP * 0.9)
        .on(sc);
    let circle = plane.parametric(|t| Complex::polar(1.0, t), 0.0..=TAU);
    let circle = circle.stroke(GRAY, 3.0).on(sc);

    let z = sc.add(ComplexTracker(1.2, 0.0));
    let arrows = Redraw(move |cx| {
        let (z, plane) = (cx.value(z), cx.get(plane));
        let to = |z: Complex| Arrow(plane.c2p(0.0), plane.c2p(z));
        vgroup![to(z * z).color(TEAL), to(z).color(YELLOW)]
    });
    let arrows = arrows.on(sc);
    // each name on its side of its arrow
    let name = |tex: &str, color: Color, side: f32, of: fn(Complex) -> Complex| {
        let name = Tex(tex).color(color).backdrop(BACKGROUND, 8.0);
        Redraw(move |cx| {
            let (z, plane) = (of(cx.value(z)), cx.get(plane));
            let away = Complex::polar(0.4, z.arg() + side * 0.9);
            name.clone().move_to(plane.c2p(z) + Vec3::from(away))
        })
    };
    let names = (
        name("z", YELLOW, -1.0, |z| z).on(sc),
        name("z^2", TEAL, 1.0, |z| z * z).on(sc),
    );
    let code = Code("let z = sc.add(ComplexTracker(1.2, 0.0));").room(46, 1);
    let code = code.to_edge(DOWN, 0.3).on(sc);
    sc.play((Create(plane), Create(circle), FadeIn(code)));
    sc.play(FadeIn((arrows, names.0, names.1)));

    let trail = |k: i32, color: Color| {
        let at = move |cx: &mut UpdateCx| cx.get(plane).c2p(cx.value(z).powi(k));
        Trace(at).stroke(color, 4.0).last(3.0)
    };
    sc.add(trail(1, YELLOW));
    sc.add(trail(2, TEAL));

    let says = |line: &str| code.edit().replace(1, line);
    sc.play(says("z.anim().value(1.2 * Complex::I)")); // straight
    sc.play(z.anim().value(1.2 * Complex::I).duration(2.0));
    sc.play(says("z.anim().turn_to(1.2)")); // around 0
    sc.play(z.anim().turn_to(1.2).duration(2.0));
    sc.play(says("z.anim().turn_to((-0.4, 0.6))")); // and nearer to it
    sc.play(z.anim().turn_to((-0.4, 0.6)).duration(2.0));
    sc.play(says("z.anim().increment(0.4 - 1.4 * Complex::I)"));
    let down = 0.4 - 1.4 * Complex::I;
    sc.play(z.anim().increment(down).duration(2.0));
    sc.play(says("z.anim().rotate(-TAU)")); // all the turns that it is told
    sc.play(z.anim().rotate(-TAU).duration(4.0));
    sc.wait(1.0);
}

/// What `z²` does to the plane.
#[scene]
fn square(sc: &mut Scene) {
    let still = ComplexPlane().grid_stroke(GRAY, 1.0).numbers();
    let still = still
        .exclude_x([-8.0, -7.0, 8.0])
        .exclude_y([-4.0, 4.0])
        .on(sc);
    let plane = ComplexPlane()
        .x_range(0.0..=2.0, 0.25)
        .y_range(-1.5..=1.5, 0.25)
        .grid_stroke(BLUE, 2.5)
        .shift(RIGHT) // to its place in the other one
        .on(sc);
    sc.play(FadeIn(still));
    sc.play(Create(plane).duration(1.5));
    let formula = Tex("z arrow.r.bar z^2").backdrop(BACKGROUND, 12.0);
    let formula = formula.to_edge(UL, 0.6).on(sc);
    sc.play(Write(formula));
    let square = plane.anim().apply_complex_fn(|z| z.powi(2));
    sc.play(square.duration(3.0));
    sc.wait(1.0);
}

/// What a ray sweeps: sectors, more and more of them, and the line that touches the curve.
#[scene]
fn sectors(sc: &mut Scene) {
    let plane = PolarPlane().numbers().on(sc);
    let r = |angle: f32| 1.5 + 1.2 * angle.cos();
    let curve = plane.plot(r).stroke(YELLOW, 5.0).on(sc);
    sc.play((Create(plane), Create(curve)));

    let sum = |n| plane.riemann(r, 0.0..=TAU, n).side(RiemannSide::Mid);
    let formula = Tex("A = integral r^2 / 2 dif theta").to_edge(UL, 0.6);
    let mut last = sum(8).gradient(BLUE, TEAL).on(sc);
    sc.play((LaggedStartMap(FadeIn, last, 0.1), Write(formula)));
    for n in [16, 48] {
        let next = sum(n).gradient(BLUE, TEAL).on(sc);
        sc.play((FadeOut(last), FadeIn(next)));
        last = next;
    }
    let area = plane.area(r, 0.0..=TAU).fill(TEAL, 0.45).on(sc);
    sc.play((FadeOut(last), FadeIn(area)));

    let angle = sc.add(ValueTracker(0.0));
    let line = Redraw(move |cx| {
        let (plane, angle) = (cx.get(plane), cx.value(angle));
        plane.tangent(r, angle).stroke(RED, 5.0)
    });
    let tip = Redraw(move |cx| {
        let (plane, angle) = (cx.get(plane), cx.value(angle));
        Dot(plane.c2p(r(angle), angle)).color(RED)
    });
    let (line, tip) = (line.on(sc), tip.on(sc));
    sc.play((Create(line), FadeIn(tip)));
    sc.play(angle.anim().value(TAU).duration(5.0));
    sc.wait(0.5);
}

/// A whirlpool: a field that goes around and toward the center.
#[scene]
fn whirlpool(sc: &mut Scene) {
    let plane = PolarPlane().radius(3.0).on(sc);
    sc.play(Create(plane));
    // how fast it goes away from the center, and how fast around it
    let water = |r: f32, _angle: f32| (-0.25 * r, 2.0 / (r + 0.5));
    let arrows = plane.vector_field(water).on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, arrows, 0.004));
    let lines = plane.stream_lines(water).on(sc);
    sc.play((FadeOut(arrows), Create(lines)));
    sc.play(lines.flow(1.0));
    let leaf = Circle(0.35).fill(YELLOW, 0.8).move_to(plane.at(2.4, 0.5));
    let leaf = leaf.on(sc);
    sc.play(plane.phase_flow(leaf, water).duration(6.0));
    sc.wait(0.5);
}

/// The field of a function of a complex number, with its two zeros.
#[scene]
fn zeros(sc: &mut Scene) {
    let plane = ComplexPlane().numbers().on(sc);
    let f = |z: Complex| z * z - 1.0;
    let name = Tex("f(z) = z^2 - 1").to_edge(UL, 0.5).on(sc);
    sc.play((Create(plane), Write(name)));
    let arrows = plane.vector_field(f).full(8.0).on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, arrows, 0.002));
    let zeros = [-1.0, 1.0].map(|z| Dot(plane.at(z)).color(YELLOW).on(sc));
    sc.play(zeros.map(FadeIn));
    sc.wait(0.5);
    let lines = plane.stream_lines(f).full(8.0).on(sc);
    sc.play((FadeOut(arrows), Create(lines)));
    sc.play(lines.flow(0.5));
    sc.wait(3.0);
}

fn main() {
    fernim::run();
}
