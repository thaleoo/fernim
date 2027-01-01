//! Lights: [`PointLight`](struct@PointLight), [`SpotLight`](struct@SpotLight),
//! [`DirectionalLight`](struct@DirectionalLight) and [`AmbientLight`](struct@AmbientLight).

use super::dots::Dots;
use super::surface::into_vitem;
#[cfg(feature = "files")]
use super::surface::object;
use super::{Fill, Kind, Paint, Point, Stroke, VItem};
use crate::math::color::Color;
use crate::math::consts::{DEGREES, ORIGIN, TRANSPARENT, WHITE};
use glam::Vec3;

/// How far the edge of a shadow is blurred, unless it is told otherwise.
const SOFTNESS: f32 = 0.05;
/// How far from its axis a spot light goes, unless it is told otherwise, and how much of that
/// is its edge.
const CONE: (f32, f32) = (25.0 * DEGREES, 0.2);

/// What a [light](Kind::Light) of the scene is like. Where it is, is in the points of its item,
/// and its color in the fill.
///
/// [`PointLight`](struct@PointLight), [`SpotLight`](struct@SpotLight),
/// [`DirectionalLight`](struct@DirectionalLight) and [`AmbientLight`](struct@AmbientLight) make
/// it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Lamp {
    /// Where its light goes.
    pub shape: LampShape,
    /// How much light it gives: with `1` and in white, a surface that faces it has the color of
    /// its paint. A negative or NaN value counts as `0`.
    pub intensity: f32,
    /// How far its light gets, in units of the scene: it is less and less until there. It may be
    /// infinite, and then it is the same at any distance.
    pub reach: f32,
    /// How far the edges of its shadows are blurred, in units of the scene, or `None` if it has
    /// no shadows.
    pub shadow: Option<f32>,
}

/// Where the light of a [`Lamp`] goes.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum LampShape {
    /// Everywhere, the same on all sides of things. Its point does nothing.
    Ambient,
    /// All of it in one direction: from the second point of the item to the first one.
    Directional,
    /// Everywhere from the point of the item.
    Point,
    /// In a cone from the first point of the item, whose axis goes through the second one.
    #[non_exhaustive]
    Spot {
        /// The angle from the axis to the sides of the cone, in radians. It counts as `80°` at
        /// most.
        angle: f32,
        /// Which part of the cone is its edge, where the light goes down little by little: from
        /// `0`, a sharp one, to `1`, where only the axis has all of the light.
        edge: f32,
    },
}

impl Lamp {
    fn new(shape: LampShape) -> Self {
        Self {
            shape,
            intensity: 1.0,
            reach: f32::INFINITY,
            shadow: None,
        }
    }

    /// Whether the light of both has the same shape, although not the same size.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(&self.shape) == std::mem::discriminant(&other.shape)
    }

    /// How many of the points of the item are where the light is, and not where it goes.
    pub(crate) fn places(&self) -> usize {
        match self.shape {
            LampShape::Point | LampShape::Spot { .. } => 1,
            LampShape::Ambient | LampShape::Directional => 0,
        }
    }

    /// What there is at `t` on the way to `to`, which has the same shape.
    pub(crate) fn between(&self, to: &Self, t: f32) -> Self {
        if t == 0.0 {
            return *self;
        }
        if t == 1.0 {
            return *to;
        }
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        Self {
            shape: match (self.shape, to.shape) {
                (
                    LampShape::Spot { angle, edge },
                    LampShape::Spot {
                        angle: to_angle,
                        edge: to_edge,
                    },
                ) => LampShape::Spot {
                    angle: lerp(angle, to_angle),
                    edge: lerp(edge, to_edge),
                },
                _ => self.shape,
            },
            intensity: lerp(self.intensity, to.intensity),
            reach: reach_between(self.reach, to.reach, t),
            // there is nothing between having shadows and not having them
            shadow: match (self.shadow, to.shadow) {
                (Some(a), Some(b)) => Some(lerp(a, b)),
                _ => to.shadow,
            },
        }
    }
}

/// It goes evenly in the inverse, so that it can come from the infinite.
pub(crate) fn reach_between(a: f32, b: f32, t: f32) -> f32 {
    if a == b {
        return a;
    }
    let inverse = |v: f32| 1.0 / v.max(1e-6);
    1.0 / (inverse(a) + (inverse(b) - inverse(a)) * t)
}

/// The item of a light, with a dot where it is if it can be seen.
fn item(lamp: Lamp, points: Vec<Vec3>, color: Color, bulb: Option<f32>) -> VItem {
    let bulb = bulb.zip(points.first()).map(|(radius, at)| {
        let bulb = Dots::new([*at]).radius(radius).fill(color, 1.0);
        bulb.build()
    });
    VItem {
        kind: Kind::Light(lamp),
        points,
        stroke: Stroke::new(TRANSPARENT, 0.0),
        fill: Fill::new(Paint::Solid(color), 1.0),
        children: bulb.into_iter().collect(),
        ..VItem::empty()
    }
}

macro_rules! light_setters {
    () => {
        /// Sets the color of the light (white by default). A surface only gives back what it has
        /// of it: a blue one is black in a red light.
        #[track_caller]
        pub fn color(mut self, color: impl $crate::item::IntoColor) -> Self {
            self.color = $crate::item::IntoColor::into_color(color);
            self
        }

        /// Sets how much light it gives (`1` by default). With `1`, a surface that faces a white
        /// one has the color of its paint. That of all the lights adds up, and what is more than
        /// white stays white.
        pub fn intensity(mut self, intensity: f32) -> Self {
            self.intensity = intensity;
            self
        }
    };
}

macro_rules! shadow_setters {
    () => {
        /// Makes the surfaces cast a shadow in this light, with a soft edge.
        ///
        /// Those that are seen through cast a lighter one, so that of something that fades goes
        /// with it. What is flat, such as a [`Circle`](struct@crate::item::Circle), has none,
        /// and neither has what is [fixed](crate::item::ItemExt::fixed) on the screen or
        /// [faces](crate::item::ItemExt::facing) the camera.
        pub fn shadows(self) -> Self {
            self.soft_shadows(SOFTNESS)
        }

        /// Like [`shadows`](Self::shadows), with their edges blurred this far to each side, in
        /// units of the scene (`0.05` in them). A lamp that is larger has softer ones.
        ///
        /// Details smaller than some thousandth of the whole scene are lost.
        pub fn soft_shadows(mut self, softness: f32) -> Self {
            self.shadow = Some(softness);
            self
        }
    };
}

macro_rules! lamp_setters {
    () => {
        light_setters!();
        shadow_setters!();

        /// Sets how far its light gets, in units of the scene: it is less and less until there,
        /// where there is none. By default it is the same at any distance.
        pub fn reach(mut self, reach: f32) -> Self {
            self.reach = Some(reach);
            self
        }

        /// Shows where it is with a dot of its color, with this radius in pixels. It is not a
        /// surface, so it has no shadow and does not hide the light.
        pub fn bulb(mut self, radius: f32) -> Self {
            self.bulb = Some(radius);
            self
        }
    };
}

/// A light that goes everywhere from a point, as that of a bulb.
///
/// It is an item as any other: it is added to the scene, moves, follows others, and appears with
/// a [`FadeIn`](struct@crate::anim::FadeIn). It lights the surfaces and the solids, wherever they
/// are. What is flat, such as a [`Square`](struct@crate::item::Square) or a formula, keeps the
/// color of its paint.
///
/// # With the light that there was
///
/// A scene without lights is lit from the camera, as its [config](crate::scene::Light) says. When
/// a light appears that one goes, little by little if it is with a `FadeIn`, and only what comes
/// from everywhere stays, until there is an [`AmbientLight`](struct@AmbientLight). It is back when
/// there are no lights left. To be in the dark, take a
/// light to an [intensity](crate::anim::AnimBuilder::intensity) of `0` instead of fading it
/// out.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.add(Sphere(1.0).fill(BLUE, 1.0));
/// let lamp = PointLight((3.0, 0.0, 2.0)).color(YELLOW).shadows();
/// let lamp = sc.add(lamp.reach(8.0).bulb(10.0));
/// sc.play(lamp.anim().move_to((-3.0, 0.0, 2.0)).intensity(0.5));
/// assert_eq!(sc.get(lamp).points, [Vec3::new(-3.0, 0.0, 2.0)]);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct PointLight {
    /// Where it is.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub point: Vec3,
    color: Color,
    intensity: f32,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    reach: Option<f32>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    shadow: Option<f32>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    bulb: Option<f32>,
}

impl PointLight {
    /// Creates a white one at `point`.
    pub fn new(point: impl Into<Point>) -> Self {
        Self {
            point: point.into().0,
            color: WHITE,
            intensity: 1.0,
            reach: None,
            shadow: None,
            bulb: None,
        }
    }
    lamp_setters!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let lamp = Lamp {
            intensity: self.intensity,
            reach: self.reach.unwrap_or(f32::INFINITY),
            shadow: self.shadow,
            ..Lamp::new(LampShape::Point)
        };
        item(lamp, vec![self.point], self.color, self.bulb)
    }
}

/// A light that goes in a cone from a point towards another one, as that of a theater.
///
/// [`aim_at`](crate::anim::AnimBuilder::aim_at) points it at something else, and when it moves it
/// keeps its direction. The rest is as in a [`PointLight`](struct@PointLight).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let spot = sc.add(SpotLight(OUT * 4.0, ORIGIN).angle(20.0 * DEGREES).shadows());
/// sc.play(spot.anim().aim_at((2.0, 0.0)));
/// assert_eq!(sc.get(spot).points, [OUT * 4.0, RIGHT * 2.0]);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct SpotLight {
    /// Where it is.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub point: Vec3,
    /// Where it points at. How far that is does not matter.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub target: Vec3,
    angle: f32,
    edge: f32,
    color: Color,
    intensity: f32,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    reach: Option<f32>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    shadow: Option<f32>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    bulb: Option<f32>,
}

impl SpotLight {
    /// Creates a white one at `point` that points at `target`.
    pub fn new(point: impl Into<Point>, target: impl Into<Point>) -> Self {
        Self {
            point: point.into().0,
            target: target.into().0,
            angle: CONE.0,
            edge: CONE.1,
            color: WHITE,
            intensity: 1.0,
            reach: None,
            shadow: None,
            bulb: None,
        }
    }

    /// Sets the angle from the axis of the cone to its sides, in radians (default `25°`). It
    /// counts as `80°` at most.
    pub fn angle(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }

    /// Sets which part of the cone is its edge, where the light goes down little by little
    /// (default `0.2`): from `0`, a sharp one, to `1`, all of it.
    pub fn edge(mut self, edge: f32) -> Self {
        self.edge = edge;
        self
    }
    lamp_setters!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let lamp = Lamp {
            intensity: self.intensity,
            reach: self.reach.unwrap_or(f32::INFINITY),
            shadow: self.shadow,
            ..Lamp::new(LampShape::Spot {
                angle: self.angle,
                edge: self.edge,
            })
        };
        item(lamp, vec![self.point, self.target], self.color, self.bulb)
    }
}

/// A light that comes from one direction, the same everywhere, as that of the sun.
///
/// It has no place, so moving it does nothing. Turning it does. [Fixed](
/// crate::item::ItemExt::fixed) on the screen, it goes with the camera: that is what there
/// is in a scene without lights. The rest is as in a [`PointLight`](struct@PointLight).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // from above, and somewhat from the left
/// let sun = sc.add(DirectionalLight(OUT + LEFT * 0.5).shadows());
/// sc.play(sun.anim().rotate_axis(60.0 * DEGREES, UP, ORIGIN));
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct DirectionalLight {
    /// Towards where it comes from. Its length does not matter.
    #[cfg_attr(feature = "files", serde(with = "crate::file::point"))]
    pub from: Vec3,
    color: Color,
    intensity: f32,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    shadow: Option<f32>,
}

impl DirectionalLight {
    /// Creates a white one that comes from this direction: `OUT` is from the default camera.
    pub fn new(from: impl Into<Point>) -> Self {
        Self {
            from: from.into().0,
            color: WHITE,
            intensity: 1.0,
            shadow: None,
        }
    }
    light_setters!();
    shadow_setters!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let lamp = Lamp {
            intensity: self.intensity,
            shadow: self.shadow,
            ..Lamp::new(LampShape::Directional)
        };
        item(lamp, vec![ORIGIN, self.from], self.color, None)
    }
}

/// The light that comes from everywhere: how dark is what no other light gets to.
///
/// Without one there is that of the [config](crate::scene::Light) of the scene, which is `0.35`,
/// and this one takes its place, little by little if it appears with a
/// [`FadeIn`](struct@crate::anim::FadeIn). The light of the camera stays as it is until another
/// light appears: see [`PointLight`](struct@PointLight).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.add(Sphere(1.0));
/// sc.add(AmbientLight(0.05).color(BLUE)); // by night
/// sc.add(PointLight((2.0, 2.0, 4.0)));
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct AmbientLight {
    color: Color,
    intensity: f32,
}

impl AmbientLight {
    /// Creates a white one with this [intensity](Self::intensity).
    pub fn new(intensity: f32) -> Self {
        Self {
            color: WHITE,
            intensity,
        }
    }
    light_setters!();

    /// Builds the item.
    pub fn build(self) -> VItem {
        let lamp = Lamp {
            intensity: self.intensity,
            ..Lamp::new(LampShape::Ambient)
        };
        item(lamp, vec![ORIGIN], self.color, None)
    }
}

into_vitem!(saved: PointLight, SpotLight, DirectionalLight, AmbientLight);

#[cfg(feature = "files")]
object!(PointLight, SpotLight, DirectionalLight, AmbientLight);

crate::short::short! {
    PointLight (point: impl Into<Point>) -> PointLight;
    SpotLight (point: impl Into<Point>, target: impl Into<Point>) -> SpotLight;
    DirectionalLight (from: impl Into<Point>) -> DirectionalLight;
    AmbientLight (intensity: f32) -> AmbientLight;
}
