//! A circuit that is closed, a capacitor that is charged, one that swings, an alternating current that is
//! made straight, a transistor, and gates that add and that remember.
//!
//! cargo run --release -p fernim --features circuits --example circuits -- lamps -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- charge -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- swing -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- adder -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- rectifier -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- transistor -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- full_adder -q preview
//! cargo run --release -p fernim --features circuits --example circuits -- memory -q preview

use fernim::circuits::*;
use fernim::prelude::*;

/// Two lamps side by side: the one with less resistance takes more current and shines more.
#[scene]
fn lamps(sc: &mut Scene) {
    let circuit = Circuit()
        .battery((-5.0, -2.0), (-5.0, 2.0), 9.0)
        .switch((-5.0, 2.0), (-2.0, 2.0), false)
        .wires([(-2.0, 2.0), (1.0, 2.0), (4.0, 2.0)])
        .lamp((1.0, 2.0), (1.0, -2.0), 90.0)
        .lamp((4.0, 2.0), (4.0, -2.0), 30.0)
        .wires([(4.0, -2.0), (1.0, -2.0), (-5.0, -2.0)])
        .on(sc);
    sc.play(Create(circuit).duration(2.0));
    let volts = Text("9 V")
        .font_size(32.0)
        .next_to(circuit.part_at(0), LEFT, 0.3)
        .on(sc);
    let ohms = [(4, "90 Ω"), (5, "30 Ω")].map(|(part, name)| {
        Text(name)
            .font_size(32.0)
            .next_to(circuit.part_at(part), RIGHT, 0.3)
            .on(sc)
    });
    sc.play((FadeIn(volts), FadeIn(ohms[0]), FadeIn(ohms[1])));
    sc.play(Toggle(circuit, 1));

    let solved = sc.get(circuit).solve();
    let amperes = [(4, ohms[0]), (5, ohms[1])].map(|(part, above)| {
        let current = solved.current(part) * 1000.0;
        let text = Text(format!("{current:.0} mA"))
            .font_size(32.0)
            .color(YELLOW);
        text.next_to(above, DOWN, 0.25).on(sc)
    });
    sc.play((
        Flow(circuit).duration(6.0).keep(),
        FadeIn(amperes[0]),
        FadeIn(amperes[1]),
    ));
    sc.play((Toggle(circuit, 1), FadeOut(amperes[0]), FadeOut(amperes[1])));
    sc.play(Flow(circuit).duration(1.0));
}

/// The more a capacitor has, the less current there is.
#[scene]
fn charge(sc: &mut Scene) {
    let circuit = Circuit()
        .battery((-6.0, -1.5), (-6.0, 1.5), 5.0)
        .resistor((-6.0, 1.5), (-2.0, 1.5), 1000.0)
        .capacitor((-2.0, 1.5), (-2.0, -1.5), 0.001)
        .wire((-2.0, -1.5), (-6.0, -1.5))
        .on(sc);
    let axes = Axes()
        .x_range(0.0..=5.0, 1.0)
        .y_range(0.0..=5.0, 1.0)
        .size(6.0, 4.6)
        .numbers()
        .labels("t", "V")
        .shift(RIGHT * 3.0)
        .on(sc);
    sc.play((Create(circuit), Create(axes)));
    let history = sc.get(circuit).run(5.0);
    let resistor = axes.plot(history.voltage(1)).stroke(BLUE, 5.0).on(sc);
    let capacitor = axes.plot(history.voltage(2)).stroke(YELLOW, 5.0).on(sc);
    sc.play((
        circuit.part_at(1).anim().stroke_color(BLUE),
        circuit.part_at(2).anim().stroke_color(YELLOW),
    ));
    // the axes have one second in each of those of the scene
    sc.play((
        Flow(circuit).duration(5.0),
        Create(resistor).duration(5.0).rate(linear),
        Create(capacitor).duration(5.0).rate(linear),
    ));
    sc.wait(1.0);
}

/// What a capacitor has goes to an inductor and back, a bit less each time.
#[scene]
fn swing(sc: &mut Scene) {
    let circuit = Circuit()
        .battery((-3.0, -1.0), (-3.0, 3.0), 5.0)
        .resistor((-3.0, 3.0), (0.0, 3.0), 0.6)
        .inductor((0.0, 3.0), (3.0, 3.0), 1.0)
        .capacitor((3.0, 3.0), (3.0, -1.0), 0.05)
        .wire((3.0, -1.0), (-3.0, -1.0))
        .on(sc);
    let axes = Axes()
        .x_range(0.0..=10.0, 2.0)
        .y_range(-1.2..=1.2, 1.0)
        .size(11.0, 1.7);
    let axes = axes.shift(DOWN * 2.7).on(sc);
    sc.play((Create(circuit), Create(axes)));
    let current = axes
        .plot(sc.get(circuit).run(10.0).current(2))
        .stroke(YELLOW, 4.0)
        .on(sc);
    let current = Create(current).duration(10.0).rate(linear);
    sc.play((Flow(circuit).duration(10.0), current));
    sc.wait(0.5);
}

/// The sum of two bits: what stays is an XOR, and what is carried is an AND.
#[scene]
fn adder(sc: &mut Scene) {
    let (xor, and) = (Gate::Xor, Gate::And);
    let at = [RIGHT * 1.2 + UP * 1.3, RIGHT * 1.2 + DOWN * 1.3];
    let gates = [xor.shift(at[0]).on(sc), and.shift(at[1]).on(sc)];
    let start = [LEFT * 4.0 + UP * 1.55, LEFT * 4.0 + UP * 1.05];
    // each input goes to both gates
    let path = |points: &[Vec3]| {
        let mut line = VItem::empty();
        line.start_new_path(points[0]);
        line.add_points_as_corners(&points[1..]).finish_path();
        line.stroke(GRAY, 5.0)
    };
    let wires = [0, 1].map(|i| {
        let down = LEFT * (2.4 - 0.7 * i as f32);
        let end = at[1] + and.inputs()[i];
        let turn = Vec3::new(down.x, start[i].y, 0.0);
        let low = Vec3::new(down.x, end.y, 0.0);
        let straight = path(&[start[i], at[0] + xor.inputs()[i]]);
        let joint = Circle(0.035).stroke(GRAY, 7.0).move_to(turn);
        vgroup![straight, path(&[turn, low, end]), joint].on(sc)
    });
    let outputs = [0, 1].map(|i| {
        let from = at[i] + xor.output();
        path(&[from, from + RIGHT * 1.6]).on(sc)
    });
    sc.play((gates.map(Create), wires.map(Create), outputs.map(Create)));

    let bit = |on: bool| {
        Text(if on { "1" } else { "0" })
            .font_size(36.0)
            .color(if on { YELLOW } else { GRAY })
    };
    for (a, b) in [(false, true), (true, false), (true, true)] {
        let color = |on: bool| if on { YELLOW } else { GRAY };
        let given = [a, b];
        let inputs = [0, 1].map(|i| bit(given[i]).next_to(start[i], LEFT, 0.2).on(sc));
        let paint = [0, 1].map(|i| wires[i].anim().stroke_color(color(given[i])));
        sc.play((inputs.map(FadeIn), paint));
        let result = [xor.of(a, b), and.of(a, b)];
        let paint = [0, 1].map(|i| outputs[i].anim().stroke_color(color(result[i])));
        let ends = [0, 1].map(|i| bit(result[i]).next_to(outputs[i], RIGHT, 0.2).on(sc));
        sc.play((paint, ends.map(FadeIn)));
        sc.wait(0.8);
        sc.play((inputs.map(FadeOut), ends.map(FadeOut)));
    }
}

/// Four diodes make both halves of a wave go the same way, and a capacitor fills what is between them.
#[scene]
fn rectifier(sc: &mut Scene) {
    let (up, down) = ((-3.0, 3.4), (-3.0, -0.6));
    let (left, right) = ((-5.0, 1.4), (-1.0, 1.4));
    let bridge = |farads: f64| {
        let circuit = Circuit()
            .alternating((-6.6, -0.6), (-6.6, 3.4), 12.0, 0.5) // 0
            .wire((-6.6, 3.4), up)
            .wire((-6.6, -0.6), down)
            .diode(up, right) // 3
            .diode(down, right)
            .diode(left, up)
            .diode(left, down)
            .wires([right, (3.6, 1.4), (6.0, 1.4)])
            .resistor((6.0, 1.4), (6.0, -1.0), 1000.0) // 9
            .wires([(6.0, -1.0), (3.6, -1.0), (-5.0, -1.0), left])
            .joints();
        if farads > 0.0 {
            circuit.capacitor((3.6, 1.4), (3.6, -1.0), farads)
        } else {
            circuit
        }
    };
    let bare = bridge(0.0).on(sc);
    let axes = Axes()
        .x_range(0.0..=8.0, 1.0)
        .y_range(-12.0..=12.0, 6.0)
        .size(12.0, 2.2)
        .shift(DOWN * 2.6)
        .on(sc);
    sc.play((Create(bare).duration(2.0), Create(axes)));
    let history = sc.get(bare).run(8.0);
    let source = axes.plot(move |t| -history.voltage(0)(t));
    let source = source.stroke(GRAY, 3.0).on(sc);
    let straight = sc.get(bare).run(8.0).voltage(9);
    let straight = axes.plot(straight).stroke(YELLOW, 4.0).on(sc);
    let drawn = |curve: Handle<_>| Create(curve).duration(8.0).rate(linear);
    sc.play((Flow(bare).duration(8.0), drawn(source), drawn(straight)));

    // the same one with a capacitor
    let smooth = bridge(0.005);
    let volts = smooth.run(8.0).voltage(9);
    let last = smooth.len() - 1;
    let smooth = sc.add_hidden(smooth);
    let volts = axes.plot(volts).stroke(BLUE, 5.0).on(sc);
    sc.play((FadeOut(bare), FadeIn(smooth)));
    sc.play(smooth.part_at(last).anim().stroke_color(BLUE));
    sc.play((Flow(smooth).duration(8.0), drawn(volts)));
    sc.wait(0.5);
}

/// A little current into the base of a transistor lets a large one go through a light.
#[scene]
fn transistor(sc: &mut Scene) {
    let circuit = Circuit()
        .battery((-5.5, -2.6), (-5.5, 2.8), 9.0) // 0
        .wires([(-5.5, 2.8), (-2.5, 2.8), (1.5, 2.8)])
        .led((1.5, 2.8), (1.5, 0.9), RED) // 3
        .npn((0.3, -0.4), (1.5, 0.9), (1.5, -1.7), 100.0) // 4
        .resistor((1.5, -1.7), (1.5, -2.6), 220.0) // 5
        .wires([(1.5, -2.6), (-5.5, -2.6)])
        .switch((-2.5, 2.8), (-2.5, 0.9), false) // 7
        .resistor((-2.5, 0.9), (-2.5, -0.4), 47_000.0) // 8
        .wire((-2.5, -0.4), (0.3, -0.4))
        .joints()
        .on(sc);
    sc.play(Create(circuit).duration(2.0));
    sc.play(Flow(circuit).duration(1.0));
    sc.play(Toggle(circuit, 7));

    let now = sc.get(circuit).solve();
    let amount = |amperes: f64| Text(format!("{:.2} mA", amperes * 1000.0)).font_size(34.0);
    let base = amount(now.base_current(4)).color(BLUE);
    let through = amount(now.current(4)).color(YELLOW);
    let labels = vgroup![
        base.move_to(LEFT * 1.1 + DOWN * 0.9),
        through.move_to(RIGHT * 2.7 + UP * 0.75)
    ];
    let labels = labels.on(sc);
    sc.play((Flow(circuit).duration(6.0).keep(), FadeIn(labels)));
    sc.play((Toggle(circuit, 7), FadeOut(labels)));
    sc.play(Flow(circuit).duration(1.0));
}

/// The sum of two bits and of what is carried: the signal goes from a gate to the next one.
#[scene]
fn full_adder(sc: &mut Scene) {
    let sum = Logic()
        .input((-5.2, 2.25)) // 0
        .input((-5.2, 1.75)) // 1
        .input((-5.2, 0.5)) // 2
        .gate(Gate::Xor, (-2.0, 2.0), [0, 1]) // 3
        .gate(Gate::Xor, (1.6, 1.75), [3, 2]) // 4
        .gate(Gate::And, (1.6, 0.0), [3, 2]) // 5
        .gate(Gate::And, (1.6, -1.75), [0, 1]) // 6
        .gate(Gate::Or, (4.0, -0.9), [5, 6]) // 7
        .output((5.6, 1.75), 4)
        .output((5.6, -0.9), 7)
        .on(sc);
    sc.play(Create(sum).duration(2.5));
    let names = ["A", "B", "carry"].into_iter().enumerate();
    let names = names.map(|(i, name)| (i, name, LEFT));
    for (i, name, side) in names.chain([(8, "sum", RIGHT), (9, "carry", RIGHT)]) {
        let name = Text(name).font_size(34.0);
        sc.play(FadeIn(name.next_to(sum.node_at(i), side, 0.25)).duration(0.2));
    }
    for inputs in [[true, false, false], [true, true, false], [true; 3]] {
        sc.play(Feed(sum, inputs).each(0.8));
        let count = inputs.iter().filter(|on| **on).count();
        let result = Text(format!("{count} = {count:02b}₂")).font_size(48.0);
        let result = result.move_to(DOWN * 3.0).on(sc);
        sc.play(FadeIn(result).duration(0.5));
        sc.wait(1.0);
        sc.play(FadeOut(result).duration(0.4));
    }
}

/// Two gates that hold each other: they stay as they were told, once nobody tells them any more.
#[scene]
fn memory(sc: &mut Scene) {
    let latch = Logic()
        .input((-4.0, 1.5)) // 0
        .input((-4.0, -1.5)) // 1
        .gate(Gate::Nor, (0.0, 1.25), [0, 3]) // 2
        .gate(Gate::Nor, (0.0, -1.25), [2, 1]) // 3
        .output((3.5, 1.25), 2) // 4
        .start([true, false]) // it was told to forget
        .start([false, false])
        .on(sc);
    sc.play(Create(latch).duration(2.0));
    let names = [(0, "clear", LEFT), (1, "set", LEFT), (4, "memory", RIGHT)];
    let names = names.map(|(i, name, side)| {
        let name = Text(name).font_size(34.0);
        name.next_to(latch.node_at(i), side, 0.25).on(sc)
    });
    sc.play(names.map(FadeIn));
    for inputs in [[false, true], [false; 2], [true, false], [false; 2]] {
        sc.play(Feed(latch, inputs).each(0.8));
        sc.wait(0.8);
    }
}

fn main() {
    fernim::run();
}
