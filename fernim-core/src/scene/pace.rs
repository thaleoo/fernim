//! [`Pace`]: the speed at which a stretch of a play goes.

use std::sync::Arc;

/// How something goes that changes its speed: it says when each instant of it is.
#[derive(Debug)]
pub(crate) struct Pace {
    stretches: Vec<Stretch>,
    /// What it lasts without the changes, and with them.
    lasts: (f64, f64),
}

/// A part in which the speed changes evenly.
#[derive(Debug)]
struct Stretch {
    /// When it starts without the changes of speed, and with them.
    from: f64,
    at: f64,
    /// The speeds at its ends.
    speeds: (f64, f64),
    /// By how much the speed grows each second.
    grows: f64,
}

impl Pace {
    /// That of what lasts `natural` seconds and has each speed at each fraction of it. The
    /// fractions are in order and between `0` and `1`, and the speeds are positive. It starts at
    /// the speed `1` and ends with the last one.
    pub(crate) fn new(natural: f64, speeds: &[(f32, f32)]) -> Self {
        let mut stretches = Vec::new();
        let (mut from, mut at, mut speed) = (0.0, 0.0, 1.0);
        let last = speeds.last().map_or(1.0, |last| last.1);
        let speeds = speeds.iter().copied().chain([(1.0, last)]);
        for (part, next) in speeds.map(|(part, s)| (f64::from(part), f64::from(s))) {
            let to = part * natural;
            if to > from {
                let seconds = 2.0 * (to - from) / (speed + next);
                stretches.push(Stretch {
                    from,
                    at,
                    speeds: (speed, next),
                    grows: (next - speed) / seconds,
                });
                (from, at) = (to, at + seconds);
            }
            speed = next;
        }
        Self {
            stretches,
            lasts: (natural, at),
        }
    }

    /// What it lasts.
    pub(crate) fn seconds(&self) -> f64 {
        self.lasts.1
    }

    /// When the instant `t` of what goes at this pace is.
    fn after(&self, t: f64) -> f64 {
        if t >= self.lasts.0 {
            return self.lasts.1 + (t - self.lasts.0);
        }
        let Some(s) = self.stretches.iter().rfind(|s| s.from <= t) else {
            return t;
        };
        let (gone, first) = (t - s.from, s.speeds.0);
        let now = (first * first + 2.0 * s.grows * gone).max(0.0).sqrt();
        s.at + 2.0 * gone / (first + now)
    }

    /// The instant that is at `t`: the opposite of [`after`](Self::after).
    fn before(&self, t: f64) -> f64 {
        if t >= self.lasts.1 {
            return self.lasts.0 + (t - self.lasts.1);
        }
        let Some(s) = self.stretches.iter().rfind(|s| s.at <= t) else {
            return t;
        };
        let gone = t - s.at;
        s.from + gone * (s.speeds.0 + s.grows * gone / 2.0)
    }
}

/// A [`Pace`] in the time of a play.
#[derive(Clone, Debug)]
pub(super) struct Paced {
    pub(super) pace: Arc<Pace>,
    /// When it starts, in the time of what is around.
    pub(super) base: f64,
    /// How many seconds of what is around each of its own is.
    pub(super) scale: f64,
}

impl Paced {
    /// When the instant `at` is in the time of what is around.
    pub(super) fn after(&self, at: f64) -> f64 {
        self.map(at, |t| self.pace.after(t))
    }

    /// The opposite of [`after`](Self::after).
    pub(super) fn before(&self, at: f64) -> f64 {
        self.map(at, |t| self.pace.before(t))
    }

    fn map(&self, at: f64, f: impl Fn(f64) -> f64) -> f64 {
        // in a group that takes no time all is at its start
        if self.scale > 0.0 {
            self.base + f((at - self.base) / self.scale) * self.scale
        } else {
            at
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let speeds = [(0.25, 1.0), (0.5, 0.2), (0.5, 3.0), (0.8, 3.0), (1.0, 0.5)];
        let pace = Pace::new(4.0, &speeds);
        let mut last = -1.0;
        for i in 0..=1000 {
            let t = f64::from(i) * 0.004;
            let at = pace.after(t);
            assert!(at > last, "{t}");
            assert!((pace.before(at) - t).abs() < 1e-9, "{t}");
            last = at;
        }
        assert!((last - pace.seconds()).abs() < 1e-9);
        // 1 s at 1, 1 s from 1 to 0.2, 1.2 s at 3 and 0.8 s from 3 to 0.5
        let want = 1.0 + 1.0 / 0.6 + 1.2 / 3.0 + 0.8 / 1.75;
        assert!((pace.seconds() - want).abs() < 1e-6);
    }

    #[test]
    fn without_changes_it_is_the_same() {
        let pace = Pace::new(2.0, &[]);
        assert_eq!(pace.seconds(), 2.0);
        assert_eq!(pace.after(0.7), 0.7);
    }
}
