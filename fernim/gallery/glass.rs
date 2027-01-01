//! Things that are seen through and cross each other: planes, balls with something inside, and a
//! bottle that goes through itself.
//!
//! cargo run --release -p fernim --example glass -- planes -q preview
//! cargo run --release -p fernim --example glass -- inside -q preview
//! cargo run --release -p fernim --example glass -- bottle -q preview

use fernim::prelude::*;

/// Three planes through the same point, the lines where they meet and the point.
#[scene]
fn planes(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(25.0 * DEGREES, 65.0 * DEGREES)
            .fov(32.0 * DEGREES),
    );
    let turned = [
        (0.0, RIGHT, BLUE),
        (PI / 2.0, RIGHT, RED),
        (PI / 2.0, UP, YELLOW),
    ];
    let all = turned.map(|(angle, axis, color)| {
        let plane = sc.add_hidden(Square(5.2).fill(color, 0.45).stroke(color, 4.0));
        sc.set(plane, |v| {
            v.rotate_axis(angle, axis, ORIGIN);
        });
        plane
    });
    sc.play(LaggedStart(all.map(FadeIn), 0.4));
    let lines = [RIGHT, UP, OUT].map(|d| sc.add_hidden(Line(d * -2.6, d * 2.6).color(WHITE)));
    sc.play(lines.map(Create));
    let point = sc.add_hidden(Sphere(0.16).fill(WHITE, 1.0));
    sc.play(FadeIn(point));
    sc.play(
        sc.camera()
            .anim()
            .orbit_by(TAU, 0.0)
            .duration(8.0)
            .rate(linear),
    );
}

/// Two balls of glass that go through each other, with a cube and a ring inside, and a belt around one.
#[scene]
fn inside(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-20.0 * DEGREES, 65.0 * DEGREES)
            .fov(40.0 * DEGREES),
    );
    let glass = |color: Color| Sphere(1.8).fill(color, 0.35).shine(0.8);
    let left = sc.add_hidden(glass(BLUE).shift(LEFT * 3.4));
    let right = sc.add_hidden(glass(GREEN).shift(RIGHT * 3.4));
    let cube = sc.add_hidden(Cube(1.1).fill(YELLOW, 1.0).shift(LEFT * 3.4));
    let ring = sc.add_hidden(Torus(1.0, 0.2).fill(RED, 1.0).shift(RIGHT * 3.4));
    let belt = Annulus(2.1, 2.7).fill(WHITE, 0.6).stroke(WHITE, 0.0);
    let belt = sc.add_hidden(belt.shift(LEFT * 3.4));
    sc.play((
        FadeIn(left),
        FadeIn(right),
        FadeIn(cube),
        FadeIn(ring),
        FadeIn(belt),
    ));
    let (angle, axis) = (TAU, UP + OUT * 0.4);
    sc.play((
        cube.anim()
            .rotate_axis(angle, axis, LEFT * 3.4)
            .duration(4.0),
        ring.anim()
            .rotate_axis(angle, axis, RIGHT * 3.4)
            .duration(4.0),
        belt.anim()
            .rotate_axis(angle, axis, LEFT * 3.4)
            .duration(4.0),
    ));
    let nearer = [
        (left, 2.3),
        (cube, 2.3),
        (belt, 2.3),
        (right, -2.3),
        (ring, -2.3),
    ];
    let nearer = nearer.map(|(item, x)| item.anim().shift(RIGHT * x).duration(3.0));
    sc.play(nearer);
    sc.play(
        sc.camera()
            .anim()
            .orbit_by(TAU, 0.0)
            .duration(8.0)
            .rate(linear),
    );
}

/// A Klein bottle: its neck goes through its side.
#[scene]
fn bottle(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(0.0, 75.0 * DEGREES)
            .fov(28.0 * DEGREES),
    );
    // the usual one, with its middle in the origin
    let klein = |u: f32, v: f32| {
        let ((su, cu), (sv, cv)) = (u.sin_cos(), v.sin_cos());
        let r = 1.0 - cu / 2.0;
        let (x, z) = if u < PI {
            (
                3.0 * cu * (1.0 + su) + 2.0 * r * cu * cv,
                8.0 * su + 2.0 * r * su * cv,
            )
        } else {
            (3.0 * cu * (1.0 + su) - 2.0 * r * cv, 8.0 * su)
        };
        Vec3::new(x + 0.5, 2.0 * r * sv, -z) * 0.33
    };
    let glass = Surface(klein)
        .u_range(0.0..=TAU)
        .v_range(0.0..=TAU)
        .resolution(160, 48);
    let paint = Paint::gradient(IN * 3.3, OUT * 3.3, [TEAL, BLUE, PURPLE]);
    let bottle = sc.add_hidden(glass.fill(paint, 0.25).shine(0.8));
    sc.play(Create(bottle).duration(3.0));
    sc.play(
        sc.camera()
            .anim()
            .orbit_by(TAU, 0.0)
            .duration(10.0)
            .rate(linear),
    );
}

fn main() {
    fernim::run();
}
