//! Pendulums, orbits, equilibria and a map that becomes chaotic.
//!
//! cargo run -p fernim --features dynamics --example dynamics -- --list
//! cargo run -p fernim --features dynamics --example dynamics -- chaos -q preview

use fernim::dynamics::{
    Bifurcation, Cobweb, Kind, Orbit, Pendulum, PendulumHandleExt, Spring, Swing, Travel,
    equilibria, systems,
};
use fernim::prelude::*;

/// Some double pendulums that start almost at the same place.
#[scene]
fn chaos(sc: &mut Scene) {
    let colors = [BLUE, TEAL, GREEN, YELLOW, RED];
    let all: Vec<_> = (0..5)
        .map(|i| {
            let angle = 2.0 + 0.002 * i as f32;
            Pendulum([1.6, 1.6])
                .angles([angle, angle])
                .colors([colors[i]])
                .hang_from(UP * 0.4)
                .on(sc)
        })
        .collect();
    let title = Text("Five pendulums, 0.002 radians apart").to_edge(UP, 0.4);
    sc.play((Write(title), FadeIn(all.clone())));
    for (&pendulum, color) in all.iter().zip(colors) {
        let trail = pendulum.bob(1).trace().stroke(color, 2.5).last(1.2);
        let trail = sc.add(trail);
        sc.set(trail, |v| v.z_index = -1);
    }
    let swings: Vec<_> = all.iter().map(|&p| Swing(p).duration(14.0)).collect();
    sc.play(swings);
}

/// A pendulum with friction, the field of its angle and its speed, and where it ends.
#[scene]
fn portrait(sc: &mut Scene) {
    let pendulum = Pendulum(1.6)
        .angles(-3.0)
        .speeds(5.5)
        .damping(0.35)
        .hang_from((-4.9, 0.6))
        .on(sc);
    let turn = -9.8 / 1.6;
    let field = move |angle: f32, speed: f32| (speed, turn * angle.sin() - 0.35 * speed);

    let axes = Axes()
        .x_range(-4.0..=10.0, 2.0)
        .y_range(-8.0..=8.0, 4.0)
        .size(8.6, 6.4)
        .shift(RIGHT * 2.3)
        .on(sc);
    let arrows = axes.vector_field(field).opacity(0.55).on(sc);
    sc.play((FadeIn(pendulum), Create(axes)));
    sc.play(FadeIn(arrows));

    // where it could stay: at the bottom, and at the top until something moves it
    let found = equilibria(field, -4.0..=10.0, -8.0..=8.0);
    let marks = found.iter().map(|e| {
        let color = if e.kind.attracts() { GREEN } else { RED };
        let ring = Circle(0.14).stroke(color, 4.0);
        assert!(e.kind == Kind::Saddle || e.kind == Kind::SpiralSink);
        ring.move_to(axes.at(e.at.0, e.at.1)).on(sc)
    });
    let marks: Vec<_> = marks.collect();
    sc.play(LaggedStart(
        marks.iter().map(|&m| Create(m)).collect::<Vec<_>>(),
        0.3,
    ));

    // the same orbit moves the point and the pendulum
    let orbit = sc.get(pendulum).orbit(12.0);
    let map = sc.get(axes).coord_map();
    let path = orbit.on(map, [0, 1]);
    let dot = Dot(path(0.0)).color(YELLOW).on(sc);
    sc.play(FadeIn(dot));
    sc.add(dot.trace().stroke(YELLOW, 4.0));
    sc.play((
        Swing(pendulum).duration(12.0),
        Travel(dot, path).duration(12.0),
    ));
    sc.wait(0.5);
}

/// The map `x -> r x (1 - x)`, as `r` grows, and then all of them.
#[scene]
fn logistic(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=1.0, 0.5)
        .y_range(0.0..=1.0, 0.5)
        .size(6.0, 6.0)
        .shift(LEFT * 3.2)
        .on(sc);
    let r = ValueTracker(2.6).on(sc);
    let curve = Redraw(move |cx| {
        let r = cx.value(r);
        let curve = cx.get(axes).plot(move |x| r * x * (1.0 - x));
        curve.stroke(BLUE, 5.0)
    });
    let web = Redraw(move |cx| {
        let r = cx.value(r);
        Cobweb(&cx.get(axes), move |x| r * x * (1.0 - x), 0.12, 60)
    });
    let (curve, web) = (curve.on(sc), web.on(sc));
    let diagonal = axes.plot(|x| x).stroke(GRAY, 3.0).on(sc);
    sc.play(Create((axes, diagonal, curve)));
    sc.play(Create(web).duration(2.0));

    // the other axes have `r`, and what is left of `x` for each one
    let wide = Axes()
        .x_range(2.6..=4.0, 0.2)
        .y_range(0.0..=1.0, 0.5)
        .size(5.6, 6.0)
        .shift(RIGHT * 3.5)
        .on(sc);
    let logistic = |r: f64, x: f64| r * x * (1.0 - x);
    let all = Bifurcation(sc.get(wide), logistic).dots(YELLOW, 0.35, 0.7);
    let all = all.on(sc);
    let line = Redraw(move |cx| {
        let (r, wide) = (cx.value(r), cx.get(wide));
        Line(wide.c2p(r, 0.0), wide.c2p(r, 1.0)).stroke(BLUE, 3.0)
    });
    let line = line.on(sc);
    sc.play((Create(wide), FadeIn(line)));
    sc.play(FadeIn(all));
    sc.play(r.anim().value(3.95).duration(10.0).rate(linear));
    sc.wait(0.5);
}

/// Three bodies that go along the same eight.
#[scene]
fn eight(sc: &mut Scene) {
    let orbit = Orbit(systems::three_bodies, systems::FIGURE_EIGHT, 13.0);
    let place = |i: usize| {
        let path = orbit.pair(2 * i, 2 * i + 1);
        move |t: f32| {
            let (x, y) = path(t);
            Vec3::new(x, y, 0.0) * 4.0
        }
    };
    let bodies = [(0, BLUE), (1, YELLOW), (2, RED)].map(|(i, color)| {
        let body = Dot(place(i)(0.0)).radius(0.16).color(color).on(sc);
        (i, color, body)
    });
    sc.play(FadeIn(bodies.map(|(_, _, body)| body)));
    for (_, color, body) in bodies {
        let trail = sc.add(body.trace().stroke(color, 4.0).last(1.6));
        sc.set(trail, |v| v.z_index = -1);
    }
    let travels = bodies.map(|(i, _, body)| Travel(body, place(i)).duration(12.65));
    sc.play(travels);
}

/// A weight on a spring, and where it was over time.
#[scene]
fn oscillator(sc: &mut Scene) {
    let orbit = Orbit(systems::spring(6.0, 0.35), [1.4, 0.0], 9.0);
    let axes = Axes()
        .x_range(0.0..=9.0, 1.0)
        .y_range(-1.6..=1.6, 0.8)
        .size(8.6, 3.2)
        .shift(RIGHT * 2.2)
        .on(sc);
    let map = sc.get(axes).coord_map();
    let ceiling = Line((-5.6, 3.4), (-3.4, 3.4)).stroke(GRAY, 6.0).on(sc);
    let height = orbit.coord(0);
    let hang = move |t: f32| Vec3::new(-4.5, height(t), 0.0);
    let weight = Square(0.8).fill(BLUE, 1.0).move_to(hang(0.0)).on(sc);
    let spring = Redraw(move |cx| Spring((-4.5, 3.4), cx.get(weight).edge(UP)).coils(9));
    let spring = spring.on(sc);
    sc.play((Create((ceiling, axes)), FadeIn((spring, weight))));

    let pen = Dot(map.c2p(Vec3::new(0.0, 1.4, 0.0))).color(YELLOW).on(sc);
    let level = Redraw(move |cx| {
        let (a, b) = (cx.get(weight).right(), cx.get(pen).center());
        Line(a, b).stroke(GRAY, 2.0).z_index(-1)
    });
    sc.play(FadeIn((pen, level)));
    sc.add(pen.trace().stroke(YELLOW, 4.0));
    let height = orbit.coord(0);
    let curve = map.clone();
    let write = move |t: f32| curve.c2p(Vec3::new(t, height(t), 0.0));
    sc.play((
        Travel(weight, hang).duration(9.0),
        Travel(pen, write).duration(9.0),
    ));
    // a mark for each time that it turns
    let turns = orbit.turn_times(0).into_iter().map(|t| {
        let at = map.c2p(Vec3::new(t, orbit.at(t)[0] as f32, 0.0));
        Dot(at).radius(0.07).color(RED)
    });
    sc.play(FadeIn(Group(turns.collect::<Vec<_>>())));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
