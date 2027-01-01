//! Videos to put over others, and one that goes round for ever.
//!
//! cargo run --release -p fernim --example overlay -- label -t
//! cargo run --release -p fernim --example overlay -- label -t --format webm
//! cargo run --release -p fernim --example overlay -- turns -q preview --format gif

use fernim::prelude::*;

/// A label for the corner of a recording: with `-t` there is nothing behind it.
#[scene]
fn label(sc: &mut Scene) {
    let name = Text("Ada Lovelace").font_size(52.0);
    let about = Text("The first program").font_size(32.0).color(YELLOW);
    let words = vgroup![name, about].arrange(DOWN, 0.18);
    let card = RoundedRectangle(4.6, 1.5, 0.2)
        .fill(BLACK, 0.6)
        .stroke(YELLOW, 3.0);
    let card = card.to_edge(DL, 0.6).on(sc);
    let words = words.move_to(card).on(sc);

    sc.play((FadeIn(card).shift(RIGHT), FadeIn(words).shift(RIGHT * 2.0)));
    sc.play(ShowPassingFlash(card).color(WHITE));
    sc.wait(1.0);
    sc.play(FadeOut((card, words)).shift(LEFT));
}

/// It ends as it starts, so as a GIF it goes round without a cut.
#[scene]
fn turns(sc: &mut Scene) {
    let colors = [BLUE, TEAL, GREEN, YELLOW, ORANGE, RED];
    let petals = colors.map(|color| Ellipse(1.5, 0.55).fill(color, 0.6).stroke(color, 4.0));
    let petals = (0..6).map(|i| {
        let petal = petals[i].clone().shift(RIGHT * 1.6);
        petal.rotate_about(TAU * i as f32 / 6.0, ORIGIN)
    });
    let flower = Group(petals).on(sc);
    let turn = flower.anim().rotate_about(TAU, ORIGIN);
    sc.play(turn.duration(4.0).rate(linear));
}

fn main() {
    fernim::run();
}
