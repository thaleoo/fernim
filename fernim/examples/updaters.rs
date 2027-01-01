//! Things that depend on others at every instant: an arrow between two shapes that do not stay
//! still, and a box that measures itself.
//!
//! cargo run --release -p fernim --example updaters -- --list
//! cargo run --release -p fernim --example updaters -- pointing -q preview

use fernim::prelude::*;

/// An arrow that always goes from the edge of a circle to that of a square, with how long it is.
/// The square turns, moves and changes its color, and nothing else in the scene knows how.
#[scene]
fn pointing(sc: &mut Scene) {
    let circle = Circle(0.6)
        .fill(BLUE, 0.7)
        .stroke(BLUE, 4.0)
        .shift(RIGHT * 4.2)
        .on(sc);
    let square = Square(1.1)
        .fill(YELLOW, 0.7)
        .stroke(YELLOW, 4.0)
        .move_to((-3.4, 1.8))
        .on(sc);

    // from where to where: the two centers, less the size of each one
    let ends = move |cx: &mut UpdateCx| {
        let from = cx.get(circle).center();
        let to = cx.get(square).center();
        let along = (to - from).normalize_or(RIGHT);
        (from + along * 0.75, to - along * 0.95)
    };
    let arrow = Redraw(move |cx| {
        let (from, to) = ends(cx);
        Arrow(from, to).stroke(WHITE, 5.0)
    });
    let length = Redraw(move |cx| {
        let (from, to) = ends(cx);
        let across = OUT.cross((to - from).normalize_or(RIGHT));
        // on the side that looks up
        let across = if across.y < 0.0 { -across } else { across };
        let length = DecimalNumber(from.distance(to)).font_size(36.0);
        length.move_to(from.midpoint(to) + across * 0.4)
    });
    sc.play((GrowFromCenter(circle), GrowFromCenter(square)));
    sc.play((FadeIn(arrow), FadeIn(length)));

    // now they start to move, and each one leaves a trace
    sc.add(circle.trace().stroke(BLUE, 3.0).last(1.5));
    sc.add(square.trace().stroke(YELLOW, 3.0).last(1.5));
    sc.always(circle, |circle: &mut VItem, cx| {
        let t = cx.t_local();
        circle.move_to((2.6 + 1.6 * (0.7 * t).cos(), 2.2 * (1.1 * t).sin()));
    });
    // An item can have several: each one goes after the one before.
    sc.always(square, |square: &mut VItem, cx| {
        square.rotate(cx.t_local() * 1.5);
    });
    sc.always(square, |square: &mut VItem, cx| {
        let t = cx.t_local();
        square.move_to((-2.2 - 1.2 * (0.5 * t).cos(), 1.8 * (0.9 * t).cos()));
    });
    sc.always(square, |square: &mut VItem, cx| {
        let part = 0.5 - 0.5 * (cx.t_local() * 0.9).cos();
        let color = YELLOW.lerp(RED, part);
        square.fill(color, 0.7).stroke(color, 4.0);
    });
    sc.wait(10.0);
}

/// A box with the braces and the numbers of its sides, and its area. Only its size is animated.
#[scene]
fn measures(sc: &mut Scene) {
    let [width, height] = [3.0, 2.0].map(|size| sc.add(ValueTracker(size)));
    let card = Redraw(move |cx| {
        let (width, height) = (cx.value(width), cx.value(height));
        // from cold to hot, for an area from 2 to 32
        let color = BLUE.lerp(RED, ((width * height - 2.0) / 30.0).clamp(0.0, 1.0));
        Rectangle(width, height).fill(color, 0.5).stroke(color, 4.0)
    });
    let card = card.on(sc);
    let braces = [DOWN, RIGHT].map(|side| Redraw(move |cx| Brace(&cx.get(card), side)).on(sc));
    let sizes = [width, height];
    let numbers = [0, 1].map(|i| {
        let number = Redraw(move |cx| {
            let size = f64::from(cx.value(sizes[i]));
            cx.get(braces[i]).label(DecimalNumber(size).font_size(40.0))
        });
        number.on(sc)
    });
    let area = Redraw(move |cx| {
        let area = cx.value(width) * cx.value(height);
        let number = DecimalNumber(area).decimals(1).unit(" $\"cm\"^2$");
        // it always fits in the box
        let size = 26.0 + 5.0 * cx.value(width);
        number.font_size(size).move_to(cx.get(card).center())
    });
    let area = area.on(sc);

    sc.play(Create(card));
    sc.play((FadeIn(braces), FadeIn(numbers), FadeIn(area)));
    for size in [(7.0, 2.0), (7.0, 4.5), (2.2, 4.5), (2.2, 1.0), (5.0, 3.0)] {
        let change = (width.anim().value(size.0), height.anim().value(size.1));
        sc.play(change.duration(1.6));
        sc.wait(0.4);
    }
    sc.wait(0.6);
}

fn main() {
    fernim::run();
}
