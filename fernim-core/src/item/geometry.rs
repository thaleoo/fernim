//! Geometry builders: each one is configured with chained setters and turned
//! into a [`VItem`] with `.build()` or `.into()`.

use super::point::points;
use super::style::{IntoPaint, color_setters, outline_setters};
use super::{Fill, GlowDot, Paint, Point, Stroke, VItem};
use crate::coords::CoordPoint;
use crate::math::bezier::{arc_bezier_points, line_bezier};
use crate::math::consts::{ORIGIN, TRANSPARENT, WHITE};
use crate::scene::Linked;
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[cfg(feature = "files")]
mod saved;
#[cfg(feature = "files")]
pub(crate) use saved::register;

/// Abbreviation for [`Circle`](struct@Circle).
pub type Circ = Circle;
/// Abbreviation for [`Rectangle`](struct@Rectangle).
pub type Rect = Rectangle;
/// Abbreviation for [`ArcBetweenPoints`](struct@ArcBetweenPoints).
pub type ABP = ArcBetweenPoints;
/// Abbreviation for [`Triangle`](struct@Triangle).
pub type Tri = Triangle;

// Internal macros: style setters and conversion to VItem shared by the builders.

macro_rules! stroke_setter {
    () => {
        /// Sets stroke paint and width.
        #[track_caller]
        pub fn stroke(mut self, paint: impl $crate::item::IntoPaint, width: f32) -> Self {
            self.stroke.paint = $crate::item::IntoPaint::into_paint(paint);
            self.stroke.width = width;
            self
        }
        outline_setters!(stroke, backdrop);
    };
}
pub(super) use stroke_setter;

macro_rules! fill_setter {
    () => {
        /// Sets fill paint and opacity.
        #[track_caller]
        pub fn fill(mut self, paint: impl $crate::item::IntoPaint, opacity: f32) -> Self {
            self.fill.paint = $crate::item::IntoPaint::into_paint(paint);
            self.fill.opacity = opacity;
            self
        }
        color_setters!(stroke, fill);
    };
}
pub(super) use fill_setter;

// For builders that wrap another one in `inner`.
macro_rules! inner_style {
    (stroke) => {
        /// Sets stroke paint and width.
        #[track_caller]
        pub fn stroke(mut self, paint: impl $crate::item::IntoPaint, width: f32) -> Self {
            self.inner = self.inner.stroke(paint, width);
            self
        }
        outline_setters!(inner.stroke, inner.backdrop);
    };
    (fill) => {
        /// Sets fill paint and opacity.
        #[track_caller]
        pub fn fill(mut self, paint: impl $crate::item::IntoPaint, opacity: f32) -> Self {
            self.inner = self.inner.fill(paint, opacity);
            self
        }

        /// Sets the paint of the stroke and of the fill, and leaves the width of the one and
        /// the opacity of the other.
        #[track_caller]
        pub fn color(mut self, paint: impl $crate::item::IntoPaint) -> Self {
            self.inner = self.inner.color(paint);
            self
        }

        /// Sets the opacity of the fill, and leaves its paint. If it has none yet, it takes
        /// that of the stroke.
        pub fn fill_opacity(mut self, opacity: f32) -> Self {
            self.inner = self.inner.fill_opacity(opacity);
            self
        }
    };
}

/// The item of a builder, which remembers it if there are files to save it in.
macro_rules! remembered {
    ($builder:expr) => {{
        #[cfg(feature = "files")]
        {
            crate::file::made($builder)
        }
        #[cfg(not(feature = "files"))]
        {
            $builder.build()
        }
    }};
}
pub(super) use remembered;

macro_rules! into_vitem {
    ($($t:ty),+ $(,)?) => {$(
        impl From<$t> for VItem {
            fn from(b: $t) -> VItem {
                remembered!(b)
            }
        }

        impl $crate::item::IntoItem for $t {
            type Item = VItem;
            fn into_item(self) -> VItem {
                remembered!(self)
            }
        }
    )+};
}

mod angle;
mod arrow;
mod combined;
mod star;
pub use angle::{Angle, RightAngle};
pub use arrow::{CurvedArrow, CurvedDoubleArrow, DoubleArrow};
pub use combined::{Combined, Difference, Exclusion, Intersection, Union};
pub use star::Star;

/// Item with the given points and style.
fn styled(points: Vec<Vec3>, stroke: Stroke, fill: Fill, backdrop: Option<Stroke>) -> VItem {
    VItem {
        points,
        stroke,
        fill,
        backdrop,
        ..VItem::empty()
    }
}

/// Cubic Bézier points of an arc from angle `a0` to angle `a1` (counterclockwise
/// when `a1 > a0`), one curve per quarter turn.
fn arc_points(radius: f32, a0: f32, a1: f32) -> Vec<Vec3> {
    let total = a1 - a0;
    let n = ((total.abs() / FRAC_PI_2).ceil() as usize).max(1);
    arc_bezier_points(radius, a0, total, n)
}

// Arc

/// A circular arc centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let arc = Arc(1.0, 0.0, PI).stroke(BLUE, 2.0).build();
/// assert!((arc.width() - 2.0).abs() < 1e-3);
/// ```
#[derive(Clone, Debug)]
pub struct Arc {
    /// Radius of the arc.
    pub radius: f32,
    /// Angle where the arc starts, in radians.
    pub start_angle: f32,
    /// Angle swept, in radians (negative goes clockwise).
    pub angle: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Arc {
    /// Creates an arc of `radius` that starts at `start_angle` and sweeps `angle`.
    pub fn new(radius: f32, start_angle: f32, angle: f32) -> Self {
        Self {
            radius,
            start_angle,
            angle,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let pts = arc_points(self.radius, self.start_angle, self.start_angle + self.angle);
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

// ArcBetweenPoints

/// An arc through two points that subtends `angle` at its center.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let arc = ArcBetweenPoints(LEFT, RIGHT, PI / 2.0).build();
/// assert!((arc.points[0] - LEFT).length() < 1e-4);
/// ```
#[derive(Clone, Debug)]
pub struct ArcBetweenPoints {
    /// First point of the arc.
    pub start: Vec3,
    /// Last point of the arc.
    pub end: Vec3,
    /// Angle swept at the center, in radians; zero gives a straight line.
    pub angle: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl ArcBetweenPoints {
    /// Creates an arc from `start` to `end` that sweeps `angle` (positive is
    /// counterclockwise from start to end). Panics unless `|angle| < TAU`.
    #[track_caller]
    pub fn new(start: impl Into<Point>, end: impl Into<Point>, angle: f32) -> Self {
        assert!(
            angle.abs() < TAU,
            "fernim: ArcBetweenPoints angle must satisfy |angle| < TAU"
        );
        Self {
            start: start.into().0,
            end: end.into().0,
            angle,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
        }
    }
    stroke_setter!();
    color_setters!(stroke);

    /// Builds the item.
    pub fn build(self) -> VItem {
        let chord = self.end - self.start;
        let pts = if self.angle.abs() < 1e-6 {
            line_bezier(self.start, self.end).to_vec()
        } else {
            let radius = chord.length() / (2.0 * (self.angle / 2.0).sin().abs());
            // The chord of an arc that starts at a0 and sweeps θ points along a0 + θ/2 + sign(θ)·π/2.
            let start_angle =
                chord.y.atan2(chord.x) - self.angle / 2.0 - self.angle.signum() * FRAC_PI_2;
            let mut raw = arc_points(radius, start_angle, start_angle + self.angle);
            let offset = self.start - raw[0];
            for p in &mut raw {
                *p += offset;
            }
            raw
        };
        styled(pts, self.stroke, Fill::default(), self.backdrop)
    }
}

// Circle

/// A circle centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let circle = Circle(3.0)
///     .stroke(BLUE, 2.0)
///     .fill(YELLOW, 0.5)
///     .build();
/// assert!((circle.width() - 6.0).abs() < 1e-3);
///
/// // one thing at a time
/// let disk = Circle(1.0).color(BLUE).fill_opacity(0.5).build();
/// assert_eq!(disk.fill, Fill::new(BLUE, 0.5));
/// ```
#[derive(Clone, Debug)]
pub struct Circle {
    /// Radius of the circle.
    pub radius: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Circle {
    /// Creates a circle with the given radius.
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        styled(
            arc_points(self.radius, 0.0, TAU),
            self.stroke,
            self.fill,
            self.backdrop,
        )
    }
}

// Dot

/// The radius of a dot, unless told otherwise.
pub(super) const DOT_RADIUS: f32 = 0.08;
/// The length of the tip of an arrow, unless told otherwise.
const ARROW_TIP_LENGTH: f32 = 0.35;

/// A filled circle with no stroke, centered at `point`.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let dot = Dot((1.0, 2.0)).color(GREEN).build();
/// assert!((dot.center() - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-4);
/// ```
#[derive(Clone, Debug)]
pub struct Dot {
    /// Center of the dot.
    pub point: Vec3,
    radius: f32,
    paint: Paint,
}

impl Dot {
    /// Creates a white dot of radius `0.08` at `point`.
    pub fn new(point: impl Into<Point>) -> Self {
        Self {
            point: point.into().0,
            radius: DOT_RADIUS,
            paint: WHITE.into(),
        }
    }

    /// Sets the radius.
    pub fn radius(mut self, r: f32) -> Self {
        self.radius = r;
        self
    }

    /// Sets the paint of the fill.
    #[track_caller]
    pub fn color(mut self, paint: impl IntoPaint) -> Self {
        self.paint = paint.into_paint();
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        let mut v = Circle::new(self.radius)
            .fill(self.paint, 1.0)
            .stroke(TRANSPARENT, 0.0)
            .build();
        v.shift(self.point);
        v
    }
}

/// Where a [`Dot`](fn@Dot) or a [`GlowDot`](fn@super::GlowDot) can be: a point of the scene, or
/// coordinates of some axes.
pub trait DotPlace {
    /// What gives the dot: a [`Dot`](struct@Dot), or one that is pinned to the axes.
    type Dot;
    /// What gives the one that shines, in the same way.
    type GlowDot;
    /// A white dot here.
    fn dot(self) -> Self::Dot;
    /// One that shines here.
    fn glow_dot(self) -> Self::GlowDot;
}

impl<P: Into<Point>> DotPlace for P {
    type Dot = Dot;
    type GlowDot = GlowDot;
    fn dot(self) -> Dot {
        Dot::new(self)
    }
    fn glow_dot(self) -> GlowDot {
        GlowDot::new(self)
    }
}

impl DotPlace for CoordPoint {
    type Dot = Linked<Dot>;
    type GlowDot = Linked<GlowDot>;
    fn dot(self) -> Linked<Dot> {
        super::ItemExt::pin(Dot::new(ORIGIN), self)
    }
    fn glow_dot(self) -> Linked<GlowDot> {
        super::ItemExt::pin(GlowDot::new(ORIGIN), self)
    }
}

/// A white dot of radius `0.08`: short for [`Dot::new`].
///
/// At some coordinates, it is [pinned](crate::item::ItemExt::pin) to them, so it goes where they
/// go.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let still = sc.add(Dot((1.0, 2.0)));
/// let axes = sc.add(Axes());
/// let dot = sc.add(Dot(axes.at(1.0, 2.0)).color(YELLOW).radius(0.1));
/// sc.play(axes.anim().shift(RIGHT));
/// assert!((sc.get(dot).center() - sc.get(still).center() - RIGHT).length() < 1e-4);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Dot<P: DotPlace>(place: P) -> P::Dot {
    place.dot()
}

impl Linked<Dot> {
    /// Sets the radius.
    pub fn radius(self, r: f32) -> Self {
        self.map(|dot| dot.radius(r))
    }

    /// Sets the paint of the fill.
    #[track_caller]
    pub fn color(self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        self.map(|dot| dot.color(paint))
    }
}

// Line

/// A straight segment.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let line = Line(LEFT, RIGHT).stroke(RED, 2.0).build();
/// assert_eq!(line.points[0], LEFT);
/// ```
#[derive(Clone, Debug)]
pub struct Line {
    /// First point.
    pub start: Vec3,
    /// Last point.
    pub end: Vec3,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl Line {
    /// Creates a line from `start` to `end`.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        Self {
            start: start.into().0,
            end: end.into().0,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
        }
    }
    stroke_setter!();
    color_setters!(stroke);

    /// Builds the item.
    pub fn build(self) -> VItem {
        styled(
            line_bezier(self.start, self.end).to_vec(),
            self.stroke,
            Fill::default(),
            self.backdrop,
        )
    }
}

/// A dashed line; each dash is a child [`Line`](struct@Line).
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let dashed = DashedLine(LEFT, RIGHT).dash_length(0.5).dash_ratio(0.5).build();
/// assert_eq!(dashed.children.len(), 4);
/// ```
#[derive(Clone, Debug)]
pub struct DashedLine {
    /// First point.
    pub start: Vec3,
    /// Last point.
    pub end: Vec3,
    /// Period of one dash plus its gap.
    pub dash_length: f32,
    /// Fraction of each period that is drawn, in `(0, 1]`.
    pub dash_ratio: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl DashedLine {
    /// Creates a dashed line from `start` to `end`.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        Self {
            start: start.into().0,
            end: end.into().0,
            dash_length: 0.2,
            dash_ratio: 0.5,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
        }
    }

    /// Sets the period of one dash plus its gap (default `0.2`).
    ///
    /// # Panics
    ///
    /// If it is not more than 0.
    #[track_caller]
    pub fn dash_length(mut self, l: f32) -> Self {
        assert!(l > 0.0, "fernim: DashedLine dash_length must be > 0");
        self.dash_length = l;
        self
    }

    /// Sets the drawn fraction of each period (default `0.5`).
    ///
    /// # Panics
    ///
    /// If it is outside `(0, 1]`.
    #[track_caller]
    pub fn dash_ratio(mut self, r: f32) -> Self {
        assert!(
            r > 0.0 && r <= 1.0,
            "fernim: DashedLine dash_ratio must be in (0, 1]"
        );
        self.dash_ratio = r;
        self
    }
    stroke_setter!();
    color_setters!(stroke);

    /// Builds the item.
    ///
    /// # Panics
    ///
    /// If `dash_length <= 0`, `dash_ratio` is outside `(0, 1]`, or the line
    /// would need more than 100 000 dashes (`dash_length` too small).
    #[track_caller]
    pub fn build(self) -> VItem {
        assert!(
            self.dash_length > 0.0,
            "fernim: DashedLine dash_length must be > 0"
        );
        assert!(
            self.dash_ratio > 0.0 && self.dash_ratio <= 1.0,
            "fernim: DashedLine dash_ratio must be in (0, 1]"
        );
        let total = (self.end - self.start).length();
        let mut parent = VItem::empty();
        parent.stroke = self.stroke.clone();
        if total < f32::EPSILON {
            return parent;
        }
        let n_dashes = (total / self.dash_length).ceil();
        assert!(
            n_dashes <= MAX_DASHES as f32,
            "fernim: DashedLine has too many dashes (dash_length too small): more than {MAX_DASHES}"
        );
        let n_dashes = (n_dashes as usize).max(1);
        let visible = self.dash_length * self.dash_ratio;
        for i in 0..n_dashes {
            let t0 = (i as f32 * self.dash_length) / total;
            let t1 = ((i as f32 * self.dash_length + visible) / total).min(1.0);
            if t0 >= 1.0 {
                break;
            }
            let a = self.start.lerp(self.end, t0);
            let b = self.start.lerp(self.end, t1);
            parent.add(styled(
                line_bezier(a, b).to_vec(),
                self.stroke.clone(),
                Fill::default(),
                self.backdrop.clone(),
            ));
        }
        parent
    }
}

/// Most dashes a [`DashedLine`] builds; more means `dash_length` is too small.
const MAX_DASHES: usize = 100_000;

// Polyline / Polygon / RegularPolygon

/// An open path of straight segments through `vertices`.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let p = Polyline(vec![LEFT, ORIGIN, UP]).build();
/// assert_eq!(p.points.len(), 8);
/// ```
#[derive(Clone, Debug)]
pub struct Polyline {
    /// Vertices, at least two.
    pub vertices: Vec<Vec3>,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl Polyline {
    /// Creates a polyline. Panics if there are fewer than 2 vertices.
    #[track_caller]
    pub fn new(vertices: impl IntoIterator<Item: Into<Point>>) -> Self {
        let vertices = points(vertices);
        assert!(
            vertices.len() >= 2,
            "fernim: Polyline needs at least 2 vertices"
        );
        Self {
            vertices,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
        }
    }
    stroke_setter!();
    color_setters!(stroke);

    /// Builds the item.
    pub fn build(self) -> VItem {
        let pts = self
            .vertices
            .windows(2)
            .flat_map(|w| line_bezier(w[0], w[1]))
            .collect();
        styled(pts, self.stroke, Fill::default(), self.backdrop)
    }
}

/// A closed polygon through `vertices`.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let tri = Polygon(vec![LEFT, RIGHT, UP]).fill(BLUE, 0.5).build();
/// assert_eq!(tri.points.len(), 12);
/// ```
#[derive(Clone, Debug)]
pub struct Polygon {
    /// Vertices, at least three.
    pub vertices: Vec<Vec3>,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Polygon {
    /// Creates a polygon. Panics if there are fewer than 3 vertices.
    #[track_caller]
    pub fn new(vertices: impl IntoIterator<Item: Into<Point>>) -> Self {
        let vertices = points(vertices);
        assert!(
            vertices.len() >= 3,
            "fernim: Polygon needs at least 3 vertices"
        );
        Self {
            vertices,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let n = self.vertices.len();
        let pts = (0..n)
            .flat_map(|i| line_bezier(self.vertices[i], self.vertices[(i + 1) % n]))
            .collect();
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

/// A regular polygon inscribed in a circle of `radius`.
///
/// With an odd number of sides the first vertex points up; with an even number
/// it points right.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let hex = RegularPolygon(6, 1.0).build();
/// assert_eq!(hex.points.len(), 24);
/// ```
#[derive(Clone, Debug)]
pub struct RegularPolygon {
    /// Number of sides, at least 3.
    pub n: usize,
    /// Circumradius.
    pub radius: f32,
    /// Angle of the first vertex, in radians.
    pub start_angle: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl RegularPolygon {
    /// Creates a regular polygon of `n` sides. Panics if `n < 3`.
    #[track_caller]
    pub fn new(n: usize, radius: f32) -> Self {
        assert!(n >= 3, "fernim: RegularPolygon needs at least 3 sides");
        Self {
            n,
            radius,
            start_angle: if n.is_multiple_of(2) { 0.0 } else { PI / 2.0 },
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }

    /// Sets the angle of the first vertex.
    pub fn start_angle(mut self, a: f32) -> Self {
        self.start_angle = a;
        self
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let verts = (0..self.n).map(|i| {
            let a = self.start_angle + i as f32 * TAU / self.n as f32;
            Vec3::new(a.cos() * self.radius, a.sin() * self.radius, 0.0)
        });
        Polygon {
            stroke: self.stroke,
            backdrop: self.backdrop,
            fill: self.fill,
            ..Polygon::new(verts)
        }
        .build()
    }
}

/// An equilateral triangle inscribed in a circle of `radius`.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let tri = Triangle(2.0).fill(BLUE, 0.5).build();
/// assert_eq!(tri.points.len(), 12);
/// ```
#[derive(Clone, Debug)]
pub struct Triangle {
    inner: RegularPolygon,
}

impl Triangle {
    /// Creates a triangle with the given circumradius.
    pub fn new(radius: f32) -> Self {
        Self {
            inner: RegularPolygon::new(3, radius),
        }
    }
    inner_style!(stroke);
    inner_style!(fill);

    /// Builds the item.
    pub fn build(self) -> VItem {
        self.inner.build()
    }
}

// Rectangle / Square / RoundedRectangle

/// A rectangle centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let r = Rectangle(4.0, 2.0).stroke(WHITE, 2.0).fill(BLUE, 0.5).build();
/// assert!((r.width() - 4.0).abs() < 1e-5);
/// ```
#[derive(Clone, Debug)]
pub struct Rectangle {
    /// Width (along X).
    pub width: f32,
    /// Height (along Y).
    pub height: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Rectangle {
    /// Creates a rectangle with the given width and height.
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let (w, h) = (self.width / 2.0, self.height / 2.0);
        let vertices = vec![
            Vec3::new(w, h, 0.0),
            Vec3::new(-w, h, 0.0),
            Vec3::new(-w, -h, 0.0),
            Vec3::new(w, -h, 0.0),
        ];
        Polygon {
            stroke: self.stroke,
            backdrop: self.backdrop,
            fill: self.fill,
            ..Polygon::new(vertices)
        }
        .build()
    }
}

/// A square centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let s = Square(3.0).stroke(GREEN, 2.0).fill(PURPLE, 0.5).build();
/// assert!((s.height() - 3.0).abs() < 1e-5);
/// ```
#[derive(Clone, Debug)]
pub struct Square {
    inner: Rectangle,
}

impl Square {
    /// Creates a square with the given side length.
    pub fn new(side: f32) -> Self {
        Self {
            inner: Rectangle::new(side, side),
        }
    }
    inner_style!(stroke);
    inner_style!(fill);

    /// Builds the item.
    pub fn build(self) -> VItem {
        self.inner.build()
    }
}

/// A rectangle with rounded corners, centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let r = RoundedRectangle(4.0, 2.0, 0.3).build();
/// assert!((r.width() - 4.0).abs() < 1e-4);
/// ```
#[derive(Clone, Debug)]
pub struct RoundedRectangle {
    /// Width (along X).
    pub width: f32,
    /// Height (along Y).
    pub height: f32,
    /// Corner radius; clamped to half the shorter side.
    pub corner_radius: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl RoundedRectangle {
    /// Creates a rounded rectangle.
    pub fn new(width: f32, height: f32, corner_radius: f32) -> Self {
        Self {
            width,
            height,
            corner_radius,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let (w, h) = (self.width / 2.0, self.height / 2.0);
        let r = self.corner_radius.min(w).min(h);
        let corners = [
            (Vec3::new(w - r, h - r, 0.0), 0.0),
            (Vec3::new(-w + r, h - r, 0.0), PI / 2.0),
            (Vec3::new(-w + r, -h + r, 0.0), PI),
            (Vec3::new(w - r, -h + r, 0.0), 3.0 * PI / 2.0),
        ];
        let mut pts = Vec::new();
        for i in 0..4 {
            let (center, start_angle) = corners[i];
            pts.extend(
                arc_bezier_points(r, start_angle, PI / 2.0, 1)
                    .into_iter()
                    .map(|p| p + center),
            );
            let arc_end = *pts.last().expect("arc has points");
            let (next_center, next_start) = corners[(i + 1) % 4];
            let next_pt = next_center + Vec3::new(next_start.cos(), next_start.sin(), 0.0) * r;
            if (arc_end - next_pt).length() > 1e-6 {
                pts.extend_from_slice(&line_bezier(arc_end, next_pt));
            }
        }
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

// Arrow / Vector / ArrowTip

/// An arrow from `start` to `end`: a child shaft [`Line`](struct@Line) and a child triangular tip.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let a = Arrow(ORIGIN, RIGHT * 3.0).color(YELLOW).build();
/// assert_eq!(a.children.len(), 2);
/// ```
#[derive(Clone, Debug)]
pub struct Arrow {
    /// Tail of the arrow.
    pub start: Vec3,
    /// Tip of the arrow.
    pub end: Vec3,
    /// Length of the tip along the shaft.
    pub tip_length: f32,
    /// Width of the tip.
    pub tip_width: f32,
    /// How much of a turn the shaft makes, in radians; zero for a straight one.
    pub angle: f32,
    double: bool,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    paint: Paint,
}

impl Arrow {
    /// Creates a white arrow from `start` to `end`.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        Self {
            start: start.into().0,
            end: end.into().0,
            tip_length: ARROW_TIP_LENGTH,
            tip_width: ARROW_TIP_LENGTH,
            angle: 0.0,
            double: false,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            paint: WHITE.into(),
        }
    }

    /// Sets the tip length and width.
    pub fn tip_size(mut self, l: f32, w: f32) -> Self {
        self.tip_length = l;
        self.tip_width = w;
        self
    }
    stroke_setter!();

    /// Sets both the paint of the shaft and that of the tip.
    #[track_caller]
    pub fn color(mut self, paint: impl IntoPaint) -> Self {
        self.paint = paint.into_paint();
        self.stroke.paint = self.paint.clone();
        self
    }

    /// Builds the item; a zero-length arrow gives an empty item.
    pub fn build(self) -> VItem {
        if self.double || self.angle != 0.0 {
            return self.bent();
        }
        let dir = (self.end - self.start).normalize_or_zero();
        if dir == Vec3::ZERO {
            return VItem::empty();
        }
        let shaft_end = self.end - dir * self.tip_length;
        let mut parent = VItem::empty();
        parent.stroke.paint = self.stroke.paint.clone();
        parent.fill.paint = self.paint.clone();
        let shaft = styled(
            line_bezier(self.start, shaft_end).to_vec(),
            self.stroke,
            Fill::default(),
            self.backdrop.clone(),
        );
        let perp = Vec3::new(-dir.y, dir.x, 0.0) * (self.tip_width / 2.0);
        let mut tip = Polygon::new(vec![self.end, shaft_end + perp, shaft_end - perp])
            .stroke(self.paint.clone(), 2.0)
            .fill(self.paint, 1.0)
            .build();
        tip.backdrop = self.backdrop;
        parent.add(shaft).add(tip);
        parent
    }
}

/// An [`Arrow`](struct@Arrow) from the origin to `direction`.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let v = Vector(UP * 2.0).color(RED).build();
/// assert!((v.top().y - 2.0).abs() < 1e-4);
/// ```
#[derive(Clone, Debug)]
pub struct Vector {
    inner: Arrow,
}

impl Vector {
    /// Creates a vector pointing to `direction`.
    pub fn new(direction: impl Into<Point>) -> Self {
        Self {
            inner: Arrow::new(Vec3::ZERO, direction),
        }
    }

    /// Sets the paint of the whole vector.
    #[track_caller]
    pub fn color(mut self, paint: impl IntoPaint) -> Self {
        self.inner = self.inner.color(paint);
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        self.inner.build()
    }
}

/// A triangular arrow tip pointing along +X.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let tip = ArrowTip().length(0.5).width(0.3).build();
/// assert!((tip.width() - 0.5).abs() < 1e-5);
/// ```
#[derive(Clone, Debug)]
pub struct ArrowTip {
    /// Length along +X.
    pub length: f32,
    /// Width of the base.
    pub width: f32,
    fill: Fill,
    stroke: Stroke,
    backdrop: Option<Stroke>,
}

impl Default for ArrowTip {
    fn default() -> Self {
        Self {
            length: ARROW_TIP_LENGTH,
            width: ARROW_TIP_LENGTH,
            fill: Fill::new(WHITE, 1.0),
            stroke: Stroke::new(WHITE, 0.0),
            backdrop: None,
        }
    }
}

impl ArrowTip {
    /// Creates a white tip with the default size.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the length.
    pub fn length(mut self, l: f32) -> Self {
        self.length = l;
        self
    }

    /// Sets the base width.
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    fill_setter!();
    stroke_setter!();

    /// Builds the tip pointing along +X, with its apex at `(length, 0)`.
    pub fn build(self) -> VItem {
        let apex = Vec3::new(self.length, 0.0, 0.0);
        let top = Vec3::new(0.0, self.width * 0.5, 0.0);
        let bot = Vec3::new(0.0, -self.width * 0.5, 0.0);
        Polygon {
            stroke: self.stroke,
            backdrop: self.backdrop,
            fill: self.fill,
            ..Polygon::new(vec![apex, top, bot])
        }
        .build()
    }

    /// Builds the tip oriented along `dir` with its apex at `tip_pos`.
    pub fn build_at(self, tip_pos: Vec3, dir: Vec3) -> VItem {
        let length = self.length;
        let mut v = self.build();
        let angle = dir.y.atan2(dir.x);
        let center = v.center();
        v.rotate_axis(angle, Vec3::Z, center);
        let rotated_apex = Vec3::new(length * angle.cos(), length * angle.sin(), 0.0);
        let current_apex = center + rotated_apex * (2.0 / 3.0);
        v.shift(tip_pos - current_apex);
        v
    }
}

// Ellipse / Sector / Annulus / AnnulusSector

/// An ellipse centered at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let e = Ellipse(3.0, 1.5).stroke(WHITE, 2.0).fill(BLUE, 0.3).build();
/// assert!((e.width() - 6.0).abs() < 1e-3);
/// ```
#[derive(Clone, Debug)]
pub struct Ellipse {
    /// Horizontal semi-axis.
    pub rx: f32,
    /// Vertical semi-axis.
    pub ry: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Ellipse {
    /// Creates an ellipse with semi-axes `rx` and `ry`.
    pub fn new(rx: f32, ry: f32) -> Self {
        Self {
            rx,
            ry,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let pts = arc_points(1.0, 0.0, TAU)
            .into_iter()
            .map(|p| Vec3::new(p.x * self.rx, p.y * self.ry, 0.0))
            .collect();
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

/// A circular sector (pie slice) that starts at `start_angle` and sweeps `angle`, as an
/// [`Arc`](struct@Arc) does, with its apex at the origin.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let s = Sector(2.0, PI / 2.0, PI / 2.0).fill(BLUE, 0.5).build();
/// assert!((s.left().x + 2.0).abs() < 1e-3 && s.right().x.abs() < 1e-3);
/// ```
#[derive(Clone, Debug)]
pub struct Sector {
    /// Radius.
    pub radius: f32,
    /// Start angle, in radians.
    pub start_angle: f32,
    /// Angle swept, in radians (negative goes clockwise).
    pub angle: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Sector {
    /// Creates a sector of the given `radius` that sweeps `angle` from `start_angle`.
    pub fn new(radius: f32, start_angle: f32, angle: f32) -> Self {
        Self {
            radius,
            start_angle,
            angle,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let at = |r: f32, a: f32| Vec3::new(r * a.cos(), r * a.sin(), 0.0);
        let (a0, a1) = (self.start_angle, self.start_angle + self.angle);
        let mut pts = Vec::new();
        pts.extend_from_slice(&line_bezier(Vec3::ZERO, at(self.radius, a0)));
        pts.extend(arc_points(self.radius, a0, a1));
        pts.extend_from_slice(&line_bezier(at(self.radius, a1), Vec3::ZERO));
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

/// A ring between two radii. It has two subpaths, the inner one clockwise, so
/// the fill leaves the hole empty.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let ring = Annulus(1.0, 2.5).fill(BLUE, 0.4).build();
/// assert_eq!(ring.subpath_ranges().len(), 2);
/// ```
#[derive(Clone, Debug)]
pub struct Annulus {
    /// Inner radius.
    pub inner_r: f32,
    /// Outer radius.
    pub outer_r: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl Annulus {
    /// Creates a ring. Panics if `inner_r >= outer_r`.
    #[track_caller]
    pub fn new(inner_r: f32, outer_r: f32) -> Self {
        assert!(
            inner_r < outer_r,
            "fernim: Annulus inner_r must be less than outer_r"
        );
        Self {
            inner_r,
            outer_r,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let mut v = styled(
            arc_points(self.outer_r, 0.0, TAU),
            self.stroke,
            self.fill,
            self.backdrop,
        );
        // Clockwise, against the outer contour, so the hole stays open under
        // either fill rule: a morph takes the target's rule from its first frame.
        let inner = arc_points(self.inner_r, TAU, 0.0);
        v.start_new_path(inner[0]);
        v.points.extend_from_slice(&inner[1..]);
        v
    }
}

/// The part of a ring that starts at `start_angle` and sweeps `angle`, as an
/// [`Arc`](struct@Arc) does.
///
/// # Examples
/// ```
/// use fernim_core::prelude::*;
///
/// let piece = AnnulusSector(1.0, 2.5, 0.0, PI / 3.0).fill(YELLOW, 0.6).build();
/// assert_eq!(piece.points.len() % 4, 0);
/// ```
#[derive(Clone, Debug)]
pub struct AnnulusSector {
    /// Inner radius.
    pub inner_r: f32,
    /// Outer radius.
    pub outer_r: f32,
    /// Start angle, in radians.
    pub start_angle: f32,
    /// Angle swept, in radians (negative goes clockwise).
    pub angle: f32,
    stroke: Stroke,
    backdrop: Option<Stroke>,
    fill: Fill,
}

impl AnnulusSector {
    /// Creates a ring sector. Panics if `inner_r >= outer_r`.
    #[track_caller]
    pub fn new(inner_r: f32, outer_r: f32, start_angle: f32, angle: f32) -> Self {
        assert!(
            inner_r < outer_r,
            "fernim: AnnulusSector inner_r must be less than outer_r"
        );
        Self {
            inner_r,
            outer_r,
            start_angle,
            angle,
            stroke: Stroke::new(WHITE, 4.0),
            backdrop: None,
            fill: Fill::default(),
        }
    }
    stroke_setter!();
    fill_setter!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let at = |r: f32, a: f32| Vec3::new(r * a.cos(), r * a.sin(), 0.0);
        let (a0, a1) = (self.start_angle, self.start_angle + self.angle);
        let mut pts = Vec::new();
        pts.extend_from_slice(&line_bezier(at(self.inner_r, a0), at(self.outer_r, a0)));
        pts.extend(arc_points(self.outer_r, a0, a1));
        pts.extend_from_slice(&line_bezier(at(self.outer_r, a1), at(self.inner_r, a1)));
        pts.extend(arc_points(self.inner_r, a1, a0));
        styled(pts, self.stroke, self.fill, self.backdrop)
    }
}

into_vitem!(
    Arc,
    ArcBetweenPoints,
    Circle,
    Dot,
    Line,
    DashedLine,
    Polyline,
    Polygon,
    RegularPolygon,
    Triangle,
    Rectangle,
    Square,
    RoundedRectangle,
    Arrow,
    Vector,
    ArrowTip,
    Ellipse,
    Sector,
    Annulus,
    AnnulusSector,
);

crate::short::short! {
    Arc (radius: f32, start_angle: f32, angle: f32) -> Arc;
    ArcBetweenPoints (start: impl Into<Point>, end: impl Into<Point>, angle: f32) -> ArcBetweenPoints;
    Circle (radius: f32) -> Circle;
    Line (start: impl Into<Point>, end: impl Into<Point>) -> Line;
    DashedLine (start: impl Into<Point>, end: impl Into<Point>) -> DashedLine;
    Arrow (start: impl Into<Point>, end: impl Into<Point>) -> Arrow;
    ArrowTip () -> ArrowTip;
    Vector (direction: impl Into<Point>) -> Vector;
    Polyline (vertices: impl IntoIterator<Item: Into<Point>>) -> Polyline;
    Polygon (vertices: impl IntoIterator<Item: Into<Point>>) -> Polygon;
    RegularPolygon (n: usize, radius: f32) -> RegularPolygon;
    Triangle (radius: f32) -> Triangle;
    Rectangle (width: f32, height: f32) -> Rectangle;
    Square (side: f32) -> Square;
    RoundedRectangle (width: f32, height: f32, corner_radius: f32) -> RoundedRectangle;
    Ellipse (rx: f32, ry: f32) -> Ellipse;
    Sector (radius: f32, start_angle: f32, angle: f32) -> Sector;
    Annulus (inner_r: f32, outer_r: f32) -> Annulus;
    AnnulusSector (inner_r: f32, outer_r: f32, start_angle: f32, angle: f32) -> AnnulusSector;
    Circ (radius: f32) -> Circ;
    Rect (width: f32, height: f32) -> Rect;
    ABP (start: impl Into<Point>, end: impl Into<Point>, angle: f32) -> ABP;
    Tri (radius: f32) -> Tri;
}
