//! A short lesson made with `fernim::recipes`: a title, captions, numbered steps and a clean
//! screen in between.
//!
//! cargo run -p fernim --example lesson
//! cargo run -p fernim --example lesson -- -q preview

use fernim::prelude::*;
use fernim::recipes::*;

/// The line through two points of a parabola turns into its tangent, and then three steps
/// find the slope.
#[scene]
fn derivative(sc: &mut Scene) {
    sc.set_theme(Theme().accent(YELLOW)); // optional

    let title = Title("The derivative").on(sc);
    sc.play(Write(title));
    sc.play(FadeIn(Subtitle("On a parabola", title)));

    // `size` leaves room for the texts above and below, also in a vertical video: a scene made
    // with a `SceneConfig` of 1080x1920. At each side there is 0.7, for the margin and the
    // numbers.
    let width = (sc.frame().width() - 1.4).min(8.0);
    let axes = Axes()
        .x_range(-1.0..=3.0, 1.0)
        .y_range(-3.0..=9.0, 3.0)
        .size(width, 4.2)
        .numbers()
        .shift(DOWN * 0.85) // two texts above, and one below
        .on(sc);
    let caption = Caption("The parabola $y = x^2$", axes).on(sc);
    sc.play((Create(axes), FadeIn(caption)));
    sc.play(Create(axes.plot_expr("x^2").stroke(BLUE, 5.0)));
    sc.wait(0.5);

    // One point stays at 1, and `h` is how far the other one is.
    let h = sc.add(ValueTracker(1.5));
    sc.name(h, "h");
    sc.name(axes, "axes");
    let line = axes.secant_expr("x^2", 1.0, 2.5).stroke(YELLOW, 4.0);
    let line = line.live("x2", "1 + h").on(sc);
    let point = Dot(ORIGIN).on(sc);
    sc.live(point, "move_to", "axes(1 + h, (1 + h)^2)");
    sc.play((
        title.retitle("The secant"),
        caption.retitle("It goes through two points"),
        FadeIn(Dot(ORIGIN).pin(axes.at(1.0, 1.0))),
        FadeIn(point),
        Create(line),
    ));
    sc.wait(0.5);
    sc.play(h.anim().value(0.0).duration(3.0));
    sc.play((
        title.retitle("The tangent"),
        caption.retitle("It touches at one point"),
    ));
    sc.wait(1.0);

    // all but the title, which has other words
    sc.play((Clear().keep(title), title.retitle("Its slope")));
    let steps = Steps([
        "The slope of the secant is $((x + h)^2 - x^2) / h$",
        "Expanded, it is $2 x + h$",
        "If $h -> 0$, it becomes $2 x$",
    ])
    .on(sc);
    for n in 1..=3 {
        sc.play(steps.step(n));
        sc.wait(1.0);
    }
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
