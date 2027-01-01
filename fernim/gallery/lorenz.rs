//! The attractor of Lorenz: three balls with a trail, and then a cloud of points.
//!
//! cargo run --release -p fernim --example lorenz -- -q preview

use fernim::prelude::*;

/// The attractor of Lorenz. A thousand points that start in a small ball are everywhere at the end.
#[scene]
fn lorenz(sc: &mut Scene) {
    let field =
        |x: f32, y: f32, z: f32| (10.0 * (y - x), x * (28.0 - z) - y, x * y - 8.0 / 3.0 * z);
    sc.set(sc.camera(), |cam| {
        (cam.theta, cam.phi, cam.fov) = (-50.0 * DEGREES, 74.0 * DEGREES, 30.0 * DEGREES);
        (cam.height, cam.focus) = (7.4, OUT * 0.2);
    });
    let axes = Axes3D()
        .x_range(-25.0..=25.0, 10.0)
        .y_range(-25.0..=25.0, 10.0)
        .z_range(0.0..=50.0, 10.0)
        .size(6.0, 6.0, 6.0)
        .stroke(GRAY, 1.5)
        .on(sc);
    let map = sc.get(axes).coord_map();

    // each one leaves a trail
    let starts = [(TEAL, 0.0), (YELLOW, 0.4), (PINK, 0.8)];
    let balls = starts.map(|(color, away)| {
        let start = map.c2p(Vec3::new(2.0 + away, 2.0, 20.0));
        let ball = Dot3D(start).radius(0.07).color(color).on(sc);
        let trail = ball.trace().stroke(color, 2.5).last(8.0).on(sc);
        (ball, trail)
    });
    sc.play(Create(axes));
    sc.play(FadeIn(balls.map(|(ball, _)| ball)).duration(0.5));
    balls.iter().for_each(|&(_, trail)| sc.show(trail));
    let flow = balls.map(|(ball, _)| {
        axes.phase_flow(ball, field)
            .whole()
            .speed(0.7)
            .duration(14.0)
    });
    let orbit = sc.camera().anim().orbit_by(100.0 * DEGREES, 0.0);
    sc.play((flow, orbit.rate(linear).duration(14.0)));

    // and now a cloud
    let cloud = (0..1500).map(|i| {
        let i = i as f32;
        let (height, angle) = (1.0 - 2.0 * (i + 0.5) / 1500.0, i * 2.399_963);
        let away = (1.0 - height * height).sqrt();
        let out = Vec3::new(away * angle.cos(), away * angle.sin(), height);
        map.c2p(Vec3::new(2.0, 3.0, 18.0) + out * 1.8 * (i * 0.618).fract().cbrt())
    });
    let cloud = Dots(cloud).radius(2.6);
    // each one keeps the color of where it starts
    let start = map.c2p(Vec3::new(2.0, 3.0, 18.0));
    let colors = Paint::gradient(
        start - RIGHT * 0.2,
        start + RIGHT * 0.2,
        [BLUE, TEAL, YELLOW, RED],
    );
    let cloud = cloud.fill(colors, 0.95).on(sc);
    sc.play((
        FadeOut(balls.map(|(ball, _)| ball)),
        FadeOut(balls.map(|(_, trail)| trail)),
        FadeIn(cloud),
    ));
    let orbit = sc.camera().anim().orbit_by(180.0 * DEGREES, 0.0);
    sc.play((
        axes.phase_flow(cloud, field).speed(0.7).duration(12.0),
        orbit.rate(linear).duration(12.0),
    ));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
