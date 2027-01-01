//! Three scenes with things that go on by themselves, whatever is played meanwhile.
//!
//! cargo run -p fernim --features fourier --example running -- --list
//! cargo run -p fernim --features fourier --example running -- wheel -q preview

use fernim::core::scene::Follow;
use fernim::fourier::Epicycles;
use fernim::prelude::*;

/// What is being played, at the top left corner.
fn code(sc: &mut Scene, last: Option<Handle<Text>>, text: &str) -> Handle<Text> {
    let code = Text(text).font_size(34.0).to_edge(UL, 0.5).fixed().on(sc);
    match last {
        Some(last) => sc.play(Succession((FadeOut(last), FadeIn(code))).duration(0.5)),
        None => sc.play(FadeIn(code).duration(0.5)),
    }
    code
}

/// A wheel of radius 1 that has rolled `x` to the right, and where the yellow dot on it is then.
fn rolled(x: f32) -> VItem {
    let spokes = (0..6).map(|k| {
        let angle = k as f32 * TAU / 6.0;
        Line(ORIGIN, Vec3::new(angle.sin(), angle.cos(), 0.0))
            .stroke(BLUE, 3.0)
            .build()
    });
    let spokes = Group(spokes);
    let rim = Circle(1.0).stroke(BLUE, 6.0);
    let dot = Dot(UP * 0.8).color(YELLOW);
    vgroup![spokes, rim, dot].rotate(-x).shift(RIGHT * x)
}

fn yellow(x: f32) -> Vec3 {
    Vec3::new(x + 0.8 * x.sin(), 0.8 * x.cos(), 0.0)
}

/// A wheel that rolls along the ground, at one speed and then at another.
#[scene]
fn wheel(sc: &mut Scene) {
    let x = sc.add(ValueTracker(-5.5));
    let ground = Line(LEFT * 7.2, RIGHT * 7.2).shift(DOWN).on(sc);
    let wheel = Redraw(move |cx| rolled(cx.value(x)));
    sc.play(FadeIn((ground, wheel)));

    let text = code(sc, None, "x.run(1.0)");
    sc.play(x.run(1.0));
    sc.wait(1.0);
    let text = code(sc, Some(text), "x.run(4.0)"); // it goes on here too
    sc.play(x.run(4.0));
    sc.wait(0.5);
    code(sc, Some(text), "x.run_until(5.5)");
    sc.play(x.run_until(5.5));
    sc.wait(1.0);
}

/// The camera goes after a wheel, and an inset looks at a dot of it from near.
#[scene]
fn chase(sc: &mut Scene) {
    let x = sc.add(ValueTracker(0.0));
    let marks = (-10..50).map(|i| Line(DOWN, DOWN * 1.15).shift(RIGHT * i as f32));
    let line = Line(LEFT * 10.0, RIGHT * 50.0).shift(DOWN);
    let ground = Group(marks.chain([line])).on(sc);
    let wheel = Redraw(move |cx| rolled(cx.value(x))).on(sc);
    sc.play(FadeIn((ground, wheel)));

    // The wheel stays at the left all the time, whatever is played.
    let text = code(sc, None, "cam.anim().follow(hub)");
    let (cam, hub) = (sc.camera(), Follow(move |cx| RIGHT * cx.value(x)));
    sc.play((x.run(2.5), cam.anim().follow(hub).shift(RIGHT * 2.5)));
    sc.wait(1.5);

    let text = code(sc, Some(text), "Inset(4.0, 3.0).look_at(dot, 0.8).framed()");
    let dot = Redraw(move |cx| Dot(yellow(cx.value(x))).color(YELLOW));
    let dot = sc.add(dot);
    sc.add(dot.trace().stroke(YELLOW, 3.0));
    let lens = Inset(4.0, 3.0).look_at(dot, 0.8).framed();
    let lens = lens.to_edge(UR, 0.5).on(sc);
    sc.play(lens.open());
    sc.wait(4.0);
    sc.play(lens.close());

    code(sc, Some(text), "cam.anim().zoom(0.4)");
    sc.play(cam.anim().zoom(0.4).shift(LEFT * 3.0).duration(2.0));
    sc.play(x.run(0.0));
    sc.wait(0.5);
}

/// Vectors that go on turning while they appear and while there are more of them.
#[scene]
fn vectors(sc: &mut Scene) {
    let star = Polygon([UP * 2.4, DL * 1.8, RIGHT * 2.4, LEFT * 2.4, DR * 1.8]).build();
    let arms = Epicycles(&star, 60).vectors(4).on(sc);
    sc.add(arms.curve().stroke(YELLOW, 5.0).fading(0.2));

    let text = code(sc, None, "arms.spin(0.2)");
    sc.play((FadeIn(arms), arms.spin(0.2)));
    sc.wait(2.0);
    let text = code(sc, Some(text), "arms.anim().vectors(60)");
    sc.play(arms.anim().vectors(60).duration(2.0)); // they turn at the same speed
    sc.wait(2.0);
    let text = code(sc, Some(text), "arms.spin(0.05)");
    sc.play(arms.spin(0.05));
    sc.wait(1.0);
    code(sc, Some(text), "arms.spin_until(3.0).duration(5.0)");
    sc.play(arms.spin_until(3.0).duration(5.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
