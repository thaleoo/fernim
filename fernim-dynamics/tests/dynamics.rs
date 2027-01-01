//! The solutions against those that are known, and what is drawn with them.

use fernim_core::prelude::*;
use fernim_dynamics::{
    Bifurcation, Cobweb, Kind, Orbit, Pendulum, PendulumHandleExt, Spring, Swing, Travel,
    equilibria, systems,
};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

#[test]
fn an_orbit_is_the_known_solution_between_the_steps_too() {
    let circle = Orbit(|_, [x, v]| [v, -x], [1.0, 0.0], 50.0);
    let growth = Orbit(|_, [x]| [x], [1.0], 5.0);
    let forced = Orbit(|t, [_]| [t.cos()], [0.0], 30.0); // it depends on the time
    for i in 0..=1000 {
        let part = i as f32 / 1000.0;
        let t = 50.0 * part;
        near(circle.at(t)[0], f64::from(t).cos(), 1e-6);
        near(circle.at(t)[1], -f64::from(t).sin(), 1e-6);
        let t = 5.0 * part;
        near(growth.at(t)[0] / f64::from(t).exp(), 1.0, 1e-7);
        let t = 30.0 * part;
        near(forced.at(t)[0], f64::from(t).sin(), 1e-7);
    }
    // a looser one is not as good, and takes fewer steps
    let loose = Orbit::within(1e-3, |_, [x, v]| [v, -x], [1.0, 0.0], 50.0);
    near(loose.at(50.0)[0], 50.0_f64.cos(), 0.1);
    assert!(format!("{loose:?}").len() <= format!("{circle:?}").len());
}

#[test]
fn an_orbit_knows_when_things_happen() {
    let wave = Orbit(|_, [x, v]| [v, -x], [0.0, 1.0], 20.0); // the sine
    let turns = wave.turn_times(0);
    let zeros = wave.crossings(|x| x[0]);
    assert_eq!((turns.len(), zeros.len()), (6, 6)); // the start is not a crossing
    for (i, (turn, zero)) in turns.iter().zip(&zeros).enumerate() {
        near((*turn).into(), (i as f64 + 0.5) * f64::from(PI), 1e-5);
        near((*zero).into(), (i as f64 + 1.0) * f64::from(PI), 1e-5);
    }
    // one that never moves does not turn
    let still = Orbit(|_, [_]| [0.0], [3.0], 5.0);
    assert!(still.turn_times(0).is_empty() && still.crossings(|x| x[0]).is_empty());
}

#[test]
fn an_orbit_that_blows_up_ends_there() {
    let orbit = Orbit(|_, [x]| [x * x], [1.0], 5.0);
    let end = *orbit.times().end();
    assert!((end - 1.0).abs() < 1e-3, "{end}");
    assert!(orbit.coord(0)(0.5) > 1.9 && orbit.coord(0)(2.0).is_nan());
    assert!(orbit.at(4.0)[0].is_finite());
    let never = Orbit(|_, [_]| [f64::NAN], [1.0], 5.0);
    assert_eq!((never.at(0.0), never.at(3.0)), (vec![1.0], vec![1.0]));
}

#[test]
fn the_three_bodies_come_back() {
    let orbit = Orbit(systems::three_bodies, systems::FIGURE_EIGHT, 6.3259);
    let (start, end) = (orbit.at(0.0), orbit.at(6.3259));
    start.iter().zip(&end).for_each(|(a, b)| near(*a, *b, 1e-3));
}

#[test]
#[should_panic(expected = "has 2 coordinates, from 0, so there is no 2")]
fn there_is_no_such_coordinate() {
    let _ = Orbit(|_, [x, v]| [v, -x], [1.0, 0.0], 1.0).coord(2);
}

#[test]
#[should_panic(expected = "must last some seconds")]
fn an_orbit_must_last() {
    let _ = Orbit(|_, [x]| [x], [1.0], 0.0);
}

/// The period of a pendulum is that of the arithmetic and geometric mean.
#[test]
fn a_pendulum_takes_as_long_as_it_should() {
    for angle in [0.1_f64, 1.0, 2.5] {
        let (mut a, mut b) = (1.0, (angle / 2.0).cos());
        for _ in 0..10 {
            (a, b) = ((a + b) / 2.0, (a * b).sqrt());
        }
        let period = std::f64::consts::TAU * (2.0 / 9.8_f64).sqrt() / a;
        let turns = Pendulum(2.0).angles(angle).orbit(20.0).turn_times(0);
        for (i, t) in turns.iter().enumerate() {
            near((*t).into(), (i + 1) as f64 * period / 2.0, 1e-4);
        }
        assert!(turns.len() > 5);
    }
}

#[test]
fn a_pendulum_of_many_weights_keeps_its_energy() {
    let mut sc = scene();
    let p = Pendulum([1.0, 0.5, 1.5, 0.7]).angles([2.0, 1.0, -1.0, 3.0]);
    let p = sc.add(p.masses([1.0, 2.0, 0.5, 1.0]));
    let before = sc.get(p).energy();
    sc.play(Swing(p).duration(10.0));
    let after = sc.get(p);
    near(after.energy(), before, 1e-5);
    assert!(after.angles_now() != [2.0, 1.0, -1.0, 3.0]);
    // and with friction it stops at the bottom
    let slow = sc.add(Pendulum([1.0, 1.0]).damping(2.0));
    sc.play(Swing(slow).duration(30.0));
    near(sc.get(slow).energy(), -9.8 * 3.0, 1e-3);
}

/// Two swings are as one, wherever the pendulum is and however it is seen.
#[test]
fn a_pendulum_goes_on_and_can_be_moved() {
    let mut sc = scene();
    let new = || Pendulum([1.0, 1.0]).angles([1.5, 2.0]);
    let (one, two) = (sc.add(new()), sc.add(new().hang_from(LEFT * 2.0)));
    let still = sc.add(Dot(ORIGIN));
    sc.play((
        Swing(one).duration(2.0),
        Succession((Swing(two).duration(0.7), Swing(two).duration(1.3))),
    ));
    let (a, b) = (sc.get(one).clone(), sc.get(two).clone());
    for (x, y) in a.angles_now().iter().zip(b.angles_now()) {
        near(*x, *y, 1e-6);
    }
    let last = |v: &VItem| v.children[2].children[1].center();
    assert!((last(a.root()) - last(b.root()) - RIGHT * 2.0).length() < 1e-4);

    sc.play(
        two.anim()
            .shift(RIGHT * 3.0 + UP)
            .rotate_about(PI / 2.0, ORIGIN)
            .scale(0.5),
    );
    sc.play(Swing(two));
    sc.play((Swing(one), still.anim().shift(UP)));
    let (a, b) = (sc.get(one).root(), sc.get(two).root());
    // the lengths, and the ends of the rods, are still those of the pendulum
    for i in 0..2 {
        let (long, short) = (
            &a.children[0].children[i].points,
            &b.children[0].children[i].points,
        );
        near(long[0].distance(long[3]).into(), 1.0, 1e-4);
        near(short[0].distance(short[3]).into(), 0.5, 1e-4);
        let bob = b.children[2].children[i].center();
        assert!((short[3] - bob).length() < 1e-4);
    }
    // what was painted stays painted
    sc.play(two.bob(0).anim().color(GREEN));
    sc.play(Swing(two));
    let bob = &sc.get(two).root().children[2].children[0];
    assert_eq!(bob.fill.paint.color(), GREEN);
    let tl = sc.finish();
    assert!(tl.frame_at(3.0).is_ok());
}

#[test]
#[should_panic(expected = "a pendulum of 2 weights has 2 angles, not 3")]
fn a_pendulum_has_an_angle_for_each_weight() {
    let _ = Pendulum([1.0, 1.0]).angles([1.0, 2.0, 3.0]);
}

#[test]
#[should_panic(expected = "must be positive and finite")]
fn a_pendulum_has_real_lengths() {
    let _ = Pendulum([1.0, 0.0]);
}

#[test]
fn an_item_travels_along_an_orbit() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(-2.0..=2.0, 1.0).size(8.0, 4.0));
    let dot = sc.add(Dot(ORIGIN));
    let orbit = Orbit(|_, [x, v]| [v, -x], [1.0, 0.0], 10.0);
    let map = sc.get(axes).coord_map();
    sc.play(Travel(dot, orbit.on(map.clone(), [0, 1])).duration(2.0));
    let at = sc.get(axes).c2p(2.0_f32.cos(), -2.0_f32.sin());
    assert!((sc.get(dot).center() - at).length() < 1e-4);
    sc.play(Travel(dot, orbit.on(map, [0, 1])).start_at(2.0).speed(3.0));
    let at = sc.get(axes).c2p(5.0_f32.cos(), -5.0_f32.sin());
    assert!((sc.get(dot).center() - at).length() < 1e-4);
}

#[test]
fn a_spring_goes_from_end_to_end() {
    for (a, b) in [
        (LEFT, RIGHT * 3.0),
        (UP, UP),
        (ORIGIN, OUT),
        (ORIGIN, RIGHT * 0.1),
    ] {
        let spring = Spring(a, b).coils(5).build();
        assert_eq!((spring.points[0], *spring.points.last().unwrap()), (a, b));
        assert_eq!(spring.points.len(), 4 * 13);
        assert!(spring.points.iter().all(|p| p.is_finite()));
    }
    assert!((Spring(LEFT, RIGHT).width(0.6).build().height() - 0.6).abs() < 1e-5);
    assert_eq!(Spring(LEFT, RIGHT).coils(0).build().points.len(), 4 * 3);
}

#[test]
fn equilibria_of_each_kind() {
    type Field = fn(f32, f32) -> (f32, f32);
    let all: [(Field, Kind); 7] = [
        (|x, y| (-x, -2.0 * y), Kind::Sink),
        (|x, y| (x, 2.0 * y), Kind::Source),
        (|x, y| (x, -y), Kind::Saddle),
        (|x, y| (-0.3 * x - y, x - 0.3 * y), Kind::SpiralSink),
        (|x, y| (0.3 * x - y, x + 0.3 * y), Kind::SpiralSource),
        (|x, y| (-y, x), Kind::Center),
        (|x, y| (x * x, -y), Kind::Unknown),
    ];
    for (f, kind) in all {
        let found = equilibria(f, -3.0..=3.0, -2.0..=2.0);
        assert!(
            found
                .iter()
                .any(|e| e.kind == kind && e.at.0.hypot(e.at.1) < 0.02),
            "{found:?}"
        );
        if kind != Kind::Unknown {
            assert_eq!(found.len(), 1, "{found:?}");
        }
    }
    // prey and predators: none of them, or as many as keep each other
    let found = equilibria(|x, y| (x - x * y, x * y - y), -0.5..=3.0, -0.5..=3.0);
    let kinds: Vec<_> = found.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [Kind::Saddle, Kind::Center]);
    near(found[1].at.0.into(), 1.0, 1e-4);
    // none
    assert!(equilibria(|_, _| (1.0, 0.0), -1.0..=1.0, -1.0..=1.0).is_empty());
}

#[test]
fn a_cobweb_goes_between_the_curve_and_the_diagonal() {
    let axes = Axes().x_range(0.0..=1.0, 0.5).y_range(0.0..=1.0, 0.5);
    let web = Cobweb(&axes, |x| 2.0 * x * (1.0 - x), 0.1, 3).build();
    assert_eq!(web.points.len(), 4 * 6);
    let p = |x, y| axes.c2p(x, y);
    let ends = [p(0.1, 0.0), p(0.1, 0.18), p(0.18, 0.18), p(0.18, 0.2952)];
    for (i, end) in ends.iter().enumerate() {
        assert!((web.points[4 * i] - *end).length() < 1e-4);
    }
    // it stops where there is nothing more
    assert_eq!(
        Cobweb(&axes, |x| 1.0 / (x - 0.1), 0.1, 9)
            .build()
            .points
            .len(),
        0
    );
}

#[test]
fn a_bifurcation_has_as_many_branches_as_it_should() {
    let axes = Axes().x_range(2.5..=3.55, 0.5).y_range(0.0..=1.0, 0.5);
    let all = Bifurcation(&axes, |r, x| r * x * (1.0 - x))
        .columns(105)
        .build();
    let branches = |r: f32| {
        // the middle of a column
        let at = axes
            .c2p(2.5 + ((r - 2.5) / 0.01).floor() * 0.01 + 0.005, 0.0)
            .x;
        all.points
            .iter()
            .filter(|p| (p.x - at).abs() < 1e-3)
            .count()
    };
    assert_eq!([2.6, 3.2, 3.5].map(branches), [1, 2, 4]);
    // the fixed point of 2.605 is 1 - 1 / r
    let (x, y) = axes.p2c(all.points[10]).unwrap();
    near(y.into(), 1.0 - 1.0 / f64::from(x), 1e-4);
}

#[test]
fn a_function_outlives_its_orbit() {
    let orbit = |start| Orbit(systems::lorenz, start, 1.0);
    let x = [[1.0, 1.0, 1.0], [2.0, 1.0, 1.0]].map(|start| orbit(start).coord(0));
    assert_eq!([x[0](0.0), x[1](0.0)], [1.0, 2.0]);
    let start = [1.0, 2.0, 3.0];
    let (pair, triple) = (orbit(start).pair(1, 2), orbit(start).triple(0, 1, 2));
    assert_eq!((pair(0.0), triple(0.0)), ((2.0, 3.0), (1.0, 2.0, 3.0)));
    let mut sc = scene();
    let axes = Axes().on(&mut sc);
    let map = sc.get(axes).coord_map();
    let place = orbit(start).on(map.clone(), [0, 1]);
    assert_eq!(place(0.0), map.c2p(Vec3::new(1.0, 2.0, 0.0)));
}
