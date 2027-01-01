//! [`struct@BoxPlot`]: the quartiles of some data.

use crate::summary::{Summary, sorted};
use fernim_core::coords::{CoordMap, CoordSystem};
use fernim_core::item::{Circle, Fill, IntoItem, IntoPaint, Paint, Stroke, VItem};
use fernim_core::math::consts::{BLUE, WHITE};
use glam::Vec3;
use std::fmt;

/// The quartiles of some numbers of the horizontal axis, as a box with a line at the median. The
/// whiskers go to the last numbers that are no farther from the box than one and a half times its
/// length, and each one that is farther is a dot.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::BoxPlot;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.0..=20.0, 5.0).y_range(0.0..=3.0, 1.0));
/// let one = BoxPlot(sc.get(axes), [2.0, 4.0, 5.0, 5.5, 7.0, 18.0]).at(1.0);
/// sc.play(FadeIn(one));
/// ```
///
/// Its parts are the box, the line of the median, the whiskers, and the dots in a group. It is
/// drawn on the axes as they are now.
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct BoxPlot {
    map: CoordMap,
    data: Vec<f64>,
    y: f64,
    height: f64,
    fill: (Paint, f32),
    stroke: Stroke,
}

impl fmt::Debug for BoxPlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoxPlot")
            .field("data", &self.data.len())
            .field("y", &self.y)
            .finish_non_exhaustive()
    }
}

impl BoxPlot {
    /// That of `data`, on `axes`.
    ///
    /// # Panics
    ///
    /// If there are none, or one is not finite.
    #[track_caller]
    pub fn new(axes: &impl CoordSystem, data: impl IntoIterator<Item: Into<f64>>) -> Self {
        Self {
            map: axes.coord_map(),
            data: sorted(data),
            y: 0.0,
            height: 0.6,
            fill: (BLUE.into_paint(), 0.6),
            stroke: Stroke::new(WHITE, 3.0),
        }
    }

    /// Sets the height of its middle, in the coordinates of the axes (default `0.0`).
    pub fn at(mut self, y: f64) -> Self {
        self.y = y;
        self
    }

    /// Sets how high the box is, in the coordinates of the axes (default `0.6`).
    pub fn height(mut self, height: f64) -> Self {
        self.height = height;
        self
    }

    /// Sets the paint and the opacity of the box (default blue, `0.6`). The dots have the same
    /// paint.
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.fill = (paint.into_paint(), opacity);
        self
    }

    /// Sets the stroke, whose width is in pixels of a height of 1080 (default white, `3.0`).
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// The drawing.
    pub fn build(self) -> VItem {
        let all = Summary::new(self.data.iter().copied());
        let (low, high) = (all.first_quartile, all.third_quartile);
        let reach = 1.5 * (high - low);
        let is_near = |x: &&f64| (low - reach..=high + reach).contains(*x);
        let mut near = self.data.iter().filter(is_near);
        let first = near.next().map_or(low, |x| x.min(low));
        let last = near.next_back().map_or(high, |x| x.max(high));

        let half = self.height / 2.0;
        let at = |x: f64, y: f64| self.map.c2p(Vec3::new(x as f32, (self.y + y) as f32, 0.0));
        let line = |lines: &[&[(f64, f64)]]| {
            let mut v = VItem::empty();
            for corners in lines {
                let corners: Vec<_> = corners.iter().map(|(x, y)| at(*x, *y)).collect();
                v.start_new_path(corners[0]);
                v.add_points_as_corners(&corners[1..]).finish_path();
            }
            v.stroke = self.stroke.clone();
            v
        };
        let mut around = line(&[&[
            (low, -half),
            (low, half),
            (high, half),
            (high, -half),
            (low, -half),
        ]]);
        around.fill = Fill::new(self.fill.0.clone(), self.fill.1);
        let median = line(&[&[(all.median, -half), (all.median, half)]]);
        let whiskers = line(&[
            &[(low, 0.0), (first, 0.0)],
            &[(first, -half / 2.0), (first, half / 2.0)],
            &[(high, 0.0), (last, 0.0)],
            &[(last, -half / 2.0), (last, half / 2.0)],
        ]);
        let far = self.data.iter().filter(|x| !is_near(x)).map(|&x| {
            let mut dot = Circle::new(0.05).build();
            dot.move_to(at(x, 0.0));
            dot.fill = Fill::new(self.fill.0.clone(), 1.0);
            dot.stroke.width = 0.0;
            dot
        });
        let far = VItem::group(far.collect());
        VItem::group(vec![around, median, whiskers, far])
    }
}

impl IntoItem for BoxPlot {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// [`BoxPlot::new`] without `::new`: that of `data`, on `axes`.
#[allow(non_snake_case)]
#[track_caller]
pub fn BoxPlot(axes: &impl CoordSystem, data: impl IntoIterator<Item: Into<f64>>) -> BoxPlot {
    BoxPlot::new(axes, data)
}
