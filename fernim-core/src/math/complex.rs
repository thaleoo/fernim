//! [`Complex`]: a complex number, for functions of the plane.

use crate::item::ComplexTracker;
use glam::Vec3;
use std::f32::consts::{PI, TAU};
use std::ops::{Add, Div, Mul, Neg, Sub};

/// A complex number, `re + im·i`: a point of the XY plane that can be multiplied.
///
/// It is what [`apply_complex_fn`](crate::anim::AnimBuilder::apply_complex_fn) works with.
/// It adds, subtracts, multiplies and divides, also with an `f32`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let z = Complex::new(1.0, 2.0);
/// assert_eq!(z * z, Complex::new(-3.0, 4.0));
/// assert_eq!(1.0 + z * 2.0, Complex::new(3.0, 4.0));
/// assert!((Complex::new(0.0, PI).exp() + 1.0).abs() < 1e-6);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    /// Real part.
    pub re: f32,
    /// Imaginary part.
    pub im: f32,
}

impl Complex {
    /// The imaginary unit.
    pub const I: Self = Self::new(0.0, 1.0);

    /// Creates `re + im·i`.
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    /// The number with this absolute value and this angle in radians.
    pub fn polar(abs: f32, arg: f32) -> Self {
        let (sin, cos) = arg.sin_cos();
        Self::new(abs * cos, abs * sin)
    }

    /// Its distance to `0`.
    pub fn abs(self) -> f32 {
        self.re.hypot(self.im)
    }

    /// Its angle in radians, from `-PI` to `PI`. It is `0` for `0`.
    pub fn arg(self) -> f32 {
        self.im.atan2(self.re)
    }

    /// Its reflection across the real axis.
    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// `1 / z`. It is not finite for `0`.
    pub fn inv(self) -> Self {
        // of its size first, because neither its absolute value nor its square may fit in an
        // `f32`
        let size = self.re.abs().max(self.im.abs());
        let (re, im) = (self.re / size, self.im / size);
        let square = re * re + im * im;
        Self::new(re / square / size, -im / square / size)
    }

    /// `e^z`.
    pub fn exp(self) -> Self {
        Self::polar(self.re.exp(), self.im)
    }

    /// The natural logarithm whose imaginary part is from `-PI` to `PI`. It is not finite
    /// for `0`.
    pub fn ln(self) -> Self {
        Self::new(self.abs().ln(), self.arg())
    }

    /// The sine.
    pub fn sin(self) -> Self {
        let (sin, cos) = self.re.sin_cos();
        Self::new(sin * self.im.cosh(), cos * self.im.sinh())
    }

    /// The cosine.
    pub fn cos(self) -> Self {
        let (sin, cos) = self.re.sin_cos();
        Self::new(cos * self.im.cosh(), -sin * self.im.sinh())
    }

    /// The square root on the right half of the plane.
    pub fn sqrt(self) -> Self {
        Self::polar(self.abs().sqrt(), self.arg() / 2.0)
    }

    /// `z` to the power of a whole number.
    pub fn powi(self, n: i32) -> Self {
        let base = if n < 0 { self.inv() } else { self };
        let (mut left, mut square, mut out) = (n.unsigned_abs(), base, Self::new(1.0, 0.0));
        while left > 0 {
            if left & 1 == 1 {
                out = out * square;
            }
            left >>= 1;
            if left > 0 {
                square = square * square;
            }
        }
        out
    }

    /// `z` to the power of a real number, with the angle of [`arg`](Self::arg).
    pub fn powf(self, x: f32) -> Self {
        Self::polar(self.abs().powf(x), self.arg() * x)
    }

    /// What there is at `t` on the way to `z`, if the angle and the absolute value change evenly.
    /// It goes to the nearer side, and counterclockwise if both are as near.
    pub(crate) fn turned_to(self, z: Self, t: f32) -> Self {
        // the ends just as they are, and not from their angle
        if t == 0.0 {
            return self;
        }
        if t == 1.0 {
            return z;
        }
        let zero = Self::default();
        let from = if self == zero { z.arg() } else { self.arg() };
        let to = if z == zero { from } else { z.arg() };
        let mut angle = to - from;
        if angle > PI + HALF_TURN {
            angle -= TAU;
        } else if angle < HALF_TURN - PI {
            angle += TAU;
        }
        let abs = self.abs() + (z.abs() - self.abs()) * t;
        Self::polar(abs, from + angle * t)
    }
}

/// How far from half a turn an angle still is one, as `-1` may have a tiny imaginary part.
const HALF_TURN: f32 = 1e-5;

impl From<f32> for Complex {
    fn from(re: f32) -> Self {
        Self::new(re, 0.0)
    }
}

impl From<(f32, f32)> for Complex {
    /// `(re, im)`.
    fn from((re, im): (f32, f32)) -> Self {
        Self::new(re, im)
    }
}

impl From<ComplexTracker> for Complex {
    fn from(z: ComplexTracker) -> Self {
        Self::new(z.re, z.im)
    }
}

impl From<Complex> for ComplexTracker {
    fn from(z: Complex) -> Self {
        Self::new(z.re, z.im)
    }
}

impl From<Complex> for Vec3 {
    /// The point `(re, im, 0)`.
    fn from(z: Complex) -> Vec3 {
        Vec3::new(z.re, z.im, 0.0)
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, z: Self) -> Self {
        Self::new(self.re + z.re, self.im + z.im)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, z: Self) -> Self {
        Self::new(self.re - z.re, self.im - z.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, z: Self) -> Self {
        Self::new(
            self.re * z.re - self.im * z.im,
            self.re * z.im + self.im * z.re,
        )
    }
}

impl Div for Complex {
    type Output = Self;
    #[allow(clippy::suspicious_arithmetic_impl)] // the inverse has the care that it needs
    fn div(self, z: Self) -> Self {
        self * z.inv()
    }
}

impl Neg for Complex {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
}

/// The operations with an `f32` on either side.
macro_rules! with_real {
    ($($op:ident $f:ident),*) => {$(
        impl $op<f32> for Complex {
            type Output = Complex;
            fn $f(self, x: f32) -> Complex {
                $op::$f(self, Complex::from(x))
            }
        }

        impl $op<Complex> for f32 {
            type Output = Complex;
            fn $f(self, z: Complex) -> Complex {
                $op::$f(Complex::from(self), z)
            }
        }
    )*};
}
with_real!(Add add, Sub sub, Mul mul, Div div);
