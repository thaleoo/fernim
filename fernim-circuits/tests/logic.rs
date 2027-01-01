//! Gates that are joined: what they give, and how a change goes through them.

use fernim_circuits::*;
use fernim_core::prelude::*;

/// Two bits and what was carried, to their sum and what is carried.
fn adder() -> Logic {
    Logic()
        .input((-5.0, 1.75)) // 0
        .input((-5.0, 1.25)) // 1
        .input((-5.0, 0.0)) // 2
        .gate(Gate::Xor, (-2.0, 1.5), [0, 1]) // 3
        .gate(Gate::Xor, (1.0, 1.25), [3, 2]) // 4
        .gate(Gate::And, (1.0, -0.25), [3, 2]) // 5
        .gate(Gate::And, (1.0, -1.75), [0, 1]) // 6
        .gate(Gate::Or, (3.5, -1.0), [5, 6]) // 7
        .output((5.5, 1.25), 4)
        .output((5.5, -1.0), 7)
}

/// It remembers: the first input sets it, and the second one clears it.
fn latch() -> Logic {
    Logic()
        .input((-3.0, 1.25)) // clear
        .input((-3.0, -1.25)) // set
        .gate(Gate::Nor, (0.0, 1.0), [0, 3]) // 2
        .gate(Gate::Nor, (0.0, -1.0), [2, 1]) // 3
        .output((3.0, 1.0), 2)
        .output((3.0, -1.0), 3)
}

#[test]
fn a_sum() {
    let table = adder().table();
    assert_eq!(table.len(), 8);
    for (k, row) in table.iter().enumerate() {
        let count = k.count_ones();
        assert_eq!(row, &[count % 2 == 1, count > 1], "{k:03b}");
    }
    assert_eq!(adder().of([true, true, false]), [false, true]);
    assert_eq!(adder().start([true, false, false]).outputs(), [true, false]);
}

#[test]
fn a_change_takes_its_time() {
    let mut sc = Scene::new(SceneConfig::default());
    let sum = sc.add(adder());
    sc.play(Feed(sum, [true, true, false]));
    // the inputs, the first gates, and those of the end
    assert!((sc.time() - 3.0 * 0.6).abs() < 1e-5, "{}", sc.time());
    assert_eq!(sc.get(sum).outputs(), [false, true]);
    // nothing changes
    let before = sc.time();
    sc.play(Feed(sum, [true, true, false]).each(0.25));
    assert!((sc.time() - before - 0.25).abs() < 1e-5);
    sc.play(Feed(sum, [false, false, true]).duration(2.0));
    assert!((sc.time() - before - 2.25).abs() < 1e-5);
    assert_eq!(sc.get(sum).outputs(), [true, false]);
    // the same as if it had always been so
    let other = adder().start([false, false, true]);
    for i in 0..other.len() {
        assert_eq!(sc.get(sum).is_on(i), other.is_on(i), "{i}");
    }
    let tl = sc.finish();
    // at first only the inputs are on
    let early = tl.eval_item(sum, 0.5).unwrap();
    assert_eq!(early.outputs(), [false, false]);
    // and the carry is not on until the end
    assert!(!tl.eval_item(sum, 1.7).unwrap().is_on(7));
    let whole = tl.eval_item(sum, 1.8).unwrap();
    assert!(whole.is_on(7) && whole.outputs()[1]);
}

/// What is drawn at the end is the same as a new one.
#[test]
fn it_ends_as_a_new_one() {
    let mut sc = Scene::new(SceneConfig::default());
    let sum = sc.add(adder());
    for inputs in [[true, true, true], [false, true, false]] {
        sc.play(Feed(sum, inputs));
        let new = adder().start(inputs);
        assert_eq!(
            format!("{:?}", sc.get(sum).root().children),
            format!("{:?}", new.root().children)
        );
    }
}

#[test]
fn it_remembers() {
    let mut sc = Scene::new(SceneConfig::default());
    let latch = sc.add(latch());
    let mut state = Vec::new();
    for inputs in [
        [false, false],
        [false, true],
        [false, false],
        [true, false],
        [false, false],
    ] {
        sc.play(Feed(latch, inputs));
        state.push(sc.get(latch).outputs());
    }
    assert_eq!(state[1], [true, false]);
    assert_eq!(state[2], state[1]);
    assert_eq!(state[3], [false, true]);
    assert_eq!(state[4], state[3]);
    // both at once, and then none: one of them wins, and they are not the same
    sc.play(Feed(latch, [true, true]));
    assert_eq!(sc.get(latch).outputs(), [false, false]);
    sc.play(Feed(latch, [false, false]));
    let end = sc.get(latch).outputs();
    assert_ne!(end[0], end[1]);
}

/// A gate that denies itself is never at rest, and it ends all the same.
#[test]
fn one_that_never_ends() {
    let mut sc = Scene::new(SceneConfig::default());
    let ring = Logic()
        .input((-3.0, 0.0))
        .gate(Gate::Nand, (0.0, 0.0), [0, 1])
        .output((2.0, 0.0), 1);
    let ring = sc.add(ring);
    sc.play(Feed(ring, [true]));
    assert!(sc.time() > 1.0 && sc.time() < 6.0, "{}", sc.time());
}

/// The wires go from what gives to what takes, straight up, down and to the sides, and those of two
/// signals never go along the same line.
#[test]
fn wires() {
    for logic in [adder(), latch()] {
        let nets = &logic.root().children[0].children;
        let mut pieces: Vec<(usize, Vec3, Vec3)> = Vec::new();
        for (i, net) in nets.iter().enumerate() {
            let Some(lines) = net.children[1].children.first() else {
                continue;
            };
            for curve in lines.points.windows(2) {
                if curve[0].distance(curve[1]) > 1e-3 && curve[0].distance(curve[1]) < 9.0 {
                    pieces.push((i, curve[0], curve[1]));
                }
            }
        }
        assert!(pieces.len() > 20);
        let is_up = |a: Vec3, b: Vec3| (a.x - b.x).abs() < 1e-3;
        for (i, a, b) in &pieces {
            for (j, c, d) in &pieces {
                if i == j || !is_up(*a, *b) || !is_up(*c, *d) || (a.x - c.x).abs() > 0.02 {
                    continue;
                }
                let (low, high) = (
                    a.y.min(b.y).max(c.y.min(d.y)),
                    a.y.max(b.y).min(c.y.max(d.y)),
                );
                assert!(high - low < 1e-3, "{i} and {j} at {}", a.x);
            }
        }
    }
}

/// No wire goes over a gate that has nothing to do with it.
#[test]
fn wires_go_around() {
    // the inputs of the first gates also go to one that is behind them
    let logic = Logic()
        .input((-5.0, 2.25))
        .input((-5.0, 1.75))
        .input((-5.0, 0.5))
        .gate(Gate::Xor, (-2.0, 2.0), [0, 1])
        .gate(Gate::Xor, (1.5, 1.75), [3, 2])
        .gate(Gate::And, (1.5, 0.0), [3, 2])
        .gate(Gate::And, (1.5, -1.75), [0, 1])
        .gate(Gate::Or, (4.0, -0.9), [5, 6]);
    let gate = Vec3::new(-2.0, 2.0, 0.0);
    let nets = &logic.root().children[0].children;
    for net in &nets[..2] {
        let points = &net.children[1].children[0].points;
        for pair in points.windows(2).filter(|p| p[0].distance(p[1]) < 9.0) {
            for i in 0..=20 {
                let p = pair[0].lerp(pair[1], i as f32 / 20.0);
                let is_over = p.x > gate.x - 0.2 && (p - gate).length() < 0.6;
                assert!(!is_over, "{p}");
            }
        }
    }
    assert_eq!(logic.of([true, true, true]), [false; 0]);
}

#[test]
fn moved_and_empty() {
    let mut sc = Scene::new(SceneConfig::default());
    let sum = sc.add(adder());
    sc.play(sum.anim().scale(0.5).shift(UP));
    sc.play(Feed(sum, [true, false, false]));
    let wire = sc.get(sum).root().children[0].children[0].center();
    let other = adder().root().children[0].children[0].center();
    let middle = adder().root().center();
    let want = middle + (other - middle) * 0.5 + UP;
    assert!(wire.distance(want) < 1e-3, "{wire} {want}");
    sc.play(sum.node_at(3).anim().color(RED));
    sc.play(sum.wire_from(0).anim().color(RED));
    let none = sc.add(Logic());
    sc.play(Feed(none, []));
    assert!(Logic().is_empty() && Logic().table() == [Vec::<bool>::new()]);
}

#[test]
#[should_panic(expected = "these gates have 3 inputs, not 2")]
fn as_many_as_inputs() {
    let _ = adder().of([true, false]);
}
