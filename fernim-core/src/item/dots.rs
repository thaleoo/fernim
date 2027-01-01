//! [`Dots`](struct@Dots): many points, each drawn as a disc.

use super::surface::into_vitem;
#[cfg(feature = "files")]
use super::surface::object;
use super::{Fill, IntoPaint, Kind, Point, Stroke, VItem, point};
use crate::math::consts::{TRANSPARENT, WHITE};
use glam::Vec3;

/// The radius of the dots, unless it is told otherwise.
const RADIUS: f32 = 4.0;

/// Points in the scene, each drawn as a disc that faces the camera. Thousands of them are
/// one item, much lighter than as many [`Dot`](struct@super::Dot)s.
///
/// Its radius is in pixels, as the width of a stroke, so it is the same whatever the zoom
/// and the distance. In an opaque surface each dot is seen whole where the surface faces
/// the camera: it is drawn two of its radii in front of its place, so one that is that near
/// behind a surface is seen too.
///
/// [`Create`](struct@crate::anim::Create) shows them in order. A
/// [`Transform`](struct@crate::anim::Transform) moves each to the one with its index if there are
/// as many on both sides, and otherwise fades some out and the others in. They have no
/// stroke and no backdrop. Those at a place that is not finite are not drawn.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let helix = (0..200).map(|i| {
///     let a = i as f32 * 0.1;
///     Vec3::new(a.cos(), a.sin(), a * 0.1)
/// });
/// let colors = Paint::gradient(ORIGIN, OUT * 2.0, [BLUE, YELLOW]);
/// let dots = Dots(helix).radius(5.0).fill(colors, 1.0).build();
/// assert_eq!(dots.points.len(), 200);
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Dots {
    #[cfg_attr(feature = "files", serde(with = "crate::file::points"))]
    points: Vec<Vec3>,
    radius: f32,
    fill: Fill,
}

impl Dots {
    /// Creates a dot at each of `points`, white and with a radius of 4 pixels.
    pub fn new(points: impl IntoIterator<Item: Into<Point>>) -> Self {
        Self {
            points: point::points(points),
            radius: RADIUS,
            fill: Fill::new(WHITE, 1.0),
        }
    }

    /// Sets the radius in pixels of a frame 1080 pixels high. Unless it is finite and
    /// greater than `0` nothing is drawn.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the paint and its opacity.
    ///
    /// Each dot has one color: that of its center in a gradient, and that with its index
    /// in a [`Paint::PerPoint`](super::Paint::PerPoint), where those that are left have the last one.
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.fill = Fill::new(paint, opacity);
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        VItem {
            kind: Kind::Dots {
                radius: self.radius,
            },
            points: self.points,
            stroke: Stroke::new(TRANSPARENT, 0.0),
            fill: self.fill,
            ..VItem::empty()
        }
    }
}

into_vitem!(Dots);

// Its item does not remember it: they may be very many, and the item has all of it.
#[cfg(feature = "files")]
object!(Dots);

crate::short::short! {
    Dots (points: impl IntoIterator<Item: Into<Point>>) -> Dots;
}
