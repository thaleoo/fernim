//! Lines, arrows and dots with a body, for scenes in space: [`Line3D`](struct@Line3D),
//! [`Arrow3D`](struct@Arrow3D) and [`Dot3D`](struct@Dot3D).
//!
//! The first two are rods. A rod is a mesh that knows that it is one, so that it is made again
//! between its ends where any other mesh would be stretched: it keeps its thickness and the
//! size of its tip.

use super::interpolate::lerp_point;
use super::kind::MeshTopology;
use super::surface::into_vitem;
#[cfg(feature = "files")]
use super::surface::object;
use super::{Fill, Kind, Point, Sphere, VItem};
use crate::math::arc::ArcStep;
use crate::math::consts::WHITE;
use glam::Vec3;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

/// The radius of a line, and of an arrow behind its tip.
const RADIUS: f32 = 0.025;
/// The length and the width of the tip of an arrow.
const TIP: (f32, f32) = (0.3, 0.2);
/// The cells around a rod and along it, up to its tip.
const RESOLUTION: (usize, usize) = (24, 12);
/// The rows of cells of a tip.
const TIP_ROWS: usize = 3;
/// The cells of a [`Dot3D`] around it and from pole to pole.
const DOT_RESOLUTION: (usize, usize) = (32, 16);
/// A tip is at most this part of its arrow. If the arrow is shorter, all of it is smaller.
const MOST_TIP: f32 = 2.0 / 3.0;
/// How far a point of a rod can be from its place, as a part of its radius, and for the
/// rounding, of how far it is from the origin.
const TOLERANCE: (f32, f32) = (0.01, 1e-5);

/// How many cells a rod has around it and along it, up to its tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RodCells {
    around: usize,
    along: usize,
}

impl RodCells {
    /// The middle of the start, its edge, the sides, the back of the tip and the tip.
    fn rows(self) -> usize {
        2 + (self.along + 1) + 2 + (TIP_ROWS + 1)
    }

    /// # Panics
    ///
    /// If there are more vertices than a `u32` can count.
    fn topology(self) -> Arc<MeshTopology> {
        // most rods are of these, and what shares a topology is compared at once
        static USUAL: OnceLock<Arc<MeshTopology>> = OnceLock::new();
        if (self.around, self.along) == RESOLUTION {
            return USUAL.get_or_init(|| self.new_topology()).clone();
        }
        self.new_topology()
    }

    fn new_topology(self) -> Arc<MeshTopology> {
        let (around, rows) = (self.around, self.rows());
        let row = around.saturating_add(1);
        let count = row.saturating_mul(rows);
        assert!(
            u32::try_from(count).is_ok(),
            "fernim: a line of {around} by {} cells has too many vertices",
            self.along
        );
        let cell = |j: usize, i: usize| {
            let a = j * row + i;
            let [a, b, c, d] = [a, a + 1, a + 1 + row, a + row].map(|i| i as u32);
            [[a, b, c], [a, c, d]]
        };
        let cells = (0..rows - 1).flat_map(|j| (0..around).flat_map(move |i| cell(j, i)));
        // where it closes around itself, but not from one row to the next one in the same
        // place, as those edges are sharp
        let seam = (1..rows - 1).map(|j| [j * row, j * row + around].map(|i| i as u32).to_vec());
        let topology = MeshTopology::joined_at(count, cells.collect(), seam.collect());
        Arc::new(topology.closed().of_a_rod(self))
    }
}

/// What a line or an arrow with a body is. A line is an arrow whose tip has no length and is as
/// wide as the rest, so that one can turn into the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rod {
    cells: RodCells,
    pub(crate) start: Vec3,
    pub(crate) end: Vec3,
    /// Where it goes if both ends are in the same place.
    along: Vec3,
    /// Where the first point of each row is, from the axis.
    across: Vec3,
    radius: f32,
    tip_radius: f32,
    tip_length: f32,
}

impl Rod {
    fn new(
        [start, end]: [Vec3; 2],
        radius: f32,
        (tip_length, tip_radius): (f32, f32),
        (around, along): (usize, usize),
    ) -> Self {
        let direction = (end - start).try_normalize().unwrap_or(Vec3::X);
        Self {
            cells: RodCells {
                around: around.max(3),
                along: along.max(1),
            },
            start,
            end,
            along: direction,
            across: direction.any_orthonormal_vector(),
            radius,
            tip_radius,
            tip_length,
        }
    }

    /// The rod that `v` is, without its children, if it still is one: nothing has bent it or
    /// flattened it.
    pub(crate) fn of(v: &VItem) -> Option<Self> {
        let Kind::Mesh(topology) = &v.kind else {
            return None;
        };
        let cells = topology.rod()?;
        let [mark, side, rim, neck] = *v.marks.first_chunk()?;
        if v.points.len() != topology.vertices() || v.marks.len() != 4 {
            return None;
        }
        let (start, end) = (*v.points.first()?, *v.points.last()?);
        let (to_side, to_neck) = (side - start, neck - start);
        let along = (end - start).try_normalize();
        let rod = Self {
            cells,
            start,
            end,
            along: along.or(to_neck.try_normalize()).unwrap_or(Vec3::X),
            across: to_side.try_normalize()?,
            radius: to_side.length(),
            tip_radius: (rim - start).length(),
            tip_length: to_neck.length(),
        };
        let near = |p: Vec3, q: Vec3| {
            let (own, far) = TOLERANCE;
            (p - q).abs().max_element() <= own * rod.radius + far * p.abs().max_element()
        };
        let marks = rod.marks();
        let is_whole = near(mark, start)
            && marks.iter().zip(&v.marks).all(|(p, q)| near(*p, *q))
            && rod
                .points()
                .iter()
                .zip(&v.points)
                .all(|(p, q)| near(*p, *q));
        is_whole.then_some(rod)
    }

    /// The same between other ends, as thick as it was.
    pub(crate) fn between(self, start: Vec3, end: Vec3) -> Self {
        Self {
            start,
            end,
            along: (end - start).try_normalize().unwrap_or(self.along),
            ..self
        }
        .upright(self.across)
    }

    /// The same with its rows turned as near to `across` as they can be.
    fn upright(self, across: Vec3) -> Self {
        let across = across.reject_from_normalized(self.along).try_normalize();
        Self {
            across: across.unwrap_or_else(|| self.along.any_orthonormal_vector()),
            ..self
        }
    }

    /// The part up to `a`, with its tip at the end.
    pub(crate) fn drawn(self, a: f32) -> Self {
        self.between(self.start, self.start.lerp(self.end, a))
    }

    /// The one between two with as many cells.
    fn lerp(&self, other: &Self, step: ArcStep) -> Self {
        let size = |a: f32, b: f32| (a + (b - a) * step.t).max(0.0);
        let ends = [(self.start, other.start), (self.end, other.end)];
        let [start, end] = ends.map(|(p, q)| lerp_point(p, q, step));
        let middle = self.across.lerp(other.across, step.t);
        let across = middle.try_normalize().unwrap_or(self.across);
        let sized = Self {
            along: self
                .along
                .lerp(other.along, step.t)
                .normalize_or(self.along),
            radius: size(self.radius, other.radius),
            tip_radius: size(self.tip_radius, other.tip_radius),
            tip_length: size(self.tip_length, other.tip_length),
            ..*self
        };
        sized.between(start, end).upright(across)
    }

    /// How large its section and its tip are drawn: `1` unless it is too short for them.
    fn part(&self) -> f32 {
        let least = (self.tip_length / MOST_TIP).max(2.0 * self.radius);
        let length = self.start.distance(self.end);
        if length < least { length / least } else { 1.0 }
    }

    /// Its points, by rows from the start. The first one is the start, and the last one, the end.
    fn points(&self) -> Vec<Vec3> {
        let RodCells { around, along } = self.cells;
        let up = self.along.cross(self.across);
        let circle: Vec<Vec3> = (0..=around)
            .map(|i| {
                // the last one is the first one
                let (sin, cos) = (TAU * (i % around) as f32 / around as f32).sin_cos();
                self.across * cos + up * sin
            })
            .collect();
        let k = self.part();
        let (radius, tip) = (self.radius * k, self.tip_radius * k);
        let neck = self.end - self.along * (self.tip_length * k);
        let share = |i: usize, n: usize| i as f32 / n as f32;
        let sides = (0..=along).map(|i| (self.start.lerp(neck, share(i, along)), radius));
        let cone = (0..=TIP_ROWS).map(|i| {
            let part = share(i, TIP_ROWS);
            (neck.lerp(self.end, part), tip * (1.0 - part))
        });
        let rows = [(self.start, 0.0), (self.start, radius)].into_iter();
        let rows = rows.chain(sides).chain([(neck, radius), (neck, tip)]);
        rows.chain(cone)
            .flat_map(|(middle, far)| circle.iter().map(move |c| middle + *c * far))
            .collect()
    }

    /// What tells its size, also while it is drawn smaller.
    fn marks(&self) -> [Vec3; 4] {
        [
            Vec3::ZERO,
            self.across * self.radius,
            self.across * self.tip_radius,
            self.along * self.tip_length,
        ]
        .map(|by| self.start + by)
    }

    /// Puts it where the points of `v` are, which has as many.
    pub(crate) fn put(&self, v: &mut VItem) {
        v.points = self.points();
        v.marks = self.marks().to_vec();
    }

    fn build(self, fill: Fill) -> VItem {
        let mut v = VItem {
            fill,
            ..VItem::mesh(self.points(), self.cells.topology())
        };
        v.marks = self.marks().to_vec();
        v
    }
}

/// Puts in `out` the rod between `a` and `b`, if both of them are rods with as many cells.
pub(crate) fn lerp_rods(a: &VItem, b: &VItem, step: ArcStep, out: &mut VItem) {
    // at the ends it is exactly one of them
    if step.t == 0.0 || step.t == 1.0 {
        return;
    }
    if let Some(from) = Rod::of(a)
        && let Some(to) = Rod::of(b)
        && from.cells == to.cells
    {
        from.lerp(&to, step).put(out);
    }
}

/// Like [`VItem::apply_fn`], but of a rod it only moves the ends.
pub(crate) fn carry(v: &mut VItem, f: &impl Fn(Vec3) -> Vec3) {
    if let Some(rod) = Rod::of(v) {
        rod.between(f(rod.start), f(rod.end)).put(v);
        v.move_references(f);
    } else {
        v.apply_own_fn(f);
    }
    for c in &mut v.children {
        carry(c, f);
    }
}

macro_rules! body_setters {
    () => {
        /// Sets the paint (white by default), and leaves the opacity.
        #[track_caller]
        pub fn color(mut self, paint: impl $crate::item::IntoPaint) -> Self {
            self.fill.paint = $crate::item::IntoPaint::into_paint(paint);
            self
        }

        /// Sets the paint and its opacity (white and opaque by default). See
        /// [`Surface::fill`](super::Surface::fill) for what is seen through.
        #[track_caller]
        pub fn fill(mut self, paint: impl $crate::item::IntoPaint, opacity: f32) -> Self {
            (self.fill.paint, self.fill.opacity) =
                ($crate::item::IntoPaint::into_paint(paint), opacity);
            self
        }

        /// Sets how much it shines where it gives back a light as a mirror would: from `0`, as
        /// paper, which is the default, to `1`, as something polished.
        pub fn shine(mut self, shine: f32) -> Self {
            self.fill.shine = shine;
            self
        }

        /// Sets the opacity, and leaves the paint.
        pub fn fill_opacity(mut self, opacity: f32) -> Self {
            self.fill.opacity = opacity;
            self
        }
    };
}

macro_rules! rod_setters {
    () => {
        /// Sets how far its sides are from its middle (default 0.025), in units of the scene.
        pub fn radius(mut self, radius: f32) -> Self {
            self.radius = radius;
            self
        }

        body_setters!();

        /// Sets how many cells there are around it and along it (default 24 by 12). There are
        /// at least 3 by 1.
        ///
        /// More around it are for one that is seen from very near, and more along it, for one
        /// that [`apply_fn`](VItem::apply_fn) bends.
        pub fn resolution(mut self, around: usize, along: usize) -> Self {
            self.resolution = (around, along);
            self
        }
    };
}

/// A straight line with a body: a thin cylinder from `start` to `end`.
///
/// The width of a [`Line`](struct@super::Line) is in pixels, whatever the distance, and it has
/// one color. This one is lit, looks thinner the farther it is, and hides what is behind it.
///
/// For a tube with curves drawn on it there is [`Cylinder`](struct@super::Cylinder): what lies on
/// a line may go into it.
///
/// # Its thickness
///
/// While it is a straight line it is as thick as it was, however long it gets: in
/// [`put_start_and_end_on`](VItem::put_start_and_end_on),
/// [`put_start_on`](crate::anim::AnimBuilder::put_start_on) and
/// [`put_end_on`](crate::anim::AnimBuilder::put_end_on), in a
/// [`Transform`](struct@crate::anim::Transform) into another one or into an
/// [`Arrow3D`](struct@Arrow3D) with as many cells, and if it is
/// [attached](crate::item::ItemExt::attach) to some axes. What changes all the points of an
/// item, such as [`scale`](VItem::scale) or [`apply_matrix`](VItem::apply_matrix), changes its
/// thickness too. [`Create`](struct@crate::anim::Create) draws it from its start.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let line = sc.add(Line3D(ORIGIN, OUT).radius(0.05).color(TEAL));
/// sc.play(line.anim().put_end_on((0.0, 0.0, 4.0)));
/// assert!((sc.get(line).width() - 0.1).abs() < 1e-4);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Line3D {
    /// First point.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub start: Vec3,
    /// Last point.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub end: Vec3,
    radius: f32,
    resolution: (usize, usize),
    fill: Fill,
}

impl Line3D {
    /// Creates a white line from `start` to `end`.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        Self {
            start: start.into().0,
            end: end.into().0,
            radius: RADIUS,
            resolution: RESOLUTION,
            fill: Fill::new(WHITE, 1.0),
        }
    }
    rod_setters!();

    /// Builds the item. Its first point is `start` and its last one, `end`.
    ///
    /// # Panics
    ///
    /// If it has more vertices than a `u32` can count.
    pub fn build(self) -> VItem {
        let flat = (0.0, self.radius);
        let ends = [self.start, self.end];
        Rod::new(ends, self.radius, flat, self.resolution).build(self.fill)
    }
}

/// An arrow with a body: a [`Line3D`](struct@Line3D) with a cone at its end, whose apex is at
/// `end`.
///
/// It keeps the thickness of its line and the size of its tip as a `Line3D`
/// [does](struct@Line3D#its-thickness). One that is too short for its tip, which can be two
/// thirds of it at most, is drawn smaller, and has its size again if it gets longer.
/// [`Create`](struct@crate::anim::Create) makes it grow from its start, with its tip on.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes3D());
/// let arrow = Arrow3D(ORIGIN, (1.0, 2.0, 2.0)).color(YELLOW).attach(axes);
/// let arrow = sc.add(arrow);
/// sc.play(Create(arrow));
/// sc.play(arrow.anim().put_end_on(axes.at(-2.0, 1.0, 1.0)));
/// let end = *sc.get(arrow).points.last().unwrap();
/// assert!((end - Vec3::new(-2.0, 1.0, 1.0)).length() < 1e-4);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Arrow3D {
    /// Tail of the arrow.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub start: Vec3,
    /// Tip of the arrow.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub end: Vec3,
    /// Length of the tip along the arrow.
    pub tip_length: f32,
    /// Width of the tip.
    pub tip_width: f32,
    radius: f32,
    resolution: (usize, usize),
    fill: Fill,
}

impl Arrow3D {
    /// Creates a white arrow from `start` to `end`.
    pub fn new(start: impl Into<Point>, end: impl Into<Point>) -> Self {
        let (tip_length, tip_width) = TIP;
        Self {
            start: start.into().0,
            end: end.into().0,
            tip_length,
            tip_width,
            radius: RADIUS,
            resolution: RESOLUTION,
            fill: Fill::new(WHITE, 1.0),
        }
    }

    /// Sets the length and the width of the tip (default 0.3 by 0.2).
    pub fn tip_size(mut self, length: f32, width: f32) -> Self {
        (self.tip_length, self.tip_width) = (length, width);
        self
    }
    rod_setters!();

    /// Builds the item. Its first point is `start` and its last one, `end`.
    ///
    /// # Panics
    ///
    /// If it has more vertices than a `u32` can count.
    pub fn build(self) -> VItem {
        let tip = (self.tip_length, self.tip_width / 2.0);
        let ends = [self.start, self.end];
        Rod::new(ends, self.radius, tip, self.resolution).build(self.fill)
    }
}

/// A dot with a body: a small white ball centered at `point`.
///
/// A [`Dot`](struct@super::Dot) is a flat disc on the plane of the screen, which is seen as a
/// line from its side. This one is round from anywhere. For thousands of points there is
/// [`Dots`](struct@super::Dots).
///
/// To keep it at some coordinates, [pin](crate::item::ItemExt::pin) it: if it is attached, it is
/// stretched with the axes.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let dot = Dot3D((1.0, 2.0, 3.0)).radius(0.1).color(RED).build();
/// assert!((dot.center() - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
/// assert!((dot.length_over_dim(2) - 0.2).abs() < 1e-5);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Dot3D {
    /// Center of the dot.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub point: Vec3,
    radius: f32,
    resolution: (usize, usize),
    fill: Fill,
}

impl Dot3D {
    /// Creates a white dot of radius 0.08 at `point`.
    pub fn new(point: impl Into<Point>) -> Self {
        Self {
            point: point.into().0,
            radius: super::geometry::DOT_RADIUS,
            resolution: DOT_RESOLUTION,
            fill: Fill::new(WHITE, 1.0),
        }
    }

    /// Sets the radius, in units of the scene.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
    body_setters!();

    /// Sets how many cells there are around it and from pole to pole (default 32 by 16). A `0`
    /// counts as `1`.
    pub fn resolution(mut self, around: usize, along: usize) -> Self {
        self.resolution = (around, along);
        self
    }

    /// Builds the item.
    ///
    /// # Panics
    ///
    /// If it has more vertices than a `u32` can count.
    pub fn build(self) -> VItem {
        let (around, along) = self.resolution;
        let mut v = VItem {
            fill: self.fill,
            ..Sphere::new(self.radius).resolution(around, along).build()
        };
        for p in &mut v.points {
            *p += self.point;
        }
        v
    }
}

into_vitem!(saved: Line3D, Arrow3D, Dot3D);

#[cfg(feature = "files")]
object!(Line3D, Arrow3D, Dot3D);

crate::short::short! {
    Line3D (start: impl Into<Point>, end: impl Into<Point>) -> Line3D;
    Arrow3D (start: impl Into<Point>, end: impl Into<Point>) -> Arrow3D;
    Dot3D (point: impl Into<Point>) -> Dot3D;
}
