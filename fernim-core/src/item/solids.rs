//! Solids: [`Torus`](struct@Torus), [`Cylinder`](struct@Cylinder), [`Cone`](struct@Cone) and
//! [`Cube`](struct@Cube).

use super::kind::Places;
#[cfg(feature = "files")]
use super::surface::object;
use super::surface::{Surface, into_vitem, mesh_setters};
use super::{Fill, IntoPaint, MeshTopology, VItem};
use crate::math::color::Color;
use crate::math::consts::TAU;
use glam::Vec3;

/// The cells of a solid around it and along it, unless it is told otherwise.
const RESOLUTION: (usize, usize) = (64, 32);

/// What the solids that go around [`OUT`](crate::math::consts::OUT) have in common. `place`
/// gives how far from the axis and how high is the row `j` of `n + 1`.
macro_rules! round_solid {
    ($name:ident ($($field:ident),+), $place:expr, $out_of_image:expr) => {
        impl $name {
            mesh_setters!();

            /// Builds the item.
            ///
            /// # Panics
            ///
            /// If it has more vertices than a `u32` can count.
            pub fn build(self) -> VItem {
                self.surface().build()
            }

            /// The same as a [`Surface`](struct@Surface), which can also be drawn as
            /// [lines](Surface::wireframe) or as [dots](Surface::dots).
            pub fn surface(self) -> Surface {
                // a file may say that there is none
                let (nu, nv) = (self.resolution.0.max(1), self.resolution.1.max(1));
                let place = $place;
                $(let $field = self.$field;)+
                // the rows are counted, so that two of them can be in the same place
                let at = move |u: f32, v: f32| {
                    let (far, high): (f32, f32) = place(($($field),+), v as usize, nv);
                    let (sin, cos) = u.sin_cos();
                    Vec3::new(cos * far, sin * far, high)
                };
                let mut surface = Surface::new(at)
                    .u_range(0.0..=TAU)
                    .v_range(0.0..=nv as f32)
                    .resolution(nu, nv);
                surface.fill = self.fill;
                surface.checkerboard = self.checkerboard;
                surface.out_of_image = $out_of_image(nv);
                surface
            }
        }
    };
}

/// A torus around [`OUT`](crate::math::consts::OUT), centered at the origin: a ring as thick as
/// a tube.
///
/// It is the [`Surface`](struct@Surface) where `u` goes around the hole from
/// [`RIGHT`](crate::math::consts::RIGHT), and `v` around the tube from the outside.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let ring = Torus(2.0, 0.5).checkerboard([BLUE_D, BLUE_E]).build();
/// assert!((ring.width() - 5.0).abs() < 1e-4);
/// assert!((ring.length_over_dim(2) - 1.0).abs() < 1e-4);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Torus {
    /// From the center to the middle of the tube.
    pub radius: f32,
    /// The radius of the tube.
    pub tube: f32,
    resolution: (usize, usize),
    fill: Fill,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    checkerboard: Option<[Color; 2]>,
}

impl Torus {
    /// Creates one whose tube has the radius `tube`, and its middle is at `radius` from the
    /// center.
    pub fn new(radius: f32, tube: f32) -> Self {
        Self {
            radius,
            tube,
            resolution: RESOLUTION,
            fill: Fill::of_mesh(),
            checkerboard: None,
        }
    }
}

round_solid!(
    Torus(radius, tube),
    |(radius, tube): (f32, f32), j: usize, n: usize| {
        let (sin, cos) = (TAU * j as f32 / n as f32).sin_cos();
        (radius + tube * cos, tube * sin)
    },
    |_| (0, 0)
);

/// A cylinder around [`OUT`](crate::math::consts::OUT), closed and centered at the origin.
///
/// It is the [`Surface`](struct@Surface) where `u` goes around it from
/// [`RIGHT`](crate::math::consts::RIGHT), and `v` from the middle of its base to that of its top.
/// The first two rows of cells are the base and its edge, and so are the last two for the top. The
/// edges are sharp. With fewer than 5 rows it has no base and no top.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let can = Cylinder(1.0, 3.0).fill(RED, 1.0).build();
/// assert!((can.length_over_dim(2) - 3.0).abs() < 1e-5);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Cylinder {
    /// Its radius.
    pub radius: f32,
    /// Its height.
    pub height: f32,
    resolution: (usize, usize),
    fill: Fill,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    checkerboard: Option<[Color; 2]>,
}

impl Cylinder {
    /// Creates one with this radius and height.
    pub fn new(radius: f32, height: f32) -> Self {
        Self {
            radius,
            height,
            resolution: RESOLUTION,
            fill: Fill::of_mesh(),
            checkerboard: None,
        }
    }
}

/// How far along a side of `n` rows, after `before` rows and before `after`, is the row `j`,
/// from `0` to `1`.
fn along(j: usize, n: usize, before: usize, after: usize) -> f32 {
    let rows = n - before - after;
    j.saturating_sub(before).min(rows) as f32 / rows as f32
}

/// How many of the `n` rows of a cylinder each of its caps has.
fn caps(n: usize) -> usize {
    if n < 5 { 0 } else { 2 }
}

round_solid!(
    Cylinder(radius, height),
    |(radius, height): (f32, f32), j: usize, n: usize| {
        let caps = caps(n);
        let is_middle = caps > 0 && (j == 0 || j == n);
        let far = if is_middle { 0.0 } else { radius };
        (far, height * (along(j, n, caps, caps) - 0.5))
    },
    |n| (caps(n), caps(n))
);

/// A cone around [`OUT`](crate::math::consts::OUT), closed and centered at the origin, with its tip
/// at the top.
///
/// It is the [`Surface`](struct@Surface) where `u` goes around it from
/// [`RIGHT`](crate::math::consts::RIGHT), and `v` from the middle of its base to the tip. The first
/// two rows of cells are the base and its edge, which is sharp. With fewer than 3 rows it has no
/// base.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let cone = Cone(1.0, 2.0).fill(YELLOW, 1.0).build();
/// assert!((cone.edge(OUT).z - 1.0).abs() < 1e-5);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Cone {
    /// The radius of its base.
    pub radius: f32,
    /// Its height.
    pub height: f32,
    resolution: (usize, usize),
    fill: Fill,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    checkerboard: Option<[Color; 2]>,
}

impl Cone {
    /// Creates one with this radius of its base and this height.
    pub fn new(radius: f32, height: f32) -> Self {
        Self {
            radius,
            height,
            resolution: RESOLUTION,
            fill: Fill::of_mesh(),
            checkerboard: None,
        }
    }
}

/// How many of the `n` rows of a cone its base has.
fn base(n: usize) -> usize {
    if n < 3 { 0 } else { 2 }
}

round_solid!(
    Cone(radius, height),
    |(radius, height): (f32, f32), j: usize, n: usize| {
        let base = base(n);
        let up = along(j, n, base, 0);
        let is_middle = base > 0 && j == 0;
        let far = if is_middle { 0.0 } else { radius * (1.0 - up) };
        (far, height * (up - 0.5))
    },
    |n| (base(n), 0)
);

/// A cube centered at the origin, with its sides along the axes.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let cube = Cube(2.0).fill(GREEN, 1.0).build();
/// assert_eq!(cube.center(), ORIGIN);
/// assert_eq!(cube.length_over_dim(2), 2.0);
/// ```
#[must_use = "it does nothing until it is added to a scene"]
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Cube {
    /// How long its sides are.
    pub side: f32,
    fill: Fill,
}

impl Cube {
    /// Creates one with sides this long.
    pub fn new(side: f32) -> Self {
        Self {
            side,
            fill: Fill::of_mesh(),
        }
    }

    /// Sets the paint and its opacity ([`BLUE`](crate::math::consts::BLUE) and opaque by
    /// default). See [`Surface::fill`].
    #[track_caller]
    pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
        (self.fill.paint, self.fill.opacity) = (paint.into_paint(), opacity);
        self
    }

    /// Sets how much it shines. See [`Surface::shine`].
    pub fn shine(mut self, shine: f32) -> Self {
        self.fill.shine = shine;
        self
    }

    /// Builds the item.
    pub fn build(self) -> VItem {
        let half = self.side / 2.0;
        let mut points = Vec::with_capacity(24);
        let mut triangles = Vec::with_capacity(12);
        // each face has its own corners, for its edges to be sharp
        for out in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
            let right = Vec3::new(out.y, out.z, out.x);
            let up = out.cross(right);
            let first = points.len() as u32;
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            points.extend(corners.map(|(x, y)| (out + right * x + up * y) * half));
            triangles.extend([[0, 1, 2], [0, 2, 3]].map(|t| t.map(|i| first + i)));
        }
        // each face has all of the image, which stands on those of the sides
        let places = (0..points.len()).map(|i| {
            let out = points[i / 4 * 4..][..4]
                .iter()
                .sum::<Vec3>()
                .normalize_or_zero();
            let up = if out.z.abs() > 0.5 { Vec3::Y } else { Vec3::Z };
            let part = |axis: Vec3| if points[i].dot(axis) > 0.0 { 1.0 } else { 0.0 };
            (part(up.cross(out)), 1.0 - part(up))
        });
        let places = Places::Each(places.collect());
        let topology = MeshTopology::joined_at(points.len(), triangles, Vec::new()).closed();
        let topology = topology.with_places(places);
        VItem {
            fill: self.fill,
            ..VItem::mesh(points, topology)
        }
    }
}

into_vitem!(saved: Torus, Cylinder, Cone, Cube);

#[cfg(feature = "files")]
object!(Torus, Cylinder, Cone, Cube);

crate::short::short! {
    Torus (radius: f32, tube: f32) -> Torus;
    Cylinder (radius: f32, height: f32) -> Cylinder;
    Cone (radius: f32, height: f32) -> Cone;
    Cube (side: f32) -> Cube;
}
