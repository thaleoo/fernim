//! Points of light: one with a tail, how much of the light is in the middle, and a swarm of them
//! in the attractor of Lorenz.
//!
//! cargo run --release -p fernim --example glow -- --list
//! cargo run --release -p fernim --example glow -- light -q preview

use fernim::prelude::*;

/// The colors of a tail that goes out: from nothing, where it ends, to `color`.
fn tail(color: Color) -> Paint {
    let Color(r, g, b, _) = color;
    Paint::per_point([Color(r, g, b, 0.0), color])
}

/// A light goes along a curve, grows, changes its color and turns into others.
#[scene]
fn light(sc: &mut Scene) {
    let knot = |t: f32| Vec3::new(4.6 * (2.0 * t).sin(), 2.6 * (3.0 * t).sin(), 0.0);
    let path = ParametricFunction(knot)
        .t_range(0.0..=TAU)
        .stroke(GRAY, 1.5);
    let path = path.opacity(0.35).on(sc);

    let light = GlowDot(knot(0.0)).color(YELLOW).radius(0.5).on(sc);
    sc.play((Create(path), GrowFromCenter(light)));
    let trail = sc.add(light.trace().stroke(tail(YELLOW), 7.0).last(1.2));
    sc.play(MoveAlongPath(light, path).duration(7.0).rate(linear));

    sc.play((light.anim().scale(3.0).color(TEAL), FadeOut((path, trail))));
    let ring = (0..12).map(|i| {
        let turn = i as f32 * TAU / 12.0;
        let place = Vec3::new(turn.cos(), turn.sin(), 0.0) * 2.4;
        GlowDot(place).color(if i % 2 == 0 { BLUE } else { PINK })
    });
    let ring = Group(ring).on(sc);
    sc.play(TransformFromCopy(light, ring).duration(1.5));
    let turn = ring.anim().rotate(PI).duration(2.5);
    sc.play((turn, light.anim().scale(0.5).color(WHITE).duration(2.5)));
    sc.play(FadeOut((ring, light)));
}

/// The same light with more and more of it in the middle, over a dark wall and a bright one.
#[scene]
fn factors(sc: &mut Scene) {
    let wall = Rectangle(16.0, 4.5).fill(WHITE, 1.0).stroke(WHITE, 0.0);
    sc.add(wall.shift(DOWN * 2.25));
    for (i, factor) in [0.0, 1.0, 2.0, 4.0, 8.0].into_iter().enumerate() {
        let x = 2.8 * (i as f32 - 2.0);
        let name = Text(format!("{factor}")).font_size(34.0);
        sc.add(name.move_to((x, 0.55)));
        for (y, color) in [(2.4, YELLOW), (-2.2, BLUE)] {
            let light = GlowDot((x, y)).radius(1.3);
            sc.play(FadeIn(light.glow_factor(factor).color(color)).duration(0.2));
        }
    }
    sc.wait(1.0);
}

/// Sixty lights with their tails start almost at the same place, and go their own ways.
#[scene]
fn attractor(sc: &mut Scene) {
    let field =
        |x: f32, y: f32, z: f32| (10.0 * (y - x), x * (28.0 - z) - y, x * y - 8.0 / 3.0 * z);
    sc.set(sc.camera(), |cam| {
        (cam.theta, cam.phi, cam.fov) = (-50.0 * DEGREES, 76.0 * DEGREES, 30.0 * DEGREES);
        (cam.height, cam.focus) = (6.6, OUT * 0.2);
    });
    // the axes are only there to say where things are
    let axes = Axes3D()
        .x_range(-25.0..=25.0, 10.0)
        .y_range(-25.0..=25.0, 10.0)
        .z_range(0.0..=50.0, 10.0)
        .size(6.0, 6.0, 6.0)
        .on(sc);
    let map = sc.get(axes).coord_map();
    let colors = color_gradient(&[BLUE, TEAL, YELLOW, PINK], 60, false);
    let lights: Vec<_> = (colors.into_iter().enumerate())
        .map(|(i, color)| {
            let start = map.c2p(Vec3::new(2.0 + 0.06 * i as f32, 2.0, 20.0));
            let light = GlowDot(start).radius(0.16).color(color).on(sc);
            sc.add(light.trace().stroke(tail(color), 2.5).last(0.7));
            light
        })
        .collect();
    let flows: Vec<_> = (lights.iter())
        .map(|light| axes.phase_flow(*light, field).speed(0.7).duration(14.0))
        .collect();
    let orbit = sc.camera().anim().orbit_by(100.0 * DEGREES, 0.0);
    sc.play((flows, orbit.rate(linear).duration(14.0)));
}

fn main() {
    fernim::run();
}
