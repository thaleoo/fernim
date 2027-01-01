//! [`struct@Logic`] and [`struct@Feed`].

use crate::circuit::blank;
use crate::gate::Gate;
use crate::symbols::lines;
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, Kept, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{GRAY, WHITE, YELLOW};
use fernim_core::math::rate::{Rate, linear, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::Vec2;

/// The children of the root.
const WIRES: usize = 0;
const NODES: usize = 1;

/// How large the circle of an input or an output is.
const END: f32 = 0.16;
/// How far from a gate its wires turn, and how far they are from each other.
const TURN: f32 = 0.3;
const LANE: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Input,
    Gate(Gate),
    Output,
}

#[derive(Clone, Debug)]
struct Node {
    what: What,
    at: Vec2,
    /// What each of its inputs is joined to.
    from: Vec<usize>,
}

impl Node {
    /// Where the wire of its input `i` ends.
    fn pin(&self, i: usize) -> Vec2 {
        self.at
            + match self.what {
                What::Gate(gate) => {
                    let [deep, _] = gate.symbol(WHITE, 1.0).ends;
                    Vec2::new(deep, gate.inputs()[i].y)
                }
                _ => Vec2::new(-END, 0.0),
            }
    }

    /// Where its wires start.
    fn out(&self) -> Vec2 {
        let x = match self.what {
            What::Gate(gate) => gate.symbol(WHITE, 1.0).ends[1],
            _ => END,
        };
        self.at + Vec2::new(x, 0.0)
    }

    /// How far its symbol goes to a side, with its short wires.
    fn half(&self) -> f32 {
        if matches!(self.what, What::Gate(_)) {
            0.7
        } else {
            END
        }
    }
}

/// Logic gates that are joined, where what each one gives goes on to the next ones.
///
/// ```
/// use fernim_circuits::{Feed, Gate, Logic};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // the sum of two bits
/// let sum = Logic()
///     .input((-3.0, 1.25)) // 0
///     .input((-3.0, 0.75)) // 1
///     .gate(Gate::Xor, (1.0, 1.0), [0, 1]) // 2
///     .gate(Gate::And, (1.0, -1.0), [0, 1]) // 3
///     .output((3.0, 1.0), 2) // 4
///     .output((3.0, -1.0), 3) // 5
///     .on(&mut sc);
/// sc.play(Create(sum));
/// sc.play(Feed(sum, [true, true]));
/// assert_eq!(sc.get(sum).outputs(), [false, true]);
/// ```
///
/// Everything in it is numbered from 0 on, in the order in which it is added, and a gate is joined to
/// others by their numbers. They can be those of gates that are added later, so that a signal comes
/// back: that is how a circuit remembers.
///
/// The wires find their way: they leave to the right, and go up or down just before the gate where they
/// end, or before the first one that is in their way. [`turn`](Self::turn) is for one that still goes
/// over something else. A dot is where a wire goes on
/// to two places; without it, they only cross.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Logic {
    nodes: Vec<Node>,
    is_on: Vec<bool>,
    /// Where the wire from the first one to the second one turns.
    turns: Vec<(usize, usize, f32)>,
    colors: [Color; 2],
    color: Color,
    width: f32,
    /// Its marks are the origin, and one unit of it to the right and up.
    root: VItem,
}

impl Default for Logic {
    fn default() -> Self {
        Self::new()
    }
}

impl Logic {
    /// One without gates.
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            is_on: Vec::new(),
            turns: Vec::new(),
            colors: [GRAY, YELLOW],
            color: WHITE,
            width: 4.0,
            root: Kept::redrawn(&VItem::empty(), blank()),
        }
    }

    #[track_caller]
    fn node(mut self, what: What, at: (f32, f32), from: Vec<usize>) -> Self {
        let i = self.nodes.len();
        assert!(
            at.0.is_finite() && at.1.is_finite(),
            "fernim: {i} of these gates cannot be at {at:?}"
        );
        let at = at.into();
        self.nodes.push(Node { what, at, from });
        self.is_on.push(false);
        self.rest();
        self.redraw()
    }

    /// Something that is on or off from outside: [`start`](Self::start) and
    /// [`Feed`](struct@Feed) say it. It starts off.
    ///
    /// # Panics
    ///
    /// If the point is not finite.
    #[track_caller]
    pub fn input(self, at: (f32, f32)) -> Self {
        self.node(What::Input, at, Vec::new())
    }

    /// A gate with its middle at a point, and what its inputs are joined to, from above. A
    /// [`Not`](Gate::Not) only takes the first one, so both can be the same.
    ///
    /// # Panics
    ///
    /// If the point is not finite.
    #[track_caller]
    pub fn gate(self, gate: Gate, at: (f32, f32), from: [usize; 2]) -> Self {
        let count = if gate == Gate::Not { 1 } else { 2 };
        self.node(What::Gate(gate), at, from[..count].to_vec())
    }

    /// Something that shows whether another one is on.
    ///
    /// # Panics
    ///
    /// If the point is not finite.
    #[track_caller]
    pub fn output(self, at: (f32, f32), from: usize) -> Self {
        self.node(What::Output, at, vec![from])
    }

    /// Sets the `x` where the wire from `from` to `to` goes up or down.
    pub fn turn(mut self, from: usize, to: usize, x: f32) -> Self {
        self.turns.retain(|t| (t.0, t.1) != (from, to));
        self.turns.push((from, to, x));
        self.redraw()
    }

    /// Turns its inputs on or off, in the order in which they were added, before it is in a scene. All
    /// the others are at once as they have to be.
    ///
    /// # Panics
    ///
    /// If there are not as many as inputs.
    #[track_caller]
    pub fn start(mut self, inputs: impl IntoIterator<Item = bool>) -> Self {
        self.set_inputs(&inputs.into_iter().collect::<Vec<_>>());
        self.settle();
        self.redraw()
    }

    /// Sets the color of a wire that is off and of one that is on (default gray and yellow).
    pub fn signal(mut self, off: Color, on: Color) -> Self {
        self.colors = [off, on];
        self.redraw()
    }

    /// Sets the color of the gates, and how wide all lines are, in pixels at 1080p (default white and 4).
    pub fn ink(mut self, color: Color, width: f32) -> Self {
        (self.color, self.width) = (color, width);
        self.redraw()
    }

    /// How many inputs, gates and outputs there are.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Whether one of them is on, from 0 on.
    ///
    /// # Panics
    ///
    /// If there are not so many.
    #[track_caller]
    pub fn is_on(&self, i: usize) -> bool {
        self.is_on[i]
    }

    fn only(&self, what: What) -> impl Iterator<Item = usize> {
        let all = self.nodes.iter().enumerate();
        all.filter(move |(_, n)| n.what == what).map(|(i, _)| i)
    }

    /// Whether each output is on, in the order in which they were added.
    pub fn outputs(&self) -> Vec<bool> {
        self.only(What::Output).map(|i| self.is_on[i]).collect()
    }

    /// What its outputs are for some inputs, from how it is now.
    ///
    /// # Panics
    ///
    /// If there are not as many as inputs.
    #[track_caller]
    pub fn of(&self, inputs: impl IntoIterator<Item = bool>) -> Vec<bool> {
        let mut other = self.clone();
        other.set_inputs(&inputs.into_iter().collect::<Vec<_>>());
        other.settle();
        other.outputs()
    }

    /// The outputs for all inputs, as if they were counted: 000, 001, 010...
    ///
    /// # Panics
    ///
    /// If there are more than 16 inputs.
    #[track_caller]
    pub fn table(&self) -> Vec<Vec<bool>> {
        let count = self.only(What::Input).count();
        assert!(
            count <= 16,
            "fernim: a table for {count} inputs is too long"
        );
        let row = |k: usize| self.of((0..count).rev().map(|bit| k >> bit & 1 == 1));
        (0..1 << count).map(row).collect()
    }

    #[track_caller]
    fn set_inputs(&mut self, inputs: &[bool]) {
        let all: Vec<_> = self.only(What::Input).collect();
        assert!(
            all.len() == inputs.len(),
            "fernim: these gates have {} inputs, not {}",
            all.len(),
            inputs.len()
        );
        for (i, is_on) in all.into_iter().zip(inputs) {
            self.is_on[i] = *is_on;
        }
    }

    /// What one gives for what the others are.
    fn given(&self, i: usize, is_on: &[bool]) -> bool {
        let node = &self.nodes[i];
        let input = |k: usize| {
            let from = node.from.get(k).or(node.from.first());
            from.and_then(|from| is_on.get(*from)).copied()
        };
        let [a, b] = [0, 1].map(|k| input(k).unwrap_or(false));
        match node.what {
            What::Input => is_on[i],
            What::Gate(gate) => gate.of(a, b),
            What::Output => a,
        }
    }

    /// Changes one after another until nothing does. If it never ends, it stays as it is after a while.
    fn rest(&mut self) {
        for _ in 0..=self.nodes.len() {
            let mut has_changed = false;
            for i in 0..self.nodes.len() {
                let given = self.given(i, &self.is_on);
                has_changed |= given != self.is_on[i];
                self.is_on[i] = given;
            }
            if !has_changed {
                return;
            }
        }
    }

    /// Lets a change go through all of it. Each item is how all are after one more gate.
    fn settle(&mut self) -> Vec<Vec<bool>> {
        let mut all = vec![self.is_on.clone()];
        for _ in 0..2 * self.nodes.len() {
            let last = &all[all.len() - 1];
            let next: Vec<_> = (0..last.len())
                .map(|i| match self.nodes[i].what {
                    // it shows it at once
                    What::Output => last[i],
                    _ => self.given(i, last),
                })
                .collect();
            if next == *last {
                break;
            }
            all.push(next);
        }
        // two that are changed by each other at the same time never end: one of them is the first
        self.is_on.clone_from(&all[all.len() - 1]);
        let before = self.is_on.clone();
        self.rest();
        let is_same = |i: usize| self.is_on[i] == before[i] || self.nodes[i].what == What::Output;
        if !(0..before.len()).all(is_same) {
            all.push(self.is_on.clone());
        }
        // the outputs go with what they are joined to
        for is_on in &mut all {
            for (i, node) in self.nodes.iter().enumerate() {
                if node.what == What::Output {
                    is_on[i] = node.from.first().and_then(|k| is_on.get(*k)) == Some(&true);
                }
            }
        }
        all
    }

    /// The points of the wire into the input `pin` of `to`.
    fn way(&self, to: usize, pin: usize) -> Option<Vec<Vec2>> {
        let from = self.nodes[to].from[pin];
        let (a, b) = (self.nodes.get(from)?, &self.nodes[to]);
        let (start, end) = (a.out(), b.pin(pin));
        // the wires that go into the gates of a column, and those that come back, have lanes of their own
        let lane = |is_among: &dyn Fn(&Node, &Node, f32) -> bool| {
            let mut all: Vec<usize> = Vec::new();
            for node in &self.nodes {
                for (k, i) in node.from.iter().enumerate() {
                    if let Some(source) = self.nodes.get(*i)
                        && is_among(source, node, node.pin(k).y)
                    {
                        all.push(*i);
                    }
                }
            }
            all.sort_unstable();
            all.dedup();
            all.iter().position(|i| *i == from).unwrap_or(0) as f32
        };
        let turn = self.turns.iter().find(|t| (t.0, t.1) == (from, to));
        let left = b.at.x - b.half();
        let comes_back = |a: &Node, b: &Node| b.at.x - b.half() < a.at.x + a.half();
        if comes_back(a, b) {
            let k = lane(&|a, b, _| comes_back(a, b));
            let right = turn.map_or(a.at.x + a.half() + TURN + LANE * k, |t| t.2);
            let x = left - TURN;
            // close to where it ends, at the side from which it comes
            let y = end.y + if start.y < end.y { -0.45 } else { 0.45 };
            return Some(
                [
                    start,
                    Vec2::new(right, start.y),
                    Vec2::new(right, y),
                    Vec2::new(x, y),
                    Vec2::new(x, end.y),
                    end,
                ]
                .into(),
            );
        }
        if (start.y - end.y).abs() < 1e-4 {
            return Some(vec![start, end]);
        }
        let column = self.column(a, b, end.y);
        let k = lane(&|a, b, y| {
            !comes_back(a, b)
                && (a.out().y - y).abs() > 1e-4
                && (self.column(a, b, y) - column).abs() < 0.5
        });
        let x = turn.map_or(column - TURN - LANE * k, |t| t.2);
        Some(vec![start, Vec2::new(x, start.y), Vec2::new(x, end.y), end])
    }

    /// The left side of what the wire from `a` to `b`, which ends at `y`, turns before: `b`, or the first
    /// one over which it would go.
    fn column(&self, a: &Node, b: &Node, y: f32) -> f32 {
        let (start, left) = (a.out(), b.at.x - b.half());
        let is_free = |y: f32, from: f32, to: f32| {
            let mut others = self.nodes.iter().filter(|n| !same(n, a) && !same(n, b));
            others.all(|n| {
                let is_apart = (n.at.y - y).abs() > n.half().min(0.42) + 0.05;
                is_apart || n.at.x + n.half() < from || n.at.x - n.half() > to
            })
        };
        if is_free(start.y, start.x, left) {
            return left;
        }
        let ahead = self.nodes.iter().map(|n| n.at.x - n.half());
        let mut ahead: Vec<f32> = ahead.filter(|x| *x > start.x && *x < left).collect();
        ahead.sort_by(|a, b| b.total_cmp(a));
        // the last place from which nothing is in the way
        let good = |x: &f32| is_free(start.y, start.x, x - 0.01) && is_free(y, x - 0.01, left);
        ahead.into_iter().find(good).unwrap_or(left)
    }

    /// All the wires that start in one, and where they part.
    fn net(&self, from: usize) -> (Vec<Vec<Vec2>>, Vec<Vec2>) {
        let mut paths = Vec::new();
        for (to, node) in self.nodes.iter().enumerate() {
            let pins = (0..node.from.len()).filter(|k| node.from[*k] == from);
            paths.extend(pins.filter_map(|pin| self.way(to, pin)));
        }
        let mut joints: Vec<Vec2> = Vec::new();
        for p in paths.iter().flatten() {
            let mut sides = [false; 4];
            for pair in paths.iter().flat_map(|path| path.windows(2)) {
                let (a, b) = (pair[0], pair[1]);
                let long = a.distance(b);
                if long < 1e-4 || (a.distance(*p) + b.distance(*p) - long).abs() > 1e-4 {
                    continue;
                }
                for to in [a - *p, b - *p] {
                    if to.length() > 1e-3 {
                        let side = usize::from(to.x.abs() < to.y.abs()) * 2;
                        sides[side + usize::from(to.x + to.y > 0.0)] = true;
                    }
                }
            }
            let is_new = joints.iter().all(|q| q.distance(*p) > 1e-3);
            if is_new && sides.iter().filter(|s| **s).count() > 2 {
                joints.push(*p);
            }
        }
        (paths, joints)
    }

    /// The wires of one, on or off. `along`, from 0 to 1, is how far it has got from the other state.
    fn draw_net(&self, from: usize, is_on: bool, along: f32) -> VItem {
        let (paths, joints) = self.net(from);
        let long = |path: &Vec<Vec2>| path.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        let longest = paths.iter().map(long).fold(0.0, f32::max);
        let reach = longest * along;
        let mut parts = Vec::new();
        for (is_on, is_new) in [(!is_on, false), (is_on, true)] {
            if (is_new && along <= 0.0) || (!is_new && along >= 1.0) {
                parts.push(VItem::empty());
                continue;
            }
            let color = self.colors[usize::from(is_on)];
            let some: Vec<_> = paths
                .iter()
                .map(|p| if is_new { up_to(p, reach) } else { p.clone() })
                .collect();
            let mut wires = VItem::group(vec![lines_or_none(&some, color, self.width)]);
            for joint in &joints {
                let far = paths.iter().filter_map(|p| distance_along(p, *joint));
                if is_new && far.fold(f32::MAX, f32::min) > reach {
                    continue;
                }
                let dot = Circle::new(0.075).fill(color, 1.0).stroke(color, 0.0);
                let mut dot = dot.build();
                dot.shift(joint.extend(0.0));
                wires.children.push(dot);
            }
            parts.push(wires);
        }
        let mut net = VItem::group(parts);
        self.put(&mut net);
        net
    }

    /// From the points of the circuit to those of the scene.
    fn put(&self, v: &mut VItem) {
        if let Some(&[origin, right, up]) = self.root.marks.first_chunk() {
            let (right, up) = (right - origin, up - origin);
            v.map_points(&|p| origin + right * p.x + up * p.y);
        }
        v.z_index(self.root.z_index);
    }

    fn draw_node(&self, i: usize) -> VItem {
        let node = &self.nodes[i];
        let mut v = if let What::Gate(gate) = node.what {
            let symbol = gate.symbol(self.color, self.width);
            let mut parts = vec![symbol.body, symbol.behind];
            parts.extend(symbol.ring);
            VItem::group(parts)
        } else {
            let [_, on] = self.colors;
            let end = Circle::new(END).stroke(self.color, self.width);
            VItem::group(vec![
                end.fill(on, f32::from(u8::from(self.is_on[i]))).build(),
            ])
        };
        v.shift(node.at.extend(0.0));
        self.put(&mut v);
        v
    }

    /// Draws all of it again. What was done to the item is done to the new drawing.
    fn redraw(mut self) -> Self {
        let old = std::mem::replace(&mut self.root, blank());
        let all = 0..self.nodes.len();
        let nets = all.clone().map(|i| self.draw_net(i, self.is_on[i], 1.0));
        let nets = VItem::group(nets.collect());
        let nodes = VItem::group(all.map(|i| self.draw_node(i)).collect());
        let mut root = blank();
        root.children[WIRES] = nets;
        root.children[NODES] = nodes;
        self.root = Kept::redrawn(&old, root);
        self
    }

    /// Between two states, `a` from 0 to 1.
    fn show(&mut self, from: &[bool], to: &[bool], a: f32) {
        self.is_on = if a < 1.0 { from.to_vec() } else { to.to_vec() };
        let changed = (0..to.len()).filter(|i| from[*i] != to[*i]);
        let changed: Vec<usize> = changed.collect();
        let nets = changed.iter().map(|i| self.draw_net(*i, to[*i], a));
        let nets = nets.collect::<Vec<_>>();
        let [wires, nodes, ..] = &mut self.root.children[..] else {
            return; // it has turned into something else
        };
        for (i, net) in changed.into_iter().zip(nets) {
            let is_output = self.nodes[i].what == What::Output;
            if let Some(old) = wires.children.get_mut(i) {
                *old = net;
            }
            // what comes to an output is seen when it gets there, and an input changes first
            let seen = if is_output { a * 5.0 - 4.0 } else { a * 5.0 }.clamp(0.0, 1.0);
            let seen = if to[i] { seen } else { 1.0 - seen };
            if !matches!(self.nodes[i].what, What::Gate(_))
                && let Some(end) = nodes.children.get_mut(i)
                && let Some(end) = end.children.first_mut()
            {
                end.fill_opacity(seen);
            }
        }
    }
}

fn same(a: &Node, b: &Node) -> bool {
    std::ptr::eq(a, b)
}

/// The first part of a path, of some length.
fn up_to(path: &[Vec2], mut far: f32) -> Vec<Vec2> {
    let mut out = vec![path[0]];
    for pair in path.windows(2) {
        let long = pair[0].distance(pair[1]);
        if far < long {
            out.push(pair[0].lerp(pair[1], far / long));
            break;
        }
        out.push(pair[1]);
        far -= long;
    }
    out
}

/// How far from the start of a path a point of it is.
fn distance_along(path: &[Vec2], p: Vec2) -> Option<f32> {
    let mut before = 0.0;
    for pair in path.windows(2) {
        let long = pair[0].distance(pair[1]);
        let to = pair[0].distance(p);
        if (to + pair[1].distance(p) - long).abs() < 1e-4 {
            return Some(before + to);
        }
        before += long;
    }
    None
}

fn lines_or_none(paths: &[Vec<Vec2>], color: Color, width: f32) -> VItem {
    if paths.is_empty() {
        VItem::empty()
    } else {
        lines(paths, color, width)
    }
}

/// The parts of a [`Logic`](struct@Logic) in a scene.
pub trait LogicHandleExt {
    /// The drawing of an input, a gate or an output, from 0 on, in the order in which they were added.
    fn node_at(self, i: usize) -> Target<VItem>;
    /// The wires that start in one of them.
    fn wire_from(self, i: usize) -> Target<VItem>;
}

impl LogicHandleExt for Handle<Logic> {
    fn node_at(self, i: usize) -> Target<VItem> {
        self.part(&[NODES, i])
    }

    fn wire_from(self, i: usize) -> Target<VItem> {
        self.part(&[WIRES, i])
    }
}

/// Turns the inputs of a [`Logic`](struct@Logic) on or off, and lets the change go through its gates, one
/// after another (0.6 s for each).
///
/// All gates take the same time, so a signal can get to one before another one does, and be right only
/// at the end, as in a real circuit. If two gates never agree, it ends after a while, with the first
/// one of them as it wants.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Feed {
    target: Target<Logic>,
    inputs: Vec<bool>,
    each: f32,
    duration: Option<f32>,
    /// How many steps there are, once it is known.
    steps: usize,
}

impl Feed {
    /// Turns each input of `logic` on or off, in the order in which they were added.
    pub fn new(
        logic: impl IntoTarget<Item = Logic>,
        inputs: impl IntoIterator<Item = bool>,
    ) -> Self {
        Self {
            target: logic.into_target(),
            inputs: inputs.into_iter().collect(),
            each: 0.6,
            duration: None,
            steps: 1,
        }
    }

    /// Sets how long the signal takes from a gate to the next one, in seconds (default `0.6`).
    pub fn each(mut self, seconds: f32) -> Self {
        self.each = seconds;
        self
    }

    /// Sets how long all of it takes, in seconds, whatever the number of gates is.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = Some(seconds);
        self
    }

    #[track_caller]
    fn states(&self, logic: &Logic) -> Vec<Vec<bool>> {
        let mut logic = logic.clone();
        let mut all = vec![logic.is_on.clone()];
        logic.set_inputs(&self.inputs);
        all.extend(logic.settle());
        all.dedup();
        all
    }
}

impl Animation for Feed {
    fn duration(&self) -> f32 {
        self.duration.unwrap_or(self.each * self.steps as f32)
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let h = scene.resolve(&self.target);
        self.steps = (self.states(scene.get(h)).len() - 1).max(1);
        self.target = h.into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let states = self.states(&start);
        let steps = states.len() - 1;
        if steps == 0 {
            return;
        }
        rec.animate(h, 0.0, self.duration(), Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let at = a.clamp(0.0, 1.0) * steps as f32;
            let i = (at as usize).min(steps - 1);
            // the steps before this one are done
            for k in 0..i {
                out.show(&states[k], &states[k + 1], 1.0);
            }
            out.show(&states[i], &states[i + 1], smooth(at - i as f32));
            out
        });
    }
}

/// [`Logic::new`] without `::new`: one without gates.
#[allow(non_snake_case)]
pub fn Logic() -> Logic {
    Logic::new()
}

/// [`Feed::new`] without `::new`: turns each input of `logic` on or off.
#[allow(non_snake_case)]
pub fn Feed(logic: impl IntoTarget<Item = Logic>, inputs: impl IntoIterator<Item = bool>) -> Feed {
    Feed::new(logic, inputs)
}
