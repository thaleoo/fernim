//! [`Estimate`]: a number that is known from some data, and between which ones it is.

use crate::distribution::{ChiSquared, Normal, StudentT};
use crate::summary::{Summary, at_part, sorted};
use fernim_core::coords::{CoordMap, CoordSystem};
use fernim_core::item::{Circle, Fill, IntoItem, IntoPaint, Stroke, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::WHITE;
use fernim_core::math::random::Random;
use glam::Vec3;
use std::fmt;

/// A number that is known from some data, with an interval of confidence: if it was done again and
/// again with other data, as many of the intervals as `confidence` says would have the real one.
///
/// There is one of a mean, [`MeanInterval`], of a standard deviation, [`DeviationInterval`], of a
/// share, [`ShareInterval`], of the difference of two means, [`DifferenceInterval`], and of anything
/// else, [`Bootstrap`]. [`ErrorBar`](struct@ErrorBar) draws them.
///
/// ```
/// use fernim_stats::MeanInterval;
///
/// let weight = MeanInterval([4.9, 5.1, 5.0, 5.3, 4.8, 5.2], 0.95);
/// assert!((weight.value - 5.05).abs() < 1e-9 && (weight.margin() - 0.1963).abs() < 1e-3);
/// assert!(weight.holds(5.0) && !weight.holds(5.4));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// What the data say.
    pub value: f64,
    /// Where the interval starts.
    pub from: f64,
    /// Where it ends.
    pub to: f64,
    /// How many of them have the real one, from 0 to 1.
    pub confidence: f64,
}

impl Estimate {
    /// Half of how long the interval is.
    pub fn margin(&self) -> f64 {
        (self.to - self.from) / 2.0
    }

    /// Whether `x` is in the interval.
    pub fn holds(&self, x: f64) -> bool {
        (self.from..=self.to).contains(&x)
    }

    pub(crate) fn around(value: f64, margin: f64, confidence: f64) -> Self {
        Self {
            value,
            from: value - margin,
            to: value + margin,
            confidence,
        }
    }
}

/// How much is under the end of an interval with this confidence.
#[track_caller]
pub(crate) fn upper(confidence: f64) -> f64 {
    assert!(
        confidence > 0.0 && confidence < 1.0,
        "fernim: a confidence is between 0 and 1, as 0.95, got {confidence}"
    );
    0.5 + confidence / 2.0
}

/// A summary of two numbers at least.
#[track_caller]
pub(crate) fn many(data: impl IntoIterator<Item: Into<f64>>) -> Summary {
    let all = Summary::new(data);
    assert!(
        all.count > 1,
        "fernim: with only one number it is not known how much they change"
    );
    all
}

/// The mean of what `data` was taken from, with the distribution of Student.
///
/// # Panics
///
/// If there are less than two, one is not finite, or `confidence` is not between 0 and 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn MeanInterval(data: impl IntoIterator<Item: Into<f64>>, confidence: f64) -> Estimate {
    let part = upper(confidence);
    let all = many(data);
    let t = StudentT((all.count - 1) as f64).quantile(part);
    Estimate::around(all.mean, t * all.error(), confidence)
}

/// The standard deviation of what `data` was taken from, if it is normal. The deviation is not in the
/// middle of the interval.
///
/// # Panics
///
/// If there are less than two, one is not finite, or `confidence` is not between 0 and 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn DeviationInterval(data: impl IntoIterator<Item: Into<f64>>, confidence: f64) -> Estimate {
    let part = upper(confidence);
    let all = many(data);
    let freedom = (all.count - 1) as f64;
    let squares = ChiSquared(freedom);
    let end = |part: f64| all.deviation * (freedom / squares.quantile(part)).sqrt();
    Estimate {
        value: all.deviation,
        from: end(part),
        to: end(1.0 - part),
        confidence,
    }
}

/// How many are yes of all that there are, if `yes` of `n` of them were: the interval of Wilson, which
/// never goes under 0 nor over 1.
///
/// ```
/// use fernim_stats::ShareInterval;
///
/// let vote = ShareInterval(540, 1000, 0.95);
/// assert!((vote.from - 0.509).abs() < 1e-3 && (vote.to - 0.571).abs() < 1e-3);
/// ```
///
/// # Panics
///
/// If `n` is 0, `yes` is more than it, or `confidence` is not between 0 and 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn ShareInterval(yes: u32, n: u32, confidence: f64) -> Estimate {
    let z = Normal(0.0, 1.0).quantile(upper(confidence));
    assert!(
        n > 0 && yes <= n,
        "fernim: a share is of some that there are, got {yes} of {n}"
    );
    let n = f64::from(n);
    let share = f64::from(yes) / n;
    let scale = 1.0 + z * z / n;
    let middle = (share + z * z / (2.0 * n)) / scale;
    let margin = z / scale * (share * (1.0 - share) / n + z * z / (4.0 * n * n)).sqrt();
    Estimate {
        value: share,
        from: (middle - margin).max(0.0).min(share),
        to: (middle + margin).min(1.0).max(share),
        confidence,
    }
}

/// How much the mean of what `a` was taken from is over that of `b`. Their deviations may be
/// different: it is the interval of Welch.
///
/// # Panics
///
/// If there are less than two in one, one is not finite, all of them are the same in both, or
/// `confidence` is not between 0 and 1.
#[allow(non_snake_case)]
#[track_caller]
pub fn DifferenceInterval(
    a: impl IntoIterator<Item: Into<f64>>,
    b: impl IntoIterator<Item: Into<f64>>,
    confidence: f64,
) -> Estimate {
    let part = upper(confidence);
    let (a, b) = (many(a), many(b));
    let (error, freedom) = welch(&a, &b);
    let t = StudentT(freedom).quantile(part);
    Estimate::around(a.mean - b.mean, t * error, confidence)
}

/// The error of the difference of two means, and its degrees of freedom.
#[track_caller]
pub(crate) fn welch(a: &Summary, b: &Summary) -> (f64, f64) {
    let (x, y) = (a.error().powi(2), b.error().powi(2));
    assert!(
        x + y > 0.0,
        "fernim: all the numbers of each group are the same, so it is not known how much they change"
    );
    let parts = x * x / (a.count - 1) as f64 + y * y / (b.count - 1) as f64;
    ((x + y).sqrt(), (x + y).powi(2) / parts)
}

/// Anything that is computed from `data`, such as its median: it is done again `times` times with as
/// many numbers taken at random from the same data, and the interval has as many of what comes out as
/// `confidence` says.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{Bootstrap, Exponential, Summary};
///
/// let data = Exponential(1.0).samples(200, &mut Random(5));
/// let median = |data: &[f64]| Summary(data.iter().copied()).median;
/// let median = Bootstrap(data, 0.95, 2000, &mut Random(1), median);
/// assert!(median.holds(2.0_f64.ln())); // the real one
/// ```
///
/// # Panics
///
/// If there are no data, one is not finite, `times` is 0, `confidence` is not between 0 and 1, or
/// what comes out is not finite.
#[allow(non_snake_case)]
#[track_caller]
pub fn Bootstrap(
    data: impl IntoIterator<Item: Into<f64>>,
    confidence: f64,
    times: usize,
    random: &mut Random,
    of: impl Fn(&[f64]) -> f64,
) -> Estimate {
    let part = upper(confidence);
    assert!(times > 0, "fernim: a bootstrap is done once at least");
    // in their order, for what depends on it
    let data: Vec<f64> = data.into_iter().map(Into::into).collect();
    let _ = sorted(data.iter().copied());
    let mut again = data.clone();
    let all = (0..times).map(|_| {
        for x in &mut again {
            // a number of 64 bits is so long that which one it is does not matter
            *x = data[(random.bits() % data.len() as u64) as usize];
        }
        of(&again)
    });
    let all = sorted(all.collect::<Vec<_>>());
    Estimate {
        value: of(&data),
        from: at_part(&all, 1.0 - part),
        to: at_part(&all, part),
        confidence,
    }
}

/// An [`Estimate`] on some axes: a dot with a line as long as its interval.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{ErrorBar, MeanInterval};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=10.0, 2.0).y_range(0.0..=3.0, 1.0));
/// let mean = MeanInterval([4.0, 5.0, 7.0, 4.5], 0.95);
/// let bar = ErrorBar(sc.get(axes), mean).at(1.0).color(BLUE).on(&mut sc);
/// sc.play(FadeIn(bar));
/// ```
///
/// Its parts are the line, with its ends, and the dot. It is drawn on the axes as they are now.
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct ErrorBar {
    map: CoordMap,
    of: Estimate,
    at: f64,
    is_vertical: bool,
    ends: f32,
    radius: f32,
    stroke: Stroke,
}

impl fmt::Debug for ErrorBar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErrorBar")
            .field("of", &self.of)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl ErrorBar {
    /// That of `estimate`, on `axes`.
    pub fn new(axes: &impl CoordSystem, estimate: Estimate) -> Self {
        Self {
            map: axes.coord_map(),
            of: estimate,
            at: 0.0,
            is_vertical: false,
            ends: 0.16,
            radius: 0.07,
            stroke: Stroke::new(WHITE, 4.0),
        }
    }

    /// Sets where it is on the other axis (default `0.0`).
    pub fn at(mut self, place: f64) -> Self {
        self.at = place;
        self
    }

    /// Its numbers are those of the vertical axis, and [`at`](Self::at) is one of the horizontal one.
    pub fn vertical(mut self) -> Self {
        self.is_vertical = true;
        self
    }

    /// Sets how long the lines of its ends are, in units of the scene (default `0.16`).
    pub fn ends(mut self, length: f32) -> Self {
        self.ends = length;
        self
    }

    /// Sets the radius of the dot, in units of the scene (default `0.07`).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the color of all of it.
    pub fn color(mut self, color: Color) -> Self {
        self.stroke = Stroke::new(color, self.stroke.width);
        self
    }

    /// Sets the stroke, whose width is in pixels of a height of 1080 (default white, `4.0`). The dot
    /// has the same paint.
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// The drawing.
    pub fn build(self) -> VItem {
        let place = |x: f64| {
            let (x, y) = if self.is_vertical {
                (self.at, x)
            } else {
                (x, self.at)
            };
            self.map.c2p(Vec3::new(x as f32, y as f32, 0.0))
        };
        let (from, to) = (place(self.of.from), place(self.of.to));
        // that of the other axis, as the length may be none
        let across = if self.is_vertical { Vec3::X } else { Vec3::Y };
        let end = across * self.ends / 2.0;
        let mut line = VItem::empty();
        for (a, b) in [(from, to), (from - end, from + end), (to - end, to + end)] {
            line.start_new_path(a);
            line.add_points_as_corners(&[b]).finish_path();
        }
        let mut dot = Circle::new(self.radius).build();
        dot.move_to(place(self.of.value));
        dot.fill = Fill::new(self.stroke.paint.clone(), 1.0);
        dot.stroke.width = 0.0;
        line.stroke = self.stroke;
        VItem::group(vec![line, dot])
    }
}

impl IntoItem for ErrorBar {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// [`ErrorBar::new`] without `::new`: that of `estimate`, on `axes`.
#[allow(non_snake_case)]
pub fn ErrorBar(axes: &impl CoordSystem, estimate: Estimate) -> ErrorBar {
    ErrorBar::new(axes, estimate)
}
