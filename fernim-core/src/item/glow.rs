//! [`GlowDot`](struct@GlowDot): a point of light.

use super::geometry::{DOT_RADIUS, DotPlace};
use super::surface::into_vitem;
#[cfg(feature = "files")]
use super::surface::object;
use super::{Fill, IntoPaint, Kind, Point, Stroke, VItem};
use crate::math::consts::{TRANSPARENT, WHITE};
use crate::scene::Linked;
use glam::Vec3;

/// How far the light goes, unless it is told otherwise.
const RADIUS: f32 = 4.0 * DOT_RADIUS;
/// How much of it is in the middle, unless it is told otherwise.
const GLOW_FACTOR: f32 = 2.0;

/// A dot that shines: all of its color in the middle, and less and less around it until there is
/// none at its [`radius`](Self::radius).
///
/// It is a single point with its light, and as light to draw as that sounds: hundreds of them can
/// move at once. A [`Shader::glow`](super::Shader::glow) is for anything else that has to shine.
///
/// It is round and faces the camera wherever this one goes, in space too, where it is smaller the
/// farther it is. Otherwise it is an item like any other: it moves, is traced, goes in groups, and
/// is larger if it is scaled. It is still round if it is stretched.
///
/// An opaque surface hides it, but not if the surface is less than one radius in front of it, so
/// that it is seen on one too.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let light = GlowDot(ORIGIN).color(YELLOW).radius(0.5).on(&mut sc);
/// sc.add(light.trace().stroke(YELLOW, 3.0).last(1.0));
/// sc.play(light.anim().shift(RIGHT * 2.0));
/// assert!((sc.get(light).center() - RIGHT * 2.0).length() < 1e-5);
/// assert!((sc.get(light).width() - 1.0).abs() < 1e-5);
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct GlowDot {
    /// Center of the dot.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub point: Vec3,
    radius: f32,
    glow_factor: f32,
    fill: Fill,
}

impl GlowDot {
    /// Creates a white one of radius `0.32` at `point`. It looks as large as a
    /// [`Dot`](struct@super::Dot) of a bit more than a third of that.
    pub fn new(point: impl Into<Point>) -> Self {
        Self {
            point: point.into().0,
            radius: RADIUS,
            glow_factor: GLOW_FACTOR,
            fill: Fill::new(WHITE, 1.0),
        }
    }

    /// Sets how far its light goes, in units of the scene.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets how much of its light is in the middle (default `2`). With more, it is a brighter
    /// point with a fainter light around it. With less, a wider light, and with `0` an even disc.
    /// Less than `0` counts as `0`.
    pub fn glow_factor(mut self, factor: f32) -> Self {
        self.glow_factor = factor;
        self
    }

    /// Sets the paint (white by default), and leaves the opacity. All of the light has the same
    /// color: that of its center in a gradient.
    #[track_caller]
    pub fn color(mut self, paint: impl IntoPaint) -> Self {
        self.fill.paint = paint.into_paint();
        self
    }

    /// Sets the paint and the opacity of the middle (white and opaque by default).
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        self.fill = Fill::new(paint, opacity);
        self
    }

    /// Sets the opacity of the middle, and leaves the paint.
    pub fn fill_opacity(mut self, opacity: f32) -> Self {
        self.fill.opacity = opacity;
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| axis * self.radius);
        VItem {
            kind: Kind::Glow {
                factor: self.glow_factor,
            },
            points: [Vec3::ZERO, x, -x, y, -y, z, -z]
                .map(|p| self.point + p)
                .to_vec(),
            stroke: Stroke::new(TRANSPARENT, 0.0),
            fill: self.fill,
            ..VItem::empty()
        }
    }
}

into_vitem!(saved: GlowDot);

#[cfg(feature = "files")]
object!(GlowDot);

/// A dot that shines, at a point of the scene: short for [`GlowDot::new`].
///
/// At some coordinates, it is [pinned](crate::item::ItemExt::pin) to them, so it goes where they
/// go.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let light = sc.add(GlowDot(axes.at(1.0, 2.0)).color(YELLOW).radius(0.4));
/// sc.play(axes.anim().shift(RIGHT));
/// let place = sc.get(axes).c2p(1.0, 2.0);
/// assert!((sc.get(light).center() - place).length() < 1e-4);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn GlowDot<P: DotPlace>(place: P) -> P::GlowDot {
    place.glow_dot()
}

impl Linked<GlowDot> {
    /// Sets how far its light goes, in units of the scene.
    pub fn radius(self, radius: f32) -> Self {
        self.map(|dot| dot.radius(radius))
    }

    /// Sets how much of its light is in the middle: see
    /// [`GlowDot::glow_factor`](struct@GlowDot).
    pub fn glow_factor(self, factor: f32) -> Self {
        self.map(|dot| dot.glow_factor(factor))
    }

    /// Sets the paint.
    #[track_caller]
    pub fn color(self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        self.map(|dot| dot.color(paint))
    }

    /// Sets the opacity of the middle.
    pub fn fill_opacity(self, opacity: f32) -> Self {
        self.map(|dot| dot.fill_opacity(opacity))
    }
}
