//! The outlines of the items as lyon takes them, and the vertices.

use crate::project::Outline;
use crate::stroke_aa;
use crate::view::View;
use fernim_core::item::{Cap, Join, VItem};
use glam::Vec3;
use lyon::geom::CubicBezierSegment;
use lyon::geom::euclid::{Point2D, UnknownUnit};
use lyon::math::Point;
use lyon::path::{self, Path};
use std::sync::OnceLock;

/// Converts an sRGB channel in `[0, 1]` to linear light with the standard
/// piecewise curve. The shader does the same with the colors of a gradient.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a linear-light channel in `[0, 1]` to sRGB with the standard
/// piecewise curve. The inverse of [`srgb_to_linear`]; used when reading
/// pixels back and in the smaller levels of an image.
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Linear value of every sRGB-encoded byte.
pub(crate) fn decode_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0)))
}

/// The sRGB-encoded byte of a linear value, clamped to `[0, 1]`. It takes it from a table,
/// where the nearest two bytes are 20 places apart: what [`decode_table`] gives goes back
/// to the same byte.
pub(crate) fn encode(linear: f32) -> u8 {
    const LAST: f32 = 65535.0;
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let byte = |i: u16| (linear_to_srgb(f32::from(i) / LAST) * 255.0).round() as u8;
        (0..=u16::MAX).map(byte).collect()
    });
    table[usize::from(rounded(linear * LAST))]
}

/// `x.round() as u16`, which is a call to a function for each number in many processors.
#[inline]
fn rounded(x: f32) -> u16 {
    let whole = x as u16;
    if x - f32::from(whole) >= 0.5 {
        whole.saturating_add(1)
    } else {
        whole
    }
}

/// A vertex of what is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vertex {
    /// `x` and `y` in frame units, the depth, from `0` far away to `1` next to the
    /// camera, and the divisor `w` of the perspective, which is `1` without it.
    /// The GPU gets them multiplied by `w`.
    pub pos: [f32; 4],
    /// Linear RGB premultiplied by alpha (`rgb·a, a`), where `a` is the
    /// item's effective alpha. With a gradient, `(0, 0, 0, a)`, where `a`
    /// multiplies the alpha of its stops.
    pub color: [f32; 4],
    /// Edge antialiasing coordinates `[d, hw]`. Fills have `[0.0, -1.0]`: a
    /// negative `hw` means no antialiasing, coverage 1. Strokes have the
    /// signed distance `d` from the centerline in px (0 on it) and the half
    /// width `hw` in px of the stroke as drawn; the fragment shader's
    /// coverage is `clamp(hw + 0.5 - |d|, 0, 1)`.
    pub aa: [f32; 2],
    /// Position in the gradient: `0` is its start and `1` its end, and it may
    /// be out of them. `0` without a gradient.
    pub t: f32,
    /// The gradient: index of its first stop in `DrawList::stops` and how
    /// many it has. `[0, 0]` without one. All the vertices of a triangle have
    /// the same.
    pub stops: [u32; 2],
}

impl Vertex {
    /// Size in bytes of one vertex as written by `DrawList::write_vertex_bytes`:
    /// position 16, color 16, aa 8, t 4, stops 8.
    pub const STRIDE: usize = 52;

    /// What the GPU gets, in the order of its fields.
    pub fn words(&self) -> [u32; Self::STRIDE / 4] {
        let f = f32::to_bits;
        let Self {
            pos: [x, y, z, w],
            color: [r, g, b, a],
            aa: [d, hw],
            t,
            stops: [first, count],
        } = *self;
        [
            f(x),
            f(y),
            f(z),
            f(w),
            f(r),
            f(g),
            f(b),
            f(a),
            f(d),
            f(hw),
            f(t),
            first,
            count,
        ]
    }
}

/// How a subpath ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ends {
    Open,
    /// Within [`CLOSE`] of its start.
    Closed,
    /// All of it is within [`CLOSE`] of its start, so it is taken for a point.
    Point,
}

/// Points nearer than this, in frame units, are the same.
pub(crate) const CLOSE: f32 = 1e-3;

/// Takes the outline of an item. `s` says where each point is, counted in
/// curves from the start of the item, and `span` where a curve starts and ends.
pub(crate) trait Sink {
    fn begin(&mut self, at: Point, s: f32, ends: Ends);
    fn line_to(&mut self, to: Point, s: f32);
    fn curve_to(&mut self, ctrl1: Point, ctrl2: Point, to: Point, span: [f32; 2]);
    fn end(&mut self, closed: bool);
}

impl Sink for path::Builder {
    fn begin(&mut self, at: Point, _: f32, _: Ends) {
        path::Builder::begin(self, at);
    }

    fn line_to(&mut self, to: Point, _: f32) {
        path::Builder::line_to(self, to);
    }

    fn curve_to(&mut self, ctrl1: Point, ctrl2: Point, to: Point, _: [f32; 2]) {
        self.cubic_bezier_to(ctrl1, ctrl2, to);
    }

    fn end(&mut self, closed: bool) {
        path::Builder::end(self, closed);
    }
}

/// Paths are exact up to this far from the center of the view along each axis,
/// in frame units. The view does not reach 10.
pub(crate) const NEAR: f64 = 1000.0;
/// And no point of a path is farther than this.
pub(crate) const FAR: f64 = 2.0 * NEAR;

/// Adds a curve to `out`, whose last point is `far_point(curve.from)`. `span` is
/// where the curve starts and ends.
///
/// The pieces that lyon flattens a curve into grow with the square root of its
/// size: next to a pole there would be millions, all out of the view. So a
/// curve that goes far is split. The parts that come near stay curves, and each
/// of the others becomes a line on the same side of the view, which leaves the
/// fill of what is seen as it was. There are few parts: only one that goes from
/// `NEAR` to beyond `FAR` is split again.
fn add_curve(out: &mut impl Sink, curve: CubicBezierSegment<f64>, span: [f32; 2]) {
    let hull = curve.fast_bounding_box();
    let (lo, hi) = (hull.min, hull.max);
    if lo.x.min(lo.y) >= -FAR && hi.x.max(hi.y) <= FAR {
        out.curve_to(
            curve.ctrl1.to_f32(),
            curve.ctrl2.to_f32(),
            curve.to.to_f32(),
            span,
        );
    } else if lo.x.max(lo.y) >= NEAR || hi.x.min(hi.y) <= -NEAR {
        let (from, to) = (far_point(curve.from), far_point(curve.to));
        if from != to {
            out.line_to(to, span[1]);
        }
    } else {
        let (first, second) = curve.split(0.5);
        let middle = (span[0] + span[1]) / 2.0;
        add_curve(out, first, [span[0], middle]);
        add_curve(out, second, [middle, span[1]]);
    }
}

/// The point nearest to `p` that is not beyond [`FAR`].
fn far_point(p: Point2D<f64, UnknownUnit>) -> Point {
    let in_box = |v: f64| v.clamp(-FAR, FAR);
    Point2D::new(in_box(p.x), in_box(p.y)).to_f32()
}

/// Builds the lyon path of an outline.
pub(crate) fn to_path(outline: &Outline) -> Path {
    let mut builder = Path::builder();
    trace(outline, false, &mut builder);
    builder.build()
}

/// The path for the fill of an outline, if it cannot be that of the stroke.
///
/// The fill of an open subpath is closed by a straight edge. If it ends far, so
/// that its end is moved, the direction of that edge would change, and with it
/// what is filled in the view. So the edge is added to the path here.
pub(crate) fn far_fill_path(outline: &Outline) -> Option<Path> {
    let is_far = |p: Vec3| p.x.abs().max(p.y.abs()) > FAR as f32;
    let ends_far = outline.subpaths.iter().any(|(range, _)| {
        let pts = &outline.points[range.clone()];
        pts.first().is_some_and(|p| is_far(*p)) || pts.last().is_some_and(|p| is_far(*p))
    });
    ends_far.then(|| {
        let mut builder = Path::builder();
        trace(outline, true, &mut builder);
        builder.build()
    })
}

/// Sends `outline` to `out`, with a line from the end to the start of each open
/// subpath if `with_chords`.
pub(crate) fn trace(outline: &Outline, with_chords: bool, out: &mut impl Sink) {
    let at = |p: Vec3| Point2D::new(f64::from(p.x), f64::from(p.y));
    let span = |i: usize| match outline.spans.get(i) {
        Some(span) => *span,
        None => [i as f32, (i + 1) as f32],
    };
    for (range, closed) in &outline.subpaths {
        let first = range.start / 4;
        let pts = &outline.points[range.clone()];
        let n_curves = pts.len() / 4;
        if n_curves == 0 {
            continue;
        }
        let last = pts[n_curves * 4 - 1];
        let ends = if !closed {
            Ends::Open
        } else if pts.iter().all(|p| p.distance(pts[0]) < CLOSE) {
            Ends::Point
        } else {
            Ends::Closed
        };
        out.begin(far_point(at(pts[0])), span(first)[0], ends);
        for (i, c) in pts.chunks_exact(4).enumerate() {
            let curve = CubicBezierSegment {
                from: at(c[0]),
                ctrl1: at(c[1]),
                ctrl2: at(c[2]),
                to: at(c[3]),
            };
            add_curve(out, curve, span(first + i));
        }
        if with_chords && !closed {
            let (from, to) = (at(last), at(pts[0]));
            let chord = CubicBezierSegment {
                from,
                ctrl1: from.lerp(to, 1.0 / 3.0),
                ctrl2: from.lerp(to, 2.0 / 3.0),
                to,
            };
            let [_, end] = span(first + n_curves - 1);
            add_curve(out, chord, [end, end]);
        }
        out.end(*closed);
    }
}

/// Width in px of a stroke as drawn, and the factor for its alpha.
///
/// The true width is `stroke_frame_width / px_size`. A stroke thinner than
/// 1 px is drawn 1 px wide with its alpha scaled by its true width, so it
/// fades instead of vanishing between pixel centers.
pub(crate) fn stroke_px(view: &View, stroke_width: f32) -> (f32, f32) {
    let w = view.stroke_frame_width(stroke_width) / view.px_size();
    (w.max(1.0), w.min(1.0))
}

/// How far the stroke of an item goes from its path, in frame units: half the
/// tessellated width (the drawn width plus 1 px of antialiasing margin), and the
/// farthest that its corners and its ends go. Both are `0` without a stroke.
pub(crate) fn overreach(item: &VItem, view: &View) -> (f32, f32) {
    if !item.has_stroke() {
        return (0.0, 0.0);
    }
    let half = (stroke_px(view, item.stroke.width).0 + 1.0) / 2.0 * view.px_size();
    let most = match (item.stroke.join, item.stroke.cap) {
        (Join::Miter, _) => stroke_aa::MITER_LIMIT,
        (_, Cap::Square) => std::f32::consts::SQRT_2,
        _ => 1.0,
    };
    (half, half * most)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::from_the_front;
    use fernim_core::prelude::*;
    use lyon::path::Event;

    /// Every point of the path and how many events it has. Nothing here
    /// tessellates: without the guard that could take all the memory.
    fn points_of(path: &Path) -> (Vec<Vec2>, usize) {
        let mut out = Vec::new();
        for e in path.iter() {
            let mut push = |p: lyon::math::Point| out.push(Vec2::new(p.x, p.y));
            match e {
                Event::Begin { at } => push(at),
                Event::Line { to, .. } => push(to),
                Event::Cubic {
                    ctrl1, ctrl2, to, ..
                } => [ctrl1, ctrl2, to].into_iter().for_each(push),
                _ => {}
            }
        }
        (out, path.iter().count())
    }

    fn poles() -> [VItem; 4] {
        let axes = Axes::new();
        [
            axes.area(|x| 1.0 / (x * x), 0.0..=1.0).into(),
            axes.area(|x| 1.0 / x, 0.0..=1.0).into(),
            axes.plot(|x| 1.0 / (x * x)).domain(0.0..=1.0).into(),
            axes.plot(|x| 1.0 / x).discontinuities([0.0]).into(),
        ]
    }

    #[test]
    fn it_rounds_as_any_other() {
        let near = |i: u32| {
            let x = i as f32 / 2.0;
            [x.next_down(), x, x.next_up(), x + 0.3]
        };
        for x in (0..=131_072).flat_map(near).chain([-1.0, f32::NAN, 1e9]) {
            assert_eq!(rounded(x), x.round() as u16, "{x}");
        }
    }

    #[test]
    fn far_points_are_brought_to_the_edge_of_a_box() {
        for v in poles() {
            assert!(v.height() > 1e4);
            let (points, events) = points_of(&to_path(&from_the_front(&v)));
            assert!(points.iter().all(|p| p.abs().max_element() <= FAR as f32));
            assert!(events < 2 * v.points.len() / 4 + 200, "{events} events");
        }
        // any finite point
        let huge = Line::new(Vec3::splat(-f32::MAX), Vec3::splat(f32::MAX)).build();
        let (points, events) = points_of(&to_path(&from_the_front(&huge)));
        assert!(points.iter().all(|p| p.abs().max_element() <= FAR as f32));
        assert!(events < 1000);
    }

    #[test]
    fn curves_that_are_near_are_not_touched() {
        let v = Circle::new(0.9 * FAR as f32).build();
        let (points, _) = points_of(&to_path(&from_the_front(&v)));
        let own = v
            .points
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || i % 4 > 0);
        let own: Vec<Vec2> = own.map(|(_, p)| p.truncate()).collect();
        assert_eq!(points, own);
    }

    #[test]
    fn a_huge_circle_keeps_its_curvature_in_view() {
        let r = 1e6;
        let mut v = Circle::new(r).build();
        v.root_mut().shift(Vec3::new(0.0, -r, 0.0));
        // the top of the circle is at the origin
        let path = to_path(&from_the_front(&v));
        let mut near = 0;
        for e in path.iter() {
            if let Event::Cubic {
                from,
                ctrl1,
                ctrl2,
                to,
            } = e
            {
                let c = lyon::geom::CubicBezierSegment {
                    from,
                    ctrl1,
                    ctrl2,
                    to,
                };
                for i in 0..=100 {
                    let p = c.sample(i as f32 / 100.0);
                    if p.x.abs() < 100.0 {
                        near += 1;
                        // f32 gives 0.06 at a million
                        assert!((p.y + p.x * p.x / (2.0 * r)).abs() < 0.1, "{p:?}");
                    }
                }
            }
        }
        assert!(near > 10);
    }
}
