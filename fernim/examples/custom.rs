//! An item and an animation of one's own: gears that turn together, and one that jumps.
//!
//! cargo run -p fernim --example custom -- -q hd

use fernim::core::scene::Recorder;
use fernim::prelude::*;

/// A gear. Its drawing is `root`, and it remembers how many teeth it has.
#[derive(Clone, Visual)]
struct Gear {
    root: VItem,
    teeth: usize,
}

/// How far from the center the teeth of two gears meet, for each tooth.
const PER_TOOTH: f32 = 0.11;

#[allow(non_snake_case)] // to write it as those of fernim
fn Gear(teeth: usize) -> Gear {
    let radius = PER_TOOTH * teeth as f32;
    // each tooth has four corners: up its side, along its top, down, and to the next one
    let corner = |i: usize| {
        let (tooth, k) = (i / 4, i % 4);
        let turn = tooth as f32 + [-0.27, -0.13, 0.13, 0.27][k];
        let r = radius + [-0.12, 0.12, 0.12, -0.12][k];
        Vec3::from(Complex::polar(r, TAU * turn / teeth as f32))
    };
    let body = Polygon((0..4 * teeth).map(corner));
    let mark = Dot(RIGHT * (radius - 0.35)).color(BACKGROUND);
    let root = vgroup![body, Dot(ORIGIN).radius(0.14).color(BACKGROUND), mark];
    Gear { root, teeth }
}

/// Turns some gears as if the first one moved the others: the more teeth, the slower.
struct Mesh {
    gears: [Handle<Gear>; 3],
    /// Of the first one.
    turns: f32,
}

impl Animation for Mesh {
    fn duration(&self) -> f32 {
        4.0
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let first = rec.state(self.gears[0]).teeth as f32;
        for (i, gear) in self.gears.into_iter().enumerate() {
            let from = rec.state(gear).clone();
            let side = if i % 2 == 0 { 1.0 } else { -1.0 }; // each one against the one before
            let angle = side * self.turns * TAU * first / from.teeth as f32;
            let center = from.root().center();
            rec.animate(gear, 0.0, 4.0, Rate::default(), move |t: f32| {
                let mut now = from.clone();
                now.root_mut().rotate_about(angle * t, center);
                now
            });
        }
    }
}

#[scene]
fn gears(sc: &mut Scene) {
    let mut x = -5.3; // where the next one starts
    let all = [(16, BLUE, 0.0), (8, YELLOW, 0.5), (24, TEAL, 0.0)];
    let gears = all.map(|(teeth, color, turn)| {
        let radius = PER_TOOTH * teeth as f32;
        let gear = Gear(teeth).stroke_width(0.0);
        // half a tooth, so that one goes between two of the other
        let gear = gear.rotate_about(TAU * turn / teeth as f32, ORIGIN);
        let mut gear = gear.shift(RIGHT * (x + radius));
        gear.root.children[0].root_mut().fill(color, 1.0);
        x += 2.0 * radius;
        gear.on(sc)
    });
    sc.play(LaggedStart(gears.map(GrowFromCenter), 0.3));
    let turn = |turns: f32| Mesh { gears, turns };
    sc.play(turn(1.0));

    // it is an item as any other
    let small = gears[1];
    let label = Text(format!("{} teeth", sc.get(small).teeth));
    let label = label.next_to(small, UP, 0.4).on(sc);
    sc.play((small.anim().shift(DOWN * 2.2), Write(label)));
    sc.play(small.anim().shift(UP * 2.2));
    sc.play((turn(-1.0), FadeOut(label)));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
