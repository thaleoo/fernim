//! Lines, arrows and dots with a body: a vector and its coordinates, the cross product of two
//! vectors, and the normals of a surface.
//!
//! cargo run --release -p fernim --example arrows_3d -- coordinates -q preview
//! cargo run --release -p fernim --example arrows_3d -- cross_product -q preview
//! cargo run --release -p fernim --example arrows_3d -- normals -q preview

use fernim::prelude::*;

/// A vector, and the way to its tip along each axis. They go to other coordinates, and stay there
/// when the axes change.
#[scene]
fn coordinates(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-50.0 * DEGREES, 66.0 * DEGREES)
            .fov(35.0 * DEGREES),
    );
    let axes = Axes3D()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-3.0..=3.0, 1.0)
        .z_range(0.0..=3.0, 1.0)
        .size(6.6, 6.6, 3.3)
        .numbers()
        .labels("x", "y", "z")
        .on(sc);
    sc.play(Create(axes));

    // the corners of the way to a point, from the origin
    let way = |(x, y, z): (f32, f32, f32)| {
        [(0.0, 0.0, 0.0), (x, 0.0, 0.0), (x, y, 0.0), (x, y, z)].map(|(x, y, z)| axes.at(x, y, z))
    };
    let map = sc.get(axes).coord_map();
    let c2p = |x: f32, y: f32, z: f32| map.c2p(Vec3::new(x, y, z));
    let corners = [
        c2p(0.0, 0.0, 0.0),
        c2p(2.0, 0.0, 0.0),
        c2p(2.0, -1.0, 0.0),
        c2p(2.0, -1.0, 2.0),
    ];
    let steps = [(0, RED), (1, GREEN), (2, BLUE)].map(|(i, color)| {
        let line = Line3D(corners[i], corners[i + 1]).color(color);
        line.attach(axes).on(sc)
    });
    let vector = Arrow3D(corners[0], corners[3]).radius(0.04).color(YELLOW);
    let vector = vector.attach(axes).on(sc);
    let dot = Dot3D(ORIGIN).pin(axes.at(2.0, -1.0, 2.0)).on(sc);
    sc.play(Create(vector));
    sc.play(Succession(steps.map(|line| Create(line).duration(0.7))));
    sc.play(FadeIn(dot));

    let turn = sc.camera().anim().orbit_by(80.0 * DEGREES, 0.0);
    let go_to = |p: (f32, f32, f32)| {
        let way = way(p);
        let steps = [0, 1, 2].map(|i| {
            let line = steps[i].anim();
            line.put_start_on(way[i]).put_end_on(way[i + 1])
        });
        let vector = vector.anim().put_end_on(way[3]);
        (steps, vector, dot.anim().move_to(way[3]))
    };
    let ways = Succession((
        go_to((-2.0, 1.0, 3.0)).duration(2.0),
        go_to((1.0, 2.0, 1.0)).duration(2.0),
    ));
    sc.play((ways, turn.duration(4.0)));

    let wider = axes
        .anim()
        .x_range(-6.0..=6.0, 2.0)
        .y_range(-6.0..=6.0, 2.0)
        .z_range(0.0..=1.5, 0.5);
    sc.play(wider.duration(2.0));
    sc.wait(1.0);
}

/// Two vectors and their cross product, which follows them while one turns.
#[scene]
fn cross_product(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-50.0 * DEGREES, 66.0 * DEGREES)
            .fov(35.0 * DEGREES),
    );
    sc.set(sc.camera(), |cam| cam.height = 7.6);
    let axes = Axes3D()
        .x_range(-3.0..=3.0, 1.0)
        .y_range(-3.0..=3.0, 1.0)
        .z_range(-3.0..=3.0, 1.0)
        .size(6.0, 6.0, 6.0)
        .stroke(GRAY, 2.0)
        .labels("x", "y", "z")
        .on(sc);
    sc.play(Create(axes));

    let a = Vec3::new(2.0, 0.0, 0.0);
    let turned = |angle: f32| Vec3::new(angle.cos(), angle.sin(), 0.0) * 1.5;
    let angle = sc.add(ValueTracker(50.0 * DEGREES));

    let u = Arrow3D(ORIGIN, a).color(RED).on(sc);
    let v = Redraw(move |cx| {
        let end = turned(cx.value(angle));
        Arrow3D(ORIGIN, end).color(GREEN)
    })
    .on(sc);
    sc.play((Create(u), Create(v)));

    // the sides of the parallelogram in front of the two vectors, and its corner
    let side = move |cx: &mut UpdateCx| {
        let b = turned(cx.value(angle));
        let lines = [(a, a + b), (b, a + b)];
        let lines = lines.map(|(p, q)| Line3D(p, q).radius(0.015).color(GRAY).build());
        let mut all = Group(lines.clone());
        all.add(Dot3D(a + b).radius(0.06).color(GRAY).build());
        all
    };
    let sides = Redraw(side).on(sc);
    let area = Redraw(move |cx| {
        let b = turned(cx.value(angle));
        Polygon([ORIGIN, a, a + b, b])
            .stroke(TRANSPARENT, 0.0)
            .fill(BLUE, 0.35)
    });
    sc.play((Create(sides), FadeIn(area)));

    let w = Redraw(move |cx| {
        let b = turned(cx.value(angle));
        Arrow3D(ORIGIN, a.cross(b)).radius(0.035).color(YELLOW)
    })
    .on(sc);
    sc.play(Create(w));

    // it is as long as the area, and changes its side when the angle goes through half a turn
    let turn = sc.camera().anim().orbit_by(100.0 * DEGREES, 0.0);
    sc.play((turn, angle.anim().value(310.0 * DEGREES)).duration(8.0));
    sc.wait(1.0);
}

/// Arrows that stand on a surface, and dots where they do.
#[scene]
fn normals(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(-50.0 * DEGREES, 66.0 * DEGREES)
            .fov(35.0 * DEGREES),
    );
    let axes = Axes3D()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .z_range(-2.0..=2.0, 1.0)
        .size(7.0, 7.0, 4.0)
        .stroke(GRAY, 2.0)
        .on(sc);
    let f = |x: f32, y: f32| (x * x - y * y) / 3.0;
    let surface = axes.plot_surface(f).checkerboard([BLUE_D, BLUE_E]).on(sc);
    sc.play((Create(axes), Create(surface).duration(1.5)));

    let map = sc.get(axes).coord_map();
    let place = |x: f32, y: f32| map.c2p(Vec3::new(x, y, f(x, y)));
    let marks = (0..25).map(|i| {
        let [x, y] = [i % 5, i / 5].map(|n| 0.75 * (n as f32 - 2.0));
        let (p, h) = (place(x, y), 1e-2);
        let across = place(x + h, y) - place(x - h, y);
        let along = place(x, y + h) - place(x, y - h);
        let normal = across.cross(along).normalize();
        vgroup![
            Arrow3D(p, p + normal * 0.9).color(YELLOW),
            Dot3D(p).color(RED)
        ]
    });
    let marks = Group(marks).on(sc);
    sc.play(LaggedStartMap(Create, marks, 0.05).duration(2.0));

    let orbit = sc.camera().anim().orbit_by(150.0 * DEGREES, 0.0);
    sc.play(orbit.duration(6.0));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
