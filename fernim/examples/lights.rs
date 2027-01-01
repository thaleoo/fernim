//! Lights of the scene: lamps, spots and a sun, with their shadows.
//!
//! cargo run --release -p fernim --example lights -- lamps -q preview
//! cargo run --release -p fernim --example lights -- theater -q preview
//! cargo run --release -p fernim --example lights -- hills -q preview

use fernim::prelude::*;

/// A square on the XY plane, with this side.
fn floor(side: f32) -> Surface {
    Surface(move |u, v| Vec3::new(u - 0.5, v - 0.5, 0.0) * side).resolution(24, 24)
}

/// From the light of the camera to that of a lamp, which goes around some solids. Then there are
/// three, of different colors.
#[scene]
fn lamps(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-20.0 * DEGREES, 60.0 * DEGREES)
            .fov(40.0 * DEGREES)
            .zoom(1.25)
            .move_to(OUT * 0.7),
    );
    sc.add(floor(24.0).fill(GRAY, 1.0));
    let ball = Sphere(0.9).fill(WHITE, 1.0).shine(0.6);
    sc.add(ball.shift(Vec3::new(-2.4, 0.4, 0.9)));
    let ring = Torus(0.8, 0.28).fill(WHITE, 1.0).shine(0.6);
    let ring = sc.add(ring.shift(Vec3::new(0.2, 0.6, 1.08)));
    sc.set(ring, |v| {
        v.rotate_axis(PI / 2.0, RIGHT, (0.2, 0.6, 1.08));
    });
    sc.add(Cube(1.4).fill(WHITE, 1.0).shift(Vec3::new(2.6, 0.0, 0.7)));
    sc.wait(1.0);

    let lamp = PointLight((0.0, -3.0, 2.6)).color(YELLOW_A).shadows();
    let lamp = sc.add_hidden(lamp.bulb(9.0));
    let night = sc.add_hidden(AmbientLight(0.08));
    sc.play((FadeIn(lamp), FadeIn(night)));
    let around = lamp.anim().rotate_about(TAU, (0.2, 0.4, 0.0));
    sc.play(around.duration(6.0).rate(linear));

    let more = [(-3.0, RED), (0.0, GREEN), (3.0, BLUE)].map(|(x, color)| {
        let light = PointLight((x, -3.0, 2.6)).color(color).shadows();
        sc.add_hidden(light.bulb(9.0))
    });
    sc.play((FadeOut(lamp), LaggedStart(more.map(FadeIn), 0.3)));
    let turn = ring.anim().rotate_about(PI, (0.2, 0.6, 0.0));
    let orbit = sc.camera().anim().orbit_by(50.0 * DEGREES, 0.0);
    sc.play((turn.duration(4.0), orbit.duration(4.0)));
    sc.play(more.map(|light| light.anim().move_to((0.2, -1.6, 3.4))));
    sc.wait(1.0);
}

/// Spots that look for a figure, and find it.
#[scene]
fn theater(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-20.0 * DEGREES, 60.0 * DEGREES)
            .fov(40.0 * DEGREES)
            .zoom(1.25)
            .move_to(OUT * 0.7),
    );
    sc.add(floor(24.0).fill(GRAY, 1.0).shine(0.2));
    let knot = Torus(0.9, 0.3).fill(WHITE, 1.0).shine(0.8);
    let knot = sc.add(knot.shift(OUT * 1.1));

    let night = sc.add_hidden(AmbientLight(0.05));
    sc.wait(0.5);
    let spots = [(-4.0, RED_A), (4.0, TEAL_A)].map(|(x, color)| {
        let spot = SpotLight((x, -3.0, 5.0), (-x * 0.6, 1.5, 0.0)).color(color);
        sc.add_hidden(spot.angle(16.0 * DEGREES).intensity(1.3).shadows())
    });
    sc.play((FadeIn(night), LaggedStart(spots.map(FadeIn), 0.3)));
    for to in [[(2.0, -1.5), (-3.0, 0.5)], [(-1.5, 1.5), (1.5, -1.5)]] {
        let look = [0, 1].map(|i| spots[i].anim().aim_at(to[i]));
        sc.play(look.duration(1.5));
    }
    let look = spots.map(|spot| spot.anim().aim_at((0.0, 0.0, 1.0)));
    sc.play(look.duration(1.2));
    let turn = knot
        .anim()
        .rotate_axis(TAU, RIGHT + UP * 0.4, (0.0, 0.0, 1.1));
    sc.play(turn.duration(5.0));
    sc.wait(0.5);
}

/// The sun over the graph of a function, from noon to the evening.
#[scene]
fn hills(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-20.0 * DEGREES, 60.0 * DEGREES)
            .fov(40.0 * DEGREES)
            .zoom(1.25)
            .move_to(OUT * 0.6),
    );
    let height = |x: f32, y: f32| {
        let hill = |a: f32, b: f32, size: f32| (-((x - a).powi(2) + (y - b).powi(2)) / size).exp();
        2.4 * hill(1.8, 0.8, 0.8) + 1.5 * hill(-1.4, -0.9, 0.5) + 0.8 * hill(-1.2, 2.0, 1.2)
    };
    let hills = Surface(move |x, y| Vec3::new(x, y, height(x, y)))
        .u_range(-4.5..=4.5)
        .v_range(-3.5..=3.5)
        .resolution(160, 120);
    let colors = Paint::gradient(ORIGIN, OUT * 2.4, [BLUE_D, GREEN, YELLOW, WHITE]);
    let hills = sc.add_hidden(hills.fill(colors, 1.0));
    sc.play(Create(hills).duration(1.5));

    let sun = DirectionalLight(OUT + RIGHT * 0.2).soft_shadows(0.06);
    let sun = sc.add_hidden(sun.intensity(1.1));
    let sky = sc.add_hidden(AmbientLight(0.1).color(BLUE_A));
    sc.play((FadeIn(sun), FadeIn(sky)));
    let set = sun
        .anim()
        .rotate_axis(62.0 * DEGREES, UP + RIGHT * 0.3, ORIGIN);
    let set = set.color(Color(1.0, 0.72, 0.42, 1.0));
    let orbit = sc.camera().anim().orbit_by(-30.0 * DEGREES, 0.0);
    sc.play((set.duration(6.0), orbit.duration(6.0)));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
