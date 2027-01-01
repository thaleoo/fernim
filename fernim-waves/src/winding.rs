//! [`struct@Winding`] and [`struct@Tune`].

use crate::{set_path, stroked};
use fernim_core::anim::Animation;
use fernim_core::item::{Circle, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{RED, WHITE, YELLOW};
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::{DVec2, Vec2, Vec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// How many times a signal is read in a second, at least 2000 in all.
const FINE: f64 = 400.0;

/// A signal that is wound around a point: how far away it is at each time is its height, and it goes around
/// as many times in a second as [`frequency`](Self::frequency) says.
///
/// Its center of mass, in red, stays near the middle, but for the frequencies that are in the signal: that is
/// what the Fourier transform does.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_waves::{Tune, Winding};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // 3 beats per second, in 4 seconds
/// let signal = |t: f32| 1.0 + (TAU * 3.0 * t).cos();
/// let winding = Winding(signal, 4.0).frequency(0.2).on(&mut sc);
/// sc.play(FadeIn(winding));
/// sc.play(Tune(winding, 3.0));
/// assert!((sc.get(winding).center_of_mass().x - 0.5).abs() < 1e-2);
/// ```
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Winding {
    /// The height of the signal at each time.
    samples: Arc<Vec<f64>>,
    seconds: f64,
    frequency: f64,
    /// Its marks are its middle, and one unit to the right and up.
    root: VItem,
}

impl Winding {
    /// The first `seconds` of a signal, which goes around no times in a second.
    ///
    /// # Panics
    ///
    /// If the time is not positive and finite, or the signal is not finite somewhere.
    #[track_caller]
    pub fn new(signal: impl Fn(f32) -> f32, seconds: f32) -> Self {
        assert!(
            seconds.is_finite() && seconds > 0.0,
            "fernim: a signal lasts some time, not {seconds} seconds"
        );
        let count = ((f64::from(seconds) * FINE) as usize).clamp(2000, 40_000);
        let sample = |i: usize| {
            let t = seconds * i as f32 / count as f32;
            let value = signal(t);
            assert!(value.is_finite(), "fernim: the signal is {value} at {t}");
            f64::from(value)
        };
        let samples = Arc::new((0..=count).map(sample).collect());
        let mut cross = VItem::empty();
        for side in [Vec3::X, Vec3::Y] {
            cross
                .start_new_path(side * -2.4)
                .add_line_to(side * 2.4)
                .finish_path();
        }
        cross.stroke = Stroke::new(Color(1.0, 1.0, 1.0, 0.35), 2.0);
        let dot = Circle::new(0.09)
            .fill(RED.into_paint(), 1.0)
            .stroke(WHITE, 1.5);
        let line = stroked(Stroke::new(YELLOW, 2.5));
        let mut root = VItem::group(vec![cross, line, dot.build()]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mut winding = Self {
            samples,
            seconds: seconds.into(),
            frequency: 0.0,
            root,
        };
        winding.draw();
        winding
    }

    /// Sets how many times it goes around in a second (default `0.0`).
    pub fn frequency(mut self, turns: f32) -> Self {
        self.frequency = turns.into();
        self.draw();
        self
    }

    /// Where its center of mass is, from its middle.
    pub fn center_of_mass(&self) -> Vec2 {
        center(&self.samples, self.seconds, self.frequency).as_vec2()
    }

    /// How far to the right the center of mass is for each frequency, for `axes.plot`: its peaks are at the
    /// frequencies of the signal.
    pub fn transform(&self) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let (samples, seconds) = (Arc::clone(&self.samples), self.seconds);
        move |frequency| center(&samples, seconds, frequency.into()).x as f32
    }

    fn draw(&mut self) {
        let Some(&[zero, right, up]) = self.root.marks.first_chunk() else {
            return; // it has turned into something else
        };
        let place = |p: DVec2| zero + (right - zero) * p.x as f32 + (up - zero) * p.y as f32;
        let last = (self.samples.len() - 1) as f64;
        let turns = self.frequency * self.seconds;
        let all = self.samples.iter().enumerate();
        // clockwise, as is usual
        let points =
            all.map(|(i, v)| place(DVec2::from_angle(-TAU * turns * i as f64 / last) * *v));
        let points: Vec<Vec3> = points.collect();
        let middle = place(self.center_of_mass().as_dvec2());
        let [_, line, dot] = &mut self.root.children[..] else {
            return;
        };
        set_path(line, points);
        let by = middle - dot.center();
        dot.shift(by);
    }
}

/// The mean of all the points of a signal that is wound.
fn center(samples: &[f64], seconds: f64, frequency: f64) -> DVec2 {
    let last = samples.len() - 1;
    let turns = frequency * seconds;
    let at = |i: usize| DVec2::from_angle(-TAU * turns * i as f64 / last as f64) * samples[i];
    // the first and the last one are half of a part
    let sum = (1..last).map(at).sum::<DVec2>() + (at(0) + at(last)) / 2.0;
    sum / last as f64
}

/// Changes how fast a [`Winding`](struct@Winding) goes around (6 s).
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Tune {
    target: Target<Winding>,
    frequency: f32,
    duration: f32,
    rate: Rate,
}

impl Tune {
    /// Takes `winding` to this frequency, from the one that it has.
    ///
    /// # Panics
    ///
    /// If the frequency is not finite.
    #[track_caller]
    pub fn new(winding: impl IntoTarget<Item = Winding>, frequency: f32) -> Self {
        assert!(
            frequency.is_finite(),
            "fernim: there is no frequency {frequency}"
        );
        Self {
            target: winding.into_target(),
            frequency,
            duration: 6.0,
            rate: Rate::new(linear),
        }
    }

    /// Sets how long it takes, in seconds (default `6.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets how it speeds up and slows down (default `linear`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

impl Animation for Tune {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let (from, to) = (start.frequency, f64::from(self.frequency));
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut out = start.clone();
            out.frequency = from + (to - from) * f64::from(a);
            out.draw();
            out
        });
    }
}

/// [`Winding::new`] without `::new`: the first `seconds` of a signal.
#[allow(non_snake_case)]
#[track_caller]
pub fn Winding(signal: impl Fn(f32) -> f32, seconds: f32) -> Winding {
    Winding::new(signal, seconds)
}

/// [`Tune::new`] without `::new`: takes `winding` to this frequency.
#[allow(non_snake_case)]
#[track_caller]
pub fn Tune(winding: impl IntoTarget<Item = Winding>, frequency: f32) -> Tune {
    Tune::new(winding, frequency)
}
