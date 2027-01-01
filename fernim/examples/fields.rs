//! Vector fields: arrows, lines that flow and shapes that go with them, in the plane and in space.
//!
//! cargo run --release -p fernim --example fields -- pendulum -q preview
//! cargo run --release -p fernim --example fields -- dipole -q preview

use fernim::prelude::*;

/// All that a pendulum can do: how far it is from hanging, and how fast it turns. Some that start
/// almost together end in very different places.
#[scene]
fn pendulum(sc: &mut Scene) {
    let field = |angle: f32, speed: f32| (speed, -angle.sin() - 0.12 * speed);
    let axes = Axes()
        .x_range(-7.0..=7.0, 1.0)
        .y_range(-3.5..=3.5, 1.0)
        .size(14.0, 7.0)
        .stroke(GRAY, 2.0)
        .on(sc);
    let arrows = axes.vector_field(field).on(sc);
    sc.play(Create(axes));
    sc.play(LaggedStartMap(GrowFromCenter, arrows, 0.004).duration(2.0));
    sc.wait(0.5);

    // the ways of the field, that run by themselves from here on
    let lines = axes.stream_lines(field).on(sc);
    sc.play((arrows.anim().opacity(0.18), Create(lines).duration(1.5)));
    sc.play(lines.flow(1.0));
    sc.wait(1.5);

    // many pendulums at once
    let some = Circle(0.6).fill(WHITE, 0.45).stroke(WHITE, 3.0);
    let some = some.move_to((-3.0, 1.5)).on(sc);
    sc.play(GrowFromCenter(some));
    sc.play(axes.phase_flow(some, field).duration(8.0));
    sc.play((lines.flow(0.0), FadeOut(some)));
    sc.wait(0.3);
}

/// The field between two charges, in space, with its lines.
#[scene]
fn dipole(sc: &mut Scene) {
    let charge = |p: Vec3, at: Vec3| {
        let away = p - at;
        away / (away.length().powi(3) + 0.15)
    };
    let field = move |x: f32, y: f32, z: f32| {
        let p = Vec3::new(x, y, z);
        let v = charge(p, LEFT * 1.5) - charge(p, RIGHT * 1.5);
        (v.x, v.y, v.z)
    };
    sc.set_camera(
        Camera::default()
            .orbit(-25.0 * DEGREES, 70.0 * DEGREES)
            .fov(35.0 * DEGREES),
    );
    let axes = Axes3D()
        .x_range(-3.5..=3.5, 1.0)
        .y_range(-2.5..=2.5, 1.0)
        .z_range(-2.0..=2.0, 1.0)
        .size(8.4, 6.0, 4.8)
        .stroke(GRAY, 1.5)
        .on(sc);
    let map = sc.get(axes).coord_map();
    let balls = [(LEFT * 1.5, RED), (RIGHT * 1.5, BLUE)];
    let balls = balls.map(|(at, color)| Sphere(0.22).fill(color, 1.0).shift(map.c2p(at)).on(sc));
    sc.play((Create(axes), FadeIn(balls)));

    let arrows = axes.vector_field(field).count([9, 7, 5]).full(1.0).on(sc);
    let orbit = sc.camera().anim().orbit_by(45.0 * DEGREES, 0.0);
    sc.play((
        LaggedStartMap(FadeIn, arrows, 0.004).duration(2.0),
        orbit.rate(linear).duration(5.0),
    ));
    let lines = axes.stream_lines(field).full(1.5).on(sc);
    let orbit = sc.camera().anim().orbit_by(20.0 * DEGREES, 0.0);
    sc.play((
        FadeOut(arrows),
        Create(lines).duration(2.0),
        orbit.rate(linear).duration(2.0),
    ));
    let orbit = sc.camera().anim().orbit_by(70.0 * DEGREES, 0.0);
    sc.play((lines.flow(1.5), orbit.rate(linear).duration(7.0)));
}

fn main() {
    fernim::run();
}
