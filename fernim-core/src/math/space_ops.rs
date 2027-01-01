//! What a figure of plane geometry needs and [`glam`] does not have.
//!
//! The rest is in `Vec3` and `Vec2`, such as `a.angle_between(b)`, `a.midpoint(b)`,
//! `p.project_onto(v)` or `Mat3::from_axis_angle(axis, angle) * p`.

use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// The point of the XY plane where two lines cross, each through two points. `None` if they are
/// parallel.
///
/// ```
/// use fernim_core::math::space_ops::line_intersection;
/// use fernim_core::prelude::*;
///
/// let p = line_intersection((LEFT, RIGHT), (DOWN, UP));
/// assert!((p.unwrap() - ORIGIN).length() < 1e-5);
/// assert_eq!(line_intersection((LEFT, RIGHT), (UL, UR)), None);
/// ```
pub fn line_intersection(line1: (Vec3, Vec3), line2: (Vec3, Vec3)) -> Option<Vec3> {
    let xd = (line1.0.x - line1.1.x, line2.0.x - line2.1.x);
    let yd = (line1.0.y - line1.1.y, line2.0.y - line2.1.y);

    let det = |a: (f32, f32), b: (f32, f32)| a.0 * b.1 - a.1 * b.0;

    let div = det(xd, yd);
    if div.abs() < f32::EPSILON {
        return None;
    }

    let d = (
        det((line1.0.x, line1.0.y), (line1.1.x, line1.1.y)),
        det((line2.0.x, line2.0.y), (line2.1.x, line2.1.y)),
    );

    Some(Vec3::new(det(d, xd) / div, det(d, yd) / div, 0.0))
}

/// The point of the segment from `a` to `b` that is nearest to `p`.
///
/// ```
/// use fernim_core::math::space_ops::closest_point_on_line;
/// use fernim_core::prelude::*;
///
/// assert_eq!(closest_point_on_line(LEFT, RIGHT, UP), ORIGIN);
/// assert_eq!(closest_point_on_line(LEFT, RIGHT, RIGHT * 5.0), RIGHT);
/// ```
pub fn closest_point_on_line(a: Vec3, b: Vec3, p: Vec3) -> Vec3 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < f32::EPSILON {
        return a;
    }
    let t = (p - a).dot(ab) / len_sq;
    a + ab * t.clamp(0.0, 1.0)
}

/// Whether `p` is inside the triangle `abc` or on its sides.
///
/// ```
/// use fernim_core::math::space_ops::is_inside_triangle;
/// use fernim_core::prelude::*;
///
/// let (a, b, c) = (Vec2::ZERO, Vec2::X, Vec2::Y);
/// assert!(is_inside_triangle(Vec2::new(0.2, 0.2), a, b, c));
/// assert!(!is_inside_triangle(Vec2::new(1.0, 1.0), a, b, c));
/// ```
pub fn is_inside_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let sides = [(a, b), (b, c), (c, a)].map(|(from, to)| (p - from).perp_dot(to - p));
    sides.iter().all(|d| *d >= 0.0) || sides.iter().all(|d| *d <= 0.0)
}

/// How many times the line through `points` goes around the origin, counter-clockwise. It is
/// negative if it goes clockwise.
///
/// ```
/// use fernim_core::math::space_ops::winding_number;
/// use fernim_core::prelude::*;
///
/// assert!((winding_number(&[DR, UR, UL, DL, DR]) - 1.0).abs() < 1e-4);
/// ```
pub fn winding_number(points: &[Vec3]) -> f32 {
    let angle = |p: Vec3| p.y.atan2(p.x);
    let turns = points
        .windows(2)
        .map(|w| (angle(w[1]) - angle(w[0]) + PI).rem_euclid(TAU) - PI);
    turns.sum::<f32>() / TAU
}

/// `n` directions evenly spread around the origin, counter-clockwise from `start`.
///
/// ```
/// use fernim_core::math::space_ops::compass_directions;
/// use fernim_core::prelude::*;
///
/// let all = compass_directions(4, RIGHT);
/// for (d, want) in all.iter().zip([RIGHT, UP, LEFT, DOWN]) {
///     assert!((*d - want).length() < 1e-5);
/// }
/// ```
pub fn compass_directions(n: usize, start: Vec3) -> Vec<Vec3> {
    let angle = TAU / n as f32;
    (0..n)
        .map(|k| Quat::from_rotation_z(k as f32 * angle) * start)
        .collect()
}
