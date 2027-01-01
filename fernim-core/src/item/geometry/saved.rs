//! The builders as they are written in a file.

use super::*;
use crate::file::is_default;
use crate::file::{Object, Registry};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// Lets a file have `$t`, written as `$data`.
macro_rules! written_as {
    ($t:ident, $data:ident) => {
        impl Serialize for $t {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                $data::from(self.clone()).serialize(s)
            }
        }
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let data = $data::deserialize(d)?;
                data.try_into().map_err(D::Error::custom)
            }
        }
        impl Object for $t {
            const NAME: &'static str = stringify!($t);
            type Item = VItem;
            fn draw(&self) -> VItem {
                self.clone().build()
            }
        }
    };
}

/// For the builders that are written with their own fields. All of them have a stroke and what
/// is behind it, and some have a fill. One that gets a new field does not compile until it is
/// here too. What `new` asks for goes after them, so that a file cannot skip it.
macro_rules! own_fields {
    ($($t:ident { $($field:ident: $ty:ty),* } $($fill:ident)? $([$ok:expr, $or:literal])?;)*) => {$(
        const _: () = {
            #[derive(Serialize, Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Data {
                $($field: $ty,)*
                stroke: Stroke,
                #[serde(default, skip_serializing_if = "Option::is_none")]
                backdrop: Option<Stroke>,
                $($fill: Fill,)?
            }

            impl From<$t> for Data {
                fn from(b: $t) -> Self {
                    let $t { $($field,)* stroke, backdrop, $($fill,)? } = b;
                    Self { $($field: $field.into(),)* stroke, backdrop, $($fill,)? }
                }
            }

            impl TryFrom<Data> for $t {
                type Error = &'static str;
                fn try_from(d: Data) -> Result<Self, Self::Error> {
                    let Data { $($field,)* stroke, backdrop, $($fill,)? } = d;
                    $(let ok: bool = $ok;
                    if !ok {
                        return Err($or);
                    })?
                    Ok(Self { $($field: $field.into(),)* stroke, backdrop, $($fill,)? })
                }
            }

            written_as!($t, Data);
        };
    )*};
}

own_fields! {
    Arc { radius: f32, start_angle: f32, angle: f32 } fill;
    ArcBetweenPoints { start: At, end: At, angle: f32 }
        [angle.abs() < TAU, "its angle has to be less than a turn"];
    Circle { radius: f32 } fill;
    Line { start: At, end: At };
    DashedLine { start: At, end: At, dash_length: f32, dash_ratio: f32 };
    Polyline { vertices: Points } [vertices.0.len() >= 2, "it needs at least 2 vertices"];
    Polygon { vertices: Points } fill [vertices.0.len() >= 3, "it needs at least 3 vertices"];
    RegularPolygon { n: usize, radius: f32, start_angle: f32 } fill
        [n >= 3, "it needs at least 3 sides"];
    Rectangle { width: f32, height: f32 } fill;
    RoundedRectangle { width: f32, height: f32, corner_radius: f32 } fill;
    ArrowTip { length: f32, width: f32 } fill;
    Ellipse { rx: f32, ry: f32 } fill;
    Sector { radius: f32, start_angle: f32, angle: f32 } fill;
    Annulus { inner_r: f32, outer_r: f32 } fill
        [inner_r < outer_r, "its inner radius has to be less than the outer one"];
    AnnulusSector { inner_r: f32, outer_r: f32, start_angle: f32, angle: f32 } fill
        [inner_r < outer_r, "its inner radius has to be less than the outer one"];
    Star { n: usize, outer_radius: f32, inner_radius: f32, start_angle: f32 } fill
        [n >= 2, "it needs at least 2 points"];
    Combined { outlines: Outlines } fill
        [outlines.0.iter().all(|o| o.0.len() % 4 == 0), "its outlines have 4 points per curve"];
    Angle { a: At, vertex: At, b: At, radius: f32, reflex: bool, corner: bool } fill
        [radius > 0.0, "its radius has to be more than 0"];
}

/// A point as it is written.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct At(Point);

impl From<Vec3> for At {
    fn from(p: Vec3) -> Self {
        Self(Point(p))
    }
}

impl From<At> for Vec3 {
    fn from(p: At) -> Self {
        p.0.0
    }
}

/// The vertices of a polygon.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Points(#[serde(with = "crate::file::points")] Vec<Vec3>);

impl From<Vec<Vec3>> for Points {
    fn from(points: Vec<Vec3>) -> Self {
        Self(points)
    }
}

impl From<Points> for Vec<Vec3> {
    fn from(points: Points) -> Self {
        points.0
    }
}

/// The points of each outline.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Outlines(Vec<Points>);

impl From<Vec<Vec<Vec3>>> for Outlines {
    fn from(outlines: Vec<Vec<Vec3>>) -> Self {
        Self(outlines.into_iter().map(Points).collect())
    }
}

impl From<Outlines> for Vec<Vec<Vec3>> {
    fn from(outlines: Outlines) -> Self {
        outlines.0.into_iter().map(|o| o.0).collect()
    }
}

// Those that keep another one inside, or have their own way to choose the color

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DotData {
    point: Point,
    radius: f32,
    color: Paint,
}

impl From<Dot> for DotData {
    fn from(b: Dot) -> Self {
        Self {
            point: Point(b.point),
            radius: b.radius,
            color: b.paint,
        }
    }
}

impl From<DotData> for Dot {
    fn from(d: DotData) -> Self {
        Self::new(d.point).radius(d.radius).color(d.color)
    }
}
written_as!(Dot, DotData);

/// For a builder that is another one with a single size.
macro_rules! one_size {
    ($t:ident, $data:ident, $size:ident = $of:ident) => {
        #[derive(Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $data {
            $size: f32,
            stroke: Stroke,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            backdrop: Option<Stroke>,
            fill: Fill,
        }

        impl From<$t> for $data {
            fn from(b: $t) -> Self {
                let b = b.inner;
                Self {
                    $size: b.$of,
                    stroke: b.stroke,
                    backdrop: b.backdrop,
                    fill: b.fill,
                }
            }
        }

        impl From<$data> for $t {
            fn from(d: $data) -> Self {
                let mut b = Self::new(d.$size);
                (b.inner.stroke, b.inner.backdrop) = (d.stroke, d.backdrop);
                b.inner.fill = d.fill;
                b
            }
        }
        written_as!($t, $data);
    };
}
one_size!(Square, SquareData, side = width);
one_size!(Triangle, TriangleData, radius = radius);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArrowData {
    start: Point,
    end: Point,
    tip_length: f32,
    tip_width: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    angle: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    double: bool,
    stroke: Stroke,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backdrop: Option<Stroke>,
    tip_color: Paint,
}

impl From<Arrow> for ArrowData {
    fn from(b: Arrow) -> Self {
        Self {
            start: Point(b.start),
            end: Point(b.end),
            tip_length: b.tip_length,
            tip_width: b.tip_width,
            angle: b.angle,
            double: b.double,
            stroke: b.stroke,
            backdrop: b.backdrop,
            tip_color: b.paint,
        }
    }
}

impl TryFrom<ArrowData> for Arrow {
    type Error = &'static str;
    fn try_from(d: ArrowData) -> Result<Self, Self::Error> {
        // a number that is not one is refused too
        let is_less = d.angle.abs() < TAU;
        if !is_less {
            return Err("its angle has to be less than a turn");
        }
        Ok(Self {
            start: d.start.0,
            end: d.end.0,
            tip_length: d.tip_length,
            tip_width: d.tip_width,
            angle: d.angle,
            double: d.double,
            stroke: d.stroke,
            backdrop: d.backdrop,
            paint: d.tip_color,
        })
    }
}
written_as!(Arrow, ArrowData);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VectorData {
    direction: Point,
    color: Paint,
}

impl From<Vector> for VectorData {
    fn from(b: Vector) -> Self {
        Self {
            direction: Point(b.inner.end),
            color: b.inner.paint,
        }
    }
}

impl From<VectorData> for Vector {
    fn from(d: VectorData) -> Self {
        Self::new(d.direction).color(d.color)
    }
}
written_as!(Vector, VectorData);

/// Lets a file have all of them.
pub(crate) fn register(r: &mut Registry) {
    macro_rules! all {
        ($($t:ident)+) => { $(r.object::<$t>();)+ };
    }
    all!(Arc ArcBetweenPoints Circle Dot Line DashedLine Polyline Polygon);
    all!(RegularPolygon Triangle Rectangle Square RoundedRectangle Arrow Vector ArrowTip);
    all!(Ellipse Sector Annulus AnnulusSector Angle Star Combined);
}
