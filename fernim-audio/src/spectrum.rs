//! How loud a sound is, all of it and each band of frequencies.

use crate::sound::Sound;
use fernim_core::sound::SAMPLE_RATE;
use std::f32::consts::TAU;

/// Samples that are looked at around a moment: 43 ms.
const WINDOW: usize = 2048;
/// What is this much softer than the loudest band is 0, in decibels.
const RANGE: f32 = 50.0;
/// The bands go from this frequency to the next one, in hertz, evenly by octaves.
const LOWEST: f32 = 50.0;
const HIGHEST: f32 = 14_000.0;
/// Moments per second at which the loudest one is looked for.
const LOOKS: f64 = 20.0;

/// The mean of both sides of the `WINDOW` samples around `center`, which can be out of the sound.
fn around(sound: &Sound, center: i64) -> [f32; WINDOW] {
    let mut out = [0.0; WINDOW];
    let first = center - WINDOW as i64 / 2;
    let skipped = usize::try_from(-first).unwrap_or(0);
    if skipped < WINDOW {
        let from = u64::try_from(first).unwrap_or(0);
        sound.each(from, WINDOW - skipped, |i, [left, right]| {
            out[skipped + i] = (left + right) * 0.5;
        });
    }
    out
}

fn loudness(samples: &[f32; WINDOW]) -> f32 {
    let power: f32 = samples.iter().map(|x| x * x).sum();
    (power / WINDOW as f32).sqrt()
}

/// The power of each frequency from 0 on, `SAMPLE_RATE / WINDOW` hertz apart.
fn powers(samples: &[f32; WINDOW]) -> Vec<f32> {
    let n = WINDOW as f32;
    let mut points: Vec<[f32; 2]> = (samples.iter().enumerate())
        .map(|(i, x)| [x * (0.5 - 0.5 * (TAU * i as f32 / n).cos()), 0.0])
        .collect();
    transform(&mut points);
    // music has less power the higher it is, by half for each octave
    let even = |(i, p): (usize, &[f32; 2])| (p[0] * p[0] + p[1] * p[1]) * i as f32;
    points[..WINDOW / 2].iter().enumerate().map(even).collect()
}

/// The Fourier transform of `points`, whose number is a power of two, in its place.
fn transform(points: &mut [[f32; 2]]) {
    let n = points.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            points.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        for k in 0..size / 2 {
            let (sin, cos) = (-TAU * k as f32 / size as f32).sin_cos();
            for start in (k..n).step_by(size) {
                let ([ar, ai], [br, bi]) = (points[start], points[start + size / 2]);
                let (tr, ti) = (br * cos - bi * sin, br * sin + bi * cos);
                points[start] = [ar + tr, ai + ti];
                points[start + size / 2] = [ar - tr, ai - ti];
            }
        }
        size *= 2;
    }
}

/// The loudest moment of a sound and its loudest frequency.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loudest {
    level: f32,
    power: f32,
}

impl Loudest {
    pub(crate) fn of(sound: &Sound) -> Self {
        let step = (f64::from(SAMPLE_RATE) / LOOKS) as usize;
        let mut out = Self {
            level: 0.0,
            power: 0.0,
        };
        for center in (0..=sound.length() as i64).step_by(step) {
            let samples = around(sound, center);
            out.level = out.level.max(loudness(&samples));
            out.power = powers(&samples).into_iter().fold(out.power, f32::max);
        }
        out
    }

    /// How loud `sound` is at the sample `center`, from 0 to 1.
    pub(crate) fn level(&self, sound: &Sound, center: i64) -> f32 {
        if self.level == 0.0 {
            return 0.0;
        }
        (loudness(&around(sound, center)) / self.level).min(1.0)
    }

    /// How loud each one of `n` bands is, from 0 to 1.
    pub(crate) fn bands(&self, sound: &Sound, center: i64, n: usize) -> Vec<f32> {
        if self.power == 0.0 {
            return vec![0.0; n];
        }
        let powers = powers(&around(sound, center));
        let place = |i: usize| {
            let frequency = LOWEST * (HIGHEST / LOWEST).powf(i as f32 / n as f32);
            frequency * WINDOW as f32 / SAMPLE_RATE as f32
        };
        let band = |i: usize| {
            let (from, to) = (place(i), place(i + 1));
            // the low bands are narrower than what there is between two frequencies
            let first = (from.round() as usize).max(1);
            let last = (to.round() as usize).max(first + 1);
            let power = powers[first..last].iter().copied().fold(0.0, f32::max);
            let softer = 10.0 * (power / self.power).max(1e-12).log10();
            (1.0 + softer / RANGE).clamp(0.0, 1.0)
        };
        (0..n).map(band).collect()
    }
}

/// When each phrase of a voice starts and ends, in seconds of the sound as it is heard: what there
/// is between two silences of at least `pause` seconds.
pub(crate) fn phrases(sound: &Sound, pause: f32) -> Vec<(f64, f64)> {
    const STEP: usize = 480; // 10 ms
    let mut loud = vec![0.0_f32; (sound.length() as usize).div_ceil(STEP)];
    sound.each(0, sound.length() as usize, |i, [left, right]| {
        loud[i / STEP] += ((left + right) * 0.5).powi(2);
    });
    let top = loud.iter().copied().fold(0.0, f32::max);
    // 30 dB under the loudest moment
    let is_loud = |power: &f32| *power > 0.0 && *power >= top * 1e-3;
    let time = |step: usize| step as f64 * STEP as f64 / f64::from(SAMPLE_RATE);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (i, _) in loud.iter().enumerate().filter(|(_, power)| is_loud(power)) {
        let (from, to) = (time(i), time(i + 1));
        match out.last_mut() {
            Some(last) if from - last.1 < f64::from(pause) => last.1 = to,
            _ => out.push((from, to)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transform_is_that_of_its_definition() {
        let points: Vec<[f32; 2]> = (0..16)
            .map(|i| [(i * i % 7) as f32, (i % 3) as f32])
            .collect();
        let mut got = points.clone();
        transform(&mut got);
        for (k, got) in got.iter().enumerate() {
            let mut want = [0.0_f32; 2];
            for (i, [x, y]) in points.iter().enumerate() {
                let (sin, cos) = (-TAU * (i * k % 16) as f32 / 16.0).sin_cos();
                want[0] += x * cos - y * sin;
                want[1] += x * sin + y * cos;
            }
            assert!(
                (want[0] - got[0]).abs() < 1e-4 && (want[1] - got[1]).abs() < 1e-4,
                "{k}"
            );
        }
    }
}
