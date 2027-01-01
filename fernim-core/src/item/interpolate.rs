//! Interpolation between items and structural alignment of [`VItem`] trees.

use super::kind::Kind;
use super::placement::{Placement, pivot_between};
use super::rod::lerp_rods;
use super::style::lerp_backdrop;
use super::{Fading, Fill, Paint, VItem};
use crate::math::arc::{ArcStep, check_arc};
use crate::math::bezier::bezier_remap;
use crate::math::color::Color;
use glam::Vec3;

/// Linear interpolation between two values of the same type.
pub trait Interpolate {
    /// Returns the value at `t` (0 gives `self`, 1 gives `other`).
    fn interpolate(&self, other: &Self, t: f32) -> Self;
}

// The radius of dots at `t`, which may be out of `[0, 1]`. It does not go down to zero on
// the way, because without a radius they are nowhere: the item would lose its box.
fn lerp_radius(a: f32, b: f32, t: f32) -> f32 {
    let radius = lerp_f32(a, b, t);
    let is_gone = radius <= 0.0 && radius.is_finite();
    if is_gone && a.max(b) > 0.0 {
        f32::MIN_POSITIVE
    } else {
        radius
    }
}

// Same structure: kind, points, subpaths and child tree, recursively.
pub(crate) fn same_structure(a: &VItem, b: &VItem) -> bool {
    same_points(a, b)
        && a.children.len() == b.children.len()
        && a.children
            .iter()
            .zip(&b.children)
            .all(|(x, y)| same_structure(x, y))
}

// Whether each point of `a` can turn into the one with the same index in `b`.
fn same_points(a: &VItem, b: &VItem) -> bool {
    a.kind.compatible(&b.kind)
        && a.points.len() == b.points.len()
        && a.subpath_starts == b.subpath_starts
}

// At the ends it is exactly one of them, although the other is not finite.
pub(crate) fn lerp_point(a: Vec3, b: Vec3, step: ArcStep) -> Vec3 {
    match step.t {
        0.0 => a,
        1.0 => b,
        _ => step.between(a, b),
    }
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_fill_paint(a: &VItem, b: &VItem, step: ArcStep) -> Paint {
    let (from, to) = (&a.fill.paint, &b.fill.paint);
    if a.kind.is_curves() || step.t == 0.0 || step.t == 1.0 {
        return from.lerp_arc(to, step);
    }
    // each point has its color, and is not somewhere along a stroke
    let count = from.point_colors().max(to.point_colors());
    from.for_points(count).lerp_arc(&to.for_points(count), step)
}

// Colors, widths and the like take `step.t`, and what has a place, the whole step.
fn lerp_tree(a: &VItem, b: &VItem, step: ArcStep) -> VItem {
    let t = step.t;
    let mut out = VItem {
        kind: match &a.kind {
            Kind::Curves => Kind::Curves,
            Kind::Mesh(from) => match &b.kind {
                Kind::Mesh(to) => Kind::Mesh(from.between(to, t)),
                _ => a.kind.clone(),
            },
            Kind::Image(pixels) => Kind::Image(pixels.clone()),
            Kind::Dots { radius } => Kind::Dots {
                radius: match b.kind {
                    Kind::Dots { radius: to } if t == 1.0 => to,
                    Kind::Dots { radius: to } if t != 0.0 => lerp_radius(*radius, to, t),
                    _ => *radius,
                },
            },
            Kind::Glow { factor } => Kind::Glow {
                factor: match b.kind {
                    Kind::Glow { factor: to } => lerp_f32(*factor, to, t),
                    _ => *factor,
                },
            },
            Kind::Light(lamp) => Kind::Light(match &b.kind {
                Kind::Light(to) => lamp.between(to, t),
                _ => *lamp,
            }),
            Kind::Offscreen(own) => Kind::Offscreen(own.clone()),
            Kind::View { camera } => Kind::View {
                camera: match &b.kind {
                    Kind::View { camera: to } if t == 1.0 => *to,
                    Kind::View { camera: to } if t != 0.0 => camera.interpolate(to, t),
                    _ => *camera,
                },
            },
        },
        points: a
            .points
            .iter()
            .zip(&b.points)
            .map(|(p, q)| lerp_point(*p, *q, step))
            .collect(),
        subpath_starts: a.subpath_starts.clone(),
        stroke: a.stroke.lerp(&b.stroke, step),
        fill: Fill {
            paint: lerp_fill_paint(a, b, step),
            opacity: lerp_f32(a.fill.opacity, b.fill.opacity, t),
            rule: if t == 0.0 { a.fill.rule } else { b.fill.rule },
            shine: lerp_f32(a.fill.shine, b.fill.shine, t),
        },
        backdrop: lerp_backdrop(&a.backdrop, &b.backdrop, step),
        z_index: a.z_index,
        marks: if a.marks.len() == b.marks.len() {
            a.marks
                .iter()
                .zip(&b.marks)
                .map(|(p, q)| step.between(*p, *q))
                .collect()
        } else {
            a.marks.clone()
        },
        placement: if t == 0.0 { a.placement } else { b.placement },
        pivot: pivot_between(a, b, step),
        fading: match t {
            0.0 => a.fading,
            1.0 => b.fading,
            _ => Fading::between(a.presence(), b.presence(), t),
        },
        children: a
            .children
            .iter()
            .zip(&b.children)
            .map(|(x, y)| lerp_tree(x, y, step))
            .collect(),
        stand_in: a.stand_in,
        pull: lerp_f32(a.pull, b.pull, t),
        done: None,
        #[cfg(feature = "files")]
        made: None,
    };
    lerp_rods(a, b, step, &mut out);
    out
}

// One of them if they do not have the same structure.
fn lerp_or_snap(a: &VItem, b: &VItem, step: ArcStep) -> VItem {
    if same_structure(a, b) {
        lerp_tree(a, b, step)
    } else if step.t < 1.0 {
        a.clone()
    } else {
        b.clone()
    }
}

impl Interpolate for VItem {
    /// Interpolates points, paints, stroke width and fill opacity, recursing
    /// into children. The cap, the join, the fill rule and the placement are
    /// `self`'s at `t == 0` and `other`'s after; `z_index` is taken from `self`.
    /// A backdrop that only one side has fades in or out.
    /// Marks are interpolated if both sides have the same number, else `self`'s are kept.
    ///
    /// `t` is not clamped: values outside `[0, 1]` extrapolate.
    ///
    /// A point that is not finite in one of the two is not at any `t` between them, so a
    /// hole in a [`Surface`](struct@super::Surface) is there from the start, and goes at the end.
    ///
    /// Precondition: both items have the same number of points of the same
    /// [`Kind`], the same `subpath_starts` and the same children structure (see [`align_vitems`]).
    /// If it does not hold, returns a clone of `self` when `t < 1.0` and of
    /// `other` otherwise.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let a: VItem = Square(2.0).into();
    /// let b = a.clone().shift(RIGHT * 2.0);
    /// assert!((a.interpolate(&b, 0.5).center() - RIGHT).length() < 1e-4);
    /// ```
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        lerp_or_snap(self, other, ArcStep::new(0.0, t))
    }
}

impl VItem {
    /// Like [`Interpolate::interpolate`], but what moves goes along an arc of a circle
    /// of `angle` radians instead of a straight line.
    ///
    /// Each point goes along its own, all of the same angle, and so do the ends of
    /// gradients, the marks and the point from which an item faces the camera. What only
    /// changes its place is not turned on the way, and what ends turned by `angle`
    /// around `OUT` keeps its size. The depth goes in a straight line.
    ///
    /// With a positive angle they turn counterclockwise, so what goes to the right passes
    /// below. With `0` it is the same as `interpolate`. A `t` outside of `[0, 1]` goes on
    /// along the same circle.
    ///
    /// If the two items may not have the same structure, prepare them with
    /// [`align_vitems_arc`] and the same angle.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let [a, b] = [LEFT, RIGHT].map(|at| Square(1.0).shift(at));
    /// let half = a.interpolate_arc(&b, 0.5, PI);
    /// assert!((half.center() - DOWN).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[track_caller]
    pub fn interpolate_arc(&self, other: &VItem, t: f32, angle: f32) -> VItem {
        check_arc(angle);
        lerp_or_snap(self, other, ArcStep::new(angle, t))
    }
}

// Subpaths as lists of curves; an item without curves has no subpaths.
fn subpaths(v: &VItem) -> Vec<Vec<Vec3>> {
    v.subpath_ranges()
        .into_iter()
        .map(|r| v.points[r].to_vec())
        .collect()
}

// Which of the curves of `tgt` has to come first, so that its anchor closest in
// polar angle to `src`'s first anchor is the first one.
fn first_curve(src: &[Vec3], tgt: &[Vec3], n: usize) -> usize {
    // Rotating only makes sense if both subpaths are closed; on an open one it
    // breaks the continuity between curves.
    let closed = |p: &[Vec3]| {
        p.first()
            .zip(p.last())
            .is_some_and(|(f, l)| f.distance(*l) < 1e-4)
    };
    if n == 0 || !closed(src) || !closed(tgt) {
        return 0;
    }
    let centroid = |p: &[Vec3]| (0..n).map(|i| p[i * 4]).sum::<Vec3>() / n as f32;
    let (sc, tc) = (centroid(src), centroid(tgt));
    let d0 = src[0] - sc;
    let angle0 = d0.y.atan2(d0.x);
    let diff = |i: usize| {
        let d = tgt[i * 4] - tc;
        let mut x = d.y.atan2(d.x) - angle0;
        while x > std::f32::consts::PI {
            x -= std::f32::consts::TAU;
        }
        while x < -std::f32::consts::PI {
            x += std::f32::consts::TAU;
        }
        x.abs()
    };
    (0..n)
        .min_by(|&a, &b| diff(a).total_cmp(&diff(b)))
        .unwrap_or(0)
}

// Whether `tgt` is `src` stretched, or almost: with both in a box of the same size, their
// points are nearer in order than if curve number `first` of `tgt` goes first. A corner of a
// tall rectangle is not at the angle of the same corner of a wide one.
fn is_stretched(src: &[Vec3], tgt: &[Vec3], first: usize) -> bool {
    let in_box = |points: &[Vec3]| -> Vec<Vec3> {
        let (lo, hi) = points.iter().fold((points[0], points[0]), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        let size = hi - lo;
        let part = |x: f32, size: f32| if size > 1e-6 { x / size } else { 0.0 };
        let place = |p: &Vec3| {
            let p = *p - lo;
            Vec3::new(part(p.x, size.x), part(p.y, size.y), part(p.z, size.z))
        };
        points.iter().map(place).collect()
    };
    let (src, tgt) = (in_box(src), in_box(tgt));
    let apart = |first: usize| -> f32 {
        let turned = tgt.iter().cycle().skip(4 * first);
        src.iter()
            .zip(turned)
            .map(|(p, q)| p.distance_squared(*q))
            .sum()
    };
    apart(0) < 0.5 * apart(first)
}

// Where each of the `n` curves that `bezier_remap` makes of a subpath of `count`
// is in the item, counted in curves. `start` is that of the subpath.
fn remapped(start: usize, count: usize, n: usize) -> Vec<(f32, f32)> {
    let origin = |i: usize| i * count / n;
    let curves: Vec<usize> = (0..n).map(origin).collect();
    let split = |same: &[usize]| {
        let (from, parts) = ((start + same[0]) as f32, same.len());
        let at = move |i: usize| from + i as f32 / parts as f32;
        (0..parts).map(move |i| (at(i), at(i + 1)))
    };
    curves.chunk_by(|a, b| a == b).flat_map(split).collect()
}

// See `Paint::respread`.
pub(crate) fn respread(v: &mut VItem, count: usize, curves: &[(f32, f32)]) {
    for s in std::iter::once(&mut v.stroke).chain(&mut v.backdrop) {
        s.paint.respread(count, curves);
    }
}

fn degenerate_subpath(p: Vec3) -> Vec<Vec3> {
    vec![p; 4]
}

// Opacity 0 for the item alone.
fn make_clear(v: &mut VItem) {
    v.fill.opacity = 0.0;
    for s in std::iter::once(&mut v.stroke).chain(&mut v.backdrop) {
        s.paint = s.paint.map_colors(|c| Color(c.0, c.1, c.2, 0.0));
    }
}

// Degenerate copy: every point at `center` and opacity 0, across the whole
// family. Gradients shrink with the points.
pub(crate) fn degenerate_copy(v: &VItem, center: Vec3) -> VItem {
    let mut d = v.clone();
    for p in &mut d.points {
        *p = center;
    }
    d.move_references(&|_| center);
    make_clear(&mut d);
    d.children = v
        .children
        .iter()
        .map(|c| degenerate_copy(c, center))
        .collect();
    d
}

/// Gives `a` and `b` the same structure so they can be [`Interpolate`]d.
///
/// Subpaths are paired up (the one with fewer gets degenerate single-point
/// subpaths), each pair is remapped to the larger curve count and `b`'s subpath
/// is cyclically rotated to best match `a`'s start (only when both are closed, and not if
/// one is the other stretched, as two rectangles are).
/// If one of them has no points at all, those it gets are at the center of the
/// other. Styles are left untouched, except that colors along a stroke
/// ([`Paint::PerPoint`]) are spread again to stay where they were.
///
/// Children are paired by index, at every level. One without a partner gets a degenerate
/// copy of itself (zero opacity, all points in one place) at the center of the item that
/// its parent is paired with, so it shrinks into that item or grows out of it. If that
/// item has no points, or the child has a [`Placement`] of its own that is not that of
/// the item, the copy is at the center of the child.
///
/// That is for curves. Points of any other [`Kind`] turn into as many of the
/// same kind as they are. If two members of the trees do not match, what their
/// points draw goes to two new children, before the ones they had: that of `a`
/// fades out while that of `b` fades in, and their centers move together. Two
/// [views](Kind::View) are one, whose camera goes from one to the other. Paths
/// to parts ([`Handle::part`](crate::timeline::Handle::part)) do not count those two,
/// so they lead to the same parts during an animation.
///
/// An animation of your own should leave the item as `b` at the end
/// ([`Recorder::set_state`](crate::scene::Recorder::set_state)). If it leaves the two
/// new children in a [`VItem`], from then on they count like any other, so a handle to
/// a part that was made before leads to a different one. In an item of another type,
/// such as a text, they never count, and its parts are the same.
///
/// ```
/// use fernim_core::item::align_vitems;
/// use fernim_core::prelude::*;
///
/// let (a, b) = align_vitems(&Square(1.0).into(), &Circle(1.0).into());
/// assert_eq!(a.points.len(), b.points.len());
/// assert_eq!(a.subpath_starts, b.subpath_starts);
/// ```
pub fn align_vitems(a: &VItem, b: &VItem) -> (VItem, VItem) {
    align(a, b, Pairing::default())
}

/// Like [`align_vitems`], but a child without a partner appears or goes away where it is.
///
/// It is for two drawings of the same axes, when those are interpolated. A `Transform`
/// between two axes pads them as any other item.
#[doc(hidden)]
pub fn align_in_place(a: &VItem, b: &VItem) -> (VItem, VItem) {
    let pairing = Pairing {
        in_place: true,
        ..Pairing::default()
    };
    align(a, b, pairing)
}

/// Like [`align_vitems`], for [`VItem::interpolate_arc`] with the same `angle`.
///
/// Unless it is `0`, two subpaths with the same number of curves keep the order of
/// their points, so that a closed one that ends turned does turn on the way.
///
/// ```
/// use fernim_core::item::align_vitems_arc;
/// use fernim_core::prelude::*;
///
/// let a = Square(2.0).build();
/// let b = a.clone().rotate(PI / 2.0);
/// let (from, to) = align_vitems_arc(&a, &b, PI / 2.0);
/// let half = from.interpolate_arc(&to, 0.5, PI / 2.0);
/// // turned 45 degrees: it is as wide as its diagonal
/// assert!((half.width() - 8f32.sqrt()).abs() < 1e-4);
/// ```
///
/// # Panics
///
/// If `angle` is not finite or is a full turn or more, in either direction.
#[track_caller]
pub fn align_vitems_arc(a: &VItem, b: &VItem, angle: f32) -> (VItem, VItem) {
    check_arc(angle);
    let pairing = Pairing {
        in_order: angle != 0.0,
        ..Pairing::default()
    };
    align(a, b, pairing)
}

#[derive(Clone, Copy, Default)]
struct Pairing {
    // Subpaths with the same number of curves are paired as they are.
    in_order: bool,
    // Children without a partner do not go to the center of the other item.
    in_place: bool,
    // The placements that the two items have if they do not say it.
    above: [Placement; 2],
}

fn align(a: &VItem, b: &VItem, pairing: Pairing) -> (VItem, VItem) {
    let (mut ra, mut rb) = (a.clone(), b.clone());
    // Children: align by index, padding the missing ones.
    let n_children = a.children.len().max(b.children.len());
    let (mut ca, mut cb) = (Vec::new(), Vec::new());
    let [in_a, in_b] = pairing.above;
    let above = [a.placement.unwrap_or(in_a), b.placement.unwrap_or(in_b)];
    let missing = |child: &VItem, other: &VItem, there: Placement| {
        // the centers of two placements are not in the same coordinates
        let is_there = |v: &&VItem| v.placement.is_none_or(|p| p == there);
        let goes = !pairing.in_place && child.family().iter().all(is_there);
        let center = goes.then_some(other).and_then(finite_center);
        degenerate_copy(child, center.unwrap_or_else(|| child.center()))
    };
    let inside = Pairing { above, ..pairing };
    for i in 0..n_children {
        let (x, y) = match (a.children.get(i), b.children.get(i)) {
            (Some(x), Some(y)) => (x.clone(), y.clone()),
            (Some(x), None) => (x.clone(), missing(x, b, above[1])),
            (None, Some(y)) => (missing(y, a, above[0]), y.clone()),
            (None, None) => unreachable!(),
        };
        let (x, y) = align(&x, &y, inside);
        ca.push(x);
        cb.push(y);
    }
    ra.children = ca;
    rb.children = cb;

    if a.kind.is_curves() && b.kind.is_curves() {
        align_curves(a, b, &mut ra, &mut rb, pairing.in_order);
    } else if !same_points(a, b) {
        let [in_a, in_b] = crossfade(a, b);
        for (v, contents) in [(&mut ra, in_a), (&mut rb, in_b)] {
            v.kind = Kind::Curves;
            v.points = Vec::new();
            v.subpath_starts = vec![0];
            v.children.splice(0..0, contents);
        }
    }
    (ra, rb)
}

// The center of what `v` draws, if there is one.
fn finite_center(v: &VItem) -> Option<Vec3> {
    let (lo, hi) = v.bounding_box()?;
    Some((lo + hi) * 0.5).filter(|c| c.is_finite())
}

// What the points of `v` draw, on its own. A view stays on the screen, whatever the
// other one is placed like: it is not seen anywhere else.
fn content(v: &VItem) -> VItem {
    let is_view = matches!(v.kind, Kind::View { .. } | Kind::Offscreen(_));
    VItem {
        placement: is_view.then_some(Placement::Screen),
        kind: v.kind.clone(),
        points: v.points.clone(),
        subpath_starts: v.subpath_starts.clone(),
        stroke: v.stroke.clone(),
        fill: v.fill.clone(),
        backdrop: v.backdrop.clone(),
        z_index: v.z_index,
        stand_in: true,
        ..VItem::empty()
    }
}

// The contents of `a` and `b` as they are seen when it is `a`, and when it is
// `b`: the other one is transparent, with its center in the same place.
fn crossfade(a: &VItem, b: &VItem) -> [[VItem; 2]; 2] {
    let contents = [content(a), content(b)];
    // Without points of its own, it is where the rest of the family is.
    let place = |own: &VItem, family: &VItem| {
        own.bounding_box()
            .or_else(|| family.bounding_box())
            .map(|(lo, hi)| (lo + hi) * 0.5)
    };
    let to_b = place(&contents[0], a)
        .zip(place(&contents[1], b))
        .map(|(from, to)| to - from)
        .filter(|by| by.is_finite())
        .unwrap_or(Vec3::ZERO);
    let [mut gone, mut coming] = contents.clone();
    for (v, by) in [(&mut gone, to_b), (&mut coming, -to_b)] {
        v.shift(by);
        make_clear(v);
    }
    let [a, b] = contents;
    [[a, coming], [gone, b]]
}

// Gives `ra` and `rb` the curves of `a` and `b` with the same structure, and
// spreads the colors along their strokes again.
fn align_curves(a: &VItem, b: &VItem, ra: &mut VItem, rb: &mut VItem, in_order: bool) {
    let mut sa = subpaths(a);
    let mut sb = subpaths(b);
    // Without any points it has no place of its own.
    let center = |v: &VItem, other: &VItem| match v.bounding_box() {
        Some((lo, hi)) => (lo + hi) * 0.5,
        None => other.center(),
    };
    let last = |v: &VItem| v.points.last().copied();
    let pad_a = last(a).unwrap_or_else(|| center(a, b));
    let pad_b = last(b).unwrap_or_else(|| center(b, a));
    while sa.len() < sb.len() {
        sa.push(degenerate_subpath(pad_a));
    }
    while sb.len() < sa.len() {
        sb.push(degenerate_subpath(pad_b));
    }

    let (mut pa, mut pb) = (Vec::new(), Vec::new());
    // where the curves of `pa` and `pb` were
    let (mut from_a, mut from_b) = (Vec::new(), Vec::new());
    let (count_a, count_b) = (a.points.len() / 4, b.points.len() / 4);
    let mut starts = Vec::new();
    let (mut done_a, mut done_b) = (0, 0);
    for (x, y) in sa.iter().zip(&sb) {
        let (nx, ny) = (x.len() / 4, y.len() / 4);
        let n = nx.max(ny);
        let rx = bezier_remap(x, nx, n);
        let mut ry = bezier_remap(y, ny, n);
        let first = if in_order && nx == ny {
            0
        } else {
            let first = first_curve(&rx, &ry, n);
            let keeps = first != 0 && nx == ny && is_stretched(&rx, &ry, first);
            if keeps { 0 } else { first }
        };
        ry.rotate_left(4 * first);
        starts.push(pa.len());
        pa.extend(rx);
        pb.extend(ry);
        let mut ca = remapped(done_a, nx, n);
        let mut cb = remapped(done_b, ny, n);
        cb.rotate_left(first);
        for (curves, all, done, count, total) in [
            (&mut ca, &mut from_a, &mut done_a, nx, count_a),
            (&mut cb, &mut from_b, &mut done_b, ny, count_b),
        ] {
            if *done >= total {
                // a subpath that was added at the last point
                curves.fill((total as f32, total as f32));
            } else {
                *done += count;
            }
            all.append(curves);
        }
    }
    if starts.is_empty() {
        starts.push(0);
    }

    ra.points = pa;
    ra.subpath_starts = starts.clone();
    respread(ra, count_a, &from_a);
    rb.points = pb;
    rb.subpath_starts = starts;
    respread(rb, count_b, &from_b);
}
