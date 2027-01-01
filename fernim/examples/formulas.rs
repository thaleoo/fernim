//! Four scenes with text and formulas.
//!
//! cargo run -p fernim --example formulas -- --list
//! cargo run -p fernim --example formulas -- pythagoras -q preview

use fernim::prelude::*;

/// A title typed letter by letter, a right triangle, and the formula of its
/// sides rearranged twice.
#[scene]
fn pythagoras(sc: &mut Scene) {
    let sides = [("a", BLUE), ("b", GREEN), ("c", YELLOW)];

    sc.play(AddTextLetterByLetter(
        Text("The Pythagorean theorem")
            .font_size(64.0)
            .to_edge(UP, 0.7),
    ));

    // The right angle is at the lower right corner.
    let (left, right, top) = (
        Vec3::new(-5.6, -2.0, 0.0),
        Vec3::new(-1.6, -2.0, 0.0),
        Vec3::new(-1.6, 1.0, 0.0),
    );
    let side = |from, to, color| Line(from, to).stroke(color, 8.0);
    let label = |name, at, direction| {
        Tex(name)
            .font_size(56.0)
            .t2c(sides)
            .next_to(at, direction, 0.2)
    };
    sc.play((
        Create(vgroup![
            side(right, top, BLUE),
            side(left, right, GREEN),
            side(top, left, YELLOW),
        ]),
        FadeIn(vgroup![
            label("a", (right + top) / 2.0, RIGHT),
            label("b", (left + right) / 2.0, DOWN),
            label("c", (top + left) / 2.0, UL),
        ]),
    ));

    let formula = |source: &str| Tex(source).font_size(80.0).t2c(sides).move_to((3.2, -0.5));
    let sum = formula("a^2 + b^2 = c^2").on(sc);
    let swapped = formula("c^2 = a^2 + b^2").on(sc);
    sc.play(Write(sum).duration(1.5));
    sc.wait(0.5);
    // In an arc, the two sides pass one above the other. With less than this,
    // the `=` would touch the exponents.
    sc.play(
        TransformMatchingStrings(sum, swapped)
            .path_arc(0.75 * PI)
            .duration(1.2),
    );
    sc.wait(0.5);
    // Paired like this, the exponent of `c` shrinks into the `c`. Left alone,
    // it would drift to the middle of the new formula as it fades.
    sc.play(
        TransformMatchingStrings(swapped, formula("c = sqrt(a^2 + b^2)"))
            .map([("c^2", "c")])
            .path_arc(PI / 2.0)
            .duration(1.2),
    );
    sc.wait(1.0);
}

/// The five constants of Euler's identity, one after another.
#[scene]
fn euler(sc: &mut Scene) {
    let formula = Tex("e^(i pi) + 1 = 0")
        .font_size(160.0)
        .shift(UP * 0.6)
        .on(sc);
    sc.play(Write(formula).duration(1.5));

    let constants = [
        ("e", BLUE, "the base of the natural logarithm"),
        ("i", RED, "the imaginary unit"),
        ("pi", YELLOW, "half a turn, in radians"),
        ("1", GREEN, "multiplying by it changes nothing"),
        ("0", ORANGE, "adding it changes nothing"),
    ];
    for (source, color, meaning) in constants {
        let caption = Text(meaning)
            .font_size(52.0)
            .color(color)
            .shift(DOWN * 2.0)
            .on(sc);
        // `"i"` is only the lone `i`: the one in `pi` is part of a π.
        let part = formula.select(source);
        let grow = part.anim().scale(1.2).color(color);
        sc.play((grow, FadeIn(caption)).duration(0.4));
        sc.play(part.anim().scale(1.0 / 1.2).duration(0.4));
        sc.wait(0.3);
        sc.play(FadeOut(caption).duration(0.2));
    }
    sc.wait(0.7);
}

/// Adds a formula at the height `y`, and a number that starts where the formula ends.
fn row(sc: &mut Scene, source: &str, y: f32, number: DecimalNumber) -> Handle<DecimalNumber> {
    let name = sc.add(Tex(source).font_size(72.0).next_to((0.5, y), UR, 0.0));
    let end = sc.get(name).root().edge(DR) + RIGHT * 0.32;
    sc.add(number.font_size(72.0).next_to(end, UR, 0.0))
}

/// A circle whose radius is a tracker; the numbers read it on every frame.
#[scene]
fn counter(sc: &mut Scene) {
    let center = LEFT * 3.7;
    let radius = sc.add(ValueTracker(1.0));

    sc.add(Redraw(move |cx| {
        Circle(cx.value(radius))
            .color(BLUE)
            .stroke_width(6.0)
            .fill_opacity(0.35)
            .move_to(center)
    }));
    sc.add(Redraw(move |cx| {
        Line(center, center + RIGHT * cx.value(radius)).stroke(YELLOW, 6.0)
    }));

    let length = row(sc, "r =", 0.6, DecimalNumber(1.0).unit(" cm").color(YELLOW));
    let area = row(
        sc,
        "A =",
        -1.0,
        DecimalNumber(PI).unit(" $\"cm\"^2$").color(BLUE),
    );
    sc.always(length, move |n, cx| {
        n.set_value(cx.value(radius));
    });
    sc.always(area, move |n, cx| {
        let r = f64::from(cx.value(radius));
        n.set_value(std::f64::consts::PI * r * r);
    });

    sc.wait(0.7);
    sc.play(radius.anim().value(3.0).duration(2.5));
    sc.wait(0.6);
    sc.play(radius.anim().value(2.0).duration(1.5));
    sc.wait(0.8);
}

/// A paragraph in Spanish, wrapped, with formulas in the middle of the text.
#[scene]
fn paragraph(sc: &mut Scene) {
    let text = Text(
        "The diagonal of a square with side~$1$ is $sqrt(2)$ long. \
         The Pythagoreans dreamt of writing it as a fraction $p\\/q$, \
         but then $p^2 = 2 q^2$, and there are no such positive integers: \
         $sqrt(2)$ is an *irrational* number.",
    )
    .font_size(54.0)
    .wrap(12.0)
    .t2c([
        ("sqrt(2)", YELLOW),
        ("p^2 = 2 q^2", BLUE),
        ("irrational", RED),
    ]);
    sc.play(Write(text).duration(5.0));
    sc.wait(1.5);
}

fn main() {
    fernim::run();
}
