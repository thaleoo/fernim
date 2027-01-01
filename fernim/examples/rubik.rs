//! The cube of Rubik: mixed and solved, what its moves are, and one that comes back by itself.
//!
//! cargo run --release -p fernim --features rubik --example rubik -- solve -q preview
//! cargo run --release -p fernim --features rubik --example rubik -- moves -q preview
//! cargo run --release -p fernim --features rubik --example rubik -- order -q preview

use fernim::prelude::*;
use fernim::rubik::*;

/// From above, from the front and a bit from the right, so three faces are seen.
fn corner() -> Camera {
    Camera::default()
        .orbit(35.0 * DEGREES, 62.0 * DEGREES)
        .fov(30.0 * DEGREES)
}

/// It is mixed at random, always the same way, and solved while the camera goes around.
#[scene]
fn solve(sc: &mut Scene) {
    sc.set_camera(corner());
    let cube = sc.add_hidden(RubikCube(3));
    sc.play(FadeIn(cube).scale(0.6));
    let mix = Moves::random(3, 20, &mut Random(12));
    let back = mix.inverse();
    sc.play(Twist(cube, mix).duration(3.0));
    sc.wait(0.6);
    let around = sc.camera().anim().orbit_by(TAU, 0.0);
    sc.play((Twist(cube, back).duration(8.0), around.duration(8.0)));
    sc.wait(1.0);
}

/// Each letter and what it turns, with the six faces next to it.
#[scene]
fn moves(sc: &mut Scene) {
    sc.set_camera(corner());
    let cube = sc.add(RubikCube(3).side(3.4));
    sc.set(cube, |c| {
        c.shift(LEFT * 1.6 + DOWN * 1.1);
    });
    let flat = move |cx: &mut UpdateCx| {
        let net = cx.get(cube).net(0.34);
        net.move_to(RIGHT * 4.2 + DOWN * 0.8).fixed()
    };
    sc.add(Redraw(flat));
    for name in ["R", "U", "F'", "M2", "Rw", "x"] {
        let letter = Text(name).font_size(72.0).fixed().to_edge(UP, 0.5);
        let letter = sc.add_hidden(letter);
        sc.play((Twist(cube, name).each(1.0), FadeIn(letter).duration(0.3)));
        sc.wait(0.3);
        sc.play(FadeOut(letter).duration(0.2));
    }
    sc.wait(0.5);
}

/// The same four moves again and again: after six times it is solved.
#[scene]
fn order(sc: &mut Scene) {
    sc.set_camera(corner());
    let cube = sc.add(RubikCube(3));
    let name = sc.add(Text("R U R' U'").fixed().to_edge(UP, 0.5));
    for i in 1..=6 {
        sc.play(Twist(cube, "R U R' U'").each(0.3));
        let times = Text(format!("{i}"))
            .font_size(60.0)
            .fixed()
            .to_edge(DOWN, 0.5);
        let times = sc.add(times);
        if i == 6 {
            sc.play((times.anim().color(GREEN), name.anim().color(GREEN)));
            sc.play(sc.camera().anim().orbit_by(PI / 2.0, 0.0).duration(1.5));
            sc.wait(1.0);
        } else {
            sc.wait(0.2);
            sc.remove(times);
        }
    }
}

fn main() {
    fernim::run();
}
