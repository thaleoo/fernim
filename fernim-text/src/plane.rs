//! Finding out where a drawing has gone, from the layout it was drawn from.

use fernim_core::item::VItem;
use glam::{DVec2, DVec3, Vec3};
use std::ops::Range;

/// One piece of a layout: `outline` moved `x` to the right.
pub(crate) struct Slot<'a> {
    pub(crate) outline: &'a VItem,
    pub(crate) x: f64,
}

impl Slot<'_> {
    pub(crate) fn local(&self, p: Vec3) -> DVec2 {
        DVec2::new(self.x + f64::from(p.x), f64::from(p.y))
    }

    pub(crate) fn draw(&self, map: &Plane) -> VItem {
        let mut v = self.outline.clone();
        for p in &mut v.points {
            *p = map.at(self.local(*p)).as_vec3();
        }
        v
    }
}

/// An affine map from the plane of a layout to the scene. The glyphs are flat,
/// so the image of the third axis would never be used.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub(crate) origin: DVec3,
    pub(crate) x: DVec3,
    pub(crate) y: DVec3,
}

impl Plane {
    pub(crate) fn at(&self, p: DVec2) -> DVec3 {
        self.origin + self.x * p.x + self.y * p.y
    }

    /// It as `VItem::put_on_plane` takes it.
    pub(crate) fn axes(&self) -> [Vec3; 3] {
        [self.origin, self.x, self.y].map(|p| p.as_vec3())
    }

    /// The point that goes to `p`, or to the nearest one to it; `None` if the plane goes to
    /// a line or to a point.
    pub(crate) fn before(&self, p: DVec3) -> Option<DVec2> {
        let (xx, xy, yy) = (self.x.dot(self.x), self.x.dot(self.y), self.y.dot(self.y));
        let det = xx * yy - xy * xy;
        let (a, b) = ((p - self.origin).dot(self.x), (p - self.origin).dot(self.y));
        let q = DVec2::new(a * yy - b * xy, b * xx - a * xy) / det;
        (det > 0.0 && q.is_finite()).then_some(q)
    }

    /// The map that takes three points to three others; `None` if the first
    /// three are on a line.
    fn through(from: [DVec2; 3], to: [DVec3; 3]) -> Option<Self> {
        let (u, v) = (from[1] - from[0], from[2] - from[0]);
        let det = u.perp_dot(v);
        if det == 0.0 {
            return None;
        }
        let (iu, iv) = (to[1] - to[0], to[2] - to[0]);
        let x = (iu * v.y - iv * u.y) / det;
        let y = (iv * u.x - iu * v.x) / det;
        let origin = to[0] - x * from[0].x - y * from[0].y;
        Some(Self { origin, x, y })
    }

    pub(crate) fn lerp(&self, other: &Self, t: f64) -> Self {
        Self {
            origin: self.origin.lerp(other.origin, t),
            x: self.x.lerp(other.x, t),
            y: self.y.lerp(other.y, t),
        }
    }
}

/// Three points of `slots[pieces]` far from each other and not on a line, as
/// (piece, point) indices.
pub(crate) fn spread(slots: &[Slot], pieces: Range<usize>) -> Option<[(usize, usize); 3]> {
    let points: Vec<((usize, usize), DVec2)> = pieces
        .flat_map(|i| {
            let s = &slots[i];
            let points = s.outline.points.iter().enumerate();
            points.map(move |(j, p)| ((i, j), s.local(*p)))
        })
        .collect();
    let farthest = |by: &dyn Fn(DVec2) -> f64| {
        let max = points.iter().max_by(|a, b| by(a.1).total_cmp(&by(b.1)));
        max.copied()
    };
    let a = farthest(&|p| -p.x)?;
    let b = farthest(&|p| p.distance_squared(a.1))?;
    let c = farthest(&|p| (b.1 - a.1).perp_dot(p - a.1).abs())?;
    ((b.1 - a.1).perp_dot(c.1 - a.1) != 0.0).then_some([a.0, b.0, c.0])
}

/// Whether `child` is `slot` drawn through `map`, up to `f32` noise.
fn drawn_through(map: &Plane, slot: &Slot, child: &VItem) -> bool {
    let scale = map.x.length().max(map.y.length());
    let size = f64::from(slot.outline.width().max(slot.outline.height()));
    let same = |(l, p): (&Vec3, &Vec3)| {
        let p = p.as_dvec3();
        map.at(slot.local(*l)).distance(p) <= 1e-3 * scale * size + 1e-5 * p.length()
    };
    let points = &slot.outline.points;
    let drawn = child.curves();
    points.len() == drawn.len() && points.iter().zip(drawn).all(same)
}

/// Finds the affine map that took `slots` to `children`.
///
/// Three points of the whole layout decide it. If the result does not hold
/// for at least half of the pieces, some piece was edited on its own (or this
/// is no longer that drawing), and each piece is asked in turn. `None` if no
/// map suits half of them.
pub(crate) fn fit(slots: &[Slot], children: &[VItem]) -> Option<Plane> {
    let n = slots.len();
    if n != children.len() {
        return None;
    }
    std::iter::once(0..n)
        .chain((0..n).map(|i| i..i + 1))
        .filter_map(|pieces| {
            let refs = spread(slots, pieces)?;
            let mut to = [DVec3::ZERO; 3];
            for (to, (i, j)) in to.iter_mut().zip(refs) {
                *to = children[i].curves().get(j)?.as_dvec3();
            }
            let from = refs.map(|(i, j)| slots[i].local(slots[i].outline.points[j]));
            Plane::through(from, to)
        })
        .find(|map| {
            let pieces = slots.iter().zip(children);
            2 * pieces.filter(|(s, c)| drawn_through(map, s, c)).count() >= n
        })
}
