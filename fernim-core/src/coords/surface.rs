//! Surfaces drawn on axes in space: [`SurfacePlot`].

use super::graph::{check_domain, within_reach};
use super::interval::pair;
use super::redraw::Drawing;
use super::scale::Scale;
use super::{Axes3D, CoordChange, CoordMap, CoordSystem, Graph, Interval};
use crate::item::{IntoColor, IntoItem, IntoPaint, Paint, Surface, VItem, into_colors};
use crate::math::color::Color;
use crate::math::consts::BLUE;
use crate::scene::{Addable, Scene};
use crate::timeline::Handle;
use glam::Vec3;
use std::fmt;
use std::sync::Arc;

/// From the two parameters to coordinates, which may not be finite.
type SheetFn = Arc<dyn Fn(f32, f32) -> Vec3 + Send + Sync>;

/// What is drawn of it.
#[derive(Clone, Copy, Debug)]
enum Look {
    Sheet,
    Wireframe,
    Dots,
}

/// A surface on any coordinates.
#[derive(Clone)]
struct Sheet {
    func: SheetFn,
    /// Whether what it takes is the x and the y of its point.
    over_xy: bool,
    /// `None` for the x range of the axes, whatever it is.
    u: Option<(f32, f32)>,
    /// `None` for their y range.
    v: Option<(f32, f32)>,
    resolution: (usize, usize),
    fill: Paint,
    opacity: f32,
    shine: f32,
    /// Instead of the paint, from the first z of the axes to the last one.
    colorscale: Vec<Color>,
    checkerboard: Option<[Color; 2]>,
    look: Look,
}

impl Sheet {
    fn new(
        f: impl Fn(f32, f32) -> (f32, f32, f32) + Send + Sync + 'static,
        u: Option<(f32, f32)>,
        v: Option<(f32, f32)>,
    ) -> Self {
        Self {
            func: Arc::new(move |u, v| within_reach(f(u, v).into())),
            over_xy: false,
            u,
            v,
            resolution: (32, 32),
            fill: BLUE.into(),
            opacity: 1.0,
            shine: 0.0,
            colorscale: Vec::new(),
            checkerboard: None,
            look: Look::Sheet,
        }
    }

    /// The colors, at the heights that they are for.
    fn paint(&self, map: &CoordMap) -> Paint {
        match self.colorscale[..] {
            [] => self.fill.clone(),
            [color] => color.into(),
            _ => {
                let middle = |(lo, hi): (f32, f32)| lo + (hi - lo) / 2.0;
                let (x, y) = (middle(map.x_range()), middle(map.y_range()));
                let (low, high) = map.z_range();
                let at = |z| map.c2p(Vec3::new(x, y, z));
                Paint::gradient(at(low), at(high), &self.colorscale)
            }
        }
    }
}

impl Drawing for Sheet {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let u = self.u.unwrap_or_else(|| map.x_range());
        let v = self.v.unwrap_or_else(|| map.y_range());
        let (u, v) = if self.over_xy {
            (map.within(0, u)?, map.within(1, v)?)
        } else {
            (u, v)
        };
        if u.0 >= u.1 || v.0 >= v.1 {
            return None; // narrower than f32 can tell
        }
        // the cells are even as they are seen
        let scales = if self.over_xy {
            map.scales()
        } else {
            [Scale::Linear; 3]
        };
        let place = |i: usize, x: f32| scales[i].place(x.into()) as f32;
        let (u, v) = (
            (place(0, u.0), place(0, u.1)),
            (place(1, v.0), place(1, v.1)),
        );
        let number = move |i: usize, x: f32| scales[i].number(x.into()) as f32;
        let (func, places) = (self.func.clone(), map.clone());
        let at = move |u: f32, v: f32| {
            let c = func(number(0, u), number(1, v));
            // rounding would make a number of what is not one
            if c.is_finite() {
                places.c2p(c)
            } else {
                Vec3::NAN
            }
        };
        let mut surface = Surface::new(at)
            .u_range(u.0..=u.1)
            .v_range(v.0..=v.1)
            .resolution(self.resolution.0, self.resolution.1)
            .fill(self.paint(map), self.opacity)
            .shine(self.shine);
        if let Some(colors) = self.checkerboard {
            surface = surface.checkerboard(colors);
        }
        Some(match self.look {
            Look::Sheet => surface.build(),
            Look::Wireframe => surface.wireframe(),
            Look::Dots => surface.dots(),
        })
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        let is_whole = |axis: usize, range: Option<(f32, f32)>| {
            range.is_none_or(|(lo, _)| self.over_xy && change.to().is_out(axis, lo))
        };
        is_whole(0, self.u) && change.changes_x_range()
            || is_whole(1, self.v) && change.changes_y_range()
    }
}

/// A surface on some [`Axes3D`](struct@Axes3D), to be added to a scene.
///
/// As for a [`Curve`](super::Curve), `S` tells how it is made:
///
/// - `axes.plot_surface(f)` on a [`Handle`] gives a `SurfacePlot<Handle<Axes3D>>`, which
///   [`Scene::add`] draws and attaches to the axes: it follows them.
/// - `axes.plot_surface(f)` on the item, as in `cx.get(axes).plot_surface(f)`, gives a
///   `SurfacePlot<CoordMap>`. It is loose: it stays where the axes were. Use it inside a
///   [`Redraw`](struct@crate::scene::Redraw).
///
/// In both cases the item is a [`Graph`]. It covers the ranges of x and y of the axes, and when
/// they change its function is sampled over the new ones, as a curve does. A surface with
/// ranges of its own is only stretched. What goes over or under the range of z is drawn too, out
/// of the axes.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes3D().z_range(0.0..=50.0, 10.0));
/// let bowl = axes
///     .plot_surface(|x, y| x * x + y * y)
///     .colorscale([BLUE, GREEN, YELLOW])
///     .on(&mut sc);
/// sc.play(Create(bowl));
/// // the corner is as high as the axes
/// assert!((sc.get(bowl).root().edge(OUT).z - 3.0).abs() < 1e-4);
/// ```
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct SurfacePlot<S> {
    on: S,
    sheet: Sheet,
}

impl<S> SurfacePlot<S> {
    fn of_height(on: S, f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static) -> Self {
        let mut sheet = Sheet::new(move |x, y| (x, y, f(x, y)), None, None);
        sheet.over_xy = true;
        Self { on, sheet }
    }

    #[track_caller]
    fn parametric(
        on: S,
        f: impl Fn(f32, f32) -> (f32, f32, f32) + Send + Sync + 'static,
        u: impl Into<Interval>,
        v: impl Into<Interval>,
    ) -> Self {
        let (u, v) = (pair(u), pair(v));
        check_domain(u);
        check_domain(v);
        let sheet = Sheet::new(f, Some(u), Some(v));
        Self { on, sheet }
    }

    /// Draws it only from `min` to `max` of its first parameter, which is x unless the surface
    /// is [parametric](Handle::parametric_surface).
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn u_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(min, max) = range.into();
        check_domain((min, max));
        self.sheet.u = Some((min, max));
        self
    }

    /// Like [`u_range`](Self::u_range), for the second parameter, which is y unless the surface
    /// is parametric.
    ///
    /// # Panics
    ///
    /// Like [`u_range`](Self::u_range).
    #[track_caller]
    pub fn v_range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(min, max) = range.into();
        check_domain((min, max));
        self.sheet.v = Some((min, max));
        self
    }

    /// Sets how many cells there are along each parameter (default 32 by 32). See
    /// [`Surface::resolution`].
    pub fn resolution(mut self, nu: usize, nv: usize) -> Self {
        self.sheet.resolution = (nu, nv);
        self
    }

    /// Sets the paint and its opacity (default blue and opaque), in the place of a
    /// [`colorscale`](Self::colorscale). See [`Surface::fill`].
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        (self.sheet.fill, self.sheet.opacity) = (paint.into_paint(), opacity);
        self.sheet.colorscale.clear();
        self
    }

    /// Sets its opacity and leaves its colors. See [`Surface::fill`].
    pub fn fill_opacity(mut self, opacity: f32) -> Self {
        self.sheet.opacity = opacity;
        self
    }

    /// Sets how much it shines. See [`Surface::shine`].
    pub fn shine(mut self, shine: f32) -> Self {
        self.sheet.shine = shine;
        self
    }

    /// Paints each point by its height: with the first color at the first z of the axes, the last
    /// color at the last z, and the others between them.
    ///
    /// Each color stays at its z if the range changes.
    #[track_caller]
    pub fn colorscale(mut self, colors: impl IntoIterator<Item: IntoColor>) -> Self {
        self.sheet.colorscale = into_colors(colors);
        self
    }

    /// Paints the cells in turn with these two colors. See [`Surface::checkerboard`].
    pub fn checkerboard(mut self, colors: [Color; 2]) -> Self {
        self.sheet.checkerboard = Some(colors);
        self
    }

    /// Draws the sides of its cells as lines, without anything between them. See
    /// [`Surface::wireframe`].
    pub fn wireframe(mut self) -> Self {
        self.sheet.look = Look::Wireframe;
        self
    }

    /// Draws only the corners of its cells. See [`Surface::dots`].
    pub fn dots(mut self) -> Self {
        self.sheet.look = Look::Dots;
        self
    }
}

impl<S: fmt::Debug> fmt::Debug for SurfacePlot<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SurfacePlot")
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl IntoItem for SurfacePlot<CoordMap> {
    type Item = Graph;
    fn into_item(self) -> Graph {
        Graph::new(Arc::new(self.sheet), &self.on)
    }
}

impl From<SurfacePlot<CoordMap>> for VItem {
    fn from(s: SurfacePlot<CoordMap>) -> VItem {
        s.into_item().into()
    }
}

impl Addable for SurfacePlot<Handle<Axes3D>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.sheet), self.on, scene, visible)
    }
}

impl Axes3D {
    /// The surface `z = f(x, y)` over the ranges of x and y, as the axes are now. It does not
    /// follow them: for that, call it on the handle
    /// ([`Handle::plot_surface`](crate::timeline::Handle::plot_surface)).
    pub fn plot_surface(
        &self,
        f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static,
    ) -> SurfacePlot<CoordMap> {
        SurfacePlot::of_height(self.coord_map(), f)
    }

    /// The surface of the points `(x, y, z) = f(u, v)`, with `u` and `v` over the ranges given,
    /// as the axes are now. See [`plot_surface`](Self::plot_surface).
    ///
    /// # Panics
    ///
    /// If a range is empty or not finite.
    #[track_caller]
    pub fn parametric_surface(
        &self,
        f: impl Fn(f32, f32) -> (f32, f32, f32) + Send + Sync + 'static,
        u: impl Into<Interval>,
        v: impl Into<Interval>,
    ) -> SurfacePlot<CoordMap> {
        SurfacePlot::parametric(self.coord_map(), f, pair(u), pair(v))
    }
}

impl Handle<Axes3D> {
    /// The surface `z = f(x, y)` over the ranges of x and y of these axes, attached to them when
    /// it is added. See [`SurfacePlot`] for its options and for how it follows the axes.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes3D().x_range(-2.0..=2.0, 1.0).y_range(-2.0..=2.0, 1.0));
    /// let saddle = sc.add(axes.plot_surface(|x, y| x * x - y * y).resolution(20, 20));
    /// sc.play(axes.anim().z_range(-4.0..=4.0, 2.0));
    /// let corner = sc.get(saddle).root().points[10]; // x = 0, y = -2
    /// assert!((corner - sc.get(axes).c2p(0.0, -2.0, -4.0)).length() < 1e-4);
    /// ```
    pub fn plot_surface(
        self,
        f: impl Fn(f32, f32) -> f32 + Send + Sync + 'static,
    ) -> SurfacePlot<Self> {
        SurfacePlot::of_height(self, f)
    }

    /// The surface of the points `(x, y, z) = f(u, v)`, with `u` and `v` over the ranges given,
    /// attached to these axes when it is added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes3D());
    /// let tube = |u: f32, v: f32| (u.cos(), u.sin(), v);
    /// let tube = sc.add(axes.parametric_surface(tube, 0.0..=TAU, 0.0..=2.0));
    /// assert!((sc.get(tube).root().edge(OUT).z - 2.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If a range is empty or not finite.
    #[track_caller]
    pub fn parametric_surface(
        self,
        f: impl Fn(f32, f32) -> (f32, f32, f32) + Send + Sync + 'static,
        u: impl Into<Interval>,
        v: impl Into<Interval>,
    ) -> SurfacePlot<Self> {
        SurfacePlot::parametric(self, f, pair(u), pair(v))
    }
}
