//! Items as a camera sees them, in frame units: the frame is `FRAME_HEIGHT`
//! tall, whatever it shows, with the origin in the middle.
//!
//! In between there is the space of the camera, also in frame units: `x` goes to
//! the right of the frame, `y` up and `z` towards the viewer, from the focus.
//! The point `q` of it is seen at `q.xy / w`, where `w = 1 - k * q.z` and `k` is
//! `0` without perspective.
//!
//! On a plane, depth and `1 / w` are affine functions of where a point is seen,
//! and so is `t / w` if `t` is affine in space, as that of a gradient. So what a
//! vertex has is taken from the plane of its item, wherever the vertex is, and
//! the GPU interpolates it exactly.

use crate::plane::{Fit, Layout, fit};
use crate::tess::{CLOSE, FAR, NEAR, overreach};
use crate::view::View;
use fernim_core::item::{Paint, Placement, VItem};
use fernim_core::scene::{Camera, FRAME_HEIGHT};
use glam::{DMat3, DVec2, DVec3, Vec2, Vec3};
use lyon::math::Point;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// What has a smaller `w` is not seen, as in [`Camera::project`].
pub(crate) const MIN_W: f64 = 0.01;
/// A `w` larger than this is not told apart. In an `f32` it could overflow.
const MAX_W: f64 = 1e18;
/// How far from the focus depth tells points apart, in scene units, for a camera
/// as high as the frame. Also as in [`Camera::project`].
const DEPTH: f64 = 1000.0;

/// Two ends of a subpath are the same if they are nearer than this fraction of
/// its largest coordinate, some 8 times the rounding of an `f32`...
const ROUNDING: f32 = 1e-6;
/// ...and than this fraction of its size. A short line has them that near too,
/// if it is far from the origin.
const GAP: f32 = 0.1;

/// An item is at a single distance if its points differ less than this in `z`.
const LEVEL: f64 = 1e-6;
/// Sine of the angle at which a plane is seen as a line.
const EDGE_ON: f64 = 1e-6;
/// A plane seen at less than this, as a sine, has no use to tell the depth of a
/// stroke. It is some pixels wide and the plane less than one.
const STEEP: f64 = 1e-3;
/// Nor has it at less than this one, if the item is as narrow as the stroke.
const SLANTED: f64 = 0.2;
/// At less than this one, the colors of a fill that is not flat go little by
/// little to that of its middle.
const GRAZING: f64 = 0.1;

/// How far a curve in the frame may be from the true one, in px.
const TOLERANCE: f64 = 0.1;
/// And into how many pieces it is split, at most.
const MAX_PIECES: usize = 64;

/// What is drawn at a single depth is this much nearer for each frame unit towards the camera,
/// if its parts hide each other. In the scene that is some 0.04 units.
const RELIEF: f64 = 2e-5;
/// Farther than this from the middle, in frame units, they no longer do.
const MAX_RELIEF: f64 = 10.0;

/// How distances are seen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Optics {
    /// The camera is at a distance `1 / k` from the focus.
    k: f64,
    /// Depth is `(z + far) * factor / w`: `0` at `-far` and `1` at `near`. Beyond
    /// them it stays there.
    far: f64,
    near: f64,
    factor: f64,
    /// The depth of everything, if it is not that of each point.
    fixed: Option<f32>,
    /// Whether the points of a mesh have a [`RELIEF`] around that depth.
    relief: bool,
}

impl Optics {
    fn w(&self, z: f64) -> f64 {
        1.0 - self.k * z
    }

    fn spot(&self, at: DVec3) -> Spot {
        let w = self.w(at.z).clamp(MIN_W, MAX_W);
        Spot {
            at,
            w: w as f32,
            depth: self.fixed.unwrap_or_else(|| {
                let depth = (at.z + self.far) * self.factor / w;
                depth.clamp(0.0, 1.0) as f32
            }),
        }
    }

    fn see(&self, q: DVec3) -> DVec2 {
        q.truncate() / self.w(q.z)
    }

    /// The depth of `q`, moved `back` frame units away as they are seen there, multiplied
    /// by its `w`. It is an affine function of `q`, also behind the camera, so the GPU
    /// can cut a triangle there. Beyond the limits it stays at them.
    ///
    /// If `back` is negative it goes to the front, but not as far as the camera.
    fn clip_depth(&self, q: DVec3, back: f64) -> f64 {
        let w = self.w(q.z);
        let back = back.max(-0.5 / self.k);
        if let Some(depth) = self.fixed {
            let depth = f64::from(depth);
            if !self.relief {
                return depth * w;
            }
            // there is a place for all of it between the ends
            let room = RELIEF * MAX_RELIEF;
            let near = RELIEF * q.z.clamp(-MAX_RELIEF, MAX_RELIEF);
            return (depth.clamp(room, 1.0 - room) + near) * w;
        }
        // `w` is there `1 + k * back` times larger
        let depth = (q.z - back * w + self.far) * self.factor / (1.0 + self.k * back);
        // without this limit, what is nearer would be cut
        let most = if w >= MIN_W { w } else { f64::INFINITY };
        depth.min(most).max(0.0)
    }
}

/// Where a vertex is in space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    /// The point, in the space of the camera.
    pub at: DVec3,
    /// Its divisor.
    pub w: f32,
    /// From `0`, far away, to `1`, next to the camera.
    pub depth: f32,
}

/// A place in an item: a curve, and the parameter in it.
pub(crate) type Place = (usize, f32);

/// How the vertices of a fill or a stroke go back from the frame to space.
#[derive(Clone, Debug)]
pub(crate) enum Depths {
    /// They are all at this `z`, with this `w`.
    Level { spot: Spot, w: f64 },
    /// They are on a plane, `normal · q = offset`, between two values of `z`. Out
    /// of the item, under its stroke, a plane seen almost edge-on goes very far.
    Plane {
        optics: Optics,
        normal: DVec3,
        offset: f64,
        z: [f64; 2],
        /// If the plane is only the nearest one to them, and it is steep.
        steep: Option<Steep>,
    },
    /// Each is where its point of the path is. These are the curves of the item.
    Path {
        optics: Optics,
        curves: Vec<[DVec3; 4]>,
    },
    /// They are on `plane`, a [`Depths::Plane`], but none is deeper than its point of
    /// `path`, a [`Depths::Path`]. Where the plane is nearer than that, they have this
    /// fraction of what it is.
    ///
    /// It is for what may lie on a mesh. The side of a parallel of a sphere that goes
    /// into it would not be seen.
    Raised {
        plane: Box<Depths>,
        path: Box<Depths>,
        fraction: f64,
    },
}

/// The nearest plane to something that has none, seen almost edge-on. A little turn
/// changes a lot which place of it a vertex goes back to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Steep {
    /// The depth of the middle of the item.
    depth: f32,
    /// How much of its difference with that depth each vertex keeps. The depth of the
    /// plane is less and less use, and in the end none.
    fraction: f64,
    /// The `z` of the middle of the item.
    middle: f64,
    /// How much of its distance to the middle each vertex keeps: less and less, so
    /// that nothing jumps when the plane is seen from its other side.
    keeps: f64,
}

impl Depths {
    fn level(optics: Optics, z: f64) -> Self {
        Self::Level {
            spot: optics.spot(DVec3::new(0.0, 0.0, z)),
            w: optics.w(z),
        }
    }

    /// Whether the place of the vertices in the item matters.
    pub fn follow_path(&self) -> bool {
        matches!(self, Self::Path { .. } | Self::Raised { .. })
    }

    /// Where the vertex seen at `p` is. It comes from the point of the item at
    /// `place`, which only a path uses.
    pub fn spot(&self, at: Point, place: Place) -> Spot {
        let p = DVec2::new(at.x.into(), at.y.into());
        match self {
            Self::Level { spot, w } => Spot {
                at: (p * *w).extend(spot.at.z),
                ..*spot
            },
            Self::Plane {
                optics,
                normal,
                offset,
                z: [lo, hi],
                steep,
            } => {
                let across = normal.truncate().dot(p);
                let slant = normal.z - optics.k * offset;
                let toward = normal.z - optics.k * across;
                // their quotient is 1 / w, which is not positive at the horizon
                // of the plane and beyond
                let z = if toward * slant > 0.0 {
                    ((offset - across) / toward).clamp(*lo, *hi)
                } else {
                    *lo
                };
                let spot = |z| optics.spot((p * optics.w(z)).extend(z));
                match steep {
                    None => spot(z),
                    Some(Steep {
                        depth,
                        fraction,
                        middle,
                        keeps,
                    }) => {
                        let apart = f64::from(spot(z).depth - depth) * fraction;
                        Spot {
                            depth: depth + apart as f32,
                            ..spot(middle + (z - middle) * keeps)
                        }
                    }
                }
            }
            Self::Path { optics, curves } => {
                let (curve, t) = place;
                let last = curves.len() - 1;
                optics.spot(point_at(&curves[curve.min(last)], f64::from(t)))
            }
            Self::Raised {
                plane,
                path,
                fraction,
            } => {
                let spot = plane.spot(at, place);
                let least = path.spot(at, place).depth;
                let more = f64::from(spot.depth - least).max(0.0) * fraction;
                Spot {
                    depth: least + more as f32,
                    ..spot
                }
            }
        }
    }
}

/// The point of a curve at `t`.
fn point_at(c: &[DVec3; 4], t: f64) -> DVec3 {
    let u = 1.0 - t;
    c[0] * (u * u * u) + c[1] * (3.0 * u * u * t) + c[2] * (3.0 * u * t * t) + c[3] * (t * t * t)
}

/// Both parts of a curve cut at `t`.
fn split(c: &[DVec3; 4], t: f64) -> [[DVec3; 4]; 2] {
    let [ab, bc, cd] = [0, 1, 2].map(|i| c[i].lerp(c[i + 1], t));
    let (abc, bcd) = (ab.lerp(bc, t), bc.lerp(cd, t));
    let middle = abc.lerp(bcd, t);
    [[c[0], ab, abc, middle], [middle, bcd, cd, c[3]]]
}

/// Where the cubic with these Bernstein coefficients changes its sign, in order.
/// Zero counts as positive.
fn sign_changes(h: [f64; 4]) -> Vec<f64> {
    let negative = |t: f64| {
        let u = 1.0 - t;
        u * u * u * h[0] + 3.0 * u * t * (u * h[1] + t * h[2]) + t * t * t * h[3] < 0.0
    };
    // it goes only up or only down between the zeros of its derivative
    let d = [h[1] - h[0], h[2] - h[1], h[3] - h[2]];
    let (a, b) = (d[0] - 2.0 * d[1] + d[2], d[1] - d[0]);
    let root = (b * b - a * d[0]).max(0.0).sqrt();
    let s = -(b + root.copysign(b));
    let mut stops = vec![0.0, s / a, d[0] / s, 1.0];
    stops.retain(|t| (0.0..=1.0).contains(t));
    stops.sort_by(f64::total_cmp);
    let crossed = stops
        .windows(2)
        .filter(|w| negative(w[0]) != negative(w[1]));
    crossed
        .map(|w| {
            let (mut lo, mut hi) = (w[0], w[1]);
            let start = negative(lo);
            for _ in 0..60 {
                let middle = (lo + hi) / 2.0;
                if negative(middle) == start {
                    lo = middle;
                } else {
                    hi = middle;
                }
            }
            (lo + hi) / 2.0
        })
        .collect()
}

/// Half of the space of the camera: where `normal · q + offset` is not negative.
#[derive(Clone, Copy, Debug)]
struct Half {
    normal: DVec3,
    offset: f64,
}

impl Half {
    fn height(&self, q: DVec3) -> f64 {
        self.normal.dot(q) + self.offset
    }

    /// What has more than this `z`.
    fn beyond(z: f64) -> Self {
        Self {
            normal: DVec3::Z,
            offset: -z,
        }
    }

    /// The other half.
    fn rest(&self) -> Self {
        Self {
            normal: -self.normal,
            offset: -self.offset,
        }
    }

    /// What is seen in the frame between two corners, on each of its sides. It is only right
    /// for what is in front of the camera.
    fn sides(k: f64, lo: DVec2, hi: DVec2) -> [Self; 4] {
        let side = |nx, ny, reach: f64| Self {
            normal: DVec3::new(nx, ny, -k * reach),
            offset: reach,
        };
        [
            side(-1.0, 0.0, hi.x),
            side(1.0, 0.0, -lo.x),
            side(0.0, -1.0, hi.y),
            side(0.0, 1.0, -lo.y),
        ]
    }
}

/// The plane that the vertices of an item go back to.
#[derive(Clone, Copy, Debug)]
struct Plane {
    /// A point of the item, or in the middle of it.
    center: DVec3,
    normal: DVec3,
    /// Its points are those where `normal · q = offset`.
    offset: f64,
    /// The `w` of the item: that of its center or, if this is far beyond the
    /// nearest that is seen of the item, one that is not.
    w: f64,
    /// Sine of the angle at which the camera sees it there.
    sine: f64,
    /// How much `z` changes in it per unit of the frame, where `w` is 1.
    slope: f64,
}

impl Plane {
    /// The plane of an item whose nearest point is at `hi`, seen in a frame that
    /// goes up to `half` from its middle.
    fn new(optics: &Optics, fit: &Fit, hi: f64, half: DVec2) -> Self {
        let (k, center) = (optics.k, fit.center);
        let eye = DVec3::Z - center * k;
        let facing = eye.normalize_or(DVec3::Z);
        let (normal, slant) = match fit.layout {
            Layout::Point => (facing, eye.length()),
            // of all the planes that have the line, the one that faces the eye
            Layout::Line(along) => {
                let across = eye - along * along.dot(eye);
                (across.normalize_or(facing), across.length())
            }
            Layout::Flat(normal) | Layout::Bent(normal) => (normal, normal.dot(eye)),
        };
        // the greatest `1 / w` that is seen of the plane
        let sides = normal.truncate().abs().dot(half);
        let most = (normal.z * slant.signum() + k * sides) / slant.abs();
        let nearest = optics.w(hi).max(1.0 / most.max(f64::MIN_POSITIVE));
        // from the eye to a corner of the frame there
        let distance = nearest * (1.0 + k * k * half.length_squared()).sqrt();
        Self {
            center,
            normal,
            offset: normal.dot(center),
            w: optics.w(center.z).min(distance),
            // `max` also makes 0 of what goes through the eye with its center
            sine: (slant.abs() / eye.length().min(distance)).max(0.0),
            slope: normal.truncate().length() / slant.abs(),
        }
    }

    /// How much `z` changes at this distance in the frame from where `w` is this.
    fn change(&self, w: f64, distance: f32) -> f64 {
        let w = w.max(MIN_W);
        self.slope * w * w * f64::from(distance)
    }

    /// Where to break the outline of an item between two values of `z`, so that
    /// what its stroke has at the sides, up to `pad` away, is right.
    ///
    /// Next to the horizon of the plane, and where depth ends, the sides of a
    /// stroke may be past it although its path is not. They have no right depth
    /// there, and it must not go on to the parts that are near.
    fn breaks(&self, optics: &Optics, [lo, hi]: [f64; 2], pad: f32) -> Vec<Half> {
        let k = optics.k;
        // twice as much as they need
        let reach = 2.0 * self.slope * f64::from(pad);
        let mut out = Vec::new();
        let mut add = |z: f64| {
            if lo.max(-optics.far) < z && z < hi {
                out.push(Half::beyond(z));
            }
        };
        // the farthest place where both sides are right, and then each time that
        // `w` doubles
        if k == 0.0 {
            add(reach - optics.far);
        } else {
            let end = optics.w(-optics.far);
            let mut w = (end / (1.0 + k * reach * end)).max(MIN_W);
            while w < end {
                add((1.0 - w) / k);
                w *= 2.0;
            }
        }
        // depth only ends in front of the camera if there is little perspective
        let start = optics.w(optics.near);
        let room = 1.0 - k * reach * start;
        if start > MIN_W && room > 0.0 {
            add((optics.near - reach * start) / room);
        }
        out
    }
}

/// A curve in the space of the camera.
#[derive(Clone, Copy, Debug)]
struct Curve {
    points: [DVec3; 4],
    /// Where it starts and ends, counted in curves from the start of the item.
    span: [f32; 2],
}

impl Curve {
    fn line(from: DVec3, to: DVec3, at: f32) -> Self {
        Self {
            points: [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|t| from.lerp(to, t)),
            span: [at; 2],
        }
    }

    fn place(&self, t: f64) -> f32 {
        let [a, b] = self.span;
        if t == 1.0 {
            return b; // to the last bit
        }
        a + (b - a) * t as f32
    }

    /// Whether it is a part of a curve of the item. A segment that was added has
    /// no length there.
    fn is_part(&self) -> bool {
        (f32::MIN_POSITIVE..1.0).contains(&(self.span[1] - self.span[0]))
    }

    /// Which curve of the item it is, or is a part of.
    fn index(&self) -> usize {
        ((self.span[0] + self.span[1]) / 2.0) as usize
    }

    /// The part between two parameters.
    fn part(&self, from: f64, to: f64) -> Self {
        if (from, to) == (0.0, 1.0) {
            return *self;
        }
        let [before, _] = split(&self.points, to);
        let [_, points] = split(&before, from / to);
        Self {
            points,
            span: [self.place(from), self.place(to)],
        }
    }

    /// Whether it is the segment between its ends.
    fn is_straight(&self) -> bool {
        let [a, b, c, d] = self.points;
        let v = d - a;
        let length = v.length();
        if length == 0.0 {
            return a == b && a == c;
        }
        let dir = v / length;
        [b, c].iter().all(|p| {
            let along = (*p - a).dot(dir);
            (-1e-6 * length..=(1.0 + 1e-6) * length).contains(&along)
                && (*p - a - dir * along).length() <= 1e-6 * length
        })
    }
}

/// A subpath in the space of the camera.
#[derive(Clone, Debug, Default)]
struct Contour {
    curves: Vec<Curve>,
    closed: bool,
}

/// The ends of a subpath that are not joined, as a line from the last to the
/// first.
fn chord(curves: &[Curve]) -> Option<Curve> {
    let (first, last) = (curves.first()?, curves.last()?);
    let (from, to) = (last.points[3], first.points[0]);
    (from != to).then(|| Curve::line(from, to, last.span[1]))
}

/// The parts of `curves` that are in `half`, and whether something was cut before
/// each one and at the end.
fn cut(curves: &[Curve], half: &Half) -> (Vec<(bool, Curve)>, bool) {
    let mut parts = Vec::with_capacity(curves.len());
    let mut gap = false;
    for curve in curves {
        let h = curve.points.map(|q| half.height(q));
        if h.iter().all(|h| *h >= 0.0) {
            parts.push((gap, *curve));
            gap = false;
            continue;
        }
        let mut from = 0.0;
        for to in sign_changes(h).into_iter().chain([1.0]) {
            if to <= from {
                continue;
            }
            let part = curve.part(from, to);
            from = to;
            if half.height(point_at(&part.points, 0.5)) >= 0.0 {
                parts.push((gap, part));
                gap = false;
            } else {
                gap = true;
            }
        }
    }
    (parts, gap)
}

/// What is left of a region in `half`. Each stretch of its outline that is out is
/// replaced by a segment, so that what is inside stays as it was.
fn clip_region(contour: Contour, half: &Half) -> Contour {
    let (parts, _) = cut(&contour.curves, half);
    let mut curves: Vec<Curve> = Vec::with_capacity(parts.len() + 2);
    for (_, part) in parts {
        if let Some(last) = curves.last() {
            let (from, to) = (last.points[3], part.points[0]);
            if from != to {
                curves.push(Curve::line(from, to, last.span[1]));
            }
        }
        curves.push(part);
    }
    curves.extend(chord(&curves));
    Contour {
        curves,
        closed: true,
    }
}

/// The parts of an outline that are in `half`. If `join`, those of a closed one
/// that meet at its start are one.
fn clip_outline(contour: Contour, half: &Half, join: bool) -> Vec<Contour> {
    let (parts, gap) = cut(&contour.curves, half);
    let whole = !gap && parts.iter().all(|p| !p.0);
    if whole {
        return vec![contour];
    }
    let from_start = parts.first().is_some_and(|p| !p.0);
    let mut out: Vec<Contour> = Vec::new();
    for (cut, part) in parts {
        if cut || out.is_empty() {
            out.push(Contour::default());
        }
        if let Some(open) = out.last_mut() {
            open.curves.push(part);
        }
    }
    if join && contour.closed && from_start && !gap && out.len() > 1 {
        let start = out.remove(0);
        if let Some(end) = out.last_mut() {
            end.curves.extend(start.curves);
        }
    }
    out
}

/// Curves in the frame.
#[derive(Clone, Debug)]
pub(crate) struct Outline<'a> {
    /// Four for each curve.
    pub points: Cow<'a, [Vec3]>,
    /// The points of each subpath, and whether it is closed.
    pub subpaths: Vec<(Range<usize>, bool)>,
    /// Where each curve starts and ends, counted in curves from the start of the
    /// item. Empty if they are the curves of the item.
    pub spans: Vec<[f32; 2]>,
}

impl Outline<'_> {
    /// If all of a line is seen as a point, leaves only its nearest end, which hides
    /// the rest, and returns it. `curves` are those of the item.
    fn shrink(&mut self, curves: &[[DVec3; 4]], tolerance: f64) -> Option<DVec3> {
        let first = *self.points.first()?;
        let reach = CLOSE.max(tolerance as f32);
        let away = |p: &Vec3| (*p - first).truncate().length();
        if self.points.iter().any(|p| away(p) >= reach) {
            return None;
        }
        let ends = (0..self.points.len() / 4).flat_map(|i| {
            let whole = [i as f32, (i + 1) as f32];
            let [a, b] = self.spans.get(i).copied().unwrap_or(whole);
            let own = (((a + b) / 2.0) as usize).min(curves.len() - 1);
            let end = move |s: f32| (s, point_at(&curves[own], f64::from(s - own as f32)));
            [end(a), end(b)]
        });
        let (s, nearest) = ends.max_by(|a, b| a.1.z.total_cmp(&b.1.z))?;
        *self = Outline {
            points: vec![first; 4].into(),
            subpaths: vec![(0..4, true)],
            spans: vec![[s; 2]],
        };
        Some(nearest)
    }

    /// Whether a curve does not start where the one before it ends, counted from
    /// the start of the item. The end of a closed subpath that was cut goes on
    /// like that with its start.
    pub fn jumps(&self) -> bool {
        self.subpaths.iter().any(|(range, _)| {
            let own = self.spans.get(range.start / 4..range.end / 4);
            let mut pairs = own.unwrap_or_default().windows(2);
            pairs.any(|pair| pair[1][0] != pair[0][1])
        })
    }
}

/// How a fill or a stroke is seen.
#[derive(Clone, Debug)]
pub(crate) struct Look {
    pub depths: Depths,
    /// Where its gradient starts and how far its end is from there, in the space
    /// of the camera, if it has one.
    pub gradient: Option<(DVec3, DVec3)>,
}

/// An item in the frame.
#[derive(Clone, Debug)]
pub(crate) struct Projected<'a> {
    pub outline: Outline<'a>,
    /// The outlines of the fill, if it is not the same. They do not overlap.
    pub regions: Option<Vec<Outline<'a>>>,
    /// `None` if there is none or it is seen edge-on.
    pub fill: Option<Look>,
    pub stroke: Option<Look>,
}

/// The point from which `item` faces the camera, if it does.
pub(crate) fn faces_from(item: &VItem) -> Option<&Vec3> {
    let pivot = item.pivot.as_ref();
    pivot.filter(|_| item.placement == Some(Placement::Facing))
}

/// A part of the frame in which a camera sees the scene, instead of in all of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Window {
    /// Where the middle of what the camera sees goes in the frame.
    pub middle: DVec2,
    /// How far from there what is seen goes: to the left and down, which is negative if it
    /// is at that side, and to the right and up.
    pub lo: DVec2,
    pub hi: DVec2,
}

/// A camera, ready to take items to the frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lens {
    camera: Camera,
    focus: DVec3,
    /// From the scene to the camera, if it is turned.
    turn: Option<DMat3>,
    scale: f64,
    optics: Optics,
    /// Whether there is a mesh in the scene on which what is drawn may lie.
    pub over_mesh: bool,
    /// Whether what is drawn is one of those that [cross](crate::crossing) others.
    pub crossing: bool,
    window: Option<Window>,
    /// Where the lights are in the [list](crate::draw_list::DrawList#structfield.lights): those of
    /// what is in the scene, and those of what is fixed on the screen.
    pub lit: [u32; 2],
    /// From the space of the camera to that of the one that sees the whole scene, for what faces
    /// it.
    aside: DVec3,
}

/// The box that has `points`, or `None` if there are none.
fn bounds(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let first = *points.first()?;
    let grow = |(lo, hi): (Vec3, Vec3), p: &Vec3| (lo.min(*p), hi.max(*p));
    Some(points.iter().fold((first, first), grow))
}

/// How far the sides of the frame are from its middle.
fn half_frame(view: &View) -> DVec2 {
    DVec2::new(
        f64::from(view.frame_width() / 2.0),
        f64::from(FRAME_HEIGHT / 2.0),
    )
}

impl Lens {
    /// `None` if nothing is seen through `camera`.
    pub fn new(camera: &Camera) -> Option<Self> {
        camera.project(camera.focus)?;
        let frame = f64::from(FRAME_HEIGHT);
        let height = f64::from(camera.height);
        let scale = frame / height;
        let k = 2.0 * (f64::from(camera.fov) / 2.0).tan() / frame;
        let far = DEPTH * (height / frame).max(1.0) * scale;
        let near = if k > 0.0 {
            far.min((1.0 - MIN_W) / k)
        } else {
            far
        };
        let turned = [camera.theta, camera.phi, camera.roll] != [0.0; 3];
        Some(Self {
            camera: *camera,
            focus: camera.focus.as_dvec3(),
            turn: turned.then(|| camera.rotation().as_dmat3().transpose()),
            scale,
            optics: Optics {
                k,
                far,
                near,
                factor: (1.0 - k * near) / (near + far),
                fixed: None,
                relief: false,
            },
            over_mesh: false,
            crossing: false,
            window: None,
            lit: [0; 2],
            aside: DVec3::ZERO,
        })
    }

    /// The same, for what is seen through `window`.
    pub fn through(self, window: Window) -> Self {
        Self {
            window: Some(window),
            ..self
        }
    }

    /// The same, for a mesh whose parts hide each other although all of it is at a single depth.
    pub fn with_relief(mut self) -> Self {
        self.optics.relief = true;
        self
    }

    /// How far from its place in the frame of the camera what is seen has to be drawn. That
    /// is already in what [`clip`](Self::clip) gives.
    pub fn moved(&self) -> Option<Vec2> {
        self.window.map(|window| window.middle.as_vec2())
    }

    /// The limits of what is seen, from the middle of the frame of the camera: to the left
    /// and down, and to the right and up.
    fn seen(&self, view: &View) -> [DVec2; 2] {
        let half = half_frame(view);
        self.window.map_or([-half, half], |w| [w.lo, w.hi])
    }

    /// The same limits for what [`clip`](Self::clip) gives, as parts of its `w`.
    pub fn limits(&self, view: &View) -> [[f32; 2]; 2] {
        let Some(Window { middle, lo, hi }) = self.window else {
            return [[-1.0; 2], [1.0; 2]];
        };
        [lo, hi].map(|p| ((p + middle) / half_frame(view)).as_vec2().to_array())
    }

    /// The one for `item`, by its placement. `None` if it faces the camera from a
    /// point that is not seen.
    pub fn of(&self, item: &VItem) -> Option<Self> {
        let (shift, depth) = if let Some(from) = faces_from(item) {
            let at = self.camera.project(*from)?;
            (from.as_dvec3() - at.as_dvec3(), at.z)
        } else if item.placement == Some(Placement::Screen) {
            (DVec3::ZERO, 1.0)
        } else {
            return Some(*self);
        };
        let mut lens = Self::new(&Camera::default())?;
        lens.focus = shift.with_z(0.0);
        lens.optics.fixed = Some(depth);
        lens.window = self.window;
        if let Some(from) = faces_from(item) {
            lens.lit = self.lit;
            lens.aside = self.place(*from) - lens.place(*from);
        } else {
            lens.lit = [self.lit[1]; 2];
        }
        Some(lens)
    }

    /// `q`, in the space of the camera, where the lights have it.
    pub fn lit_place(&self, q: DVec3) -> DVec3 {
        q + self.aside
    }

    /// The size of a unit of the scene in the space of the camera.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// How much what is nearer is seen larger: the inverse of how far the camera is.
    pub fn perspective(&self) -> f64 {
        self.optics.k
    }

    /// What takes the space of the camera back to the scene: a point `q` of it is at
    /// `turn * q + from`.
    pub fn to_scene(self) -> (DMat3, DVec3) {
        let turn = self.turn.map_or(DMat3::IDENTITY, |turn| turn.transpose());
        (turn * (1.0 / self.scale), self.focus)
    }

    /// `p` in the space of the camera.
    pub fn place(&self, p: Vec3) -> DVec3 {
        let v = p.as_dvec3() - self.focus;
        self.turn.map_or(v, |turn| turn * v) * self.scale
    }

    /// How much the `z` that [`place`](Self::place) gives may differ between points at the
    /// same distance, which are rounded, if this is the largest of their coordinates.
    pub fn rounding(&self, largest: f32) -> f64 {
        let largest = f64::from(largest).max(self.focus.abs().max_element());
        // some 5 times the rounding of an `f32`
        3e-7 * largest * self.scale
    }

    /// What the GPU needs of the point `q` in the space of the camera, drawn `back` frame
    /// units behind its place.
    pub fn clip(&self, q: DVec3, back: f64, view: &View) -> [f32; 4] {
        let (half, w) = (half_frame(view), self.optics.w(q.z));
        let at = q.truncate();
        let at = self.window.map_or(at, |window| at + window.middle * w) / half;
        [
            at.x as f32,
            at.y as f32,
            self.optics.clip_depth(q, back) as f32,
            w as f32,
        ]
    }

    /// The direction from `q`, in the space of the camera, to the camera, and how far they
    /// are if the focus is at 1. What is very near counts as a bit farther.
    pub fn toward(&self, q: DVec3) -> (DVec3, f64) {
        let k = self.optics.k;
        let toward = DVec3::new(-k * q.x, -k * q.y, self.optics.w(q.z));
        (toward.normalize_or_zero(), toward.length().max(0.1))
    }

    /// How many times larger than from the default camera `q`, in the space of this one, is
    /// seen, or 1 if it is smaller. What is nearer than the focus counts as if it were there.
    pub fn closeness(&self, q: DVec3) -> f64 {
        (self.scale / self.optics.w(q.z).max(1.0)).max(1.0)
    }

    /// What is farther from the camera has more of this. `q` is in its space.
    pub fn farness(&self, q: DVec3) -> f64 {
        // the square of the distance, without what is the same for all
        self.optics.k / 2.0 * q.length_squared() - q.z
    }

    /// Whether `x` and `y` in the space of the camera are those in the frame, and
    /// go along those of the scene.
    fn faces(&self) -> bool {
        self.turn.is_none() && self.optics.k == 0.0
    }

    /// `item`, without children, in the frame, or `None` if it is not in the view.
    ///
    /// Its points and its gradients must be finite, and its subpaths valid.
    pub fn project_item<'a>(&self, item: &'a VItem, view: &View) -> Option<Projected<'a>> {
        let (reach, pad) = overreach(item, view);
        let [low, high] = self.seen(view);
        let place = || -> Vec<DVec3> { item.points.iter().map(|p| self.place(*p)).collect() };
        let room = f64::from(pad);
        // what depends on how large the frame is does not depend on the window
        let in_frame = half_frame(view) + room;
        // at least a whole frame, so that the shape is the same through any window
        let in_view = in_frame.max(high + room).max(room - low);
        let nearest = if self.optics.k > 0.0 {
            (1.0 - MIN_W) / self.optics.k
        } else {
            f64::INFINITY
        };
        let (points, z);
        if self.faces() {
            let (lo, hi) = bounds(&item.points)?;
            let (lo, hi) = (self.place(lo), self.place(hi));
            // rounded as the points are
            let seen = |v: f64| v as f32;
            let visible = seen(lo.x) - pad <= seen(high.x)
                && seen(hi.x) + pad >= seen(low.x)
                && seen(lo.y) - pad <= seen(high.y)
                && seen(hi.y) + pad >= seen(low.y);
            if !visible {
                return None;
            }
            z = [lo.z, hi.z];
            let level = hi.z - lo.z <= LEVEL;
            points = if level { Vec::new() } else { place() };
        } else {
            points = place();
            let zs = points.iter().map(|p| p.z);
            let (lo, hi) = zs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
                (lo.min(z), hi.max(z))
            });
            z = [lo, hi.min(nearest)];
            let pad = f64::from(pad);
            let sides = Half::sides(self.optics.k, low - pad, high + pad);
            let out = |h: &Half| points.iter().all(|p| h.height(*p) < 0.0);
            if lo > nearest || points.is_empty() || sides.iter().any(out) {
                return None;
            }
        }
        let [lo, hi] = z;
        let tolerance = TOLERANCE * f64::from(view.px_size());
        let fit = if hi - lo <= LEVEL {
            None
        } else {
            fit(&points, 0.0)
        };
        let is_line = fit.is_some_and(|f| matches!(f.layout, Layout::Line(_)));
        let is_flat = fit.is_some_and(|f| matches!(f.layout, Layout::Flat(_)));
        let fit = fit.map(|fit| {
            let bent = matches!(fit.layout, Layout::Bent(_));
            (bent, Plane::new(&self.optics, &fit, hi, in_frame))
        });
        // whether the vertices of the stroke have the depth of the path, and not
        // that of the plane
        let on_path = fit.is_some_and(|(bent, plane)| {
            let change = plane.change(plane.w, reach);
            bent || plane.sine < STEEP || plane.sine < SLANTED && 4.0 * change > hi - lo
        });
        // Depth is only right at a vertex, and between vertices, if the vertex is
        // on the plane of the item and its depth has not reached an end.
        let ends = lo < -self.optics.far || hi > self.optics.near;
        let is_far = |p: &DVec3| p.x.abs().max(p.y.abs()) > FAR;
        let mut breaks = if ends {
            vec![
                Half::beyond(-self.optics.far),
                Half::beyond(self.optics.near),
            ]
        } else {
            Vec::new()
        };
        if let Some((_, plane)) = fit.filter(|_| item.has_stroke() && !on_path) {
            breaks.extend(plane.breaks(&self.optics, z, pad));
        }
        let as_it_is =
            self.faces() && (fit.is_none() || breaks.is_empty() && !points.iter().any(is_far));
        let (outline, regions) = if as_it_is {
            (self.face(item)?, None)
        } else {
            let pieces = Pieces {
                optics: self.optics,
                sides: Half::sides(self.optics.k, -in_view, in_view),
                tolerance,
            };
            self.trace(item, &points, &pieces, &breaks, ends && is_flat)
        };

        let mut seen = Projected {
            outline,
            regions,
            fill: None,
            stroke: None,
        };
        let (fill, stroke) = (item.has_fill(), item.has_stroke());
        let look = |depths, paint| Look {
            depths,
            gradient: self.gradient(paint),
        };
        let level = |z| Depths::level(self.optics, z);
        let Some((bent, plane)) = fit else {
            let z = lo + (hi - lo) / 2.0;
            seen.fill = fill.then(|| look(level(z), &item.fill.paint));
            seen.stroke = stroke.then(|| look(level(z), &item.stroke.paint));
            return Some(seen);
        };
        let on_plane = |slack: f64, steep| Depths::Plane {
            optics: self.optics,
            normal: plane.normal,
            offset: plane.offset,
            z: [lo - slack, (hi + slack).min(nearest)],
            steep,
        };
        let curves = || -> Vec<[DVec3; 4]> {
            let curves = points.chunks_exact(4);
            curves.map(|c| [c[0], c[1], c[2], c[3]]).collect()
        };
        let on_curves = |curves| Depths::Path {
            optics: self.optics,
            curves,
        };
        if stroke {
            let paint = &item.stroke.paint;
            seen.stroke = Some(if on_path {
                let mut curves = curves();
                if is_line && let Some(nearest) = seen.outline.shrink(&curves, tolerance) {
                    curves = vec![[nearest; 4]];
                }
                look(on_curves(curves), paint)
            } else {
                // with room for its corners, which are out of the path
                let slack = 2.0 * plane.change(self.optics.w(lo), pad);
                let plane_depths = on_plane(slack, None);
                let depths = if self.over_mesh {
                    // nothing of the plane is left when its depths are no longer used
                    let wide = (hi - lo) / (4.0 * plane.change(plane.w, reach)) - 1.0;
                    let fraction = (plane.sine / SLANTED - 1.0).max(wide).clamp(0.0, 1.0);
                    Depths::Raised {
                        plane: plane_depths.into(),
                        path: on_curves(curves()).into(),
                        fraction,
                    }
                } else {
                    plane_depths
                };
                look(depths, paint)
            });
        }
        if fill && (bent || plane.sine > EDGE_ON) {
            let paint = &item.fill.paint;
            let middle = plane.center.z.clamp(lo, hi);
            seen.fill = Some(if plane.sine <= EDGE_ON {
                look(level(middle), paint)
            } else {
                let steep = (bent && plane.sine < 2.0 * SLANTED).then(|| Steep {
                    fraction: (plane.sine / SLANTED - 1.0).max(0.0),
                    depth: self.optics.spot(DVec3::Z * middle).depth,
                    middle,
                    keeps: (plane.sine / GRAZING).min(1.0),
                });
                look(on_plane(0.0, steep), paint)
            });
        }
        Some(seen)
    }

    /// The gradient of `paint` in the space of the camera, if it has one.
    pub fn gradient(&self, paint: &Paint) -> Option<(DVec3, DVec3)> {
        let Paint::Linear { from, to, .. } = paint else {
            return None;
        };
        let from = self.place(*from);
        Some((from, self.place(*to) - from))
    }

    /// The outline of `item` for a camera that [faces](Self::faces) it, or `None`
    /// if a point is too far for an `f32`.
    fn face<'a>(&self, item: &'a VItem) -> Option<Outline<'a>> {
        let as_is = self.focus == DVec3::ZERO && self.scale == 1.0;
        let mut points = if as_is {
            Cow::Borrowed(&item.points[..])
        } else {
            let seen = item.points.iter().map(|p| self.place(*p).as_vec3());
            Cow::Owned(seen.collect())
        };
        if !as_is && points.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let ranges = item.subpath_ranges().into_iter();
        let subpaths = ranges.map(|range| {
            let (start, end) = (range.start, range.end - 1);
            if !as_is && are_same(&item.points[range.clone()]) {
                points.to_mut()[end] = points[start];
            }
            let closed = (points[start] - points[end]).length() < CLOSE;
            (range, closed)
        });
        let subpaths = subpaths.collect();
        Some(Outline {
            points,
            subpaths,
            spans: Vec::new(),
        })
    }

    /// The outline of `item`, whose points are `points` in the space of the
    /// camera, and those of its fill if they are not the same.
    ///
    /// The outline has a point wherever it goes into one of `breaks`. The fill is
    /// split where depth reaches its ends if `split`: depth is not affine in a
    /// triangle that crosses that.
    fn trace(
        &self,
        item: &VItem,
        points: &[DVec3],
        pieces: &Pieces,
        breaks: &[Half],
        split: bool,
    ) -> (Outline<'static>, Option<Vec<Outline<'static>>>) {
        let k = self.optics.k;
        let contours = item.subpath_ranges().into_iter().map(|range| {
            let first = range.start / 4;
            let own = &points[range.clone()];
            let curves = own.chunks_exact(4).enumerate();
            let mut curves: Vec<Curve> = curves
                .map(|(i, c)| Curve {
                    points: [c[0], c[1], c[2], c[3]],
                    span: [(first + i) as f32, (first + i + 1) as f32],
                })
                .collect();
            let (start, end) = (own[0], own[own.len() - 1]);
            let gap = start.distance(end) / self.optics.w(start.z).max(MIN_W);
            let closed = gap < f64::from(CLOSE) || are_same(&item.points[range]);
            if let Some(last) = curves.last_mut().filter(|_| closed) {
                last.points[3] = start;
            }
            Contour { curves, closed }
        });
        let mut contours: Vec<Contour> = contours.collect();

        // what is behind, and what is so far that an `f32` would not do
        let front = Half {
            normal: DVec3::new(0.0, 0.0, -k),
            offset: 1.0 - MIN_W,
        };
        let [a, b, c, d] = Half::sides(k, DVec2::splat(-NEAR), DVec2::splat(NEAR));
        let halves = [front, a, b, c, d];
        let inside = |h: &Half| points.iter().all(|p| h.height(*p) >= 0.0);
        let whole = halves.iter().all(inside);
        if whole && breaks.is_empty() {
            return (pieces.outline(&contours), None);
        }
        let regions = (item.has_fill() && (split || !whole)).then(|| {
            let mut region = contours.clone();
            for contour in &mut region {
                contour.curves.extend(chord(&contour.curves));
            }
            let clip = |region: Vec<Contour>, half: &Half| -> Vec<Contour> {
                region.into_iter().map(|c| clip_region(c, half)).collect()
            };
            if !whole {
                region = halves.iter().fold(region, clip);
            }
            let regions = if split {
                let far = Half::beyond(-self.optics.far);
                let near = Half::beyond(self.optics.near);
                let behind = clip(region.clone(), &far.rest());
                let before = clip(region.clone(), &near);
                vec![behind, clip(clip(region, &far), &near.rest()), before]
            } else {
                vec![region]
            };
            regions.iter().map(|r| pieces.outline(r)).collect()
        });
        // colors along the stroke start and end at the start of a closed one
        let join = matches!(item.stroke.paint, Paint::Solid(_) | Paint::Linear { .. });
        for half in halves.iter().filter(|_| !whole) {
            let parts = contours.into_iter();
            contours = parts.flat_map(|c| clip_outline(c, half, join)).collect();
        }
        for contour in contours.iter_mut().filter(|_| !breaks.is_empty()) {
            contour.curves = pieces.broken(&contour.curves, breaks);
        }
        (pieces.outline(&contours), regions)
    }
}

/// The outline of an item for the default camera.
#[cfg(test)]
pub(crate) fn from_the_front(item: &VItem) -> Outline<'_> {
    let lens = Lens::new(&Camera::default()).expect("it is a camera");
    lens.face(item).expect("it is as it was")
}

/// Whether the ends of a subpath of an item differ only in the last bits, which a
/// zoom would turn into a gap.
fn are_same(own: &[Vec3]) -> bool {
    let most = |f: &dyn Fn(Vec3) -> Vec3| {
        let sizes = own.iter().map(|p| f(*p).abs().max_element());
        sizes.fold(0.0_f32, f32::max)
    };
    let gap = own[0].distance(own[own.len() - 1]);
    gap <= ROUNDING * most(&|p| p) && gap <= GAP * most(&|p| p - own[0])
}

/// Takes curves in front of the camera to the frame.
struct Pieces {
    optics: Optics,
    /// The view, and what a stroke needs around it.
    sides: [Half; 4],
    /// How far from the true curve a piece may be, in frame units.
    tolerance: f64,
}

/// A part of a curve and what it looks like in the frame.
struct Piece {
    /// Which of the curves that were asked for it comes from.
    of: usize,
    curve: Curve,
    points: [DVec2; 4],
    /// How far it is from the true curve, in frame units, as far as it matters.
    error: f64,
}

impl Pieces {
    /// The same `curves`, with an end wherever they go from one side to the other
    /// of one of `halves`, unless it is seen next to an end that there was: lyon
    /// takes both for one, and makes the corner at the first.
    fn broken(&self, curves: &[Curve], halves: &[Half]) -> Vec<Curve> {
        let mut out = Vec::with_capacity(curves.len() + 2);
        for curve in curves {
            let changes = |h: &Half| sign_changes(curve.points.map(|q| h.height(q)));
            let mut ends: Vec<f64> = halves.iter().flat_map(changes).collect();
            ends.retain(|t| {
                let at = self.optics.see(point_at(&curve.points, *t));
                let near = |q| at.distance(self.optics.see(q)) <= self.tolerance;
                !near(curve.points[0]) && !near(curve.points[3])
            });
            ends.sort_by(f64::total_cmp);
            let mut from = 0.0;
            for to in ends.into_iter().chain([1.0]) {
                if to > from {
                    out.push(curve.part(from, to));
                    from = to;
                }
            }
        }
        out
    }

    fn outline(&self, contours: &[Contour]) -> Outline<'static> {
        // the parts of a curve that was cut share its pieces
        let mut parts: BTreeMap<usize, Vec<(usize, Curve)>> = BTreeMap::new();
        let all = contours.iter().flat_map(|c| &c.curves).enumerate();
        for (i, curve) in all.filter(|(_, c)| c.is_part()) {
            parts.entry(curve.index()).or_default().push((i, *curve));
        }
        let mut cut: HashMap<usize, Vec<Piece>> = HashMap::new();
        let mut pieces = Vec::new();
        for parts in parts.into_values() {
            self.refine(parts, &mut pieces);
            for piece in pieces.drain(..) {
                cut.entry(piece.of).or_default().push(piece);
            }
        }

        let (mut points, mut spans) = (Vec::new(), Vec::new());
        let mut subpaths = Vec::with_capacity(contours.len());
        let mut i = 0;
        for contour in contours {
            let start = points.len();
            for curve in &contour.curves {
                let own = cut.get(&i).unwrap_or_else(|| {
                    pieces.clear();
                    self.refine([(i, *curve)], &mut pieces);
                    &pieces
                });
                i += 1;
                for piece in own {
                    points.extend(piece.points.map(|p| p.as_vec2().extend(0.0)));
                    spans.push(piece.curve.span);
                }
            }
            if points.len() > start {
                subpaths.push((start..points.len(), contour.closed));
            }
        }
        Outline {
            points: points.into(),
            subpaths,
            spans,
        }
    }

    /// Adds to `out` the pieces of `parts`, in order. The worst one is halved
    /// until all are near enough or there are [`MAX_PIECES`].
    fn refine(&self, parts: impl IntoIterator<Item = (usize, Curve)>, out: &mut Vec<Piece>) {
        out.extend(parts.into_iter().map(|(of, c)| self.piece(of, c)));
        while out.len() < MAX_PIECES {
            let errors = out.iter().map(|p| p.error).enumerate();
            let worst = errors.max_by(|a, b| a.1.total_cmp(&b.1));
            let Some((i, _)) = worst.filter(|(_, error)| *error > self.tolerance) else {
                break;
            };
            let Piece { of, curve, .. } = out[i];
            out[i] = self.piece(of, curve.part(0.0, 0.5));
            out.insert(i + 1, self.piece(of, curve.part(0.5, 1.0)));
        }
    }

    /// `curve` in the frame, as a single cubic.
    ///
    /// Without perspective that is the curve. With it, it is no longer a cubic
    /// one: the piece has its ends and its derivatives there, which is much
    /// nearer than projecting the control points.
    fn piece(&self, of: usize, curve: Curve) -> Piece {
        let q = &curve.points;
        let exact = |points| Piece {
            of,
            curve,
            points,
            error: 0.0,
        };
        if self.optics.k == 0.0 {
            return exact(q.map(|q| q.truncate()));
        }
        let (from, to) = (self.optics.see(q[0]), self.optics.see(q[3]));
        // out of the view only the side matters
        let unseen = |h: &Half| q.iter().all(|q| h.height(*q) < 0.0);
        if curve.is_straight() || self.sides.iter().any(unseen) {
            return exact([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|t| from.lerp(to, t)));
        }
        let w = |i: usize| self.optics.w(q[i].z);
        let points = [
            from,
            from + (q[1].truncate() - from * w(1)) / w(0),
            to + (q[2].truncate() - to * w(2)) / w(3),
            to,
        ];
        let off = |t: f64| {
            let near = point_at(&points.map(|p| p.extend(0.0)), t).truncate();
            near.distance(self.optics.see(point_at(q, t)))
        };
        Piece {
            of,
            curve,
            points,
            error: [0.25, 0.5, 0.75].map(off).into_iter().fold(0.0, f64::max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::*;

    fn camera(focus: Vec3, height: f32) -> Camera {
        let mut c = Camera::default();
        (c.focus, c.height) = (focus, height);
        c
    }

    fn view() -> View {
        View {
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn sees_what_the_camera_projects() {
        let cam = camera(Vec3::new(1.0, -2.0, 0.5), 3.0);
        let paint = Paint::gradient(LEFT, UP, [RED, BLUE]);
        let item = Circle::new(1.3).fill(paint, 1.0).build();
        let lens = Lens::new(&cam).unwrap();
        let seen = lens.project_item(&item, &view()).unwrap();
        let near = |a: Vec3, b: Vec3| {
            let b = cam.project(b).unwrap();
            assert!((a - b).truncate().length() < 1e-5, "{a} is not {b}");
        };
        for (a, b) in seen.outline.points.iter().zip(&item.points) {
            near(*a, *b);
        }
        let (from, length) = seen.fill.unwrap().gradient.expect("it has one");
        near(from.as_vec3(), LEFT);
        near((from + length).as_vec3(), UP);
    }

    #[test]
    fn a_plane_through_the_eye_has_few_breaks() {
        let mut cam = Camera::default();
        cam.fov = 1.0;
        let optics = Lens::new(&cam).unwrap().optics;
        for slope in [0.0, 1.0, 1e6, 1e20, 1e300, f64::INFINITY, f64::NAN] {
            let plane = Plane {
                center: DVec3::ZERO,
                normal: DVec3::X,
                offset: 0.0,
                w: 1.0,
                sine: 1.0,
                slope,
            };
            let breaks = plane.breaks(&optics, [-1e4, 1e4], 0.1);
            assert!(breaks.len() < 20, "{slope}: {}", breaks.len());
        }
    }

    #[test]
    fn a_zoom_does_not_open_what_is_closed() {
        let ends = |item: &VItem, focus: Vec3| {
            let lens = Lens::new(&camera(focus, 1e-3)).unwrap();
            let seen = lens.face(item).unwrap();
            let (range, closed) = seen.subpaths[0].clone();
            (seen.points[range.end - 1] - seen.points[0], closed)
        };
        let mut circle = Circle::new(3.0).build();
        let n = circle.points.len();
        circle.points[n - 1] = circle.points[0] + UP * 1e-6;
        assert_eq!(ends(&circle, ORIGIN), (Vec3::ZERO, true));
        // but a line stays a line, however short
        let far = RIGHT * 100.0;
        for (from, to) in [
            (ORIGIN, RIGHT * 1e-6),
            (RIGHT, RIGHT + UP * 1e-4),
            (far, far + UP * 5e-5),
        ] {
            let (gap, closed) = ends(&Line::new(from, to).build(), from);
            assert!(gap.length() > 1e-3 && !closed, "{from} to {to}");
        }
    }
}
