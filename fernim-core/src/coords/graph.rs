//! Curves drawn on axes: [`Curve`], the description, and [`Graph`], the item.

use super::interval::pair;
use super::map::to_f32;
#[cfg(feature = "files")]
use super::on_axes::{DrawnOn, Saved, ordered, sampler, unless};
use super::redraw::{Drawing, follow};
use super::scale::Scale;
use super::{Axes, Axes3D, ComplexPlane, CoordChange, CoordMap, CoordSystem, Interval, PolarPlane};
use crate::item::functions::{DEFAULT_SAMPLES, Sampler, check_samples};
use crate::item::style::{color_setters, outline_setters};
use crate::item::{
    Fill, Interpolate, IntoItem, IntoPaint, Item, ItemExt, Placed, RenderList, Stroke, VItem,
    Visual,
};
use crate::math::consts::WHITE;
use crate::math::expr::Expr;
use crate::scene::{Addable, FrameRect, Scene};
use crate::timeline::Handle;
use glam::Vec3;
use std::f32::consts::TAU;
use std::fmt;
use std::sync::Arc;

/// Coordinates stop here, so that differences between them are finite.
const MAX_COORD: f32 = 1e30;

/// From the parameter to coordinates, which may not be finite.
#[derive(Clone)]
pub(crate) struct CurveFn {
    f: Arc<dyn Fn(f32) -> Vec3 + Send + Sync>,
    /// Its formula, if it was given as text.
    pub(super) expr: Option<Expr>,
    over: Over,
}

/// What the parameter of a [`CurveFn`] is.
#[derive(Clone, Copy, PartialEq)]
enum Over {
    /// The x of its point.
    X,
    /// The angle of its point, whose first coordinate is `r`.
    Angle,
    /// Something of its own.
    Time,
}

impl CurveFn {
    pub(super) fn new(f: impl Fn(f32) -> (f32, f32) + Send + Sync + 'static) -> Self {
        Self::in_space(move |t| {
            let (x, y) = f(t);
            (x, y, 0.0)
        })
    }

    fn in_space(f: impl Fn(f32) -> (f32, f32, f32) + Send + Sync + 'static) -> Self {
        Self {
            f: Arc::new(move |t| within_reach(f(t).into())),
            expr: None,
            over: Over::Time,
        }
    }

    /// The graph of `y = f(x)`.
    pub(super) fn y_of_x(f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        Self {
            over: Over::X,
            ..Self::new(move |x| (x, f(x)))
        }
    }

    /// The curve `r = f(angle)`.
    pub(super) fn r_of_angle(f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        Self {
            over: Over::Angle,
            ..Self::new(move |angle| (f(angle), angle))
        }
    }

    /// Whether its parameter is the angle.
    #[cfg(feature = "files")]
    pub(super) fn is_polar(&self) -> bool {
        self.over == Over::Angle
    }

    /// Whether its parameter is the x of its point.
    pub(super) fn is_y_of_x(&self) -> bool {
        self.over == Over::X
    }

    /// The one of `r = expr`, whose variable is the angle.
    pub(super) fn of_polar_expr(expr: Expr) -> Self {
        Self {
            expr: Some(expr.clone()),
            ..Self::r_of_angle(expr.to_fn())
        }
    }

    /// The graph of `y = expr`.
    pub(super) fn of_expr(expr: Expr) -> Self {
        Self {
            expr: Some(expr.clone()),
            ..Self::y_of_x(expr.to_fn())
        }
    }

    pub(super) fn at(&self, t: f32) -> Vec3 {
        (self.f)(t)
    }

    /// The part of the domain `(lo, hi)` that is somewhere on `map`, if there is any.
    pub(super) fn domain_on(&self, (lo, hi): (f32, f32), map: &CoordMap) -> Option<(f32, f32)> {
        if self.over == Over::X {
            map.within(0, (lo, hi))
        } else {
            (lo < hi).then_some((lo, hi)) // narrower than f32 can tell
        }
    }

    /// Whether a domain that starts at `lo` does so where `map` has no place for it.
    pub(super) fn goes_out(&self, lo: f32, map: &CoordMap) -> bool {
        self.over == Over::X && map.is_out(0, lo)
    }

    /// Its points on `map`, with a domain from [`domain_on`](Self::domain_on). Where `seen` is
    /// false there are none.
    pub(super) fn sample(
        &self,
        sampler: &Sampler,
        (lo, hi): (f32, f32),
        map: &CoordMap,
        seen: impl Fn(f32) -> bool,
    ) -> VItem {
        let f = |t: f32| if seen(t) { self.at(t) } else { Vec3::NAN };
        let mut v = VItem::empty();
        if map.is_linear() {
            sampler.sample(&f, (lo, hi), &mut v);
            v.map_points(&|p| map.c2p(p));
            return v;
        }
        // Even and smooth as it is seen: the handles of a smooth curve of numbers would not be
        // those of the curve of their logarithms.
        let scale = if self.over == Over::X {
            map.scales()[0]
        } else {
            Scale::Linear
        };
        let place = |t: f32| scale.place(t.into()) as f32;
        let mut sampler = sampler.clone();
        sampler.discontinuities.retain(|&t| place(t).is_finite());
        for t in &mut sampler.discontinuities {
            *t = place(*t);
        }
        let f = |t: f32| map.to_places(f(scale.number(t.into()) as f32).as_dvec3());
        sampler.sample(&|t| f(t).as_vec3(), (place(lo), place(hi)), &mut v);
        v.map_points(&|p| to_f32(map.at_places(p.as_dvec3())));
        v
    }
}

/// The coordinates `p`, no farther than [`MAX_COORD`]. What is not finite stays so.
pub(super) fn within_reach(p: Vec3) -> Vec3 {
    if p.is_finite() {
        p.clamp(Vec3::splat(-MAX_COORD), Vec3::splat(MAX_COORD))
    } else {
        p
    }
}

impl fmt::Debug for CurveFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CurveFn(..)")
    }
}

/// A curve on any coordinates.
#[derive(Clone, Debug)]
pub(crate) struct Plot {
    func: CurveFn,
    /// `None` for the x range of the axes, whatever it is.
    domain: Option<(f32, f32)>,
    sampler: Sampler,
    stroke: Stroke,
    fill: Fill,
    backdrop: Option<Stroke>,
}

impl Plot {
    fn new(func: CurveFn, domain: Option<(f32, f32)>) -> Self {
        Self {
            func,
            domain,
            sampler: Sampler {
                samples: DEFAULT_SAMPLES,
                discontinuities: Vec::new(),
                smoothing: true,
            },
            stroke: Stroke::new(WHITE, 4.0),
            fill: Fill::default(),
            backdrop: None,
        }
    }
}

impl Drawing for Plot {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let whole = || match self.func.over {
            Over::Angle => (0.0, TAU),
            _ => map.x_range(),
        };
        let domain = self.domain.unwrap_or_else(whole);
        let domain = self.func.domain_on(domain, map)?;
        let mut v = self.func.sample(&self.sampler, domain, map, |_| true);
        // After moving it: the ends of a gradient are points of the scene.
        v.stroke = self.stroke.clone();
        v.fill = self.fill.clone();
        v.backdrop = self.backdrop.clone();
        Some(v)
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        if self.func.over == Over::Angle {
            return false; // it takes whole turns, whatever is shown
        }
        let is_whole = |(lo, _)| self.func.goes_out(lo, change.to());
        self.domain.is_none_or(is_whole) && change.changes_x_range()
    }

    fn expr(&self) -> Option<&Expr> {
        self.func.expr.as_ref()
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Option<Saved> {
        match self.func.over {
            Over::Angle => PolarCurveData::saved(self),
            _ => CurveData::saved(self),
        }
    }
}

/// The formula of `text`. Panics with the reason if it is not one.
#[track_caller]
pub(super) fn read(text: impl TryInto<Expr, Error: fmt::Display>) -> Expr {
    match text.try_into() {
        Ok(expr) => expr,
        Err(e) => panic!("fernim: {e}"), // not in a closure, which has no caller to track
    }
}

/// Panics unless `min < max` and both are finite.
#[track_caller]
pub(crate) fn check_domain((min, max): (f32, f32)) {
    assert!(
        min.is_finite() && max.is_finite() && min < max,
        "fernim: the range of a curve or a surface needs finite ends with min < max, got \
         {min}..{max}"
    );
}

/// A curve on some axes, to be added to a scene.
///
/// `S` tells how it is made, on [`Axes`](struct@Axes) or on
/// [`Axes3D`](struct@super::Axes3D):
///
/// - `axes.plot(f)` on a [`Handle`] gives a `Curve<Handle<Axes>>`, which
///   [`Scene::add`] draws and attaches to the axes: it follows them. It takes the
///   [`Placement`](crate::item::Placement) that the axes have then, so on axes that
///   are fixed on the screen it is fixed too. If that of the axes is changed later,
///   change that of the curve as well.
/// - `axes.plot(f)` on the item, as in `sc.get(axes).plot(f)`, gives a
///   `Curve<CoordMap>`. It is loose: it stays where the axes were, in the scene. It
///   becomes a [`VItem`] or a [`Graph`] with `.into()`. Use it inside
///   [`Scene::always_redraw`]. It has no placement: on axes that are fixed on the
///   screen use [`fixed`](crate::item::ItemExt::fixed) too. On axes that face the
///   camera it cannot lie on them:
///   [`facing`](crate::item::ItemExt::facing) is from the center of the curve and
///   not from that of the axes.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(0.5..=4.0, 1.0));
/// let curve = sc.add(axes.plot(|x| 1.0 / x).discontinuities([0.0]).stroke(BLUE, 4.0));
/// sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
/// assert_eq!(sc.get(curve).root().subpath_ranges().len(), 2); // cut at 0
///
/// let loose: VItem = sc.get(axes).plot(f32::sin).into();
/// assert!((loose.width() - 12.0).abs() < 1e-3);
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Curve<S> {
    on: S,
    plot: Plot,
}

impl<S> Curve<S> {
    pub(super) fn y_of_x(on: S, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        let plot = Plot::new(CurveFn::y_of_x(f), None);
        Self { on, plot }
    }

    fn of_expr(on: S, expr: Expr) -> Self {
        let plot = Plot::new(CurveFn::of_expr(expr), None);
        Self { on, plot }
    }

    /// The curve `r = f(angle)`.
    pub(super) fn r_of_angle(on: S, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        let plot = Plot::new(CurveFn::r_of_angle(f), None);
        Self { on, plot }
    }

    /// The same one from text.
    #[track_caller]
    pub(super) fn of_polar_expr(on: S, expr: impl TryInto<Expr, Error: fmt::Display>) -> Self {
        let plot = Plot::new(CurveFn::of_polar_expr(read(expr)), None);
        Self { on, plot }
    }

    #[track_caller]
    pub(super) fn parametric(
        on: S,
        f: impl Fn(f32) -> (f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Self {
        let t = pair(t);
        check_domain(t);
        let plot = Plot::new(CurveFn::new(f), Some(t));
        Self { on, plot }
    }

    #[track_caller]
    pub(super) fn in_space(
        on: S,
        f: impl Fn(f32) -> (f32, f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Self {
        let t = pair(t);
        check_domain(t);
        let plot = Plot::new(CurveFn::in_space(f), Some(t));
        Self { on, plot }
    }

    /// The formula of the curve, if it is from
    /// [`plot_expr`](crate::timeline::Handle::plot_expr). A closure cannot be read.
    pub fn expr(&self) -> Option<&Expr> {
        self.plot.func.expr.as_ref()
    }

    /// Draws the curve only from `min` to `max`, whatever the range of the axes
    /// is. By default it covers the x range of the axes and follows it.
    ///
    /// In a parametric curve it replaces the range of the parameter.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let curve = sc.add(axes.plot(f32::sin).domain(0.0..=PI));
    /// assert!((sc.get(curve).root().width() - PI).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn domain(mut self, range: impl Into<Interval>) -> Self {
        let Interval(min, max) = range.into();
        check_domain((min, max));
        self.plot.domain = Some((min, max));
        self
    }

    /// Sets how many points of the function are taken (default 200), evenly
    /// spread over the range. The curve goes through all of them.
    /// Discontinuities add a few.
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 1 000 000.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        check_samples(n);
        self.plot.sampler.samples = n;
        self
    }

    /// Values of x, or of the parameter, where the curve is cut, such as the
    /// pole of `1/x`. They can be out of the range, for when it changes.
    ///
    /// Where the function gives NaN or infinity the curve is cut anyway, but a
    /// pole between two samples is joined by an almost vertical line.
    pub fn discontinuities(mut self, xs: impl IntoIterator<Item = f32>) -> Self {
        self.plot.sampler.discontinuities = xs.into_iter().collect();
        self
    }

    /// Whether the curve is smooth (default) or made of straight segments
    /// between samples.
    pub fn smoothing(mut self, on: bool) -> Self {
        self.plot.sampler.smoothing = on;
        self
    }

    /// Sets the paint and width of the stroke (default white, 4).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.plot.stroke.paint = paint.into_paint();
        self.plot.stroke.width = width;
        self
    }
    outline_setters!(plot.stroke, plot.backdrop);
    color_setters!(plot.stroke, plot.fill);

    /// Fills the region between the curve and the segment that joins its ends
    /// (default none).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.plot.fill.paint = paint.into_paint();
        self.plot.fill.opacity = opacity;
        self
    }
}

impl IntoItem for Curve<CoordMap> {
    type Item = Graph;
    fn into_item(self) -> Graph {
        Graph::new(Arc::new(self.plot), &self.on)
    }
}

impl From<Curve<CoordMap>> for Graph {
    fn from(c: Curve<CoordMap>) -> Graph {
        c.into_item()
    }
}

impl From<Curve<CoordMap>> for VItem {
    fn from(c: Curve<CoordMap>) -> VItem {
        c.into_item().root
    }
}

/// A [`Curve`] as it is in a file: that of a formula, which can be drawn again.
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CurveData {
    expr: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    domain: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    samples: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    discontinuities: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    smoothing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
}

#[cfg(feature = "files")]
impl DrawnOn for CurveData {
    const NAME: &'static str = "Curve";
    type On = Axes;
    type Drawing = Plot;

    fn of(plot: &Plot) -> Option<Self> {
        let default = Plot::new(plot.func.clone(), None);
        Some(Self {
            expr: plot.func.expr.clone()?,
            domain: plot.domain,
            samples: unless(plot.sampler.samples, &DEFAULT_SAMPLES),
            discontinuities: plot.sampler.discontinuities.clone(),
            smoothing: unless(plot.sampler.smoothing, &true),
            stroke: unless(plot.stroke.clone(), &default.stroke),
            fill: unless(plot.fill.clone(), &default.fill),
            backdrop: plot.backdrop.clone(),
        })
    }

    fn drawing(self) -> Result<Plot, String> {
        let domain = self.domain.map(|(a, b)| ordered(a, b)).transpose()?;
        let mut plot = Plot::new(CurveFn::of_expr(self.expr), domain);
        plot.sampler = sampler(self.samples, self.discontinuities, self.smoothing)?;
        plot.stroke = self.stroke.unwrap_or(plot.stroke);
        plot.fill = self.fill.unwrap_or(plot.fill);
        plot.backdrop = self.backdrop;
        Ok(plot)
    }
}

/// The one of a [`PolarPlane`], whose formula gives `r` for the angle `x`.
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct PolarCurveData(CurveData);

#[cfg(feature = "files")]
impl DrawnOn for PolarCurveData {
    const NAME: &'static str = "PolarCurve";
    type On = PolarPlane;
    type Drawing = Plot;

    fn of(plot: &Plot) -> Option<Self> {
        CurveData::of(plot).map(Self)
    }

    fn drawing(self) -> Result<Plot, String> {
        let func = CurveFn::of_polar_expr(self.0.expr.clone());
        Ok(Plot {
            func,
            ..self.0.drawing()?
        })
    }
}

#[cfg(feature = "files")]
impl Curve<Handle<Axes>> {
    super::on_axes::live!(plot);
}

#[cfg(feature = "files")]
impl Curve<Handle<PolarPlane>> {
    super::on_axes::live!(plot);
}

impl Addable for Curve<Handle<Axes>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.plot), self.on, scene, visible)
    }
}

impl Addable for Curve<Handle<Axes3D>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.plot), self.on, scene, visible)
    }
}

impl Addable for Curve<Handle<PolarPlane>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.plot), self.on, scene, visible)
    }
}

impl Addable for Curve<Handle<ComplexPlane>> {
    type Item = Graph;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
        Graph::add_on(Arc::new(self.plot), self.on, scene, visible)
    }
}

/// The item of a [`Curve`]: a [`VItem`] that remembers its function.
///
/// Areas, [`Riemann`](super::Riemann) rectangles and the other shapes that
/// explain a curve are `Graph`s too, and so are the
/// [surfaces](super::SurfacePlot) on axes in space. What follows holds for them, but they
/// have bounds of their own: what makes them be drawn again is that the axis
/// where they end moves. Dashed lines are drawn again on any change of the
/// axes, and tangents, secants and areas between curves never.
///
/// Those made from the handle of some axes take the
/// [`Placement`](crate::item::Placement) that these have when they are added.
///
/// Attached to axes ([`Scene::attach`]), as those of `axes.plot(..)` are, it
/// moves with them. When their x range changes, the function is sampled over
/// the new one, so the curve always goes from side to side. It keeps its style
/// and any shift, and stays half drawn if [`Create`](struct@crate::anim::Create) or
/// [`Write`](struct@crate::anim::Write) is running.
///
/// That is as long as it is the curve of its function. If it is scaled,
/// rotated or bent, it is only stretched with the axes. So it is after a
/// [`Transform`](struct@crate::anim::Transform), even into the same curve.
/// During [`GrowFromCenter`](struct@crate::anim::GrowFromCenter) and the like,
/// [`Indicate`](struct@crate::anim::Indicate) or [`ApplyWave`](struct@crate::anim::ApplyWave)
/// that is so for a while, and if the x range changes at the same time the
/// curve jumps when they end. If the range changes earlier in the same `play`,
/// a change of shape starts from what is seen, and the curve is not sampled
/// again, even if the change undoes itself as with
/// [`there_and_back`](crate::math::rate::there_and_back). In a `play` of its
/// own, such a change leaves the curve as it was. Moving or reshaping only a
/// part of the drawing is different: the rest goes back to its old bounds,
/// stretched, so use another `play` for that.
///
/// It is stretched too if it has a range of its own ([`Curve::domain`]) or is
/// parametric, but then it still shows its function.
///
/// While the function has no values in the range, the curve has no points, and
/// a change of shape made then is lost. In the same `play` as the change of
/// range it is kept, but from then on the curve is seen, out of the axes. A
/// `shift` is always kept, but do not use `move_to` or other steps that need to
/// know where the curve is: without points, it counts as being at the origin.
///
/// To go on with another function, use
/// [`ReplacementTransform`](struct@crate::anim::ReplacementTransform):
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let curve = sc.add(axes.plot(f32::sin));
/// let next = sc.add_hidden(axes.plot(f32::cos).stroke(RED, 4.0));
/// sc.play(ReplacementTransform(curve, next));
/// sc.play(axes.anim().x_range(0.0..=20.0, 5.0));
/// let end = *sc.get(next).root().points.last().unwrap();
/// assert!((end - sc.get(axes).c2p(20.0, 20f32.cos())).length() < 1e-3);
/// ```
#[derive(Clone)]
pub struct Graph {
    root: VItem,
    drawing: Arc<dyn Drawing>,
}

impl Graph {
    /// The formula of the function that it is sampled from, if it was given as text, with
    /// [`plot_expr`](crate::timeline::Handle::plot_expr).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let curve = sc.add(axes.plot_expr("x^2"));
    /// assert_eq!(sc.get(curve).expr().unwrap().as_str(), "x^2");
    /// ```
    ///
    /// It is `None` for a closure, and for areas, tangents and the other shapes, also with text. A
    /// [`Transform`](struct@crate::anim::Transform) changes how the curve looks and not its
    /// function, so it keeps this too.
    pub fn expr(&self) -> Option<&Expr> {
        self.drawing.expr()
    }

    pub(crate) fn new(drawing: Arc<dyn Drawing>, map: &CoordMap) -> Self {
        let mut root = drawing.draw(map).unwrap_or_default();
        root.marks = map.corners().to_vec();
        Self { root, drawing }
    }

    /// The same, on axes that are `placed` like that.
    pub(crate) fn placed(drawing: Arc<dyn Drawing>, map: &CoordMap, placed: Placed) -> Self {
        let mut graph = Self::new(drawing, map);
        if placed != Placed::World {
            placed.set_on(&mut graph.root);
        }
        graph
    }

    /// Draws `drawing` on `axes` and adds it to `scene`, attached to them and with
    /// the placement they have.
    pub(crate) fn add_on<S: CoordSystem>(
        drawing: Arc<dyn Drawing>,
        axes: Handle<S>,
        scene: &mut Scene,
        visible: bool,
    ) -> Handle<Self> {
        #[cfg(feature = "files")]
        let saved = drawing.saved();
        let on = scene.get(axes);
        let placed = Placed::of(on.root(), Placed::World);
        let graph = Self::placed(drawing, &on.coord_map(), placed);
        #[cfg(feature = "files")]
        if let Some(saved) = saved {
            let h = scene.quietly(|scene| graph.attach(axes).add_to(scene, visible));
            scene.said_object(h, visible, saved.name, &saved.on(axes.id));
            return h;
        }
        let h = graph.attach(axes).add_to(scene, visible);
        scene.said_note(
            "a graph",
            "its function is a closure, so the file has it as it is drawn now",
        );
        h
    }
}

impl fmt::Debug for Graph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Graph")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Item for Graph {
    crate::anim::fields::mixed!();

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    crate::anim::fields::saved_visual!();
}

impl Visual for Graph {
    /// As it is drawn. That of a formula on some axes is a [`CurveData`] instead.
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        self.root.describe().or_else(|why| {
            // a group of solids is one if nothing else is in it, and the marks are only for this
            let mut root = self.root.clone();
            root.marks.clear();
            root.describe().map_err(|_| why)
        })
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn follow(&mut self, change: &CoordChange) {
        follow(&mut self.root, &*self.drawing, change);
    }
}

impl From<Graph> for VItem {
    fn from(g: Graph) -> VItem {
        g.root
    }
}

impl Interpolate for Graph {
    /// Interpolates what is drawn. The function is that of `other` from `t = 1`
    /// on, and that of `self` before.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let last = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            drawing: last.drawing.clone(),
        }
    }
}

impl Axes {
    /// The curve `y = f(x)` over the x range, as the axes are now. It does not
    /// follow them: for that, call it on the handle
    /// ([`Handle::plot`](crate::timeline::Handle::plot)).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let k = sc.add(ValueTracker(1.0));
    /// let wave = sc.add(VItem::empty());
    /// sc.always_redraw(wave, move |cx| {
    ///     let k = cx.value(k);
    ///     cx.get(axes).plot(move |x| (k * x).sin()).stroke(YELLOW, 4.0)
    /// });
    /// sc.play(k.anim().value(3.0));
    /// assert!((sc.get(wave).points[0].y - (3.0f32 * -6.0).sin()).abs() < 1e-3);
    /// ```
    pub fn plot(&self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<CoordMap> {
        Curve::y_of_x(self.coord_map(), f)
    }

    /// [`plot`](Self::plot) of a formula written as text. See
    /// [`Handle::plot_expr`](crate::timeline::Handle::plot_expr).
    ///
    /// # Panics
    ///
    /// If the text is not a formula.
    #[track_caller]
    pub fn plot_expr(&self, expr: impl TryInto<Expr, Error: fmt::Display>) -> Curve<CoordMap> {
        Curve::of_expr(self.coord_map(), read(expr))
    }

    /// The curve of the points `(x, y) = f(t)`, with `t` over the range given,
    /// as the axes are now. See [`plot`](Self::plot).
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        &self,
        f: impl Fn(f32) -> (f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<CoordMap> {
        Curve::parametric(self.coord_map(), f, pair(t))
    }
}

impl Handle<Axes> {
    /// The curve `y = f(x)` over the x range of these axes, attached to them
    /// when it is added. See [`Curve`] for its options and [`Graph`] for how it
    /// follows the axes.
    ///
    /// While the x range changes, `f` is called about 400 times per frame, twice
    /// for each sample. A curve that is added while the axes are squashed is
    /// drawn squashed, and stays so.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0));
    /// let curve = sc.add_hidden(axes.plot(|x| x * x).stroke(BLUE, 4.0));
    /// sc.play(Create(curve));
    /// sc.play((
    ///     axes.anim().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0),
    ///     curve.anim().color(RED),
    /// ));
    /// let start = sc.get(curve).root().points[0];
    /// assert!((start - sc.get(axes).c2p(-3.0, 9.0)).length() < 1e-3);
    /// ```
    pub fn plot(self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<Self> {
        Curve::y_of_x(self, f)
    }

    /// The curve of a formula written as text, such as `"x^2 - 1"` or `"2 sin(pi x)"`.
    /// [`Expr`] says what it can have.
    ///
    /// It is the same curve as that of [`plot`](Self::plot), with the same options, and it
    /// remembers the text ([`Curve::expr`], [`Graph::expr`]).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0));
    /// let curve = sc.add(axes.plot_expr("x^2").stroke(BLUE, 4.0));
    /// let start = sc.get(curve).root().points[0];
    /// assert!((start - sc.get(axes).c2p(-2.0, 4.0)).length() < 1e-3);
    /// ```
    ///
    /// It also takes an [`Expr`]. For a text that comes from someone else, read it first
    /// with [`Expr::parse`], which gives an error and does not panic:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// # let mut sc = Scene::new(SceneConfig::default());
    /// # let axes = sc.add(Axes());
    /// match Expr::parse("x^2 +") {
    ///     Ok(f) => drop(sc.add(axes.plot_expr(f))),
    ///     Err(e) => assert_eq!(e.message(), "there is nothing after `+`"),
    /// }
    /// ```
    ///
    /// # Panics
    ///
    /// If the text is not a formula, with the reason and the place.
    #[track_caller]
    pub fn plot_expr(self, expr: impl TryInto<Expr, Error: fmt::Display>) -> Curve<Self> {
        Curve::of_expr(self, read(expr))
    }

    /// The curve of the points `(x, y) = f(t)`, with `t` over the range given,
    /// attached to these axes when it is added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let circle = sc.add(axes.parametric(|t| (t.cos(), t.sin()), 0.0..=TAU));
    /// sc.play(axes.anim().x_range(-3.0..=3.0, 1.0)); // now an ellipse
    /// assert!((sc.get(circle).root().width() - 4.0).abs() < 1e-2);
    /// ```
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        self,
        f: impl Fn(f32) -> (f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<Self> {
        Curve::parametric(self, f, pair(t))
    }
}
