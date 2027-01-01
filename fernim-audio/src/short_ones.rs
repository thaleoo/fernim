//! The short sounds that [`Sound`] has of its own: each one is a few waves added up.

use crate::sound::{Sound, Source};
use fernim_core::math::random::Random;
use std::f32::consts::TAU;

/// How loud the loudest moment of each one is.
const PEAK: f32 = 0.5;
/// The fade at the end of each one, in seconds.
const CLICK: f32 = 0.005;

/// The sound with its loudest moment at [`PEAK`].
fn even(seconds: f32, f: impl FnMut(f32) -> f32) -> Sound {
    let mut f = f;
    let mut samples = Vec::new();
    Sound::from_fn(seconds, |t| {
        let x = f(t);
        samples.push(x);
        x
    });
    let peak = samples.iter().fold(0.0_f32, |max, x| max.max(x.abs()));
    let gain = if peak > 0.0 { PEAK / peak } else { 0.0 };
    // the last thousandths go down to 0, as a wave that is cut clicks
    let sides = samples.iter().map(|x| [x * gain; 2]).collect();
    Sound::from_samples(sides).fade_out(CLICK)
}

/// The short one that is called `name`.
fn short(name: &'static str, seconds: f32, f: impl FnMut(f32) -> f32) -> Sound {
    let mut sound = even(seconds, f);
    sound.source = Source::Short(name);
    sound
}

/// The fades of a note that lasts so long.
fn edge(seconds: f32) -> f32 {
    (seconds / 4.0).min(0.02)
}

impl Source {
    /// The fades at the start and at the end that it has when it is made.
    #[cfg(feature = "files")]
    pub(crate) fn fades(&self) -> [f32; 2] {
        match self {
            Source::Code | Source::File(_) => [0.0; 2],
            Source::Short(_) => [0.0, CLICK],
            Source::Note(_, seconds) => [edge(*seconds); 2],
        }
    }
}

/// A wave that starts at once and fades.
fn struck(t: f32, frequency: f32, fades_in: f32) -> f32 {
    let attack = (t / 0.002).min(1.0);
    attack * (TAU * frequency * t).sin() * (-t / fades_in).exp()
}

/// How loud a noise that starts at once and fades is.
fn burst(t: f32, fades_in: f32) -> f32 {
    (t / 0.0005).min(1.0) * (-t / fades_in).exp()
}

/// A bell of this pitch: its partials are not multiples of the lowest one, and the high ones fade
/// first.
fn bell(t: f32, frequency: f32, fades_in: f32) -> f32 {
    let partials = [
        (1.0, 1.0),
        (2.0, 0.6),
        (2.76, 0.35),
        (5.4, 0.2),
        (8.93, 0.08),
    ];
    let partials = partials
        .into_iter()
        .map(|(times, loud)| loud * struck(t, frequency * times, fades_in / f32::sqrt(times)));
    partials.sum()
}

/// Noise around a pitch that changes, from a filter with two poles.
struct Wind {
    random: Random,
    low: f32,
    band: f32,
}

impl Wind {
    fn new(seed: u64) -> Self {
        Self {
            random: Random::new(seed),
            low: 0.0,
            band: 0.0,
        }
    }

    /// The next sample, around `frequency`.
    fn next(&mut self, frequency: f32) -> f32 {
        let f = 2.0 * (TAU / 2.0 * frequency / 48_000.0).sin();
        let noise = self.random.uniform(-1.0..=1.0);
        self.low += f * self.band;
        let high = noise - self.low - 0.5 * self.band;
        self.band += f * high;
        self.band
    }
}

/// # Short ones
///
/// To call attention to something, all of them made here, without any file, and as loud as each
/// other. [`volume`](Self::volume) and [`speed`](Self::speed) change them.
impl Sound {
    /// A bubble, for something that appears.
    pub fn pop() -> Self {
        short("pop", 0.12, |t| {
            let turns = 380.0 * t + 0.5 * 5200.0 * t * t;
            (t / 0.004).min(1.0) * (TAU * turns).sin() * (-t / 0.028).exp()
        })
    }

    /// A key or a switch.
    pub fn click() -> Self {
        let mut wind = Wind::new(1);
        short("click", 0.05, |t| {
            1.6 * wind.next(3200.0) * burst(t, 0.004) + 0.5 * struck(t, 190.0, 0.01)
        })
    }

    /// The hand of a clock, for what is counted.
    pub fn tick() -> Self {
        short("tick", 0.08, |t| {
            struck(t, 1750.0, 0.009) + 0.6 * struck(t, 2630.0, 0.006)
        })
    }

    /// A small bell, for what matters.
    pub fn ding() -> Self {
        short("ding", 1.6, |t| bell(t, 1046.5, 0.45))
    }

    /// Air, for something that goes past.
    pub fn whoosh() -> Self {
        let mut wind = Wind::new(2);
        short("whoosh", 0.6, |t| {
            let x = t / 0.6;
            let loud = (TAU / 2.0 * x.powf(0.8)).sin().max(0.0).powi(2);
            loud * wind.next(300.0 + 1900.0 * (TAU / 2.0 * x).sin().powi(2))
        })
    }

    /// Something heavy that falls.
    pub fn thud() -> Self {
        let mut wind = Wind::new(3);
        short("thud", 0.45, |t| {
            let turns = 45.0 * t + 75.0 * 0.05 * (1.0 - (-t / 0.05).exp());
            let body = (t / 0.003).min(1.0) * (TAU * turns).sin() * (-t / 0.11).exp();
            body + 0.5 * wind.next(400.0) * burst(t, 0.012)
        })
    }

    /// Two notes that go up, for a right answer.
    pub fn success() -> Self {
        short("success", 1.2, |t| {
            let second = (t - 0.12).max(0.0);
            bell(t, 659.3, 0.2) + 1.2 * bell(second, 987.8, 0.35)
        })
    }

    /// Two low notes that go down, for a wrong one.
    pub fn failure() -> Self {
        let buzz = |t: f32, frequency: f32| -> f32 {
            let waves = [1.0, 3.0, 5.0].map(|n| struck(t, frequency * n, 0.16) / n);
            waves.iter().sum()
        };
        short("failure", 0.7, |t| {
            let second = (t - 0.17).max(0.0);
            let first = if t < 0.17 { buzz(t, 220.0) } else { 0.0 };
            first + buzz(second, 155.6)
        })
    }

    /// A soft note of this frequency, in hertz: 440 is the A of the middle.
    ///
    /// # Panics
    ///
    /// If `frequency` is not from 20 to 20 000, or `seconds` is negative or not finite.
    #[track_caller]
    pub fn note(frequency: f32, seconds: f32) -> Self {
        assert!(
            (20.0..=20_000.0).contains(&frequency),
            "fernim: a note that can be heard is from 20 to 20000 hertz, got {frequency}"
        );
        let edge = edge(seconds);
        let wave = |t: f32| {
            let turns = TAU * frequency * t;
            let fade = (-1.5 * t / seconds.max(0.05)).exp();
            fade * (turns.sin() + 0.3 * (2.0 * turns).sin() + 0.1 * (3.0 * turns).sin())
        };
        let mut note = even(seconds, wave).fade_in(edge).fade_out(edge);
        note.source = Source::Note(frequency, seconds);
        note
    }

    /// The short one with this name.
    #[cfg(feature = "files")]
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "pop" => Self::pop(),
            "click" => Self::click(),
            "tick" => Self::tick(),
            "ding" => Self::ding(),
            "whoosh" => Self::whoosh(),
            "thud" => Self::thud(),
            "success" => Self::success(),
            "failure" => Self::failure(),
            _ => return None,
        })
    }
}
