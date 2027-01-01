//! [`Around`]: where an item is, for what goes around it.

use super::Camera;
use crate::anim::flat_within;
use crate::item::{Kind, Placed, VItem};
use crate::math::bezier::bezier;
use glam::{Quat, Vec2, Vec3};

/// In how many parts each curve is measured.
const STEPS: usize = 16;

/// The points that say where `members` are. Those of curves are on them: the points that
/// control them may be farther.
pub(crate) fn places(members: &[(VItem, Placed)]) -> Vec<(Vec3, Placed)> {
    let mut out = Vec::new();
    for (v, placed) in members.iter().filter(|(v, _)| v.kind.has_size()) {
        let mut add = |p: Vec3| out.extend(p.is_finite().then_some((p, *placed)));
        if v.kind != Kind::Curves {
            v.kind.places(&v.points).iter().copied().for_each(&mut add);
        }
        for c in v.curves().chunks_exact(4) {
            // the ends are not calculated, so that what is flat stays flat
            add(c[0]);
            for i in 1..STEPS {
                add(bezier(c, i as f32 / STEPS as f32));
            }
            add(c[3]);
        }
    }
    out
}

/// The corners of the box of some points, which are finite.
fn corners(points: impl IntoIterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    let points = points.into_iter().map(|p| (p, p));
    points.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The plane where something is.
enum Plane {
    /// The XY plane, or one parallel to it.
    Flat,
    /// Some other one, with this normal.
    Other(Vec3),
}

/// Towards where the normals of the planes point, as far as they can: up and a little
/// towards where the camera is when it is tilted. For the normal of a wall, up is only
/// rounding. It is not perpendicular to that of any wall in a usual position.
const FRONT: Vec3 = Vec3::new(0.04, -0.09, 1.0);

/// A plane is steep if the vertical part of its normal is less than this, which is that of
/// some 49 degrees. It is not that of 45, which would depend on the rounding.
const STEEP: f32 = 0.65;

/// Like it, for one that is almost flat, up to some 6 degrees: which direction of it is
/// horizontal may be only rounding.
const ALMOST_FLAT: f32 = 0.995;

/// A direction that goes less than this along a plane, as a fraction of it, does not say
/// where to go on it.
const SIDEWAYS: f32 = 1e-3;

/// How much smaller has to be a box to be better than another one.
const BETTER: f32 = 0.99;

impl Plane {
    /// The one where `points` are, whose box goes from `lo` to `hi`. `None` if there is no
    /// such plane, or more than one and none of them is flat.
    fn of(points: &[Vec3], (lo, hi): (Vec3, Vec3)) -> Option<Self> {
        let within = flat_within(lo, hi);
        if hi.z - lo.z <= within {
            return Some(Self::Flat);
        }
        let from = *points.first()?;
        let ways = || points.iter().map(|p| *p - from);
        let longest = |a: Vec3, b: Vec3| if b.length() > a.length() { b } else { a };
        let along = ways().reduce(longest)?.normalize();
        let across = ways().map(|v| v.reject_from_normalized(along));
        let across = across.reduce(longest)?;
        if across.length() <= within {
            return None; // a line
        }
        let normal = along.cross(across).normalize();
        if ways().any(|v| v.dot(normal).abs() > within) {
            return None;
        }
        let is_back = normal.dot(FRONT) < 0.0;
        Some(Self::Other(if is_back { -normal } else { normal }))
    }

    /// What goes around `points`, which are on it.
    fn around(&self, points: &[Vec3]) -> Option<Around> {
        let fit = |axes| Around::fit(points, Placed::World, axes);
        let Self::Other(normal) = *self else {
            return fit([Vec3::X, Vec3::Y]);
        };
        let turn = Quat::from_rotation_arc(Vec3::Z, normal);
        let turned = fit([turn * Vec3::X, turn * Vec3::Y])?;
        if normal.z.abs() > ALMOST_FLAT {
            return Some(turned);
        }
        let right = Vec3::Z.cross(normal).normalize();
        let level = fit([right, normal.cross(right)])?;
        let (usual, other) = if normal.z.abs() < STEEP {
            (level, turned)
        } else {
            (turned, level)
        };
        let area = |a: &Around| a.half.x * a.half.y;
        let is_better = area(&other) < BETTER * area(&usual);
        Some(if is_better { other } else { usual })
    }
}

/// The place of an item, and the plane where what goes around it is drawn.
pub(crate) struct Around {
    /// The placement of what is drawn.
    pub(crate) placed: Placed,
    pub(crate) center: Vec3,
    /// The directions to the right and up, of length 1.
    pub(crate) axes: [Vec3; 2],
    /// Half of the size of the item.
    pub(crate) half: Vec2,
    /// That of the circle with the same center that contains it.
    pub(crate) radius: f32,
    /// How many times larger than `half` are the radii of the ellipse that contains it.
    pub(crate) stretch: f32,
    /// The points of the item on the plane.
    points: Vec<Vec3>,
}

impl Around {
    /// Around a point, facing the camera if it is in the scene.
    pub(crate) fn point(center: Vec3, placed: Placed) -> Self {
        Self {
            placed: match placed {
                Placed::World => Placed::Facing(center),
                Placed::Screen | Placed::Facing(_) => placed,
            },
            center,
            axes: [Vec3::X, Vec3::Y],
            half: Vec2::ZERO,
            radius: 0.0,
            stretch: 1.0,
            points: vec![center],
        }
    }

    /// Around `points`, which are on a plane with these axes.
    fn fit(points: &[Vec3], placed: Placed, axes: [Vec3; 2]) -> Option<Self> {
        let [right, up] = axes;
        let on_plane = |p: &Vec3| Vec2::new(p.dot(right), p.dot(up));
        let (lo, hi) = corners(points.iter().map(|p| on_plane(p).extend(0.0)))?;
        let (lo, hi) = (lo.truncate(), hi.truncate());
        let (middle, half) = (lo * 0.5 + hi * 0.5, hi * 0.5 - lo * 0.5);
        let (mut radius, mut stretch) = (0.0f32, 1.0f32);
        for p in points {
            let v = on_plane(p) - middle;
            let part = |x: f32, half: f32| if half > 0.0 { x / half } else { 0.0 };
            radius = radius.max(v.length());
            stretch = stretch.max(Vec2::new(part(v.x, half.x), part(v.y, half.y)).length());
        }
        let normal = right.cross(up);
        let depth = points.first()?.dot(normal);
        Some(Self {
            placed,
            center: right * middle.x + up * middle.y + normal * depth,
            axes,
            half,
            radius,
            stretch,
            points: points.to_vec(),
        })
    }

    /// The same with other axes: the second one goes towards `direction`, as far as it can on
    /// this plane. If it cannot, `direction` is one of the frame, and `DOWN` if it is not that
    /// either.
    pub(crate) fn toward(&self, direction: Vec3) -> Option<Self> {
        let [right, up] = self.axes;
        let way = |v: Vec2| (v.length() > SIDEWAYS * direction.length()).then(|| v.normalize());
        let on_plane = way(Vec2::new(direction.dot(right), direction.dot(up)));
        let way = on_plane.or_else(|| way(direction.truncate()));
        let way = way.unwrap_or(Vec2::NEG_Y);
        let axes = [right * way.y - up * way.x, right * way.x + up * way.y];
        Self::fit(&self.points, self.placed, axes)
    }

    /// Around what `cam` sees of `members`. It is placed as they are, but faces the camera
    /// from their center if they are in the scene or do not have the same placement. `None`
    /// if nothing is seen.
    pub(crate) fn seen(members: &[(VItem, Placed)], cam: &Camera) -> Option<Self> {
        Self::seen_places(&places(members), cam)
    }

    /// [`seen`](Self::seen), for what [`places`] gives.
    fn seen_places(places: &[(Vec3, Placed)], cam: &Camera) -> Option<Self> {
        let placed = places.first()?.1;
        let is_flat = placed != Placed::World && places.iter().all(|p| p.1 == placed);
        let axes = [Vec3::X, Vec3::Y];
        if is_flat {
            let points: Vec<Vec3> = places.iter().map(|p| p.0).collect();
            return Self::fit(&points, placed, axes);
        }
        let in_frame = places.iter().filter_map(|(p, placed)| placed.see(*p, cam));
        let in_frame: Vec<Vec3> = in_frame.map(|p| p.extend(0.0)).collect();
        let (lo, hi) = corners(in_frame.iter().copied())?;
        let middle = lo * 0.5 + hi * 0.5;
        let (lo, hi) = corners(places.iter().map(|p| p.0))?;
        let center = lo * 0.5 + hi * 0.5;
        // the center may be behind the camera although a part of the item is not
        let (pivot, at) = match Placed::World.see(center, cam) {
            Some(at) => (center, at.extend(0.0)),
            None => (cam.unproject(middle.truncate()), middle),
        };
        let points: Vec<Vec3> = in_frame.into_iter().map(|p| pivot + (p - at)).collect();
        Self::fit(&points, Placed::Facing(pivot), axes)
    }

    /// Around `members` on the plane where they are, or as [`seen`](Self::seen) if they are
    /// not on one of the scene.
    pub(crate) fn on_plane(members: &[(VItem, Placed)], cam: &Camera) -> Option<Self> {
        Self::on_plane_of(&places(members), cam)
    }

    /// [`on_plane`](Self::on_plane), for what [`places`] gives.
    pub(crate) fn on_plane_of(places: &[(Vec3, Placed)], cam: &Camera) -> Option<Self> {
        if places.iter().all(|p| p.1 == Placed::World) {
            let points: Vec<Vec3> = places.iter().map(|p| p.0).collect();
            let ends = corners(points.iter().copied())?;
            if let Some(plane) = Plane::of(&points, ends) {
                return plane.around(&points);
            }
        }
        Self::seen_places(places, cam)
    }

    /// The point that is this far from the center, to the right and up.
    fn at(&self, p: Vec2) -> Vec3 {
        let [right, up] = self.axes;
        self.center + right * p.x + up * p.y
    }

    /// `v`, which is on the XY plane around the origin, taken to this place.
    pub(crate) fn place(&self, mut v: VItem, z_index: i32) -> VItem {
        v.map_points(&|p| self.at(p.truncate()));
        self.placed.set_on(&mut v);
        v.z_index = z_index;
        v
    }

    /// Like [`place`](Self::place), for an item of its own: in the scene it has no placement,
    /// so that it takes that of a group it is in.
    pub(crate) fn place_own(&self, v: VItem, z_index: i32) -> VItem {
        let mut v = self.place(v, z_index);
        if self.placed == Placed::World {
            v.placement = None;
        }
        v
    }
}
