//! Ranges and their ticks: positions, decimals and, while the range changes, opacities.
//!
//! All of it is in the places of the [`Scale`] of the axis: on a logarithmic one, the powers are at
//! the whole numbers.

use super::scale::Scale;

/// The most ticks a range can have.
const MAX_TICKS: f64 = 100_000.0;
/// Numbers of a step are hidden while neighbours are closer than this many
/// times the size of the largest one, and whole from [`FULL_GAP`] times on. With
/// the two closer together, they would come in a flash in a quick zoom.
const LEAST_GAP: f64 = 1.05;
const FULL_GAP: f64 = 1.45;
/// Below this a tick cannot be seen, nor its opacity divided out again.
pub(crate) const MIN_OPACITY: f32 = 1e-6;

/// Small ticks are whole when those of 1 and 10 are as far as this in the scene, and gone when
/// they are half as far.
const SMALL_TICKS_ROOM: f64 = 0.9;
/// How far outside the range, in powers, small ticks fade while it changes.
const SMALL_MARGIN: f64 = 0.05;

/// The range of an axis. The ticks are the multiples of `step` inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisRange {
    pub(crate) min: f64,
    pub(crate) max: f64,
    step: f64,
    /// Digits after the point needed to write `step`.
    decimals: usize,
    /// Number of ticks.
    count: f64,
}

/// The decimal number the user wrote: `0.1`, not the `f32` nearest to it.
pub(crate) fn exact(x: f32) -> f64 {
    x.to_string().parse().unwrap_or(f64::from(x))
}

fn round_to(x: f64, decimals: usize) -> f64 {
    let p = 10f64.powi(decimals as i32);
    // Adding zero turns -0 into 0.
    (x * p).round() / p + 0.0
}

/// Checks what a range needs on any axis, for one that will be known later.
///
/// # Panics
///
/// If `min >= max`, `step <= 0` or any of them is not finite.
#[track_caller]
pub(crate) fn check_range(min: f32, max: f32, step: f32) {
    assert!(
        min.is_finite() && max.is_finite() && min < max,
        "fernim: a range needs finite ends with min < max, got {min}..{max}"
    );
    assert!(
        step.is_finite() && step > 0.0,
        "fernim: the step of a range must be positive and finite, got {step}"
    );
}

impl AxisRange {
    /// # Panics
    ///
    /// If `min >= max`, `step <= 0`, any of them is not finite or there would
    /// be more than [`MAX_TICKS`] ticks.
    #[track_caller]
    pub(crate) fn new(min: f32, max: f32, step: f32) -> Self {
        check_range(min, max, step);
        let step64 = exact(step);
        // A step computed in f32, such as 0.1 + 0.2, may be off in its last digit.
        let short = |d: &usize| (round_to(step64, *d) - step64).abs() <= 1e-6 * step64;
        let mut r = Self {
            min: exact(min),
            max: exact(max),
            step: step64,
            decimals: (0..=50).find(short).unwrap_or(50),
            count: 0.0,
        };
        let (first, last) = r.indices(r.min, r.max);
        r.count = (last - first + 1.0).max(0.0);
        assert!(
            r.count <= MAX_TICKS,
            "fernim: the range {min}..{max} with step {step} has {} ticks, and the limit is \
             {MAX_TICKS}. If the axis is logarithmic, say so before giving it the range",
            r.count
        );
        r
    }

    /// The range of a logarithmic axis, from the number `min` to `max`, with a tick every `step`
    /// powers of its base.
    ///
    /// # Panics
    ///
    /// If `min >= max`, `min <= 0`, any of them is not finite or `step` is not a whole number of
    /// powers that fits in the range.
    #[track_caller]
    fn of_powers(scale: Scale, min: f32, max: f32, step: f32) -> Self {
        check_range(min, max, step);
        assert!(
            min > 0.0,
            "fernim: a logarithmic axis has no place for 0 nor for negative numbers, got \
             {min}..{max}"
        );
        let (lo, hi) = (scale.place(exact(min)), scale.place(exact(max)));
        assert!(
            step.fract() == 0.0 && f64::from(step) <= (hi - lo).max(1.0),
            "fernim: the step of a logarithmic axis is how many powers there are from a tick to \
             the next, from 1 to those of its range, got {step} for {min}..{max}"
        );
        let mut r = Self {
            min: lo,
            max: hi,
            step: step.into(),
            decimals: 0,
            count: 0.0,
        };
        let (first, last) = r.indices(lo, hi);
        r.count = (last - first + 1.0).max(0.0);
        r
    }

    /// The same range with `parts` steps for each one.
    fn divided(&self, parts: f64) -> Self {
        let mut r = Self {
            step: self.step / parts,
            // nobody writes these numbers: it is only so that they are not rounded
            decimals: self.decimals + 9,
            ..*self
        };
        let (first, last) = r.indices(r.min, r.max);
        r.count = (last - first + 1.0).max(0.0);
        r
    }

    /// Two values closer than this are the same one: the ends and the step
    /// come from `f32`.
    fn eps(&self, x: f64) -> f64 {
        (1e-6 * self.step + x.abs() * f64::from(f32::EPSILON)).min(0.01 * self.step)
    }

    /// First and last multiple of the step in `lo..=hi`, in steps.
    fn indices(&self, lo: f64, hi: f64) -> (f64, f64) {
        self.indices_by(self.step, lo, hi)
    }

    /// Like [`indices`](Self::indices), for a multiple of the step.
    fn indices_by(&self, step: f64, lo: f64, hi: f64) -> (f64, f64) {
        let first = ((lo - self.eps(lo)) / step).ceil();
        let last = ((hi + self.eps(hi)) / step).floor();
        (first, last)
    }

    /// How round `x`, one of the ticks, is: the step fits in it a multiple of
    /// 10 to this power times. 0 is the roundest.
    fn roundness(&self, x: f64) -> i32 {
        let mut k = (x / self.step).round();
        if k == 0.0 {
            return i32::MAX;
        }
        let mut n = 0;
        while k % 10.0 == 0.0 {
            k /= 10.0;
            n += 1;
        }
        n
    }

    /// Whether `x`, one of the ticks and this round, is one in five of those.
    fn is_fifth(&self, x: f64, roundness: i32) -> bool {
        (x / self.step / 10f64.powi(roundness)).round() % 5.0 == 0.0
    }

    /// Whether `x`, a tick of `of`, is a multiple of this step too. The finer
    /// range sets the tolerance: 1 is not 0, even if this step is a million.
    fn has(&self, x: f64, of: &Self) -> bool {
        let nearest = (x / self.step).round() * self.step;
        (x - nearest).abs() <= self.eps(x).min(of.eps(x))
    }

    /// Size of the largest number at the multiples of `step` in `lo..=hi`.
    ///
    /// One that is about to come in counts more and more, and wholly before it
    /// can be seen, so that the size does not jump. None is past the `stops`.
    fn largest(
        &self,
        step: f64,
        (lo, hi): (f64, f64),
        stops: (f64, f64),
        size: &mut dyn FnMut(f64, usize) -> f64,
    ) -> f64 {
        let (first, last) = (stops.0.max(lo - step), stops.1.min(hi + step));
        let (first, last) = self.indices_by(step, first, last);
        let mut largest = 0.0;
        for k in first as i64..=last as i64 {
            let value = round_to(k as f64 * step, self.decimals);
            let out = (lo - value).max(value - hi) / step;
            let counts = ((1.0 - out) / 0.75).clamp(0.0, 1.0);
            if counts > 0.0 {
                largest = f64::max(largest, counts * size(value, self.decimals));
            }
        }
        largest
    }

    /// How many steps long the range is. Short ranges count as 10, which any
    /// axis has room for.
    fn density(&self) -> f64 {
        ((self.max - self.min) / self.step).max(10.0)
    }
}

/// One tick, or one number, at some phase of a range change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tick {
    /// Its place on the axis: the number itself if this is linear.
    pub(crate) value: f64,
    pub(crate) decimals: usize,
    /// In `(0, 1]`.
    pub(crate) opacity: f32,
    /// Whether it is one of those between two powers.
    pub(crate) small: bool,
}

/// What an axis shows: a range, or a mix of several while it changes.
///
/// The ends are in between, and each range contributes its ticks with its
/// weight, so the ones that all of them have stay visible.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Span {
    scale: Scale,
    lo: f64,
    hi: f64,
    /// Weights are positive and add up to 1.
    ranges: Vec<(AxisRange, f64)>,
}

/// The part of a range in what a [`Span`] shows.
struct Share<'a> {
    range: &'a AxisRange,
    weight: f64,
    /// The part of the weight that ticks of other ranges can have, because
    /// this one has none here yet or they have just come.
    spare: f64,
    /// Only the ticks at least this [round](AxisRange::roundness) are drawn.
    least: i32,
}

/// How large numbers are along their axis, and how long that is in the same
/// units.
pub(crate) struct Room<'a> {
    pub(crate) length: f64,
    /// Size of a number with some decimals: 0 if it is left out.
    pub(crate) size: &'a mut dyn FnMut(f64, usize) -> f64,
}

/// How well the numbers of a [`Share`] fit: 1 if they all do.
struct Fit {
    all: f64,
    /// The same for the numbers at the multiples of so many steps, measured
    /// when they are needed.
    round: Vec<(f64, f64)>,
}

impl Span {
    /// Its first and last value and its step, if it is not on the way between two ranges.
    #[cfg(feature = "files")]
    pub(crate) fn as_made(&self) -> Option<(f32, f32, f32)> {
        match &self.ranges[..] {
            [(r, _)] if (r.min, r.max) == (self.lo, self.hi) => {
                let number = |place| self.scale.number(place) as f32;
                Some((number(r.min), number(r.max), r.step as f32))
            }
            _ => None,
        }
    }

    pub(crate) fn new(r: AxisRange) -> Self {
        Self {
            scale: Scale::Linear,
            lo: r.min,
            hi: r.max,
            ranges: vec![(r, 1.0)],
        }
    }

    /// The span of an axis with this scale that goes from the number `min` to `max`.
    ///
    /// # Panics
    ///
    /// Like [`AxisRange::new`] or, if it is logarithmic, like [`AxisRange::of_powers`].
    #[track_caller]
    pub(crate) fn of(scale: Scale, min: f32, max: f32, step: f32) -> Self {
        let r = match scale {
            Scale::Linear => AxisRange::new(min, max, step),
            Scale::Log(_) => AxisRange::of_powers(scale, min, max, step),
        };
        Self {
            scale,
            ..Self::new(r)
        }
    }

    /// The same numbers and step on a logarithmic axis. Those of `usual`, which nobody has
    /// chosen, go from 1 to the third power instead.
    ///
    /// # Panics
    ///
    /// Like [`AxisRange::of_powers`].
    #[track_caller]
    pub(crate) fn on_log(&self, scale: Scale, usual: &[Self]) -> Self {
        let number = |place| self.scale.number(place) as f32;
        let (min, max, step) = if usual.contains(self) {
            (1.0, scale.number(3.0) as f32, 1.0)
        } else {
            (
                number(self.lo),
                number(self.hi),
                self.ranges[0].0.step as f32,
            )
        };
        Self::of(scale, min, max, step)
    }

    pub(crate) fn scale(&self) -> Scale {
        self.scale
    }

    /// The places of its first and last number.
    pub(crate) fn ends(&self) -> (f64, f64) {
        (self.lo, self.hi)
    }

    /// Position of the place `x` along the axis, from 0 at the first end to 1.
    pub(crate) fn fraction(&self, x: f64) -> f64 {
        (x - self.lo) / (self.hi - self.lo)
    }

    /// Where along the axis another one crosses it: at 0, or at the end
    /// nearest to 0.
    pub(crate) fn crossing(&self) -> f64 {
        if self.scale.is_log() {
            return 0.0;
        }
        self.fraction(0.0).clamp(0.0, 1.0)
    }

    /// How much the crossing is at 0: 1 if 0 is in the range, 0 if it is not,
    /// and in between while a range change takes it out or brings it in.
    pub(crate) fn crosses_at_zero(&self) -> f64 {
        if self.scale.is_log() {
            return 0.0;
        }
        let eps = self.ranges.iter().map(|(r, _)| r.eps(0.0));
        // Not in a quarter of a step, as the ticks: this fade lasts all the way
        // from 0 to where the end stops. The number does not move with the
        // range, and in a frame or two it would seem to jump.
        self.presence(0.0, f64::INFINITY, eps.fold(f64::INFINITY, f64::min))
    }

    /// Whether `x` and `y` are the same place here, up to `f32` rounding.
    pub(crate) fn same(&self, x: f64, y: f64) -> bool {
        self.ranges.iter().all(|(r, _)| (x - y).abs() <= r.eps(x))
    }

    /// The span at `t` of the way to `to`: exactly `self` at 0 and `to` at 1.
    /// Outside `[0, 1]` the ends overshoot, but never meet. Between two scales there is nothing:
    /// it is `self` in the first half, and `to` in the second.
    pub(crate) fn blend(&self, to: &Self, t: f64) -> Self {
        if t == 0.0 {
            return self.clone();
        }
        if t == 1.0 {
            return to.clone();
        }
        if self.scale != to.scale {
            return if t < 0.5 { self } else { to }.clone();
        }
        let mix = |a: f64, b: f64| a + (b - a) * t;
        let (mut lo, mut hi) = (mix(self.lo, to.lo), mix(self.hi, to.hi));
        let least = (self.hi - self.lo).min(to.hi - to.lo) / 2.0;
        if hi - lo < least {
            let mid = (lo + hi) / 2.0;
            (lo, hi) = (mid - least / 2.0, mid + least / 2.0);
        }
        // Far from zero a narrow range may be lost to rounding.
        if lo >= hi {
            return if t < 0.5 { self.clone() } else { to.clone() };
        }
        let w = t.clamp(0.0, 1.0);
        let mut ranges: Vec<(AxisRange, f64)> = Vec::new();
        let old = self.ranges.iter().map(|(r, k)| (r, k * (1.0 - w)));
        let new = to.ranges.iter().map(|(r, k)| (r, k * w));
        for (r, k) in old.chain(new).filter(|(_, k)| *k > 0.0) {
            match ranges.iter_mut().find(|(q, _)| q == r) {
                Some((_, sum)) => *sum += k,
                None => ranges.push((*r, k)),
            }
        }
        Self {
            scale: self.scale,
            lo,
            hi,
            ranges,
        }
    }

    /// The `n` ticks that divide each step, without those of [`ticks`](Self::ticks). None if
    /// they are too many.
    pub(crate) fn ticks_between(&self, n: usize) -> Vec<Tick> {
        let parts = (n + 1) as f64;
        let all = self.ranges.iter().map(|(r, _)| r.count * parts);
        if n == 0 || all.fold(0.0, f64::max) > MAX_TICKS {
            return Vec::new();
        }
        let ranges = self.ranges.iter().map(|(r, w)| (r.divided(parts), *w));
        let all = Self {
            ranges: ranges.collect(),
            ..*self
        };
        let main = self.ticks();
        let mut next = 0;
        let mut out = all.ticks();
        // where a range is giving way to another, a line may be of both kinds
        out.retain_mut(|t| {
            while main.get(next).is_some_and(|m| m.value < t.value)
                && !all.same(main[next].value, t.value)
            {
                next += 1;
            }
            if let Some(m) = main.get(next).filter(|m| all.same(m.value, t.value)) {
                t.opacity -= m.opacity;
            }
            t.opacity > 1e-3
        });
        out
    }

    /// The ticks between the powers of a logarithmic axis, from left to right, if `length`, that
    /// of the axis in the scene, has room for them: those of 2, 3... 9 with base 10. With a step of
    /// several powers they are the other powers.
    pub(crate) fn small_ticks(&self, length: f64) -> Vec<Tick> {
        if !self.scale.is_log() {
            return Vec::new();
        }
        let between = self.scale.between();
        let sum: f64 = self.ranges.iter().map(|(_, w)| w).sum();
        let mut out: Vec<Tick> = Vec::new();
        for (r, w) in &self.ranges {
            // whole powers are farther apart than 9 and 10
            let full = if r.step > 1.0 {
                SMALL_TICKS_ROOM / 6.0
            } else {
                SMALL_TICKS_ROOM
            };
            let power = length / (self.hi - self.lo);
            let room = (2.0 * power / full - 1.0).clamp(0.0, 1.0);
            if room == 0.0 {
                continue;
            }
            let (first, last) = (
                (self.lo - 1.0).floor() as i64,
                (self.hi + 1.0).ceil() as i64,
            );
            for k in first..=last {
                let k = k as f64;
                let places: Vec<f64> = if r.step == 1.0 {
                    between.iter().map(|b| k + b).collect()
                } else if k % r.step != 0.0 {
                    vec![k]
                } else {
                    Vec::new()
                };
                for value in places {
                    let present = self.presence(value, SMALL_MARGIN, r.eps(value));
                    let opacity = (w / sum * room * present) as f32;
                    match out.iter_mut().find(|t| t.value == value) {
                        Some(t) => t.opacity = (t.opacity + opacity).min(1.0),
                        None => out.push(Tick {
                            value,
                            decimals: 0,
                            opacity,
                            small: true,
                        }),
                    }
                }
            }
        }
        out.retain(|t| t.opacity > MIN_OPACITY);
        out.sort_by(|a, b| a.value.total_cmp(&b.value));
        out
    }

    /// The ticks, from left to right.
    pub(crate) fn ticks(&self) -> Vec<Tick> {
        self.collect(None)
    }

    /// Like [`ticks`](Self::ticks), for the numbers. A value that two ranges
    /// write with different decimals has one text at a time: the old one is
    /// gone when both weigh the same, and then the new one appears.
    ///
    /// Numbers need more room than ticks. While those of a range do not fit,
    /// its weight goes to the numbers of the others. If those have none here
    /// yet, the round ones that fit stay.
    pub(crate) fn numbers(&self, mut room: Room) -> Vec<Tick> {
        self.collect(Some(&mut room))
    }

    fn collect(&self, mut texts: Option<&mut Room>) -> Vec<Tick> {
        let ranges = self.shares();
        let mut fits: Vec<Fit> = Vec::new();
        if let Some(room) = &mut texts {
            let fit = |s: &Share| Fit {
                all: self.fit(s, 1.0, room),
                round: Vec::new(),
            };
            fits = ranges.iter().map(fit).collect();
        }
        let mut out = Vec::new();
        for (
            i,
            &Share {
                range: r, least, ..
            },
        ) in ranges.iter().enumerate()
        {
            let step = r.step * 10f64.powi(least);
            let margin = r.step / 4.0;
            let (first, last) = r.indices_by(step, self.lo - margin, self.hi + margin);
            for k in first as i64..=last as i64 {
                let value = round_to(k as f64 * step, r.decimals);
                let has = |q: &AxisRange| std::ptr::eq(q, r) || q.has(value, r);
                let drawn = |s: &Share| {
                    has(s.range) && (s.least == 0 || s.range.roundness(value) >= s.least)
                };
                if ranges[..i].iter().any(drawn) {
                    continue; // it came with that range
                }
                let sharing = || ranges.iter().filter(|s| has(s.range));
                let mut total: f64 = sharing().map(|s| s.weight).sum();
                let others = ranges.iter().filter(|s| !has(s.range));
                let spare: f64 = others.map(|s| s.spare).sum();
                // The spare weight goes to the range with more room for it.
                let mut extra = (0.0, None);
                if spare > 0.0 {
                    for (i, s) in ranges.iter().enumerate().filter(|(_, s)| has(s.range)) {
                        let e = spare * self.room(s.range, s.range.roundness(value));
                        if e > extra.0 {
                            extra = (e, Some(i));
                        }
                    }
                }
                total += extra.0;
                let (mut decimals, mut weight) = (r.decimals, total);
                if let Some(room) = &mut texts {
                    // What each range that has the value gives to its text.
                    let mut given: Vec<(usize, f64)> = Vec::new();
                    for (i, s) in ranges.iter().enumerate() {
                        if has(s.range) {
                            given.push((i, self.given(&ranges, &fits, i)));
                        }
                    }
                    let whole: f64 = given.iter().map(|g| g.1).sum();
                    // If that is less than the tick has, the value is a number
                    // that does not fit with its neighbours. It may do so with
                    // those as round as itself.
                    let missing = (total - whole).max(0.0);
                    if missing > 1e-9 {
                        let own = total - extra.0;
                        let from_spare = missing.min(extra.0);
                        for (i, g) in &mut given {
                            let (s, fit) = (&ranges[*i], &mut fits[*i]);
                            let round = s.range.roundness(value);
                            let part = (missing - from_spare) * s.weight;
                            if part > 0.0 {
                                *g += part / own * self.fit_round(s, fit, round, 1.0, room);
                            }
                            // Nothing else is in view then, so if they do not
                            // fit, every fifth one stays.
                            if from_spare > 0.0 && extra.1 == Some(*i) {
                                let fifth = s.range.is_fifth(value, round);
                                let every = if fifth { 5.0 } else { 1.0 };
                                let fit = self.fit_round(s, fit, round, every, room);
                                *g += from_spare
                                    * fit
                                    * self.clear_of_others(value, r, &ranges, room);
                            }
                        }
                    }
                    let all: f64 = given.iter().map(|g| g.1).sum();
                    let share = |d: usize| -> f64 {
                        let alike = given.iter().filter(|g| ranges[g.0].range.decimals == d);
                        alike.map(|g| g.1).sum()
                    };
                    let shares = sharing().map(|s| (s.range.decimals, share(s.range.decimals)));
                    let main = shares.max_by(|a, b| a.1.total_cmp(&b.1));
                    let (d, share) = main.expect("`r` has it");
                    (decimals, weight) = (d, 2.0 * share - all);
                }
                let opacity = (weight * self.presence_of(value, r)) as f32;
                if opacity > MIN_OPACITY {
                    out.push(Tick {
                        value,
                        decimals,
                        opacity,
                        small: false,
                    });
                }
            }
        }
        if ranges.len() > 1 {
            out.sort_by(|a, b| a.value.total_cmp(&b.value));
        }
        out
    }

    /// The ranges with ticks to draw now.
    ///
    /// The weights add up to 1. A range whose ticks are far more crowded here
    /// than in itself loses its weight to the others, so that a zoom does not
    /// pile up numbers.
    ///
    /// The weight is spare if its range has no tick here yet: from `5..15` to
    /// `5..10005` with step 1000, the first one takes a while to come. Ticks
    /// of the other range make up for it, only the round ones if there is no
    /// room for all, and leave little by little once it is in.
    fn shares(&self) -> Vec<Share<'_>> {
        let mut shares: Vec<Share> = Vec::new();
        for (range, w) in &self.ranges {
            shares.push(Share {
                range,
                weight: w * self.room(range, 0),
                spare: 0.0,
                least: 0,
            });
        }
        let sum: f64 = shares.iter().map(|s| s.weight).sum();
        if sum == 0.0 {
            // Only if a rate overshoots wildly.
            return Vec::new();
        }
        for s in shares.iter_mut().filter(|s| s.weight > 0.0) {
            s.weight /= sum;
            s.spare = s.weight * (1.0 - self.settled(s.range));
        }
        if shares.iter().any(|s| s.spare > 0.0) {
            for s in shares.iter_mut().filter(|s| s.weight == 0.0) {
                while self.room(s.range, s.least) == 0.0 {
                    s.least += 1;
                }
            }
        } else {
            shares.retain(|s| s.weight > 0.0);
        }
        shares
    }

    /// Whether the ticks of `r` that are at least this
    /// [round](AxisRange::roundness) fit here: 1 if they are up to 2.5 times
    /// as dense as all of them are in `r` itself, 0 from 4 times on.
    fn room(&self, r: &AxisRange, roundness: i32) -> f64 {
        let own = r.density();
        let gone = ((MAX_TICKS + 2.0) / own).min(4.0);
        let full = (1.0 + gone) / 2.0;
        let now = (self.hi - self.lo) / r.step / own / 10f64.powi(roundness);
        ((gone - now) / (gone - full)).clamp(0.0, 1.0)
    }

    /// The weight that the numbers of `ranges[i]` have: its own and what the
    /// others leave because theirs do not fit.
    fn given(&self, ranges: &[Share], fits: &[Fit], i: usize) -> f64 {
        let own = ranges[i].weight;
        let left = ranges.iter().zip(fits).enumerate().filter(|(j, _)| *j != i);
        let left = left.map(|(_, (s, fit))| {
            let others = 1.0 - s.weight;
            if own > 0.0 && others > 0.0 {
                s.weight * (1.0 - fit.all) * (own / others).min(1.0)
            } else {
                0.0
            }
        });
        // What is about to run out of room even for its ticks takes nothing.
        let taken = left.sum::<f64>() * self.room(ranges[i].range, 0);
        (own + taken) * fits[i].all
    }

    /// Whether the numbers of `s` at the multiples of `every` steps fit along
    /// the axis: 1 if there is some space between them and 0 if they nearly
    /// touch.
    ///
    /// All of them, one every step, always fit in their own range, even if they
    /// overlap there, because that is what it was asked to show.
    fn fit(&self, s: &Share, every: f64, room: &mut Room) -> f64 {
        let all = every == 1.0;
        if self.ranges.len() == 1 || (all && s.weight == 0.0) {
            return 1.0;
        }
        let r = s.range;
        let step = r.step * every;
        // How crowded they are: 1 if the largest ones touch.
        let crowded = |lo: f64, hi: f64, room: &mut Room| {
            r.largest(step, (lo, hi), self.stops(), room.size) * (hi - lo) / (room.length * step)
        };
        let mut full = 1.0 / FULL_GAP;
        if all {
            full = full.max(crowded(r.min, r.max, room));
        }
        roomy(crowded(self.lo, self.hi, room), full)
    }

    /// The lowest and the highest value of the ranges.
    fn stops(&self) -> (f64, f64) {
        let ends = self.ranges.iter().map(|(r, _)| (r.min, r.max));
        ends.fold((f64::MAX, f64::MIN), |(lo, hi), (min, max)| {
            (lo.min(min), hi.max(max))
        })
    }

    /// [`fit`](Self::fit) for the numbers this [round](AxisRange::roundness),
    /// or for one of `every` so many of them.
    fn fit_round(
        &self,
        s: &Share,
        fit: &mut Fit,
        roundness: i32,
        every: f64,
        room: &mut Room,
    ) -> f64 {
        if roundness == i32::MAX {
            return 1.0; // 0 is alone
        }
        let every = every * 10f64.powi(roundness);
        if every == 1.0 {
            return fit.all;
        }
        if let Some((_, known)) = fit.round.iter().find(|(n, _)| *n == every) {
            return *known;
        }
        let new = self.fit(s, every, room);
        fit.round.push((every, new));
        new
    }

    /// Whether `x`, a tick of `r`, has room beside the numbers of the ranges
    /// that do not have it.
    fn clear_of_others(&self, x: f64, r: &AxisRange, ranges: &[Share], room: &mut Room) -> f64 {
        let mut clear: f64 = 1.0;
        for s in ranges.iter().filter(|s| s.weight > 0.0) {
            let q = s.range;
            if q.count == 0.0 || q.has(x, r) {
                continue;
            }
            let below = (x / q.step).floor();
            for k in [below, below + 1.0] {
                let other = round_to(k * q.step, q.decimals);
                let (lo, hi) = self.stops();
                if other < lo - q.eps(other) || other > hi + q.eps(other) {
                    continue; // it never comes in
                }
                let size = ((room.size)(x, r.decimals) + (room.size)(other, q.decimals)) / 2.0;
                let apart = (other - x).abs() * room.length / (self.hi - self.lo);
                clear = clear.min(roomy(size / apart, 1.0 / FULL_GAP));
            }
        }
        clear
    }

    /// How far inside the span `r` has a tick: 0 if they are all out, and 1
    /// if one is two steps from both ends, or as far as it gets in `r`. Also 1
    /// if `r` has no ticks at all, and then they are not missed.
    fn settled(&self, r: &AxisRange) -> f64 {
        if r.count == 0.0 {
            return 1.0;
        }
        // A window as long as `r` always has a tick this far from its ends. If
        // `r` is shorter than 1.5 steps it may not have one, but `depth` asks
        // for no more than what the tick has in `r` itself.
        let inner = ((r.max - r.min) / r.step - 1.0) / 2.0;
        let reach = inner.clamp(0.25, 2.0) * r.step;
        let margin = r.step / 4.0;
        let (first, last) = r.indices(self.lo - margin, self.hi + margin);
        // If there are more than these, one of them is far enough from both.
        let ticks = (0..6).map(|i| first + f64::from(i));
        let depths = ticks.take_while(|k| *k <= last).map(|k| {
            let x = round_to(k * r.step, r.decimals);
            let (margin, eps) = self.margin_of(x, r);
            let his = self.ranges.iter().map(|(r, _)| r.max);
            let los = self.ranges.iter().map(|(r, _)| -r.min);
            depth(x, self.hi, his, (margin, eps), reach)
                * depth(-x, -self.lo, los, (margin, eps), reach)
        });
        depths.fold(0.0, f64::max)
    }

    /// The [`presence`](Self::presence) of `x`, a tick of `r`.
    fn presence_of(&self, x: f64, r: &AxisRange) -> f64 {
        let (margin, eps) = self.margin_of(x, r);
        self.presence(x, margin, eps)
    }

    /// Margin and tolerance for `x`, a tick of `r`: those of the finest step
    /// that has it, even if that one has no weight left. They must not change
    /// halfway through a fade.
    fn margin_of(&self, x: f64, r: &AxisRange) -> (f64, f64) {
        let ranges = self.ranges.iter().map(|(q, _)| q);
        let sharing = ranges.filter(|q| q.has(x, r));
        let (step, eps) = sharing.fold((r.step, r.eps(x)), |(step, eps), q| {
            (step.min(q.step), eps.min(q.eps(x)))
        });
        (step / 4.0, eps)
    }

    /// How present a tick at `x` is because of the ends of the span.
    fn presence(&self, x: f64, margin: f64, eps: f64) -> f64 {
        let his = self.ranges.iter().map(|(r, _)| r.max);
        let los = self.ranges.iter().map(|(r, _)| -r.min);
        beside_end(x, self.hi, his, margin, eps) * beside_end(-x, -self.lo, los, margin, eps)
    }
}

/// 1 for numbers up to this `full`, and 0 when they are so much more crowded
/// that they nearly touch.
fn roomy(crowded: f64, full: f64) -> f64 {
    let gone = full * FULL_GAP / LEAST_GAP;
    ((gone - crowded) / (gone - full)).clamp(0.0, 1.0)
}

/// Opacity of a tick at `x` next to an upper end that is now at `end` and
/// travels between `stops`.
///
/// A tick that the end will reach fades in just before, while the end covers
/// the last `margin`, and fades out the same way behind it. If the end stops
/// closer than that, the fade is shorter, so that it is 0 at the stop. This
/// way nothing jumps, not even at the first and last frame. With an infinite
/// margin the fade always goes from the stop to `x`.
fn beside_end(
    x: f64,
    end: f64,
    stops: impl Iterator<Item = f64> + Clone,
    margin: f64,
    eps: f64,
) -> f64 {
    if margin.is_finite() && x > stops.clone().fold(f64::MIN, f64::max) + eps {
        // Only an overshooting rate gets here.
        return ((end - x) / margin).clamp(0.0, 1.0);
    }
    if x <= end + eps {
        return 1.0;
    }
    (1.0 - (x - end) / fade_before(x, stops, margin, eps)).clamp(0.0, 1.0)
}

/// How far from `x` the end is when a tick there starts to appear.
fn fade_before(x: f64, stops: impl Iterator<Item = f64>, margin: f64, eps: f64) -> f64 {
    let short_of_x = stops.filter(|s| x > s + eps).map(|s| x - s);
    short_of_x.fold(margin, f64::min)
}

/// How far past `x` an upper end is, from 0 when the tick there starts to
/// appear to 1 when the end is at `reach` from it, or at the first stop if that
/// is closer.
fn depth(
    x: f64,
    end: f64,
    stops: impl Iterator<Item = f64> + Clone,
    (margin, eps): (f64, f64),
    reach: f64,
) -> f64 {
    let fade = fade_before(x, stops.clone(), margin, eps);
    let past_x = stops.filter(|s| x <= s + eps).map(|s| s - x);
    let reach = past_x.fold(reach, f64::min);
    ((end - x + fade) / (reach + fade)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(min: f32, max: f32, step: f32) -> Span {
        Span::new(AxisRange::new(min, max, step))
    }

    fn values(s: &Span) -> Vec<f64> {
        s.ticks().iter().map(|t| t.value).collect()
    }

    #[test]
    fn values_are_exact_decimals() {
        let expected = [-0.8, -0.4, 0.0, 0.4, 0.8, 1.2, 1.6, 2.0, 2.4];
        assert_eq!(values(&span(-1.0, 2.5, 0.4)), expected);
        assert_eq!(values(&span(0.0, 1000.0, 0.1))[3], 0.3);
    }

    #[test]
    fn decimals_of_the_step() {
        let decimals = |step| AxisRange::new(0.0, step * 10.0, step).decimals;
        for (step, d) in [
            (100.0, 0),
            (1.0, 0),
            (2.5, 1),
            (0.5, 1),
            (0.25, 2),
            (0.1 + 0.2, 1),
            (1e-7, 7),
            (1e30, 0),
        ] {
            assert_eq!(decimals(step), d, "step {step}");
        }
    }

    #[test]
    fn blend_is_exact_at_both_ends() {
        let (a, b) = (span(-0.1, 0.7, 0.1), span(0.3, 1.9, 0.3));
        assert_eq!(a.blend(&b, 0.0), a);
        assert_eq!(a.blend(&b, 1.0), b);
        assert_eq!(a.blend(&a, 0.3).ranges, a.ranges);
    }

    #[test]
    fn a_tick_enters_as_the_end_gets_to_it() {
        let (a, b) = (span(0.0, 10.0, 5.0), span(0.0, 20.0, 5.0));
        let at = |hi: f64| {
            let s = a.blend(&b, (hi - 10.0) / 10.0);
            s.ticks()
                .iter()
                .find(|t| t.value == 15.0)
                .map(|t| t.opacity)
        };
        assert_eq!(at(13.7), None);
        assert_eq!(at(14.375), Some(0.5));
        assert_eq!(at(15.0), Some(1.0));
        assert_eq!(at(18.0), Some(1.0));
    }

    #[test]
    fn a_tick_just_past_a_stop_starts_at_zero() {
        // 10 is only 0.1 past the first end, less than a quarter of the step
        let (a, b) = (span(0.0, 9.9, 1.0), span(0.0, 20.0, 1.0));
        let first = |t: f64| {
            let ticks = a.blend(&b, t).ticks();
            ticks.iter().find(|t| t.value == 10.0).map(|t| t.opacity)
        };
        assert!(first(1e-4).unwrap() < 0.02);
        assert_eq!(first(0.02), Some(1.0));
    }

    #[test]
    fn far_ranges_do_not_collapse() {
        let (a, b) = (span(0.0, 1e-5, 1e-6), span(1e20, 2e20, 1e19));
        for i in -5..=15 {
            let s = a.blend(&b, f64::from(i) / 10.0);
            assert!(s.lo < s.hi);
            assert!(s.ticks().len() < 5000);
        }
    }

    #[test]
    fn a_crowded_step_leaves_its_weight_to_the_other() {
        let (a, b) = (span(0.0, 10.0, 1.0), span(0.0, 40_000.0, 2.0));
        let ticks = a.blend(&b, 0.5).ticks();
        assert!(
            ticks
                .iter()
                .all(|t| t.value % 2.0 == 0.0 && t.opacity == 1.0)
        );
        assert_eq!(ticks.len(), 10_003);
    }

    #[test]
    fn crowding_is_relative_to_the_own_range() {
        let (a, b) = (span(0.0, 10.0, 1.0), span(0.0, 100.0, 10.0));
        let weight = |hi: f64| {
            let s = a.blend(&b, (hi - 10.0) / 90.0);
            let shares = s.shares();
            shares
                .iter()
                .find(|s| s.range.step == 1.0)
                .map(|s| s.weight)
        };
        assert!((weight(24.0).unwrap() - (1.0 - 14.0 / 90.0)).abs() < 1e-9);
        assert!(weight(39.0).unwrap() < 0.2);
        assert_eq!(weight(41.0), None);
        // the densest range allowed is whole in its own place
        let full = span(0.5, 100_000.9, 1.0);
        let ticks = full.ticks();
        assert_eq!(ticks.len(), 100_000);
        assert!(ticks.iter().all(|t| t.opacity == 1.0));
        let twice = full.blend(&span(0.0, 200_000.0, 10.0), 0.5).ticks();
        assert!(twice.len() < 20_000);
    }

    #[test]
    fn crossing_at_zero_or_at_the_nearest_end() {
        let at = |min, max| {
            let s = span(min, max, 1.0);
            (s.crossing(), s.crosses_at_zero())
        };
        assert_eq!(at(-1.0, 3.0), (0.25, 1.0));
        assert_eq!(at(0.0, 3.0), (0.0, 1.0));
        assert_eq!(at(2.0, 5.0), (0.0, 0.0));
        assert_eq!(at(-5.0, -0.1), (1.0, 0.0));
        // 0 leaves the range at a third of the way
        let s = |t| span(-1.0, 1.0, 1.0).blend(&span(2.0, 5.0, 1.0), t);
        assert_eq!(s(0.3).crosses_at_zero(), 1.0);
        // and the way from there to the stop, 2, is a quarter done
        assert!((s(0.5).crosses_at_zero() - 0.75).abs() < 1e-9);
    }

    /// How wide a number is, with 0.13 for each character.
    fn width(v: f64, d: usize) -> f64 {
        0.13 * format!("{v:.d$}").len() as f64
    }

    /// The numbers on an axis of this length.
    fn digits(s: &Span, length: f64) -> Vec<Tick> {
        let size = &mut width;
        s.numbers(Room { length, size })
    }

    /// Zooms out, far apart in scale, with and without a 0.
    const ZOOMS: [[(f32, f32, f32); 2]; 9] = [
        [(0.0, 10.0, 1.0), (0.0, 100.0, 10.0)],
        [(0.0, 10.0, 1.0), (0.0, 500.0, 50.0)],
        [(0.0, 10.0, 1.0), (0.0, 450.0, 45.0)],
        [(5.0, 15.0, 1.0), (5.0, 505.0, 50.0)],
        [(5.0, 15.0, 1.0), (5.0, 10_005.0, 1000.0)],
        [(-17.0, -12.0, 0.5), (-9012.0, -12.0, 700.0)],
        [(3.0, 7.0, 2.0), (1.0, 2000.0, 300.0)],
        [(-1.0, 1.0, 0.5), (-300.0, 200.0, 100.0)],
        [(1e4, 1.001e4, 1.0), (1.0, 2e5, 3e4)],
    ];

    /// Both directions of each zoom.
    fn zooms() -> impl Iterator<Item = [Span; 2]> {
        both_ways(ZOOMS.into_iter())
    }

    fn both_ways(
        zooms: impl Iterator<Item = [(f32, f32, f32); 2]>,
    ) -> impl Iterator<Item = [Span; 2]> {
        zooms.flat_map(|z| {
            let [a, b] = z.map(|r| span(r.0, r.1, r.2));
            [[a.clone(), b.clone()], [b, a]]
        })
    }

    /// The largest change of opacity from `a` to `b`, and of which tick.
    fn largest_change(a: &[Tick], b: &[Tick]) -> (f32, f64) {
        let opacity = |ticks: &[Tick], of: &Tick| {
            let same = |t: &&Tick| t.value == of.value && t.decimals == of.decimals;
            ticks.iter().find(same).map_or(0.0, |t| t.opacity)
        };
        let change = |t: &Tick| ((opacity(a, t) - opacity(b, t)).abs(), t.value);
        let all = a.iter().chain(b).map(change);
        all.fold((0.0, 0.0), |m, c| if c.0 > m.0 { c } else { m })
    }

    #[test]
    fn no_tick_jumps_in_a_zoom() {
        for [a, b] in zooms() {
            for texts in [false, true] {
                let at = |t: f64| {
                    let s = a.blend(&b, t);
                    let mut ticks = if texts { digits(&s, 12.0) } else { s.ticks() };
                    if !texts {
                        // these only matter for the texts
                        ticks.iter_mut().for_each(|t| t.decimals = 0);
                    }
                    ticks
                };
                for i in 0..500 {
                    let (mut t0, mut t1) = (f64::from(i) / 500.0, f64::from(i + 1) / 500.0);
                    if largest_change(&at(t0), &at(t1)).0 < 0.1 {
                        continue;
                    }
                    // A steep fade gets smaller in a shorter time; a jump does not.
                    while t1 - t0 > 1e-11 {
                        let mid = (t0 + t1) / 2.0;
                        let halves = [(t0, mid), (mid, t1)];
                        let change = |h: &(f64, f64)| largest_change(&at(h.0), &at(h.1)).0;
                        (t0, t1) = if change(&halves[0]) > change(&halves[1]) {
                            halves[0]
                        } else {
                            halves[1]
                        };
                    }
                    let (change, value) = largest_change(&at(t0), &at(t1));
                    assert!(
                        change < 0.05,
                        "{:?} to {:?}: {value} jumps by {change} at {t0}",
                        a.ends(),
                        b.ends()
                    );
                }
            }
        }
    }

    #[test]
    fn a_zoom_always_shows_a_few_ticks() {
        for [a, b] in zooms() {
            for i in 0..=5000 {
                let s = a.blend(&b, f64::from(i) / 5000.0);
                let ticks = s.ticks();
                let clear = ticks.iter().filter(|t| t.opacity >= 0.4).count();
                assert!((1..=41).contains(&clear), "{:?}: {clear} ticks", s.ends());
                assert!(ticks.len() <= 60, "{:?}: {} ticks", s.ends(), ticks.len());
            }
        }
    }

    #[test]
    fn numbers_in_a_zoom_never_overlap_nor_go_all_at_once() {
        for ([a, b], length) in zooms().flat_map(|z| [(z.clone(), 12.0), (z, 5.0)]) {
            // between two numbers in a frame, or infinite
            let gap = |s: &Span| {
                let mut clear = digits(s, length);
                clear.retain(|t| t.opacity > 0.1);
                let half = |t: &Tick| width(t.value, t.decimals) / 2.0;
                let gaps = clear.windows(2).map(|w| {
                    let apart = (w[1].value - w[0].value) * length / (s.hi - s.lo);
                    apart - half(&w[0]) - half(&w[1])
                });
                gaps.fold(f64::INFINITY, f64::min)
            };
            let fit_at_rest = gap(&a) > 0.0 && gap(&b) > 0.0;
            for i in 0..=2000 {
                let s = a.blend(&b, f64::from(i) / 2000.0);
                let numbers = digits(&s, length);
                let best = numbers.iter().map(|t| t.opacity).fold(0.0, f32::max);
                assert!(best > 0.45, "{:?} of {length}: only {best}", s.ends());
                let gap = gap(&s);
                assert!(
                    !fit_at_rest || gap > 0.0,
                    "{:?} of {length}: they overlap by {}",
                    s.ends(),
                    -gap
                );
            }
        }
    }

    /// Whether the numbers of `r` this round, and their ticks, are whole in `s`.
    fn has_room(s: &Span, r: &AxisRange, roundness: i32) -> bool {
        let (range, weight) = (r, 0.0);
        let share = Share {
            range,
            weight,
            spare: 0.0,
            least: 0,
        };
        let (length, size) = (12.0, &mut width);
        let fit = s.fit(&share, 10f64.powi(roundness), &mut Room { length, size });
        fit == 1.0 && s.room(r, roundness) == 1.0
    }

    #[test]
    fn round_numbers_leave_little_by_little_in_a_zoom() {
        // with only one or two ticks in the wide range, too
        let few = [
            [(5.0, 15.0, 1.0), (5.0, 25.0, 20.0)],
            [(5.0, 15.0, 1.0), (5.0, 1205.0, 1000.0)],
        ];
        // With a 0 the wide step has a tick from the start, and the old numbers
        // leave when there is no more room for them.
        let without_zero = |z: &[(f32, f32, f32); 2]| z.iter().all(|r| r.0 * r.1 > 0.0);
        let zooms = ZOOMS.into_iter().filter(without_zero).chain(few);
        for [a, b] in both_ways(zooms) {
            let steps = [a.ranges[0].0, b.ranges[0].0];
            let fine = steps[usize::from(steps[1].step < steps[0].step)];
            // one second at 60 fps
            let at = |i: u8| a.blend(&b, crate::math::rate::smooth(f32::from(i) / 60.0).into());
            for i in 0..60 {
                let frames = [at(i), at(i + 1)];
                // Those near an end, or without room, have fades of their own.
                let numbers = |s: &Span| {
                    let mut ticks = digits(s, 12.0);
                    ticks.retain(|t| {
                        let inside = |s: &Span| (s.lo..=s.hi).contains(&t.value);
                        let round = fine.has(t.value, &fine).then(|| fine.roundness(t.value));
                        let fits = |n| n > 0 && frames.iter().all(|s| has_room(s, &fine, n));
                        frames.iter().all(inside) && round.is_some_and(fits)
                    });
                    ticks
                };
                let (change, value) = largest_change(&numbers(&frames[0]), &numbers(&frames[1]));
                assert!(
                    change < 0.2,
                    "{:?} to {:?}: {value} changes by {change} in frame {i}",
                    a.ends(),
                    b.ends()
                );
            }
        }
    }

    #[test]
    fn few_ticks_on_the_move_do_not_flicker() {
        // Both ranges have a tick well inside all the way, so none is spare.
        let (a, b) = (span(1.0, 11.0, 5.0), span(101.0, 111.0, 4.0));
        for i in 0..=1000 {
            let s = a.blend(&b, f64::from(i) / 1000.0);
            for t in s
                .ticks()
                .iter()
                .filter(|t| (s.lo..=s.hi).contains(&t.value))
            {
                let has = |(r, _): &&(AxisRange, f64)| r.has(t.value, r);
                let weight: f64 = s.ranges.iter().filter(has).map(|(_, w)| w).sum();
                assert!((f64::from(t.opacity) - weight).abs() < 1e-6, "{t:?} at {i}");
            }
        }
    }

    #[test]
    fn a_range_without_ticks_does_not_hold_the_others() {
        // 1..2 has no multiple of 5, so the ticks have to be gone at the end
        let s = span(0.0, 10.0, 1.0).blend(&span(1.1, 1.9, 5.0), 0.9);
        assert!(s.ticks().iter().all(|t| t.opacity <= 0.11));
    }

    #[test]
    fn a_wild_overshoot_draws_nothing() {
        let s = span(0.0, 10.0, 1.0).blend(&span(0.0, 20.0, 1.0), 1e6);
        assert!(s.ticks().is_empty());
    }
}
