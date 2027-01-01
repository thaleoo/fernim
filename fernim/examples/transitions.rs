//! Ways to go from one thing to another: places that rotate, letters that travel, fades with a
//! direction, waves and slow motion.
//!
//! cargo run -p fernim --example transitions -- --list
//! cargo run -p fernim --example transitions -- anagram -q preview

use fernim::prelude::*;

/// Each shape goes to the place of the next one, and two of them change places.
#[scene]
fn places(sc: &mut Scene) {
    let around = |i: usize| {
        let angle = PI / 2.0 + TAU * i as f32 / 4.0;
        Vec3::new(angle.cos(), angle.sin(), 0.0) * 2.4
    };
    let square = Square(1.2).fill(BLUE, 0.8).shift(around(0)).on(sc);
    let circle = Circle(0.7).fill(RED, 0.8).shift(around(1)).on(sc);
    let star = Star(5, 0.9).fill(YELLOW, 0.8).shift(around(2)).on(sc);
    let word = Tex("x^2").font_size(80.0).shift(around(3)).on(sc);
    sc.play(LaggedStart(
        (
            GrowFromCenter(square),
            GrowFromCenter(circle),
            GrowFromCenter(star),
            Write(word),
        ),
        0.3,
    ));
    for _ in 0..4 {
        sc.play(Cycle((square, circle, star, word)));
    }
    sc.wait(0.3);
    sc.play(Swap(square, star).path_arc(PI));
    sc.play(Cycle((square, circle, star, word)).path_arc(0.0));
    sc.wait(0.5);
}

/// The letters that two phrases share go from one to the other.
#[scene]
fn anagram(sc: &mut Scene) {
    let text = |words: &str| Text(words).font_size(80.0);
    let first = text("the morse code").on(sc);
    let last = text("here come dots").on(sc);
    sc.play(Write(first));
    sc.wait(0.5);
    let letters = TransformMatchingShapes(first, last);
    sc.play(letters.path_arc(PI / 2.0).duration(2.0));
    sc.wait(0.5);

    // the same with shapes, whatever their color and their size
    let row = vgroup![
        Square(1.0).fill(BLUE, 0.8),
        Star(5, 0.7).fill(YELLOW, 0.8),
        Circle(0.5).fill(RED, 0.8)
    ];
    let row = row.arrange(RIGHT, 1.0).shift(DOWN * 2.0).on(sc);
    let other = vgroup![
        Circle(1.0).fill(TEAL, 0.8),
        Triangle(0.6).fill(GREEN, 0.8),
        Square(0.6).fill(PURPLE, 0.8),
        Star(5, 1.0).fill(ORANGE, 0.8)
    ];
    let other = other.arrange(RIGHT, 1.0).shift(DOWN * 2.0).on(sc);
    sc.play((last.anim().shift(UP * 1.5), FadeIn(row).shift(UP)));
    sc.play(TransformMatchingShapes(row, other).duration(2.0));
    sc.wait(0.7);
}

/// Things that come from a side, grow as they appear and take the place of others.
#[scene]
fn sides(sc: &mut Scene) {
    let card = |name: &str, color: Color| {
        let frame = RoundedRectangle(3.0, 1.8, 0.25)
            .fill(color, 0.35)
            .stroke(color, 4.0);
        vgroup![frame, Text(name).font_size(44.0)]
    };
    let cards = [
        ("left", BLUE, RIGHT),
        ("below", GREEN, UP),
        ("right", RED, LEFT),
    ];
    let cards = [0, 1, 2].map(|i| {
        let (name, color, way) = cards[i];
        let at = RIGHT * (4.0 * i as f32 - 4.0) + UP * 1.3;
        (card(name, color).shift(at).on(sc), way)
    });
    let come = cards.map(|(card, way)| FadeIn(card).shift(way * 2.0));
    sc.play(LaggedStart(come, 0.5));

    let grown = Text("from half of its size").shift(DOWN * 1.6).on(sc);
    sc.play(FadeIn(grown).scale(0.5));
    sc.wait(0.4);
    let formula = Tex("a^2 + b^2 = c^2").font_size(80.0);
    sc.play(FadeTransform(grown, formula.shift(DOWN * 1.6)).duration(1.5));
    sc.wait(0.4);

    // the last one has the style of the first one
    let [first, _, last] = cards.map(|(card, _)| card.part(&[0]));
    sc.play(last.anim().match_style(first));
    sc.play(FadeOut(cards.map(|(card, _)| card)).shift(UP).scale(1.3));
    sc.wait(0.3);
}

/// An antenna sends something and another one gets it.
#[scene]
fn signal(sc: &mut Scene) {
    let antenna = |at: Vec3, color: Color| {
        let mast = Line(at, at + DOWN * 2.0).stroke(GRAY, 8.0);
        let base = Line(at + DOWN * 2.0 + LEFT * 0.6, at + DOWN * 2.0 + RIGHT * 0.6);
        vgroup![
            mast,
            base.stroke(GRAY, 8.0),
            Dot(at).radius(0.16).color(color)
        ]
    };
    let sender = antenna(LEFT * 4.0 + UP * 0.5, BLUE).on(sc);
    let receiver = antenna(RIGHT * 4.0 + UP * 0.5, GRAY).on(sc);
    sc.play(FadeIn((sender, receiver)).shift(UP));
    let [from, to] = [sender.part(&[2]), receiver.part(&[2])];
    sc.play((
        Broadcast(&from)
            .radius(8.2)
            .waves(6)
            .color(BLUE)
            .duration(4.0),
        Succession((Wait(1.8), Wiggle(receiver).duration(2.0))),
    ));
    // now it has the color of the one that sent it
    sc.play(to.anim().match_style(&from));
    sc.play(
        Broadcast(&to)
            .waves(3)
            .radius(3.0)
            .color(BLUE)
            .duration(2.0),
    );
    sc.wait(0.3);
}

/// A ball goes through a ring, with slow motion for the moment when it does.
#[scene]
fn slow_motion(sc: &mut Scene) {
    let arc = |x: f32| UP * (1.0 - 0.15 * x * x) + RIGHT * x;
    let way = ParametricFunction(arc).t_range(-6.0..=6.0).on(sc);
    let ring = Ellipse(0.4, 1.5).stroke(ORANGE, 9.0).shift(UP).on(sc);
    let ball = Dot(arc(-6.0)).radius(0.25).color(YELLOW).on(sc);
    let trail = ball.trace().last(0.8).stroke(YELLOW, 5.0).on(sc);
    sc.play((FadeIn((ring, ball)), FadeIn(trail)));
    let passes = Succession((
        Wait(0.9),
        (
            Broadcast::at(arc(0.0)).waves(2).radius(1.6).duration(0.35),
            Wiggle(ring).times(3.0).duration(0.35),
        ),
    ));
    let throw = MoveAlongPath(ball, way).duration(2.0).rate(linear);
    sc.play(ChangeSpeed(
        (throw, passes),
        [(0.4, 1.0), (0.46, 0.12), (0.6, 0.12), (0.66, 1.0)],
    ));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
