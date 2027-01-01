//! How points, colors and styles are written.

use crate::item::{Cap, Fill, FillRule, Join, Paint, Picture, Point, Stroke};
use crate::math::color::Color;
use crate::math::consts as c;
use crate::math::expr::Expr;
use crate::math::names::DIRECTIONS;
use glam::Vec3;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

macro_rules! by_name {
    ($($name:ident)+) => { &[$((stringify!($name), c::$name)),+] };
}

const COLORS: &[(&str, Color)] = by_name!(
    WHITE BLACK BACKGROUND TRANSPARENT
    BLUE BLUE_A BLUE_B BLUE_D BLUE_E
    TEAL TEAL_A TEAL_B TEAL_D TEAL_E
    GREEN GREEN_A GREEN_B GREEN_D GREEN_E
    YELLOW YELLOW_A YELLOW_B YELLOW_D YELLOW_E
    ORANGE ORANGE_A ORANGE_B ORANGE_D ORANGE_E
    RED RED_A RED_B RED_D RED_E
    MAROON MAROON_A MAROON_B MAROON_D MAROON_E
    PINK PINK_A PINK_B PINK_D PINK_E
    PURPLE PURPLE_A PURPLE_B PURPLE_D PURPLE_E
    GRAY GRAY_A GRAY_B GRAY_D GRAY_E
);

/// What `name` is in `table`.
fn named<T: Copy, E: serde::de::Error>(
    table: &[(&str, T)],
    what: &str,
    name: &str,
) -> Result<T, E> {
    let found = table.iter().find(|(known, _)| *known == name);
    let found = found.map(|(_, value)| *value);
    found.ok_or_else(|| E::custom(format!("there is no {what} `{name}`")))
}

/// Writes a [`Vec3`] as `[x, y]`, or as `[x, y, z]` if it is not in the plane: for a field with
/// `#[serde(with = "fernim::file::point")]`. Without it all three are written.
pub mod point {
    use super::*;

    /// Writes it.
    pub fn serialize<S: Serializer>(p: &Vec3, s: S) -> Result<S::Ok, S::Error> {
        if p.z.to_bits() == 0 {
            [p.x, p.y].serialize(s)
        } else {
            [p.x, p.y, p.z].serialize(s)
        }
    }

    /// Reads it.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec3, D::Error> {
        let v = Vec::<f32>::deserialize(d)?;
        match v[..] {
            [x, y] => Ok(Vec3::new(x, y, 0.0)),
            [x, y, z] => Ok(Vec3::new(x, y, z)),
            _ => Err(D::Error::custom("a point has two or three numbers")),
        }
    }
}

impl Serialize for Point {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        point::serialize(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        point::deserialize(d).map(Self)
    }
}

/// The same as [`point`] for a `Vec<Vec3>`.
pub mod points {
    use super::*;

    /// Writes them.
    pub fn serialize<S: Serializer>(points: &[Vec3], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(points.iter().map(|p| Point(*p)))
    }

    /// Reads them.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec3>, D::Error> {
        let points = Vec::<Point>::deserialize(d)?;
        Ok(points.into_iter().map(|p| p.0).collect())
    }
}

/// Writes a [`Vec3`] as `"UP"` or `"DR"` if it is one of those of the prelude, and otherwise as
/// [`point`] does: for a field with `#[serde(with = "fernim::file::direction")]`.
pub mod direction {
    use super::*;

    /// Writes it.
    pub fn serialize<S: Serializer>(d: &Vec3, s: S) -> Result<S::Ok, S::Error> {
        match DIRECTIONS.iter().find(|(_, known)| known == d) {
            Some((name, _)) => name.serialize(s),
            None => point::serialize(d, s),
        }
    }

    /// Reads it.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec3, D::Error> {
        match Value::deserialize(d)? {
            Value::String(name) => named(DIRECTIONS, "direction", &name),
            other => point::deserialize(other).map_err(D::Error::custom),
        }
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if let Some((name, _)) = COLORS.iter().find(|(_, known)| known == self) {
            return name.serialize(s);
        }
        let Color(r, g, b, a) = *self;
        if a == 1.0 {
            [r, g, b].serialize(s)
        } else {
            [r, g, b, a].serialize(s)
        }
    }
}

/// It also reads `"#58c4dd"`.
impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match Value::deserialize(d)? {
            Value::String(name) if name.starts_with('#') => Color::from_hex(&name)
                .map_err(|_| D::Error::custom(format!("`{name}` is not a color"))),
            // its name in the formats 1 and 2
            Value::String(name) if name == "M_BG" => Ok(c::BACKGROUND),
            Value::String(name) => named(COLORS, "color", &name),
            other => match Vec::<f32>::deserialize(&other).as_deref() {
                Ok(&[r, g, b]) => Ok(Color(r, g, b, 1.0)),
                Ok(&[r, g, b, a]) => Ok(Color(r, g, b, a)),
                _ => Err(D::Error::custom(format!(
                    "a color is a name, `\"#rrggbb\"` or three or four numbers, not {other}"
                ))),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum PaintData {
    Linear {
        #[serde(with = "point")]
        from: Vec3,
        #[serde(with = "point")]
        to: Vec3,
        stops: Vec<(f32, Color)>,
    },
    PerPoint(Vec<Color>),
    Along(Vec<(f32, Color)>),
    Image(Picture),
}

/// A color, or `{"along": [[0, "BLUE"], [1, "RED"]]}` and the like.
impl Serialize for Paint {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Paint::Solid(c) => return c.serialize(s),
            Paint::Linear { from, to, stops } => PaintData::Linear {
                from: *from,
                to: *to,
                stops: stops.to_vec(),
            },
            Paint::PerPoint(colors) => PaintData::PerPoint(colors.to_vec()),
            Paint::Along(stops) => PaintData::Along(stops.to_vec()),
            Paint::Image(picture) => PaintData::Image(picture.clone()),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Paint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        if !value.is_object() {
            return Color::deserialize(value)
                .map(Paint::Solid)
                .map_err(D::Error::custom);
        }
        Ok(
            match PaintData::deserialize(value).map_err(D::Error::custom)? {
                PaintData::Linear { from, to, stops } => Paint::Linear {
                    from,
                    to,
                    stops: stops.into(),
                },
                PaintData::PerPoint(colors) => Paint::PerPoint(colors.into()),
                PaintData::Along(stops) => Paint::Along(stops.into()),
                PaintData::Image(picture) => Paint::Image(picture),
            },
        )
    }
}

/// For a field that is only written if it has something.
pub(crate) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Cap", rename_all = "snake_case")]
enum CapData {
    Round,
    Butt,
    Square,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Join", rename_all = "snake_case")]
enum JoinData {
    Round,
    Miter,
    Bevel,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Stroke", deny_unknown_fields)]
struct StrokeData {
    paint: Paint,
    width: f32,
    #[serde(default, skip_serializing_if = "is_default", with = "CapData")]
    cap: Cap,
    #[serde(default, skip_serializing_if = "is_default", with = "JoinData")]
    join: Join,
}

impl Serialize for Stroke {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        StrokeData::serialize(self, s)
    }
}

impl<'de> Deserialize<'de> for Stroke {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        StrokeData::deserialize(d)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FillData {
    paint: Paint,
    opacity: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    even_odd: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    shine: f32,
}

impl Serialize for Fill {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        FillData {
            paint: self.paint.clone(),
            opacity: self.opacity,
            even_odd: self.rule == FillRule::EvenOdd,
            shine: self.shine,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Fill {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let data = FillData::deserialize(d)?;
        let mut fill = Fill::new(data.paint, data.opacity);
        fill.shine = data.shine;
        if data.even_odd {
            fill.rule = FillRule::EvenOdd;
        }
        Ok(fill)
    }
}

/// Its text.
impl Serialize for Expr {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_str().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Expr {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}
