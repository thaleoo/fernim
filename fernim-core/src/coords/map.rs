//! [`CoordMap`]: from coordinates to the scene and back, and [`CoordChange`].

use super::scale::Scale;
use crate::item::{Placed, VItem, for_family_mut};
use glam::{DMat3, DVec3, Vec3};
use std::f64::consts::TAU;

/// Where the coordinates of a [`CoordSystem`](super::CoordSystem) are in the
/// scene at one moment.
///
/// Always gives finite points for finite coordinates, except for 0 and the negative numbers of a
/// logarithmic axis, which are nowhere: their points are NaN. While the system is
/// squashed into a line or a point, for example at the start of
/// [`GrowFromCenter`](struct@crate::anim::GrowFromCenter), there is no way back and
/// [`p2c`](CoordMap::p2c) returns `None`.
///
/// The third axis is the one of [`Axes3D`](struct@super::Axes3D). In a flat system it is the
/// normal of the plane of the other two, scaled by the mean of their scales.
///
/// The first two coordinates of a [`PolarPlane`](struct@super::PolarPlane) are `r` and the angle.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let line = NumberLine().range(0.0..=10.0, 1.0).length(5.0);
/// let map = line.coord_map();
/// let p = map.c2p(RIGHT * 10.0);
/// assert!((p - RIGHT * 2.5).length() < 1e-4);
/// assert!((map.p2c(p).unwrap() - RIGHT * 10.0).length() < 1e-4);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct CoordMap {
    x: (f64, f64),
    y: (f64, f64),
    /// `None` in a flat system.
    z: Option<(f64, f64)>,
    /// Scene position of the first of each of them, or of `z = 0` in a flat system.
    corner: DVec3,
    /// Scene displacement of one unit of each coordinate, or of one place.
    axes: DMat3,
    inverse: Option<DMat3>,
    /// Whether the marks were finite, so that the map means something.
    known: bool,
    /// The point from which the system faces the camera, if its placement is that.
    pivot: Option<Vec3>,
    /// Of each axis. The ranges and what `axes` and `inverse` take are in places, which are the
    /// coordinates if they are linear.
    scales: [Scale; 3],
    /// Whether the coordinates are `(r, angle)`. Then the places are `x` and `y`.
    polar: bool,
}

impl CoordMap {
    /// The map that puts `(x.0, y.0)`, `(x.1, y.0)` and `(x.0, y.1)` at the
    /// three `marks`. Neither range may be empty.
    pub(crate) fn new(marks: [Vec3; 3], x: (f64, f64), y: (f64, f64)) -> Self {
        let [corner, along_x, along_y] = marks.map(|m| m.as_dvec3());
        let (dx, dy) = (along_x - corner, along_y - corner);
        if !(corner.is_finite() && dx.is_finite() && dy.is_finite()) {
            let mut finite = marks.iter().filter(|m| m.is_finite());
            return Self {
                x,
                y,
                z: None,
                corner: finite.next().map_or(DVec3::ZERO, |m| m.as_dvec3()),
                axes: DMat3::ZERO,
                inverse: None,
                known: false,
                pivot: None,
                scales: [Scale::Linear; 3],
                polar: false,
            };
        }
        let (ux, uy) = (dx / (x.1 - x.0), dy / (y.1 - y.0));
        let normal = dx.normalize_or_zero().cross(dy.normalize_or_zero());
        let uz = normal.normalize_or_zero() * ((ux.length() + uy.length()) / 2.0);
        let axes = DMat3::from_cols(ux, uy, uz);
        let noise = noise(&marks);
        let flat = dx.length() <= noise || dy.length() <= noise || normal.length() < 1e-6;
        Self {
            x,
            y,
            z: None,
            corner,
            axes,
            inverse: (!flat).then(|| axes.inverse()),
            known: true,
            pivot: None,
            scales: [Scale::Linear; 3],
            polar: false,
        }
    }

    /// With these scales. The ranges it was made with are then in places.
    pub(crate) fn scaled(self, scales: [Scale; 3]) -> Self {
        Self { scales, ..self }
    }

    /// Whether all its axes are linear.
    pub(crate) fn is_linear(&self) -> bool {
        self.scales == [Scale::Linear; 3] && !self.polar
    }

    /// The same one, whose coordinates are `(r, angle)`.
    pub(crate) fn polar(self) -> Self {
        Self {
            polar: true,
            ..self
        }
    }

    /// Whether the coordinates are `(r, angle)`.
    pub(crate) fn is_polar(&self) -> bool {
        self.polar
    }

    /// The same one, whose coordinates are its places: `x` and `y` if it is polar.
    pub(crate) fn of_places(&self) -> Self {
        Self {
            polar: false,
            ..self.clone()
        }
    }

    /// Of each axis.
    pub(crate) fn scales(&self) -> [Scale; 3] {
        self.scales
    }

    /// The part of `(lo, hi)` of an axis that has a place, if there is any. What a logarithmic one
    /// has no place for begins with its range.
    pub(crate) fn within(&self, axis: usize, (lo, hi): (f32, f32)) -> Option<(f32, f32)> {
        let lo = if self.is_out(axis, lo) {
            [self.x_range(), self.y_range(), self.z_range()][axis].0
        } else {
            lo
        };
        (lo < hi).then_some((lo, hi)) // narrower than f32 can tell
    }

    /// Whether an axis is logarithmic and has no place for `x`.
    pub(crate) fn is_out(&self, axis: usize, x: f32) -> bool {
        self.scales[axis].is_log() && x <= 0.0
    }

    /// [`c2p`](Self::c2p) for something that is going to stay there.
    ///
    /// # Panics
    ///
    /// If a logarithmic axis has no place for `c`.
    #[track_caller]
    pub(crate) fn point_of(&self, c: Vec3) -> Vec3 {
        assert!(
            !(0..3).any(|i| self.is_out(i, c[i])),
            "fernim: a logarithmic axis has no place for 0 nor for negative numbers, and there is \
             something at ({}, {}, {})",
            c.x,
            c.y,
            c.z
        );
        self.c2p(c)
    }

    fn by_axis(&self, c: DVec3, f: impl Fn(Scale, f64) -> f64) -> DVec3 {
        let [x, y, z] = self.scales;
        DVec3::new(f(x, c.x), f(y, c.y), f(z, c.z))
    }

    /// The places of some coordinates along each axis. NaN where they have none.
    pub(crate) fn to_places(&self, c: DVec3) -> DVec3 {
        if self.polar {
            let (sin, cos) = c.y.sin_cos();
            return DVec3::new(c.x * cos, c.x * sin, c.z);
        }
        self.by_axis(c, Scale::place)
    }

    /// The coordinates at some places.
    pub(crate) fn numbers_at(&self, places: DVec3) -> DVec3 {
        if self.polar {
            let DVec3 { x, y, z } = places;
            let angle = y.atan2(x);
            let angle = if angle < 0.0 { angle + TAU } else { angle };
            return DVec3::new(x.hypot(y), angle, z);
        }
        self.by_axis(places, Scale::number)
    }

    /// The point at some places.
    pub(crate) fn at_places(&self, places: DVec3) -> DVec3 {
        self.corner + self.axes * (places - self.first())
    }

    fn places_of(&self, p: DVec3) -> Option<DVec3> {
        Some(self.inverse? * (p - self.corner) + self.first())
    }

    /// How a point at the coordinates `c` moves if they change at the rate `v`.
    pub(crate) fn velocity(&self, c: DVec3, v: DVec3) -> DVec3 {
        let v = if self.is_linear() {
            v
        } else if self.polar {
            let (sin, cos) = c.y.sin_cos();
            let (out, along) = (v.x, c.x * v.y);
            DVec3::new(out * cos - along * sin, out * sin + along * cos, v.z)
        } else {
            v * self.by_axis(c, Scale::slope)
        };
        self.at_places(v) - self.at_places(DVec3::ZERO)
    }

    /// The range of each axis, in places.
    pub(crate) fn place_ranges(&self) -> [(f64, f64); 3] {
        [self.x, self.y, self.z.unwrap_or((0.0, 0.0))]
    }

    /// The map that puts the first of the three ranges at the first of the `marks`, and the last
    /// `x`, `y` and `z`, with the first of the other two, at the rest. No range may be empty.
    pub(crate) fn in_space(marks: [Vec3; 4], x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Self {
        let [corner, along_x, along_y, along_z] = marks;
        let flat = Self::new([corner, along_x, along_y], x, y);
        let dz = along_z.as_dvec3() - corner.as_dvec3();
        if !flat.known || !dz.is_finite() {
            // what a flat one does when it does not know where it is
            let lost = Self::new([corner, Vec3::NAN, along_y], x, y);
            return Self { z: Some(z), ..lost };
        }
        let [dx, dy] = [along_x, along_y].map(|p| p.as_dvec3() - corner.as_dvec3());
        let axes = DMat3::from_cols(flat.axes.x_axis, flat.axes.y_axis, dz / (z.1 - z.0));
        let noise = noise(&marks);
        let sides = [dx, dy, dz];
        let [i, j, k] = sides.map(DVec3::normalize_or_zero);
        let squashed = sides.iter().any(|d| d.length() <= noise) || i.cross(j).dot(k).abs() < 1e-6;
        Self {
            z: Some(z),
            axes,
            inverse: (!squashed).then(|| axes.inverse()),
            ..flat
        }
    }

    /// The map of the ranges from 0 to 1 at some `marks`, three of a flat system or four of one in
    /// space.
    pub(crate) fn of_marks<const N: usize>(marks: [Vec3; N]) -> Self {
        let unit = (0.0, 1.0);
        match marks[..] {
            [corner, x, y, z] => Self::in_space([corner, x, y, z], unit, unit, unit),
            [corner, x, y] => Self::new([corner, x, y], unit, unit),
            _ => unreachable!("a system has three or four marks"),
        }
    }

    /// The first of each range.
    fn first(&self) -> DVec3 {
        DVec3::new(self.x.0, self.y.0, self.z.map_or(0.0, |z| z.0))
    }

    /// The same map, of a system that is placed as `root`.
    pub(crate) fn placed_as(self, root: &VItem) -> Self {
        let pivot = match Placed::of(root, Placed::World) {
            Placed::Facing(pivot) => Some(pivot),
            _ => None,
        };
        Self { pivot, ..self }
    }

    /// The point of the scene at the coordinates `c`.
    pub fn c2p(&self, c: Vec3) -> Vec3 {
        let p = self.c2p64(c.as_dvec3());
        if p.is_nan() && !self.is_linear() {
            return Vec3::NAN;
        }
        to_f32(p)
    }

    /// [`c2p`](Self::c2p) without rounding. Chaining maps through `f32`
    /// coordinates would lose narrow ranges far from zero.
    pub(crate) fn c2p64(&self, c: DVec3) -> DVec3 {
        self.at_places(self.to_places(c))
    }

    /// The coordinates of the point `p` of the scene, or `None` if the system
    /// is squashed.
    pub fn p2c(&self, p: Vec3) -> Option<Vec3> {
        self.p2c64(p.as_dvec3()).map(to_f32)
    }

    /// [`p2c`](Self::p2c) without rounding.
    pub(crate) fn p2c64(&self, p: DVec3) -> Option<DVec3> {
        self.places_of(p).map(|places| self.numbers_at(places))
    }

    /// Whether something at `reference` has to move to follow this map: they
    /// differ and there is a way from one to the other. This one may be
    /// squashed.
    pub(crate) fn moved_from(&self, reference: &CoordMap) -> bool {
        self != reference && self.known && !reference.is_squashed()
    }

    /// Whether it is of a plane, without a third range.
    pub(crate) fn is_flat(&self) -> bool {
        self.z.is_none()
    }

    /// Whether there is no way back from the scene to the coordinates.
    pub(crate) fn is_squashed(&self) -> bool {
        self.inverse.is_none()
    }

    /// The coordinates where axes with these ranges cross: 0 or, if a range
    /// does not contain it, the end nearest to it.
    pub(crate) fn crossing(&self) -> DVec3 {
        let nearest = |scale: Scale, (lo, hi): (f64, f64)| match scale {
            Scale::Linear => 0f64.max(lo).min(hi),
            Scale::Log(_) => scale.number(lo),
        };
        DVec3::new(
            nearest(self.scales[0], self.x),
            nearest(self.scales[1], self.y),
            self.z.map_or(0.0, |z| nearest(self.scales[2], z)),
        )
    }

    /// Two opposite corners of the box that the ranges fill, in the scene.
    pub(crate) fn corners(&self) -> [Vec3; 2] {
        let last = DVec3::new(self.x.1, self.y.1, self.z.map_or(0.0, |z| z.1));
        [self.first(), last].map(|places| to_f32(self.at_places(places)))
    }

    /// The longest side of the box that the ranges fill, in the scene.
    pub(crate) fn extent(&self) -> f32 {
        let width = self.axes.x_axis.length() * (self.x.1 - self.x.0);
        let height = self.axes.y_axis.length() * (self.y.1 - self.y.0);
        let depth = self.z.map_or(0.0, |z| z.1 - z.0) * self.axes.z_axis.length();
        width.max(height).max(depth) as f32
    }

    /// First and last x coordinate shown. In a [`PolarPlane`](struct@super::PolarPlane), those
    /// of `r`.
    pub fn x_range(&self) -> (f32, f32) {
        if self.polar {
            return (0.0, self.x.1 as f32);
        }
        self.numbers(0, self.x)
    }

    /// First and last y coordinate shown. A [`NumberLine`](struct@super::NumberLine)
    /// shows no y; its map gives `(0.0, 1.0)`, one unit across the line. In a
    /// [`PolarPlane`](struct@super::PolarPlane), those of the angle: a whole turn.
    pub fn y_range(&self) -> (f32, f32) {
        if self.polar {
            return (0.0, TAU as f32);
        }
        self.numbers(1, self.y)
    }

    /// First and last z coordinate shown. A flat system shows no z; its map gives `(0.0, 1.0)`,
    /// one unit out of its plane.
    pub fn z_range(&self) -> (f32, f32) {
        self.z.map_or((0.0, 1.0), |z| self.numbers(2, z))
    }

    /// The numbers at two places of an axis.
    fn numbers(&self, axis: usize, (lo, hi): (f64, f64)) -> (f32, f32) {
        let number = |place| self.scales[axis].number(place) as f32;
        (number(lo), number(hi))
    }
}

/// A coordinate system that has moved: takes each point to where its
/// coordinates are now.
///
/// [`Visual::follow`](crate::item::Visual::follow) gets one.
#[derive(Clone, Debug, PartialEq)]
pub struct CoordChange {
    from: CoordMap,
    to: CoordMap,
}

impl CoordChange {
    pub(crate) fn new(from: CoordMap, to: CoordMap) -> Self {
        Self { from, to }
    }

    /// Where the coordinates were.
    pub fn from(&self) -> &CoordMap {
        &self.from
    }

    /// Where they are now. It may be squashed: its [`p2c`](CoordMap::p2c) can
    /// give `None`, and its [`c2p`](CoordMap::c2p) the same point for all.
    pub fn to(&self) -> &CoordMap {
        &self.to
    }

    /// Where the coordinates that were at `p` are now, which is a finite point
    /// if `p` is one. If the system is squashed now, the point is squashed with
    /// it.
    pub fn apply(&self, p: Vec3) -> Vec3 {
        if !self.to.known {
            return p;
        }
        let there = self.from.places_of(p.as_dvec3()).map(|places| {
            // with the numbers in between, what is far away could be lost
            let places = if self.changes_scales() {
                self.to.to_places(self.from.numbers_at(places))
            } else {
                places
            };
            self.to.at_places(places)
        });
        // checked before rounding, which makes numbers out of NaN
        there.filter(|q| q.is_finite()).map_or(p, to_f32)
    }

    /// Where a displacement goes: the difference between where two points `v`
    /// apart are now.
    ///
    /// If an axis has another scale now, that depends on where they are, and it stays as it is.
    pub(crate) fn apply_vector(&self, v: Vec3) -> Vec3 {
        if self.changes_scales() {
            return v;
        }
        let there = self
            .from
            .inverse
            .map(|back| self.to.axes * (back * v.as_dvec3()));
        there.filter(|q| q.is_finite()).map_or(v, to_f32)
    }

    /// Moves `item`, whose root is `root`, with `follow`. If the system faces the
    /// camera, the points from which something in the item does so do not go with the
    /// coordinates, which can move while the box of the system stays where it is. They go
    /// with the point from which the system does, and how far they are from it changes
    /// only as the system is stretched or turned.
    pub(crate) fn carry<T>(
        &self,
        item: &mut T,
        root: impl Fn(&mut T) -> &mut VItem,
        follow: impl FnOnce(&mut T),
    ) {
        let (Some(from), Some(to)) = (self.from.pivot, self.to.pivot) else {
            return follow(item);
        };
        let pivots: Vec<Option<Vec3>> = root(item).family().iter().map(|v| v.pivot).collect();
        follow(item);
        if pivots.iter().all(Option::is_none) {
            return;
        }
        let mut pivots = pivots.into_iter();
        for_family_mut(root(item), &mut |v| {
            if let Some(was) = pivots.next().flatten() {
                let now = to + self.apply_vector(was - from);
                v.pivot = v.pivot.map(|p| if now.is_finite() { now } else { p });
            }
        });
    }

    /// Whether an axis is linear now and was not, or the other way round, or has another base.
    pub(crate) fn changes_scales(&self) -> bool {
        self.from.scales != self.to.scales || self.from.polar != self.to.polar
    }

    /// Whether the x range is another one.
    pub(crate) fn changes_x_range(&self) -> bool {
        self.from.x != self.to.x
    }

    /// Whether the y range is another one.
    pub(crate) fn changes_y_range(&self) -> bool {
        self.from.y != self.to.y
    }
}

/// Marks closer than this are the same point up to `f32` rounding.
fn noise(marks: &[Vec3]) -> f64 {
    let sizes = marks.iter().map(|m| m.abs().max_element());
    4.0 * f64::from(f32::EPSILON) * f64::from(sizes.fold(0.0, f32::max))
}

/// How far along the segment from `start` to `end` the projection of `p` is:
/// 0 at `start`, 1 at `end`. `None` if the segment is a point or not finite.
pub(crate) fn project(p: Vec3, start: Vec3, end: Vec3) -> Option<f64> {
    let d = end.as_dvec3() - start.as_dvec3();
    let along = d.is_finite() && d.length() > noise(&[start, end]);
    along.then(|| (p.as_dvec3() - start.as_dvec3()).dot(d) / d.length_squared())
}

/// Rounds to `f32` without overflowing to infinity.
pub(crate) fn to_f32(v: DVec3) -> Vec3 {
    let max = DVec3::splat(f32::MAX.into());
    v.clamp(-max, max).as_vec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: (f64, f64) = (-3.0, 3.0);
    const Y: (f64, f64) = (2.0, 6.0);

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn skewed_plane_in_space() {
        let corner = Vec3::new(1.0, 2.0, 3.0);
        let (u, v) = (Vec3::new(6.0, 0.0, 6.0), Vec3::new(1.0, 4.0, 0.0));
        let m = CoordMap::new([corner, corner + u, corner + v], X, Y);
        assert!(close(m.c2p(Vec3::new(3.0, 2.0, 0.0)), corner + u));
        assert!(close(m.c2p(Vec3::new(-3.0, 6.0, 0.0)), corner + v));
        let c = Vec3::new(0.7, -1.3, 0.4);
        assert!(close(m.p2c(m.c2p(c)).unwrap(), c));
        assert_eq!((m.x_range(), m.y_range()), ((-3.0, 3.0), (2.0, 6.0)));
    }

    #[test]
    fn polar_coordinates_in_a_skewed_plane() {
        let corner = Vec3::new(1.0, 2.0, 3.0);
        let sides = [Vec3::new(6.0, 0.0, 6.0), Vec3::new(1.0, 4.0, 0.0)];
        let around = (-2.0, 2.0);
        let flat = CoordMap::new(
            [corner, corner + sides[0], corner + sides[1]],
            around,
            around,
        );
        let m = flat.clone().polar();
        // at the center any angle is right
        assert!(close(m.c2p(Vec3::Y * 2.0), flat.c2p(Vec3::ZERO)));
        assert!(m.p2c(flat.c2p(Vec3::ZERO)).unwrap().x < 1e-5);
        for (r, angle) in [(1.5, 0.4), (2.0, 3.0), (0.3, 6.0)] {
            let c = Vec3::new(r, angle, 0.2);
            let there = flat.c2p(Vec3::new(r * angle.cos(), r * angle.sin(), 0.2));
            assert!(close(m.c2p(c), there));
            assert!(close(m.p2c(there).unwrap(), c), "{c}");
        }
        // the other way from the center
        let back = m.p2c(m.c2p(Vec3::new(-1.0, 0.5, 0.0))).unwrap();
        assert!(close(back, Vec3::new(1.0, 0.5 + TAU as f32 / 2.0, 0.0)));
        assert_eq!((m.x_range(), m.y_range()), ((0.0, 2.0), (0.0, TAU as f32)));

        let (c, v, dt) = (DVec3::new(1.2, 0.7, 0.0), DVec3::new(-0.4, 2.0, 0.0), 1e-6);
        let step = (m.c2p64(c + v * dt) - m.c2p64(c - v * dt)) / (2.0 * dt);
        assert!((m.velocity(c, v) - step).length() < 1e-6);
    }

    #[test]
    fn a_skewed_box_in_space() {
        let corner = Vec3::new(1.0, 2.0, 3.0);
        let sides = [
            Vec3::new(6.0, 0.0, 6.0),
            Vec3::new(1.0, 4.0, 0.0),
            Vec3::new(0.0, 1.0, 5.0),
        ];
        let [u, v, w] = sides;
        let marks = [corner, corner + u, corner + v, corner + w];
        let m = CoordMap::in_space(marks, X, Y, (10.0, 20.0));
        assert!(close(m.c2p(Vec3::new(3.0, 2.0, 10.0)), corner + u));
        assert!(close(m.c2p(Vec3::new(-3.0, 6.0, 10.0)), corner + v));
        assert!(close(m.c2p(Vec3::new(-3.0, 2.0, 20.0)), corner + w));
        let c = Vec3::new(0.7, -1.3, 14.0);
        assert!(close(m.p2c(m.c2p(c)).unwrap(), c));
        assert_eq!(m.z_range(), (10.0, 20.0));
        let [first, last] = m.corners();
        assert!(close(first, corner) && close(last, corner + u + v + w));
        assert_eq!(m.crossing(), DVec3::new(0.0, 2.0, 10.0));
    }

    #[test]
    fn a_box_without_depth_has_no_inverse() {
        let marks = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
        for flat in [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Z * 1e-9] {
            let mut marks = marks;
            marks[3] = flat;
            let m = CoordMap::of_marks(marks);
            assert_eq!(m.p2c(Vec3::ONE), None, "{flat}");
            assert!(m.c2p(Vec3::ONE).is_finite());
        }
        let mut lost = marks;
        lost[3] = Vec3::NAN;
        assert_eq!(CoordMap::of_marks(lost).c2p(Vec3::ONE), Vec3::ZERO);
        assert!(CoordMap::of_marks(marks).p2c(Vec3::ONE).is_some());
    }

    #[test]
    fn squashed_marks_have_no_inverse() {
        let p = Vec3::new(5.1, -3.3, 0.0);
        let nudged = p + Vec3::X * 1e-6;
        for marks in [
            [p; 3],
            [p, nudged, p],
            [p, p + Vec3::X, p],
            [p, p + Vec3::X, p + Vec3::X * 2.0],
        ] {
            let m = CoordMap::new(marks, X, Y);
            assert_eq!(m.p2c(p), None, "{marks:?}");
            assert!(m.c2p(Vec3::ONE).is_finite());
        }
        assert_eq!(CoordMap::new([p; 3], X, Y).c2p(Vec3::ONE), p);
    }

    #[test]
    fn marks_that_are_not_finite() {
        let p = Vec3::ONE;
        let m = CoordMap::new([p, Vec3::NAN, p + Vec3::Y], X, Y);
        assert_eq!((m.c2p(Vec3::X), m.p2c(p)), (p, None));
        let m = CoordMap::new([Vec3::INFINITY; 3], X, Y);
        assert_eq!((m.c2p(Vec3::X), m.p2c(p)), (Vec3::ZERO, None));
    }

    #[test]
    fn a_change_moves_points_with_their_coordinates() {
        let marks = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let from = CoordMap::new(marks, (0.0, 1.0), (0.0, 1.0));
        let to = CoordMap::new(marks.map(|p| p * 2.0 + Vec3::X), (0.0, 1.0), (0.0, 1.0));
        let flat = CoordMap::new([Vec3::ONE; 3], X, Y);
        let p = Vec3::new(0.5, 3.0, 0.0);
        let change = CoordChange::new(from.clone(), to);
        assert!(close(change.apply(p), Vec3::new(2.0, 6.0, 0.0)));
        let onto = CoordChange::new(from.clone(), flat.clone());
        assert_eq!(onto.apply(p), Vec3::ONE);
        // without a way back, or without a place to go
        assert_eq!(CoordChange::new(flat, from.clone()).apply(p), p);
        let nowhere = CoordMap::new([Vec3::NAN; 3], X, Y);
        assert_eq!(CoordChange::new(from, nowhere).apply(p), p);
        assert!(change.apply(Vec3::NAN).is_nan());
    }

    #[test]
    fn narrow_ranges_survive_the_round_trip() {
        // a tenth of a pixel, with 1080 for the 8 units of the frame
        let max = 0.1 * 8.0 / 1080.0;
        for x in [(0.5, 0.5001), (1e6, 1e6 + 10.0)] {
            let left = Vec3::new(-6.0, -3.0, 0.0);
            let m = CoordMap::new([left, left + Vec3::X * 12.0, left + Vec3::Y * 6.0], x, x);
            for i in 0..=100 {
                let p = left + Vec3::new(0.12, 0.06, 0.0) * i as f32;
                let back = m.c2p64(m.p2c64(p.as_dvec3()).unwrap());
                assert!(back.distance(p.as_dvec3()) < max);
            }
        }
    }

    #[test]
    fn small_and_large_systems_can_be_inverted() {
        for k in [1e-3, 1e4] {
            let marks = [Vec3::ZERO, Vec3::X * k, Vec3::Y * k];
            let m = CoordMap::new(marks, (0.0, 1e-6), (0.0, 1e6));
            let c = m.p2c(marks[1] + marks[2]).unwrap();
            assert!((c.x - 1e-6).abs() < 1e-11 && (c.y - 1e6).abs() < 1.0);
        }
    }

    fn log(from: f64, to: f64) -> CoordMap {
        let marks = [Vec3::ZERO, Vec3::X * 6.0, Vec3::Y * 4.0];
        CoordMap::new(marks, (from, to), Y).scaled([Scale::Log(10.0), Scale::Linear, Scale::Linear])
    }

    #[test]
    fn a_logarithmic_axis() {
        let m = log(-1.0, 2.0);
        assert_eq!(m.x_range(), (0.1, 100.0));
        assert!(close(
            m.c2p(Vec3::new(1.0, 4.0, 0.0)),
            Vec3::new(2.0, 2.0, 0.0)
        ));
        assert!(close(
            m.p2c(Vec3::new(4.0, 0.0, 0.0)).unwrap(),
            Vec3::new(10.0, 2.0, 0.0)
        ));
        assert_eq!(
            (m.crossing().x, m.corners()[1]),
            (0.1, Vec3::new(6.0, 4.0, 0.0))
        );
        for x in [0.0, -1.0] {
            assert!(m.c2p(Vec3::X * x).is_nan(), "{x}");
        }
        // ten times as much is a place further, wherever it is
        let c = DVec3::new(10.0, 3.0, 0.0);
        let v = m.velocity(c, DVec3::new(10.0 * std::f64::consts::LN_10, 2.0, 0.0));
        assert!(v.distance(DVec3::new(2.0, 2.0, 0.0)) < 1e-9);
    }

    #[test]
    fn what_is_far_from_a_logarithmic_axis_goes_with_it() {
        let change = CoordChange::new(log(0.0, 1e-3), log(0.0, 3.0));
        // where its number would be larger than any
        let p = Vec3::new(6000.0, 1.0, 0.0);
        assert!(close(change.apply(p), Vec3::new(2.0, 1.0, 0.0)));
        // another scale takes the numbers with it
        let linear = CoordMap::new([Vec3::ZERO, Vec3::X * 9.0, Vec3::Y * 4.0], (1.0, 10.0), Y);
        let change = CoordChange::new(log(0.0, 1.0), linear);
        let p = Vec3::new(6.0 * 4f32.log10(), 1.0, 0.0);
        assert!(close(change.apply(p), Vec3::new(3.0, 1.0, 0.0)));
        assert_eq!(change.apply_vector(Vec3::X), Vec3::X);
    }
}
