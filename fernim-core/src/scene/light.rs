//! [`Light`]: how the surfaces of a scene without lights are lit.

/// How the surfaces of a scene are lit when there are no lights in it: by some light that comes from everywhere, and
/// by some that comes from the camera, a bit above and to its left, and goes with it.
///
/// The part that comes from the camera goes away when there is a
/// [`PointLight`](struct@crate::item::PointLight) or another light, and the one that comes from
/// everywhere, when there is an [`AmbientLight`](struct@crate::item::AmbientLight).
///
/// It is in the [`SceneConfig`](super::SceneConfig). What is flat has the color it is
/// painted with, whatever the light.
///
/// ```
/// use fernim_core::prelude::*;
///
/// // each surface has its own color everywhere, as if it were flat
/// let config = SceneConfig { light: Light::new(1.0, 0.0), ..SceneConfig::default() };
/// let frame = Scene::new(config).finish().frame_at(0.0).unwrap();
/// assert_eq!(frame.light.ambient, 1.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Light {
    /// How much there is everywhere (`0.35` by default). A negative or NaN value counts
    /// as `0`.
    pub ambient: f32,
    /// How much more there is where the surface faces the light, and less the more it
    /// turns away from it (`0.65` by default).
    ///
    /// Where both add up to `1` it has the color of its paint, and where they are more
    /// it is lighter. A negative or NaN value counts as `0`.
    pub directional: f32,
}

impl Light {
    /// A light with this much from everywhere and this much from the camera.
    pub fn new(ambient: f32, directional: f32) -> Self {
        Self {
            ambient,
            directional,
        }
    }
}

impl Default for Light {
    fn default() -> Self {
        Self::new(0.35, 0.65)
    }
}
