//! Curves where a function of two variables is 0, and [`struct@ImplicitFunction`].

use super::style::{IntoPaint, color_setters, outline_setters};
use super::{Fill, Stroke, VItem};
use crate::coords::{Interval, check_domain};
use crate::math::consts::WHITE;
use glam::{DVec2, Vec3};
use std::sync::Arc;

/// Cells along the longest side of a curve that says nothing about them.
pub(crate) const DEFAULT_CELLS: usize = 128;

/// Panics unless a curve can be looked for in `n` cells.
#[track_caller]
pub(crate) fn check_cells(n: usize) {
    assert!(
        (2..=4096).contains(&n),
        "fernim: an implicit curve needs between 2 and 4096 samples, got {n}"
    );
}

/// How many cells there are along each side of `size`, with `n` along the longest one. They are
/// more or less square.
pub(crate) fn cells(size: DVec2, n: usize) -> (usize, usize) {
    let most = size.max_element();
    let along = |side: f64| {
        let part = if most > 0.0 { side / most } else { 1.0 };
        ((n as f64 * part).round() as usize).clamp(2, n)
    };
    (along(size.x), along(size.y))
}

/// The lines where `f` is 0 between `lo` and `hi`. One that closes has its first point at the
/// end too.
///
/// It looks at the corners of `(nx, ny)` cells. A line goes through each side whose ends have
/// different signs, at the place where `f` changes between them. If it jumps there instead of
/// going through 0, as `1 / x` does, there is no line.
pub(crate) fn zero_lines(
    f: &dyn Fn(DVec2) -> f64,
    lo: DVec2,
    hi: DVec2,
    (nx, ny): (usize, usize),
) -> Vec<Vec<DVec2>> {
    let step = (hi - lo) / DVec2::new(nx as f64, ny as f64);
    let at = |i: usize, j: usize| {
        // the last ones are exactly at the edge
        let on = |i: usize, n: usize, lo: f64, hi: f64, step: f64| {
            if i == n { hi } else { lo + step * i as f64 }
        };
        DVec2::new(on(i, nx, lo.x, hi.x, step.x), on(j, ny, lo.y, hi.y, step.y))
    };
    let row = nx + 1;
    let values: Vec<f64> = (0..row * (ny + 1))
        .map(|k| f(at(k % row, k / row)))
        .collect();
    let value = |i: usize, j: usize| values[j * row + i];

    // The sides that go right from each corner, and then those that go up.
    let up = row * (ny + 1);
    let mut crossings: Vec<Option<DVec2>> = vec![None; 2 * up];
    for j in 0..=ny {
        for i in 0..=nx {
            let mut look = |to: (usize, usize), side: usize| {
                let ends = (at(i, j), at(to.0, to.1));
                crossings[side] = crossing(f, ends, (value(i, j), value(to.0, to.1)));
            };
            if i < nx {
                look((i + 1, j), j * row + i);
            }
            if j < ny {
                look((i, j + 1), up + j * row + i);
            }
        }
    }

    // Each crossing is joined to one in each of the two cells of its side.
    let mut joined: Vec<[Option<usize>; 2]> = vec![[None; 2]; 2 * up];
    let mut join = |a: usize, b: usize| {
        for (from, to) in [(a, b), (b, a)] {
            let [first, second] = &mut joined[from];
            *(if first.is_none() { first } else { second }) = Some(to);
        }
    };
    for j in 0..ny {
        for i in 0..nx {
            let k = j * row + i;
            let sides = [k, up + k + 1, k + row, up + k]; // below, right, above, left
            let found: Vec<usize> = sides
                .into_iter()
                .filter(|&s| crossings[s].is_some())
                .collect();
            match *found {
                [a, b] => join(a, b),
                [below, right, above, left] => {
                    // two lines: what is in the middle says which corners are together
                    let middle = f(at(i, j) + step / 2.0) >= 0.0;
                    if middle == (value(i, j) >= 0.0) {
                        join(below, right);
                        join(above, left);
                    } else {
                        join(left, below);
                        join(right, above);
                    }
                }
                _ => {}
            }
        }
    }

    // First the lines with ends, and then those that close.
    let mut seen = vec![false; 2 * up];
    let mut lines = Vec::new();
    for closed in [false, true] {
        for start in 0..2 * up {
            let ends = joined[start].iter().flatten().count();
            if seen[start] || ends == 0 || (ends == 2) != closed {
                continue;
            }
            let mut line = Vec::new();
            let mut next = Some(start);
            while let Some(k) = next {
                seen[k] = true;
                line.extend(crossings[k]);
                next = joined[k].iter().flatten().copied().find(|&n| !seen[n]);
            }
            if closed {
                line.push(line[0]);
            }
            let line = without_near(&line, step.min_element() * 1e-2);
            if line.len() > 1 {
                lines.push(line);
            }
        }
    }
    lines
}

/// Where `f`, which is `(fa, fb)` at `(a, b)`, goes through 0 between them.
fn crossing(
    f: &dyn Fn(DVec2) -> f64,
    (a, b): (DVec2, DVec2),
    (fa, fb): (f64, f64),
) -> Option<DVec2> {
    let same = (fa >= 0.0) == (fb >= 0.0);
    if same || !fa.is_finite() || !fb.is_finite() {
        return None;
    }
    let (mut from, mut to) = (0.0, 1.0);
    let (mut before, mut after) = (fa, fb);
    // As many as an `f32` can tell. More would not find a better one.
    for _ in 0..24 {
        let middle = (from + to) / 2.0;
        let value = f(a.lerp(b, middle));
        if !value.is_finite() {
            return None;
        }
        if (value >= 0.0) == (fa >= 0.0) {
            (from, before) = (middle, value);
        } else {
            (to, after) = (middle, value);
        }
    }
    let jumps = (after - before).abs() > 0.05 * (fb - fa).abs();
    (!jumps).then(|| a.lerp(b, (from + to) / 2.0))
}

/// `line` without the points nearer than `near` to the one before. The ends stay.
fn without_near(line: &[DVec2], near: f64) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(line.len());
    for &p in line {
        if out.last().is_none_or(|q| q.distance(p) > near) {
            out.push(p);
        }
    }
    if let (Some(last), true) = (line.last(), out.len() > 1) {
        *out.last_mut().expect("it has some") = *last;
    }
    out
}

/// An item with a curve through the points of each line, smooth or not, and no style.
pub(crate) fn through(lines: &[Vec<Vec3>], smooth: bool) -> VItem {
    let mut out = VItem::empty();
    for line in lines {
        let n = line.len() - 1;
        let closed = line[0] == line[n];
        // the direction of the line at each point: that of the parabola through it and the two next
        // to it, which can be at very different distances
        let way = |i: usize| {
            let before = match i {
                0 if closed => Some(line[0] - line[n - 1]),
                0 => None,
                _ => Some(line[i] - line[i - 1]),
            };
            let after = match i {
                _ if i < n => Some(line[i + 1] - line[i]),
                _ if closed => Some(line[1] - line[0]),
                _ => None,
            };
            let way = match (before, after) {
                (Some(a), Some(b)) => {
                    let (long, longer) = (a.length(), b.length());
                    a / long * longer + b / longer * long
                }
                (a, b) => a.or(b).unwrap_or_default(),
            };
            way.normalize_or_zero()
        };
        if !out.points.is_empty() {
            out.subpath_starts.push(out.points.len());
        }
        for i in 0..n {
            let (a, b) = (line[i], line[i + 1]);
            let third = (b - a) / 3.0;
            let (from, to) = if smooth && n > 1 {
                let long = third.length();
                (way(i) * long, way(i + 1) * long)
            } else {
                (third, third)
            };
            out.points.extend([a, a + from, b - to, b]);
        }
    }
    out
}

/// The curve of the points where `f(x, y)` is 0, such as `x² + y² - 1` for a circle.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let circle = ImplicitFunction(|x, y| x * x + y * y - 4.0).color(YELLOW).build();
/// assert!((circle.width() - 4.0).abs() < 1e-3);
/// ```
///
/// It is looked for in the whole frame, or where [`x_range`](Self::x_range) and
/// [`y_range`](Self::y_range) say. It can be in several pieces. What is smaller than a cell of
/// [`samples`](Self::samples) may be missing, and so are the points where `f` touches 0 without
/// changing its sign, as `(x - y)²` does.
///
/// On some axes there is [`plot_implicit`](crate::timeline::Handle::plot_implicit).
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct ImplicitFunction {
    f: Arc<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    x: (f32, f32),
    y: (f32, f32),
    samples: usize,
    smoothing: bool,
    stroke: Stroke,
    fill: Fill,
    backdrop: Option<Stroke>,
}

impl std::fmt::Debug for ImplicitFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("ImplicitFunction");
        d.field("x", &self.x).field("y", &self.y);
        d.finish_non_exhaustive()
    }
}

impl ImplicitFunction {
    /// The white curve where `f` is 0.
    pub fn new(f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> Self {
        Self {
            f: Arc::new(f),
            x: (-64.0 / 9.0, 64.0 / 9.0),
            y: (-4.0, 4.0),
            samples: DEFAULT_CELLS,
            smoothing: true,
            stroke: Stroke::new(WHITE, 4.0),
            fill: Fill::default(),
            backdrop: None,
        }
    }

    /// Sets where `x` is looked for (default the width of the frame).
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn x_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(from, to) = range.into();
        check_domain((from, to));
        self.x = (from, to);
        self
    }

    /// Sets where `y` is looked for (default the height of the frame).
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn y_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(from, to) = range.into();
        check_domain((from, to));
        self.y = (from, to);
        self
    }

    /// Sets in how many cells the longest side is looked at (default 128).
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 4096.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        check_cells(n);
        self.samples = n;
        self
    }

    /// Whether the curve is smooth (default) or made of straight segments, for one with corners.
    pub fn smoothing(mut self, on: bool) -> Self {
        self.smoothing = on;
        self
    }

    /// Sets the paint and width of the stroke (default white, 4).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        (self.stroke.paint, self.stroke.width) = (paint.into_paint(), width);
        self
    }

    /// Fills what is inside of each piece (default none). One that does not close is filled up to
    /// the segment between its ends.
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        (self.fill.paint, self.fill.opacity) = (paint.into_paint(), opacity);
        self
    }
    outline_setters!(stroke, backdrop);
    color_setters!(stroke, fill);

    /// Builds the item.
    pub fn build(self) -> VItem {
        let lo = DVec2::new(self.x.0.into(), self.y.0.into());
        let hi = DVec2::new(self.x.1.into(), self.y.1.into());
        let f = |p: DVec2| f64::from((self.f)(p.x as f32, p.y as f32));
        let lines = zero_lines(&f, lo, hi, cells(hi - lo, self.samples));
        let to = |p: DVec2| Vec3::new(p.x as f32, p.y as f32, 0.0);
        let lines: Vec<Vec<Vec3>> = lines
            .into_iter()
            .map(|line| line.into_iter().map(to).collect())
            .collect();
        VItem {
            stroke: self.stroke,
            fill: self.fill,
            backdrop: self.backdrop,
            ..through(&lines, self.smoothing)
        }
    }
}

impl From<ImplicitFunction> for VItem {
    fn from(b: ImplicitFunction) -> VItem {
        b.build()
    }
}

impl super::IntoItem for ImplicitFunction {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// Short for [`ImplicitFunction::new`].
#[allow(non_snake_case)]
pub fn ImplicitFunction(f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> ImplicitFunction {
    ImplicitFunction::new(f)
}
