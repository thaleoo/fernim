//! The circle scene, listed by hand: no attribute, no registry. It stops on
//! the square, so `-s` saves a picture with something in it.
//!
//! cargo run -p fernim --example explicit -- -s

use fernim::prelude::*;

fn circle_to_square(sc: &mut Scene) {
    let circle = Circle(1.5).stroke(BLUE, 6.0).fill(BLUE, 0.4).on(sc);
    sc.play(Create(circle));
    sc.wait(0.5);
    let square = Square(3.0).stroke(RED, 6.0).fill(RED, 0.4);
    sc.play(Transform(circle, square));
    sc.wait(0.5);
}

fn main() {
    fernim::run_scenes(scenes![circle_to_square]);
}
