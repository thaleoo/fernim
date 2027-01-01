//! A camera that goes around by itself while everything else happens, and things that go back to
//! how they were.
//!
//! cargo run --release -p fernim --example around -- around -q preview
//! cargo run --release -p fernim --example around -- and_back -q preview

use fernim::prelude::*;

/// A saddle and a ball that rolls through it. The camera turns from the start to the end, goes
/// near the ball and comes back.
#[scene]
fn around(sc: &mut Scene) {
    let cam = sc.camera();
    sc.set(cam, |cam| {
        (cam.theta, cam.phi) = (20.0 * DEGREES, 62.0 * DEGREES);
        (cam.fov, cam.height) = (35.0 * DEGREES, 7.0);
    });
    sc.save(cam);

    let axes = Axes3D()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .z_range(-2.0..=2.0, 1.0)
        .size(6.0, 6.0, 3.6)
        .stroke(GRAY, 2.0)
        .on(sc);
    let f = |x: f32, y: f32| (x * x - y * y) / 2.5;
    let saddle = axes.plot_surface(f).colorscale([BLUE_D, TEAL, YELLOW]);
    let saddle = saddle.on(sc);

    sc.play((cam.spin(0.06), Create(axes)));
    sc.play(Create(saddle).duration(2.0));

    // the ball is on the saddle, and its way too
    let t = sc.add(ValueTracker(0.0));
    let map = sc.get(axes).coord_map();
    let place = move |t: f32| {
        let (x, y) = (1.7 * (1.0 - 2.0 * t), 0.9 * (TAU * t).sin());
        let on = |x: f32, y: f32| map.c2p(Vec3::new(x, y, f(x, y)));
        let (across, along) = (on(x + 0.01, y) - on(x, y), on(x, y + 0.01) - on(x, y));
        on(x, y) + across.cross(along).normalize() * 0.16
    };
    let way = place.clone();
    let trail = Redraw(move |cx| {
        let end = cx.value(t);
        let points = (0..=80).map(|i| way(end * i as f32 / 80.0));
        Polyline(points).stroke(WHITE, 4.0)
    })
    .on(sc);
    let ball = Redraw(move |cx| Sphere(0.16).fill(RED, 1.0).shift(place(cx.value(t))));
    let ball = ball.on(sc);
    sc.show(trail);
    sc.play(FadeIn(ball).duration(0.5));

    // near it, while both the ball and the camera go on
    sc.play(cam.anim().zoom(2.6).follow(ball).duration(1.5));
    let roll = t.anim().value(1.0).rate(ease_in_out_sine);
    sc.play(roll.duration(5.0));
    sc.wait(0.5);

    // back to the start, which stops it
    sc.play(Restore(cam).duration(2.5));
    sc.wait(0.5);
}

/// A formula, a square and some axes that change, and go back.
#[scene]
fn and_back(sc: &mut Scene) {
    let formula = Tex("a^2 + b^2 = c^2")
        .font_size(80.0)
        .shift(UP * 2.6)
        .on(sc);
    let square = Square(1.8).fill(BLUE, 0.6).shift(LEFT * 4.0 + DOWN);
    let square = square.on(sc);
    let axes = Axes()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(0.0..=9.0, 3.0)
        .size(6.0, 3.6)
        .shift(RIGHT * 2.0 + DOWN)
        .on(sc);
    let curve = axes.plot(|x| x * x).stroke(YELLOW, 6.0).on(sc);
    sc.play((Write(formula), Create((square, axes, curve))));

    let cam = sc.camera();
    sc.save((formula, square, axes, cam));

    let star = RegularPolygon(5, 1.4).fill(RED, 0.8).shift(LEFT * 3.0);
    sc.play((
        Transform(square, star),
        formula.anim().scale(0.6).color(GREEN).shift(LEFT * 3.0),
        axes.anim().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0),
    ));
    sc.play(cam.anim().zoom(1.8).move_to(axes.at(1.0, 1.0)));
    sc.wait(0.5);
    sc.play(Restore(cam));
    // one after another
    sc.play(LaggedStart(
        (Restore(formula), Restore(square), Restore(axes)),
        0.4,
    ));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
