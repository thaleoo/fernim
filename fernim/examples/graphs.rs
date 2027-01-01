//! Four scenes with axes, number lines and curves.
//!
//! cargo run -p fernim --example graphs -- --list
//! cargo run -p fernim --example graphs -- parabola -q preview

use fernim::prelude::*;
use fernim::recipes::*;

/// Adds, hidden, a formula that starts at `(x, y)` and a number after it on the same line.
fn row(
    sc: &mut Scene,
    source: &str,
    (x, y): (f32, f32),
    number: DecimalNumber,
) -> (Handle<Tex>, Handle<DecimalNumber>) {
    // The number goes where this 0 is, and replaces it.
    let mut name = Tex(format!("{source} 0"))
        .font_size(52.0)
        .next_to((x, y), RIGHT, 0.0);
    let zero = name.root_mut().children.pop().unwrap();
    let line_up = UP * (y - zero.bottom().y);
    let start = zero.edge(DL) + line_up;
    let number = number.font_size(52.0).next_to(start, UR, 0.0);
    (name.shift(line_up).on(sc), number.on(sc))
}

/// A curve and a point on some axes. The ranges change and everything follows;
/// then the curve and the point change on their own.
#[scene]
fn parabola(sc: &mut Scene) {
    let axes = Axes()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .size(8.0, 4.6)
        .numbers()
        .labels("x", "f(x)")
        .shift(LEFT * 2.2 + DOWN * 0.7)
        .on(sc);
    let title = Title("A parabola and one of its points");
    sc.play((Write(title), Write(axes)).duration(1.2));

    let curve = axes.plot(|x| x * x).stroke(BLUE, 6.0).on(sc);
    let formula = Tex("f(x) = x^2")
        .font_size(60.0)
        .color(BLUE)
        .next_to((2.9, 0.9), UR, 0.0)
        .on(sc);
    sc.play((Create(curve), Write(formula)));

    // The point is pinned to its coordinates. The label is too, and keeps its
    // distance to them.
    let start = axes.at(2.0, 4.0);
    let point = Dot(ORIGIN).radius(0.1).color(YELLOW).pin(start).on(sc);
    let below = sc.get(point).center() + DOWN * 0.1;
    let name = Tex("P")
        .font_size(44.0)
        .color(YELLOW)
        .next_to(below, RIGHT, 0.25)
        .on(sc);
    sc.pin(name, start);
    let down = axes
        .vertical_line(2.0, 4.0)
        .dashed()
        .stroke(YELLOW, 3.0)
        .on(sc);
    let left = axes
        .horizontal_line(2.0, 4.0)
        .dashed()
        .stroke(YELLOW, 3.0)
        .on(sc);

    let number = |value| DecimalNumber(value).color(YELLOW);
    let (x_name, x) = row(sc, "x =", (2.9, -0.5), number(2.0));
    let (y_name, y) = row(sc, "f(x) =", (2.9, -1.5), number(4.0));
    sc.play(FadeIn((point, name, down, left, x_name, x, y_name, y)));

    // From now on, the lines and the numbers read where the point is.
    let read = move |cx: &mut UpdateCx| {
        let p = cx.get(point).center();
        cx.get(axes).p2c(p).unwrap_or_default()
    };
    sc.always_redraw(down, move |cx| {
        let (x, y) = read(cx);
        let line = cx.get(axes).vertical_line(x, y);
        line.dashed().stroke(YELLOW, 3.0)
    });
    sc.always_redraw(left, move |cx| {
        let (x, y) = read(cx);
        let line = cx.get(axes).horizontal_line(x, y);
        line.dashed().stroke(YELLOW, 3.0)
    });
    sc.always(x, move |n, cx| {
        n.set_value(read(cx).0);
    });
    sc.always(y, move |n, cx| {
        n.set_value(read(cx).1);
    });
    sc.wait(0.6);

    let zoom = axes
        .anim()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(0.0..=16.0, 4.0);
    sc.play(zoom.duration(2.0));
    sc.wait(0.6);
    let changes = (
        curve.anim().color(GREEN),
        formula.anim().color(GREEN),
        point.anim().move_to(axes.at(3.0, 9.0)),
        name.anim().move_to(axes.at(3.0, 9.0)),
    );
    sc.play(changes.duration(1.5));
    sc.wait(1.2);
}

/// Rectangles under `1/x` that split in two until they are the area.
#[scene]
fn riemann(sc: &mut Scene) {
    let f = |x: f32| 1.0 / x;
    let bounds = (1.0, 4.0);
    // Each rectangle is as high as the curve at its left side.
    let sum = |n: usize| {
        let width = 3.0 / n as f64;
        let heights = (0..n).map(|i| 1.0 / (1.0 + width * i as f64));
        heights.sum::<f64>() * width
    };

    let axes = Axes()
        .x_range(1.0..=5.0, 1.0)
        .y_range(0.0..=1.25, 0.25)
        .size(6.8, 4.6)
        .numbers()
        .labels("x", "y")
        .shift(LEFT * 2.4 + DOWN * 0.7)
        .on(sc);
    sc.play((Write(Title("The logarithm is an area")), Write(axes)).duration(1.0));

    let curve = axes.plot(f).stroke(BLUE, 6.0);
    let label = Tex("1/x")
        .font_size(44.0)
        .color(BLUE)
        .next_to(axes.at(4.6, f(4.6)), UP, 0.2);
    sc.play((Create(curve), FadeIn(label)).duration(0.8));

    let count = DecimalNumber(4.0).decimals(0);
    let (n_name, n) = row(sc, "n =", (2.3, 1.0), count);
    let total = DecimalNumber(sum(4)).decimals(3).color(GREEN);
    let (total_name, total) = row(sc, "\"sum\" =", (2.3, 0.1), total);
    let mut shown = axes.riemann(f, bounds, 4).fill(GREEN, 0.4).on(sc);
    sc.play((
        FadeIn(shown),
        FadeIn(n_name),
        FadeIn(n),
        FadeIn(total_name),
        FadeIn(total),
    ));
    sc.wait(0.4);

    for count in [8, 16, 32, 64] {
        // The same drawing with each rectangle in two halves of the same
        // height, so that each half goes down to its own.
        let left_side = move |x: f32| {
            let width = 6.0 / count as f32;
            1.0 + ((x - 1.0) / width + 0.01).floor() * width
        };
        let halves = axes
            .riemann(move |x| f(left_side(x)), bounds, count)
            .fill(GREEN, 0.4);
        sc.remove(shown);
        sc.set(n, |n| n.set_value(count as f64));

        shown = axes.riemann(f, bounds, count).fill(GREEN, 0.4).on(sc);
        let split = ReplacementTransform(halves, shown);
        sc.play((split, total.anim().value(sum(count))).duration(0.8));
        sc.wait(0.3);
    }

    sc.play((
        FadeOut(shown),
        FadeIn(axes.area(f, bounds).fill(GREEN, 0.4)),
        Write(
            Tex("integral_1^4 1/x dif x = ln 4")
                .font_size(52.0)
                .next_to((2.3, -2.4), UR, 0.0),
        ),
        total.anim().value(4f64.ln()),
    ));
    sc.wait(1.5);
}

/// A tangent that goes along a curve, with its slope. All that changes by itself follows a text,
/// so a file can have the whole scene.
#[scene]
fn tangent(sc: &mut Scene) {
    let f = "2 + sin(x)";
    let axes = Axes()
        .x_range(0.0..=7.0, 1.0)
        .y_range(0.0..=3.0, 1.0)
        .size(11.0, 4.8)
        .numbers()
        .labels("x", "f(x)")
        .shift(DOWN * 0.7)
        .on(sc);
    sc.play((Write(Title("The slope of the tangent")), Write(axes)));

    sc.play((
        Create(axes.plot_expr(f).stroke(BLUE, 6.0)),
        Write(
            Tex("f(x) = 2 + sin x")
                .font_size(52.0)
                .color(BLUE)
                .pin(axes.at(1.8, 0.7)),
        ),
    ));

    let x = sc.add(ValueTracker(1.0));
    sc.name(x, "x");
    sc.name(axes, "axes");
    let line = axes.tangent_expr(f, 1.0).stroke(YELLOW, 5.0);
    let line = line.live("x", "x").on(sc);
    let point = Dot(ORIGIN).radius(0.1).on(sc);
    sc.live(point, "move_to", "axes(x, 2 + sin(x))");
    let slope = DecimalNumber(0.0).color(YELLOW);
    let (name, slope) = row(sc, "\"slope\" =", (1.0, 1.7), slope);
    sc.live(slope, "value", "cos(x)");
    sc.play((Create(line), FadeIn((point, name, slope))).duration(0.8));

    sc.wait(0.5);
    sc.play(x.anim().value(6.0).duration(5.0));
    sc.wait(1.0);
}

/// Three changes of range that close in on the square root of two.
#[scene]
fn number_line(sc: &mut Scene) {
    let root = 2f32.sqrt();
    let line = NumberLine().range(0.0..=3.0, 1.0).numbers().on(sc);
    sc.play((Write(Title("Where is $sqrt(2)$ on the line?")), Write(line)));

    let point = line.at(root);
    let dot = Dot(ORIGIN).radius(0.12).color(YELLOW).pin(point);
    let name = Tex("sqrt(2)")
        .font_size(52.0)
        .color(YELLOW)
        .next_to(point, UP, 0.35)
        .on(sc);
    sc.pin(name, point);

    let between = |source: &str| {
        Tex(source)
            .font_size(64.0)
            .t2c([("sqrt(2)", YELLOW)])
            .move_to(DOWN * 2.2)
    };
    let mut bounds = between("1 < sqrt(2) < 2").on(sc);
    sc.play((FadeIn(dot), FadeIn(name), FadeIn(bounds)).duration(0.7));
    sc.wait(0.6);

    for (min, max, step, source) in [
        (1.0, 2.0, 0.1, "1.4 < sqrt(2) < 1.5"),
        (1.4, 1.5, 0.01, "1.41 < sqrt(2) < 1.42"),
        (1.41, 1.42, 0.001, "1.414 < sqrt(2) < 1.415"),
    ] {
        sc.play(line.anim().range(min..=max, step).duration(1.5));
        sc.play(FadeOut(bounds).duration(0.2));
        bounds = between(source).on(sc);
        sc.play(FadeIn(bounds).duration(0.4));
        sc.wait(0.6);
    }
    sc.wait(0.4);
}

fn main() {
    fernim::run();
}
