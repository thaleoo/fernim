//! The shapes that explain a curve, on a [`PolarPlane`] and a [`ComplexPlane`].

use super::super::graph::{CurveFn, read};
use super::super::interval::pair;
use super::super::{ComplexPlane, CoordMap, CoordSystem, Interval, PolarPlane};
use super::{Area, AxisLine, Riemann, SlopeLine};
use crate::math::complex::Complex;
use crate::math::expr::Expr;
use crate::timeline::Handle;
use std::fmt;

/// What explains a curve `r = f(angle)`, as `explain` does with the axes.
macro_rules! explain_polar {
    ($(#[$about:meta])* $plane:ty, ($($me:tt)+) => $map:expr, $on:ty) => {
        $(#[$about])*
        impl $plane {
            /// The region between the center and the curve `r = f(angle)`, for an angle between two
            /// bounds in any order. See [`Area`] for its options.
            ///
            /// It is what a ray from the center sweeps, of area `∫ r² / 2`. Where `r` is negative,
            /// that is on the other side of the center, as the curve.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite.
            #[track_caller]
            pub fn area(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                angles: impl Into<Interval>,
            ) -> Area<$on> {
                Area::new($map, CurveFn::r_of_angle(f), None, pair(angles))
            }

            /// The region between the curves `r = f(angle)` and `r = g(angle)`, along each ray. If
            /// they cross, both sides of the crossing are filled. See [`Area`] for its options.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite.
            #[track_caller]
            pub fn area_between(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                g: impl Fn(f32) -> f32 + Send + Sync + 'static,
                angles: impl Into<Interval>,
            ) -> Area<$on> {
                let (f, g) = (CurveFn::r_of_angle(f), CurveFn::r_of_angle(g));
                Area::new($map, f, Some(g), pair(angles))
            }

            /// `n` sectors of a circle with the same angle, each one as far from the center as the
            /// curve `r = f(angle)`. See [`Riemann`] for its options.
            ///
            /// # Panics
            ///
            /// If the bounds are equal or not finite, or `n` is not between 1 and 100 000.
            #[track_caller]
            pub fn riemann(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                angles: impl Into<Interval>,
                n: usize,
            ) -> Riemann<$on> {
                Riemann::new($map, CurveFn::r_of_angle(f), pair(angles), n)
            }

            /// The line that touches the curve `r = f(angle)` at an angle. See [`SlopeLine`] for
            /// its options.
            ///
            /// Where the curve goes through the center it is the ray of that angle, also at the
            /// tip of a cardioid.
            pub fn tangent(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                angle: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::r_of_angle(f), angle, None)
            }

            /// The line through the points of the curve `r = f(angle)` at two angles. If they are
            /// the same place, it is the tangent. See [`SlopeLine`] for its options.
            pub fn secant(
                $($me)+,
                f: impl Fn(f32) -> f32 + Send + Sync + 'static,
                angle1: f32,
                angle2: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::r_of_angle(f), angle1, Some(angle2))
            }

            /// [`area`](Self::area) with the function as text, such as `"1 + cos(x)"`, where the
            /// angle is `x`: see [`Expr`] for what it can have.
            ///
            /// # Panics
            ///
            /// The same, and if the formula cannot be read.
            #[track_caller]
            pub fn area_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                angles: impl Into<Interval>,
            ) -> Area<$on> {
                Area::new($map, CurveFn::of_polar_expr(read(f)), None, pair(angles))
            }

            /// [`area_between`](Self::area_between) with the functions as text.
            ///
            /// # Panics
            ///
            /// The same, and if a formula cannot be read.
            #[track_caller]
            pub fn area_between_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                g: impl TryInto<Expr, Error: fmt::Display>,
                angles: impl Into<Interval>,
            ) -> Area<$on> {
                let (f, g) = (read(f), read(g));
                let (f, g) = (CurveFn::of_polar_expr(f), CurveFn::of_polar_expr(g));
                Area::new($map, f, Some(g), pair(angles))
            }

            /// [`riemann`](Self::riemann) with the function as text.
            ///
            /// # Panics
            ///
            /// The same, and if the formula cannot be read.
            #[track_caller]
            pub fn riemann_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                angles: impl Into<Interval>,
                n: usize,
            ) -> Riemann<$on> {
                Riemann::new($map, CurveFn::of_polar_expr(read(f)), pair(angles), n)
            }

            /// [`tangent`](Self::tangent) with the function as text.
            ///
            /// # Panics
            ///
            /// If the formula cannot be read.
            #[track_caller]
            pub fn tangent_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                angle: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::of_polar_expr(read(f)), angle, None)
            }

            /// [`secant`](Self::secant) with the function as text.
            ///
            /// # Panics
            ///
            /// If the formula cannot be read.
            #[track_caller]
            pub fn secant_expr(
                $($me)+,
                f: impl TryInto<Expr, Error: fmt::Display>,
                angle1: f32,
                angle2: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, CurveFn::of_polar_expr(read(f)), angle1, Some(angle2))
            }
        }
    };
}

explain_polar! {
    /// Shapes that explain a curve, as the plane is now. They do not follow it: for that, call
    /// the same method on the handle.
    PolarPlane, (&self) => self.coord_map(), CoordMap
}

explain_polar! {
    /// Shapes that explain a curve, attached to the plane when they are added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = PolarPlane().radius(3.0).on(&mut sc);
    /// let heart = |angle: f32| 1.0 + angle.cos();
    /// sc.play((Create(plane), Create(plane.plot(heart))));
    /// sc.play(FadeIn(plane.area(heart, 0.0..=PI / 2.0)));
    /// sc.play(Create(plane.tangent(heart, PI / 2.0).color(YELLOW)));
    /// ```
    Handle<PolarPlane>, (self) => self, Self
}

fn path(f: impl Fn(f32) -> Complex + Send + Sync + 'static) -> CurveFn {
    CurveFn::new(move |t| {
        let z = f(t);
        (z.re, z.im)
    })
}

/// What explains a path `z = f(t)`.
macro_rules! explain_complex {
    ($(#[$about:meta])* $plane:ty, ($($me:tt)+) => $map:expr, $on:ty) => {
        $(#[$about])*
        impl $plane {
            /// The line that touches the path `z = f(t)`, which is that of
            /// [`parametric`](Self::parametric), at a value of `t`. See [`SlopeLine`] for its
            /// options.
            pub fn tangent(
                $($me)+,
                f: impl Fn(f32) -> Complex + Send + Sync + 'static,
                t: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, path(f), t, None)
            }

            /// The line through the points of the path `z = f(t)` at two values of `t`. If they are
            /// the same place, it is the tangent. See [`SlopeLine`] for its options.
            pub fn secant(
                $($me)+,
                f: impl Fn(f32) -> Complex + Send + Sync + 'static,
                t1: f32,
                t2: f32,
            ) -> SlopeLine<$on> {
                SlopeLine::new($map, path(f), t1, Some(t2))
            }

            /// The line from the number `z` to the real axis, as long as its imaginary part. See
            /// [`AxisLine`] for its options.
            pub fn vertical_line(
                $($me)+,
                z: impl Into<Complex>,
            ) -> AxisLine<$on> {
                AxisLine::to_number($map, z.into(), true)
            }

            /// The line from the number `z` to the imaginary axis, as long as its real part. See
            /// [`AxisLine`] for its options.
            pub fn horizontal_line(
                $($me)+,
                z: impl Into<Complex>,
            ) -> AxisLine<$on> {
                AxisLine::to_number($map, z.into(), false)
            }
        }
    };
}

impl<S> AxisLine<S> {
    fn to_number(on: S, z: Complex, vertical: bool) -> Self {
        let mut line = Self::new(on, z.re, z.im, vertical);
        line.drawing.complex = true;
        line
    }
}

explain_complex! {
    /// Lines that explain a path or a number, as the plane is now. They do not follow it: for
    /// that, call the same method on the handle.
    ///
    /// There is no `area`: what a closed path has inside is the
    /// [`fill`](crate::coords::Curve::fill) of its [`parametric`](Self::parametric).
    ComplexPlane, (&self) => self.coord_map(), CoordMap
}

explain_complex! {
    /// Lines that explain a path or a number, attached to the plane when they are added.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = ComplexPlane().on(&mut sc);
    /// let circle = |t| Complex::polar(2.0, t);
    /// sc.play((Create(plane), Create(plane.parametric(circle, 0.0..=TAU))));
    /// sc.play(Create(plane.tangent(circle, 1.0).color(YELLOW)));
    /// sc.play(Create(plane.vertical_line(circle(1.0)).dashed()));
    /// ```
    Handle<ComplexPlane>, (self) => self, Self
}
