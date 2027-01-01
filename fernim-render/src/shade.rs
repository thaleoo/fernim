//! The colors of the vertices of an item, from its paint.

use crate::project::Spot;
use crate::tess::{Vertex, srgb_to_linear};
use fernim_core::item::Paint;
use fernim_core::math::color::Color;
use fernim_core::math::consts::TRANSPARENT;
use glam::{DVec3, Vec3};
use lyon::math::Point;

/// A color of a gradient and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GradientStop {
    /// sRGB, not premultiplied: gradients are blended like this, and the
    /// shader converts the result.
    pub color: [f32; 4],
    /// Position, in `[0, 1]`. Those of a gradient are in order.
    pub at: f32,
}

impl GradientStop {
    /// Size in bytes of a stop as written by `DrawList::write_stop_bytes`: color
    /// 16, position 4 and 12 of padding, which WGSL asks for.
    pub const STRIDE: usize = 32;

    /// What the GPU gets, in the order of its fields, with the padding.
    pub fn words(&self) -> [u32; Self::STRIDE / 4] {
        let f = f32::to_bits;
        let Self {
            color: [r, g, b, a],
            at,
        } = *self;
        [f(r), f(g), f(b), f(a), f(at), 0, 0, 0]
    }
}

/// Stops of a list and what multiplies their alpha.
#[derive(Clone, Copy)]
pub(crate) struct Gradient {
    /// Index of the first stop and how many there are.
    pub stops: [u32; 2],
    alpha: f32,
}

/// A gradient across space. The position in it of a point `p` in the space of the camera
/// is `(p - from) · slope`.
#[derive(Clone, Copy)]
pub(crate) struct Ramp {
    from: DVec3,
    slope: DVec3,
    pub gradient: Gradient,
}

impl Ramp {
    pub fn t(&self, p: DVec3) -> f32 {
        (p - self.from).dot(self.slope).clamp(-MAX_T, MAX_T) as f32
    }
}

/// The colors of a region.
#[derive(Clone, Copy)]
pub(crate) enum Region {
    /// As it is in the paint.
    Solid(Color),
    Linear(Ramp),
}

/// The colors of a region filled with `paint`, whose alpha is multiplied by `alpha`, in
/// `[0, 1]`. The stops of a gradient go to `stops`.
///
/// `paint` must be [finite](finite_paint). `line` is where a linear gradient starts and
/// how far its end is from there, in the space of the camera.
pub(crate) fn region(
    paint: &Paint,
    line: Option<(DVec3, DVec3)>,
    alpha: f32,
    stops: &mut Vec<GradientStop>,
) -> Region {
    let Some((from, length)) = line else {
        return Region::Solid(paint.color());
    };
    let Paint::Linear { stops: own, .. } = in_order(paint) else {
        return Region::Solid(TRANSPARENT);
    };
    if own.len() == 1 || length.length() < MIN_LENGTH {
        return Region::Solid(own[own.len() - 1].1);
    }
    Region::Linear(Ramp {
        from,
        slope: length / length.length_squared(),
        gradient: Gradient::new(own.iter().copied(), alpha, stops),
    })
}

/// What gives the color to each vertex.
#[derive(Clone, Copy)]
pub(crate) enum Shade {
    /// Premultiplied linear color, the same everywhere.
    Solid([f32; 4]),
    Linear(Ramp),
    /// It is the fraction of the `curves` of the stroke that are before.
    Along {
        curves: f32,
        gradient: Gradient,
    },
}

/// A gradient with the ends closer than this, in frame units, is a color.
const MIN_LENGTH: f64 = 1e-6;
/// The position in a gradient of what is outside of it goes up to here, so that
/// it is always finite.
const MAX_T: f64 = 1e18;

/// Vertex color for an sRGB `c` drawn with effective `alpha`: each channel
/// clamped to `[0, 1]`, converted to linear light and premultiplied by
/// `alpha`, which must already be in `[0, 1]`.
pub(crate) fn linear_color(c: Color, alpha: f32) -> [f32; 4] {
    let ch = |v: f32| srgb_to_linear(v.clamp(0.0, 1.0)) * alpha;
    [ch(c.0), ch(c.1), ch(c.2), alpha]
}

fn is_finite(c: Color) -> bool {
    c.to_array().iter().all(|v| v.is_finite())
}

/// Whether every color and point of `paint` is finite.
pub(crate) fn finite_paint(paint: &Paint) -> bool {
    match paint {
        Paint::Solid(c) => is_finite(*c),
        Paint::Linear { from, to, stops } => {
            from.is_finite() && to.is_finite() && stops.iter().all(|s| is_finite(s.1))
        }
        Paint::PerPoint(colors) => colors.iter().all(|c| is_finite(*c)),
        Paint::Along(stops) => stops.iter().all(|s| is_finite(s.1)),
        Paint::Image(picture) => {
            let layers = picture.layers().iter();
            let mut numbers = layers.flat_map(|l| [l.part, l.alpha]);
            let rest = picture.color();
            numbers.all(f32::is_finite)
                && rest.is_none_or(|(paint, part)| part.is_finite() && finite_paint(paint))
        }
        _ => false,
    }
}

impl Shade {
    /// The shade of a region: see [`region`].
    pub fn fill(
        paint: &Paint,
        line: Option<(DVec3, DVec3)>,
        alpha: f32,
        stops: &mut Vec<GradientStop>,
    ) -> Self {
        match region(paint, line, alpha, stops) {
            Region::Solid(c) => Self::Solid(linear_color(c, c.3.clamp(0.0, 1.0) * alpha)),
            Region::Linear(ramp) => Self::Linear(ramp),
        }
    }

    /// The shade of a stroke of `curves` curves: see [`Shade::fill`].
    pub fn stroke(
        paint: &Paint,
        line: Option<(DVec3, DVec3)>,
        alpha: f32,
        curves: usize,
        stops: &mut Vec<GradientStop>,
    ) -> Self {
        match paint {
            Paint::PerPoint(colors) if colors.len() > 1 => {
                let last = (colors.len() - 1) as f32;
                let own = colors.iter().enumerate();
                let own = own.map(|(i, c)| (i as f32 / last, *c));
                Self::Along {
                    curves: curves as f32,
                    gradient: Gradient::new(own, alpha, stops),
                }
            }
            Paint::Along(own) => match Paint::linear(Vec3::ZERO, Vec3::X, own.iter().copied()) {
                Paint::Linear { stops: own, .. } => Self::Along {
                    curves: curves as f32,
                    gradient: Gradient::new(own.iter().copied(), alpha, stops),
                },
                nothing => Self::fill(&nothing, None, alpha, stops),
            },
            _ => Self::fill(paint, line, alpha, stops),
        }
    }

    /// Whether the color depends on the place along the stroke.
    pub fn runs_along(&self) -> bool {
        matches!(self, Self::Along { .. })
    }

    /// The color, the position in the gradient and its stops, as a [`Vertex`] has them, of
    /// what is at `q` in the space of the camera, `s` curves after the start of the outline.
    pub fn at(&self, q: DVec3, s: f32) -> ([f32; 4], f32, [u32; 2]) {
        match self {
            Self::Solid(color) => (*color, 0.0, [0; 2]),
            Self::Linear(ramp) => {
                let Gradient { stops, alpha } = ramp.gradient;
                ([0.0, 0.0, 0.0, alpha], ramp.t(q), stops)
            }
            Self::Along { curves, gradient } => {
                ([0.0, 0.0, 0.0, gradient.alpha], s / curves, gradient.stops)
            }
        }
    }

    /// A vertex seen at `p` that is at `spot`, `s` curves after the start of the
    /// outline.
    pub fn vertex(&self, p: Point, spot: Spot, s: f32, aa: [f32; 2]) -> Vertex {
        let (color, t, stops) = self.at(spot.at, s);
        Vertex {
            pos: [p.x, p.y, spot.depth, spot.w],
            color,
            aa,
            t,
            stops,
        }
    }
}

/// The same paint with its stops in order, which one made by hand may not have.
fn in_order(paint: &Paint) -> Paint {
    match paint {
        Paint::Linear { from, to, stops } => Paint::linear(*from, *to, stops.iter().copied()),
        _ => paint.clone(),
    }
}

impl Gradient {
    fn new(
        own: impl Iterator<Item = (f32, Color)>,
        alpha: f32,
        stops: &mut Vec<GradientStop>,
    ) -> Self {
        let first = stops.len();
        stops.extend(own.map(|(at, c)| GradientStop {
            color: c.to_array().map(|v| v.clamp(0.0, 1.0)),
            at,
        }));
        Self {
            stops: [first as u32, (stops.len() - first) as u32],
            alpha,
        }
    }
}
