//! Three scenes with the camera, surfaces, an image and gradients.
//!
//! cargo run -p fernim --example camera -- --list
//! cargo run -p fernim --example camera -- space -q preview

use fernim::prelude::*;
use fernim::recipes::*;

/// A picture of 480 by 300 pixels: the sun over two hills.
fn landscape() -> Pixels {
    let (width, height) = (480, 300);
    let mut rgba = Vec::new();
    for j in 0..height {
        for i in 0..width {
            let (x, y) = (i as f32 / 100.0, (height - j) as f32 / 100.0);
            let color = if y < 0.9 + 0.35 * (x * 1.3).sin() {
                GREEN_D
            } else if y < 1.4 + 0.3 * (x * 1.7 + 2.0).sin() {
                TEAL
            } else if (x - 3.7).hypot(y - 2.3) < 0.4 {
                YELLOW
            } else {
                ORANGE_A.lerp(BLUE_B, y / 3.0)
            };
            let bytes = [color.0, color.1, color.2, 1.0].map(|c| (c * 255.0).round() as u8);
            rgba.extend(bytes);
        }
    }
    Pixels::from_rgba(width, height, rgba).expect("there are four bytes for each pixel")
}

/// Flat axes with a curve, a sphere that the curve goes through, a standing picture, a
/// title and a label, while the camera goes all the way around.
#[scene]
fn space(sc: &mut Scene) {
    let axes = Axes()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.0, 4.0)
        .numbers()
        .labels("x", "y")
        .on(sc);
    sc.play((Write(Title("A flat plot in space")), Write(axes)));

    let f = |x: f32| 1.5 * x.sin();
    let tilt = 65.0 * DEGREES;
    let view = sc.camera().anim().orbit(0.0, tilt).fov(40.0 * DEGREES);
    sc.play((view, Create(axes.plot(f).stroke(YELLOW, 6.0))).duration(1.5));

    // The label is over the point, and is pinned without losing that height. The point is
    // not a `Dot`, which is a flat circle: the tilt would flatten it.
    let top = axes.at(PI / 2.0, f(PI / 2.0));
    let name = Tex("1.5 sin x")
        .font_size(44.0)
        .backdrop(BACKGROUND, 8.0)
        .facing()
        .next_to(top, OUT, 0.5)
        .on(sc);
    sc.pin(name, top);

    let picture = ImageItem::from_pixels(landscape()).width(3.2);
    let picture = picture.rotate_axis(PI / 2.0, RIGHT, ORIGIN);
    let bottom = axes.at(-PI / 2.0, f(-PI / 2.0));
    sc.play((
        Create(Sphere(0.8).fill(RED, 1.0).pin(bottom)),
        FadeIn(picture.shift(UP * 2.8 + OUT)),
        FadeIn(Dots([ORIGIN]).radius(9.0).pin(top)),
        FadeIn(name),
    ));

    sc.play(
        sc.camera()
            .anim()
            .orbit(TAU, tilt)
            .rate(ease_in_out_sine)
            .duration(7.0),
    );
    sc.wait(0.5);
}

/// The camera goes into a small piece of a parabola, where it looks like its tangent,
/// and comes back.
#[scene]
fn zoom(sc: &mut Scene) {
    let axes = Axes()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .size(8.0, 5.0)
        .numbers()
        .shift(DOWN * 0.6)
        .on(sc);
    sc.play((
        Write(Title("Up close, the curve looks like its tangent")),
        Write(axes),
    ));

    let f = |x: f32| x * x;
    let point = axes.at(1.5, f(1.5));
    sc.play((
        Create(axes.plot(f).stroke(BLUE, 6.0)),
        Create(axes.tangent(f, 1.5).stroke(YELLOW, 4.0)),
        // a `Dot` would grow with the zoom
        FadeIn(Dots([ORIGIN]).radius(9.0).fill(RED, 1.0).pin(point)).duration(0.5),
    ));

    let frame = sc.frame();
    let window = Rectangle(0.1 * frame.width() / frame.height(), 0.1)
        .stroke(WHITE, 2.0)
        .pin(point)
        .on(sc);
    let factor = DecimalNumber(1.0)
        .decimals(0)
        .font_size(48.0)
        .backdrop(BACKGROUND, 12.0)
        .move_to((6.0, -2.8))
        .fixed()
        .on(sc);
    let times = Tex("times")
        .font_size(48.0)
        .backdrop(BACKGROUND, 12.0)
        .fixed()
        .next_to(factor, LEFT, 0.15);
    sc.play(FadeIn((window, times, factor)).duration(0.5));
    let cam = sc.camera();
    sc.always(factor, move |n, cx| {
        let height = cx.get(cam).height;
        n.set_value(frame.height() / height);
    });

    sc.play(cam.anim().frame(window, 0.02).duration(3.0));
    sc.wait(1.0);
    sc.play(cam.anim().reset().duration(2.5));
    sc.wait(0.5);
}

/// Gradients on a fill, along a stroke, on a text and on a surface.
#[scene]
fn gradients(sc: &mut Scene) {
    let title = Title("Gradients").on(sc);
    let sunset = Paint::gradient(LEFT * 1.5, RIGHT * 1.5, [YELLOW, ORANGE, PINK]);
    sc.set(title, |title| {
        title.fill(sunset, 1.0);
    });

    // The ends are points of the square, so they turn with it.
    let paint = Paint::gradient(LEFT * 1.2, RIGHT * 1.2, [BLUE, GREEN]);
    let square = Square(2.4)
        .fill(paint, 1.0)
        .stroke(WHITE, 3.0)
        .shift(LEFT * 4.0)
        .on(sc);
    sc.play((Write(title), FadeIn(square)));

    // These colors go along the stroke.
    let rainbow = (0..=6).map(|i| Color::from_hsv(i as f32 * 60.0, 0.7, 1.0));
    let rose = |t: f32| Vec3::new(t.cos(), t.sin(), 0.0) * 1.7 * (3.0 * t).cos();
    let rose = ParametricFunction(rose)
        .t_range(0.0..=PI)
        .samples(159)
        .stroke(Paint::per_point(rainbow), 8.0)
        .shift(RIGHT * 4.0)
        .on(sc);
    sc.play((square.anim().rotate(PI), Create(rose)).duration(2.0));

    // A gradient turns into another, and the colors of the rose into a single one.
    let sideways = Paint::gradient(
        LEFT * 4.0 + DOWN * 1.2,
        LEFT * 4.0 + UP * 1.2,
        [RED, YELLOW],
    );
    sc.play((
        square.anim().fill_color(sideways),
        rose.anim().stroke_color(TEAL),
    ));

    sc.play(FadeOut((square, rose)).duration(0.5));
    let height = Paint::gradient(IN, OUT, [BLUE_D, TEAL, YELLOW]);
    let waves = Surface(|x, y| Vec3::new(x, y, x.sin() * y.cos()))
        .u_range(-3.0..=3.0)
        .v_range(-3.0..=3.0)
        .resolution(48, 48)
        .fill(height, 1.0);
    let tilt = sc.camera().anim().orbit(20.0 * DEGREES, 60.0 * DEGREES);
    sc.play((tilt, Create(waves)).duration(1.5));
    let turn = sc.camera().anim().orbit_by(90.0 * DEGREES, 0.0);
    sc.play(turn.duration(3.0));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
