//! What a function does to curves and to coordinates.

use super::{VItem, Visual, for_family_mut};
use crate::math::bezier::bezier;
use glam::Vec3;

/// The longest piece of a curve that a function bends, in units, and into how many it is divided
/// at most.
pub(crate) const BEND_LEN: f32 = 0.25;
pub(crate) const BEND_PARTS: usize = 64;

/// Divides the long curves of the family that `f` bends.
pub(super) fn divide_bent(v: &mut VItem, f: &impl Fn(Vec3) -> Vec3) {
    for_family_mut(v, &mut |v| {
        if has_bent_curves(v, f) {
            v.split_own_curves(BEND_LEN, BEND_PARTS, &Vec3::length);
        }
    });
}

/// Whether some curve of `v`, without its children, is not taken by `f` to that of its four
/// points.
fn has_bent_curves(v: &VItem, f: &impl Fn(Vec3) -> Vec3) -> bool {
    /// A quarter of a pixel in a video of 1080 rows.
    const SEEN: f32 = 0.002;
    v.curves().chunks_exact(4).any(|c| {
        let c = [c[0], c[1], c[2], c[3]];
        let moved = c.map(f);
        let length: f32 = c.windows(2).map(|side| side[0].distance(side[1])).sum();
        // as many as the pieces that it would have
        let parts = ((length / BEND_LEN).ceil() as usize).clamp(2, BEND_PARTS);
        (1..parts).any(|i| {
            let t = i as f32 / parts as f32;
            f(bezier(&c, t)).distance(bezier(&moved, t)) > SEEN
        })
    })
}

/// Applies `f` to every point of the family, as [`VItem::map_points`].
///
/// The marks of a coordinate system tell where its coordinates are, evenly between a corner and
/// the ends of its axes. A function that bends it leaves no such thing, so then they stay where
/// they were, and what is placed with them goes on as it was.
pub(crate) fn map_points_of(item: &mut impl Visual, f: &impl Fn(Vec3) -> Vec3) {
    let count = item.coordinate_marks();
    let root = item.root_mut();
    if !are_bent(root.marks.get(..count).unwrap_or_default(), f) {
        root.map_points(f);
        return;
    }
    for_family_mut(root, &mut |v| {
        let marks = std::mem::take(&mut v.marks);
        v.apply_own_fn(f);
        v.marks = marks;
    });
}

/// Whether `f` takes some place between `marks`, a corner and the ends of the axes that start
/// there, to another one than where they go tells.
fn are_bent(marks: &[Vec3], f: &impl Fn(Vec3) -> Vec3) -> bool {
    /// In how many parts each axis is looked at.
    const PARTS: usize = 6;
    let Some((corner, ends)) = marks.split_first() else {
        return false;
    };
    let moved = f(*corner);
    let sides: Vec<_> = (ends.iter())
        .map(|end| (*end - *corner, f(*end) - moved))
        .collect();
    let size = (sides.iter()).fold(1.0, |size: f32, side| size.max(side.1.length()));
    let places = (PARTS + 1).pow(sides.len() as u32);
    (0..places).any(|place| {
        let (mut before, mut after, mut left) = (*corner, moved, place);
        for (side, new) in &sides {
            let part = (left % (PARTS + 1)) as f32 / PARTS as f32;
            left /= PARTS + 1;
            before += *side * part;
            after += *new * part;
        }
        // one that is not finite is as if it was bent
        let off = f(before).distance(after);
        off.is_nan() || off > size * 1e-4
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::consts::{DOWN, LEFT, OUT, RIGHT, UP};

    #[test]
    fn only_what_is_not_even_bends() {
        let marks = [
            LEFT + DOWN,
            RIGHT * 5.0 + DOWN,
            LEFT + UP * 3.0,
            LEFT + DOWN + OUT,
        ];
        for count in [3, 4] {
            let bent = |f: fn(Vec3) -> Vec3| are_bent(&marks[..count], &f);
            assert!(!bent(|p| p));
            assert!(!bent(|p| Vec3::new(3.0 - p.y, p.x * 2.0 + p.y, p.z) + UP));
            assert!(!bent(|_| UP));
            assert!(bent(|p| p + UP * 0.1 * p.x.sin()));
            assert!(bent(|p| p / p.length()));
            assert!(bent(|p| Vec3::new(p.x * p.y, p.y, 0.0)));
        }
        assert!(!are_bent(&[], &|p| p * p));
    }
}
