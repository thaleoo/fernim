//! The currents and voltages of a circuit, at rest and as they change.

use crate::circuit::{Kind, Part};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The resistance of a wire and that inside of a battery, in ohms: so little that it is not seen,
/// and enough for the current to know how to divide between two wires.
const WIRE: f64 = 1e-6;

/// The currents and voltages of a [`Circuit`](struct@crate::Circuit) in an instant. Its parts are
/// numbered from 0 on, in the order in which they were added.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub(crate) currents: Vec<f64>,
    pub(crate) voltages: Vec<f64>,
    /// The current into the base of each transistor, and the voltage from there to its emitter.
    pub(crate) bases: Vec<[f64; 2]>,
    /// In seconds, for the sources that alternate.
    pub(crate) time: f64,
}

impl Solved {
    /// The current through a part, in amperes, from its first point to the second one. That of a
    /// transistor is the one of its collector, which is negative in a `pnp`.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn current(&self, part: usize) -> f64 {
        self.currents[part]
    }

    /// How much the voltage falls in a part, in volts, from its first point to the second one. That of
    /// a battery is negative, as it rises.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn voltage(&self, part: usize) -> f64 {
        self.voltages[part]
    }

    /// The current into the base of a transistor, in amperes. It is 0 in any other part.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn base_current(&self, part: usize) -> f64 {
        self.bases[part][0]
    }

    /// The power that a part takes, in watts. That of a battery is negative, as it gives it.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn power(&self, part: usize) -> f64 {
        let [current, voltage] = self.bases[part];
        self.currents[part] * self.voltages[part] + current * voltage
    }
}

/// How the currents and voltages of a [`Circuit`](struct@crate::Circuit) change: see
/// [`Circuit::run`](crate::Circuit::run).
#[derive(Clone, Debug)]
pub struct History {
    /// In seconds.
    pub(crate) step: f64,
    pub(crate) all: Arc<Vec<Solved>>,
}

impl History {
    /// The two instants around `t`, and how far it is from the first one, from 0 to 1.
    fn around(&self, t: f64) -> (usize, usize, f64) {
        let last = self.all.len() - 1;
        let at = (t / self.step).clamp(0.0, last as f64);
        let i = at as usize;
        (i, (i + 1).min(last), at - i as f64)
    }

    /// Everything at `t` seconds.
    pub fn at(&self, t: f64) -> Solved {
        let (i, j, part) = self.around(t);
        let (a, b) = (&self.all[i], &self.all[j]);
        let mix = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a + (b - a) * part).collect();
        let bases = a.bases.iter().zip(&b.bases);
        Solved {
            currents: mix(&a.currents, &b.currents),
            voltages: mix(&a.voltages, &b.voltages),
            bases: bases
                .map(|(a, b)| [0, 1].map(|k| a[k] + (b[k] - a[k]) * part))
                .collect(),
            time: a.time + (b.time - a.time) * part,
        }
    }

    /// The current through a part over time, for `axes.plot`.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn current(
        &self,
        part: usize,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        self.curve(part, |solved, part| solved.currents[part])
    }

    /// The voltage in a part over time, for `axes.plot`.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn voltage(
        &self,
        part: usize,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        self.curve(part, |solved, part| solved.voltages[part])
    }

    /// The current into the base of a transistor over time, for `axes.plot`.
    ///
    /// # Panics
    ///
    /// If there is no such part.
    #[track_caller]
    pub fn base_current(
        &self,
        part: usize,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        self.curve(part, |solved, part| solved.bases[part][0])
    }

    #[track_caller]
    fn curve(
        &self,
        part: usize,
        of: fn(&Solved, usize) -> f64,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let count = self.all[0].currents.len();
        assert!(
            part < count,
            "fernim: there is no part {part} in a circuit with {count} of them"
        );
        let history = self.clone();
        move |t| {
            let (i, j, along) = history.around(t.into());
            let [a, b] = [i, j].map(|k| of(&history.all[k], part));
            (a + (b - a) * along) as f32
        }
    }
}

/// How capacitors and inductors are taken.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Method {
    /// They have done all that they had to: there is no current in a capacitor and no voltage in an
    /// inductor.
    Rest,
    /// What they are at the end of a step of these seconds, with how they change at its end.
    End(f64),
    /// With the mean of how they change at both ends, which is more precise.
    Mean(f64),
}

/// A part between its nodes.
struct Between {
    kind: Kind,
    a: usize,
    b: usize,
    /// That of the base of a transistor.
    base: usize,
}

/// The equations of a circuit, ready to be solved for what its capacitors and inductors had.
pub(crate) struct Equations {
    parts: Vec<Between>,
    method: Method,
    /// The number of the unknown current of each part that has one.
    branches: Vec<Option<usize>>,
    /// Without the parts whose current is not in proportion to the voltage.
    matrix: Vec<Vec<f64>>,
    /// `None` if there are some of those.
    inverse: Option<Vec<Vec<f64>>>,
    /// The voltages of the junctions of each part in the last solution, from where the next one is
    /// looked for.
    junctions: Vec<[f64; 2]>,
}

impl Equations {
    pub(crate) fn new(parts: &[Part], method: Method) -> Self {
        // two ends in the same place are joined
        let mut places: Vec<[f32; 2]> = Vec::new();
        let mut node = |p: [f32; 2]| {
            let near = |q: &[f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3;
            places.iter().position(near).unwrap_or_else(|| {
                places.push(p);
                places.len() - 1
            })
        };
        let parts: Vec<_> = parts
            .iter()
            .map(|p| Between {
                kind: p.kind,
                a: node(p.from),
                b: node(p.to),
                base: node(p.base.unwrap_or(p.from)),
            })
            .collect();
        let nodes = places.len();
        let mut size = nodes;
        let branches: Vec<Option<usize>> = parts
            .iter()
            .map(|part| {
                let has = match part.kind {
                    Kind::Wire
                    | Kind::Battery(_)
                    | Kind::Alternating { .. }
                    | Kind::Inductor(_) => true,
                    Kind::Switch(is_closed) => is_closed,
                    _ => false,
                };
                has.then(|| {
                    size += 1;
                    size - 1
                })
            })
            .collect();
        let mut matrix = vec![vec![0.0; size]; size];
        // a point of each piece that hangs together is the reference. No current goes there, as all
        // that goes into a piece comes out of it
        let mut pieces: Vec<usize> = (0..nodes).collect();
        for (part, branch) in parts.iter().zip(&branches) {
            let is_curved = part.kind.is_curved();
            if branch.is_some() || is_curved || part.kind.conductance(method) > 0.0 {
                for other in [part.b, part.base] {
                    let (a, b) = (pieces[part.a], pieces[other]);
                    pieces.iter_mut().filter(|p| **p == b).for_each(|p| *p = a);
                }
            }
        }
        for piece in pieces {
            matrix[piece][piece] = 1.0;
        }
        for (part, branch) in parts.iter().zip(&branches) {
            let (kind, a, b) = (part.kind, part.a, part.b);
            if let Some(k) = *branch {
                // the current goes out of a and into b
                matrix[a][k] += 1.0;
                matrix[b][k] -= 1.0;
                matrix[k][a] += 1.0;
                matrix[k][b] -= 1.0;
                matrix[k][k] -= WIRE + kind.storage(method);
            } else {
                join(&mut matrix, a, b, kind.conductance(method));
            }
        }
        let is_straight = !parts.iter().any(|p| p.kind.is_curved());
        Self {
            junctions: vec![[0.0; 2]; parts.len()],
            parts,
            method,
            branches,
            inverse: is_straight.then(|| inverse(matrix.clone())),
            matrix,
        }
    }

    /// Solves them after `before`, which only counts for capacitors and inductors, at `time`.
    pub(crate) fn solve(&mut self, before: &Solved, time: f64) -> Solved {
        let mut known = vec![0.0; self.matrix.len()];
        for (i, part) in self.parts.iter().enumerate() {
            let (v, current) = (before.voltages[i], before.currents[i]);
            match (part.kind, self.branches[i]) {
                (Kind::Battery(volts), Some(k)) => known[k] = -volts,
                (Kind::Alternating { volts, hertz }, Some(k)) if self.method != Method::Rest => {
                    known[k] = -volts * (TAU * (hertz * time).fract()).sin();
                }
                (Kind::Inductor(_), Some(k)) => {
                    known[k] = -part.kind.storage(self.method) * current - self.of_before(v);
                }
                (Kind::Capacitor(_), _) => {
                    let had = part.kind.conductance(self.method) * v + self.of_before(current);
                    known[part.a] += had;
                    known[part.b] -= had;
                }
                _ => {}
            }
        }
        let found = match &self.inverse {
            Some(inverse) => {
                let row = |row: &Vec<f64>| row.iter().zip(&known).map(|(a, b)| a * b).sum();
                inverse.iter().map(row).collect()
            }
            None => self.search(&known),
        };
        let mut out = Solved {
            currents: Vec::with_capacity(self.parts.len()),
            voltages: Vec::with_capacity(self.parts.len()),
            bases: vec![[0.0; 2]; self.parts.len()],
            time,
        };
        for (i, part) in self.parts.iter().enumerate() {
            let v = found[part.a] - found[part.b];
            let g = part.kind.conductance(self.method);
            out.currents.push(match (part.kind, self.branches[i]) {
                (_, Some(k)) => found[k],
                (Kind::Capacitor(_), None) => {
                    g * (v - before.voltages[i]) - self.of_before(before.currents[i])
                }
                (kind, None) if kind.is_curved() => {
                    let bent = Bent::new(kind, part.junctions(&found));
                    if matches!(kind, Kind::Transistor { .. }) {
                        out.bases[i] = [bent.base, found[part.base] - found[part.b]];
                    }
                    bent.through
                }
                _ => g * v,
            });
            out.voltages.push(v);
        }
        out
    }

    /// The solution with diodes and transistors, by the method of Newton: each one is taken as the
    /// line that touches its curve, until it does not move.
    fn search(&mut self, known: &[f64]) -> Vec<f64> {
        let mut found = vec![0.0; known.len()];
        for _ in 0..300 {
            let (mut matrix, mut known) = (self.matrix.clone(), known.to_vec());
            for (part, at) in self.parts.iter().zip(&self.junctions) {
                if part.kind.is_curved() {
                    Bent::new(part.kind, *at).add_to(&mut matrix, &mut known, part, *at);
                }
            }
            found = solution(matrix, known);
            let mut is_there = true;
            for (part, at) in self.parts.iter().zip(&mut self.junctions) {
                let Some(curve) = part.kind.curve() else {
                    continue;
                };
                let next = part.junctions(&found);
                for (at, next) in at.iter_mut().zip(next) {
                    let limited = curve.limited(next, *at);
                    is_there &= (limited - *at).abs() < 1e-9 + 1e-9 * at.abs() && limited == next;
                    *at = limited;
                }
            }
            if is_there {
                break;
            }
        }
        found
    }

    /// The part of what there was that the mean of both ends has.
    fn of_before(&self, x: f64) -> f64 {
        if matches!(self.method, Method::Mean(_)) {
            x
        } else {
            0.0
        }
    }
}

/// Adds a conductance between two nodes.
fn join(matrix: &mut [Vec<f64>], a: usize, b: usize, g: f64) {
    matrix[a][a] += g;
    matrix[b][b] += g;
    matrix[a][b] -= g;
    matrix[b][a] -= g;
}

/// What a junction lets through: next to nothing one way, and from some voltage on, all the other way.
#[derive(Clone, Copy)]
struct Curve {
    /// The current that goes the wrong way, in amperes.
    least: f64,
    /// The volts for it to be 2.7 times as much.
    volts: f64,
}

/// 0.7 V for some milliamperes.
const SILICON: Curve = Curve {
    least: 1e-14,
    volts: 0.02585,
};
/// 2 V for some milliamperes.
const LIGHT: Curve = Curve {
    least: 1.6e-19,
    volts: 0.0517,
};
/// What gets through a closed junction, in siemens: so little that it is not seen.
const LEAK: f64 = 1e-10;

/// How much less current a transistor gives for that of its base when it is the other way round.
const BACKWARDS: f64 = 1.0;

impl Curve {
    /// The current at some volts, and how much it grows for each volt more.
    fn at(self, volts: f64) -> (f64, f64) {
        let e = (volts / self.volts).min(200.0).exp();
        let grows = self.least * e / self.volts + LEAK;
        (self.least * (e - 1.0) + LEAK * volts, grows)
    }

    /// `next`, but not so far from `last` that the current is out of all measure.
    fn limited(self, next: f64, last: f64) -> f64 {
        let knee = self.volts * (self.volts / (2.0_f64.sqrt() * self.least)).ln();
        if next <= knee || (next - last).abs() <= 2.0 * self.volts {
            return next;
        }
        if last <= 0.0 {
            return self.volts * (next / self.volts).ln();
        }
        let times = 1.0 + (next - last) / self.volts;
        if times > 0.0 {
            last + self.volts * times.ln()
        } else {
            knee
        }
    }
}

/// The currents of a diode or a transistor at some voltages of its junctions, and how they change
/// with each of them.
struct Bent {
    through: f64,
    base: f64,
    grows: [[f64; 2]; 2],
}

impl Bent {
    fn new(kind: Kind, at: [f64; 2]) -> Self {
        let curve = kind.curve().unwrap_or(SILICON);
        let (one, slope) = curve.at(at[0]);
        let Kind::Transistor { gain, is_pnp } = kind else {
            return Self {
                through: one,
                base: 0.0,
                grows: [[slope, 0.0], [0.0, 0.0]],
            };
        };
        // the model of Ebers and Moll
        let (other, back) = curve.at(at[1]);
        let sign = if is_pnp { -1.0 } else { 1.0 };
        let lost = 1.0 + 1.0 / BACKWARDS;
        Self {
            through: sign * (one - other * lost),
            base: sign * (one / gain + other / BACKWARDS),
            grows: [
                [sign * slope, -sign * back * lost],
                [sign * slope / gain, sign * back / BACKWARDS],
            ],
        }
    }

    /// Adds the line that touches the curve at `at`.
    fn add_to(self, matrix: &mut [Vec<f64>], known: &mut [f64], part: &Between, at: [f64; 2]) {
        let ends = part.ends();
        for (current, grows, from) in [
            (self.through, self.grows[0], part.a),
            (self.base, self.grows[1], part.base),
        ] {
            let mut rest = current;
            for ((slope, volts), (plus, minus)) in grows.into_iter().zip(at).zip(ends) {
                // the ends of a pnp are the other way round already
                for (node, sign) in [(plus, 1.0), (minus, -1.0)] {
                    matrix[from][node] += sign * slope;
                    matrix[part.b][node] -= sign * slope;
                }
                rest -= slope * volts;
            }
            known[from] -= rest;
            known[part.b] += rest;
        }
    }
}

impl Between {
    /// The nodes of each junction, from where the current comes in.
    fn ends(&self) -> [(usize, usize); 2] {
        match self.kind {
            Kind::Transistor { is_pnp: false, .. } => [(self.base, self.b), (self.base, self.a)],
            Kind::Transistor { is_pnp: true, .. } => [(self.b, self.base), (self.a, self.base)],
            _ => [(self.a, self.b), (self.a, self.a)],
        }
    }

    fn junctions(&self, found: &[f64]) -> [f64; 2] {
        self.ends().map(|(plus, minus)| found[plus] - found[minus])
    }
}

impl Kind {
    /// Whether its current is not in proportion to the voltage.
    fn is_curved(self) -> bool {
        self.curve().is_some()
    }

    fn curve(self) -> Option<Curve> {
        match self {
            Self::Diode | Self::Transistor { .. } => Some(SILICON),
            Self::Led(_) => Some(LIGHT),
            _ => None,
        }
    }

    /// The current for each volt in a part without a current of its own to find.
    fn conductance(self, method: Method) -> f64 {
        match self {
            Self::Resistor(ohms) | Self::Lamp(ohms) => 1.0 / ohms,
            Self::Capacitor(farads) => match method {
                Method::Rest => 0.0,
                Method::End(step) => farads / step,
                Method::Mean(step) => 2.0 * farads / step,
            },
            _ => 0.0,
        }
    }

    /// The volts for each ampere more in a step.
    fn storage(self, method: Method) -> f64 {
        match (self, method) {
            (Self::Inductor(henries), Method::End(step)) => henries / step,
            (Self::Inductor(henries), Method::Mean(step)) => 2.0 * henries / step,
            _ => 0.0,
        }
    }
}

/// With rows that change places, as some start with a 0.
fn inverse(mut matrix: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = matrix.len();
    for (i, row) in matrix.iter_mut().enumerate() {
        row.extend((0..n).map(|j| f64::from(u8::from(i == j))));
    }
    for i in 0..n {
        let largest = (i..n).max_by(|a, b| matrix[*a][i].abs().total_cmp(&matrix[*b][i].abs()));
        matrix.swap(i, largest.unwrap_or(i));
        let pivot = matrix[i][i];
        matrix[i].iter_mut().for_each(|x| *x /= pivot);
        let row = matrix[i].clone();
        for (j, other) in matrix.iter_mut().enumerate() {
            let times = other[i];
            if j != i && times != 0.0 {
                other
                    .iter_mut()
                    .zip(&row)
                    .for_each(|(x, r)| *x -= times * r);
            }
        }
    }
    matrix.into_iter().map(|row| row[n..].to_vec()).collect()
}

/// What gives `known`, with rows that change places.
fn solution(mut matrix: Vec<Vec<f64>>, mut known: Vec<f64>) -> Vec<f64> {
    let n = known.len();
    for i in 0..n {
        let largest = (i..n).max_by(|a, b| matrix[*a][i].abs().total_cmp(&matrix[*b][i].abs()));
        let largest = largest.unwrap_or(i);
        matrix.swap(i, largest);
        known.swap(i, largest);
        let (above, below) = matrix.split_at_mut(i + 1);
        let row = &above[i];
        for (j, other) in below.iter_mut().enumerate() {
            let times = other[i] / row[i];
            if times != 0.0 {
                let rest = other[i..].iter_mut().zip(&row[i..]);
                rest.for_each(|(x, r)| *x -= times * r);
                known[i + 1 + j] -= times * known[i];
            }
        }
    }
    for i in (0..n).rev() {
        let rest: f64 = (i + 1..n).map(|j| matrix[i][j] * known[j]).sum();
        known[i] = (known[i] - rest) / matrix[i][i];
    }
    known
}

/// How many steps are needed to see each turn of the sources that alternate for some seconds.
pub(crate) fn steps(parts: &[Part], seconds: f64) -> usize {
    let hertz = parts.iter().map(|p| match p.kind {
        Kind::Alternating { hertz, .. } => hertz,
        _ => 0.0,
    });
    // there is no sense in more than these, for a graph
    (hertz.fold(0.0, f64::max) * seconds * 100.0).min(100_000.0) as usize
}

/// How a circuit goes on for some seconds after `start`, in this many steps.
pub(crate) fn run(parts: &[Part], start: &Solved, seconds: f64, count: usize) -> History {
    let step = seconds / count as f64;
    // some short steps first, as what was not joined before may jump
    const SHORT: usize = 8;
    let short = step / SHORT as f64;
    let mut first = Equations::new(parts, Method::End(short));
    let mut now = start.clone();
    let jump = Equations::new(parts, Method::End(step * 1e-6)).solve(&now, start.time);
    let mut all = Vec::with_capacity(count + 1);
    all.push(jump);
    for i in 1..=SHORT {
        now = first.solve(&now, start.time + short * i as f64);
    }
    all.push(now.clone());
    // the mean of both ends is more precise, but it rings when a diode closes
    let is_curved = parts.iter().any(|p| p.kind.is_curved());
    let mut rest = if is_curved {
        Equations::new(parts, Method::End(step))
    } else {
        Equations::new(parts, Method::Mean(step))
    };
    for i in 2..=count {
        now = rest.solve(&now, start.time + step * i as f64);
        all.push(now.clone());
    }
    History {
        step,
        all: Arc::new(all),
    }
}
