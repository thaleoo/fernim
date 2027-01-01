//! For the tests that look at the points of a curve.

use glam::Vec3;

/// The point of a cubic Bézier curve at `t`.
pub fn bezier(c: &[Vec3], t: f32) -> Vec3 {
    let [a, b, c, d] = [c[0], c[1], c[2], c[3]];
    let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
    ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
}
