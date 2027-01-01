//! Maps that are applied again and again: [`struct@Cobweb`] and [`struct@Bifurcation`].

use fernim_core::coords::{CoordMap, CoordSystem};
use fernim_core::item::{Dots, IntoItem, IntoPaint, Stroke, VItem};
use fernim_core::math::consts::{WHITE, YELLOW};
use fernim_core::math::line_bezier;
use glam::Vec3;
use std::fmt;
use std::sync::Arc;

/// The way of `x`, `f(x)`, `f(f(x))`.. between the curve of `f` and the diagonal: up or down to the
/// curve, and then to the diagonal.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::Cobweb;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().x_range(0.0..=1.0, 0.5).y_range(0.0..=1.0, 0.5).size(6.0, 6.0);
/// let axes = sc.add(axes);
/// let f = |x: f32| 3.2 * x * (1.0 - x);
/// sc.play(Create((axes.plot(f), axes.plot(|x| x))));
/// let web = Cobweb(sc.get(axes), f, 0.1, 30);
/// sc.play(Create(web).duration(4.0));
/// ```
///
/// It is drawn on the axes as they are now. In a [`Redraw`](struct@fernim_core::scene::Redraw), with
/// `cx.get(axes)`, it follows them and any number that changes. If `x` stops being finite, it ends
/// there.
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Cobweb {
    map: CoordMap,
    points: Vec<Vec3>,
    stroke: Stroke,
}

impl fmt::Debug for Cobweb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cobweb")
            .field("points", &self.points.len())
            .finish_non_exhaustive()
    }
}

impl Cobweb {
    /// Applies `f` to `start` this many `times`, on `axes`. It starts on the horizontal axis.
    pub fn new(axes: &impl CoordSystem, f: impl Fn(f32) -> f32, start: f32, times: usize) -> Self {
        let mut points = vec![Vec3::new(start, 0.0, 0.0)];
        let mut x = start;
        for _ in 0..times {
            let next = f(x);
            if !next.is_finite() {
                break;
            }
            points.extend([Vec3::new(x, next, 0.0), Vec3::new(next, next, 0.0)]);
            x = next;
        }
        Self {
            map: axes.coord_map(),
            points,
            stroke: Stroke::new(YELLOW, 2.5),
        }
    }

    /// Sets the stroke, whose width is in pixels of a height of 1080 (default yellow, `2.5`).
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// The drawing: one line, from the start.
    pub fn build(self) -> VItem {
        let mut v = VItem::empty();
        for ends in self.points.windows(2) {
            let (p, q) = (self.map.c2p(ends[0]), self.map.c2p(ends[1]));
            v.points.extend(line_bezier(p, q));
        }
        v.stroke = self.stroke;
        v
    }
}

impl IntoItem for Cobweb {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// Where a map ends up for each value of a parameter: the diagram of its bifurcations.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_dynamics::Bifurcation;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().x_range(2.8..=4.0, 0.2).y_range(0.0..=1.0, 0.5);
/// let axes = sc.add(axes);
/// let logistic = |r: f64, x: f64| r * x * (1.0 - x);
/// let diagram = Bifurcation(sc.get(axes), logistic).columns(200);
/// sc.play(FadeIn(diagram));
/// ```
///
/// It covers the ranges of the axes: the parameter goes along the horizontal one. In each column,
/// `x` starts at 0.5, the map is applied 500 times that are not drawn, and then 100 that are. It is
/// one item of [`Dots`](struct@Dots).
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Bifurcation {
    map: CoordMap,
    f: Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>,
    start: f64,
    columns: usize,
    skipped: usize,
    drawn: usize,
    dots: (fernim_core::item::Paint, f32, f32),
}

impl fmt::Debug for Bifurcation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bifurcation")
            .field("columns", &self.columns)
            .finish_non_exhaustive()
    }
}

impl Bifurcation {
    /// The diagram of `f(parameter, x)` on `axes`.
    pub fn new(
        axes: &impl CoordSystem,
        f: impl Fn(f64, f64) -> f64 + Send + Sync + 'static,
    ) -> Self {
        Self {
            map: axes.coord_map(),
            f: Arc::new(f),
            start: 0.5,
            columns: 800,
            skipped: 500,
            drawn: 100,
            dots: (WHITE.into_paint(), 0.5, 0.8),
        }
    }

    /// Sets the `x` where each column starts (default `0.5`).
    pub fn start(mut self, x: f64) -> Self {
        self.start = x;
        self
    }

    /// Sets for how many values of the parameter it is drawn (default `800`).
    pub fn columns(mut self, n: usize) -> Self {
        self.columns = n;
        self
    }

    /// Sets how many times the map is applied before drawing, and how many are drawn (default `500`
    /// and `100`).
    pub fn times(mut self, skipped: usize, drawn: usize) -> Self {
        (self.skipped, self.drawn) = (skipped, drawn);
        self
    }

    /// Sets the color, the opacity and the radius of the points, in pixels of a height of 1080
    /// (default white, `0.5` and `0.8`).
    pub fn dots(mut self, paint: impl IntoPaint, opacity: f32, radius: f32) -> Self {
        self.dots = (paint.into_paint(), opacity, radius);
        self
    }

    /// The points, from left to right. Those out of the vertical axis are left out, and so is a
    /// point where there is one already.
    pub fn build(self) -> VItem {
        let ((left, right), (low, high)) = (self.map.x_range(), self.map.y_range());
        let mut points = Vec::new();
        for i in 0..self.columns {
            let part = (i as f64 + 0.5) / self.columns as f64;
            let parameter = f64::from(left) + part * f64::from(right - left);
            let mut x = self.start;
            for _ in 0..self.skipped {
                x = (self.f)(parameter, x);
            }
            let mut column = Vec::with_capacity(self.drawn);
            for _ in 0..self.drawn {
                x = (self.f)(parameter, x);
                if x.is_finite() && (low..=high).contains(&(x as f32)) {
                    column.push(x as f32);
                }
            }
            column.sort_by(f32::total_cmp);
            let least = (high - low) * 1e-4;
            column.dedup_by(|a, b| (*a - *b).abs() < least);
            let place = |x: f32| self.map.c2p(Vec3::new(parameter as f32, x, 0.0));
            points.extend(column.into_iter().map(place));
        }
        let (paint, opacity, radius) = self.dots;
        Dots::new(points)
            .radius(radius)
            .fill(paint, opacity)
            .build()
    }
}

impl IntoItem for Bifurcation {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// [`Cobweb::new`] without `::new`: applies `f` to `start` this many `times`, on `axes`.
#[allow(non_snake_case)]
pub fn Cobweb(axes: &impl CoordSystem, f: impl Fn(f32) -> f32, start: f32, times: usize) -> Cobweb {
    Cobweb::new(axes, f, start, times)
}

/// [`Bifurcation::new`] without `::new`: the diagram of `f(parameter, x)` on `axes`.
#[allow(non_snake_case)]
pub fn Bifurcation(
    axes: &impl CoordSystem,
    f: impl Fn(f64, f64) -> f64 + Send + Sync + 'static,
) -> Bifurcation {
    Bifurcation::new(axes, f)
}
