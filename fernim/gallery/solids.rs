//! A torus, a cylinder and a cone that turn into each other, seen in four ways at once: as a
//! chessboard, as a net of lines, smooth and with axes, and as dots.
//!
//! cargo run --release -p fernim --example solids -- -q preview

use fernim::core::scene::Inset;
use fernim::prelude::*;

/// How many cells there are around each solid and along it. All have the same, so that each cell
/// of one has its own in the next one.
const CELLS: (usize, usize) = (56, 32);

/// The three solids, as the surfaces that they are.
fn solids() -> [Surface; 3] {
    let (nu, nv) = CELLS;
    [
        Torus(2.0, 0.9).surface(),
        Cylinder(1.7, 3.6).surface(),
        Cone(2.0, 3.8).surface(),
    ]
    .map(|solid| solid.resolution(nu, nv))
}

/// The three axes through `center`.
fn axes(center: Vec3) -> VItem {
    let line = |along: Vec3, color| {
        Line(center - along * 3.2, center + along * 3.2)
            .stroke(color, 3.0)
            .build()
    };
    vgroup![line(RIGHT, RED), line(UP, GREEN), line(OUT, BLUE)]
}

#[scene]
fn solids_in_four_ways(sc: &mut Scene) {
    // Each way is somewhere else in the scene, far above the one before, where the camera never
    // looks. What is seen of each one is in a quarter of the screen.
    let place = |way: usize| OUT * 60.0 * way as f32;
    let heat = Paint::gradient(IN * 2.0, OUT * 2.0, [BLUE, TEAL, YELLOW]);
    let draw = |way: usize, solid: Surface| -> VItem {
        let drawn = match way {
            0 => solid.checkerboard([BLUE_D, BLUE_B]).build(),
            1 => solid.fill(TEAL, 1.0).wireframe(),
            2 => solid.fill(Color::rgb(0.80, 0.38, 0.22), 1.0).build(),
            _ => solid.fill(heat.clone(), 1.0).dots(),
        };
        drawn.shift(place(way))
    };
    let [torus, cylinder, cone] = solids();
    let shapes = [0, 1, 2, 3].map(|way| draw(way, torus.clone()).on(sc));
    let axes = axes(place(2)).on(sc);

    let (width, height) = (sc.frame().width() / 2.0, sc.frame().height() / 2.0);
    let backs = ["#10142b", "#0d1a22", "#1f1710", "#14101f"];
    for (way, corner) in [UL, UR, DL, DR].into_iter().enumerate() {
        sc.add(
            Inset(width, height)
                .to_edge(corner, 0.0)
                .look_at(place(way), 6.0)
                .background(backs[way])
                .border(GRAY, 2.0),
        );
    }

    // The views look from where the camera of the scene does, so all of them turn with it.
    let camera = sc.camera();
    sc.always(camera, |camera, cx| {
        let turns = cx.t_local() / 9.0;
        camera.theta = TAU * turns;
        camera.phi = (62.0 - 24.0 * (TAU * turns * 0.75).sin()) * DEGREES;
        camera.fov = 35.0 * DEGREES;
    });

    sc.play(Create(shapes).duration(2.0));
    sc.play(FadeIn(axes));
    sc.wait(1.0);
    for solid in [cylinder, cone, torus] {
        let change = [0, 1, 2, 3].map(|way| Transform(shapes[way], draw(way, solid.clone())));
        sc.play(change.duration(1.5));
        sc.wait(2.2);
    }
}

fn main() {
    fernim::run();
}
