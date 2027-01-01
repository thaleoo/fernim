//! Functions of a complex number that move the points of an item.

use super::AnimBuilder;
use crate::item::{VItem, Visual};
use crate::math::complex::Complex;
use glam::Vec3;

/// `f` as a function of the points of the scene, which keep their depth.
fn on_points(f: impl Fn(Complex) -> Complex) -> impl Fn(Vec3) -> Vec3 {
    move |p| {
        let z = f(Complex::new(p.x, p.y));
        Vec3::new(z.re, z.im, p.z)
    }
}

impl<T: Visual> AnimBuilder<T> {
    /// Takes every point `x + y·i` of the plane to `f(x + y·i)`. The depth stays.
    ///
    /// It is an [`apply_fn`](Self::apply_fn), so what it says of long curves and of points
    /// that are not finite is also true here.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let line = sc.add(Line(ORIGIN, UP * PI));
    /// sc.play(line.anim().apply_complex_fn(|z| z.exp())); // half a turn, from 1 to -1
    /// let arc = sc.get(line);
    /// assert!((arc.points[0] - RIGHT).length() < 1e-4);
    /// assert!((arc.point_from_proportion(0.5) - UP).length() < 1e-2);
    /// ```
    pub fn apply_complex_fn(self, f: impl Fn(Complex) -> Complex + Send + Sync + 'static) -> Self {
        self.apply_fn(on_points(f))
    }
}

impl VItem {
    /// Takes every point `x + y·i` of the family to `f(x + y·i)`. The depth stays.
    ///
    /// Only the control points move, as in [`apply_fn`](Self::apply_fn).
    pub fn apply_complex_fn(&mut self, f: impl Fn(Complex) -> Complex) -> &mut Self {
        self.apply_fn(&on_points(f))
    }
}
