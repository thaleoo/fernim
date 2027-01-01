//! Probability and statistics for [`fernim`](fernim_core) scenes.
//!
//! - A [`Distribution`], such as [`Normal`] or [`Binomial`]: its density for `axes.plot(..)`, the
//!   chance of a range, quantiles, and numbers at random from it.
//! - [`Histogram`](struct@Histogram), [`Columns`](struct@Columns) and [`BoxPlot`](struct@BoxPlot)
//!   are drawn on some axes.
//! - [`Summary`](struct@Summary) has the mean and the quartiles of some data, and
//!   [`Fit`](struct@Fit) the line that is nearest to some points. [`CurveFit`](struct@CurveFit) has
//!   other curves, and the band where the real one is.
//! - An [`Estimate`] has an interval of confidence, such as [`MeanInterval`], and
//!   [`ErrorBar`](struct@ErrorBar) draws it.
//! - A [`Test`], such as [`TTest`] or [`ChiSquaredTest`], tells whether some data go against what is
//!   supposed, with the parts of the curve to paint.
//! - [`GaltonBoard`](struct@GaltonBoard) is a board with pegs, and [`DropBalls`](struct@DropBalls) lets some
//!   balls fall through it.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_stats::{Histogram, Normal};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let axes = Axes().x_range(-4.0..=4.0, 1.0).y_range(0.0..=0.5, 0.1);
//! let axes = sc.add(axes);
//!
//! let bell = Normal(0.0, 1.0);
//! let data = bell.samples(2000, &mut Random(3));
//! let bars = Histogram(sc.get(axes), data, 40).density().on(&mut sc);
//! sc.play(FadeIn(bars));
//! sc.play(Create(axes.plot(bell.curve()).stroke(YELLOW, 5.0)));
//! sc.play(FadeIn(axes.area(bell.curve(), -1.0..=1.0)));
//! assert!((bell.between(-1.0, 1.0) - 0.6827).abs() < 1e-4);
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod boxes;
mod columns;
mod distribution;
mod estimate;
mod galton;
mod regression;
mod special;
mod summary;
mod test;

pub use boxes::BoxPlot;
pub use columns::{Columns, Histogram};
pub use distribution::{
    Beta, Binomial, ChiSquared, Distribution, Exponential, FisherF, Gamma, Normal, Poisson,
    StudentT, Uniform,
};
pub use estimate::{
    Bootstrap, DeviationInterval, DifferenceInterval, ErrorBar, Estimate, MeanInterval,
    ShareInterval,
};
pub use galton::{DropBalls, GaltonBoard};
pub use regression::{CurveFit, Model};
pub use summary::{Fit, Summary};
pub use test::{
    Anova, BinomialTest, ChiSquaredTest, CorrelationTest, IndependenceTest, PairedTTest, Side,
    TTest, Test, VarianceTest, WelchTest, ZTest,
};
