//! Shapes that explain a curve: [`Area`], [`Riemann`] rectangles, tangents and
//! secants ([`SlopeLine`]) and lines from a point to the axes ([`AxisLine`]).

mod planes;
#[cfg(feature = "files")]
pub(super) mod saved;

use super::Interval;
use super::graph::{CurveFn, read};
use super::interval::pair;
use super::map::to_f32;
#[cfg(feature = "files")]
use super::on_axes::{DrawnOn, Saved};
use super::redraw::Drawing;
use super::{Axes, ComplexPlane, CoordChange, CoordMap, CoordSystem, Graph, PolarPlane};
use crate::item::functions::{DEFAULT_SAMPLES, Sampler, check_samples};
use crate::item::style::{color_setters, outline_setters};
use crate::item::{Fill, IntoColor, IntoItem, IntoPaint, Paint, Stroke, VItem};
use crate::math::bezier::arc_bezier_points;
use crate::math::color::Color;
use crate::math::consts::{BLUE, TAU, WHITE};
use crate::math::expr::Expr;
use crate::scene::{Addable, Scene};
use crate::timeline::Handle;
use glam::{DVec3, Vec3};
use std::fmt;
use std::sync::Arc;

/// Most rectangles that [`Riemann`] takes.
const MAX_RECTANGLES: usize = 100_000;

/// How far a tangent, or a secant beyond its points, goes to each side.
const OVERHANG: f64 = 1.5;

/// A dash and the gap after it, as in [`DashedLine`](crate::item::DashedLine).
const DASH: f64 = 0.2;
/// A line has no more dashes than these: it may come from very far.
const MAX_DASHES: f64 = 1000.0;

/// The ends of `(a, b)` in order. Panics if they are equal or not finite.
#[track_caller]
fn ordered((a, b): (f32, f32)) -> (f32, f32) {
    assert!(
        a.is_finite() && b.is_finite() && a != b,
        "fernim: the bounds have to be finite and different, got {a} and {b}"
    );
    (a.min(b), a.max(b))
}

/// The points of a straight curve.
fn segment(a: DVec3, b: DVec3) -> [Vec3; 4] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|t| to_f32(a.lerp(b, t)))
}

fn styled(stroke: &Stroke, fill: &Fill, backdrop: &Option<Stroke>) -> VItem {
    let mut v = VItem::empty();
    v.stroke = stroke.clone();
    v.fill = fill.clone();
    v.backdrop = backdrop.clone();
    v
}

// The conversions of a description into an item: loose if it is on a
// `CoordMap`, and attached if it is on a handle.
macro_rules! conversions {
    ($($shape:ident),+) => {$(
        impl IntoItem for $shape<CoordMap> {
            type Item = Graph;
            fn into_item(self) -> Graph {
                Graph::new(Arc::new(self.drawing), &self.on)
            }
        }

        impl From<$shape<CoordMap>> for Graph {
            fn from(s: $shape<CoordMap>) -> Graph {
                s.into_item()
            }
        }

        impl From<$shape<CoordMap>> for VItem {
            fn from(s: $shape<CoordMap>) -> VItem {
                s.into_item().into()
            }
        }

    )+};
}

conversions!(Area, Riemann, SlopeLine, AxisLine);

macro_rules! attached {
    ($($shape:ident on $axes:ident),+) => {$(
        #[cfg(feature = "files")]
        impl $shape<Handle<$axes>> {
            super::on_axes::live!();
        }
        attached!(@add $shape on $axes);
    )+};
    (@add $shape:ident on $axes:ident) => {
        impl Addable for $shape<Handle<$axes>> {
            type Item = Graph;
            fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
                Graph::add_on(Arc::new(self.drawing), self.on, scene, visible)
            }
        }
    };
}

attached!(Area on Axes, Riemann on Axes, SlopeLine on Axes, AxisLine on Axes);
attached!(Area on PolarPlane, Riemann on PolarPlane, SlopeLine on PolarPlane);
attached!(AxisLine on ComplexPlane);
// without `live`: those of a path have no formula
attached!(@add SlopeLine on ComplexPlane);

// ---- Areas ----

#[derive(Clone, Debug)]
pub(crate) struct Region {
    top: CurveFn,
    /// `None` for the x axis, or for the center of a polar plane.
    bottom: Option<CurveFn>,
    bounds: (f32, f32),
    sampler: Sampler,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Region {
    fn new(top: CurveFn, bottom: Option<CurveFn>, bounds: (f32, f32)) -> Self {
        Self {
            top,
            bottom,
            bounds,
            sampler: Sampler {
                samples: DEFAULT_SAMPLES,
                discontinuities: Vec::new(),
                smoothing: true,
            },
            stroke: Stroke::new(WHITE, 0.0),
            backdrop: None,
            fill: Fill::new(BLUE, 0.3),
        }
    }

    /// The curve of `f` where `other` has values too. So both curves have the
    /// same subpaths, and those go through the same values of x.
    fn edge(&self, f: &CurveFn, other: &CurveFn, bounds: (f32, f32), map: &CoordMap) -> VItem {
        let seen = |x: f32| map.to_places(other.at(x).as_dvec3()).is_finite();
        f.sample(&self.sampler, bounds, map, seen)
    }

    /// Adds to `v` what is between a part of the curve and the center of a polar plane.
    fn add_sector(v: &mut VItem, curve: &[Vec3], center: Vec3) {
        let (first, last) = (curve[0], curve[curve.len() - 1]);
        v.subpath_starts.push(v.points.len());
        v.points.extend(curve);
        if !is_same_place(first, last, curve) {
            let side = |a: Vec3, b: Vec3| segment(a.as_dvec3(), b.as_dvec3());
            v.points.extend(side(last, center));
            v.points.extend(side(center, first));
        }
    }
}

/// Whether two points of a curve are the same one, but for rounding.
fn is_same_place(a: Vec3, b: Vec3, curve: &[Vec3]) -> bool {
    let size = curve.iter().map(|p| p.distance(a)).fold(0.0, f32::max);
    a.distance(b) <= 1e-4 * size
}

impl Drawing for Region {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let axis = map.crossing().y as f32;
        let axis = CurveFn::y_of_x(move |_| axis);
        let bottom = self.bottom.as_ref().unwrap_or(&axis);
        let Some(bounds) = self.top.domain_on(self.bounds, map) else {
            // one that a formula makes grow from nothing
            return Some(styled(&self.stroke, &self.fill, &self.backdrop));
        };
        let (top, bottom) = (
            self.edge(&self.top, bottom, bounds, map),
            self.edge(bottom, &self.top, bounds, map),
        );
        let mut v = styled(&self.stroke, &self.fill, &self.backdrop);
        v.subpath_starts.clear();
        if map.is_polar() && self.bottom.is_none() {
            let center = to_f32(map.at_places(DVec3::ZERO));
            for part in top.subpath_ranges() {
                Self::add_sector(&mut v, &top.points[part], center);
            }
            if v.subpath_starts.is_empty() {
                v.subpath_starts.push(0);
            }
            return Some(v);
        }
        for (up, down) in top
            .subpath_ranges()
            .into_iter()
            .zip(bottom.subpath_ranges())
        {
            let (up, down) = (&top.points[up], &bottom.points[down]);
            let side = |a: Vec3, b: Vec3| segment(a.as_dvec3(), b.as_dvec3());
            v.subpath_starts.push(v.points.len());
            v.points.extend(up);
            let goes_round = |c: &[Vec3]| is_same_place(c[0], c[c.len() - 1], c);
            if map.is_polar() && goes_round(up) && goes_round(down) {
                // a ring, whose outline is two curves
                v.subpath_starts.push(v.points.len());
                v.points.extend(down.iter().rev());
                continue;
            }
            v.points
                .extend(side(up[up.len() - 1], down[down.len() - 1]));
            v.points.extend(down.iter().rev());
            v.points.extend(side(down[0], up[0]));
        }
        if v.subpath_starts.is_empty() {
            v.subpath_starts.push(0);
        }
        Some(v)
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Option<Saved> {
        if self.top.is_polar() {
            return saved::PolarAreaData::saved(self);
        }
        saved::AreaData::saved(self)
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        let moves = change.from().crossing().y != change.to().crossing().y;
        let grows = self.top.goes_out(self.bounds.0, change.to()) && change.changes_x_range();
        self.bottom.is_none() && moves || grows
    }
}

/// The region between a curve and the x axis, or between two curves, to be
/// added to a scene.
///
/// It is made by `axes.area(f, a..=b)` and `axes.area_between(f, g, a..=b)`. In a
/// [`PolarPlane`](struct@super::PolarPlane) the bounds are angles, and the region is between the
/// curve and the center.
/// On a [`Handle`] they give an `Area<Handle<Axes>>`, which [`Scene::add`]
/// attaches to the axes as a [`Graph`]. On the item, as in
/// `sc.get(axes).area(..)`, they give a loose `Area<CoordMap>`, which becomes a
/// [`VItem`] or a [`Graph`] with `.into()`. A loose one has no placement, not even
/// that of the axes: see [`Curve`](super::Curve). The same goes for the other shapes.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let area = sc.add(axes.area(f32::sin, 0.0..=PI).fill(TEAL, 0.4));
/// sc.play(axes.anim().x_range(0.0..=4.0, 1.0));
/// let end = sc.get(axes).c2p(PI, 0.0);
/// assert!((sc.get(area).root().right().x - end.x).abs() < 1e-3);
/// ```
///
/// The bounds are coordinates: they stay when the range changes, even out of
/// the box. The x axis is the one that is drawn. If the y range does not
/// contain 0, it is at the end nearest to 0, and the region ends there.
///
/// There is no region where a function gives NaN or infinity.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Area<S> {
    on: S,
    drawing: Region,
}

impl<S> Area<S> {
    #[track_caller]
    fn new(on: S, top: CurveFn, bottom: Option<CurveFn>, bounds: (f32, f32)) -> Self {
        let drawing = Region::new(top, bottom, ordered(bounds));
        Self { on, drawing }
    }

    /// Sets the paint and opacity of the region (default blue, 0.3).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.drawing.fill.paint = paint.into_paint();
        self.drawing.fill.opacity = opacity;
        self
    }

    /// Sets the paint and width of the outline, which goes all around the
    /// region (default none).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.drawing.stroke.paint = paint.into_paint();
        self.drawing.stroke.width = width;
        self
    }
    outline_setters!(drawing.stroke, drawing.backdrop);
    color_setters!(drawing.stroke, drawing.fill);

    /// Sets how many points of each function are taken (default 200), as in
    /// [`Curve::samples`](super::Curve::samples).
    ///
    /// # Panics
    ///
    /// Unless `n` is between 2 and 1 000 000.
    #[track_caller]
    pub fn samples(mut self, n: usize) -> Self {
        check_samples(n);
        self.drawing.sampler.samples = n;
        self
    }

    /// Whether the edges are smooth (default) or made of straight segments
    /// between samples, as in [`Curve::smoothing`](super::Curve::smoothing).
    pub fn smoothing(mut self, on: bool) -> Self {
        self.drawing.sampler.smoothing = on;
        self
    }

    /// Values of x where the region is cut, as in
    /// [`Curve::discontinuities`](super::Curve::discontinuities).
    pub fn discontinuities(mut self, xs: impl IntoIterator<Item = f32>) -> Self {
        self.drawing.sampler.discontinuities = xs.into_iter().collect();
        self
    }
}

// ---- Riemann ----

/// Where each rectangle of [`Riemann`] takes its height from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
#[non_exhaustive]
pub enum RiemannSide {
    /// The value of the function at its left side.
    #[default]
    Left,
    /// The value in the middle.
    Mid,
    /// The value at its right side.
    Right,
}

#[derive(Clone, Debug)]
pub(crate) struct Rectangles {
    func: CurveFn,
    bounds: (f32, f32),
    count: usize,
    side: RiemannSide,
    /// Of the first and the last rectangle.
    paints: [Paint; 2],
    opacity: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl Rectangles {
    fn new(func: CurveFn, bounds: (f32, f32), count: usize) -> Self {
        Self {
            func,
            bounds,
            count,
            side: RiemannSide::default(),
            paints: [BLUE.into(), BLUE.into()],
            opacity: 0.3,
            stroke: Stroke::new(Color::new(1.0, 1.0, 1.0, 0.4), 1.0),
            backdrop: None,
        }
    }
}

/// What is between the center of a polar plane and an arc of radius `r`.
fn sector(r: f32, [from, to]: [f32; 2], map: &CoordMap) -> Vec<Vec3> {
    let steps = ((to - from).abs() / (TAU / 8.0)).ceil().max(1.0) as usize;
    let arc = arc_bezier_points(r, from, to - from, steps);
    let arc: Vec<DVec3> = arc.iter().map(|p| map.at_places(p.as_dvec3())).collect();
    let center = map.at_places(DVec3::ZERO);
    let mut points = segment(center, arc[0]).to_vec();
    points.extend(arc.iter().map(|p| to_f32(*p)));
    points.extend(segment(arc[arc.len() - 1], center));
    points
}

impl Drawing for Rectangles {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let (a, b) = (f64::from(self.bounds.0), f64::from(self.bounds.1));
        let x = |i: f64| a + (b - a) * i / self.count as f64;
        let base = map.crossing().y;
        let shift = match self.side {
            RiemannSide::Left => 0.0,
            RiemannSide::Mid => 0.5,
            RiemannSide::Right => 1.0,
        };
        let [first, last] = &self.paints;
        let rectangle = |i: usize| {
            let t = if i + 1 == self.count {
                1.0 // also if there is only one
            } else {
                i as f32 / (self.count - 1) as f32
            };
            let mut v = styled(
                &self.stroke,
                &Fill::new(first.lerp(last, t), self.opacity),
                &self.backdrop,
            );
            let i = i as f64;
            let top = self.func.at(x(i + shift) as f32);
            if map.is_polar() {
                if top.is_finite() {
                    v.points = sector(top.x, [x(i) as f32, x(i + 1.0) as f32], map);
                }
            } else if top.is_finite() {
                let at = |x, y| map.c2p64(DVec3::new(x, y, 0.0));
                let (left, right, top) = (x(i), x(i + 1.0), f64::from(top.y));
                let corners = [
                    at(left, base),
                    at(left, top),
                    at(right, top),
                    at(right, base),
                ];
                if corners.iter().any(|p| p.is_nan()) {
                    return v; // on a logarithmic axis, which has no place for it
                }
                let next = |i: usize| corners[(i + 1) % 4];
                v.points = (0..4).flat_map(|i| segment(corners[i], next(i))).collect();
            }
            v
        };
        let children = (0..self.count).map(rectangle).collect();
        Some(VItem::group(children))
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Option<Saved> {
        if self.func.is_polar() {
            return saved::PolarRiemannData::saved(self);
        }
        saved::RiemannData::saved(self)
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        change.from().crossing().y != change.to().crossing().y
    }
}

/// Rectangles of the same width between a curve and the x axis, to be added to
/// a scene.
///
/// It is made by `axes.riemann(f, a..=b, n)`, attached or loose as an
/// [`Area`]. In a [`PolarPlane`](struct@super::PolarPlane) they are sectors of a circle with the
/// same angle, from the center. The rectangles are the children of the item, from left to right.
/// The bounds and the x axis are those of an `Area` too. A rectangle where the
/// function gives NaN or infinity has no points.
///
/// If one rectangle is moved or reshaped, none is drawn again: when the x axis
/// moves they are all just stretched. Colors do not matter.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let sum = |n| axes.riemann(|x| x * x / 4.0, 0.0..=3.0, n).side(RiemannSide::Mid);
/// let few = sc.add(sum(4).gradient(BLUE, GREEN));
/// sc.play(few.part(&[2]).anim().color(RED));
/// let many = sc.add_hidden(sum(16).gradient(BLUE, GREEN));
/// sc.play(ReplacementTransform(few, many));
/// assert_eq!(sc.get(many).root().children.len(), 16);
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Riemann<S> {
    on: S,
    drawing: Rectangles,
}

impl<S> Riemann<S> {
    #[track_caller]
    fn new(on: S, func: CurveFn, bounds: (f32, f32), count: usize) -> Self {
        assert!(
            (1..=MAX_RECTANGLES).contains(&count),
            "fernim: there have to be between 1 and {MAX_RECTANGLES} rectangles, got {count}"
        );
        let drawing = Rectangles::new(func, ordered(bounds), count);
        Self { on, drawing }
    }

    /// Sets where the heights are taken from (default [`RiemannSide::Left`]).
    pub fn side(mut self, side: RiemannSide) -> Self {
        self.drawing.side = side;
        self
    }

    /// Fills the rectangles with colors from `first`, on the left, to `last`.
    /// The opacity stays.
    #[track_caller]
    pub fn gradient(mut self, first: impl IntoColor, last: impl IntoColor) -> Self {
        let (first, last) = (first.into_color(), last.into_color());
        self.drawing.paints = [first.into(), last.into()];
        self
    }

    /// Sets one paint for all the rectangles, and leaves their opacity and their outlines.
    #[track_caller]
    pub fn color(mut self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        self.drawing.paints = [paint.clone(), paint];
        self
    }

    /// Sets the opacity of the rectangles, and leaves their colors.
    pub fn fill_opacity(mut self, opacity: f32) -> Self {
        self.drawing.opacity = opacity;
        self
    }

    /// Sets one paint for all the rectangles, and their opacity (default blue,
    /// 0.3).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        let paint = paint.into_paint();
        self.drawing.paints = [paint.clone(), paint];
        self.drawing.opacity = opacity;
        self
    }

    /// Sets the paint and width of the outlines (default white with
    /// opacity 0.4, and 1).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.drawing.stroke.paint = paint.into_paint();
        self.drawing.stroke.width = width;
        self
    }
    outline_setters!(drawing.stroke, drawing.backdrop);
}

// ---- Tangents and secants ----

/// The line through the points of a curve at two values of x, or its tangent
/// if they are the same.
#[derive(Clone, Debug)]
pub(crate) struct Chord {
    func: CurveFn,
    x: f32,
    /// `None` for a tangent.
    other: Option<f32>,
    length: Option<f32>,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl Chord {
    fn new(func: CurveFn, x: f32, other: Option<f32>) -> Self {
        Self {
            func,
            x,
            other,
            length: None,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
        }
    }

    /// The two values of x, in order.
    fn ends(&self) -> [f32; 2] {
        let (a, b) = (self.x, self.other.unwrap_or(self.x));
        if a <= b { [a, b] } else { [b, a] }
    }

    /// The displacement in places between the two points or, if they are
    /// so near that rounding would spoil it, between two around them.
    fn direction(&self, [p, q]: [DVec3; 2], map: &CoordMap) -> DVec3 {
        if !self.func.is_y_of_x() {
            return self.direction_of_path([p, q], map);
        }
        let [scale, ..] = map.scales();
        let place = |x: f32| scale.place(x.into()) as f32;
        let at = |place: f32| {
            let c = self.func.at(scale.number(place.into()) as f32);
            map.to_places(c.as_dvec3())
        };
        let (lo, hi) = map.place_ranges()[0];
        let (lo, hi) = (lo as f32, hi as f32);
        let [first, last] = self.ends().map(place);
        let mid = first + (last - first) / 2.0;
        let step = ((hi - lo) * 1e-3).max(mid.abs() * f32::EPSILON * 64.0);
        if q.x - p.x >= 2.0 * f64::from(step) {
            return q - p;
        }
        // at the edge of the domain there are values on one side only
        let near = |x: f32| {
            let there = at(x);
            if there.is_finite() { there } else { at(mid) }
        };
        near(mid + step) - near(mid - step)
    }

    /// The same, for a curve that can come back to a point.
    fn direction_of_path(&self, [p, q]: [DVec3; 2], map: &CoordMap) -> DVec3 {
        let at = |t: f32| map.to_places(self.func.at(t).as_dvec3());
        let (lo, hi) = map.place_ranges()[0];
        let [first, last] = self.ends();
        if p.distance(q) >= (hi - lo) * 1e-3 {
            return q - p;
        }
        let unit = if map.is_polar() { TAU } else { 1.0 };
        let step = (unit * 1e-3).max(first.abs() * f32::EPSILON * 64.0);
        // the tangent, between both points unless the curve has gone around
        let t = if last - first < 2.0 * step {
            first + (last - first) / 2.0
        } else {
            first
        };
        let near = |t: f32, other: f32| {
            let there = at(t);
            if there.is_finite() { there } else { at(other) }
        };
        let way = near(t + step, t) - near(t - step, t);
        let r = f64::from(self.func.at(t).x);
        if map.is_polar() && r.abs() <= (hi - lo) * 1e-5 {
            // through the center it goes along the ray, also if it comes back along it
            let (sin, cos) = f64::from(t).sin_cos();
            let ray = DVec3::new(cos, sin, 0.0);
            return if way.dot(ray) < 0.0 { -ray } else { ray };
        }
        way
    }
}

impl Drawing for Chord {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let mut v = styled(&self.stroke, &Fill::default(), &self.backdrop);
        let touch = self
            .ends()
            .map(|x| map.to_places(self.func.at(x).as_dvec3()));
        let direction = self.direction(touch, map);
        if touch.iter().all(|p| p.is_finite()) && direction.is_finite() {
            let along = map.at_places(direction) - map.at_places(DVec3::ZERO);
            let [p, q] = touch.map(|p| map.at_places(p));
            let half = match self.length {
                Some(length) => f64::from(length) / 2.0,
                None => p.distance(q) / 2.0 + OVERHANG,
            };
            let (middle, along) = ((p + q) / 2.0, along.normalize_or_zero() * half);
            v.points = segment(middle - along, middle + along).to_vec();
        }
        Some(v)
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Option<Saved> {
        match (self.other, self.func.is_polar()) {
            (None, false) => saved::TangentData::saved(self),
            (Some(_), false) => saved::SecantData::saved(self),
            (None, true) => saved::PolarTangentData::saved(self),
            (Some(_), true) => saved::PolarSecantData::saved(self),
        }
    }

    /// A stretched tangent is still the tangent.
    fn needs_redraw(&self, _: &CoordChange) -> bool {
        false
    }
}

/// A tangent or a secant of a curve, to be added to a scene.
///
/// It is made by `axes.tangent(f, x)` and `axes.secant(f, x1, x2)`, attached
/// or loose as an [`Area`]. An attached one is stretched with the axes, so it
/// keeps touching the curve at the same coordinates, with the right slope, and
/// becomes longer or shorter.
///
/// For a line that moves along the curve, draw a loose one at every instant. If the
/// axes are fixed on the screen, end it with
/// [`fixed`](crate::item::ItemExt::fixed).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let x = sc.add(ValueTracker(-2.0));
/// let line = sc.add(VItem::empty());
/// sc.always_redraw(line, move |cx| {
///     let x = cx.value(x);
///     cx.get(axes).tangent(f32::cos, x).stroke(YELLOW, 4.0)
/// });
/// sc.play(x.anim().value(0.0));
/// assert!((sc.get(line).center() - UP).length() < 1e-3);
/// assert!(sc.get(line).height() < 1e-3);
/// ```
///
/// In a [`PolarPlane`](struct@super::PolarPlane) and a
/// [`ComplexPlane`](struct@super::ComplexPlane) it is the line that is seen to touch the curve. If
/// the two points of a secant are the same place, it is the tangent there.
///
/// The slope of a tangent is taken between two points a thousandth of the x
/// range to each side (of a turn in a `PolarPlane`, and of a unit of `t` in a
/// `ComplexPlane`), so next to a jump or a corner it is that of the step
/// between them. Where the function gives NaN or infinity, nothing is drawn.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct SlopeLine<S> {
    on: S,
    drawing: Chord,
}

impl<S> SlopeLine<S> {
    fn new(on: S, func: CurveFn, x: f32, other: Option<f32>) -> Self {
        let drawing = Chord::new(func, x, other);
        Self { on, drawing }
    }

    /// Sets the length in the scene, not in coordinates. The middle is at the
    /// point of tangency, or halfway between the two points of a secant.
    ///
    /// By default the line goes 1.5 beyond the points to each side, so a
    /// tangent measures 3.
    ///
    /// # Panics
    ///
    /// If `length` is not positive and finite.
    #[track_caller]
    pub fn length(mut self, length: f32) -> Self {
        assert!(
            length.is_finite() && length > 0.0,
            "fernim: the length of a line must be positive and finite, got {length}"
        );
        self.drawing.length = Some(length);
        self
    }

    /// Sets the paint and width of the stroke (default white, 4).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.drawing.stroke.paint = paint.into_paint();
        self.drawing.stroke.width = width;
        self
    }
    outline_setters!(drawing.stroke, drawing.backdrop);
    color_setters!(drawing.stroke);
}

// ---- Lines to the axes ----

#[derive(Clone, Debug)]
pub(crate) struct ToAxis {
    point: Vec3,
    vertical: bool,
    /// Whether its point is a number of a [`ComplexPlane`].
    complex: bool,
    dashed: bool,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl ToAxis {
    fn new(x: f32, y: f32, vertical: bool) -> Self {
        Self {
            point: CurveFn::y_of_x(move |_| y).at(x),
            vertical,
            complex: false,
            dashed: false,
            stroke: Stroke::new(WHITE, 2.0),
            backdrop: None,
        }
    }
}

impl Drawing for ToAxis {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let mut v = styled(&self.stroke, &Fill::default(), &self.backdrop);
        if !self.point.is_finite() {
            return Some(v);
        }
        let point = self.point.as_dvec3();
        let mut foot = point;
        if self.vertical {
            foot.y = map.crossing().y;
        } else {
            foot.x = map.crossing().x;
        }
        let (start, end) = (map.c2p64(point), map.c2p64(foot));
        if start.is_nan() || end.is_nan() {
            return Some(v); // a logarithmic axis has no place for it
        }
        let length = start.distance(end);
        if !self.dashed || length == 0.0 {
            v.points = segment(start, end).to_vec();
            return Some(v);
        }
        // One path and not a child per dash: their number changes with the axes.
        let period = DASH.max(length / MAX_DASHES);
        // an empty dash at the end would be a dot that comes and goes
        let count = (length / period - 1e-3).ceil().max(1.0) as usize;
        let at = |s: f64| start.lerp(end, (s / length).min(1.0));
        let dash = |i: usize| segment(at(i as f64 * period), at((i as f64 + 0.5) * period));
        v.points = (0..count).flat_map(dash).collect();
        v.subpath_starts = (0..count).map(|i| 4 * i).collect();
        Some(v)
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Option<Saved> {
        if self.complex {
            return saved::ComplexAxisLineData::saved(self);
        }
        saved::AxisLineData::saved(self)
    }

    fn needs_redraw(&self, change: &CoordChange) -> bool {
        // stretched dashes would not be as long as the others
        self.dashed || change.from().crossing() != change.to().crossing()
    }
}

/// A line from a point to one of the axes, to be added to a scene.
///
/// It is made by `axes.vertical_line(x, y)` and `axes.horizontal_line(x, y)`,
/// attached or loose as an [`Area`]. It starts at the point. If the range does
/// not contain 0, the axis is at the end nearest to it, and the line ends
/// there. If a coordinate of the point is NaN or infinite, nothing is drawn.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let line = sc.add(axes.vertical_line(2.0, 3.0).dashed());
/// sc.play(axes.anim().y_range(1.0..=4.0, 1.0)); // the x axis is now at 1
/// let height = sc.get(line).root().height();
/// assert!((height - 4.0).abs() < 0.1);
/// ```
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct AxisLine<S> {
    on: S,
    drawing: ToAxis,
}

impl<S> AxisLine<S> {
    fn new(on: S, x: f32, y: f32, vertical: bool) -> Self {
        let drawing = ToAxis::new(x, y, vertical);
        Self { on, drawing }
    }

    /// Draws dashes, one every 0.2 in the scene. They keep that size when the
    /// line becomes longer.
    pub fn dashed(mut self) -> Self {
        self.drawing.dashed = true;
        self
    }

    /// Sets the paint and width of the stroke (default white, 2).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.drawing.stroke.paint = paint.into_paint();
        self.drawing.stroke.width = width;
        self
    }
    outline_setters!(drawing.stroke, drawing.backdrop);
    color_setters!(drawing.stroke);
}

/// What explains a curve, for `$axes`. `$map` is what the shapes are drawn on, of type `$on`.
macro_rules! explain {
    ($(#[$about:meta])* $axes:ty, ($($me:tt)+) => $map:expr, $on:ty) => {
        $(#[$about])*
        impl $axes {
            /// The region between the curve of `f` and the x axis, for x between two bounds in any order.
            /// See [`Area`] for its options.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite.
            #[track_caller]
            pub fn area(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                bounds: impl Into<Interval>,
            ) -> Area<$on> {
                Area::new($map, CurveFn::y_of_x(f), None, pair(bounds))
            }

            /// The region between the curves of `f` and `g`. If they cross, both sides of the crossing are
            /// filled. See [`Area`] for its options.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite.
            #[track_caller]
            pub fn area_between(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                g: impl Fn(f32) -> f32 + Send + Sync + 'static,
                bounds: impl Into<Interval>,
            ) -> Area<$on> {
                let (f, g) = (CurveFn::y_of_x(f), CurveFn::y_of_x(g));
                Area::new($map, f, Some(g), pair(bounds))
            }

            /// `n` rectangles between the curve of `f` and the x axis. See [`Riemann`] for its options.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite, or `n` is not between 1 and 100 000.
            #[track_caller]
            pub fn riemann(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                bounds: impl Into<Interval>,
                n: usize,
            ) -> Riemann<$on> {
                Riemann::new($map, CurveFn::y_of_x(f), pair(bounds), n)
            }

            /// The line that touches the curve of `f` at `x`. See [`SlopeLine`] for its options.
            pub fn tangent(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                x: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::y_of_x(f), x, None)
            }

            /// The line through the points of the curve of `f` at `x1` and `x2`. If they are the same, it is
            /// the tangent. See [`SlopeLine`] for its options.
            pub fn secant(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                x1: f32,
                x2: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::y_of_x(f), x1, Some(x2))
            }

            /// The line from the point `(x, y)` to the x axis. See [`AxisLine`] for its options.
            pub fn vertical_line(
                $($me)+,
                x: f32,
                y: f32,
            ) -> AxisLine<$on> {
                AxisLine::new($map, x, y, true)
            }

            /// The line from the point `(x, y)` to the y axis. See [`AxisLine`] for its options.
            pub fn horizontal_line(
                $($me)+,
                x: f32,
                y: f32,
            ) -> AxisLine<$on> {
                AxisLine::new($map, x, y, false)
            }

            /// [`area`](Self::area) with the function as text, such as `"sin(x)"`: see [`Expr`] for what it
            /// can have.
            ///
            /// # Panics
            ///
            /// The same, and if the formula cannot be read.
            #[track_caller]
            pub fn area_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                bounds: impl Into<Interval>,
            ) -> Area<$on> {
                Area::new($map, CurveFn::of_expr(read(f)), None, pair(bounds))
            }

            /// [`area_between`](Self::area_between) with the functions as text.
            ///
            /// # Panics
            ///
            /// The same, and if a formula cannot be read.
            #[track_caller]
            pub fn area_between_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                g: impl TryInto<Expr, Error: fmt::Display>,
                bounds: impl Into<Interval>,
            ) -> Area<$on> {
                let (f, g) = (CurveFn::of_expr(read(f)), CurveFn::of_expr(read(g)));
                Area::new($map, f, Some(g), pair(bounds))
            }

            /// [`riemann`](Self::riemann) with the function as text.
            ///
            /// # Panics
            ///
            /// The same, and if the formula cannot be read.
            #[track_caller]
            pub fn riemann_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                bounds: impl Into<Interval>,
                n: usize,
            ) -> Riemann<$on> {
                Riemann::new($map, CurveFn::of_expr(read(f)), pair(bounds), n)
            }

            /// [`tangent`](Self::tangent) with the function as text.
            ///
            /// # Panics
            ///
            /// If the formula cannot be read.
            #[track_caller]
            pub fn tangent_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                x: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::of_expr(read(f)), x, None)
            }

            /// [`secant`](Self::secant) with the function as text.
            ///
            /// # Panics
            ///
            /// If the formula cannot be read.
            #[track_caller]
            pub fn secant_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                x1: f32,
                x2: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::of_expr(read(f)), x1, Some(x2))
            }
        }
    };
}

explain! {
    /// Shapes that explain a curve, as the axes are now. They do not follow them: for that, call
    /// the same method on the handle.
    Axes, (&self) => self.coord_map(), CoordMap
}

explain! {
    /// Shapes that explain a curve, attached to the axes when they are added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let area = sc.add_hidden(axes.area(|x| x * x / 3.0, 0.0..=3.0));
    /// sc.play(FadeIn(area));
    /// assert!((sc.get(area).root().height() - 3.0).abs() < 1e-3);
    ///
    /// let lens = sc.add(axes.area_between(f32::sqrt, |x| x * x, 0.0..=1.0));
    /// assert!((sc.get(lens).root().width() - 1.0).abs() < 1e-3);
    ///
    /// let line = sc.add(axes.tangent(|x| x * x, 1.0).length(4.0));
    /// sc.play(axes.anim().y_range(0.0..=6.0, 1.0));
    /// let middle = sc.get(line).root().center();
    /// assert!((middle - sc.get(axes).c2p(1.0, 1.0)).length() < 1e-3);
    /// ```
    ///
    /// A file can have those with the function as text, which is not so with a closure, and they
    /// can follow other items, also with text:
    ///
    #[cfg_attr(feature = "files", doc = "```")]
    #[cfg_attr(not(feature = "files"), doc = "```ignore")]
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let a = sc.add(ValueTracker(-1.0));
    /// sc.name(a, "a");
    /// let line = sc.add(axes.tangent_expr("x^2", -1.0).length(3.0).live("x", "a"));
    /// sc.play(a.anim().value(1.0));
    /// let middle = sc.get(line).root().center();
    /// assert!((middle - sc.get(axes).c2p(1.0, 1.0)).length() < 1e-3);
    /// ```
    Handle<Axes>, (self) => self, Self
}
