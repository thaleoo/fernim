//! A grid of letters that a function of a complex number rolls up.
//!
//! cargo run --release -p fernim --example letters -- -q preview

use fernim::prelude::*;

/// From blue to red, for `t` from `0` to `1`.
fn shade(t: f32) -> Color {
    let colors = [BLUE, TEAL, GREEN, YELLOW, ORANGE, RED];
    // where `t` falls between two of the colors, and how far from the first of them
    let at = t.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let i = (at as usize).min(colors.len() - 2);
    colors[i].lerp(colors[i + 1], at - i as f32)
}

/// A hundred and forty-four letters in a grid. The exponential rolls it up into rings, and then
/// they go in waves.
#[scene]
fn letters(sc: &mut Scene) {
    // one letter is typeset, and the grid has copies of its outline
    let pi = Tex("pi")
        .font_size(80.0)
        .color(TEAL)
        .into_item()
        .root()
        .clone();
    let letters = Group(vec![pi; 144])
        .arrange_in_grid(12, 0.2)
        .shift(LEFT)
        .on(sc);
    sc.play(LaggedStartMap(GrowFromCenter, letters, 0.015));
    sc.play(letters.anim().shift(RIGHT));
    sc.wait(0.3);

    // a color for each column, from the left to the right one
    let paint = (0..12).map(|i| {
        let color = shade(i as f32 / 11.0);
        letters.column(i).anim().color(color)
    });
    sc.play(LaggedStart(paint.collect::<Vec<_>>(), 0.07));

    // as tall as a full turn, so that the last row ends up next to the first one
    let rolled = |v: &mut VItem| {
        v.fit_height(TAU * 0.975).move_to((-2.05, 0.0));
    };
    sc.play(letters.anim().to(rolled).duration(1.5));
    sc.wait(0.4);
    // e^(x + iy) is at a distance e^x of the origin and turned by y: each column becomes a
    // ring, and what was more to the right is larger
    sc.play(
        letters
            .anim()
            .apply_complex_fn(|z| z.exp() * 0.95)
            .duration(5.0),
    );
    sc.play(letters.anim().rotate_about(TAU / 3.0, ORIGIN).duration(2.5));
    // any function of the plane works too: each point goes from where it is to what it gives
    let waves = |p: Vec3| p + Vec3::new((1.6 * p.y).sin(), (1.6 * p.x).sin(), 0.0) * 0.45;
    sc.play(letters.anim().apply_fn(waves).duration(4.0));
    sc.wait(0.6);
    sc.play(FadeOut(letters));
}

fn main() {
    fernim::run();
}
