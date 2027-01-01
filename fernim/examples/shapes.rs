//! Two scenes registered with `#[scene]`.
//!
//! cargo run -p fernim --example shapes -- --list
//! cargo run -p fernim --example shapes -- circle_to_square -q preview

use fernim::prelude::*;

/// A circle is drawn, turns into a square, then fades out.
#[scene]
fn circle_to_square(sc: &mut Scene) {
    let circle = Circle(1.5).stroke(BLUE, 6.0).fill(BLUE, 0.4).on(sc);
    sc.play(Create(circle));
    sc.wait(0.5);
    let square = Square(3.0).stroke(RED, 6.0).fill(RED, 0.4);
    sc.play(Transform(circle, square));
    sc.wait(0.5);
    sc.play(FadeOut(circle));
}

/// Three shapes fade in one after another.
#[scene]
fn fade_in_shapes(sc: &mut Scene) {
    let circle = |color| Circle(1.0).fill(color, 0.8);
    sc.play(FadeIn(circle(GREEN).shift(LEFT * 3.0)));
    sc.play(FadeIn(Square(2.0).fill(YELLOW, 0.8)));
    sc.play(FadeIn(circle(RED).shift(RIGHT * 3.0)));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
