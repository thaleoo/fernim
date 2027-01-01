//! [`struct@Flow`] and [`struct@Toggle`].

use crate::circuit::{CHARGES, Circuit, Kind, PARTS};
use crate::solve::{run, steps};
use crate::symbols::{GLASS, LEVER, OPEN, along_transistor, hinge};
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, VItem};
use fernim_core::math::rate::{Rate, linear, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use glam::Vec2;

/// How far apart the charges are, in units of the circuit.
const APART: f32 = 0.5;

/// Lets the charges of a [`Circuit`](struct@Circuit) move as the currents say, and the lamps shine
/// (5 s).
///
/// Capacitors are charged and inductors get their current meanwhile, from what they had at the end of
/// the one before. With [`times`](Self::times) more or less of that happens in each second.
///
/// The charges go from the positive end of a battery to the negative one, as currents are drawn. The
/// largest current moves them 1.5 units in a second, unless [`speed`](Self::speed) says how much an
/// ampere is.
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Flow {
    target: Target<Circuit>,
    duration: f32,
    times: f64,
    speed: Option<f64>,
    is_kept: bool,
}

impl Flow {
    /// Lets the charges of `circuit` move.
    pub fn new(circuit: impl IntoTarget<Item = Circuit>) -> Self {
        Self {
            target: circuit.into_target(),
            duration: 5.0,
            times: 1.0,
            speed: None,
            is_kept: false,
        }
    }

    /// Sets how long it lasts, in seconds (default `5.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets how many seconds of the circuit there are in one of the scene (default `1.0`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn times(mut self, times: f64) -> Self {
        assert!(
            times.is_finite() && times > 0.0,
            "fernim: the time of a circuit goes on, and not {times} times as fast"
        );
        self.times = times;
        self
    }

    /// Sets how many units the charges move in a second of the scene for each ampere, so that two
    /// circuits can be compared.
    pub fn speed(mut self, units: f64) -> Self {
        self.speed = Some(units);
        self
    }

    /// Leaves the charges and the light of the lamps as they are at the end, for another one that goes
    /// on from there. Otherwise they come and go in a moment.
    pub fn keep(mut self) -> Self {
        self.is_kept = true;
        self
    }
}

impl Animation for Flow {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let duration = self.duration;
        if start.is_empty() || duration <= 0.0 {
            return;
        }
        let seconds = f64::from(duration) * self.times;
        let steps = steps(&start.parts, seconds).max((duration * 240.0) as usize);
        let steps = steps.clamp(200, 20_000);
        let history = run(&start.parts, &start.state, seconds, steps);
        let all = &history.all;
        let largest = all
            .iter()
            .flat_map(|s| &s.currents)
            .fold(0.0, |a: f64, b| a.max(b.abs()));
        let speed = self.speed.unwrap_or(1.5 / largest.max(1e-9));
        // how many charges have passed in each part, at each step
        let each = f64::from(duration) / steps as f64 * speed / f64::from(APART);
        let mut passed = vec![start.passed.clone()];
        for pair in all.windows(2) {
            let last = &passed[passed.len() - 1];
            let next = last.iter().enumerate().map(|(k, p)| {
                let through = (pair[0].currents[k] + pair[1].currents[k]) / 2.0;
                let base = (pair[0].bases[k][0] + pair[1].bases[k][0]) / 2.0;
                [p[0] + through * each, p[1] + base * each]
            });
            let next = next.collect();
            passed.push(next);
        }
        // a lamp shines as its power, and the one with the most does as much as it can
        let power = |s: &crate::Solved, i: usize| {
            if start.parts[i].kind.shines() {
                s.power(i).max(0.0)
            } else {
                0.0
            }
        };
        let count = start.parts.len();
        let most = all
            .iter()
            .flat_map(|s| (0..count).map(move |i| power(s, i)))
            .fold(1e-12, f64::max);
        let light: Vec<Vec<f32>> = all
            .iter()
            .map(|s| {
                (0..count)
                    .map(|i| (power(s, i) / most).sqrt() as f32)
                    .collect()
            })
            .collect();
        let had_charges = start
            .root
            .children
            .get(CHARGES)
            .is_some_and(|c| !c.children.is_empty());
        let is_kept = self.is_kept;
        rec.animate(h, 0.0, duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let at = (a * steps as f32).clamp(0.0, steps as f32);
            let i = (at as usize).min(steps - 1);
            let part = at - i as f32;
            out.state = history.at(f64::from(a) * history.step * steps as f64);
            for (k, p) in out.passed.iter_mut().enumerate() {
                let (a, b) = (passed[i][k], passed[i + 1][k]);
                *p = [0, 1].map(|j| a[j] + (b[j] - a[j]) * f64::from(part));
            }
            // at the ends
            let fade = |left: f32| (left / 0.3).clamp(0.0, 1.0);
            let seen = if had_charges { 1.0 } else { fade(a * duration) }
                * if is_kept {
                    1.0
                } else {
                    fade((1.0 - a) * duration)
                };
            let charges = out.charges(seen);
            let [parts, places, ..] = &mut out.root.children[..] else {
                return out; // it has turned into something else
            };
            for (k, v) in parts.children.iter_mut().enumerate() {
                if out.parts[k].kind.shines()
                    && let Some(glass) = v.children.get_mut(GLASS)
                {
                    let light = light[i][k] + (light[i + 1][k] - light[i][k]) * part;
                    glass.fill_opacity(light * seen);
                }
            }
            *places = VItem::group(charges);
            out
        });
    }
}

impl Circuit {
    /// The charges where they are now.
    fn charges(&self, opacity: f32) -> Vec<VItem> {
        if opacity <= 0.0 {
            return Vec::new();
        }
        let Some((a, b)) = self.place(Vec2::ZERO).zip(self.place(Vec2::X)) else {
            return Vec::new();
        };
        let dot = Circle::new(0.075 * a.distance(b)).fill(self.charge.clone(), opacity);
        let dot = dot.stroke(self.charge.clone(), 0.0).build();
        let mut all = Vec::new();
        for (part, passed) in self.parts.iter().zip(&self.passed) {
            // none goes through what is open
            if part.kind == Kind::Switch(false) {
                continue;
            }
            let paths = if part.base.is_some() {
                along_transistor(part).to_vec()
            } else {
                vec![vec![part.from.into(), part.to.into()]]
            };
            for (path, passed) in paths.iter().zip(passed) {
                let long: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
                // as many as fit, so that those that go out of a part are those that come into the
                // next one
                let count = (long / APART).round().max(1.0);
                for i in 0..count as usize {
                    let along = (i as f64 + passed.rem_euclid(1.0)) as f32 / count;
                    if let Some(at) = self.place(point_at(path, along * long)) {
                        let mut one = dot.clone();
                        one.shift(at);
                        all.push(one);
                    }
                }
            }
        }
        all
    }
}

/// The point of a path with straight parts at some distance from its start.
pub(crate) fn point_at(path: &[Vec2], mut far: f32) -> Vec2 {
    for pair in path.windows(2) {
        let long = pair[0].distance(pair[1]);
        if far < long {
            return pair[0].lerp(pair[1], far / long);
        }
        far -= long;
    }
    path[path.len() - 1]
}

/// Opens a switch of a [`Circuit`](struct@Circuit) if it is closed, or closes it if it is open
/// (0.4 s).
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Toggle {
    target: Target<Circuit>,
    part: usize,
    duration: f32,
}

impl Toggle {
    /// Opens or closes the switch that is the part `part` of `circuit`, from 0 on.
    pub fn new(circuit: impl IntoTarget<Item = Circuit>, part: usize) -> Self {
        Self {
            target: circuit.into_target(),
            part,
            duration: 0.4,
        }
    }

    /// Sets how long it takes, in seconds (default `0.4`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

impl Animation for Toggle {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let i = self.part;
        let Some(is_closed) = start.is_closed(i) else {
            panic!("fernim: the part {i} of this circuit is not a switch");
        };
        rec.animate(h, 0.0, self.duration, Rate::new(smooth), move |a: f32| {
            let mut out = start.clone();
            if a >= 1.0 {
                out.parts[i].kind = Kind::Switch(!is_closed);
            }
            let switch = out
                .root
                .children
                .get_mut(PARTS)
                .and_then(|p| p.children.get_mut(i));
            if let Some(switch) = switch
                && let Some(hinge) = hinge(switch)
                && let Some(lever) = switch.children.get_mut(LEVER)
            {
                let angle = if is_closed { OPEN * a } else { -OPEN * a };
                lever.rotate_about(angle, hinge);
            }
            out
        });
    }
}

/// [`Flow::new`] without `::new`: lets the charges of `circuit` move.
#[allow(non_snake_case)]
pub fn Flow(circuit: impl IntoTarget<Item = Circuit>) -> Flow {
    Flow::new(circuit)
}

/// [`Toggle::new`] without `::new`: opens or closes the switch that is the part `part`.
#[allow(non_snake_case)]
pub fn Toggle(circuit: impl IntoTarget<Item = Circuit>, part: usize) -> Toggle {
    Toggle::new(circuit, part)
}
