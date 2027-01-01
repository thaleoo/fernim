//! Vectors that turn, each around the end of the one before, and draw a figure: its Fourier
//! series.
//!
//! cargo run --release -p fernim --features fourier --example fourier -- pi
//! cargo run --release -p fernim --features fourier --example fourier -- portrait -q preview

use fernim::fourier::{Drawing, FourierDrawing};
use fernim::prelude::*;
use fernim::recipes::*;

const NIGHT: Color = Color::rgb(0.055, 0.06, 0.085);
const GOLD: Color = Color::rgb(1.0, 0.76, 0.3);
const ICE: Color = Color::rgb(0.65, 0.8, 1.0);
const SILVER: Color = Color::rgb(0.75, 0.77, 0.82);

/// Joseph Fourier as one closed line.
const FOURIER: &str = include_str!("../assets/fourier.svg");
/// The curve of that line where the neck meets the collar.
const NECK: usize = 4615;
/// Where the tip is at some parts of a turn from the neck: on its way up to the hair, at the start
/// of the first eyebrow, between both lips, and at the end of the other eye. To find them, draw the
/// line with a mark at each hundredth of its length: the tip goes along it at an even speed.
const HAIR: f32 = 0.495;
const BROW: f32 = 0.6875;
const LIPS: f32 = 0.7505;
const EYE: f32 = 0.7875;

fn faint(color: Color, opacity: f32) -> Color {
    Color(color.0, color.1, color.2, opacity)
}

/// Chooses between a size for a wide video and another for a tall one.
fn sizes(frame: FrameRect) -> impl Fn(f32, f32) -> f32 + Copy {
    let is_wide = frame.width() > frame.height();
    move |wide, tall| if is_wide { wide } else { tall }
}

/// Any letter, in four lines.
#[scene]
fn letter(sc: &mut Scene) {
    let g = FourierDrawing(Text("G"), 100).on(sc);
    sc.play(FadeIn(g));
    sc.play(g.spin_until(1.0).duration(10.0));
    sc.play(g.finish().fill(0.3));
    sc.wait(1.0);
}

/// How many vectors are seen, at the upper left corner.
fn count_vectors(
    sc: &mut Scene,
    drawing: Handle<Drawing>,
) -> (Handle<Text>, Handle<DecimalNumber>) {
    let size = sizes(sc.frame())(36.0, 24.0);
    let words = Text("Vectors:").font_size(size).color(SILVER);
    let words = words.to_edge(UL, 0.5).fixed().on(sc);
    let number = DecimalNumber(0.0).decimals(0).group_with_commas(false);
    let number = number.font_size(size).color(SILVER).anchor(LEFT);
    let number = number.next_to(words, RIGHT, 0.2).on(sc);
    sc.always(number, move |number, cx| {
        number.set_value(cx.get(drawing).shown().floor());
    });
    (words, number)
}

/// π drawn by 1, 5, 20 and 150 vectors.
#[scene]
fn pi(sc: &mut Scene) {
    sc.set_theme(Theme().background(NIGHT).accent(GOLD));
    let fit = sizes(sc.frame());

    // 1. One vector, and more and more of them.
    let pi = FourierDrawing(Text("π"), 150)
        .vectors(1)
        .outline(0.09)
        .on(sc);
    let count = count_vectors(sc, pi);
    sc.play((FadeIn(pi), FadeIn(count)));
    sc.play(pi.spin(0.3)); // they go on by themselves
    sc.wait(3.0);
    sc.play(pi.anim().vectors(5).duration(2.5));
    sc.wait(2.0);
    sc.play(pi.anim().vectors(20).duration(3.0));
    sc.wait(0.8);
    sc.play(pi.anim().vectors(150).duration(4.0));
    sc.wait(2.0);

    // 2. Another line begins, and the camera goes down to the tip.
    sc.play((pi.restart(), pi.spin(0.012)));
    let down = sc.camera().anim().zoom(6.0).follow(pi.tip());
    sc.play((down.duration(3.5), FadeOut(count)));
    sc.wait(2.0);
    sc.play(pi.spin(0.022));
    sc.wait(4.0);

    // 3. All of it again, with an inset that follows the tip.
    let aside = Vec3::new(fit(3.4, 0.0), fit(0.0, -0.9), 0.0);
    let back = sc.camera().anim().reset().move_to(aside);
    sc.play((pi.spin(0.05), back).duration(3.5));
    let lens = Inset(fit(5.0, 3.7), fit(3.75, 2.4)).to_edge(DR, 0.5);
    let lens = lens.look_at(pi.tip(), 1.0).framed().on(sc);
    sc.play(lens.open());
    sc.play(pi.spin_until(1.0));

    // 4. Only the figure is left.
    sc.play((pi.finish().fill(0.1), FadeOut(lens)));
    let formula = Tex("f(t) = sum_(n=-75)^75 c_n e^(2 pi i n t)")
        .font_size(fit(56.0, 33.0))
        .t2c([("f(t)", GOLD), ("e^(2 pi i n t)", ICE)])
        .move_to((fit(2.88, 0.0), fit(0.35, -1.9)))
        .fixed()
        .on(sc);
    sc.play(Write(formula).duration(2.0));
    sc.wait(2.5);
}

/// Joseph Fourier drawn by 100, 300, 600 and 1000 vectors.
#[scene]
fn portrait(sc: &mut Scene) {
    sc.set_theme(Theme().background(NIGHT).accent(GOLD));
    let fit = sizes(sc.frame());
    let thin = fit(1.0, 0.6);

    let picture = SvgItem::from_str(FOURIER).expect("the file is a valid SVG");
    let mut line = picture.root().children[0].clone();
    // It starts at the neck, to go around the head and leave the face for later.
    line.points.rotate_left(4 * NECK);
    // The vectors are thin, as they flicker.
    let him = FourierDrawing(line, 1000)
        .height(fit(7.0, 4.7))
        .vectors(100)
        .line_width(3.0 * thin)
        .fading(0.5)
        .circles_stroke(BLUE, 0.7 * thin)
        .vectors_stroke(faint(WHITE, 0.8), 0.7 * thin)
        .on(sc);
    let count = count_vectors(sc, him);
    sc.play((FadeIn(him), FadeIn(count)));

    // 1. Three quick drawings, each one more like him.
    sc.play(him.spin(1.0 / 3.0).until(1.0));
    for n in [300, 600] {
        sc.play((him.restart(), him.anim().vectors(n)));
        sc.play(him.spin(1.0 / 3.0).until(1.0));
    }

    // 2. The good one goes around the head and the coat.
    sc.play((him.restart(), him.anim().vectors(1000), him.spin(0.1)));
    sc.play(him.spin(0.1).until(HAIR));

    // 3. The camera goes down to the tip, that draws an eyebrow, an eye, the nose and the lips.
    // It would shake with the tip, which never goes straight for long.
    sc.play(him.spin(0.03));
    let down = sc.camera().anim().zoom(3.6).follow(him.tip_of(200));
    sc.play((
        him.spin(0.006).until(BROW),
        down.duration(3.5),
        FadeOut(count),
    ));
    sc.play(him.spin(0.006).until(LIPS));

    // 4. All of it again, with an inset where the other eye is drawn.
    let aside = Vec3::new(fit(3.3, 0.0), fit(0.0, -0.87), 0.0);
    let back = sc.camera().anim().reset().move_to(aside);
    sc.play((him.spin(0.003), back).duration(3.5));
    // the tip goes faster after the eye, so the inset follows still fewer vectors
    let lens = Inset(fit(5.0, 2.55), fit(3.75, 1.7))
        .to_edge(DR, 0.5)
        .look_at(him.tip_of(60), fit(1.0, 0.8))
        .framed()
        .on(sc);
    sc.play(lens.open());
    sc.play(him.spin(0.006).until(EYE));
    let wider = lens.anim().height(fit(2.0, 1.2));
    sc.play((him.spin(0.03), wider).duration(3.0));
    sc.play(him.spin_until(1.0));

    // 5. Only the portrait is left, with his name.
    sc.play((him.finish(), FadeOut(lens)));
    let name = Text("Joseph Fourier")
        .font_size(fit(66.0, 48.0))
        .move_to((fit(3.45, 0.0), fit(0.3, -2.6)))
        .fixed()
        .on(sc);
    let years = Text("1768 – 1830")
        .font_size(fit(36.0, 26.0))
        .color(SILVER)
        .fixed()
        .next_to(name, DOWN, 0.4);
    sc.play(Write(name).duration(1.6));
    sc.play(FadeIn(years));
    sc.wait(2.5);
}

fn main() {
    fernim::run();
}
