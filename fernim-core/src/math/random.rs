//! [`struct@Random`]: numbers at random that are the same each time.

use glam::Vec3;
use std::f64::consts::TAU;
use std::ops::{Bound, RangeBounds, RangeInclusive};

/// Numbers at random, that are the same each time for the same seed: so is the scene that is made
/// with them, in each render.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut random = Random(7);
/// let dots = (0..200).map(|_| {
///     let place = random.point(LEFT * 6.0 + DOWN * 3.0, RIGHT * 6.0 + UP * 3.0);
///     Dot(place).radius(random.uniform(0.02..=0.1))
/// });
/// let sky = Group(dots);
///
/// let first = Random(7).uniform(0.0..=1.0);
/// assert_eq!(first, Random(7).uniform(0.0..=1.0));
/// assert_ne!(first, Random(8).uniform(0.0..=1.0));
/// ```
///
/// Each call gives the next number, so one more call in the middle changes those that come after
/// it. Two parts of a scene that should not change each other take one each, with
/// [`split`](Self::split) or with another seed.
///
/// It is not for functions that are called for each frame, such as that of
/// [`Redraw`](struct@crate::scene::Redraw), which have to give the same for the same moment: take
/// the numbers before, and move them into the function.
///
/// They are also the same in every computer, except for the last digits of
/// [`normal`](Self::normal) and [`direction`](Self::direction).
///
/// The numbers come from [xoshiro256++](https://prng.di.unimi.it/). It is good for simulations
/// and drawings, and not for secrets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Random {
    state: [u64; 4],
}

/// Short for [`Random::new`].
#[allow(non_snake_case)]
#[must_use = "it only gives numbers when it is asked for them"]
pub fn Random(seed: u64) -> Random {
    Random::new(seed)
}

/// The next number of the sequence that spreads a seed over the whole state (SplitMix64).
fn spread(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Random {
    /// Numbers that depend only on `seed`.
    pub fn new(seed: u64) -> Self {
        let mut seed = seed;
        Self {
            state: std::array::from_fn(|_| spread(&mut seed)),
        }
    }

    /// 64 bits at random, for what has no method here.
    pub fn bits(&mut self) -> u64 {
        let s = &mut self.state;
        let out = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        out
    }

    /// From 0 to 1, without 1.
    fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number of `range`, all of them equally likely.
    ///
    /// # Panics
    ///
    /// If an end is not finite, or the first one is larger than the last one.
    #[track_caller]
    pub fn uniform(&mut self, range: RangeInclusive<f32>) -> f32 {
        let (a, b) = range.into_inner();
        assert!(
            a.is_finite() && b.is_finite() && a <= b,
            "fernim: numbers at random need a range with finite ends in order, got {a}..={b}"
        );
        let (a, b) = (f64::from(a), f64::from(b));
        (a + (b - a) * self.unit()) as f32
    }

    /// A number of the normal distribution, the bell curve: about 68% of them are at less than
    /// `deviation` from `mean`, and 95% at less than twice that.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut random = Random(1);
    /// let heights: Vec<f32> = (0..10_000).map(|_| random.normal(1.7, 0.1)).collect();
    /// let near = heights.iter().filter(|h| (**h - 1.7).abs() < 0.1).count();
    /// assert!((6600..7000).contains(&near));
    /// ```
    ///
    /// # Panics
    ///
    /// If `mean` is not finite, or `deviation` is negative or not finite.
    #[track_caller]
    pub fn normal(&mut self, mean: f32, deviation: f32) -> f32 {
        assert!(
            mean.is_finite() && deviation.is_finite() && deviation >= 0.0,
            "fernim: a normal distribution needs a finite mean and a deviation that is not \
             negative, got {mean} and {deviation}"
        );
        // Box-Muller; the second number that it could give would make the order of the calls matter
        let far = (-2.0 * (1.0 - self.unit()).ln()).sqrt();
        let z = far * (TAU * self.unit()).cos();
        (f64::from(mean) + f64::from(deviation) * z) as f32
    }

    /// A whole number of `range`, all of them equally likely: `random.integer(1..=6)` is a die.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut random = Random(3);
    /// let mut faces = [0; 6];
    /// for _ in 0..600 {
    ///     faces[random.integer(1..=6) as usize - 1] += 1;
    /// }
    /// assert!(faces.iter().all(|n| (70..130).contains(n)));
    /// ```
    ///
    /// # Panics
    ///
    /// If `range` is empty.
    #[track_caller]
    pub fn integer(&mut self, range: impl RangeBounds<i64>) -> i64 {
        let first = match range.start_bound() {
            Bound::Included(a) => i128::from(*a),
            Bound::Excluded(a) => i128::from(*a) + 1,
            Bound::Unbounded => i128::from(i64::MIN),
        };
        let last = match range.end_bound() {
            Bound::Included(b) => i128::from(*b),
            Bound::Excluded(b) => i128::from(*b) - 1,
            Bound::Unbounded => i128::from(i64::MAX),
        };
        assert!(
            first <= last,
            "fernim: a whole number at random needs a range that has some"
        );
        // up to 2^64 of them
        let count = (last - first + 1) as u128;
        (first + self.below(count) as i128) as i64
    }

    /// From 0 to `count`, without it: `count` is from 1 to 2^64.
    fn below(&mut self, count: u128) -> u128 {
        // the numbers that do not fill a whole turn would come out more often
        let whole = (1u128 << 64) / count * count;
        loop {
            let bits = u128::from(self.bits());
            if bits < whole {
                return bits % count;
            }
        }
    }

    /// Whether something with this probability happens, from 0.0, never, to 1.0, always.
    ///
    /// # Panics
    ///
    /// If `probability` is not in `[0, 1]`.
    #[track_caller]
    pub fn chance(&mut self, probability: f32) -> bool {
        assert!(
            (0.0..=1.0).contains(&probability),
            "fernim: a probability goes from 0 to 1, got {probability}"
        );
        self.unit() < f64::from(probability)
    }

    /// A point of the box between two corners, all of them equally likely.
    ///
    /// # Panics
    ///
    /// If a corner is not finite.
    #[track_caller]
    pub fn point(&mut self, corner: Vec3, opposite: Vec3) -> Vec3 {
        let (low, high) = (corner.min(opposite), corner.max(opposite));
        Vec3::new(
            self.uniform(low.x..=high.x),
            self.uniform(low.y..=high.y),
            self.uniform(low.z..=high.z),
        )
    }

    /// A direction of the XY plane, of length 1.
    pub fn direction(&mut self) -> Vec3 {
        let (sin, cos) = (TAU * self.unit()).sin_cos();
        Vec3::new(cos as f32, sin as f32, 0.0)
    }

    /// One of `items`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut random = Random(5);
    /// let color = *random.pick(&[RED, BLUE, GREEN]);
    /// assert!([RED, BLUE, GREEN].contains(&color));
    /// ```
    ///
    /// # Panics
    ///
    /// If there are none.
    #[track_caller]
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        assert!(!items.is_empty(), "fernim: there is nothing to pick from");
        &items[self.below(items.len() as u128) as usize]
    }

    /// Puts `items` in another order, all of them equally likely.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i as u128 + 1) as usize);
        }
    }

    /// Others that do not depend on how many numbers this one gives from here on.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut random = Random(7);
    /// let mut rain = random.split();
    /// let first = rain.uniform(0.0..=1.0);
    /// # let mut again = Random(7);
    /// # let mut rain = again.split();
    /// # again.uniform(0.0..=1.0);
    /// # assert_eq!(rain.uniform(0.0..=1.0), first);
    /// ```
    pub fn split(&mut self) -> Self {
        Self::new(self.bits())
    }
}
