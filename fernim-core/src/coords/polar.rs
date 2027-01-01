//! [`PolarPlane`]: circles, rays and coordinates `(r, angle)`.

use super::axes::{FADED, MOST_FADED, PLANE_COLOR};
use super::axis::{Axis, AxisStyle, axis_marks, interpolate_drawings, placed_group};
use super::pieces::{
    NumberFn, Numbers, draw_paths, group_marks, marks_of, repeated, strokes_marks,
};
use super::scale::Scale;
use super::ticks::Span;
use super::{CoordMap, CoordPoint, CoordSystem, Curve, Interval};
use crate::anim::{AnimBuilder, step};
use crate::item::{Interpolate, IntoPaint, Item, Kept, RenderList, Stroke, VItem, Visual};
use crate::math::bezier::{arc_bezier_points, line_bezier};
use crate::math::consts::{DOWN, ORIGIN, RIGHT, TAU};
use crate::math::expr::Expr;
use crate::scene::{FrameRect, Target};
use crate::timeline::Handle;
use glam::Vec3;
use std::fmt;
use std::sync::OnceLock;

#[cfg(feature = "files")]
mod saved;
#[cfg(feature = "files")]
pub(crate) use saved::PolarPlaneData;

// Children of the root.
const GRID: usize = 0;
const AXIS: usize = 1;
const ANGLES: usize = 2;
// Children of the grid.
const CIRCLES: usize = 0;
const FADED_CIRCLES: usize = 2;

// The root and the axis start with the marks of the square around the circles: a corner and the
// ends of the two sides that start there. How many they have is only theirs.
const ROOT_MARKS: usize = 14;
const AXIS_MARKS: usize = 15;

/// The most circles that there are if nobody says how far apart they go.
const MOST_CIRCLES: f64 = 5.0;
/// The most rays.
const MOST_RAYS: usize = 360;
/// From the last circle to an angle.
const ANGLE_GAP: f32 = 0.15;
/// How many curves a circle has: enough for a function of the plane to bend it.
const CIRCLE_CURVES: usize = 16;

#[derive(Clone, Debug)]
struct Options {
    /// From the center to the edge, in the scene.
    reach: f32,
    /// Whether a unit of `r` is one of the scene.
    in_units: bool,
    /// Between two circles, if it was given.
    step: Option<f32>,
    rays: usize,
    /// How many faded lines there are between two others.
    faded: usize,
    style: AxisStyle,
    grid_stroke: Stroke,
    /// What draws the angle of each ray, from which one it is and how many there are.
    angles: Option<NumberFn>,
}

impl Options {
    /// The marks of a new drawing, before it is taken anywhere.
    fn marks(&self) -> [Vec3; 3] {
        let s = self.reach;
        [(-s, -s), (s, -s), (-s, s)].map(|(x, y)| Vec3::new(x, y, 0.0))
    }

    /// From the layout, whose center is the origin, to the scene.
    fn map(&self, marks: [Vec3; 3]) -> CoordMap {
        let side = (-f64::from(self.reach), f64::from(self.reach));
        CoordMap::new(marks, side, side)
    }

    /// What is shown if `r` goes up to `radius`.
    #[track_caller]
    fn span(&self, radius: f32) -> Span {
        check_radius(radius);
        let step = self.step.unwrap_or_else(|| usual_step(radius));
        Span::of(Scale::Linear, 0.0, radius, step)
    }

    fn axis<'a>(&'a self, span: &'a Span) -> Axis<'a> {
        Axis {
            style: &self.style,
            numbers: self.style.numbers.as_ref(),
            span,
            ends: [ORIGIN, RIGHT * self.reach],
            side: DOWN,
            exclude: &[],
            zero: 0.0, // the rays meet there
            label: None,
            in_space: false,
        }
    }

    /// The end of the ray `k` of `n`.
    fn end(&self, k: usize, n: usize) -> Vec3 {
        let (sin, cos) = (std::f64::consts::TAU * k as f64 / n as f64).sin_cos();
        Vec3::new(cos as f32, sin as f32, 0.0) * self.reach
    }

    /// The angles, around the last circle.
    fn draw_angles(&self) -> VItem {
        let Some(f) = &self.angles else {
            return VItem::empty();
        };
        let angle = |k: usize| {
            let (end, mut v) = (self.end(k, self.rays), f.draw(k as f64, self.rays));
            // its box touches a circle a bit larger than the last one
            let out = end / self.reach;
            let half = (out.x.abs() * v.width() + out.y.abs() * v.height()) / 2.0;
            v.move_to(end + out * (ANGLE_GAP + half));
            v
        };
        VItem::group((0..self.rays).map(angle).collect())
    }
}

#[track_caller]
fn check_radius(radius: f32) {
    assert!(
        radius.is_finite() && radius > 0.0,
        "fernim: the radius of a PolarPlane must be positive and finite, got {radius}"
    );
}

/// 1, 2 or 5 times a power of 10, for a few circles up to `radius`.
fn usual_step(radius: f32) -> f32 {
    let least = f64::from(radius) / MOST_CIRCLES;
    let power = 10f64.powf(least.log10().floor());
    // a bit more than it takes, for the rounding
    let enough = |k: &f64| k * power >= least * (1.0 - 1e-6);
    let k = [1.0, 2.0, 5.0].into_iter().find(enough).unwrap_or(10.0);
    (k * power) as f32
}

/// The drawn plane.
#[derive(Clone, Debug)]
struct Built {
    root: VItem,
    /// The last marks the root had, for when it is no longer a plane.
    marks: [Vec3; 3],
    numbers: Numbers,
    /// What is drawn.
    drawn: Span,
}

/// The marks of `root` if it is still a plane. Each part of it may be something else by now.
fn root_marks(root: &VItem) -> Option<[Vec3; 3]> {
    placed_group(root, ROOT_MARKS).filter(|_| root.children.len() >= 3)
}

impl Built {
    fn new(opts: &Options, span: &Span) -> Self {
        let marks = opts.marks();
        let mut lines = VItem::empty();
        lines.stroke = opts.grid_stroke.clone();
        lines.marks = repeated(marks, strokes_marks(3));
        let mut faded = lines.clone();
        faded.stroke.width *= FADED;
        faded.scale_opacity(FADED);
        let ray = |like: &VItem, k: usize, n: usize| {
            let mut ray = like.clone();
            ray.marks.clear();
            ray.points = line_bezier(ORIGIN, opts.end(k, n)).to_vec();
            ray
        };
        let rays = |like: &VItem, n: usize, seen: &dyn Fn(usize) -> bool| {
            let mut rays = like.clone();
            let seen = (0..n).filter(|k| seen(*k));
            rays.children = seen.map(|k| ray(like, k, n)).collect();
            rays
        };
        let mut grid = lines.clone();
        grid.children = vec![lines.clone(), rays(&lines, opts.rays, &|_| true)];
        if opts.faded > 0 {
            let parts = opts.faded + 1;
            let between = rays(&faded, opts.rays * parts, &|k| k % parts != 0);
            grid.children.extend([faded, between]);
        }
        let mut axis = opts.axis(span).build(marks, &opts.map(marks));
        axis.marks = repeated(marks, AXIS_MARKS);
        let mut root = VItem::group(vec![grid, axis, opts.draw_angles()]);
        root.marks = repeated(marks, ROOT_MARKS);
        let mut built = Self {
            root,
            marks,
            numbers: Numbers::new(),
            drawn: span.clone(),
        };
        built.draw(opts);
        built
    }

    fn marks(&self) -> [Vec3; 3] {
        marks_of(&self.root, ROOT_MARKS).unwrap_or(self.marks)
    }

    /// Draws `span` where the plane is now, unless it is drawn already.
    fn show(&mut self, opts: &Options, span: &Span) {
        if self.drawn != *span {
            self.drawn = span.clone();
            self.draw(opts);
        }
    }

    /// Draws the circles and the numbers. What is no longer an axis or a grid is left as it is.
    fn draw(&mut self, opts: &Options) {
        let Some(marks) = root_marks(&self.root) else {
            return;
        };
        draw_circles(&mut self.root.children[GRID], opts, &self.drawn, marks);
        let axis = &mut self.root.children[AXIS];
        if let Some(marks) = axis_marks(axis, AXIS_MARKS) {
            let numbers = &mut self.numbers;
            opts.axis(&self.drawn)
                .draw(axis, marks, numbers, |m| opts.map(m));
        }
    }
}

/// A circle per tick, and the faded ones between them. Those that fade outside stay at the edge.
fn draw_circles(grid: &mut VItem, opts: &Options, span: &Span, marks: [Vec3; 3]) {
    if grid.stand_ins() > 0 {
        return; // it is turning into something else
    }
    let marks = group_marks(grid, strokes_marks(3), marks);
    for i in [CIRCLES, FADED_CIRCLES] {
        let Some(group) = grid.children.get_mut(i).filter(|g| g.is_group()) else {
            continue;
        };
        let mut ticks = if i == CIRCLES {
            span.ticks()
        } else {
            span.ticks_between(opts.faded)
        };
        ticks.retain(|t| span.fraction(t.value) > 1e-6);
        let map = opts.map(group_marks(group, strokes_marks(3), marks));
        draw_paths(group, &ticks, |t| {
            let radius = span.fraction(t.value).min(1.0) as f32 * opts.reach;
            let points = arc_bezier_points(radius, 0.0, TAU, CIRCLE_CURVES);
            let mut points: Vec<Vec3> = points.into_iter().map(|p| map.c2p(p)).collect();
            points[4 * CIRCLE_CURVES - 1] = points[0];
            (points, vec![0])
        });
    }
}

/// A plane with coordinates `(r, angle)`: circles around the center and rays from it.
///
/// By default `r` goes up to 3 and there is a ray every π/6. A unit of `r` is one of the scene,
/// until the plane is given a [`size`](Self::size). The angle is in radians and goes
/// counterclockwise from the axis, which goes to the right. `fernim-text` gives it numbers: those
/// of `r` below the axis, and the angles around it, in multiples of π.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = PolarPlane().radius(2.0).on(&mut sc);
/// let heart = plane.plot(|angle| 1.0 + angle.cos()).color(YELLOW).on(&mut sc);
/// let dot = Dot(plane.at(2.0, 0.0)).on(&mut sc);
/// sc.play((Create(plane), Create(heart), FadeIn(dot)));
/// // the curve and the dot stay at their coordinates
/// sc.play(plane.anim().radius(4.0));
/// assert!((sc.get(dot).center() - RIGHT).length() < 1e-4);
/// ```
///
/// A negative `r` is on the other side of the center, as usual: `(-1, 0)` is where `(1, π)`.
///
/// # Parts
///
/// The root has three children: the grid, the axis and the angles.
///
/// - The grid has the group of the circles and that of the rays, and then, if there are
///   [`faded_lines`](Self::faded_lines), the same two groups of those. The first ray is the one
///   of the axis.
/// - The axis has the children of a [`NumberLine`](struct@super::NumberLine#parts). So the
///   numbers of `r` are `plane.part(&[1, 2])`.
/// - There is an angle for each ray, in the same order: `plane.part(&[2, 0])` is the 0.
///
/// # Changing the radius
///
/// `plane.anim().radius(..)` animates how far `r` goes, and [`set_radius`](Self::set_radius)
/// changes it at once. The plane keeps its size, wherever it has been moved, and what follows it
/// goes with its coordinates, as in [`Axes`](struct@super::Axes#changing-the-ranges).
#[derive(Clone, Debug)]
pub struct PolarPlane {
    opts: Options,
    span: Span,
    /// Where the drawing was, if an option has dropped it.
    kept: Option<Kept>,
    built: OnceLock<Built>,
}

impl Default for PolarPlane {
    fn default() -> Self {
        Self::new()
    }
}

impl PolarPlane {
    /// A blue grid up to `r = 3`, with a circle for each unit and 12 rays, and a white axis.
    pub fn new() -> Self {
        let mut style = AxisStyle::new(false);
        (style.ticks, style.beside_lines) = (false, true);
        let opts = Options {
            reach: 3.0,
            in_units: true,
            step: None,
            rays: 12,
            faded: 0,
            style,
            grid_stroke: Stroke::new(PLANE_COLOR, 2.0),
            angles: None,
        };
        Self {
            span: opts.span(3.0),
            opts,
            kept: None,
            built: OnceLock::new(),
        }
    }

    /// Changes an option, which drops the drawing. What was done to that is done to the next one.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        if let Some(b) = self.built.take() {
            self.kept = Some(Kept::between_flat(&b.root, self.opts.marks(), b.marks()));
        }
        f(&mut self.opts);
        if self.opts.in_units {
            self.opts.reach = self.shown();
        }
        self
    }

    /// The last `r` shown.
    fn shown(&self) -> f32 {
        self.span.ends().1 as f32
    }

    /// Sets how far `r` goes.
    ///
    /// Like the other builder methods, it goes before or after the plane is moved and painted:
    /// it is drawn anew, and all of that is done to it again. What was changed by hand, with
    /// `root_mut`, only keeps its place: for that, use [`set_radius`](Self::set_radius).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite, or there would be more than 100 000 circles.
    #[track_caller]
    pub fn radius(mut self, radius: f32) -> Self {
        self.span = self.opts.span(radius);
        self.with(|_| ())
    }

    /// Sets how far apart the circles are, which are at its multiples. By default it is what
    /// gives a few of them: 1, 2 or 5 times a power of 10.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite, or there would be more than 100 000 circles.
    #[track_caller]
    pub fn step(mut self, step: f32) -> Self {
        self.opts.step = Some(step);
        self.span = self.opts.span(self.shown());
        self.with(|_| ())
    }

    /// Sets how many rays there are in the whole turn (default 12).
    ///
    /// # Panics
    ///
    /// If there are none, or more than 360.
    #[track_caller]
    pub fn rays(self, n: usize) -> Self {
        assert!(
            (1..=MOST_RAYS).contains(&n),
            "fernim: a PolarPlane has from 1 to {MOST_RAYS} rays, got {n}"
        );
        self.with(|o| o.rays = n)
    }

    /// Draws `n` fainter circles between each two, and as many rays between each two.
    ///
    /// # Panics
    ///
    /// If there are more than 99.
    #[track_caller]
    pub fn faded_lines(self, n: usize) -> Self {
        assert!(
            n <= MOST_FADED,
            "fernim: at most {MOST_FADED} faded lines fit between two of a grid, got {n}"
        );
        self.with(|o| o.faded = n)
    }

    /// Sets how wide it is in the scene, without the angles, whatever its radius is.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn size(self, width: f32) -> Self {
        assert!(
            width.is_finite() && width > 0.0,
            "fernim: the size of a PolarPlane must be positive and finite, got {width}"
        );
        self.with(|o| (o.reach, o.in_units) = (width / 2.0, false))
    }

    /// Sets the paint and width of the axis (default white, 2).
    #[track_caller]
    pub fn stroke(self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        self.with(|o| (o.style.stroke.paint, o.style.stroke.width) = (paint, width))
    }

    /// Sets the paint and width of the circles and the rays (default a dark blue, 2). The faded
    /// ones have half the width and half the opacity.
    #[track_caller]
    pub fn grid_stroke(self, paint: impl IntoPaint, width: f32) -> Self {
        let stroke = Stroke::new(paint, width);
        self.with(|o| o.grid_stroke = stroke)
    }

    /// Writes what `f` gives below the axis at each circle. It is called with `r` and the
    /// decimals that the step needs, as in [`Axes::numbers_with`](super::Axes::numbers_with).
    ///
    /// `fernim-text` does it with numbers: `PolarPlane().radii()`, or `numbers()` with the angles.
    pub fn radii_with(self, f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static) -> Self {
        self.with(|o| o.style.numbers = Some(NumberFn::new(f)))
    }

    /// Writes what `f` gives at the end of each ray. It is called with which one it is, from 0,
    /// and how many there are, so its angle is `k / n` of a turn.
    ///
    /// `fernim-text` does it with multiples of π: `PolarPlane().angles()`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// // a dot at each end, and a larger one at 0
    /// let plane = PolarPlane().angles_with(|k, _| {
    ///     Dot(ORIGIN).radius(if k == 0 { 0.1 } else { 0.05 }).into()
    /// });
    /// assert_eq!(plane.root().children[2].children.len(), 12);
    /// ```
    pub fn angles_with(self, f: impl Fn(usize, usize) -> VItem + Send + Sync + 'static) -> Self {
        self.with(|o| o.angles = Some(NumberFn::new(move |k, n| f(k as usize, n))))
    }

    /// [`radii_with`](Self::radii_with) for what a file knows by its name.
    #[doc(hidden)]
    pub fn radii_styled(
        self,
        name: &'static str,
        font_size: f32,
        f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
    ) -> Self {
        self.with(|o| o.style.numbers = Some(NumberFn::styled(name, font_size, f)))
    }

    /// [`angles_with`](Self::angles_with) for what a file knows by its name.
    #[doc(hidden)]
    pub fn angles_styled(
        self,
        name: &'static str,
        font_size: f32,
        f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
    ) -> Self {
        self.with(|o| o.angles = Some(NumberFn::styled(name, font_size, f)))
    }

    /// Where the coordinates `(r, angle)` are now. They may be out of the plane.
    pub fn c2p(&self, r: f32, angle: f32) -> Vec3 {
        self.coord_map().c2p(Vec3::new(r, angle, 0.0))
    }

    /// The coordinates `(r, angle)` of the point `p`, with the angle from 0 to a whole turn.
    /// `None` if the plane has been squashed to a line.
    pub fn p2c(&self, p: Vec3) -> Option<(f32, f32)> {
        self.coord_map().p2c(p).map(|c| (c.x, c.y))
    }

    /// Changes how far `r` goes and keeps everything else, such as its place and colors.
    ///
    /// # Panics
    ///
    /// Like [`radius`](Self::radius).
    #[track_caller]
    pub fn set_radius(&mut self, radius: f32) {
        self.span = self.opts.span(radius);
        self.draw_span();
    }

    fn draw_span(&mut self) {
        if let Some(b) = self.built.get_mut() {
            b.show(&self.opts, &self.span);
            // the root may look the same with another radius
            #[cfg(feature = "files")]
            crate::file::forget(&mut b.root);
        }
    }

    fn get(&self) -> &Built {
        self.built.get_or_init(|| {
            let mut built = Built::new(&self.opts, &self.span);
            if let Some(kept) = &self.kept {
                kept.put(&mut built.root);
            }
            built
        })
    }

    /// The curve `r = f(angle)`, from 0 to a whole turn: see [`Curve`]. For another range there
    /// is [`domain`](Curve::domain).
    ///
    /// It is drawn where the plane is now. To draw one that follows it, use its handle.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let plane = PolarPlane();
    /// // two turns
    /// let spiral = plane.plot(|angle| angle / PI).domain(0.0..=2.0 * TAU).into_item();
    /// assert!((*spiral.root().points.last().unwrap() - RIGHT * 4.0).length() < 1e-4);
    /// ```
    pub fn plot(&self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<CoordMap> {
        Curve::r_of_angle(self.coord_map(), f)
    }

    /// The curve `r = expr`, where the angle is `x`: see [`Handle::plot_expr`].
    ///
    /// # Panics
    ///
    /// If `expr` is not a formula, with what is wrong and where.
    #[track_caller]
    pub fn plot_expr(&self, expr: impl TryInto<Expr, Error: fmt::Display>) -> Curve<CoordMap> {
        Curve::of_polar_expr(self.coord_map(), expr)
    }

    /// The curve of the points `(r, angle) = f(t)`.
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
        Curve::parametric(self.coord_map(), f, t)
    }
}

impl Item for PolarPlane {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn coords(&self) -> Option<CoordMap> {
        Some(self.coord_map())
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(self.root());
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use crate::file::{args as arg, no_step};
        Ok(match name {
            "radius" => b.radius(arg(name, args)?),
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for PolarPlane {
    fn coordinate_marks(&self) -> usize {
        3
    }

    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        saved::describe(self)
    }

    fn root(&self) -> &VItem {
        &self.get().root
    }

    fn root_mut(&mut self) -> &mut VItem {
        self.get();
        let b = self.built.get_mut().expect("just built");
        // Every edit comes through here, including the one that turns the plane into something
        // without marks.
        b.marks = b.marks();
        &mut b.root
    }
}

impl CoordSystem for PolarPlane {
    /// Its coordinates are `r` and the angle.
    fn coord_map(&self) -> CoordMap {
        let radius = self.span.ends().1;
        let around = (-radius, radius);
        let map = CoordMap::new(self.get().marks(), around, around);
        map.polar().placed_as(self.root())
    }
}

impl From<PolarPlane> for VItem {
    fn from(p: PolarPlane) -> VItem {
        #[allow(unused_mut)]
        let mut v = p.root().clone();
        #[cfg(feature = "files")]
        if let Ok(data) = PolarPlaneData::of(&p) {
            crate::file::remember_before(&mut v, data);
        }
        v
    }
}

impl Interpolate for PolarPlane {
    /// Interpolates place and style, and the radius as its animation does.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        let span = self.span.blend(&other.span, t.into());
        // With the same radius in both, only place and style are left.
        let (mut out, mut to) = (self.clone(), other.clone());
        for p in [&mut out, &mut to] {
            p.get();
            p.span = span.clone();
            p.draw_span();
        }
        let (a, b) = (out.get(), to.get());
        let (from, to_marks) = (a.marks(), b.marks());
        let built = Built {
            root: interpolate_drawings(
                &a.root,
                &b.root,
                t,
                |v| root_marks(v).is_some(),
                |v| &mut v.children[AXIS..=AXIS],
            ),
            marks: std::array::from_fn(|i| from[i].lerp(to_marks[i], t)),
            numbers: a.numbers.interpolate(&b.numbers, t),
            drawn: span.clone(),
        };
        let (from, to) = (self.opts.reach, other.opts.reach);
        out.opts.reach = from + (to - from) * t.clamp(0.0, 1.0);
        out.span = span;
        out.built = OnceLock::from(built);
        out
    }
}

impl AnimBuilder<PolarPlane> {
    /// Animates how far `r` goes; see [the type](struct@PolarPlane#changing-the-radius).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(PolarPlane());
    /// sc.play(plane.anim().radius(30.0));
    /// assert!((sc.get(plane).c2p(30.0, PI / 2.0) - UP * 3.0).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`PolarPlane::radius`]. How many circles there are is not known until it is played.
    #[track_caller]
    pub fn radius(self, radius: f32) -> Self {
        check_radius(radius);
        step!(self, radius(radius), {
            self.final_op("radius", move |start, a, out| {
                out.span = start.span.blend(&start.opts.span(radius), a.into());
                out.draw_span();
            })
        })
    }
}

impl Handle<PolarPlane> {
    /// The coordinates `(r, angle)` of this plane, wherever they are when an animation or the
    /// scene uses the result; see [`CoordPoint`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(PolarPlane());
    /// let dot = sc.add(Dot(plane.at(1.0, 0.0)));
    /// sc.play((plane.anim().radius(6.0), dot.anim().move_to(plane.at(6.0, PI / 2.0))));
    /// assert!((sc.get(dot).center() - UP * 3.0).length() < 1e-4);
    /// ```
    pub fn at(self, r: f32, angle: f32) -> CoordPoint {
        CoordPoint::new(self, Vec3::new(r, angle, 0.0))
    }

    /// The curve `r = f(angle)`, from 0 to a whole turn, which follows the plane: see [`Curve`].
    /// For another range there is [`domain`](Curve::domain).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(PolarPlane());
    /// let rose = plane.plot(|angle| 2.0 * (3.0 * angle).cos()).color(YELLOW).on(&mut sc);
    /// sc.play(Create(rose));
    /// ```
    pub fn plot(self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<Self> {
        Curve::r_of_angle(self, f)
    }

    /// The curve `r = expr`, where the angle is `x`: `plane.plot_expr("1 + cos(x)")`. It can be
    /// saved in a file with its formula. See [`Expr`] for what there may be in it.
    ///
    /// # Panics
    ///
    /// If `expr` is not a formula, with what is wrong and where.
    #[track_caller]
    pub fn plot_expr(self, expr: impl TryInto<Expr, Error: fmt::Display>) -> Curve<Self> {
        Curve::of_polar_expr(self, expr)
    }

    /// The curve of the points `(r, angle) = f(t)`, which follows the plane.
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
        Curve::parametric(self, f, t)
    }

    /// The axis with its numbers, to animate it on its own.
    pub fn axis(self) -> Target<VItem> {
        self.part(&[AXIS])
    }

    /// The angles, to animate them on their own.
    pub fn angles(self) -> Target<VItem> {
        self.part(&[ANGLES])
    }
}

crate::short::short! {
    PolarPlane () -> PolarPlane;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_circles_whatever_the_radius() {
        let steps = [3.0, 4.0, 5.0, 6.0, 10.0, 2.0, 1.0, 0.5, 100.0, 0.03].map(usual_step);
        assert_eq!(steps, [1.0, 1.0, 1.0, 2.0, 2.0, 0.5, 0.2, 0.1, 20.0, 0.01]);
        for radius in [1e-20, 7e-5, 0.7, 12.3, 9e8, 1e30] {
            let circles = radius / usual_step(radius);
            assert!((2.0..=5.001).contains(&circles), "{radius}: {circles}");
        }
    }
}
