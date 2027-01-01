//! Function builders: curves sampled from `f(t)` or `f(x)`, turned into a
//! [`VItem`] with `.build()` or `.into()`.

use super::style::{IntoPaint, color_setters, outline_setters};
use super::surface::into_vitem;
use super::{Fill, Stroke, VItem};
use crate::coords::{Interval, check_domain};
use crate::math::consts::WHITE;
use glam::Vec3;
use std::sync::Arc;

/// Most samples that a curve takes.
pub(crate) const MAX_SAMPLES: usize = 1_000_000;

/// Samples of a curve that says nothing about them.
pub(crate) const DEFAULT_SAMPLES: usize = 200;

/// Panics unless a curve can have `n` samples.
#[track_caller]
pub(crate) fn check_samples(n: usize) {
    assert!(
        (2..=MAX_SAMPLES).contains(&n),
        "fernim: a curve needs between 2 and {MAX_SAMPLES} samples, got {n}"
    );
}

/// Turns functions of one parameter into curves.
#[derive(Clone, Debug)]
pub(crate) struct Sampler {
    /// How many over the whole range. They are spread evenly over each stretch, at most as far apart
    /// as that. Made for a range that is animated: samples move little by little with it, stretches
    /// reach the edge of the domain of the function, and the curve does not overshoot next to a
    /// pole.
    pub(crate) samples: usize,
    /// Where the curve is cut. Those outside the range do not count.
    pub(crate) discontinuities: Vec<f32>,
    pub(crate) smoothing: bool,
}

impl Sampler {
    /// Distance on each side of a discontinuity where sampling stops.
    const EPSILON: f32 = 1e-4;

    /// Adds to `out`, which has no points yet, the curve of `f` over
    /// `t_min..=t_max`: a subpath for each stretch without discontinuities or
    /// values that are not finite.
    pub(crate) fn sample(
        &self,
        f: &dyn Fn(f32) -> Vec3,
        (t_min, t_max): (f32, f32),
        out: &mut VItem,
    ) {
        let mut jumps = self.discontinuities.clone();
        // The value at an end may be the one after the jump.
        jumps.retain(|&j| j >= t_min && j <= t_max);
        jumps.sort_by(f32::total_cmp);

        // Intervals of continuity: [t_min, j1-ε], [j1+ε, j2-ε], ..., [jn+ε, t_max].
        let step = (f64::from(t_max) - f64::from(t_min)) / (self.samples - 1) as f64;
        let mut bounds = vec![t_min];
        for &j in &jumps {
            // a gap that is not seen in narrow ranges, nor lost far from 0
            let gap = Self::EPSILON.min(step as f32 / 100.0);
            bounds.extend([(j - gap).min(j.next_down()), (j + gap).max(j.next_up())]);
        }
        bounds.push(t_max);

        for pair in bounds.chunks_exact(2) {
            let (t1, t2) = (pair[0], pair[1]);
            if t2 <= t1 {
                continue;
            }
            let runs = finite_runs(f, &even_samples(t1, t2, step), t_max - t_min);
            for pts in runs.into_iter().filter(|r| r.len() >= 2) {
                let mut seg = VItem::empty();
                seg.start_new_path(pts[0]);
                seg.add_points_as_corners(&pts[1..]);
                seg.finish_path();
                if self.smoothing {
                    seg.make_smooth();
                    limit_handles(&mut seg.points);
                }
                if !out.points.is_empty() {
                    out.subpath_starts.push(out.points.len());
                }
                out.points.extend(seg.points);
            }
        }
    }
}

/// Samples `t1..=t2` evenly, at most `step` apart.
fn even_samples(t1: f32, t2: f32, step: f64) -> Vec<f32> {
    let (start, len) = (f64::from(t1), f64::from(t2) - f64::from(t1));
    let n = (len / step - 1e-6).ceil().max(1.0) as usize;
    let mut ts: Vec<f32> = (0..=n)
        .map(|i| (start + len * i as f64 / n as f64) as f32)
        .collect();
    ts.dedup(); // far from 0 there may not be so many numbers
    ts
}

/// The points of `f` at `ts`, cut where they are not finite. Each run goes on
/// to the edge of the domain of `f`, which is rarely at a sample: `sqrt` starts
/// at 0 whatever the samples are. `width` is that of the whole range.
fn finite_runs(f: &dyn Fn(f32) -> Vec3, ts: &[f32], width: f32) -> Vec<Vec<Vec3>> {
    let points: Vec<Vec3> = ts.iter().map(|&t| f(t)).collect();
    let mut runs = Vec::new();
    let mut next = 0;
    for run in points.chunk_by(|p, q| p.is_finite() == q.is_finite()) {
        let (mut i, mut j) = (next, next + run.len() - 1);
        next = j + 1;
        if !run[0].is_finite() {
            continue;
        }
        let edge = |good: usize, bad: Option<usize>| {
            let bad = bad.and_then(|b| ts.get(b));
            bad.and_then(|&bad| domain_edge(f, ts[good], bad))
        };
        let (start, end) = (edge(i, i.checked_sub(1)), edge(j, Some(j + 1)));
        // The edge takes the place of a sample next to it.
        if i < j && start.is_some_and(|e| ts[i] - e < (ts[i] - ts[i - 1]) / 2.0) {
            i += 1;
        }
        if i < j && end.is_some_and(|e| e - ts[j] < (ts[j + 1] - ts[j]) / 2.0) {
            j -= 1;
        }
        let mut out = Vec::new();
        if let Some(e) = start {
            out.extend(points_from_edge(f, e, ts[i], width));
        }
        out.extend_from_slice(&points[i..=j]);
        if let Some(e) = end {
            out.extend(points_from_edge(f, e, ts[j], width).into_iter().rev());
        }
        runs.push(out);
    }
    runs
}

/// How far the domain of `f` goes from `good` towards `bad`, two consecutive
/// samples. `None` if no further than `good`.
///
/// It goes on until there are no more numbers in between, which next to 0 takes
/// some 150 steps and elsewhere some 20. If it stopped before, the edge would
/// depend on where the samples are, and move with the range.
fn domain_edge(f: &dyn Fn(f32) -> Vec3, good: f32, bad: f32) -> Option<f32> {
    let (mut inside, mut outside) = (good, bad);
    for _ in 0..200 {
        let mid = inside + (outside - inside) / 2.0;
        if mid == inside || mid == outside {
            break;
        }
        if f(mid).is_finite() {
            inside = mid;
        } else {
            outside = mid;
        }
    }
    (inside != good).then_some(inside)
}

/// The points of `f` at the edge of its domain and on the way to `t`, which is
/// left out. They are closer together near the edge, where functions such as
/// `sqrt` and `ln` are vertical. `width` is that of the whole range.
fn points_from_edge(f: &dyn Fn(f32) -> Vec3, edge: f32, t: f32, width: f32) -> Vec<Vec3> {
    let parts = [1.0 / 64.0, 1.0 / 16.0, 0.25];
    let points = parts.map(|k| f(edge + (t - edge) * k));
    let first = end_at_edge(f, edge, t, width);
    let points = std::iter::once(first).chain(points);
    points.filter(|p| p.is_finite()).collect()
}

/// Where the curve that comes from `t` ends: at `edge`, as `sqrt` does, or a
/// little before if `f` goes far in that stretch. `ln` would end at y = -103,
/// and its center, from which it is scaled, would be out of the frame. "A
/// little" is a millionth of `width`, but in a wide range no more than 1e-5:
/// `ln` would end inside the frame.
fn end_at_edge(f: &dyn Fn(f32) -> Vec3, edge: f32, t: f32, width: f32) -> Vec3 {
    let (last, len) = (f(edge), f64::from(t) - f64::from(edge));
    let (width, most) = (f64::from(width), len.abs());
    let inside = |by: f64| value_between(f, f64::from(edge) + by.copysign(len));
    let before = inside((width * 1e-6).min(1e-5).min(most / 128.0));
    // At a distance that does not depend on where the samples are.
    let further = inside((width / 512.0).min(most));
    // Each coordinate on its own: their units have nothing to do with each other.
    let size = |v: Vec3| v.abs().max(Vec3::splat(f32::MIN_POSITIVE));
    let far = ((last - before).abs() / size(before - further)).max_element();
    // Roots are below 0.5, and `ln` at 0 is above 10. In between it goes little
    // by little, so that the end does not jump when the range changes.
    let end = last.lerp(before, (far * 2.0 - 1.0).clamp(0.0, 1.0));
    if end.is_finite() { end } else { last }
}

/// `f` at `t`, interpolated between the two nearest `f32`. Far from 0 they are
/// so far apart that a point next to an edge would move in steps.
fn value_between(f: &dyn Fn(f32) -> Vec3, t: f64) -> Vec3 {
    let a = t as f32;
    let b = if f64::from(a) < t {
        a.next_up()
    } else {
        a.next_down()
    };
    let part = (t - f64::from(a)) / (f64::from(b) - f64::from(a));
    f(a).lerp(f(b), part as f32)
}

/// Shortens the handles that [`VItem::make_smooth`] makes too long where a very
/// steep curve meets a flat one. After the pole of `1/x`, the samples may go
/// from 10000 to 50 to 25, and the curve would dive far below 0 in between.
///
/// Along each coordinate, a handle is at most as long as the largest of the two
/// nearest segments on either side of its anchor.
fn limit_handles(points: &mut [Vec3]) {
    let sizes: Vec<Vec3> = points
        .chunks_exact(4)
        .map(|c| (c[3] - c[0]).abs())
        .collect();
    let size = |i: Option<usize>| i.and_then(|i| sizes.get(i)).map_or(Vec3::ZERO, |s| *s);
    for i in 1..sizes.len() {
        let before = sizes[i - 1].max(size(i.checked_sub(2)));
        let after = sizes[i].max(size(Some(i + 1)));
        let most = before.min(after);
        let anchor = points[4 * i];
        for h in [4 * i - 2, 4 * i + 1] {
            points[h] = anchor + (points[h] - anchor).clamp(-most, most);
        }
    }
}

/// A curve `t ↦ f(t)` in space, sampled over a range of `t`.
///
/// Declared discontinuities split the curve into separate subpaths. Samples where
/// `f` is NaN or infinite are dropped and also break the curve, so the item never
/// holds non-finite points (runs of fewer than 2 samples vanish).
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let circle = ParametricFunction(|t| Vec3::new(t.cos(), t.sin(), 0.0))
///     .t_range(0.0..=TAU)
///     .stroke(YELLOW, 2.0)
///     .build();
/// assert!((circle.width() - 2.0).abs() < 0.05);
/// ```
#[derive(Clone)]
pub struct ParametricFunction {
    func: Arc<dyn Fn(f32) -> Vec3 + Send + Sync>,
    range: Interval,
    samples: usize,
    discontinuities: Vec<f32>,
    smoothing: bool,
    stroke: Stroke,
    fill: Fill,
    backdrop: Option<Stroke>,
}

impl ParametricFunction {
    /// Creates a curve from `f`, over `t` in `[0, 1]`.
    pub fn new(f: impl Fn(f32) -> Vec3 + Send + Sync + 'static) -> Self {
        Self {
            func: Arc::new(f),
            range: Interval(0.0, 1.0),
            samples: DEFAULT_SAMPLES,
            discontinuities: Vec::new(),
            smoothing: true,
            stroke: Stroke::new(WHITE, 4.0),
            fill: Fill::default(),
            backdrop: None,
        }
    }

    /// Sets the range of the parameter.
    ///
    /// # Panics
    ///
    /// If it is empty or not finite.
    #[track_caller]
    pub fn t_range(mut self, range: impl Into<Interval>) -> Self {
        self.range = range.into();
        check_domain((self.range.0, self.range.1));
        self
    }

    /// Sets how many points of the function are taken (default 200), evenly spread over the range.
    /// The curve goes through all of them. Discontinuities add a few.
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 1 000 000.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        check_samples(n);
        self.samples = n;
        self
    }

    /// Parameter values where the curve jumps (like `tan` at π/2); each one starts a new subpath.
    pub fn discontinuities(mut self, ts: impl IntoIterator<Item = f32>) -> Self {
        self.discontinuities = ts.into_iter().collect();
        self
    }

    /// Sets stroke paint and width.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke.paint = paint.into_paint();
        self.stroke.width = width;
        self
    }
    outline_setters!(stroke, backdrop);
    color_setters!(stroke, fill);

    /// Sets fill paint and opacity.
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.fill.paint = paint.into_paint();
        self.fill.opacity = opacity;
        self
    }

    /// Whether to smooth the joins between samples (default `true`).
    pub fn smoothing(mut self, on: bool) -> Self {
        self.smoothing = on;
        self
    }

    /// Samples the function and builds the item.
    pub fn build(self) -> VItem {
        let mut out = VItem {
            stroke: self.stroke,
            fill: self.fill,
            backdrop: self.backdrop,
            ..VItem::empty()
        };
        let sampler = Sampler {
            samples: self.samples,
            discontinuities: self.discontinuities,
            smoothing: self.smoothing,
        };
        sampler.sample(&*self.func, (self.range.0, self.range.1), &mut out);
        out
    }
}

/// The graph of `y = f(x)` as a curve `(x, f(x), 0)`.
///
/// Samples where `f` is NaN or infinite (like `ln` at 0) are dropped and break the
/// curve into separate subpaths, so the item never holds non-finite points.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let graph = FunctionGraph(|x| x.sin())
///     .x_range(-3.0..=3.0)
///     .stroke(BLUE, 3.0)
///     .build();
/// assert!((graph.width() - 6.0).abs() < 1e-3);
/// ```
#[derive(Clone)]
pub struct FunctionGraph {
    inner: ParametricFunction,
}

impl FunctionGraph {
    /// Creates the graph of `f` over `x` in `[-8, 8]`.
    pub fn new(f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        let inner = ParametricFunction::new(move |x| Vec3::new(x, f(x), 0.0)).t_range(-8.0..=8.0);
        Self { inner }
    }

    /// Sets the range of x.
    ///
    /// # Panics
    ///
    /// If it is empty or not finite.
    #[track_caller]
    pub fn x_range(mut self, range: impl Into<Interval>) -> Self {
        self.inner = self.inner.t_range(range);
        self
    }

    /// Sets how many points of the function are taken (default 200), evenly spread over the range.
    /// The curve goes through all of them. Discontinuities add a few.
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 1 000 000.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        self.inner = self.inner.samples(n);
        self
    }

    /// x values where `f` jumps (like `tan` at π/2); each one starts a new subpath.
    pub fn discontinuities(mut self, xs: impl IntoIterator<Item = f32>) -> Self {
        self.inner = self.inner.discontinuities(xs);
        self
    }

    /// Sets stroke paint and width.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.inner = self.inner.stroke(paint, width);
        self
    }
    outline_setters!(inner.stroke, inner.backdrop);
    color_setters!(inner.stroke, inner.fill);

    /// Sets fill paint and opacity.
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.inner = self.inner.fill(paint, opacity);
        self
    }

    /// Whether to smooth the joins between samples (default `true`).
    pub fn smoothing(mut self, on: bool) -> Self {
        self.inner = self.inner.smoothing(on);
        self
    }

    /// Samples the function and builds the item.
    pub fn build(self) -> VItem {
        self.inner.build()
    }
}

into_vitem!(ParametricFunction, FunctionGraph);

crate::short::short! {
    ParametricFunction (f: impl Fn(f32) -> Vec3 + Send + Sync + 'static) -> ParametricFunction;
    FunctionGraph (f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> FunctionGraph;
}
