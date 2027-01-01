//! Scenes with a plane, braces and rectangles around things.
//!
//! cargo run -p fernim --example planes -- --list
//! cargo run -p fernim --example planes -- vector -q preview

use fernim::prelude::*;

/// A vector of the plane, its coordinates with braces, and what a matrix does to them.
#[scene]
fn vector(sc: &mut Scene) {
    let plane = NumberPlane()
        .faded_lines(1)
        .numbers()
        .exclude_y([-4.0, 4.0])
        .on(sc);
    sc.play(Create(plane).duration(1.5));

    // drawn again at every instant, so that the tips keep their shape
    let arrow = |(x, y): (f32, f32), color: Color| {
        Redraw(move |cx| {
            let plane = cx.get(plane);
            Arrow(plane.c2p(0.0, 0.0), plane.c2p(x, y)).color(color)
        })
    };
    let v = arrow((2.0, 1.0), YELLOW).on(sc);
    let i = arrow((1.0, 0.0), GREEN).on(sc);
    let j = arrow((0.0, 1.0), RED).on(sc);
    sc.play(Create(v));

    // a brace between two coordinates, and something at its tip
    let across = Brace([plane.at(0.0, 0.0), plane.at(2.0, 0.0)], DOWN).buff(0.45);
    let across = across.on(sc);
    let up = Brace([plane.at(2.0, 0.0), plane.at(2.0, 1.0)], RIGHT).on(sc);
    let two = across.label(Tex("2").color(GREEN)).on(sc);
    let one = up.label(Tex("1").color(RED)).on(sc);
    sc.play((GrowFromCenter(across), FadeIn(two)));
    sc.play((GrowFromCenter(up), FadeIn(one)));

    let colors = [("v", YELLOW), ("2 i", GREEN), ("1 j", RED)];
    let sum = Tex("v = 2 i + 1 j")
        .t2c(colors)
        .font_size(60.0)
        .backdrop(BACKGROUND, 12.0)
        .to_edge(UL, 0.6)
        .on(sc);
    sc.play(Write(sum));

    // the rectangle goes from one term to the other
    let frame = SurroundingRectangle(sum.select("2 i"))
        .color(GREEN)
        .corner_radius(0.1)
        .on(sc);
    sc.play((Create(frame), Create(i)));
    let next = SurroundingRectangle(sum.select("1 j")).color(RED);
    sc.play((Transform(frame, next.corner_radius(0.1)), Create(j)));
    sc.wait(0.6);
    sc.play(FadeOut((frame, across, two, up, one)));

    // all of it goes with the plane, and v is still 2 i + 1 j
    sc.play(
        plane
            .anim()
            .apply_matrix([[1.0, 1.0], [0.0, 1.0]])
            .duration(2.5),
    );
    let whole = SurroundingRectangle(sum).buff(0.25).corner_radius(0.15);
    sc.play(Create(whole));
    sc.wait(1.0);
}

/// The square of a sum as an area, with braces that follow its sides.
#[scene]
fn area(sc: &mut Scene) {
    let (a, corner) = (2.0, Vec3::new(-5.2, 2.0, 0.0));
    let b = sc.add(ValueTracker(1.0));
    // the four pieces, from the corner up and to the left
    let pieces = Redraw(move |cx| {
        let b = cx.value(b);
        let piece = |x: f32, y: f32, w: f32, h: f32, color| {
            let center = corner + Vec3::new(x + w / 2.0, -y - h / 2.0, 0.0);
            Rectangle(w, h)
                .color(color)
                .fill_opacity(0.45)
                .move_to(center)
        };
        vgroup![
            piece(0.0, 0.0, a, a, BLUE),
            piece(a, 0.0, b, a, GREEN),
            piece(0.0, a, a, b, GREEN),
            piece(a, a, b, b, RED),
        ]
    })
    .on(sc);
    sc.play(FadeIn(pieces));

    // each brace goes along the pieces that it measures, however long they are
    for (piece, direction, name) in [(0, UP, "a"), (1, UP, "b"), (0, LEFT, "a"), (2, LEFT, "b")] {
        let brace = Redraw(move |cx| Brace(&cx.get(pieces).children[piece], direction)).on(sc);
        let name = Tex(name);
        let name = Redraw(move |cx| cx.get(brace).label(name.clone())).on(sc);
        sc.play((GrowFromCenter(brace), FadeIn(name)).duration(0.6));
    }

    let formula = Tex("(a + b)^2 = a^2 + 2 a b + b^2")
        .t2c([("a^2", BLUE), ("2 a b", GREEN), ("b^2", RED)])
        .font_size(50.0)
        .move_to((3.3, 0.6))
        .on(sc);
    sc.play(Write(formula));

    let around = |term: &str| {
        let frame = SurroundingRectangle(formula.select(term));
        frame.corner_radius(0.1).buff(0.12)
    };
    let frame = around("a^2").color(BLUE).on(sc);
    sc.play((Create(frame), Circumscribe(pieces.part(&[0]))));
    sc.play((
        Transform(frame, around("2 a b").color(GREEN)),
        Circumscribe(pieces.part(&[1])),
        Circumscribe(pieces.part(&[2])),
    ));
    sc.play((
        Transform(frame, around("b^2").color(RED)),
        Circumscribe(pieces.part(&[3])),
    ));
    sc.play(FadeOut(frame));
    sc.play(b.anim().value(2.2).duration(1.5));
    sc.play(b.anim().value(0.5).duration(1.5));
    sc.wait(0.6);
}

/// A function bends the plane, and what is on it goes with it.
#[scene]
fn bent(sc: &mut Scene) {
    let plane = NumberPlane().faded_lines(1).on(sc);
    let curve = plane.plot(|x| 2.0 * (0.5 * x).cos());
    let curve = curve.stroke(YELLOW, 6.0).on(sc);
    let circle = Circle(1.0)
        .stroke(RED, 6.0)
        .move_to(plane.at(-3.0, -1.0))
        .on(sc);
    sc.play(Create(plane).duration(1.5));
    sc.play((Create(curve), Create(circle)));

    let bend = |p: Vec3| p + Vec3::new(0.5 * p.y.sin(), 0.5 * p.x.sin(), 0.0);
    let all = (
        plane.anim().apply_fn(bend),
        curve.anim().apply_fn(bend),
        circle.anim().apply_fn(bend),
    );
    sc.play(all.duration(3.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
