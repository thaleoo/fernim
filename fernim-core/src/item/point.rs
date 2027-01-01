//! [`Point`]: a point of the scene, as `(x, y)`, as `(x, y, z)`, as a [`Vec3`] or as a
//! [`Complex`].

use super::Visual;
use crate::math::complex::Complex;
use glam::Vec3;

/// A point of the scene. What takes an `impl Into<Point>` takes a [`Vec3`], `(x, y, z)`, or
/// `(x, y)` or a [`Complex`] for a point of the plane `z = 0`.
///
/// What moves by a vector, such as [`VItem::shift`](super::VItem::shift), only takes a
/// `Vec3`.
///
/// It is not in the prelude, because only what takes points of its own needs to name it.
///
/// ```
/// use fernim_core::item::Point;
/// use fernim_core::prelude::*;
///
/// let line = Line((-1.0, 0.0), UP * 2.0);
/// assert_eq!((line.start, line.end), (LEFT, UP * 2.0));
/// let triangle = Polygon([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]);
/// assert_eq!(triangle.vertices[2], UR);
///
/// /// A dot with a ring around it.
/// fn target(center: impl Into<Point>) -> VItem {
///     let center: Point = center.into();
///     vgroup![Dot(ORIGIN), Circle(0.3)].move_to(center)
/// }
/// assert!((target((1.0, 2.0)).center() - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-5);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point(pub Vec3);

impl From<Vec3> for Point {
    fn from(p: Vec3) -> Self {
        Self(p)
    }
}

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self(Vec3::new(x, y, 0.0))
    }
}

impl From<(f32, f32, f32)> for Point {
    fn from((x, y, z): (f32, f32, f32)) -> Self {
        Self(Vec3::new(x, y, z))
    }
}

/// The point `(re, im, 0)` of the scene, which is not that of a
/// [`ComplexPlane`](struct@crate::coords::ComplexPlane) with another scale or in another place.
impl From<Complex> for Point {
    fn from(z: Complex) -> Self {
        Self(z.into())
    }
}

/// The points of a list, as they are stored.
pub(super) fn points(list: impl IntoIterator<Item: Into<Point>>) -> Vec<Vec3> {
    list.into_iter().map(|p| p.into().0).collect()
}

/// What [`VItem::next_to`](super::VItem::next_to) and [`VItem::align_to`](super::VItem::align_to)
/// take: a point, as a [`Point`], a `Vec3`, `(x, y)`, `(x, y, z)` or a `Complex`, or a `&` of an item.
pub trait HasEdges {
    /// Its edge towards `direction`, and the part of it that was too small to be there: see
    /// [`VItem::pulled`](super::VItem::pulled).
    #[doc(hidden)]
    fn edge_and_pull(&self, direction: Vec3) -> (Vec3, f32);
}

impl<T: Visual> HasEdges for &T {
    fn edge_and_pull(&self, direction: Vec3) -> (Vec3, f32) {
        let v = self.root();
        (v.edge(direction), v.edge_pull(direction))
    }
}

macro_rules! points {
    ($($t:ty),+) => {$(
        impl HasEdges for $t {
            fn edge_and_pull(&self, _: Vec3) -> (Vec3, f32) {
                (Point::from(*self).0, 0.0)
            }
        }
    )+};
}
points!(Point, Vec3, (f32, f32), (f32, f32, f32), Complex);
