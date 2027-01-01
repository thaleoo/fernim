//! [`struct@Summary`] of some data, and [`struct@Fit`], the line that is nearest to some points.

/// What some numbers are like.
///
/// ```
/// use fernim_stats::Summary;
///
/// let all = Summary([2.0, 4.0, 4.0, 5.0, 10.0]);
/// assert_eq!((all.mean, all.median, all.deviation), (5.0, 4.0, 3.0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// How many there are.
    pub count: usize,
    /// The mean.
    pub mean: f64,
    /// The standard deviation of what they were taken from: it divides by one less than how many
    /// there are. It is 0 if there is only one.
    pub deviation: f64,
    /// The least one.
    pub min: f64,
    /// What a quarter of them are under.
    pub first_quartile: f64,
    /// What half of them are under.
    pub median: f64,
    /// What three quarters of them are under.
    pub third_quartile: f64,
    /// The largest one.
    pub max: f64,
}

impl Summary {
    /// That of `data`. Between two of them, a quartile is where a straight line says.
    ///
    /// # Panics
    ///
    /// If there are none, or one is not finite.
    #[track_caller]
    pub fn new(data: impl IntoIterator<Item: Into<f64>>) -> Self {
        let data = sorted(data);
        let n = data.len() as f64;
        let mean = data.iter().sum::<f64>() / n;
        let squares: f64 = data.iter().map(|x| (x - mean).powi(2)).sum();
        Self {
            count: data.len(),
            mean,
            deviation: (squares / (n - 1.0).max(1.0)).sqrt(),
            min: data[0],
            first_quartile: at_part(&data, 0.25),
            median: at_part(&data, 0.5),
            third_quartile: at_part(&data, 0.75),
            max: data[data.len() - 1],
        }
    }

    /// How far the mean of so many numbers usually is from the real one.
    pub fn error(&self) -> f64 {
        self.deviation / (self.count as f64).sqrt()
    }
}

#[track_caller]
pub(crate) fn sorted(data: impl IntoIterator<Item: Into<f64>>) -> Vec<f64> {
    let mut data: Vec<f64> = data.into_iter().map(Into::into).collect();
    assert!(!data.is_empty(), "fernim: there are no data");
    let wrong = data.iter().find(|x| !x.is_finite());
    assert!(
        wrong.is_none(),
        "fernim: the data must be finite, and there is {}",
        wrong.unwrap_or(&0.0)
    );
    data.sort_by(f64::total_cmp);
    data
}

/// What a part of some sorted numbers are under.
pub(crate) fn at_part(data: &[f64], part: f64) -> f64 {
    let place = part * (data.len() - 1) as f64;
    let i = place as usize;
    let next = data[(i + 1).min(data.len() - 1)];
    data[i] + (next - data[i]) * place.fract()
}

/// The line `y = slope x + start` that is nearest to some points, by the squares of how far they
/// are above or below it.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::Fit;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=4.0, 1.0).y_range(0.0..=8.0, 2.0));
/// let fit = Fit([(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)]);
/// sc.play(Create(axes.plot(fit.line())));
/// assert!((fit.slope - 2.0).abs() < 1e-12 && (fit.start - 1.0).abs() < 1e-12);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// How much it goes up in a unit.
    pub slope: f64,
    /// Where it is at 0.
    pub start: f64,
    /// The correlation, from -1 to 1: how near to a line they are, and whether it goes up or
    /// down. NaN if they are all as high.
    pub correlation: f64,
}

impl Fit {
    /// The line of `points`.
    ///
    /// # Panics
    ///
    /// If one is not finite, or they are not at two different `x` at least.
    #[track_caller]
    pub fn new(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let points: Vec<_> = points.into_iter().collect();
        assert!(
            points.iter().all(|p| p.0.is_finite() && p.1.is_finite()),
            "fernim: the points of a line must be finite"
        );
        let n = points.len().max(1) as f64;
        let mean = |f: fn(&(f64, f64)) -> f64| points.iter().map(f).sum::<f64>() / n;
        let (x, y) = (mean(|p| p.0), mean(|p| p.1));
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for (a, b) in &points {
            let (a, b) = (a - x, b - y);
            (xx, xy, yy) = (xx + a * a, xy + a * b, yy + b * b);
        }
        assert!(
            xx > 0.0,
            "fernim: a line needs points at two different x at least"
        );
        let slope = xy / xx;
        Self {
            slope,
            start: y - slope * x,
            correlation: xy / (xx * yy).sqrt(),
        }
    }

    /// The height of the line at `x`.
    pub fn at(&self, x: f64) -> f64 {
        self.slope * x + self.start
    }

    /// The line as a function, for `axes.plot(..)`.
    pub fn line(&self) -> impl Fn(f32) -> f32 + Copy + Send + Sync + 'static + use<> {
        let own = *self;
        move |x| own.at(x.into()) as f32
    }
}

/// [`Summary::new`] without `::new`.
#[allow(non_snake_case)]
#[track_caller]
pub fn Summary(data: impl IntoIterator<Item: Into<f64>>) -> Summary {
    Summary::new(data)
}

/// [`Fit::new`] without `::new`: the line that is nearest to `points`.
#[allow(non_snake_case)]
#[track_caller]
pub fn Fit(points: impl IntoIterator<Item = (f64, f64)>) -> Fit {
    Fit::new(points)
}
