//! The currents against what the laws say, and what is seen of them.

use fernim_circuits::*;
use fernim_core::prelude::*;

const A: (f32, f32) = (-2.0, -1.0);
const B: (f32, f32) = (-2.0, 1.0);
const C: (f32, f32) = (2.0, 1.0);
const D: (f32, f32) = (2.0, -1.0);

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5 * b.abs().max(1.0), "{a} is not {b}");
}

#[test]
fn ohm() {
    let circuit = Circuit()
        .battery(A, B, 12.0)
        .resistor(B, C, 100.0)
        .resistor(C, D, 200.0)
        .wire(D, A);
    let solved = circuit.solve();
    for part in 0..4 {
        near(solved.current(part), 0.04);
    }
    near(solved.voltage(0), -12.0);
    near(solved.voltage(1), 4.0);
    near(solved.voltage(2), 8.0);
    near(solved.power(0), -0.48);
    near((0..4).map(|i| solved.power(i)).sum::<f64>(), 0.0);
}

#[test]
fn side_by_side() {
    let circuit = Circuit()
        .battery(A, B, 12.0)
        .wires([B, (0.0, 1.0), C])
        .resistor((0.0, 1.0), (0.0, -1.0), 100.0)
        .resistor(C, D, 50.0)
        .wires([D, (0.0, -1.0), A]);
    let solved = circuit.solve();
    near(solved.current(3), 0.12);
    near(solved.current(4), 0.24);
    near(solved.current(0), 0.36);
    // the wires have what goes through them
    near(solved.current(1), 0.36);
    near(solved.current(2), 0.24);
    // and two wires between the same points share it
    let circuit = Circuit()
        .battery(A, B, 1.0)
        .resistor(B, C, 1.0)
        .wire(C, D)
        .wire(D, A)
        .wire(A, D);
    let solved = circuit.solve();
    near(solved.current(3), 0.5);
    near(solved.current(4), -0.5);
}

/// One of Wheatstone, which is not only in series and side by side.
#[test]
fn a_bridge() {
    let bridge = |last: f64| {
        Circuit()
            .battery((0.0, -2.0), (0.0, 2.0), 10.0)
            .resistor((0.0, 2.0), (-1.0, 0.0), 100.0)
            .resistor((0.0, 2.0), (1.0, 0.0), 200.0)
            .resistor((-1.0, 0.0), (0.0, -2.0), 300.0)
            .resistor((1.0, 0.0), (0.0, -2.0), last)
            .resistor((-1.0, 0.0), (1.0, 0.0), 50.0)
            .solve()
    };
    near(bridge(600.0).current(5), 0.0);
    // by the laws of Kirchhoff, with the last one of 100 ohms
    let solved = bridge(100.0);
    near(solved.current(1), solved.current(3) + solved.current(5));
    near(solved.current(4), solved.current(2) + solved.current(5));
    near(solved.voltage(1) + solved.voltage(5), solved.voltage(2));
    near(solved.voltage(1) + solved.voltage(3), 10.0);
    assert!(solved.current(5) > 0.01);
}

#[test]
fn open_and_apart() {
    let circuit = |is_closed| {
        Circuit()
            .battery(A, B, 6.0)
            .switch(B, C, is_closed)
            .lamp(C, D, 3.0)
            .wire(D, A)
    };
    near(circuit(false).solve().current(2), 0.0);
    near(circuit(false).solve().voltage(1), 6.0);
    near(circuit(true).solve().current(2), 2.0);
    // what hangs alone is no problem
    let alone = Circuit().resistor(A, B, 10.0).capacitor(C, D, 1.0);
    near(alone.solve().current(0), 0.0);
    assert!(Circuit().solve().clone() == Circuit().solve());
    assert_eq!(
        (circuit(true).is_closed(1), circuit(true).is_closed(0)),
        (Some(true), None)
    );
}

#[test]
fn a_capacitor_is_charged() {
    let circuit = Circuit()
        .battery(A, B, 5.0)
        .resistor(B, C, 1000.0)
        .capacitor(C, D, 0.001)
        .wire(D, A);
    let history = circuit.run(5.0);
    for i in 0..=50 {
        let t = f64::from(i) * 0.1;
        let now = history.at(t);
        assert!(
            (now.voltage(2) - 5.0 * (1.0 - (-t).exp())).abs() < 2e-5,
            "{t}"
        );
        assert!(
            (now.current(1) - 0.005 * (-t).exp()).abs() < 2e-7 + 1e-6 * f64::from(u8::from(i == 0)),
            "{t}: {}",
            now.current(1)
        );
    }
    near(circuit.solve().voltage(2), 5.0);
    assert!((history.voltage(2)(1.0) - history.at(1.0).voltage(2) as f32).abs() < 1e-6);
    // the functions do not need it any more
    let (voltage, current) = (circuit.run(5.0).voltage(2), circuit.run(5.0).current(1));
    assert_eq!(voltage(1.0), history.voltage(2)(1.0));
    assert_eq!(current(1.0), history.current(1)(1.0));
}

#[test]
fn an_inductor_and_a_capacitor_swing() {
    // 1 H and 1/(4 pi^2) F: once in a second
    let farads = 1.0 / std::f64::consts::TAU.powi(2);
    let open = Circuit()
        .battery(A, B, 1.0)
        .switch(B, C, true)
        .inductor(C, D, 1.0)
        .capacitor(D, A, farads);
    let history = open.run(6.0);
    for i in 0..=60 {
        let t = f64::from(i) * 0.1;
        let want = 1.0 - (std::f64::consts::TAU * t).cos();
        assert!((history.at(t).voltage(3) - want).abs() < 2e-3, "{t}");
    }
    // the current of an inductor at rest is only stopped by the rest
    let circuit = Circuit()
        .battery(A, B, 10.0)
        .resistor(B, C, 5.0)
        .inductor(C, D, 2.0)
        .wire(D, A);
    near(circuit.solve().current(2), 2.0);
    let current = circuit.run(4.0).current(2);
    assert!((current(0.4) - 2.0 * (1.0 - (-1.0_f32).exp())).abs() < 1e-4);
}

#[test]
fn it_goes_on_from_what_it_had() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = Circuit()
        .battery(A, B, 5.0)
        .resistor(B, C, 1000.0)
        .capacitor(C, D, 0.001)
        .switch(D, A, true);
    let whole = circuit.run(3.0);
    let circuit = sc.add(circuit);
    sc.play(Flow(circuit).duration(1.0));
    let once = sc.get(circuit).now().voltage(2);
    assert!((once - whole.at(1.0).voltage(2)).abs() < 1e-4, "{once}");
    sc.play(Flow(circuit).duration(1.0).times(2.0));
    let then = sc.get(circuit).now().voltage(2);
    assert!((then - whole.at(3.0).voltage(2)).abs() < 1e-3);
    // with the switch open it stays
    sc.play(Toggle(circuit, 3));
    assert_eq!(sc.get(circuit).is_closed(3), Some(false));
    sc.play(Flow(circuit).duration(1.0));
    assert!((sc.get(circuit).now().voltage(2) - then).abs() < 1e-6);
}

/// The charges move, and they are always on the lines.
#[test]
fn charges_and_lamps() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = Circuit()
        .battery(A, B, 6.0)
        .wire(B, C)
        .lamp(C, D, 3.0)
        .wire(D, A);
    let circuit = sc.add(circuit);
    sc.set(circuit, |c| {
        c.scale_about(1.5, ORIGIN).shift(RIGHT);
    });
    sc.play(Flow(circuit).duration(2.0));
    let end = sc.get(circuit).clone();
    assert!(end.root().children[1].children.is_empty());
    let tl = sc.finish();
    let at = |t: f32| tl.eval_item(circuit, t).unwrap();
    let (a, b) = (at(1.0), at(1.1));
    let charges = |c: &Circuit| c.root().children[1].children.clone();
    // 12 units of lines, and one each 0.5
    assert_eq!(charges(&a).len(), 24);
    let one = charges(&a)[6].center();
    let moved = charges(&b).into_iter().map(|c| c.center().distance(one));
    let moved = moved.fold(f32::MAX, f32::min);
    assert!((moved - 1.5 * 0.1 * 1.5).abs() < 0.01, "{moved}");
    for charge in charges(&a) {
        let p = (charge.center() - RIGHT) / 1.5;
        let is_on = (p.x.abs() - 2.0).abs() < 1e-3 || (p.y.abs() - 1.0).abs() < 1e-3;
        assert!(is_on, "{p}");
    }
    let light = |c: &Circuit| c.root().children[0].children[2].children[1].fill.opacity;
    assert!(light(&a) > 0.99 && light(&end) == 0.0);
}

#[test]
fn a_switch_moves_its_lever() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = sc.add(
        Circuit()
            .battery(A, B, 6.0)
            .switch(B, C, false)
            .wire(C, D)
            .wire(D, A),
    );
    let lever = |c: &Circuit| c.root().children[0].children[1].children[1].clone();
    assert!(lever(sc.get(circuit)).height() > 0.3);
    sc.play(Toggle(circuit, 1));
    assert!(lever(sc.get(circuit)).height() < 1e-3);
    let closed = Circuit().battery(A, B, 6.0).switch(B, C, true);
    let (p, q) = (lever(sc.get(circuit)), lever(&closed));
    for (p, q) in p.points.iter().zip(&q.points) {
        assert!(p.distance(*q) < 1e-3);
    }
    sc.play(Toggle(circuit, 1));
    assert!(lever(sc.get(circuit)).height() > 0.3);
    sc.play(circuit.part_at(0).anim().color(RED));
}

#[test]
#[should_panic(expected = "the part 0 of this circuit is not a switch")]
fn only_switches_are_opened() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = sc.add(Circuit().battery(A, B, 6.0));
    sc.play(Toggle(circuit, 0));
}

#[test]
#[should_panic(expected = "a part of a circuit cannot have -3 ohms")]
fn ohms_are_positive() {
    let _ = Circuit().resistor(A, B, -3.0);
}

#[test]
fn gates() {
    let tables = [
        (Gate::And, [false, false, false, true]),
        (Gate::Or, [false, true, true, true]),
        (Gate::Xor, [false, true, true, false]),
        (Gate::Nand, [true, true, true, false]),
        (Gate::Nor, [true, false, false, false]),
        (Gate::Xnor, [true, false, false, true]),
        (Gate::Not, [true, true, false, false]),
    ];
    for (gate, table) in tables {
        assert_eq!(gate.table(), table, "{gate:?}");
        let v = gate.into_item();
        assert!((v.width() - 1.4).abs() < 1e-3, "{gate:?}: {}", v.width());
        assert!(v.center().distance(Vec3::ZERO) < 1e-3, "{gate:?}");
    }
}

#[test]
fn dots_where_they_are_joined() {
    let circuit = Circuit()
        .battery(A, B, 12.0)
        .wires([B, (0.0, 1.0), C])
        .joints()
        .resistor((0.0, 1.0), (0.0, -1.0), 100.0)
        .resistor(C, D, 50.0)
        .wires([D, (0.0, -1.0), A]);
    let dots = &circuit.root().children[2].children;
    let at: Vec<_> = dots.iter().map(|d| d.center()).collect();
    assert_eq!(at.len(), 2);
    assert!(at[0].distance(UP) < 1e-3 && at[1].distance(DOWN) < 1e-3);
    // they stay while the charges move
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = sc.add(circuit);
    sc.play(Flow(circuit).duration(1.0));
    assert_eq!(sc.get(circuit).root().children[2].children.len(), 2);
}
