//! [`struct@Pendulum`]: some weights that hang one from another, and [`struct@Swing`], which lets them
//! go.

use crate::orbit::Orbit;
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Line, VItem};
use fernim_core::math::consts::{BLUE, GRAY, RED, TEAL, WHITE, YELLOW};
use fernim_core::math::line_bezier;
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::Vec3;
use std::sync::Arc;

/// The children of the root.
const RODS: usize = 0;
// 1 is the point where it hangs
const BOBS: usize = 2;
/// How far from the solution each step may be: errors grow with the seconds in a double one.
const TOLERANCE: f64 = 1e-11;

/// The parts of the mechanics.
#[derive(Clone, Debug, PartialEq)]
struct Body {
    lengths: Vec<f64>,
    masses: Vec<f64>,
    gravity: f64,
    damping: f64,
}

impl Body {
    /// How fast the angles and their speeds change: `x` and `out` have the angles from the
    /// vertical and then the speeds.
    fn rate(&self, x: &[f64], out: &mut [f64]) {
        let n = self.lengths.len();
        let (angles, speeds) = x.split_at(n);
        // the mass that hangs from each rod
        let mut hangs = self.masses.clone();
        for i in (0..n - 1).rev() {
            hangs[i] += hangs[i + 1];
        }
        let mut rows = vec![vec![0.0; n + 1]; n];
        for (i, row) in rows.iter_mut().enumerate() {
            let own = self.lengths[i];
            row[n] = -hangs[i] * self.gravity * own * angles[i].sin();
            row[n] -= self.damping * hangs[i] * own * own * speeds[i];
            for j in 0..n {
                let shared = hangs[i.max(j)] * own * self.lengths[j];
                let (sin, cos) = (angles[i] - angles[j]).sin_cos();
                row[j] = shared * cos;
                row[n] -= shared * sin * speeds[j] * speeds[j];
            }
        }
        out[..n].copy_from_slice(speeds);
        solve(&mut rows, &mut out[n..]);
    }

    /// The energy, from that of all of it at rest at the height of the pivot.
    fn energy(&self, x: &[f64]) -> f64 {
        let (angles, speeds) = x.split_at(self.lengths.len());
        let (mut height, mut vx, mut vy, mut sum) = (0.0, 0.0, 0.0, 0.0);
        for (i, mass) in self.masses.iter().enumerate() {
            let (sin, cos) = angles[i].sin_cos();
            height -= self.lengths[i] * cos;
            vx += self.lengths[i] * speeds[i] * cos;
            vy += self.lengths[i] * speeds[i] * sin;
            sum += mass * (self.gravity * height + (vx * vx + vy * vy) / 2.0);
        }
        sum
    }
}

/// Solves some equations, a row for each one with what it is equal to at its end. The matrix is
/// that of the masses, which always has a solution without changing the order of the rows.
fn solve(rows: &mut [Vec<f64>], out: &mut [f64]) {
    let n = rows.len();
    for i in 0..n {
        let (above, below) = rows.split_at_mut(i + 1);
        for row in below {
            let times = row[i] / above[i][i];
            for (x, known) in row[i..].iter_mut().zip(&above[i][i..]) {
                *x -= times * known;
            }
        }
    }
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|k| rows[i][k] * out[k]).sum();
        out[i] = (rows[i][n] - known) / rows[i][i];
    }
}

/// Weights that hang one from another by rods without mass, the first one from a fixed point.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::{Pendulum, PendulumHandleExt, Swing};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // a double one, with both rods level
/// let double = Pendulum([1.5, 1.5]).angles([PI / 2.0, PI / 2.0]);
/// let double = sc.add(double.hang_from(UP));
/// sc.add(double.bob(1).trace().stroke(YELLOW, 2.0).last(1.5));
/// sc.play(Swing(double).duration(10.0));
/// sc.play(Swing(double).duration(5.0)); // it goes on from there
/// ```
///
/// The angles are from the vertical, in radians, and grow to the right. A unit of the scene is a
/// meter, and gravity is 9.8 unless [`gravity`](Self::gravity) says otherwise. It can be moved,
/// turned and scaled as any item, also while it swings: that changes how it is seen and not how it
/// swings. Its parts, for [`part`](Handle::part), are the rods, the pivot and the bobs.
#[derive(Clone, Debug, PartialEq, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Pendulum {
    body: Arc<Body>,
    /// The angles and then the speeds.
    state: Vec<f64>,
    /// Its marks are the pivot, and the places a unit to the right and a unit up from it.
    root: VItem,
}

impl Pendulum {
    /// A weight for each length, from the pivot down: a number for one, or some of them. It hangs
    /// from the origin, and starts at rest with the first rod 0.5 radians away from the vertical.
    ///
    /// # Panics
    ///
    /// If there are none, or one is not positive and finite.
    #[track_caller]
    pub fn new(lengths: impl IntoNumbers) -> Self {
        let lengths = lengths.into_numbers();
        check("length", &lengths);
        let n = lengths.len();
        let mut state = vec![0.0; 2 * n];
        state[0] = 0.5;
        let colors = [BLUE, RED, YELLOW, TEAL];
        let bobs = (0..n).map(|i| {
            let color = colors[i % colors.len()];
            Circle::new(0.16)
                .fill(color, 1.0)
                .stroke(color, 0.0)
                .build()
        });
        let rods = (0..n).map(|_| Line::new(Vec3::ZERO, Vec3::X).stroke(WHITE, 4.0).build());
        let pivot = Circle::new(0.05).fill(GRAY, 1.0).stroke(GRAY, 0.0).build();
        let children = [
            VItem::group(rods.collect()),
            pivot,
            VItem::group(bobs.collect()),
        ];
        let mut root = VItem::group(children.into());
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let body = Body {
            masses: vec![1.0; n],
            lengths,
            gravity: 9.8,
            damping: 0.0,
        };
        let mut pendulum = Self {
            body: Arc::new(body),
            state,
            root,
        };
        pendulum.draw();
        pendulum
    }

    fn count(&self) -> usize {
        self.body.lengths.len()
    }

    fn set(&mut self, at: usize, values: Vec<f64>, what: &str) {
        let n = self.count();
        assert!(
            values.len() == n,
            "fernim: a pendulum of {n} weights has {n} {what}, not {}",
            values.len()
        );
        assert!(
            values.iter().all(|x| x.is_finite()),
            "fernim: the {what} of a pendulum must be finite, got {values:?}"
        );
        self.state[at..at + n].copy_from_slice(&values);
        self.draw();
    }

    /// Sets the angle of each rod from the vertical, in radians: a number for all, or one for
    /// each.
    ///
    /// # Panics
    ///
    /// If there are not as many as weights, or one is not finite.
    #[track_caller]
    pub fn angles(mut self, angles: impl IntoNumbers) -> Self {
        let angles = angles.into_numbers_for(self.count());
        self.set(0, angles, "angles");
        self
    }

    /// Sets how fast each rod turns at the start, in radians per second (default `0.0`): a number
    /// for all, or one for each.
    ///
    /// # Panics
    ///
    /// If there are not as many as weights, or one is not finite.
    #[track_caller]
    pub fn speeds(mut self, speeds: impl IntoNumbers) -> Self {
        let speeds = speeds.into_numbers_for(self.count());
        self.set(self.count(), speeds, "speeds");
        self
    }

    /// Sets the mass of each weight (default `1.0`): a number for all, or one for each. They are
    /// all drawn as large.
    ///
    /// # Panics
    ///
    /// If there are not as many as weights, or one is not positive and finite.
    #[track_caller]
    pub fn masses(mut self, masses: impl IntoNumbers) -> Self {
        let masses = masses.into_numbers_for(self.count());
        check("mass", &masses);
        let n = self.count();
        assert!(
            masses.len() == n,
            "fernim: a pendulum of {n} weights has {n} masses, not {}",
            masses.len()
        );
        Arc::make_mut(&mut self.body).masses = masses;
        self
    }

    /// Sets the gravity, in units per second squared (default `9.8`).
    pub fn gravity(mut self, gravity: f64) -> Self {
        Arc::make_mut(&mut self.body).gravity = gravity;
        self
    }

    /// Sets how much it is slowed down (default `0.0`): one alone loses, in each second, a part
    /// `damping` of its angular speed.
    pub fn damping(mut self, damping: f64) -> Self {
        Arc::make_mut(&mut self.body).damping = damping;
        self
    }

    /// Hangs it from this point (default the origin).
    pub fn hang_from(mut self, pivot: impl Into<fernim_core::item::Point>) -> Self {
        let by = pivot.into().0 - self.root.marks[0];
        self.root.shift(by);
        self
    }

    /// Sets the radius of the weights (default `0.16`): a number for all, or one for each.
    ///
    /// # Panics
    ///
    /// If there are not as many as weights, or one is not positive and finite.
    #[track_caller]
    pub fn bob_radius(mut self, radius: impl IntoNumbers) -> Self {
        let radius = radius.into_numbers_for(self.count());
        check("radius of a weight", &radius);
        for (bob, r) in self.root.children[BOBS].children.iter_mut().zip(radius) {
            let k = r as f32 * 2.0 / bob.width();
            bob.scale(k);
        }
        self
    }

    /// Paints the weights, from the first one: they start again if there are more of them.
    ///
    /// # Panics
    ///
    /// If there are no colors.
    #[track_caller]
    pub fn colors(mut self, colors: impl IntoIterator<Item: IntoPaint>) -> Self {
        let colors: Vec<_> = colors.into_iter().map(IntoPaint::into_paint).collect();
        assert!(!colors.is_empty(), "fernim: a pendulum needs some color");
        let bobs = &mut self.root.children[BOBS].children;
        for (bob, color) in bobs.iter_mut().zip(colors.iter().cycle()) {
            bob.fill(color.clone(), 1.0);
        }
        self
    }

    /// The angle of each rod from the vertical, in radians. One that went around has more than a
    /// turn.
    pub fn angles_now(&self) -> &[f64] {
        &self.state[..self.count()]
    }

    /// How fast each rod turns, in radians per second.
    pub fn speeds_now(&self) -> &[f64] {
        &self.state[self.count()..]
    }

    /// Its energy, which only the damping changes: that of all the weights at rest at the height
    /// of the pivot is 0.
    pub fn energy(&self) -> f64 {
        self.body.energy(&self.state)
    }

    /// How it would swing from now on, for its graphs and its instants: the angles are the first
    /// coordinates of the orbit, and the speeds the others.
    ///
    /// ```
    /// use fernim_dynamics::Pendulum;
    ///
    /// // from side to side: half of the 2.04 seconds that it takes to come back
    /// let turns = Pendulum(1.0).orbit(5.0).turn_times(0);
    /// assert!((turns[0] - 1.0192).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If `lasts` is not positive and finite.
    #[track_caller]
    pub fn orbit(&self, lasts: f32) -> Orbit {
        let f = |_: f64, x: &[f64], out: &mut [f64]| self.body.rate(x, out);
        Orbit::solve(TOLERANCE, &f, &self.state, lasts)
    }

    /// Puts the parts where the state says.
    fn draw(&mut self) {
        let Some(&[pivot, right, up]) = self.root.marks.first_chunk() else {
            return; // it has turned into something else
        };
        let (right, up) = (right - pivot, up - pivot);
        let mut at = pivot;
        for i in 0..self.body.lengths.len() {
            let (sin, cos) = self.state[i].sin_cos();
            let along = right * sin as f32 - up * cos as f32;
            let end = at + along * self.body.lengths[i] as f32;
            let [rods, _, bobs] = &mut self.root.children[..] else {
                return;
            };
            if let Some(rod) = rods.children.get_mut(i) {
                rod.points = line_bezier(at, end).to_vec();
            }
            if let Some(bob) = bobs.children.get_mut(i) {
                bob.move_to(end);
            }
            at = end;
        }
    }
}

#[track_caller]
fn check(what: &str, all: &[f64]) {
    assert!(!all.is_empty(), "fernim: a pendulum needs some weight");
    assert!(
        all.iter().all(|x| x.is_finite() && *x > 0.0),
        "fernim: the {what} in a pendulum must be positive and finite, got {all:?}"
    );
}

/// One number, or some of them: `2.0`, `[1.0, 2.0]` or a `Vec`.
pub trait IntoNumbers: Sized {
    /// The numbers.
    fn into_numbers(self) -> Vec<f64>;

    /// The numbers for `n` things: one alone is for all of them.
    #[doc(hidden)]
    fn into_numbers_for(self, n: usize) -> Vec<f64> {
        let _ = n;
        self.into_numbers()
    }
}

macro_rules! numbers {
    ($($one:ty),*) => {$(
        impl IntoNumbers for $one {
            fn into_numbers(self) -> Vec<f64> {
                vec![self.into()]
            }
            fn into_numbers_for(self, n: usize) -> Vec<f64> {
                vec![self.into(); n]
            }
        }

        impl IntoNumbers for Vec<$one> {
            fn into_numbers(self) -> Vec<f64> {
                self.into_iter().map(Into::into).collect()
            }
        }

        impl<const N: usize> IntoNumbers for [$one; N] {
            fn into_numbers(self) -> Vec<f64> {
                self.map(Into::into).into()
            }
        }
    )*};
}

numbers!(f32, f64);

/// The parts of a [`Pendulum`](struct@Pendulum) in a scene.
pub trait PendulumHandleExt {
    /// The weight `i`, from the pivot.
    fn bob(self, i: usize) -> Target<VItem>;
    /// The rod that holds the weight `i`.
    fn rod(self, i: usize) -> Target<VItem>;
}

impl PendulumHandleExt for Handle<Pendulum> {
    fn bob(self, i: usize) -> Target<VItem> {
        self.part(&[BOBS, i])
    }
    fn rod(self, i: usize) -> Target<VItem> {
        self.part(&[RODS, i])
    }
}

/// Lets a [`Pendulum`](struct@Pendulum) go: it swings as it would, a second for each one of the
/// animation. The next one goes on from where it is and as fast as it goes.
#[must_use = "it does nothing until it is played"]
pub struct Swing {
    target: Target<Pendulum>,
    speed: f32,
    duration: f32,
}

impl Swing {
    /// Lets `pendulum` go (1 s).
    pub fn new(pendulum: impl IntoTarget<Item = Pendulum>) -> Self {
        Self {
            target: pendulum.into_target(),
            speed: 1.0,
            duration: 1.0,
        }
    }

    /// Sets how many of its seconds go by in each one of the animation (default `1.0`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn speed(mut self, speed: f32) -> Self {
        assert!(
            speed.is_finite() && speed > 0.0,
            "fernim: the speed of a swing must be positive and finite, got {speed}"
        );
        self.speed = speed;
        self
    }

    /// Sets how long it lasts, in seconds (default `1.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

impl Animation for Swing {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let lasts = self.duration * self.speed;
        if lasts <= 0.0 || !lasts.is_finite() {
            return;
        }
        let orbit = start.orbit(lasts);
        rec.animate(h, 0.0, self.duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            out.state = orbit.at(a * lasts);
            out.draw();
            out
        });
    }
}

/// [`Pendulum::new`] without `::new`: a weight for each length, from the pivot down.
#[allow(non_snake_case)]
#[track_caller]
pub fn Pendulum(lengths: impl IntoNumbers) -> Pendulum {
    Pendulum::new(lengths)
}

/// [`Swing::new`] without `::new`: lets `pendulum` go.
#[allow(non_snake_case)]
pub fn Swing(pendulum: impl IntoTarget<Item = Pendulum>) -> Swing {
    Swing::new(pendulum)
}
