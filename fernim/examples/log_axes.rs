//! Logarithmic axes: what grows by multiplying, seen as a straight line.
//!
//! cargo run --release -p fernim --example log_axes -- growth -q preview
//! cargo run --release -p fernim --example log_axes -- powers -q preview
//! cargo run --release -p fernim --example log_axes -- filter -q preview

use fernim::prelude::*;

/// Something that doubles every day, on two pairs of axes that only differ in the scale of y.
#[scene]
fn growth(sc: &mut Scene) {
    let cases = |day: f32| 2f32.powf(day);
    let base = || {
        Axes()
            .x_range(0.0..=10.0, 2.0)
            .size(4.8, 4.6)
            .stroke(GRAY, 2.0)
    };
    let plain = base().y_range(0.0..=1000.0, 200.0).numbers();
    let plain = plain.shift(LEFT * 2.9 + DOWN * 0.5).on(sc);
    let log = base().y_log().y_range(1.0..=1000.0, 1.0).faded_lines(1);
    let log = log.numbers().shift(RIGHT * 4.1 + DOWN * 0.5).on(sc);

    let names = [("Linear", plain), ("Logarithmic", log)].map(|(name, axes)| {
        let top = sc.get(axes).c2p(5.0, 1000.0);
        Text(name).font_size(36.0).move_to(top + UP * 0.8).on(sc)
    });
    sc.play((Write(plain), Write(log)));
    sc.play((Write(names[0]), Write(names[1])));

    let day = ValueTracker(0.01).on(sc);
    for (axes, color) in [(plain, BLUE), (log, YELLOW)] {
        sc.add(Redraw(move |cx| {
            let (axes, day) = (cx.get(axes), cx.value(day));
            let dot = Dot(axes.c2p(day, cases(day))).radius(0.09).color(color);
            vgroup![axes.plot(cases).domain(0.0..=day).color(color), dot]
        }));
    }
    sc.play(day.anim().value(10.0).rate(linear).duration(4.0));
    sc.wait(0.5);

    // ten days more: a thousand times as much is only as far as the first thousand was
    let more = |b: AnimBuilder<Axes>| b.x_range(0.0..=20.0, 4.0).duration(3.0);
    sc.play((
        more(plain.anim()).y_range(0.0..=1e6, 2e5),
        more(log.anim()).y_range(1.0..=1e6, 1.0),
    ));
    sc.play(day.anim().value(20.0).duration(2.0));
    sc.wait(1.0);
}

/// On two logarithmic axes the powers of x are straight lines, and the exponent is the slope.
#[scene]
fn powers(sc: &mut Scene) {
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(1.0..=100.0, 1.0)
        .y_range(1.0..=1e4, 1.0)
        .size(6.0, 6.0)
        .stroke(GRAY, 2.0)
        .grid()
        .faded_lines(1)
        .numbers()
        .shift(LEFT * 1.5)
        .on(sc);
    sc.play(Write(axes).duration(1.5));
    let powers = [
        (0.5, "sqrt(x)", TEAL),
        (1.0, "x", GREEN),
        (2.0, "x^2", YELLOW),
    ];
    for (exponent, name, color) in powers {
        let curve = axes.plot(move |x| x.powf(exponent)).color(color).on(sc);
        let end = axes.at(100.0, 100f32.powf(exponent));
        let name = Tex(name).color(color).next_to(end, RIGHT, 0.25).on(sc);
        sc.pin(name, end);
        sc.play((Create(curve), FadeIn(name)));
    }
    sc.wait(0.5);
    sc.play(
        axes.anim()
            .x_range(0.01..=100.0, 1.0)
            .y_range(1e-4..=1e4, 2.0)
            .duration(3.0),
    );
    sc.wait(1.0);
}

/// How much of each frequency goes through a filter that takes the high ones away.
#[scene]
fn filter(sc: &mut Scene) {
    let cut = ValueTracker(2000.0).on(sc);
    let axes = Axes()
        .x_log()
        .y_log()
        .x_range(20.0..=20_000.0, 1.0)
        .y_range(0.001..=1.0, 1.0)
        .size(11.0, 5.5)
        .stroke(GRAY, 2.0)
        .grid()
        .faded_lines(1)
        .numbers()
        .labels("\"Hz\"", "\"gain\"")
        .on(sc);
    sc.play(Write(axes).duration(1.5));
    let shown = Redraw(move |cx| {
        let (axes, cut) = (cx.get(axes), cx.value(cut));
        let gain = move |f: f32| 1.0 / (1.0 + (f / cut).powi(4)).sqrt();
        let through = axes.area(gain, 20.0..=20_000.0).fill(TEAL, 0.35);
        vgroup![through, axes.plot(gain).color(TEAL)]
    });
    let shown = shown.on(sc);
    sc.play(FadeIn(shown));
    for to in [700.0, 10_000.0, 2000.0] {
        sc.play(cut.anim().value(to).duration(1.5));
    }
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
