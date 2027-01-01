//! [`Offscreen`]: some items drawn apart, and what a [`Shader`] does with the image.

use super::Interpolate;
use crate::math::color::Color;
use crate::timeline::Frame;
use glam::Vec2;
use std::sync::Arc;

/// A frame that is drawn on its own, and then goes through a shader on its way to the
/// image: what a [`Kind::Offscreen`](super::Kind::Offscreen) has.
///
/// [`FrameEffect`](struct@crate::scene::FrameEffect) makes it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Offscreen {
    /// What is drawn, over its background.
    pub frame: Frame,
    /// What it is seen through, if it is a [`Mask`](struct@crate::scene::Mask): the shader reads
    /// how opaque it is at each place.
    pub mask: Option<Frame>,
    /// What is done with it.
    pub shader: Shader,
    /// The time that the shader gets, in seconds.
    pub time: f32,
}

impl Offscreen {
    /// One with nothing in it.
    pub(crate) fn empty(shader: Shader, time: f32) -> Self {
        Self {
            frame: Frame::empty(),
            mask: None,
            shader,
            time,
        }
    }
}

/// The value of a parameter of a [`Shader`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(untagged)
)]
#[non_exhaustive]
pub enum Param {
    /// An `f32` in the shader.
    Number(f32),
    /// A `vec2<f32>`.
    Point(Vec2),
    /// A `vec4<f32>`: red, green, blue and alpha, as they are in a [`Color`].
    Color(Color),
}

impl From<f32> for Param {
    fn from(v: f32) -> Self {
        Self::Number(v)
    }
}

impl From<(f32, f32)> for Param {
    fn from((x, y): (f32, f32)) -> Self {
        Self::Point(Vec2::new(x, y))
    }
}

impl From<Vec2> for Param {
    fn from(p: Vec2) -> Self {
        Self::Point(p)
    }
}

impl From<Color> for Param {
    fn from(c: Color) -> Self {
        Self::Color(c)
    }
}

impl Param {
    /// Its numbers, one after another.
    pub fn numbers(&self) -> Vec<f32> {
        match self {
            Self::Number(v) => vec![*v],
            Self::Point(p) => p.to_array().into(),
            Self::Color(c) => c.to_array().into(),
        }
    }

    /// Whether both are of the same type.
    fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

impl Interpolate for Param {
    /// Between two of different types, the first one until the end.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let between = |a: f32, b: f32| if t == 1.0 { b } else { a + (b - a) * t };
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => Self::Number(between(*a, *b)),
            (Self::Point(a), Self::Point(b)) => {
                Self::Point(Vec2::new(between(a.x, b.x), between(a.y, b.y)))
            }
            (Self::Color(a), Self::Color(b)) => Self::Color(a.lerp(*b, t)),
            _ if t == 1.0 => *other,
            _ => *self,
        }
    }
}

/// What a [`FrameEffect`](struct@crate::scene::FrameEffect) does with each pixel: a function
/// in [WGSL](https://www.w3.org/TR/WGSL/) and the values of its parameters.
///
/// The code has to have the function `effect`, which gets a place of the image and returns
/// its color. It goes from `(0, 0)` in the lower left corner to `(1, 1)` in the upper right one.
/// Colors are as in [`Color`]: red, green, blue and alpha from `0` to `1`, not multiplied by
/// the alpha. This one leaves only the red light:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let red = Shader::new(
///     "fn effect(uv: vec2<f32>) -> vec4<f32> {
///          let color = image(uv);
///          return vec4<f32>(color.r * params.strength, 0.0, 0.0, color.a);
///      }",
/// )
/// .param("strength", 1.0);
/// # let _ = red;
/// ```
///
/// Besides `effect` and what it needs, the code can use:
///
/// - `image(uv)`, the color of the items there, which is transparent where there is nothing and
///   out of the image;
/// - `soft_image(uv, size)`, the mean of the colors in a square around there, whose side is `size`
///   units of the frame, which is as fast for a large one;
/// - `frame.time`, the seconds since the effect was added to the scene;
/// - `frame.size`, the pixels of the image: `vec2<f32>(width, height)`;
/// - `units(uv)`, the point of the frame that is there, 8 units high and with the origin in the
///   middle, and `place(p)`, the way back;
/// - `params`, with a field for each [`param`](Self::param).
///
/// If the code is not right, rendering ends with an error that says where. There are some that
/// are ready: [`glitch`](Self::glitch), [`pixelate`](Self::pixelate), [`ripple`](Self::ripple),
/// [`swirl`](Self::swirl) and [`glow`](Self::glow).
///
/// It is only text and numbers, so that it can be saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    source: Arc<str>,
    params: Vec<(String, Param)>,
}

impl Shader {
    /// The one with this code, without parameters.
    pub fn new(source: impl Into<Arc<str>>) -> Self {
        Self {
            source: source.into(),
            params: Vec::new(),
        }
    }

    /// Adds a parameter, or changes its value: a number, a point `(x, y)` or a [`Color`]. The
    /// code reads it in `params`.
    ///
    /// # Panics
    ///
    /// If `name` is not a name of WGSL that starts with a letter, has only letters, digits and
    /// `_`, all of ASCII, and does not have two `_` together.
    #[track_caller]
    pub fn param(mut self, name: &str, value: impl Into<Param>) -> Self {
        let mut letters = name.chars();
        let is_right = letters.next().is_some_and(|c| c.is_ascii_alphabetic())
            && letters.all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.contains("__");
        assert!(
            is_right,
            "fernim: a parameter of a shader is named with letters, digits and `_`, got {name:?}"
        );
        let value = value.into();
        match self.params.iter_mut().find(|(n, _)| n == name) {
            Some((_, old)) => *old = value,
            None => self.params.push((name.to_owned(), value)),
        }
        self
    }

    /// Its code.
    pub fn source(&self) -> &Arc<str> {
        &self.source
    }

    /// Its parameters and their values, in the order in which they were added.
    pub fn params(&self) -> &[(String, Param)] {
        &self.params
    }

    /// Changes the value of a parameter that there is.
    pub(crate) fn set(&mut self, name: &str, value: Param) -> Result<(), String> {
        let names = || {
            let names: Vec<_> = self.params.iter().map(|(n, _)| n.as_str()).collect();
            names.join(", ")
        };
        let Some(i) = self.params.iter().position(|(n, _)| n == name) else {
            return Err(format!(
                "the effect has no parameter {name:?}, only: {}",
                names()
            ));
        };
        let old = &mut self.params[i].1;
        if !old.is_like(&value) {
            return Err(format!(
                "the parameter {name:?} is {old:?}, and cannot be {value:?}"
            ));
        }
        *old = value;
        Ok(())
    }

    /// The value of a parameter.
    pub fn get(&self, name: &str) -> Option<Param> {
        let found = self.params.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| *value)
    }

    /// Red and blue apart from green, on bands that jump: a bad signal. `strength` is how far
    /// they go, as a part of the width (`0.02`), and `bands` how many there are (`14`).
    pub fn glitch() -> Self {
        Self::new(include_str!("effects/glitch.wgsl"))
            .param("strength", 0.02)
            .param("bands", 14.0)
    }

    /// Large pixels. `size` is that of their side, in units of the frame (`0.2`).
    pub fn pixelate() -> Self {
        Self::new(include_str!("effects/pixelate.wgsl")).param("size", 0.2)
    }

    /// Waves that go out from `center` (the origin). `height` is how far they move what they
    /// pass by, in units of the frame (`0.12`), and `length` that from one to the next (`1`).
    pub fn ripple() -> Self {
        Self::new(include_str!("effects/ripple.wgsl"))
            .param("center", (0.0, 0.0))
            .param("height", 0.12)
            .param("length", 1.0)
    }

    /// Turns what is near `center` (the origin) by `angle` radians (`3`), and less what is
    /// farther, up to `radius` (`3.5`).
    pub fn swirl() -> Self {
        Self::new(include_str!("effects/swirl.wgsl"))
            .param("center", (0.0, 0.0))
            .param("angle", 3.0)
            .param("radius", 3.5)
    }

    /// That of [`Mask`](struct@crate::scene::Mask), which only works in it. `feather` is how wide
    /// its edge is, in units of the frame (`0`), and with `invert` at `1` what is seen is
    /// that out of the mask (`0`).
    pub(crate) fn mask() -> Self {
        Self::new(include_str!("effects/mask.wgsl"))
            .param("feather", 0.0)
            .param("invert", 0.0)
    }

    /// Light around what there is. `radius` is how far it goes, in units of the frame (`0.35`),
    /// and `strength` how much there is (`1.2`).
    pub fn glow() -> Self {
        Self::new(include_str!("effects/glow.wgsl"))
            .param("radius", 0.35)
            .param("strength", 1.2)
    }
}

/// How a [`Shader`] is written: with the name of one of the library, or its source.
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedShader {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    params: serde_json::Map<String, serde_json::Value>,
}

#[cfg(feature = "files")]
impl Shader {
    fn known() -> [(&'static str, Self); 6] {
        [
            ("glitch", Self::glitch()),
            ("pixelate", Self::pixelate()),
            ("ripple", Self::ripple()),
            ("swirl", Self::swirl()),
            ("glow", Self::glow()),
            ("mask", Self::mask()),
        ]
    }
}

#[cfg(feature = "files")]
impl serde::Serialize for Shader {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let known = Self::known();
        let known = known.iter().find(|(_, one)| one.source == self.source);
        let mut params = serde_json::Map::new();
        for (name, value) in &self.params {
            // those of the library that have not been changed go without saying
            if known.is_none_or(|(_, one)| one.get(name) != Some(*value)) {
                let value = serde_json::to_value(value).map_err(serde::ser::Error::custom)?;
                params.insert(name.clone(), value);
            }
        }
        SavedShader {
            name: known.map(|(name, _)| (*name).to_owned()),
            source: known.is_none().then(|| self.source.to_string()),
            params,
        }
        .serialize(s)
    }
}

#[cfg(feature = "files")]
impl<'de> serde::Deserialize<'de> for Shader {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let saved = SavedShader::deserialize(d)?;
        let mut shader = match (&saved.name, saved.source) {
            (Some(name), None) => {
                let mut known = Self::known().into_iter();
                let found = known.find(|(one, _)| one == name);
                let missing = || D::Error::custom(format!("there is no effect `{name}`"));
                found.ok_or_else(missing)?.1
            }
            (None, Some(source)) => Self::new(source),
            _ => return Err(D::Error::custom("an effect has its `name` or its `source`")),
        };
        for (name, value) in saved.params {
            let value: Param = serde::Deserialize::deserialize(&value)
                .map_err(|e| D::Error::custom(format!("the parameter `{name}`: {e}")))?;
            if saved.name.is_some() {
                shader.set(&name, value).map_err(D::Error::custom)?;
            } else {
                shader = shader.param(&name, value);
            }
        }
        Ok(shader)
    }
}

impl Interpolate for Shader {
    /// Interpolates the values of the parameters if the code is the same, and otherwise it is
    /// the first one until the end.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 1.0 || self.source != other.source {
            return if t == 1.0 { other } else { self }.clone();
        }
        let mut out = self.clone();
        for (name, value) in &mut out.params {
            if let Some(to) = other.get(name) {
                *value = value.interpolate(&to, t);
            }
        }
        out
    }
}
