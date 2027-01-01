//! [`Interval`]: from one number to another.

use std::ops::{Range, RangeInclusive};

/// From a number to another, as the range of an axis, the domain of a curve or the bounds of an
/// area.
///
/// What needs one takes `0.0..=1.0`. A pair `(0.0, 1.0)`, such as what
/// [`CoordMap::x_range`](super::CoordMap::x_range) gives, is the same, and so is `0.0..1.0`: a
/// curve has no last number before 1.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let axes = Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0);
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(axes);
/// let curve = sc.add(axes.plot(|x| x * x).domain(0.0..=2.0));
/// let area = sc.add(axes.area(|x| x * x, 0.0..=2.0));
/// assert!((sc.get(curve).root().width() - sc.get(area).root().width()).abs() < 1e-4);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval(pub f32, pub f32);

impl From<(f32, f32)> for Interval {
    fn from((from, to): (f32, f32)) -> Self {
        Self(from, to)
    }
}

impl From<RangeInclusive<f32>> for Interval {
    fn from(r: RangeInclusive<f32>) -> Self {
        Self(*r.start(), *r.end())
    }
}

impl From<Range<f32>> for Interval {
    fn from(r: Range<f32>) -> Self {
        Self(r.start, r.end)
    }
}

/// Both ends of `interval`.
pub(super) fn pair(interval: impl Into<Interval>) -> (f32, f32) {
    let Interval(from, to) = interval.into();
    (from, to)
}
