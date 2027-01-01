//! [`ImplicitCurve`]: where a function of the two coordinates of some axes is 0.

use super::map::to_f32;
use super::redraw::Drawing;
use super::{Axes, CoordChange, CoordMap, CoordSystem, Graph};
use crate::item::implicit::{DEFAULT_CELLS, cells, check_cells, through, zero_lines};
use crate::item::style::{color_setters, outline_setters};
use crate::item::{Fill, IntoItem, IntoPaint, Stroke, VItem};
use crate::math::consts::WHITE;
use crate::scene::{Addable, Scene};
use crate::timeline::Handle;
use glam::{DVec2, DVec3, Vec3};
use std::fmt;
use std::sync::Arc;

#[derive(Clone)]
struct Implicit {
    f: Arc<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    samples: usize,
    smoothing: bool,
    stroke: Stroke,
    fill: Fill,
    backdrop: Option<Stroke>,
}

impl fmt::Debug for Implicit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Implicit(..)")
    }
}

impl Drawing for Implicit {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let [x, y, _] = map.place_ranges();
        let (lo, hi) = (DVec2::new(x.0, y.0), DVec2::new(x.1, y.1));
        // even as they are seen, and not in numbers
        let place = |p: DVec2| DVec3::new(p.x, p.y, 0.0);
        let along = |to: DVec2| {
            let side = map.at_places(place(to)) - map.at_places(place(lo));
            side.length()
        };
        let size = DVec2::new(along(DVec2::new(hi.x, lo.y)), along(DVec2::new(lo.x, hi.y)));
        if !size.is_finite() {
            return None;
        }
        let f = |p: DVec2| {
            let c = map.numbers_at(place(p));
            f64::from((self.f)(c.x as f32, c.y as f32))
        };
        let lines = zero_lines(&f, lo, hi, cells(size, self.samples));
        let on_map = |line: Vec<DVec2>| -> Vec<Vec3> {
            let points = line.into_iter().map(|p| to_f32(map.at_places(place(p))));
            points.collect()
        };
        let lines: Vec<Vec<Vec3>> = lines.into_iter().map(on_map).collect();
        Some(VItem {
            stroke: self.stroke.clone(),
            fill: self.fill.clone(),
            backdrop: self.backdrop.clone(),
            ..through(&lines, self.smoothing)
        })
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        change.changes_x_range() || change.changes_y_range()
    }
}

/// The curve where `f(x, y)` is 0 on some axes, from
/// [`plot_implicit`](crate::timeline::Handle::plot_implicit). It is a [`Graph`] when it is added,
/// and follows the axes: it is looked for again in all of them when a range changes.
///
/// See [`ImplicitFunction`](struct@crate::item::ImplicitFunction) for what it can find.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct ImplicitCurve<S> {
    on: S,
    plot: Implicit,
}

impl<S> ImplicitCurve<S> {
    fn new(on: S, f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> Self {
        let plot = Implicit {
            f: Arc::new(f),
            samples: DEFAULT_CELLS,
            smoothing: true,
            stroke: Stroke::new(WHITE, 4.0),
            fill: Fill::default(),
            backdrop: None,
        };
        Self { on, plot }
    }

    /// Sets in how many cells the longest side of the axes is looked at (default 128).
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 4096.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        check_cells(n);
        self.plot.samples = n;
        self
    }

    /// Whether the curve is smooth (default) or made of straight segments, for one with corners.
    pub fn smoothing(mut self, on: bool) -> Self {
        self.plot.smoothing = on;
        self
    }

    /// Sets the paint and width of the stroke (default white, 4).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        (self.plot.stroke.paint, self.plot.stroke.width) = (paint.into_paint(), width);
        self
    }

    /// Fills what is inside of each piece (default none).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        (self.plot.fill.paint, self.plot.fill.opacity) = (paint.into_paint(), opacity);
        self
    }
    outline_setters!(plot.stroke, plot.backdrop);
    color_setters!(plot.stroke, plot.fill);
}

impl IntoItem for ImplicitCurve<CoordMap> {
    type Item = Graph;
    fn into_item(self) -> Graph {
        Graph::new(Arc::new(self.plot), &self.on)
    }
}

impl From<ImplicitCurve<CoordMap>> for VItem {
    fn from(c: ImplicitCurve<CoordMap>) -> VItem {
        c.into_item().into()
    }
}

impl Addable for ImplicitCurve<Handle<Axes>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.plot), self.on, scene, visible)
    }
}

impl Axes {
    /// The curve where `f(x, y)` is 0, as the axes are now. It does not follow them: for that,
    /// call it on the handle ([`Handle::plot_implicit`](crate::timeline::Handle::plot_implicit)).
    pub fn plot_implicit(
        &self,
        f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static,
    ) -> ImplicitCurve<CoordMap> {
        ImplicitCurve::new(self.coord_map(), f)
    }
}

impl Handle<Axes> {
    /// The curve of the points of these axes where `f(x, y)` is 0, attached to them when it is
    /// added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(-3.0..=3.0, 1.0).size(6.0, 6.0));
    /// let curve = axes.plot_implicit(|x, y| y * y - x * x * x + x).color(BLUE);
    /// let curve = sc.add(curve);
    /// assert_eq!(sc.get(curve).root().subpath_ranges().len(), 2); // an oval and a branch
    /// sc.play(axes.anim().x_range(-1.5..=1.5, 1.0).y_range(-1.5..=1.5, 1.0));
    /// ```
    pub fn plot_implicit(
        self,
        f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static,
    ) -> ImplicitCurve<Self> {
        ImplicitCurve::new(self, f)
    }
}
