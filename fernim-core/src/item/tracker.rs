//! Numeric trackers: items that hold a value and draw nothing.

use super::{Interpolate, Item};
#[cfg(feature = "files")]
use crate::anim::AnimBuilder;
use crate::math::complex::Complex;
use crate::scene::{Run, RunUntil, Runs, Words};
use crate::timeline::Handle;
use glam::Vec3;

/// A scalar value that can be animated.
///
/// [`x.anim().value(3.0)`](crate::anim::AnimBuilder::value) takes it to a value, and
/// [`x.run(2.0)`](Handle::run) makes it go on by itself.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let t = ValueTracker(0.0).interpolate(&ValueTracker(10.0), 0.25);
/// assert_eq!(t.value(), 2.5);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ValueTracker {
    /// Current value.
    pub value: f32,
}

impl ValueTracker {
    /// Creates a tracker holding `value`.
    pub fn new(value: f32) -> Self {
        Self { value }
    }

    /// The current value. In a scene, `sc.value(t)` and `cx.value(t)` are shorter than getting the
    /// tracker for it.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Changes the value at once, as in `sc.set(t, |t| t.set_value(2.0))`.
    pub fn set_value(&mut self, value: f32) {
        self.value = value;
    }
}

/// An item that has a value: a [`struct@ValueTracker`], a [`struct@ComplexTracker`] or a `DecimalNumber`.
///
/// [`Scene::value`](crate::scene::Scene::value) and
/// [`UpdateCx::value`](crate::scene::UpdateCx::value) read it. A type of yours can have one:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::item::{HasValue, RenderList};
///
/// #[derive(Clone)]
/// struct Clock(f32);
///
/// impl Item for Clock {
///     fn render(&self, _: &mut RenderList) {}
/// }
///
/// impl HasValue for Clock {
///     type Value = f32;
///     fn item_value(&self) -> f32 {
///         self.0
///     }
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let clock = sc.add(Clock(3.0));
/// assert_eq!(sc.value(clock), 3.0);
/// ```
pub trait HasValue: Item {
    /// The type of the value.
    type Value;
    /// The value that it has.
    fn item_value(&self) -> Self::Value;
}

impl HasValue for ValueTracker {
    type Value = f32;
    fn item_value(&self) -> f32 {
        self.value
    }
}

impl HasValue for ComplexTracker {
    type Value = Complex;
    fn item_value(&self) -> Complex {
        self.value()
    }
}

impl Item for ValueTracker {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "" => Some(self.value.into()),
            _ => None,
        }
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_bare("ValueTracker", self)
    }

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        let arg = |name| crate::file::args(name, args);
        Ok(match name {
            "value" => b.value(arg(name)?),
            "increment" => b.increment(arg(name)?),
            _ => return Err(crate::file::no_step(name)),
        })
    }
}

impl Interpolate for ValueTracker {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self::new(self.value + (other.value - self.value) * t)
    }
}

impl Runs for ValueTracker {
    const WORDS: Words = Words {
        run: "run",
        runs: "runs",
        value: "value",
        stop: "`run(0.0)` or `run_until`",
        all: "`run` or `run_until`",
    };
    fn read(&self) -> f64 {
        self.value.into()
    }
    fn put(&mut self, value: f64) {
        self.value = value as f32;
    }
    fn from_rest(_: f64) -> f64 {
        1.0
    }
}

impl Handle<ValueTracker> {
    /// Makes the value go on by itself, at `speed` per second, during all the `play`s and
    /// `wait`s that follow. `run(0.0)` stops it.
    ///
    /// The animation is the change of speed, from the one that it has: it lasts 1 s, unless
    /// there is a [`duration`](Run::duration), and is as slow at the start as at the end. With
    /// [`until`](Run::until) it gets to a value with that speed.
    ///
    /// A wheel that rolls:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(-3.0));
    /// sc.add(Redraw(move |cx| {
    ///     let x = cx.value(x);
    ///     let wheel = vgroup![Circle(1.0), Line(ORIGIN, UP)];
    ///     wheel.rotate(-x).shift(RIGHT * x)
    /// }));
    /// sc.play(x.run(2.0)); // it starts, and goes 1 unit
    /// sc.wait(1.5); // it goes on
    /// sc.play(x.run(0.0)); // it stops
    /// assert!((sc.value(x) - 2.0).abs() < 1e-4);
    /// ```
    ///
    /// # While it goes on
    ///
    /// The value is that of each instant, and any other thing can be animated meanwhile. What
    /// changes the value itself panics: [`value`](crate::anim::AnimBuilder::value),
    /// `increment`, [`to`](crate::anim::AnimBuilder::to), an animation of yours and
    /// [`Scene::set`](crate::scene::Scene::set). The updaters of the item act on top, and
    /// [`Scene::clear_updaters`](crate::scene::Scene::clear_updaters) does not stop it. Once it has
    /// stopped, it is as any other value.
    ///
    /// # Panics
    ///
    /// When played, if `speed` is not finite, if the value is
    /// [simulated](crate::scene::Scene::simulate), or if another animation changes it or its
    /// speed at the same time.
    pub fn run(self, speed: f32) -> Run {
        Run::new(self, speed)
    }

    /// Takes the value to `value` and leaves it there.
    ///
    /// If it [goes on by itself](Self::run), it keeps its speed and slows down in the last
    /// second. If not, it starts and ends slowly, and lasts 1 s. With a
    /// [`duration`](RunUntil::duration) it gets there just in that time.
    ///
    /// How long it takes is known when the `play` begins. In a
    /// [`Succession`](struct@crate::anim::Succession), after something that changes the value or
    /// its speed, give it a duration.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// sc.play(x.run(2.0));
    /// sc.wait(1.0);
    /// sc.play(x.run_until(10.0)); // 7 units: 3 s at 2 per second, and 1 s to stop
    /// assert_eq!((sc.value(x), sc.time()), (10.0, 6.0));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`run`](Self::run), and if `value` is not ahead of a value that goes on by itself.
    #[track_caller]
    pub fn run_until(self, value: f32) -> RunUntil {
        RunUntil::new(self, value)
    }
}

/// A complex number (`re + im·i`) that can be animated.
///
/// In a scene, `sc.value(z)` and `cx.value(z)` give it as a [`Complex`], to calculate with it and
/// to place things [at it](crate::coords::ComplexPlane::c2p). Its animations are
/// [`value`](crate::anim::AnimBuilder::value) and `increment`, which go in a straight line, and
/// `turn_to` and `rotate`, which go around `0`.
///
/// A number and its square:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = sc.add(ComplexPlane());
/// let z = sc.add(ComplexTracker(1.0, 0.0));
/// sc.add(Redraw(move |cx| {
///     let (z, plane) = (cx.value(z), cx.get(plane));
///     vgroup![Dot(plane.c2p(z)), Dot(plane.c2p(z * z)).color(YELLOW)]
/// }));
/// sc.play(z.anim().value(Complex::new(1.5, 0.5)));
/// sc.play(z.anim().turn_to(Complex::I)); // around 0
/// assert_eq!(sc.value(z), Complex::I);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ComplexTracker {
    /// Real part.
    pub re: f32,
    /// Imaginary part.
    pub im: f32,
}

impl ComplexTracker {
    /// Creates a tracker holding `re + im·i`.
    pub fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    /// The current number. In a scene, `sc.value(z)` and `cx.value(z)` are shorter than getting the
    /// tracker for it.
    pub fn value(&self) -> Complex {
        (*self).into()
    }

    /// Changes the number at once, as in `sc.set(z, |z| z.set_value(Complex::I))`.
    pub fn set_value(&mut self, value: impl Into<Complex>) {
        *self = value.into().into();
    }

    /// The number as a point in the XY plane: `(re, im, 0)`.
    pub fn as_vec3(&self) -> Vec3 {
        Vec3::new(self.re, self.im, 0.0)
    }
}

impl Item for ComplexTracker {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "re" => Some(self.re.into()),
            "im" => Some(self.im.into()),
            _ => None,
        }
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        crate::file::describe_bare("ComplexTracker", self)
    }

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        let number = |name| crate::file::args::<(f32, f32)>(name, args);
        Ok(match name {
            "value" => b.value(number(name)?),
            "increment" => b.increment(number(name)?),
            "turn_to" => b.turn_to(number(name)?),
            "rotate" => b.rotate(crate::file::args(name, args)?),
            _ => return Err(crate::file::no_step(name)),
        })
    }
}

impl Interpolate for ComplexTracker {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self::new(
            self.re + (other.re - self.re) * t,
            self.im + (other.im - self.im) * t,
        )
    }
}

crate::short::short! {
    ValueTracker (value: f32) -> ValueTracker;
    ComplexTracker (re: f32, im: f32) -> ComplexTracker;
}
