//! How the round world becomes flat.

use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, SQRT_2};

/// How the world is drawn. The angles are in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Projection {
    /// A degree is as long everywhere, up and to the side.
    Equirectangular,
    /// Keeps the angles, and makes what is near the poles far too large. It ends at 84 degrees.
    Mercator,
    /// Keeps the areas, and stretches the shapes.
    GallPeters,
    /// Keeps the areas, in an oval.
    Mollweide,
    /// Keeps nothing, and looks right.
    Robinson,
    /// A globe seen from far away, with the longitude and the latitude that are in the middle.
    Globe(f32, f32),
    /// All the distances from the point in the middle, with this longitude and latitude, are right. It
    /// ends 170 degrees away from it.
    Azimuthal(f32, f32),
}

/// A place, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub lon: f64,
    pub lat: f64,
}

impl Spot {
    /// From degrees.
    pub fn new(lon: f64, lat: f64) -> Self {
        Self {
            lon: lon.to_radians(),
            lat: lat.to_radians(),
        }
    }

    pub fn degrees((lon, lat): (f32, f32)) -> Self {
        Self::new(lon.into(), lat.into())
    }

    /// The way up from there: a point of a sphere of radius 1.
    pub fn up(self) -> DVec3 {
        let (sin, cos) = self.lon.sin_cos();
        DVec3::new(self.lat.cos() * cos, self.lat.cos() * sin, self.lat.sin())
    }

    pub fn of(up: DVec3) -> Self {
        Self {
            lon: up.y.atan2(up.x),
            lat: up.z.atan2(up.x.hypot(up.y)),
        }
    }
}

/// Where Mercator ends.
const EDGE: f64 = 84.0 * PI / 180.0;

/// How far from the middle an azimuthal map ends.
const FAR: f64 = 170.0 * PI / 180.0;

/// How far apart is what is behind the globe, when it opens.
const BEHIND: f64 = 0.6;

/// The radius of what is round, and how wide and high is a flat map at most.
const RADIUS: f64 = 3.2;
const ROOM: DVec2 = DVec2::new(12.6, 6.6);

/// Robinson's table: how long and how high is the parallel of each 5 degrees.
const ROBINSON: [(f64, f64); 19] = [
    (1.0, 0.0),
    (0.9986, 0.062),
    (0.9954, 0.124),
    (0.99, 0.186),
    (0.9822, 0.248),
    (0.973, 0.31),
    (0.96, 0.372),
    (0.9427, 0.434),
    (0.9216, 0.4958),
    (0.8962, 0.5571),
    (0.8679, 0.6176),
    (0.835, 0.6769),
    (0.7986, 0.7346),
    (0.7597, 0.7903),
    (0.7186, 0.8435),
    (0.6732, 0.8936),
    (0.6213, 0.9394),
    (0.5722, 0.9761),
    (0.5322, 1.0),
];

impl Projection {
    /// The middle of what is round.
    fn middle(self) -> Option<(f64, f64)> {
        match self {
            Self::Globe(lon, lat) | Self::Azimuthal(lon, lat) => Some((lon.into(), lat.into())),
            _ => None,
        }
    }

    /// Where a flat map has a place, with a sphere of radius 1.
    fn flat(self, p: Spot) -> DVec2 {
        let Spot { lon, lat } = p;
        match self {
            Self::Mercator => DVec2::new(lon, lat.clamp(-EDGE, EDGE).sin().atanh()),
            Self::GallPeters => DVec2::new(lon * FRAC_1_SQRT_2, lat.sin() * SQRT_2),
            Self::Mollweide => {
                // 2 t + sin 2t = pi sin(lat)
                let to = PI * lat.sin();
                let mut t = if lat.abs() > 1.5 { lat } else { lat * 0.8 };
                for _ in 0..30 {
                    let slope = 2.0 + 2.0 * (2.0 * t).cos();
                    if slope < 1e-9 {
                        break;
                    }
                    let step = (2.0 * t + (2.0 * t).sin() - to) / slope;
                    t = (t - step).clamp(-FRAC_PI_2, FRAC_PI_2);
                    if step.abs() < 1e-10 {
                        break;
                    }
                }
                DVec2::new(2.0 * SQRT_2 / PI * lon * t.cos(), SQRT_2 * t.sin())
            }
            Self::Robinson => {
                let row = (lat.abs().to_degrees() / 5.0).min(17.999_999);
                let (i, t) = (row as usize, row.fract());
                // through the four rows around it, as the table is a smooth curve
                let at = |i: isize| match i {
                    ..0 => (ROBINSON[(-i) as usize].0, -ROBINSON[(-i) as usize].1),
                    19.. => {
                        let (a, b) = (ROBINSON[18], ROBINSON[17]);
                        (2.0 * a.0 - b.0, 2.0 * a.1 - b.1)
                    }
                    _ => ROBINSON[i as usize],
                };
                let four = [-1, 0, 1, 2].map(|k| at(i as isize + k));
                let curve = |v: [f64; 4]| {
                    let [a, b, c, d] = v;
                    let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a);
                    b + 0.5 * t * (c - a + t * bend)
                };
                let (long, high) = (curve(four.map(|p| p.0)), curve(four.map(|p| p.1)));
                DVec2::new(0.8487 * long * lon, 1.3523 * high * lat.signum())
            }
            _ => DVec2::new(lon, lat),
        }
    }

    /// How large it is drawn, so that it has room.
    fn scale(self) -> f64 {
        let half = DVec2::new(
            self.flat(Spot { lon: PI, lat: 0.0 }).x,
            self.flat(Spot {
                lon: 0.0,
                lat: FRAC_PI_2,
            })
            .y,
        );
        (ROOM / (half * 2.0)).min_element()
    }
}

/// How the world is drawn at an instant, which may be between two projections.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Form {
    /// The flat map of the first one, which has become the second one by this part.
    Flat(Projection, Projection, f64),
    /// With its middle, and whether it is a globe, 0, or an azimuthal map, 1.
    Round(Spot, f64),
    /// What is round and has its middle at no longitude and no latitude, with which it is as in
    /// `Round`, and the flat map that it has become by this part.
    Open(f64, Projection, f64),
}

impl Form {
    pub fn still(p: Projection) -> Self {
        match p.middle() {
            Some((lon, lat)) => Self::Round(Spot::new(lon, lat), p.kind()),
            None => Self::Flat(p, p, 0.0),
        }
    }

    /// Between two of them, from 0 to 1.
    pub fn between(from: Projection, to: Projection, a: f64) -> Self {
        if a <= 0.0 {
            return Self::still(from);
        }
        if a >= 1.0 {
            return Self::still(to);
        }
        match (from.middle(), to.middle()) {
            (None, None) => Self::Flat(from, to, a),
            (Some((x, y)), Some((u, v))) => {
                let kind = from.kind() + (to.kind() - from.kind()) * a;
                Self::Round(Spot::new(x + (u - x) * a, y + (v - y) * a), kind)
            }
            (None, Some(_)) => Self::between(to, from, 1.0 - a),
            (Some((lon, lat)), None) => {
                // the shortest way, first to have its middle at 0, 0 and then to open
                let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
                let share = 0.45 * (lon.abs().max(lat.abs()) / 45.0).min(1.0);
                if a < share {
                    let left = 1.0 - smooth(a / share);
                    Self::Round(Spot::new(lon * left, lat * left), from.kind())
                } else {
                    Self::Open(from.kind(), to, smooth((a - share) / (1.0 - share)))
                }
            }
        }
    }

    /// The part of the sphere that is seen, with its middle and how far it goes, unless it is all.
    pub fn cap(&self) -> Option<(DVec3, f64)> {
        let ends = |kind: f64| FRAC_PI_2 + (FAR - FRAC_PI_2) * kind;
        match self {
            Self::Flat(..) => None,
            Self::Round(middle, kind) => Some((middle.up(), ends(*kind))),
            Self::Open(kind, _, a) => Some((DVec3::X, ends(*kind) + (PI - ends(*kind)) * a)),
        }
    }

    /// Where a place is drawn.
    pub fn at(&self, p: Spot) -> DVec2 {
        match self {
            Self::Flat(from, to, a) => {
                let first = from.flat(p) * from.scale();
                if *a == 0.0 {
                    return first;
                }
                first.lerp(to.flat(p) * to.scale(), *a)
            }
            Self::Round(middle, kind) => round(p, *middle, *kind),
            Self::Open(kind, to, a) => {
                let first = round(p, Spot { lon: 0.0, lat: 0.0 }, *kind);
                first.lerp(to.flat(p) * to.scale(), *a)
            }
        }
    }

    /// The outline of all that is seen, counterclockwise.
    pub fn edge(&self) -> Vec<DVec2> {
        const N: usize = 90;
        let part = |i: usize, n: usize| i as f64 / n as f64;
        match self {
            Self::Round(middle, kind) => {
                let far = self.cap().map_or(PI, |c| c.1);
                let north = Spot {
                    lon: middle.lon,
                    lat: middle.lat - far,
                };
                let radius = round(Spot::of(north.up()), *middle, *kind).length();
                let turn = |i| DVec2::from_angle(2.0 * PI * part(i, 2 * N)) * radius;
                (0..2 * N).map(turn).collect()
            }
            _ => {
                let far = self.cap().map_or(PI, |c| c.1);
                let top = far.min(FRAC_PI_2);
                // how far to the side goes what is seen, at each latitude
                let side = |lat: f64| {
                    if far >= PI {
                        PI
                    } else {
                        (far.cos() / lat.cos().max(1e-9)).clamp(-1.0, 1.0).acos()
                    }
                };
                // closer together near the poles, where it bends most
                let lat = |i| -top * (PI * part(i, 2 * N)).cos();
                let mut out: Vec<Spot> = Vec::with_capacity(5 * N);
                out.extend((0..=2 * N).map(lat).map(|lat| Spot {
                    lon: side(lat),
                    lat,
                }));
                let above = side(top);
                out.extend((1..N).map(|i| Spot {
                    lon: above * (1.0 - 2.0 * part(i, N)),
                    lat: top,
                }));
                out.extend((0..=2 * N).rev().map(lat).map(|lat| Spot {
                    lon: -side(lat),
                    lat,
                }));
                out.extend((1..N).map(|i| Spot {
                    lon: above * (2.0 * part(i, N) - 1.0),
                    lat: -top,
                }));
                out.into_iter().map(|p| self.at(p)).collect()
            }
        }
    }
}

impl Projection {
    /// Whether it is a globe, 0, or an azimuthal map, 1.
    fn kind(self) -> f64 {
        f64::from(u8::from(matches!(self, Self::Azimuthal(..))))
    }
}

fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Where a place is in what is round, with a middle.
fn round(p: Spot, middle: Spot, kind: f64) -> DVec2 {
    let (sin, cos) = (p.lon - middle.lon).sin_cos();
    let (up, out) = p.lat.sin_cos();
    let (above, level) = middle.lat.sin_cos();
    let side = DVec2::new(out * sin, level * up - above * out * cos);
    let deep = above * up + level * out * cos;
    let away = side.length().atan2(deep);
    // what is behind the globe goes on from its edge, for when it opens
    let globe = if deep >= 0.0 {
        side.length()
    } else {
        1.0 + (away - FRAC_PI_2) * BEHIND
    };
    let far = globe + (away / FAR - globe) * kind;
    side.normalize_or_zero() * (far * RADIUS)
}
