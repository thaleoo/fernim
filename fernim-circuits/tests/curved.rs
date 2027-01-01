//! Sources that alternate, diodes and transistors, against what is known of them.

use fernim_circuits::*;
use fernim_core::prelude::*;
use std::f64::consts::{PI, TAU};

const A: (f32, f32) = (-2.0, -1.0);
const B: (f32, f32) = (-2.0, 1.0);
const C: (f32, f32) = (2.0, 1.0);
const D: (f32, f32) = (2.0, -1.0);

#[track_caller]
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

/// The law of a diode at 300 K: 1e-14 A, and 2.7 times as much for each 25.85 mV.
fn diode(volts: f64) -> f64 {
    1e-14 * ((volts / 0.02585).exp() - 1.0)
}

#[test]
fn it_alternates() {
    let circuit = Circuit()
        .alternating(A, B, 10.0, 2.0)
        .resistor(B, C, 5.0)
        .wires([C, D, A]);
    let history = circuit.run(3.0);
    for i in 0..=300 {
        let t = f64::from(i) * 0.01;
        near(
            history.at(t).voltage(1),
            10.0 * (TAU * 2.0 * t).sin(),
            0.005,
        );
        near(history.at(t).current(0), 2.0 * (TAU * 2.0 * t).sin(), 0.001);
    }
    near(circuit.solve().current(1), 0.0, 1e-12);
    // many turns are all seen
    let fast = Circuit()
        .alternating(A, B, 1.0, 50.0)
        .resistor(B, C, 1.0)
        .wires([C, D, A]);
    let volts = fast.run(10.0).voltage(1);
    near(volts(9.985).into(), (TAU * 0.25).sin(), 0.01);
}

/// The impedance of a coil and a resistor, once what there was at the start is gone.
#[test]
fn a_coil_delays_it() {
    let (ohms, henries, hertz) = (3.0, 0.5, 1.0);
    let circuit = Circuit()
        .alternating(A, B, 10.0, hertz)
        .resistor(B, C, ohms)
        .inductor(C, D, henries)
        .wire(D, A);
    let history = circuit.run(6.0);
    let reactance = TAU * hertz * henries;
    let (size, late) = (ohms.hypot(reactance), (reactance / ohms).atan());
    for i in 0..100 {
        let t = 5.0 + f64::from(i) * 0.01;
        let want = 10.0 / size * (TAU * hertz * t - late).sin();
        near(history.at(t).current(2), want, 0.005);
    }
}

#[test]
fn a_diode_lets_it_go_one_way() {
    let circuit = |volts: f64| {
        Circuit()
            .battery(A, B, volts)
            .diode(B, C)
            .resistor(C, D, 100.0)
            .wire(D, A)
            .solve()
    };
    let on = circuit(5.0);
    near(on.voltage(1), 0.7, 0.1);
    near(on.voltage(1) + on.voltage(2), 5.0, 1e-6);
    near(on.current(1) / diode(on.voltage(1)), 1.0, 1e-4);
    near(on.current(1), on.current(2), 1e-9);
    let off = circuit(-5.0);
    near(off.current(1), 0.0, 1e-8);
    near(off.voltage(1), -5.0, 1e-5);
    // a very large voltage is no problem either
    near(circuit(1000.0).current(1), 10.0, 0.02);
    // nor one with nothing else to stop it but the battery
    let short = Circuit().battery(A, B, 0.8).diode(B, A).solve();
    near(short.current(1) / diode(short.voltage(1)), 1.0, 1e-3);
}

#[test]
fn a_led_takes_more() {
    let solved = Circuit()
        .battery(A, B, 9.0)
        .resistor(B, C, 700.0)
        .led(C, D, RED)
        .wire(D, A)
        .solve();
    near(solved.voltage(2), 2.0, 0.1);
    near(solved.current(2), 0.01, 5e-4);
    near((0..4).map(|i| solved.power(i)).sum::<f64>(), 0.0, 1e-9);
}

/// Four diodes make both halves of a wave go the same way.
#[test]
fn a_bridge_of_diodes() {
    let (n, s, e, w) = ((0.0, 2.0), (0.0, -2.0), (2.0, 0.0), (-2.0, 0.0));
    let circuit = Circuit()
        .alternating(s, n, 12.0, 1.0)
        .diode(n, e)
        .diode(s, e)
        .diode(w, n)
        .diode(w, s)
        .resistor(e, w, 1000.0);
    let volts = circuit.run(2.0).voltage(5);
    for i in 0..200 {
        let t = f64::from(i) * 0.01;
        let source = (12.0 * (TAU * t).sin()).abs();
        let got = f64::from(volts(t as f32));
        assert!(got > -1e-3 && got <= source + 1e-3, "{t}: {got}");
        if source > 3.0 {
            near(got, source - 1.35, 0.15);
        }
    }
    // with a capacitor it hardly falls
    let smooth = circuit.capacitor(e, w, 0.005).run(4.0).voltage(5);
    let from_second = (0..200).map(|i| smooth(2.0 + i as f32 * 0.01));
    let (low, high) = from_second.fold((f32::MAX, 0.0_f32), |m, v| (m.0.min(v), m.1.max(v)));
    assert!(low > 9.4 && high < 11.0, "{low} {high}");
}

/// The mean of half a wave is its top divided by pi.
#[test]
fn half_a_wave() {
    let circuit = Circuit()
        .alternating(A, B, 1000.0, 1.0)
        .diode(B, C)
        .resistor(C, D, 1000.0)
        .wire(D, A);
    let volts = circuit.run(1.0).voltage(2);
    let mean = (0..1000).map(|i| f64::from(volts(i as f32 / 1000.0)));
    near(mean.sum::<f64>() / 1000.0, 1000.0 / PI, 1.0);
}

/// The base of both is moved, for the current of the collector.
fn amplifier(base_ohms: f64) -> Solved {
    Circuit()
        .battery((-4.0, -2.0), (-4.0, 2.0), 9.0)
        .resistor((-4.0, 2.0), (0.0, 2.0), 1000.0)
        .npn((-1.0, 0.0), (0.0, 2.0), (0.0, -2.0), 100.0)
        .wire((0.0, -2.0), (-4.0, -2.0))
        .resistor((-4.0, 2.0), (-1.0, 0.0), base_ohms)
        .solve()
}

#[test]
fn a_transistor_gives_more() {
    let now = amplifier(200_000.0);
    let base = (9.0 - 0.7) / 200_000.0;
    near(now.base_current(2) / base, 1.0, 0.02);
    near(now.current(2) / now.base_current(2), 100.0, 0.01);
    near(now.voltage(2), 9.0 - 1000.0 * now.current(2), 1e-6);
    // what comes out of the emitter is all that goes in
    near(now.current(3), now.current(2) + now.base_current(2), 1e-12);
    near((0..5).map(|i| now.power(i)).sum::<f64>(), 0.0, 1e-9);
    // with much more in its base it is as a closed switch
    let full = amplifier(10_000.0);
    assert!(full.voltage(2) < 0.2 && full.voltage(2) > 0.0);
    near(full.current(2), 0.009, 2e-4);
    // and with none, as an open one
    let off = amplifier(1e12);
    near(off.current(2), 0.0, 1e-7);
}

/// The same one upside down, with all the other way round.
#[test]
fn a_pnp_is_the_opposite() {
    let npn = amplifier(200_000.0);
    let pnp = Circuit()
        .battery((-4.0, -2.0), (-4.0, 2.0), -9.0)
        .resistor((-4.0, 2.0), (0.0, 2.0), 1000.0)
        .pnp((-1.0, 0.0), (0.0, 2.0), (0.0, -2.0), 100.0)
        .wire((0.0, -2.0), (-4.0, -2.0))
        .resistor((-4.0, 2.0), (-1.0, 0.0), 200_000.0)
        .solve();
    for part in 0..5 {
        near(pnp.current(part), -npn.current(part), 1e-9);
        near(pnp.voltage(part), -npn.voltage(part), 1e-6);
        near(pnp.power(part), npn.power(part), 1e-9);
    }
    near(pnp.base_current(2), -npn.base_current(2), 1e-12);
}

/// Two transistors that close each other in turn, which is hard to solve.
#[test]
fn one_of_two() {
    let up = [(-2.0, 2.0), (2.0, 2.0)];
    let circuit = Circuit()
        .battery((-5.0, -2.0), (-5.0, 2.0), 5.0)
        .wires([(-5.0, 2.0), up[0], up[1]])
        .resistor(up[0], (-2.0, 1.0), 1000.0) // 3
        .resistor(up[1], (2.0, 1.0), 1200.0) // 4
        .npn((-1.0, 0.0), (-2.0, 1.0), (-2.0, -2.0), 100.0) // 5
        .npn((1.0, 0.0), (2.0, 1.0), (2.0, -2.0), 100.0) // 6
        .resistor((-2.0, 1.0), (1.0, 0.0), 10_000.0)
        .resistor((2.0, 1.0), (-1.0, 0.0), 10_000.0)
        .wires([(2.0, -2.0), (-2.0, -2.0), (-5.0, -2.0)]);
    let now = circuit.solve();
    let (a, b) = (now.voltage(5), now.voltage(6));
    // whichever is, the laws hold
    near(now.voltage(3) + a, 5.0, 1e-4);
    near(now.voltage(4) + b, 5.0, 1e-4);
    near((0..11).map(|i| now.power(i)).sum::<f64>(), 0.0, 1e-7);
}

#[test]
fn it_shines_and_the_time_goes_on() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = Circuit()
        .alternating(A, B, 9.0, 0.25)
        .led(B, C, RED)
        .resistor(C, D, 500.0)
        .wire(D, A);
    let whole = circuit.run(3.0);
    let circuit = sc.add(circuit);
    sc.play(Flow(circuit).duration(1.0).keep());
    sc.play(Flow(circuit).duration(1.0).times(2.0));
    let now = sc.get(circuit).now().current(2);
    near(now, whole.at(3.0).current(2), 1e-4);
    let tl = sc.finish();
    let light = |t: f32| {
        let v = tl.eval_item(circuit, t).unwrap();
        v.root().children[0].children[1].children[1].fill.opacity
    };
    assert!(light(0.9) > 0.9, "{}", light(0.9));
    assert!(light(1.7) < 1e-3, "{}", light(1.7)); // the other half of the wave
}

/// The charges of a transistor are on its lines, and those of its base too.
#[test]
fn charges_of_a_transistor() {
    let mut sc = Scene::new(SceneConfig::default());
    let circuit = Circuit()
        .battery((-4.0, -2.0), (-4.0, 2.0), 9.0)
        .resistor((-4.0, 2.0), (0.0, 2.0), 1000.0)
        .npn((-1.0, 0.0), (0.0, 2.0), (0.0, -2.0), 10.0)
        .wire((0.0, -2.0), (-4.0, -2.0))
        .resistor((-4.0, 2.0), (-1.0, 0.0), 100_000.0);
    let bare = circuit.clone();
    let circuit = sc.add(circuit);
    assert!(bare.root().children[0].children[2].height() >= 4.0 - 1e-3);
    sc.play(Flow(circuit).duration(2.0));
    let tl = sc.finish();
    let v = tl.eval_item(circuit, 1.0).unwrap();
    let charges = &v.root().children[1].children;
    let is_near = |p: Vec3| charges.iter().any(|c| c.center().distance(p) < 0.4);
    assert!(is_near(Vec3::new(-0.7, 0.0, 0.0)) && is_near(Vec3::new(0.0, 1.0, 0.0)));
}

#[test]
#[should_panic(expected = "a source cannot alternate 0 times in a second")]
fn it_alternates_at_least_a_bit() {
    let _ = Circuit().alternating(A, B, 5.0, 0.0);
}

#[test]
#[should_panic(expected = "a part of a circuit cannot have 0 of gain")]
fn a_gain_is_positive() {
    let _ = Circuit().npn(A, B, C, 0.0);
}
