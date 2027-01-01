//! A roulette with eight numbers. All of it is drawn again at every instant from two values.
//!
//! cargo run --release -p fernim --example roulette -- -q preview

use fernim::prelude::*;

/// The color of each piece of the wheel.
const COLORS: [Color; 8] = [BLUE, TEAL, GREEN, YELLOW, ORANGE, RED, PINK, PURPLE];
/// The angle of a piece.
const PIECE: f32 = TAU / 8.0;

/// The piece that is at the top when the wheel has turned this much.
fn at_the_top(turned: f32) -> usize {
    ((PI / 2.0 - turned).rem_euclid(TAU) / PIECE) as usize % 8
}

/// A wheel with eight pieces that spins, slows down and stops at one, which comes out.
#[scene]
fn roulette(sc: &mut Scene) {
    // how much it has turned, in radians: all the rest is drawn from this number
    let turned = sc.add(ValueTracker(0.0));
    // and how far the piece at the top comes out
    let out = sc.add(ValueTracker(0.0));

    let pieces = Redraw(move |cx| {
        let (turned, out) = (cx.value(turned), cx.value(out));
        let pieces = COLORS.iter().enumerate().map(|(i, color)| {
            let start = turned + PIECE * i as f32;
            let middle = start + PIECE / 2.0;
            let is_first = i == at_the_top(turned);
            // all of them are a little apart, and the one at the top is brighter
            let away = 0.08 + if is_first { out } else { 0.0 };
            Sector(2.6, start, PIECE)
                .fill(*color, if is_first { 1.0 } else { 0.6 })
                .stroke(*color, 2.0)
                .shift(Vec3::new(middle.cos(), middle.sin(), 0.0) * away)
        });
        Group(pieces)
    });
    let pieces = pieces.on(sc);

    // the numbers go with the pieces, but they are always upright
    let numbers: Vec<_> = (0..8)
        .map(|i| {
            let number = Text(format!("{}", i + 1)).font_size(56.0).on(sc);
            sc.always(number, move |number: &mut Text, cx| {
                let turned = cx.value(turned);
                let out = if i == at_the_top(turned) {
                    cx.value(out)
                } else {
                    0.0
                };
                let angle = turned + PIECE * (i as f32 + 0.5);
                let at = Vec3::new(angle.cos(), angle.sin(), 0.0) * (1.8 + out);
                number.move_to(at);
            });
            number
        })
        .collect();
    let needle = Triangle(0.28).fill(WHITE, 1.0).stroke(WHITE, 0.0);
    let needle = needle.rotate(PI).move_to((0.0, 3.1)).on(sc);

    sc.play(GrowFromCenter(pieces).duration(1.5));
    sc.play((FadeIn(numbers), FadeIn(needle)));
    // five turns and a bit, fast at first and slower and slower
    let spin = turned.anim().value(5.2 * TAU);
    sc.play(spin.rate(ease_out_quart).duration(7.0));
    sc.play((
        out.anim().value(0.7).rate(ease_out_back),
        needle.anim().shift(UP * 0.6),
    ));
    sc.wait(1.5);
}

fn main() {
    fernim::run();
}
