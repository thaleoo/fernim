//! [`struct@Orbit`]: the solution of a differential equation.

use fernim_core::coords::CoordMap;
use glam::Vec3;
use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;

/// How far from the real solution each step may be, as a part of what it goes through.
const TOLERANCE: f64 = 1e-9;
/// The most steps, for one that needs always shorter ones.
const MOST_STEPS: usize = 1_000_000;

/// The method of Dormand and Prince, of order 5.
const C: [f64; 5] = [0.2, 0.3, 0.8, 8.0 / 9.0, 1.0];
const A: [&[f64]; 5] = [
    &[0.2],
    &[3.0 / 40.0, 9.0 / 40.0],
    &[44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0],
    &[
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
    ],
    &[
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
    ],
];
const B: [f64; 6] = [
    35.0 / 384.0,
    0.0,
    500.0 / 1113.0,
    125.0 / 192.0,
    -2187.0 / 6784.0,
    11.0 / 84.0,
];
/// What tells the solution of order 5 from the one of order 4.
const E: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];
/// For the points inside of a step.
const D: [f64; 7] = [
    -12715105075.0 / 11282082432.0,
    0.0,
    87487479700.0 / 32700410799.0,
    -10690763975.0 / 1880347072.0,
    701980252875.0 / 199316789632.0,
    -1453857185.0 / 822651844.0,
    69997945.0 / 29380423.0,
];

/// A step, and the polynomial of each coordinate along it.
struct Step {
    start: f64,
    lasts: f64,
    parts: Vec<[f64; 5]>,
}

impl Step {
    /// The coordinate `i` at the part `u` of the step.
    fn at(&self, i: usize, u: f64) -> f64 {
        let [a, b, c, d, e] = self.parts[i];
        a + u * (b + (1.0 - u) * (c + u * (d + (1.0 - u) * e)))
    }

    /// How fast it changes there.
    fn rate(&self, i: usize, u: f64) -> f64 {
        let [_, b, c, d, e] = self.parts[i];
        let rate = b + (1.0 - 2.0 * u) * c + u * (2.0 - 3.0 * u) * d;
        (rate + 2.0 * u * (1.0 - u) * (1.0 - 2.0 * u) * e) / self.lasts
    }
}

/// The solution of a differential equation: where something is at each instant, from where it
/// starts and how it changes there.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::Orbit;
///
/// // a weight on a spring: the place `x` and the speed `v`
/// let orbit = Orbit(|_, [x, v]| [v, -x - 0.2 * v], [2.0, 0.0], 20.0);
/// assert!(orbit.at(20.0)[0].abs() < 0.3);
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=20.0, 5.0));
/// // over time, and `v` over `x`
/// sc.add(axes.plot(orbit.coord(0)).stroke(BLUE, 4.0));
/// sc.add(axes.parametric(orbit.pair(0, 1), orbit.times()).stroke(YELLOW, 4.0));
/// // the first times that it turns
/// assert!((orbit.turn_times(0)[0] - 3.157).abs() < 1e-3);
/// ```
///
/// The function takes the time and the coordinates, and gives how fast each one changes. All of it
/// is done with `f64`, in steps as long as the equation allows: each one is within a part of 10⁻⁹
/// of the solution, or of [another](Self::within). Between them it is a curve as good as they are.
///
/// If something stops being finite, or needs steps too short, the orbit ends there: see
/// [`times`](Self::times). Clones share what was solved.
#[derive(Clone)]
pub struct Orbit {
    steps: Arc<Vec<Step>>,
    size: usize,
    end: f64,
}

impl fmt::Debug for Orbit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Orbit")
            .field("coordinates", &self.size)
            .field("steps", &self.steps.len())
            .field("end", &self.end)
            .finish()
    }
}

impl Orbit {
    /// Solves `x' = f(t, x)` from `start` at the instant 0, for `lasts` seconds.
    ///
    /// # Panics
    ///
    /// If `start` is not finite or has no coordinates, or `lasts` is not positive and finite.
    #[track_caller]
    pub fn new<const N: usize>(
        f: impl Fn(f64, [f64; N]) -> [f64; N],
        start: [f64; N],
        lasts: f32,
    ) -> Self {
        Self::within(TOLERANCE, f, start, lasts)
    }

    /// [`new`](Self::new) with another tolerance: how far from the solution each step may be, as
    /// a part of its coordinates.
    ///
    /// # Panics
    ///
    /// As [`new`](Self::new), and if `tolerance` is not between 10⁻¹³ and 0.1.
    #[track_caller]
    pub fn within<const N: usize>(
        tolerance: f64,
        f: impl Fn(f64, [f64; N]) -> [f64; N],
        start: [f64; N],
        lasts: f32,
    ) -> Self {
        let f = |t: f64, x: &[f64], out: &mut [f64]| {
            let x = x.try_into().expect("as many as it started with");
            out.copy_from_slice(&f(t, x));
        };
        Self::solve(tolerance, &f, &start, lasts)
    }

    #[track_caller]
    pub(crate) fn solve(tolerance: f64, f: Rates<'_>, start: &[f64], lasts: f32) -> Self {
        assert!(
            lasts.is_finite() && lasts > 0.0,
            "fernim: an orbit must last some seconds, got {lasts}"
        );
        assert!(
            !start.is_empty() && start.iter().all(|x| x.is_finite()),
            "fernim: an orbit must start at a finite place, got {start:?}"
        );
        assert!(
            (1e-13..=0.1).contains(&tolerance),
            "fernim: the tolerance of an orbit goes from 1e-13 to 0.1, got {tolerance}"
        );
        let lasts = f64::from(lasts);
        let steps = steps(tolerance, f, start, lasts);
        let end = steps.last().map_or(0.0, |s| s.start + s.lasts);
        Self {
            steps: Arc::new(steps),
            size: start.len(),
            end: if (lasts - end).abs() < 1e-9 * lasts {
                lasts
            } else {
                end
            },
        }
    }

    /// From when to when it was solved. It ends before it was told if the solution does.
    ///
    /// ```
    /// use fernim_dynamics::Orbit;
    ///
    /// // 1 / (1 - t)
    /// let orbit = Orbit(|_, [x]| [x * x], [1.0], 5.0);
    /// assert!((orbit.times().end() - 1.0).abs() < 1e-3);
    /// ```
    pub fn times(&self) -> RangeInclusive<f32> {
        0.0..=self.end as f32
    }

    /// The coordinates at the instant `t`. Before the start they are those of the start, and past
    /// the end those of the end.
    pub fn at(&self, t: f32) -> Vec<f64> {
        (0..self.size).map(|i| self.value(i, t.into())).collect()
    }

    fn value(&self, i: usize, t: f64) -> f64 {
        let (step, u) = self.step_at(t);
        step.at(i, u)
    }

    fn step_at(&self, t: f64) -> (&Step, f64) {
        let after = self.steps.partition_point(|s| s.start <= t);
        let step = &self.steps[after.saturating_sub(1)];
        (step, ((t - step.start) / step.lasts).clamp(0.0, 1.0))
    }

    #[track_caller]
    fn check(&self, i: usize) {
        let n = self.size;
        assert!(
            i < n,
            "fernim: this orbit has {n} coordinates, from 0, so there is no {i}"
        );
    }

    /// The coordinate `i` over time, for `axes.plot(..)`. Out of [`times`](Self::times) there is
    /// none, so it is not drawn.
    ///
    /// # Panics
    ///
    /// If there is no coordinate `i`: they go from 0.
    #[track_caller]
    pub fn coord(&self, i: usize) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        self.check(i);
        let orbit = self.clone();
        move |t| {
            if orbit.times().contains(&t) {
                orbit.value(i, t.into()) as f32
            } else {
                f32::NAN
            }
        }
    }

    /// The coordinates `i` and `j` over time, for `axes.parametric(..)`.
    ///
    /// # Panics
    ///
    /// If there is no such coordinate: they go from 0.
    #[track_caller]
    pub fn pair(
        &self,
        i: usize,
        j: usize,
    ) -> impl Fn(f32) -> (f32, f32) + Clone + Send + Sync + 'static + use<> {
        self.check(i);
        self.check(j);
        let orbit = self.clone();
        move |t| {
            let at = |i| orbit.value(i, t.into()) as f32;
            (at(i), at(j))
        }
    }

    /// The coordinates `i`, `j` and `k` over time, for the `parametric(..)` of some
    /// [`Axes3D`](struct@fernim_core::coords::Axes3D).
    ///
    /// # Panics
    ///
    /// If there is no such coordinate: they go from 0.
    #[track_caller]
    pub fn triple(
        &self,
        i: usize,
        j: usize,
        k: usize,
    ) -> impl Fn(f32) -> (f32, f32, f32) + Clone + Send + Sync + 'static + use<> {
        let pair = self.pair(i, j);
        self.check(k);
        let orbit = self.clone();
        move |t| {
            let (x, y) = pair(t);
            (x, y, orbit.value(k, t.into()) as f32)
        }
    }

    /// Where it is over time on some axes, with the coordinates `[i, j]` or `[i, j, k]`: for
    /// [`Travel`](struct@crate::Travel). The map of the axes is `sc.get(axes).coord_map()`.
    ///
    /// # Panics
    ///
    /// If there is no such coordinate, or there are not two or three.
    #[track_caller]
    pub fn on<const N: usize>(
        &self,
        map: CoordMap,
        coords: [usize; N],
    ) -> impl Fn(f32) -> Vec3 + Clone + Send + Sync + 'static + use<N> {
        assert!(
            N == 2 || N == 3,
            "fernim: some axes have two or three coordinates, not {N}"
        );
        coords.iter().for_each(|&i| self.check(i));
        let orbit = self.clone();
        move |t| {
            let mut c = [0.0; 3];
            for (c, &i) in c.iter_mut().zip(&coords) {
                *c = orbit.value(i, t.into()) as f32;
            }
            map.c2p(c.into())
        }
    }

    /// The instants when the coordinate `i` stops growing or stops going down, in order.
    ///
    /// # Panics
    ///
    /// If there is no coordinate `i`: they go from 0.
    #[track_caller]
    pub fn turn_times(&self, i: usize) -> Vec<f32> {
        self.check(i);
        self.zeros(|step, u| step.rate(i, u))
    }

    /// The instants when `f` of the coordinates goes from positive to negative or back, in order.
    ///
    /// ```
    /// use fernim_dynamics::{Orbit, systems};
    ///
    /// // each time that it goes through z = 27
    /// let orbit = Orbit(systems::lorenz, [1.0, 1.0, 1.0], 20.0);
    /// let times = orbit.crossings(|x| x[2] - 27.0);
    /// assert!(times.iter().all(|&t| (orbit.at(t)[2] - 27.0).abs() < 1e-3));
    /// ```
    pub fn crossings(&self, f: impl Fn(&[f64]) -> f64) -> Vec<f32> {
        self.zeros(|step, u| {
            let x: Vec<f64> = (0..self.size).map(|i| step.at(i, u)).collect();
            f(&x)
        })
    }

    /// Where `f` of a step and a part of it changes its sign.
    fn zeros(&self, f: impl Fn(&Step, f64) -> f64) -> Vec<f32> {
        const PARTS: usize = 8;
        let mut found = Vec::new();
        // the last sign that was seen: it may be zero for a while
        let mut last = 0.0;
        for step in self.steps.iter() {
            for k in 1..=PARTS {
                let part = |k: usize| k as f64 / PARTS as f64;
                let (mut lo, mut hi) = (part(k - 1), part(k));
                if last == 0.0 {
                    last = sign(f(step, lo));
                }
                let now = sign(f(step, hi));
                if last * now < 0.0 {
                    for _ in 0..50 {
                        let mid = (lo + hi) / 2.0;
                        if sign(f(step, mid)) == last {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    found.push((step.start + hi * step.lasts) as f32);
                }
                if now != 0.0 {
                    last = now;
                }
            }
        }
        found
    }
}

/// `signum`, but 0 for 0 and for what is not a number.
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Writes how fast each coordinate changes, from the time and all of them.
type Rates<'a> = &'a dyn Fn(f64, &[f64], &mut [f64]);

/// `x + h * (k[0] * by[0] + k[1] * by[1] + ..)`
fn moved(x: &[f64], h: f64, k: &[Vec<f64>], by: &[f64]) -> Vec<f64> {
    let sum = |i: usize| -> f64 { k.iter().zip(by).map(|(k, b)| k[i] * b).sum() };
    (0..x.len()).map(|i| x[i] + h * sum(i)).collect()
}

fn steps(tolerance: f64, f: Rates<'_>, start: &[f64], lasts: f64) -> Vec<Step> {
    let n = start.len();
    let rate = |t: f64, x: &[f64]| {
        let mut out = vec![0.0; n];
        f(t, x, &mut out);
        out
    };
    let mut steps: Vec<Step> = Vec::new();
    let (mut t, mut x) = (0.0, start.to_vec());
    let mut first = rate(t, &x);
    let mut h = lasts.min(0.01);
    let shortest = |t: f64| 1e-14 * f64::max(t, 1e-3);
    while steps.len() < MOST_STEPS && lasts - t > shortest(t) {
        h = h.min(lasts - t);
        let mut k = vec![first.clone()];
        for (c, by) in C.iter().zip(A) {
            let next = rate(t + c * h, &moved(&x, h, &k, by));
            k.push(next);
        }
        let to = moved(&x, h, &k, &B);
        k.push(rate(t + h, &to));
        let off = (0..n).map(|i| {
            let off: f64 = k.iter().zip(E).map(|(k, e)| k[i] * e).sum();
            let size = x[i].abs().max(to[i].abs()).max(1e-3);
            (h * off / (tolerance * size)).powi(2)
        });
        let off = (off.sum::<f64>() / n as f64).sqrt();
        let is_finite = to.iter().chain(&k[6]).all(|x| x.is_finite());
        if !(off.is_finite() && is_finite) {
            h /= 10.0;
        } else {
            let was = h;
            h *= (0.9 * off.powf(-0.2)).clamp(0.2, 5.0);
            if off <= 1.0 {
                let parts = (0..n).map(|i| {
                    let by = to[i] - x[i];
                    let bend = was * k[0][i] - by;
                    let inside: f64 = k.iter().zip(D).map(|(k, d)| k[i] * d).sum();
                    [x[i], by, bend, by - was * k[6][i] - bend, was * inside]
                });
                steps.push(Step {
                    start: t,
                    lasts: was,
                    parts: parts.collect(),
                });
                t += was;
                x = to;
                first = k.pop().expect("the seven of a step");
                continue;
            }
        }
        if h < shortest(t) {
            break;
        }
    }
    if steps.is_empty() {
        // it cannot even start: it stays there
        let parts = x.iter().map(|&x| [x, 0.0, 0.0, 0.0, 0.0]).collect();
        steps.push(Step {
            start: 0.0,
            lasts: f64::MIN_POSITIVE,
            parts,
        });
    }
    steps
}

/// [`Orbit::new`] without `::new`: solves `x' = f(t, x)` from `start`, for `lasts` seconds.
#[allow(non_snake_case)]
#[track_caller]
pub fn Orbit<const N: usize>(
    f: impl Fn(f64, [f64; N]) -> [f64; N],
    start: [f64; N],
    lasts: f32,
) -> Orbit {
    Orbit::new(f, start, lasts)
}
