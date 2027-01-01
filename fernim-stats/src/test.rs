//! [`Test`]: whether some data go against what is supposed.

use crate::distribution::{Binomial, ChiSquared, Distribution, FisherF, Normal, StudentT};
use crate::estimate::{many, welch};
use crate::summary::{Fit, Summary};
use fernim_core::coords::Interval;

/// How likely it would be to get some data, or others that are as far from what is supposed.
///
/// Each kind has a function: [`TTest`], [`PairedTTest`], [`WelchTest`] and [`ZTest`] of means,
/// [`BinomialTest`] of a share, [`ChiSquaredTest`] and [`IndependenceTest`] of counts, [`VarianceTest`],
/// [`Anova`] of the means of some groups, and [`CorrelationTest`].
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::TTest;
///
/// // whether they weigh 5, as the bag says
/// let test = TTest([4.7, 4.9, 4.6, 5.0, 4.8, 4.7], 5.0);
/// assert!((test.statistic + 3.6056).abs() < 1e-3 && (test.p() - 0.0155).abs() < 1e-4);
/// assert!(test.rejects(0.05) && !test.rejects(0.01));
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(-5.0..=5.0, 1.0).y_range(0.0..=0.4, 0.1));
/// sc.play(Create(axes.plot(test.distribution.curve())));
/// for tail in test.tails(-5.0..=5.0) {
///     sc.play(FadeIn(axes.area(test.distribution.curve(), tail).fill(RED, 0.8)));
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Test {
    /// What the data give: how far they are from what is supposed.
    pub statistic: f64,
    /// What it would be, again and again, if what is supposed is true.
    pub distribution: Distribution,
    /// Which side goes against what is supposed.
    pub side: Side,
}

/// Which side of a [`Test`] goes against what is supposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Both: it is different.
    Both,
    /// It is less.
    Less,
    /// It is more.
    More,
}

impl Test {
    fn new(statistic: f64, distribution: Distribution, side: Side) -> Self {
        Self {
            statistic,
            distribution,
            side,
        }
    }

    /// Only less goes against what is supposed.
    pub fn less(mut self) -> Self {
        self.side = Side::Less;
        self
    }

    /// Only more goes against what is supposed.
    pub fn more(mut self) -> Self {
        self.side = Side::More;
        self
    }

    /// How likely it is to get this or something farther, if what is supposed is true. It is not how
    /// likely it is that that is true.
    pub fn p(&self) -> f64 {
        let (less, more) = self.sides();
        match self.side {
            Side::Less => less,
            Side::More => more,
            Side::Both => (2.0 * less.min(more)).min(1.0),
        }
    }

    /// How likely it is to get the statistic or less, and it or more.
    fn sides(&self) -> (f64, f64) {
        let (x, of) = (self.statistic, &self.distribution);
        // one of a distribution that is discrete counts on both sides
        let own = if of.is_discrete() { of.density(x) } else { 0.0 };
        (of.below(x), (of.above(x) + own).min(1.0))
    }

    /// The last number up to which there is no more than this `part`, if there is one.
    fn low_end(&self, part: f64) -> Option<f64> {
        let of = &self.distribution;
        if !of.is_discrete() {
            return Some(of.quantile(part));
        }
        // what is the same on both sides may differ in its last digit
        let end = of.quantile(part * (1.0 - 1e-9));
        let is_over = of.below(end) > part * (1.0 + 1e-9);
        let end = if is_over { end - 1.0 } else { end };
        (of.below(end) > 0.0).then_some(end)
    }

    /// The first number from which on there is no more than this `part`, if there is one.
    fn high_end(&self, part: f64) -> Option<f64> {
        let of = &self.distribution;
        if !of.is_discrete() {
            return Some(of.quantile(1.0 - part));
        }
        let end = of.quantile((1.0 - part * (1.0 + 1e-9)).max(0.0)) + 1.0;
        (of.density(end) > 0.0).then_some(end)
    }

    /// Whether [`p`](Self::p) is not more than `level`, such as `0.05`: then what is supposed is
    /// rejected.
    pub fn rejects(&self, level: f64) -> bool {
        self.p() <= level
    }

    /// The parts of a range of the axis that are as far as the statistic or farther, for
    /// `axes.area(test.distribution.curve(), part)`: their area is [`p`](Self::p).
    ///
    /// For one that is discrete, the columns to paint are the ones in these parts, and the side that is
    /// not that of the statistic may have less.
    pub fn tails(&self, range: impl Into<Interval>) -> Vec<std::ops::RangeInclusive<f32>> {
        let x = self.statistic;
        let sides = match self.side {
            Side::Less => (Some(x), None),
            Side::More => (None, Some(x)),
            // as much on each side
            Side::Both => {
                let (less, more) = self.sides();
                if less < more {
                    (Some(x), self.high_end(less))
                } else {
                    (self.low_end(more), Some(x))
                }
            }
        };
        parts(range.into(), sides)
    }

    /// From where on it is rejected at this `level`: one number, or one on each side. With few data, one
    /// that is discrete may have none.
    ///
    /// ```
    /// use fernim_stats::ZTest;
    ///
    /// let test = ZTest([10.2, 9.9, 10.4], 10.0, 0.3);
    /// assert!((test.critical(0.05)[1] - 1.96).abs() < 1e-3);
    /// assert!((test.more().critical(0.05)[0] - 1.645).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If `level` is not between 0 and 1.
    #[track_caller]
    pub fn critical(&self, level: f64) -> Vec<f64> {
        let (less, more) = self.limits(level);
        less.into_iter().chain(more).collect()
    }

    /// The parts of a range of the axis where it is rejected at this `level`, for `axes.area(..)`.
    ///
    /// # Panics
    ///
    /// If `level` is not between 0 and 1.
    #[track_caller]
    pub fn rejection(
        &self,
        level: f64,
        range: impl Into<Interval>,
    ) -> Vec<std::ops::RangeInclusive<f32>> {
        parts(range.into(), self.limits(level))
    }

    #[track_caller]
    fn limits(&self, level: f64) -> (Option<f64>, Option<f64>) {
        assert!(
            level > 0.0 && level < 1.0,
            "fernim: a level is between 0 and 1, as 0.05, got {level}"
        );
        match self.side {
            Side::Both => (self.low_end(level / 2.0), self.high_end(level / 2.0)),
            Side::Less => (self.low_end(level), None),
            Side::More => (None, self.high_end(level)),
        }
    }
}

/// What is under the first one and over the second one, of a range.
fn parts(
    range: Interval,
    (less, more): (Option<f64>, Option<f64>),
) -> Vec<std::ops::RangeInclusive<f32>> {
    let (from, to) = (range.0.min(range.1), range.0.max(range.1));
    let less = less.map(|x| from..=(x as f32).min(to));
    let more = more.map(|x| (x as f32).max(from)..=to);
    let all = less.into_iter().chain(more);
    all.filter(|part| part.start() < part.end()).collect()
}

/// Whether the mean of what `data` was taken from is `mean`: the test of Student.
///
/// # Panics
///
/// If there are less than two, one is not finite, or all of them are the same.
#[allow(non_snake_case)]
#[track_caller]
pub fn TTest(data: impl IntoIterator<Item: Into<f64>>, mean: f64) -> Test {
    let all = many(data);
    changes(all.deviation);
    let t = (all.mean - mean) / all.error();
    Test::new(t, StudentT((all.count - 1) as f64), Side::Both)
}

#[track_caller]
fn changes(deviation: f64) {
    assert!(
        deviation > 0.0,
        "fernim: all the numbers are the same, so it is not known how much they change"
    );
}

/// Whether the two numbers of each pair, such as before and after, have the same mean.
///
/// # Panics
///
/// If there are less than two pairs, one is not finite, or the difference of all of them is the same.
#[allow(non_snake_case)]
#[track_caller]
pub fn PairedTTest(pairs: impl IntoIterator<Item = (f64, f64)>) -> Test {
    let away: Vec<f64> = pairs.into_iter().map(|(a, b)| b - a).collect();
    TTest(away, 0.0)
}

/// Whether what `a` and `b` were taken from has the same mean, also if their deviations are different.
///
/// # Panics
///
/// If there are less than two in one, one is not finite, or all of them are the same in both.
#[allow(non_snake_case)]
#[track_caller]
pub fn WelchTest(
    a: impl IntoIterator<Item: Into<f64>>,
    b: impl IntoIterator<Item: Into<f64>>,
) -> Test {
    let (a, b) = (many(a), many(b));
    let (error, freedom) = welch(&a, &b);
    Test::new((a.mean - b.mean) / error, StudentT(freedom), Side::Both)
}

/// Whether the mean of what `data` was taken from is `mean`, when its deviation is known.
///
/// # Panics
///
/// If there are none, one is not finite, or `deviation` is not positive.
#[allow(non_snake_case)]
#[track_caller]
pub fn ZTest(data: impl IntoIterator<Item: Into<f64>>, mean: f64, deviation: f64) -> Test {
    let all = Summary::new(data);
    let _ = Normal(mean, deviation);
    let z = (all.mean - mean) / deviation * (all.count as f64).sqrt();
    Test::new(z, Normal(0.0, 1.0), Side::Both)
}

/// Whether it is yes as many times as `probability` says, if it was `yes` times out of `n`. On both
/// sides, it has twice what the nearest one has.
///
/// ```
/// use fernim_stats::BinomialTest;
///
/// let coin = BinomialTest(16, 20, 0.5);
/// assert!((coin.p() - 0.0118).abs() < 1e-4);
/// ```
///
/// # Panics
///
/// If `yes` is more than `n`, or `probability` is not from 0 to 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn BinomialTest(yes: u32, n: u32, probability: f64) -> Test {
    assert!(
        yes <= n,
        "fernim: a share is of some that there are, got {yes} of {n}"
    );
    Test::new(yes.into(), Binomial(n, probability), Side::Both)
}

/// Whether the counts of some kinds are as expected, such as those of the faces of a die. Each pair has
/// how many there were, and how many were expected or how likely it is: only the proportion counts.
///
/// ```
/// use fernim_stats::ChiSquaredTest;
///
/// let die = ChiSquaredTest([22, 17, 20, 26, 22, 13].map(|n| (n.into(), 1.0)));
/// assert!((die.statistic - 5.1).abs() < 1e-9 && !die.rejects(0.05));
/// ```
///
/// # Panics
///
/// If there are less than two kinds, a count is negative, all of them are 0, or something expected is
/// not positive.
#[allow(non_snake_case)]
#[track_caller]
pub fn ChiSquaredTest(counts: impl IntoIterator<Item = (f64, f64)>) -> Test {
    let counts: Vec<_> = counts.into_iter().collect();
    let is_right = |c: &(f64, f64)| c.0 >= 0.0 && c.0.is_finite() && c.1 > 0.0 && c.1.is_finite();
    assert!(
        counts.len() > 1 && counts.iter().all(is_right),
        "fernim: a test of counts needs two kinds at least, with counts that are not negative and \
         something expected of each one"
    );
    let (all, expected) = counts
        .iter()
        .fold((0.0, 0.0), |s, c| (s.0 + c.0, s.1 + c.1));
    assert!(all > 0.0, "fernim: there are no counts");
    let away = counts.iter().map(|(n, e)| {
        let e = e * all / expected;
        (n - e).powi(2) / e
    });
    let freedom = (counts.len() - 1) as f64;
    Test::new(away.sum(), ChiSquared(freedom), Side::More)
}

/// Whether the rows of a table of counts have nothing to do with its columns.
///
/// # Panics
///
/// If there are less than two rows or columns, they are not as long, a count is negative, or all of a
/// row or a column are 0.
#[allow(non_snake_case)]
#[track_caller]
pub fn IndependenceTest(rows: impl IntoIterator<Item: Into<Vec<f64>>>) -> Test {
    let rows: Vec<Vec<f64>> = rows.into_iter().map(Into::into).collect();
    let wide = rows.first().map_or(0, Vec::len);
    let is_right =
        |row: &Vec<f64>| row.len() == wide && row.iter().all(|n| *n >= 0.0 && n.is_finite());
    assert!(
        rows.len() > 1 && wide > 1 && rows.iter().all(is_right),
        "fernim: a table of counts needs two rows and two columns at least, all of them as long, and \
         counts that are not negative"
    );
    let across: Vec<f64> = rows.iter().map(|row| row.iter().sum()).collect();
    let down: Vec<f64> = (0..wide).map(|j| rows.iter().map(|r| r[j]).sum()).collect();
    assert!(
        across.iter().chain(&down).all(|sum| *sum > 0.0),
        "fernim: a row or a column of the table has nothing"
    );
    let all: f64 = across.iter().sum();
    let mut sum = 0.0;
    for (row, a) in rows.iter().zip(&across) {
        for (n, d) in row.iter().zip(&down) {
            let expected = a * d / all;
            sum += (n - expected).powi(2) / expected;
        }
    }
    let freedom = ((rows.len() - 1) * (wide - 1)) as f64;
    Test::new(sum, ChiSquared(freedom), Side::More)
}

/// Whether what `a` and `b` were taken from changes as much, if both are normal.
///
/// # Panics
///
/// If there are less than two in one, one is not finite, or all of them are the same in one.
#[allow(non_snake_case)]
#[track_caller]
pub fn VarianceTest(
    a: impl IntoIterator<Item: Into<f64>>,
    b: impl IntoIterator<Item: Into<f64>>,
) -> Test {
    let (a, b) = (many(a), many(b));
    changes(a.deviation);
    changes(b.deviation);
    let of = FisherF((a.count - 1) as f64, (b.count - 1) as f64);
    Test::new((a.deviation / b.deviation).powi(2), of, Side::Both)
}

/// Whether some groups have the same mean, by how much the means change and how much each group does.
///
/// ```
/// use fernim_stats::Anova;
///
/// let plants = [vec![4.2, 4.5, 4.1], vec![5.1, 5.6, 5.3], vec![4.4, 4.0, 4.6]];
/// let test = Anova(plants);
/// assert!((test.statistic - 16.0667).abs() < 1e-3 && test.rejects(0.01));
/// ```
///
/// # Panics
///
/// If there are less than two groups, one is empty or has something that is not finite, there is only
/// one number in each of them, or all of them are the same in each one.
#[allow(non_snake_case)]
#[track_caller]
pub fn Anova(groups: impl IntoIterator<Item: IntoIterator<Item: Into<f64>>>) -> Test {
    let groups: Vec<Summary> = groups.into_iter().map(Summary::new).collect();
    let n: usize = groups.iter().map(|g| g.count).sum();
    assert!(
        groups.len() > 1 && n > groups.len(),
        "fernim: a comparison of groups needs two at least, and more numbers than groups"
    );
    let size = |g: &Summary| g.count as f64;
    let mean = groups.iter().map(|g| g.mean * size(g)).sum::<f64>() / n as f64;
    let apart: f64 = groups
        .iter()
        .map(|g| size(g) * (g.mean - mean).powi(2))
        .sum();
    let within = groups.iter().map(|g| (size(g) - 1.0) * g.deviation.powi(2));
    let within: f64 = within.sum();
    changes(within);
    let (above, below) = ((groups.len() - 1) as f64, (n - groups.len()) as f64);
    let ratio = (apart / above) / (within / below);
    Test::new(ratio, FisherF(above, below), Side::More)
}

/// Whether the two numbers of each point have nothing to do with each other, by their
/// [correlation](crate::Fit::correlation).
///
/// # Panics
///
/// If there are less than three points, one is not finite, or all of them have the same `x` or `y`.
#[allow(non_snake_case)]
#[track_caller]
pub fn CorrelationTest(points: impl IntoIterator<Item = (f64, f64)>) -> Test {
    let points: Vec<_> = points.into_iter().collect();
    let r = Fit::new(points.iter().copied()).correlation;
    assert!(
        points.len() > 2 && !r.is_nan(),
        "fernim: a correlation needs three points at least, at different heights"
    );
    let freedom = (points.len() - 2) as f64;
    let t = r * (freedom / (1.0 - r * r).max(0.0)).sqrt();
    Test::new(t, StudentT(freedom), Side::Both)
}
