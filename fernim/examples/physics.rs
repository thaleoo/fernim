//! A gas in a box, blocks that count the digits of π, a prism, a lens, a rainbow and electric charges.
//!
//! cargo run --release -p fernim --features physics --example physics -- gas -q preview
//! cargo run --release -p fernim --features physics --example physics -- digits -q preview
//! cargo run --release -p fernim --features physics --example physics -- prism -q preview
//! cargo run --release -p fernim --features physics --example physics -- lens -q preview
//! cargo run --release -p fernim --features physics --example physics -- rainbow -q preview
//! cargo run --release -p fernim --features physics --example physics -- charges -q preview

use fernim::physics::*;
use fernim::prelude::*;

/// All the balls start as fast, and the one that is heavy at rest: soon they have all kinds of speeds, and
/// it is pushed around.
#[scene]
fn gas(sc: &mut Scene) {
    let balls = Balls(12.0, 6.6)
        .color(YELLOW)
        .ball((0.0, 0.0), (0.0, 0.0), 0.7)
        .color(BLUE)
        .many(150, 0.12, 4.0, &mut Random(4))
        .on(sc);
    let way = sc.add(balls.part(&[1, 0]).trace().stroke(YELLOW, 3.0));
    sc.set(way, |v| v.z_index = -1);
    sc.play(FadeIn(balls));
    sc.play(Bounce(balls).duration(12.0));
    sc.wait(0.5);
}

/// A block that weighs 100 times as much as the other one, and the first two digits of π.
#[scene]
fn digits(sc: &mut Scene) {
    let blocks = Blocks(100.0).on(sc);
    let names = [("1 kg", 1), ("100 kg", 2)].map(|(name, part)| {
        let place = move |cx: &mut UpdateCx| cx.get(blocks).root().children[part].clone();
        Redraw(move |cx| Text(name).font_size(30.0).next_to(&place(cx), UP, 0.2)).on(sc)
    });
    let count = Redraw(move |cx| {
        Text(format!("Hits: {}", cx.get(blocks).hits()))
            .font_size(56.0)
            .move_to(UP * 2.8)
    });
    let count = count.on(sc);
    sc.play((
        FadeIn(blocks),
        FadeIn(names[0]),
        FadeIn(names[1]),
        FadeIn(count),
    ));
    sc.play(Collide(blocks).duration(7.0));
    sc.play(Indicate(count));
    sc.wait(0.5);
}

/// The colors of white light do not turn as much in the glass.
#[scene]
fn prism(sc: &mut Scene) {
    let bench = Bench()
        .glass([(-2.0, -1.5), (2.0, -1.5), (0.0, 1.964)], 1.5)
        .dispersion(4.0)
        .white((-8.0, -2.4), (-1.0, 0.232))
        .dark()
        .on(sc);
    sc.play(FadeIn(bench));
    sc.play(Shine(bench).duration(3.0));
    sc.wait(1.0);
}

/// Light from two points of a thing comes together again behind a lens, upside down.
#[scene]
fn lens(sc: &mut Scene) {
    let bench = Bench()
        .lens((0.0, -2.6), (0.0, 2.6), 2.2)
        .screen((4.4, -3.0), (4.4, 3.0))
        .color(RED)
        .fan((-4.4, 1.2), (0.0, 2.2), (0.0, -2.2), 7)
        .color(BLUE)
        .fan((-4.4, -1.2), (0.0, 2.2), (0.0, -2.2), 7)
        .dark()
        .on(sc);
    let thing = Arrow(LEFT * 4.4 + DOWN * 1.2, LEFT * 4.4 + UP * 1.2).on(sc);
    let image = Arrow(RIGHT * 4.4 + UP * 1.2, RIGHT * 4.4 + DOWN * 1.2).on(sc);
    sc.play((FadeIn(bench), Create(thing)));
    sc.play(Shine(bench).duration(3.0));
    sc.play(Create(image));
    sc.wait(1.0);
}

/// The light of the sun goes into a drop of water, turns inside and comes out as colors.
#[scene]
fn rainbow(sc: &mut Scene) {
    let bench = Bench()
        .drop((2.0, 0.3), 2.4)
        .dispersion(3.0)
        .white((-8.0, 2.37), (0.0, 2.37))
        .dark()
        .on(sc);
    sc.play(FadeIn(bench));
    sc.play(Shine(bench).duration(5.0));
    sc.wait(1.0);
}

/// The lines of the field go from one charge to the other, and across those of the same potential.
#[scene]
fn charges(sc: &mut Scene) {
    let two = Charges([((-2.5, 0.0), 1.0), ((2.5, 0.0), -1.0)]);
    let lines = two.lines(18).on(sc);
    let places = [-0.7, -1.2, -1.7, 0.7, 1.2, 1.7];
    let levels = places.map(|x| two.level_through(x, 0.0).stroke(YELLOW, 2.5));
    let levels = Group(levels).on(sc);
    let two = two.on(sc);
    sc.play(FadeIn(two));
    sc.play(Create(lines).duration(2.5));
    sc.play(Create(levels).duration(2.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
