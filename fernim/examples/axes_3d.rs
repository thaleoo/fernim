//! Axes in space: a surface on them, a curve that goes along it, and a camera that goes around.
//!
//! cargo run --release -p fernim --example axes_3d -- waves -q preview
//! cargo run --release -p fernim --example axes_3d -- helix -q preview

use fernim::prelude::*;

/// A surface with all three axes at their own scale, and then with others.
#[scene]
fn waves(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-40.0 * DEGREES, 68.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );

    let axes = Axes3D()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-3.0..=3.0, 1.0)
        .z_range(-20.0..=20.0, 10.0)
        .size(7.6, 7.6, 4.6)
        .numbers()
        .labels("x", "y", "z")
        .on(sc);
    sc.play(Create(axes).duration(1.5));

    let f = |x: f32, y: f32| 12.0 * x.sin() * y.cos();
    let surface = axes.plot_surface(f).colorscale([BLUE, TEAL, YELLOW]).on(sc);
    sc.play(Create(surface).duration(2.0));

    // a ball that goes around over it
    let t = sc.add(ValueTracker(0.0));
    let at = move |t: f32| (2.0 * t.cos(), 2.0 * t.sin());
    let path = move |t: f32| {
        let (x, y) = at(t);
        (x, y, f(x, y) + 0.4)
    };
    let ring = axes.parametric(path, 0.0..=TAU).stroke(WHITE, 4.0);
    let ball = Redraw(move |cx| {
        let (x, y, z) = path(cx.value(t));
        Sphere(0.12)
            .fill(RED, 1.0)
            .move_to(cx.get(axes).c2p(x, y, z))
    });
    sc.play((Create(ring), FadeIn(ball)));

    let turn = sc.camera().anim().orbit_by(TAU, 0.0);
    sc.play((turn, t.anim().value(2.0 * TAU)).duration(8.0));

    // the surface, the curve and the ball stay at their coordinates
    let zoom = axes
        .anim()
        .z_range(-40.0..=40.0, 20.0)
        .x_range(-5.0..=5.0, 1.0);
    sc.play(zoom.duration(2.0));
    sc.wait(1.0);
}

/// A curve that goes up around a tube, and the three axes with a color each.
#[scene]
fn helix(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-40.0 * DEGREES, 68.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );
    let axes = Axes3D()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .z_range(0.0..=3.0, 1.0)
        .size(5.2, 5.2, 4.2)
        .numbers()
        .labels("x", "y", "z")
        .on(sc);
    let tube = axes
        .parametric_surface(|a, z| (a.cos(), a.sin(), z), 0.0..=TAU, 0.0..=3.0)
        .resolution(24, 12)
        .fill(TEAL, 0.5)
        .wireframe()
        .on(sc);
    let curve = axes
        .parametric(|t| (t.cos(), t.sin(), t / TAU), 0.0..=3.0 * TAU)
        .stroke(YELLOW, 6.0)
        .on(sc);
    let ball = Sphere(0.12)
        .fill(RED, 1.0)
        .pin(axes.at(1.0, 0.0, 0.0))
        .on(sc);

    sc.play(Create(axes));
    sc.play((
        axes.x_axis().anim().color(RED_B),
        axes.y_axis().anim().color(GREEN_B),
        axes.z_axis().anim().color(BLUE_B),
    ));
    sc.play((Create(tube), FadeIn(ball)));
    let up = (Create(curve), MoveAlongPath(ball, curve));
    let turn = sc.camera().anim().orbit_by(PI, 0.0);
    sc.play((up, turn).duration(6.0));
    sc.play(axes.anim().z_range(0.0..=6.0, 2.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
