//! [`Harmonics`], and waves that are often used.

use glam::DVec2;
use std::f64::consts::TAU;

/// How many times a function is read in one period.
const SAMPLES: usize = 16_384;

/// The sines that a function which repeats itself is made of: its Fourier series.
#[derive(Clone, Debug, PartialEq)]
pub struct Harmonics {
    period: f64,
    mean: f64,
    /// For the frequencies 1, 2, 3...: how much there is of the cosine and of the sine.
    parts: Vec<DVec2>,
}

impl Harmonics {
    /// Those of a function that repeats itself each `period`, up to the frequency `count`.
    ///
    /// ```
    /// use fernim_waves::{Harmonics, square};
    ///
    /// let wave = Harmonics::of(square, 1.0, 5);
    /// let first = 4.0 / std::f32::consts::PI;
    /// assert!((wave.amplitude(1) - first).abs() < 1e-3);
    /// assert!(wave.amplitude(2) < 1e-3);
    /// assert!((wave.amplitude(3) - first / 3.0).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If the period is not positive and finite, or the function is not finite somewhere.
    #[track_caller]
    pub fn of(f: impl Fn(f32) -> f32, period: f32, count: usize) -> Self {
        assert!(
            period.is_finite() && period > 0.0,
            "fernim: a wave has a positive period, not {period}"
        );
        let values: Vec<f64> = (0..SAMPLES)
            .map(|i| {
                let t = (i as f32 + 0.5) / SAMPLES as f32 * period;
                let value = f(t);
                assert!(value.is_finite(), "fernim: the wave is {value} at {t}");
                value.into()
            })
            .collect();
        let part = |k: usize| {
            let turn =
                |i: usize| TAU * ((k * (2 * i + 1)) % (2 * SAMPLES)) as f64 / (2 * SAMPLES) as f64;
            let parts = values
                .iter()
                .enumerate()
                .map(|(i, v)| DVec2::from_angle(turn(i)) * *v);
            parts.sum::<DVec2>() * 2.0 / SAMPLES as f64
        };
        Self {
            period: period.into(),
            mean: values.iter().sum::<f64>() / SAMPLES as f64,
            parts: (1..=count).map(part).collect(),
        }
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The period of the function.
    pub fn period(&self) -> f32 {
        self.period as f32
    }

    /// The mean of the function: what is there without any wave.
    pub fn mean(&self) -> f32 {
        self.mean as f32
    }

    /// How high the wave of a frequency is, from 1 on: that with so many turns in a period.
    ///
    /// # Panics
    ///
    /// If it is 0 or there are not as many.
    #[track_caller]
    pub fn amplitude(&self, frequency: usize) -> f32 {
        self.part(frequency).length() as f32
    }

    /// The wave of one frequency alone, as a function for `axes.plot`.
    #[track_caller]
    pub fn wave(
        &self,
        frequency: usize,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let (part, period) = (self.part(frequency), self.period);
        let k = frequency as f64;
        move |t| part.dot(DVec2::from_angle(TAU * k * f64::from(t) / period)) as f32
    }

    /// The sum of the mean and of the waves up to the frequency `count`, as a function for `axes.plot`.
    pub fn partial(
        &self,
        count: usize,
    ) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let parts: Vec<DVec2> = self.parts.iter().take(count).copied().collect();
        let (mean, period) = (self.mean, self.period);
        move |t| {
            let angle = TAU * f64::from(t) / period;
            let waves = parts
                .iter()
                .zip(1..)
                .map(|(p, k)| p.dot(DVec2::from_angle(angle * f64::from(k))));
            (mean + waves.sum::<f64>()) as f32
        }
    }

    #[track_caller]
    pub(crate) fn part(&self, frequency: usize) -> DVec2 {
        assert!(
            (1..=self.parts.len()).contains(&frequency),
            "fernim: there are waves from 1 to {}, and not {frequency}",
            self.parts.len()
        );
        self.parts[frequency - 1]
    }
}

/// A wave that is 1 in the first half of each unit and -1 in the second one.
pub fn square(t: f32) -> f32 {
    if t.rem_euclid(1.0) < 0.5 { 1.0 } else { -1.0 }
}

/// A wave that goes up from -1 to 1 in each unit, and starts again.
pub fn sawtooth(t: f32) -> f32 {
    2.0 * t.rem_euclid(1.0) - 1.0
}

/// A wave that starts at 0 and goes up to 1 and down to -1 in each unit, always as fast.
pub fn triangle(t: f32) -> f32 {
    1.0 - 4.0 * ((t + 0.25).rem_euclid(1.0) - 0.5).abs()
}

/// How much there is of each frequency in some samples: pairs of a frequency and the height of its wave, from
/// 0 to half as many as there are in a second.
///
/// `rate` is how many samples there are in a second.
///
/// ```
/// use fernim_waves::spectrum;
///
/// let wave = |i: usize| (std::f32::consts::TAU * 3.0 * i as f32 / 64.0).sin();
/// let samples: Vec<f32> = (0..64).map(wave).collect();
/// let found = spectrum(&samples, 64.0);
/// assert_eq!(found[3].0, 3.0);
/// assert!((found[3].1 - 1.0).abs() < 1e-4 && found[4].1 < 1e-4);
/// ```
///
/// # Panics
///
/// If there are no samples, or `rate` is not positive.
#[track_caller]
pub fn spectrum(samples: &[f32], rate: f32) -> Vec<(f32, f32)> {
    let n = samples.len();
    assert!(
        n > 0 && rate > 0.0,
        "fernim: a spectrum needs samples and a positive rate"
    );
    let height = |k: usize| {
        let turn = |i: usize| DVec2::from_angle(TAU * ((k * i) % n) as f64 / n as f64);
        let sum: DVec2 = samples
            .iter()
            .enumerate()
            .map(|(i, v)| turn(i) * f64::from(*v))
            .sum();
        // all but the first and the last are there twice
        let times = if k == 0 || 2 * k == n { 1.0 } else { 2.0 };
        (sum.length() * times / n as f64) as f32
    };
    (0..=n / 2)
        .map(|k| (k as f32 * rate / n as f32, height(k)))
        .collect()
}
