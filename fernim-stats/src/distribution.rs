//! [`Distribution`]: how likely each number is.

use crate::special::{beta_part, gamma_part, gamma_parts, ln_gamma};
use fernim_core::math::random::Random;
use std::f64::consts::{PI, TAU};

/// How likely each number is: one of [`Normal`], [`Uniform`], [`Exponential`], [`Gamma`],
/// [`Beta`], [`ChiSquared`], [`StudentT`], [`FisherF`], [`Binomial`] and [`Poisson`].
///
/// ```
/// use fernim_stats::{Binomial, Normal};
///
/// let height = Normal(170.0, 8.0);
/// assert!((height.quantile(0.975) - 185.68).abs() < 0.01);
/// assert!((height.between(162.0, 178.0) - 0.6827).abs() < 1e-4);
///
/// let heads = Binomial(10, 0.5);
/// assert!((heads.density(5.0) - 0.2461).abs() < 1e-4);
/// assert_eq!((heads.mean(), heads.variance()), (5.0, 2.5));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distribution(Kind);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Uniform(f64, f64),
    Normal(f64, f64),
    /// The shape, and how fast it falls.
    Gamma(f64, f64),
    Beta(f64, f64),
    StudentT(f64),
    FisherF(f64, f64),
    Binomial(u32, f64),
    Poisson(f64),
}

#[track_caller]
fn positive(what: &str, x: f64) {
    assert!(
        x.is_finite() && x > 0.0,
        "fernim: {what} must be positive and finite, got {x}"
    );
}

/// The bell of Gauss, with this mean and this standard deviation.
///
/// # Panics
///
/// If the mean is not finite, or the deviation is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Normal(mean: f64, deviation: f64) -> Distribution {
    assert!(
        mean.is_finite(),
        "fernim: a mean must be finite, got {mean}"
    );
    positive("a standard deviation", deviation);
    Distribution(Kind::Normal(mean, deviation))
}

/// Any number between two as likely as the others.
///
/// # Panics
///
/// If they are not finite, or the second one is not larger.
#[allow(non_snake_case)]
#[track_caller]
pub fn Uniform(from: f64, to: f64) -> Distribution {
    assert!(
        from.is_finite() && to.is_finite() && from < to,
        "fernim: a uniform distribution goes from a number to a larger one, got {from} and {to}"
    );
    Distribution(Kind::Uniform(from, to))
}

/// How long it takes until something happens that happens `rate` times in a unit of time.
///
/// # Panics
///
/// If `rate` is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Exponential(rate: f64) -> Distribution {
    Gamma(1.0, rate)
}

/// How long it takes until it happens `shape` times, which may not be a whole number. Its mean is
/// `shape / rate`.
///
/// # Panics
///
/// If one is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Gamma(shape: f64, rate: f64) -> Distribution {
    positive("a shape", shape);
    positive("a rate", rate);
    Distribution(Kind::Gamma(shape, rate))
}

/// The sum of the squares of as many normal numbers as `freedom` says.
///
/// # Panics
///
/// If `freedom` is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn ChiSquared(freedom: f64) -> Distribution {
    Gamma(freedom / 2.0, 0.5)
}

/// A number from 0 to 1, such as a probability after `a - 1` times yes and `b - 1` times no.
///
/// # Panics
///
/// If one is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Beta(a: f64, b: f64) -> Distribution {
    positive("the first number of a beta distribution", a);
    positive("the second number of a beta distribution", b);
    Distribution(Kind::Beta(a, b))
}

/// The distribution of Student, with this many degrees of freedom: as the normal one, with more
/// numbers far away.
///
/// # Panics
///
/// If `freedom` is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn StudentT(freedom: f64) -> Distribution {
    positive("the degrees of freedom", freedom);
    Distribution(Kind::StudentT(freedom))
}

/// The distribution of Fisher: how many times larger the variance of some normal numbers comes out
/// than that of others, if both are the same, with the degrees of freedom of each one.
///
/// # Panics
///
/// If one is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn FisherF(above: f64, below: f64) -> Distribution {
    positive("the degrees of freedom", above);
    positive("the degrees of freedom", below);
    Distribution(Kind::FisherF(above, below))
}

/// How many times out of `n` it is yes, if each time it is with this `probability`.
///
/// # Panics
///
/// If `probability` is not from 0 to 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn Binomial(n: u32, probability: f64) -> Distribution {
    assert!(
        (0.0..=1.0).contains(&probability),
        "fernim: a probability goes from 0 to 1, got {probability}"
    );
    Distribution(Kind::Binomial(n, probability))
}

/// How many times something happens that happens `mean` times on average, each one on its own.
///
/// # Panics
///
/// If `mean` is not positive and finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Poisson(mean: f64) -> Distribution {
    positive("the mean of a Poisson distribution", mean);
    Distribution(Kind::Poisson(mean))
}

impl Distribution {
    /// Whether it only gives whole numbers, as [`Binomial`] and [`Poisson`].
    pub fn is_discrete(&self) -> bool {
        matches!(self.0, Kind::Binomial(..) | Kind::Poisson(_))
    }

    /// The density at `x`. If it [is discrete](Self::is_discrete), how likely `x` is, which is 0
    /// if it is not a whole number.
    pub fn density(&self, x: f64) -> f64 {
        // 0 times the logarithm of 0 is 0 here
        let times_ln = |k: f64, x: f64| if k == 0.0 { 0.0 } else { k * x.ln() };
        match self.0 {
            _ if x.is_nan() => f64::NAN,
            Kind::Uniform(a, b) => f64::from(u8::from((a..=b).contains(&x))) / (b - a),
            Kind::Normal(mean, deviation) => {
                let z = (x - mean) / deviation;
                (-z * z / 2.0).exp() / (deviation * TAU.sqrt())
            }
            Kind::Gamma(..) if x < 0.0 => 0.0,
            Kind::Gamma(shape, rate) => {
                (shape * rate.ln() + times_ln(shape - 1.0, x) - rate * x - ln_gamma(shape)).exp()
            }
            Kind::Beta(..) if !(0.0..=1.0).contains(&x) => 0.0,
            Kind::Beta(a, b) => {
                let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b);
                (front + times_ln(a - 1.0, x) + times_ln(b - 1.0, 1.0 - x)).exp()
            }
            Kind::StudentT(n) => {
                let front = ln_gamma((n + 1.0) / 2.0) - ln_gamma(n / 2.0) - (n * PI).ln() / 2.0;
                (front - (n + 1.0) / 2.0 * (x * x / n).ln_1p()).exp()
            }
            Kind::FisherF(..) if x < 0.0 => 0.0,
            Kind::FisherF(a, b) => {
                let (a, b) = (a / 2.0, b / 2.0);
                let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * (a / b).ln();
                (front + times_ln(a - 1.0, x) - (a + b) * (a / b * x).ln_1p()).exp()
            }
            Kind::Binomial(..) | Kind::Poisson(_) if x < 0.0 || x.fract() != 0.0 => 0.0,
            Kind::Binomial(n, _) if x > n.into() => 0.0,
            Kind::Binomial(n, p) => {
                let n = f64::from(n);
                let ways = ln_gamma(n + 1.0) - ln_gamma(x + 1.0) - ln_gamma(n - x + 1.0);
                (ways + times_ln(x, p) + times_ln(n - x, 1.0 - p)).exp()
            }
            Kind::Poisson(mean) => (times_ln(x, mean) - mean - ln_gamma(x + 1.0)).exp(),
        }
    }

    /// How likely it is to get `x` or less.
    pub fn below(&self, x: f64) -> f64 {
        match self.0 {
            _ if x.is_nan() => f64::NAN,
            Kind::Uniform(a, b) => ((x - a) / (b - a)).clamp(0.0, 1.0),
            Kind::Normal(mean, deviation) => {
                let z = (x - mean) / deviation;
                let (near, far) = gamma_parts(0.5, z * z / 2.0);
                if z < 0.0 { far / 2.0 } else { 0.5 + near / 2.0 }
            }
            Kind::Gamma(shape, rate) => gamma_part(shape, rate * x),
            Kind::Beta(a, b) => beta_part(a, b, x),
            Kind::StudentT(n) => {
                let tail = beta_part(n / 2.0, 0.5, n / (n + x * x)) / 2.0;
                if x < 0.0 { tail } else { 1.0 - tail }
            }
            Kind::FisherF(..) if x <= 0.0 => 0.0,
            Kind::FisherF(..) if x.is_infinite() => 1.0,
            Kind::FisherF(a, b) => beta_part(a / 2.0, b / 2.0, a * x / (a * x + b)),
            Kind::Binomial(..) | Kind::Poisson(_) if x < 0.0 => 0.0,
            Kind::Binomial(n, _) if x >= n.into() => 1.0,
            Kind::Binomial(n, p) => {
                let k = x.floor();
                beta_part(f64::from(n) - k, k + 1.0, 1.0 - p)
            }
            Kind::Poisson(_) if x.is_infinite() => 1.0,
            Kind::Poisson(mean) => 1.0 - gamma_part(x.floor() + 1.0, mean),
        }
    }

    /// How likely it is to get more than `x`. It is what [`below`](Self::below) leaves, also when that
    /// is too little to be seen in `1.0 - below(x)`.
    ///
    /// ```
    /// use fernim_stats::Normal;
    ///
    /// let far = Normal(0.0, 1.0).above(10.0);
    /// assert!((far / 7.6199e-24 - 1.0).abs() < 1e-4);
    /// ```
    pub fn above(&self, x: f64) -> f64 {
        match self.0 {
            _ if x.is_nan() => f64::NAN,
            Kind::Uniform(a, b) => ((b - x) / (b - a)).clamp(0.0, 1.0),
            Kind::Normal(mean, _) => self.below(2.0 * mean - x),
            Kind::StudentT(_) => self.below(-x),
            Kind::Gamma(shape, rate) => gamma_parts(shape, rate * x).1,
            Kind::Beta(a, b) => beta_part(b, a, 1.0 - x),
            Kind::FisherF(..) if x <= 0.0 => 1.0,
            Kind::FisherF(..) if x.is_infinite() => 0.0,
            Kind::FisherF(a, b) => beta_part(b / 2.0, a / 2.0, b / (a * x + b)),
            Kind::Binomial(..) | Kind::Poisson(_) if x < 0.0 => 1.0,
            Kind::Binomial(n, _) if x >= n.into() => 0.0,
            Kind::Binomial(n, p) => {
                let k = x.floor();
                beta_part(k + 1.0, f64::from(n) - k, p)
            }
            Kind::Poisson(mean) => gamma_part(x.floor() + 1.0, mean),
        }
    }

    /// How likely it is to get a number from `a` to `b`, both of them included.
    pub fn between(&self, a: f64, b: f64) -> f64 {
        let (a, b) = (a.min(b), a.max(b));
        let before = if self.is_discrete() {
            a.ceil() - 1.0
        } else {
            a
        };
        (self.below(b) - self.below(before)).max(0.0)
    }

    /// The least number for which it is as likely as `probability` to get that or less.
    ///
    /// # Panics
    ///
    /// If `probability` is not from 0 to 1.
    #[track_caller]
    pub fn quantile(&self, probability: f64) -> f64 {
        assert!(
            (0.0..=1.0).contains(&probability),
            "fernim: a probability goes from 0 to 1, got {probability}"
        );
        let (least, most) = match self.0 {
            Kind::Uniform(a, b) => return a + probability * (b - a),
            Kind::Normal(..) | Kind::StudentT(_) => (f64::NEG_INFINITY, f64::INFINITY),
            Kind::Gamma(..) | Kind::FisherF(..) | Kind::Poisson(_) => (0.0, f64::INFINITY),
            Kind::Beta(..) => (0.0, 1.0),
            Kind::Binomial(n, _) => (0.0, n.into()),
        };
        if probability == 0.0 || self.below(least) >= probability {
            return least;
        }
        if probability == 1.0 {
            return most;
        }
        // from numbers that are on each side of it
        let middle = self.mean();
        let middle = if middle.is_finite() { middle } else { 0.0 };
        let width = self.variance().sqrt();
        let mut width = if width.is_finite() && width > 0.0 {
            width
        } else {
            1.0
        };
        let (mut lo, mut hi) = (middle - width, middle + width);
        while self.below(lo) >= probability && lo > least {
            width *= 2.0;
            lo -= width;
        }
        while self.below(hi) < probability && hi < most {
            width *= 2.0;
            hi += width;
        }
        (lo, hi) = (lo.max(least), hi.min(most));
        for _ in 0..200 {
            let mid = lo + (hi - lo) / 2.0;
            if mid <= lo || mid >= hi {
                break;
            }
            if self.below(mid) >= probability {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        if self.is_discrete() { hi.round() } else { hi }
    }

    /// The mean. [`StudentT`] has none up to 1 degree of freedom, and it gives NaN. That of
    /// [`FisherF`] is infinite if there are up to 2 below.
    pub fn mean(&self) -> f64 {
        match self.0 {
            Kind::Uniform(a, b) => (a + b) / 2.0,
            Kind::Normal(mean, _) | Kind::Poisson(mean) => mean,
            Kind::Gamma(shape, rate) => shape / rate,
            Kind::Beta(a, b) => a / (a + b),
            Kind::FisherF(_, b) if b > 2.0 => b / (b - 2.0),
            Kind::FisherF(..) => f64::INFINITY,
            Kind::StudentT(n) => {
                if n > 1.0 {
                    0.0
                } else {
                    f64::NAN
                }
            }
            Kind::Binomial(n, p) => f64::from(n) * p,
        }
    }

    /// The square of the standard deviation. That of [`StudentT`] is infinite up to 2 degrees of
    /// freedom, or NaN if it has no mean, and that of [`FisherF`] is infinite if there are up to 4
    /// below.
    pub fn variance(&self) -> f64 {
        match self.0 {
            Kind::Uniform(a, b) => (b - a).powi(2) / 12.0,
            Kind::Normal(_, deviation) => deviation * deviation,
            Kind::Poisson(mean) => mean,
            Kind::Gamma(shape, rate) => shape / (rate * rate),
            Kind::Beta(a, b) => a * b / ((a + b).powi(2) * (a + b + 1.0)),
            Kind::FisherF(a, b) if b > 4.0 => {
                2.0 * b * b * (a + b - 2.0) / (a * (b - 2.0).powi(2) * (b - 4.0))
            }
            Kind::FisherF(..) => f64::INFINITY,
            Kind::StudentT(n) if n > 2.0 => n / (n - 2.0),
            Kind::StudentT(n) if n > 1.0 => f64::INFINITY,
            Kind::StudentT(_) => f64::NAN,
            Kind::Binomial(n, p) => f64::from(n) * p * (1.0 - p),
        }
    }

    /// The standard deviation.
    pub fn deviation(&self) -> f64 {
        self.variance().sqrt()
    }

    /// The [`density`](Self::density) as a function, for `axes.plot(..)` and `axes.area(..)`. For
    /// one that is discrete there are [`Columns`](struct@crate::Columns).
    pub fn curve(&self) -> impl Fn(f32) -> f32 + Copy + Send + Sync + 'static + use<> {
        let own = *self;
        move |x| own.density(x.into()) as f32
    }

    /// How likely each whole number of a range is, for [`Columns`](struct@crate::Columns).
    ///
    /// ```
    /// use fernim_stats::Binomial;
    ///
    /// let coins = Binomial(2, 0.5).chances(0..=2);
    /// assert!((coins[1].1 - 0.5).abs() < 1e-12);
    /// ```
    pub fn chances(&self, range: std::ops::RangeInclusive<i64>) -> Vec<(f64, f64)> {
        let each = |k: i64| (k as f64, self.density(k as f64));
        range.map(each).collect()
    }

    /// A number at random from it.
    pub fn sample(&self, random: &mut Random) -> f64 {
        // the middle of one of 2^53 equal parts, so neither 0 nor 1
        let part = ((random.bits() >> 11) as f64 + 0.5) / (1_u64 << 53) as f64;
        match self.0 {
            Kind::Normal(mean, deviation) => {
                let other = (random.bits() >> 11) as f64 / (1_u64 << 53) as f64;
                mean + deviation * (-2.0 * part.ln()).sqrt() * (TAU * other).cos()
            }
            // the one of an exponential
            Kind::Gamma(1.0, rate) => -part.ln() / rate,
            _ => self.quantile(part),
        }
    }

    /// Some numbers at random from it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_stats::Poisson;
    ///
    /// let calls = Poisson(4.0).samples(1000, &mut Random(1));
    /// let mean = calls.iter().sum::<f64>() / 1000.0;
    /// assert!((mean - 4.0).abs() < 0.2);
    /// ```
    pub fn samples(&self, n: usize, random: &mut Random) -> Vec<f64> {
        (0..n).map(|_| self.sample(random)).collect()
    }
}
