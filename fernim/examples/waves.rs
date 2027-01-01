//! A square wave made of sines, the circles that draw it, and the machine that finds the notes of a signal.
//!
//! cargo run --release -p fernim --features waves --example waves -- sum -q preview
//! cargo run --release -p fernim --features waves --example waves -- circles -q preview
//! cargo run --release -p fernim --features waves --example waves -- winding -q preview

use fernim::prelude::*;
use fernim::waves::*;

/// The more sines there are, the more it looks like a square wave.
#[scene]
fn sum(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=2.0, 0.5)
        .y_range(-1.5..=1.5, 0.5)
        .size(12.0, 5.6)
        .on(sc);
    let wave = Harmonics::of(square, 1.0, 101);
    let goal = axes
        .plot(square)
        .discontinuities([0.5, 1.0, 1.5, 2.0])
        .smoothing(false);
    let goal = goal.stroke(GRAY, 3.0).on(sc);
    sc.play((Create(axes), Create(goal)));
    let mut now = axes.plot(wave.partial(1)).stroke(YELLOW, 5.0).on(sc);
    let mut count = Text("1 sine").to_edge(UP, 0.3).on(sc);
    sc.play((Create(now), FadeIn(count)));
    for k in [3, 5, 7, 11, 21, 101] {
        let next = axes
            .plot(wave.partial(k))
            .samples(1500)
            .stroke(YELLOW, 5.0)
            .on(sc);
        let text = Text(format!("{} sines", k / 2 + 1)).to_edge(UP, 0.3).on(sc);
        sc.play((
            FadeOut(now).duration(0.7),
            FadeIn(next).duration(0.7),
            FadeOut(count).duration(0.2),
            Succession((Wait(0.2), FadeIn(text).duration(0.3))),
        ));
        sc.wait(0.3);
        (now, count) = (next, text);
    }
    sc.wait(0.7);
}

/// A circle for each sine, each one on the tip of the one before.
#[scene]
fn circles(sc: &mut Scene) {
    let square = Phasors(&Harmonics::of(square, 1.0, 15), 15);
    let square = square.scale(0.8).shift(UP * 2.0).on(sc);
    let teeth = Phasors(&Harmonics::of(sawtooth, 1.0, 12), 12);
    let teeth = teeth.scale(0.8).shift(DOWN * 2.0).on(sc);
    sc.play((FadeIn(square), FadeIn(teeth)));
    let (one, other) = (Roll(square).turns(4.0), Roll(teeth).turns(4.0));
    sc.play((one.duration(12.0), other.duration(12.0)));
    sc.wait(0.5);
}

/// A signal with two notes is wound faster and faster. Its center of mass goes away at 2 and at 3 turns per
/// second, that are its notes.
#[scene]
fn winding(sc: &mut Scene) {
    let signal = |t: f32| 1.0 + 0.5 * (TAU * 2.0 * t).cos() + 0.5 * (TAU * 3.0 * t).cos();
    let time = Axes()
        .x_range(0.0..=4.5, 1.0)
        .y_range(0.0..=2.0, 1.0)
        .size(12.0, 1.8)
        .numbers();
    let time = time.shift(UP * 2.6).on(sc);
    let wave = time.plot(signal).samples(600).stroke(YELLOW, 4.0).on(sc);
    sc.play((Create(time), Create(wave).duration(2.0)));

    let machine = Winding(signal, 4.5)
        .scale(0.95)
        .move_to(LEFT * 4.0 + DOWN * 1.4);
    let found = machine.transform();
    let machine = machine.on(sc);
    let axes = Axes()
        .x_range(0.0..=4.0, 1.0)
        .y_range(-0.2..=1.0, 0.5)
        .size(6.6, 3.2)
        .numbers();
    let axes = axes.move_to(RIGHT * 3.0 + DOWN * 1.6).on(sc);
    let map = sc.get(axes).coord_map();
    sc.play((FadeIn(machine), Create(axes)));
    let peaks = axes
        .plot(found.clone())
        .samples(800)
        .stroke(RED, 4.0)
        .on(sc);
    let dot = Dot(map.c2p(Vec3::new(0.0, found(0.0), 0.0)))
        .color(RED)
        .on(sc);
    let along = move |a: f32| map.c2p(Vec3::new(4.0 * a, found(4.0 * a), 0.0));
    sc.play(FadeIn(dot).duration(0.3));
    sc.play((
        Tune(machine, 4.0).duration(12.0),
        Create(peaks).rate(linear).duration(12.0),
        Homotopy(dot, move |p, a| p - along(0.0) + along(a))
            .rate(linear)
            .duration(12.0),
    ));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
