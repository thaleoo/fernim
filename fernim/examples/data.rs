//! Two scenes made from text: formulas and rates that could come from a file or a window.
//!
//! cargo run -p fernim --example data -- --list
//! cargo run -p fernim --example data -- formulas -q preview

use fernim::prelude::*;

/// Each one is the curve and its label.
const FORMULAS: [&str; 4] = ["x^2 - 2", "2 sin(x)", "x cos(2x)/2", "3 e^(-x^2) - 1"];

/// A curve that goes from one formula to the next.
#[scene]
fn formulas(sc: &mut Scene) {
    let plane = NumberPlane().faded_lines(1).on(sc);
    sc.play(Create(plane));

    let colors = [YELLOW, TEAL, GREEN, RED];
    let mut last: Option<(Handle<Graph>, Handle<Tex>)> = None;
    for (text, color) in FORMULAS.into_iter().zip(colors) {
        let curve = plane.plot_expr(text).stroke(color, 6.0).on(sc);
        let label = Tex(format!("f(x) = {text}"))
            .color(color)
            .font_size(46.0)
            .backdrop(BACKGROUND, 12.0)
            .to_edge(UL, 0.5)
            .on(sc);
        match last {
            None => sc.play((Create(curve), Write(label)).duration(1.5)),
            Some((curve0, label0)) => sc.play((
                ReplacementTransform(curve0, curve),
                FadeOut(label0).duration(0.5),
                FadeIn(label),
            )),
        }
        sc.wait(0.8);
        last = Some((curve, label));
    }

    // the last one is sampled again, from its text
    sc.play(plane.anim().x_range(-4.0..=4.0, 1.0).duration(2.0));
    sc.wait(0.5);
}

/// The same movement at different rates, each one from its name.
#[scene]
fn rates(sc: &mut Scene) {
    let names = [
        "linear",
        "smooth",
        "ease_out_bounce",
        "there_and_back",
        "running_start(-0.5)",
        "squish(smooth, 0.3, 0.7)",
    ];
    let colors = [BLUE, TEAL, GREEN, YELLOW, RED, PURPLE];
    let (start, end) = (-0.5, 6.0);
    let mut runs = Vec::new();
    for (i, (name, color)) in names.into_iter().zip(colors).enumerate() {
        let y = 2.75 - 1.1 * i as f32;
        sc.add(Text(format!("`{name}`")).font_size(30.0).move_to((-4.0, y)));
        sc.add(Line((start, y), (end, y)).stroke(GRAY, 2.0));
        let dot = sc.add(Dot((start, y)).radius(0.16).color(color));
        let rate = Rate::named(name).expect("it is one of fernim");
        runs.push(dot.anim().move_to((end, y)).rate(rate));
    }
    sc.wait(0.5);
    sc.play(runs.duration(3.0));
    sc.wait(0.8);
}

fn main() {
    fernim::run();
}
