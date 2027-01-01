//! [`struct@CurveFit`]: the curve of some kind that is nearest to some points.

use crate::distribution::StudentT;
use crate::estimate::{Estimate, upper};
use std::f64::consts::PI;
use std::fmt;
use std::sync::Arc;

/// The kinds of curves that [`CurveFit`](struct@CurveFit) knows, with the numbers that it looks for, in
/// their order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// `a + b x + c x^2 + ..`, up to this power: 2 is a parabola.
    Polynomial(usize),
    /// `a e^(b x)`
    Exponential,
    /// `a x^b`, for a positive `x`.
    Power,
    /// `a + b ln(x)`, for a positive `x`.
    Logarithm,
    /// `a / (1 + e^(-b (x - c)))`, that grows up to `a` and is at half of it at `c`.
    Logistic,
    /// `a e^(-((x - b) / c)^2 / 2)`, a bell of this height, around `b`.
    Bell,
    /// `a sin(b x + c) + d`
    Sine,
}

impl Model {
    /// How many numbers it looks for.
    pub fn count(self) -> usize {
        match self {
            Self::Polynomial(power) => power + 1,
            Self::Exponential | Self::Power | Self::Logarithm => 2,
            Self::Logistic | Self::Bell => 3,
            Self::Sine => 4,
        }
    }

    fn at(self, x: f64, p: &[f64]) -> f64 {
        match self {
            Self::Polynomial(_) => p.iter().rev().fold(0.0, |sum, c| sum * x + c),
            Self::Exponential => p[0] * (p[1] * x).exp(),
            Self::Power => p[0] * x.powf(p[1]),
            Self::Logarithm => p[0] + p[1] * x.ln(),
            Self::Logistic => p[0] / (1.0 + (-p[1] * (x - p[2])).exp()),
            Self::Bell => p[0] * (-((x - p[1]) / p[2]).powi(2) / 2.0).exp(),
            Self::Sine => p[0] * (p[1] * x + p[2]).sin() + p[3],
        }
    }

    /// How much it changes with each number.
    fn slopes(self, x: f64, p: &[f64]) -> Vec<f64> {
        match self {
            Self::Polynomial(power) => (0..=power).map(|k| x.powi(k as i32)).collect(),
            Self::Exponential => {
                let e = (p[1] * x).exp();
                vec![e, p[0] * x * e]
            }
            Self::Power => {
                let e = x.powf(p[1]);
                vec![e, p[0] * e * x.ln()]
            }
            Self::Logarithm => vec![1.0, x.ln()],
            Self::Logistic => {
                let s = 1.0 / (1.0 + (-p[1] * (x - p[2])).exp());
                let up = p[0] * s * (1.0 - s);
                vec![s, up * (x - p[2]), -up * p[1]]
            }
            Self::Bell => {
                let z = (x - p[1]) / p[2];
                let e = (-z * z / 2.0).exp();
                vec![e, p[0] * e * z / p[2], p[0] * e * z * z / p[2]]
            }
            Self::Sine => {
                let (sin, cos) = (p[1] * x + p[2]).sin_cos();
                vec![sin, p[0] * x * cos, p[0] * cos, 1.0]
            }
        }
    }

    /// Some numbers that are near to the best ones: of a grid of those that bend it, with the best of
    /// the others for each one.
    fn start(self, points: &[(f64, f64)]) -> Vec<f64> {
        let ends = |of: fn(f64) -> f64| {
            let all = points.iter().map(|p| of(p.0));
            all.fold((f64::MAX, f64::MIN), |e, x| (e.0.min(x), e.1.max(x)))
        };
        let (from, to) = ends(|x| x);
        let long = to - from;
        // from -20 to 20, more of them near 0
        let bends = || (-60..=60).map(|k| f64::from(k) * f64::from(k).abs() / 180.0);
        let grid: Vec<Vec<f64>> = match self {
            Self::Polynomial(_) | Self::Logarithm => return vec![0.0; self.count()],
            Self::Exponential => bends().map(|b| vec![b / long]).collect(),
            Self::Power => {
                let (from, to) = ends(f64::ln);
                bends().map(|b| vec![b / (to - from)]).collect()
            }
            Self::Logistic => {
                let rates = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
                let rates = rates.iter().flat_map(|r| [*r, -r]);
                let middles = |r: f64| {
                    let place = move |k: i32| from + long * f64::from(k) / 20.0;
                    (-10..=30).map(move |k| vec![r / long, place(k)])
                };
                rates.flat_map(middles).collect()
            }
            Self::Bell => {
                let widths = (0..10).map(|k| long * 1.5 / 1.6_f64.powi(k));
                let middles = |w: f64| {
                    let place = move |k: i32| from + long * f64::from(k) / 60.0;
                    (-20..=80).map(move |k| vec![place(k), w])
                };
                widths.flat_map(middles).collect()
            }
            Self::Sine => {
                // from half a wave to one for each two points
                let most = (points.len() * 4).clamp(8, 4000);
                let speed = |k: usize| vec![PI / long * (1.0 + k as f64 / 4.0)];
                (0..most).map(speed).collect()
            }
        };
        let mut best = (f64::INFINITY, vec![1.0; self.count()]);
        for bend in grid {
            let row = |x: f64| match self {
                Self::Exponential => vec![(bend[0] * x).exp()],
                Self::Power => vec![x.powf(bend[0])],
                Self::Logistic => vec![self.at(x, &[1.0, bend[0], bend[1]])],
                Self::Bell => vec![self.at(x, &[1.0, bend[0], bend[1]])],
                _ => vec![(bend[0] * x).sin(), (bend[0] * x).cos(), 1.0],
            };
            let rows: Vec<_> = points.iter().map(|p| row(p.0)).collect();
            if rows.iter().flatten().any(|v| !v.is_finite()) {
                continue;
            }
            let high = points.iter().map(|p| p.1).collect();
            let Some((flat, _)) = least_squares(rows.clone(), high) else {
                continue;
            };
            let left = rows.iter().zip(points).map(|(row, p)| {
                let at: f64 = row.iter().zip(&flat).map(|(a, b)| a * b).sum();
                (p.1 - at).powi(2)
            });
            let left: f64 = left.sum();
            if left < best.0 {
                best.0 = left;
                best.1 = match self {
                    Self::Sine => vec![
                        flat[0].hypot(flat[1]),
                        bend[0],
                        flat[1].atan2(flat[0]),
                        flat[2],
                    ],
                    _ => [flat, bend].concat(),
                };
            }
        }
        best.1
    }
}

/// One's own curve: from an `x` and its numbers.
type Own = Arc<dyn Fn(f64, &[f64]) -> f64 + Send + Sync>;

#[derive(Clone)]
enum Shape {
    Known(Model),
    Own(Own),
}

impl Shape {
    fn at(&self, x: f64, p: &[f64]) -> f64 {
        match self {
            Self::Known(model) => model.at(x, p),
            Self::Own(f) => f(x, p),
        }
    }

    fn slopes(&self, x: f64, p: &[f64]) -> Vec<f64> {
        let f = match self {
            Self::Known(model) => return model.slopes(x, p),
            Self::Own(f) => f,
        };
        let slope = |i: usize| {
            let step = 1e-5 * p[i].abs().max(1e-3);
            let moved = |by: f64| {
                let mut p = p.to_vec();
                p[i] += by;
                f(x, &p)
            };
            (moved(step) - moved(-step)) / (2.0 * step)
        };
        (0..p.len()).map(slope).collect()
    }
}

/// The curve that is nearest to some points, by the squares of how far they are above or below it:
/// one of a [`Model`], or [one's own](Self::of). For a line, [`Fit`](struct@crate::Fit) is shorter.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{CurveFit, Model};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=5.0, 1.0).y_range(0.0..=10.0, 2.0));
/// let points = [(0.0, 1.1), (1.0, 1.4), (2.0, 2.4), (3.0, 3.1), (4.0, 5.2), (5.0, 7.6)];
/// let fit = CurveFit(points, Model::Exponential);
/// sc.play(Create(axes.plot(fit.curve())));
/// let (low, high) = fit.band(0.95);
/// sc.play(FadeIn(axes.area_between(low, high, 0.0..=5.0)));
/// assert!((fit.numbers[1] - 0.41).abs() < 0.01 && fit.determination > 0.99);
/// assert_eq!(fit.tex(2), "y = 0.99 e^(0.41 x)");
/// ```
#[derive(Clone)]
pub struct CurveFit {
    /// The numbers of the curve, in the order that its [`Model`] says.
    pub numbers: Vec<f64>,
    /// How far each number usually is from the real one. Infinite if there are as many points as
    /// numbers, as nothing tells how far the points are from the real curve.
    pub errors: Vec<f64>,
    /// R²: how much of what the points go up and down the curve has. It is 1 if it goes through all of
    /// them, and 0 if it is no better than their mean.
    pub determination: f64,
    /// How far the points usually are from the curve.
    pub deviation: f64,
    /// How many points there are, less how many numbers.
    pub freedom: usize,
    shape: Shape,
    /// How the errors of the numbers go together, without the deviation.
    spread: Vec<Vec<f64>>,
}

impl fmt::Debug for CurveFit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CurveFit")
            .field("numbers", &self.numbers)
            .field("errors", &self.errors)
            .field("determination", &self.determination)
            .finish_non_exhaustive()
    }
}

impl CurveFit {
    /// The curve of this kind that is nearest to `points`.
    ///
    /// # Panics
    ///
    /// If a point is not finite, there are less than the numbers that the curve has, or they are at too
    /// few different `x` to tell them. Also if an `x` is not positive, for [`Model::Power`] and
    /// [`Model::Logarithm`].
    #[track_caller]
    pub fn new(points: impl IntoIterator<Item = (f64, f64)>, model: Model) -> Self {
        let points = checked(points, model.count());
        let is_positive = points.iter().all(|p| p.0 > 0.0);
        assert!(
            is_positive || !matches!(model, Model::Power | Model::Logarithm),
            "fernim: {model:?} is only for a positive x"
        );
        let first = points[0].0;
        assert!(
            model.count() == 1 || points.iter().any(|p| p.0 != first),
            "fernim: a curve needs points at different x"
        );
        let start = model.start(&points);
        Self::near(&points, Shape::Known(model), start)
    }

    /// One's own curve: `f` has an `x` and the numbers that are looked for, and `start` has some that
    /// are not too far from them.
    ///
    /// ```
    /// use fernim_stats::CurveFit;
    ///
    /// // how it cools: the room, how much hotter it was, and how fast
    /// let coffee = [(0.0, 90.0), (5.0, 71.8), (10.0, 58.5), (20.0, 41.6), (40.0, 27.2)];
    /// let fit = CurveFit::of(coffee, [20.0, 60.0, 0.1], |x, p| p[0] + p[1] * (-p[2] * x).exp());
    /// assert!((fit.numbers[0] - 22.0).abs() < 1.5 && (fit.numbers[2] - 0.06).abs() < 0.005);
    /// ```
    ///
    /// # Panics
    ///
    /// If a point is not finite, there are less than the numbers of `start`, or `f` is not finite with
    /// those. Also if some of the numbers change nothing that the others do not.
    #[track_caller]
    pub fn of(
        points: impl IntoIterator<Item = (f64, f64)>,
        start: impl Into<Vec<f64>>,
        f: impl Fn(f64, &[f64]) -> f64 + Send + Sync + 'static,
    ) -> Self {
        let start = start.into();
        let points = checked(points, start.len());
        assert!(
            points.iter().all(|p| f(p.0, &start).is_finite()),
            "fernim: the curve is not finite at some point with the numbers that it starts from"
        );
        Self::near(&points, Shape::Own(Arc::new(f)), start)
    }

    /// From `numbers`, to the best ones: the method of Levenberg and Marquardt.
    #[track_caller]
    fn near(points: &[(f64, f64)], shape: Shape, mut numbers: Vec<f64>) -> Self {
        let left = |numbers: &[f64]| -> Vec<f64> {
            let away = points.iter().map(|p| p.1 - shape.at(p.0, numbers));
            away.collect()
        };
        let squares = |left: &[f64]| left.iter().map(|x| x * x).sum::<f64>();
        let slopes = |numbers: &[f64]| -> Vec<Vec<f64>> {
            points.iter().map(|p| shape.slopes(p.0, numbers)).collect()
        };
        let mut away = left(&numbers);
        let mut damping = 1e-3;
        for _ in 0..200 {
            let rows = slopes(&numbers);
            let now = squares(&away);
            let mut has_moved = false;
            // the first time of a line or a parabola this is already the end
            for damp in [0.0, damping, damping * 10.0, damping * 100.0, 1e3, 1e6] {
                let mut rows = rows.clone();
                let mut to = away.clone();
                if damp > 0.0 {
                    for i in 0..numbers.len() {
                        let own = rows[..points.len()].iter().map(|r| r[i] * r[i]);
                        let own = own.sum::<f64>().sqrt().max(1e-12);
                        let mut row = vec![0.0; numbers.len()];
                        row[i] = own * f64::sqrt(damp);
                        rows.push(row);
                        to.push(0.0);
                    }
                }
                let Some((step, _)) = least_squares(rows, to) else {
                    continue;
                };
                let next: Vec<f64> = numbers.iter().zip(&step).map(|(a, b)| a + b).collect();
                let next_away = left(&next);
                let after = squares(&next_away);
                if after < now {
                    has_moved = after < now * (1.0 - 1e-15);
                    (numbers, away) = (next, next_away);
                    damping = (damp / 10.0).max(1e-9);
                    break;
                }
            }
            if !has_moved {
                break;
            }
        }
        if let Shape::Known(Model::Sine) = shape {
            // the same wave, going up from an angle between -π and π
            if numbers[0] < 0.0 {
                numbers[0] = -numbers[0];
                numbers[2] += PI;
            }
            numbers[2] -= (numbers[2] / (2.0 * PI)).round() * 2.0 * PI;
        }
        if let Shape::Known(Model::Bell) = shape {
            numbers[2] = numbers[2].abs();
        }
        let solved = least_squares(slopes(&numbers), away.clone());
        let Some((_, spread)) = solved else {
            panic!(
                "fernim: these points do not tell the numbers of the curve: there are too few different x, \
                 or some of the numbers do the same"
            );
        };
        let freedom = points.len() - numbers.len();
        let variance = if freedom > 0 {
            squares(&away) / freedom as f64
        } else {
            f64::INFINITY
        };
        let mean = points.iter().map(|p| p.1).sum::<f64>() / points.len() as f64;
        let all: f64 = points.iter().map(|p| (p.1 - mean).powi(2)).sum();
        let errors = (0..numbers.len()).map(|i| (variance * spread[i][i]).sqrt());
        Self {
            errors: errors.collect(),
            determination: 1.0 - squares(&away) / all,
            deviation: variance.sqrt(),
            freedom,
            numbers,
            shape,
            spread,
        }
    }

    /// The height of the curve at `x`.
    pub fn at(&self, x: f64) -> f64 {
        self.shape.at(x, &self.numbers)
    }

    /// The curve as a function, for `axes.plot(..)`.
    pub fn curve(&self) -> impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<> {
        let (shape, numbers) = (self.shape.clone(), self.numbers.clone());
        move |x| shape.at(x.into(), &numbers) as f32
    }

    /// One of its [`numbers`](Self::numbers), with its interval.
    ///
    /// # Panics
    ///
    /// If there is no such number, there are only as many points as numbers, or `confidence` is not
    /// between 0 and 1.
    #[track_caller]
    pub fn number(&self, i: usize, confidence: f64) -> Estimate {
        let t = self.reach(confidence);
        assert!(
            i < self.numbers.len(),
            "fernim: the curve has {} numbers, and there is no {i}",
            self.numbers.len()
        );
        Estimate::around(self.numbers[i], t * self.errors[i], confidence)
    }

    /// Where the real curve is, with this confidence at each `x`: the one under it and the one over it,
    /// for `axes.area_between(low, high, range)`.
    ///
    /// # Panics
    ///
    /// If there are only as many points as numbers, or `confidence` is not between 0 and 1.
    #[track_caller]
    pub fn band(
        &self,
        confidence: f64,
    ) -> (
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
    ) {
        self.sides(confidence, 0.0)
    }

    /// Where another point will be, with this confidence: as [`band`](Self::band), and wider.
    ///
    /// # Panics
    ///
    /// If there are only as many points as numbers, or `confidence` is not between 0 and 1.
    #[track_caller]
    pub fn point_band(
        &self,
        confidence: f64,
    ) -> (
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
    ) {
        self.sides(confidence, 1.0)
    }

    #[track_caller]
    fn sides(
        &self,
        confidence: f64,
        own: f64,
    ) -> (
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
        impl Fn(f32) -> f32 + Clone + Send + Sync + 'static + use<>,
    ) {
        let far = self.reach(confidence) * self.deviation;
        let side = |sign: f64| {
            let fit = self.clone();
            move |x: f32| {
                let x = f64::from(x);
                let slopes = fit.shape.slopes(x, &fit.numbers);
                let rows = slopes.iter().zip(&fit.spread);
                let sum = rows
                    .map(|(a, row)| a * row.iter().zip(&slopes).map(|(s, b)| s * b).sum::<f64>());
                let much = (own + sum.sum::<f64>()).max(0.0).sqrt();
                (fit.at(x) + sign * far * much) as f32
            }
        };
        (side(-1.0), side(1.0))
    }

    /// How many errors away the ends of an interval are.
    #[track_caller]
    fn reach(&self, confidence: f64) -> f64 {
        let part = upper(confidence);
        assert!(
            self.freedom > 0,
            "fernim: with as many points as numbers it is not known how far the curve is"
        );
        StudentT(self.freedom as f64).quantile(part)
    }

    /// The curve as it is written for `Tex`, with so many digits after the point. One's own is
    /// `y = f(x)`.
    ///
    /// ```
    /// use fernim_stats::{CurveFit, Model};
    ///
    /// let fit = CurveFit([(0.0, 1.0), (1.0, 0.0), (2.0, 3.0)], Model::Polynomial(2));
    /// assert_eq!(fit.tex(1), "y = 2.0 x^2 - 3.0 x + 1.0");
    /// ```
    pub fn tex(&self, digits: usize) -> String {
        let p = &self.numbers;
        let round = |x: f64| {
            let out = format!("{x:.digits$}");
            // no -0.00
            let is_zero = out.chars().all(|c| "-0.".contains(c));
            if is_zero { out.replace('-', "") } else { out }
        };
        let plus = |x: f64| {
            let out = round(x);
            match out.strip_prefix('-') {
                Some(out) => format!("- {out}"),
                None => format!("+ {out}"),
            }
        };
        let Shape::Known(model) = &self.shape else {
            return "y = f(x)".into();
        };
        let right = match model {
            Model::Polynomial(_) => {
                let power = |k: usize| match k {
                    0 => String::new(),
                    1 => " x".into(),
                    k => format!(" x^{k}"),
                };
                let last = p.len() - 1;
                let mut out = format!("{}{}", round(p[last]), power(last));
                for k in (0..last).rev() {
                    out += &format!(" {}{}", plus(p[k]), power(k));
                }
                out
            }
            Model::Exponential => format!("{} e^({} x)", round(p[0]), round(p[1])),
            Model::Power => format!("{} x^({})", round(p[0]), round(p[1])),
            Model::Logarithm => format!("{} {} ln(x)", round(p[0]), plus(p[1])),
            Model::Logistic => format!(
                "{} / (1 + e^({} (x {})))",
                round(p[0]),
                round(-p[1]),
                plus(-p[2])
            ),
            Model::Bell => format!(
                "{} e^(-1/2 ((x {}) / {})^2)",
                round(p[0]),
                plus(-p[1]),
                round(p[2])
            ),
            Model::Sine => format!(
                "{} sin({} x {}) {}",
                round(p[0]),
                round(p[1]),
                plus(p[2]),
                plus(p[3])
            ),
        };
        format!("y = {right}")
    }
}

#[track_caller]
fn checked(points: impl IntoIterator<Item = (f64, f64)>, numbers: usize) -> Vec<(f64, f64)> {
    let points: Vec<_> = points.into_iter().collect();
    assert!(
        points.iter().all(|p| p.0.is_finite() && p.1.is_finite()),
        "fernim: the points of a curve must be finite"
    );
    assert!(
        numbers > 0 && points.len() >= numbers,
        "fernim: a curve with {numbers} numbers needs as many points at least, got {}",
        points.len()
    );
    points
}

/// The numbers that times `rows` are nearest to `to`, by the squares, and the inverse of the rows
/// times themselves. None if the rows do not tell them.
///
/// By the reflections of Householder, with each column as long as the others.
fn least_squares(mut rows: Vec<Vec<f64>>, mut to: Vec<f64>) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let n = rows[0].len();
    let long = |rows: &[Vec<f64>], j: usize| rows.iter().map(|r| r[j] * r[j]).sum::<f64>().sqrt();
    let sizes: Vec<f64> = (0..n).map(|j| long(&rows, j)).collect();
    if sizes.iter().any(|s| !s.is_finite() || *s == 0.0) {
        return None;
    }
    for row in &mut rows {
        row.iter_mut().zip(&sizes).for_each(|(x, s)| *x /= s);
    }
    for j in 0..n {
        let size = long(&rows[j..], j);
        if size < 1e-11 {
            return None;
        }
        let size = if rows[j][j] > 0.0 { -size } else { size };
        let mut mirror: Vec<f64> = rows[j..].iter().map(|r| r[j]).collect();
        mirror[0] -= size;
        let square: f64 = mirror.iter().map(|x| x * x).sum();
        for k in j..n {
            let dot: f64 = rows[j..].iter().zip(&mirror).map(|(r, m)| r[k] * m).sum();
            let much = 2.0 * dot / square;
            let on = rows[j..].iter_mut().zip(&mirror);
            on.for_each(|(r, m)| r[k] -= much * m);
        }
        let dot: f64 = to[j..].iter().zip(&mirror).map(|(t, m)| t * m).sum();
        let much = 2.0 * dot / square;
        let on = to[j..].iter_mut().zip(&mirror);
        on.for_each(|(t, m)| *t -= much * m);
    }
    // now the rows are a triangle
    let back = |to: &[f64]| {
        let mut out = vec![0.0; n];
        for j in (0..n).rev() {
            let rest: f64 = (j + 1..n).map(|k| rows[j][k] * out[k]).sum();
            out[j] = (to[j] - rest) / rows[j][j];
        }
        out
    };
    let mut found = back(&to);
    found.iter_mut().zip(&sizes).for_each(|(x, s)| *x /= s);
    // the columns of the inverse of the triangle
    let inverse: Vec<Vec<f64>> = (0..n)
        .map(|j| {
            back(
                &(0..n)
                    .map(|i| f64::from(u8::from(i == j)))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let spread = |i: usize, j: usize| {
        let sum: f64 = inverse.iter().map(|c| c[i] * c[j]).sum();
        sum / (sizes[i] * sizes[j])
    };
    let spread = (0..n).map(|i| (0..n).map(|j| spread(i, j)).collect());
    Some((found, spread.collect()))
}

/// [`CurveFit::new`] without `::new`: the curve of this kind that is nearest to `points`.
#[allow(non_snake_case)]
#[track_caller]
pub fn CurveFit(points: impl IntoIterator<Item = (f64, f64)>, model: Model) -> CurveFit {
    CurveFit::new(points, model)
}
