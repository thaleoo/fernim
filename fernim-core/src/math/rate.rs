//! Easing and rate functions for animation, plus the [`Rate`] wrapper.
//!
//! A rate function maps a normalized time value `t ∈ [0, 1]` to a progress
//! value, controlling how an animation accelerates or decelerates over time.
//!
//! # Simple functions
//! [`linear`], [`smooth`], [`smoothstep`], [`double_smooth`], [`rush_into`],
//! [`rush_from`], [`slow_into`], [`there_and_back`], [`lingering`], [`exponential_decay`]
//!
//! # Ease in / out
//! Those of [easings.net](https://easings.net) in sine, quad, cubic, quart, quint, expo, circ,
//! back, elastic and bounce variants: [`ease_in_sine`], [`ease_out_sine`], [`ease_in_out_sine`], ...
//!
//! # Parametric functions
//! Functions that give a [`Rate`] from their arguments, which may be another one:
//! [`wiggle`], [`squish`], [`there_and_back_with_pause`], [`not_quite_there`],
//! [`running_start`], [`overshoot`]
//!
//! # As data
//! A [`Rate`] made from one of these functions knows its name, with its arguments if it has
//! them, such as `"wiggle(3)"`, and [`Rate::named`] gives the rate of a name.

/// A pointer to a plain function of a rate. A [`Rate`] made from one does not know its name.
pub type RateFn = fn(f32) -> f32;
use super::names::closest;
use std::any::TypeId;
use std::borrow::Cow;
use std::f32::consts::PI;
use std::sync::Arc;

/// A cheaply clonable rate function: maps normalized time `t` to progress.
///
/// ```
/// use fernim_core::math::rate::{smooth, wiggle, Rate};
///
/// assert_eq!(Rate::default().apply(1.0), smooth(1.0));
/// assert!(wiggle(2.0).apply(0.0).abs() < 1e-6);
/// ```
///
/// # Its name
///
/// One made from a function of this module knows which one, so it can be shown, saved and
/// made again from its [`name`](Self::name):
///
/// ```
/// use fernim_core::prelude::*;
///
/// let rate = Rate::new(ease_out_bounce);
/// assert_eq!(rate.name(), Some("ease_out_bounce"));
/// let again = Rate::named("ease_out_bounce").unwrap();
/// assert_eq!(again.apply(0.3), rate.apply(0.3));
/// ```
///
/// So do those with arguments, unless they are made from a closure without a name:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let rate = squish(wiggle(2.0), 0.5, 1.0);
/// assert_eq!(rate.name(), Some("squish(wiggle(2), 0.5, 1)"));
/// assert_eq!(squish(|t| t * t, 0.5, 1.0).name(), None);
/// ```
#[derive(Clone)]
pub struct Rate {
    f: Arc<dyn Fn(f32) -> f32 + Send + Sync>,
    name: Option<Cow<'static, str>>,
}

impl Rate {
    /// Wraps any function or closure as a `Rate`.
    ///
    /// The functions of [this module](self) that take only `t` give it their name. A plain
    /// `fn(f32) -> f32` pointer does not, even if it is to one of them.
    pub fn new<F: Fn(f32) -> f32 + Send + Sync + 'static>(f: F) -> Self {
        let id = TypeId::of::<F>();
        let known = SIMPLE.iter().find(|s| (s.id)() == id);
        Self {
            f: Arc::new(f),
            name: known.map(|s| s.name.into()),
        }
    }

    /// Evaluates the rate function at `t`.
    pub fn apply(&self, t: f32) -> f32 {
        (self.f)(t)
    }

    /// The name of the function, with its arguments if it has them, or `None` if it is one
    /// that this module does not know and it was not [given one](Self::with_name).
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The rate that has this name: that of a function of [this module](self), with its
    /// arguments if it takes any.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let smooth = Rate::named("smooth").unwrap();
    /// let late = Rate::named("squish(smooth, 0.5, 1)").unwrap();
    /// assert_eq!(late.apply(0.75), smooth.apply(0.5));
    ///
    /// let e = Rate::named("smoth").unwrap_err();
    /// assert_eq!(e.to_string(), "there is no rate `smoth`; did you mean `smooth`?");
    /// ```
    pub fn named(name: &str) -> Result<Self, RateNameError> {
        named(name, &|_| None).map_err(RateNameError)
    }

    /// The names of the functions of [this module](self) that take only `t`, such as for a
    /// list to choose from.
    pub fn names() -> impl Iterator<Item = &'static str> {
        SIMPLE.iter().map(|s| s.name)
    }

    /// Gives a name to a function of your own, for [`name`](Self::name) to say.
    ///
    /// [`Rate::named`] does not find it: only your program knows what the function does. A
    /// prefix of yours keeps it apart from the names of others.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let rate = Rate::new(|t| t * t * t * t).with_name("lesson/late");
    /// assert_eq!(rate.name(), Some("lesson/late"));
    /// ```
    ///
    /// # Panics
    ///
    /// If the name is empty, or that of a function of this module, with or without arguments.
    #[track_caller]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        let head = name.split('(').next().unwrap_or_default().trim();
        assert!(
            !head.is_empty(),
            "fernim: a name of a rate needs some letters"
        );
        assert!(
            simple(head).is_none() && example(head).is_none(),
            "fernim: `{head}` is the name of a rate of fernim, and this may be another one"
        );
        self.name = Some(name.into());
        self
    }
}

impl<F: Fn(f32) -> f32 + Send + Sync + 'static> From<F> for Rate {
    fn from(f: F) -> Self {
        Rate::new(f)
    }
}

impl Default for Rate {
    /// The [`smooth`] rate function.
    fn default() -> Self {
        Rate::new(smooth)
    }
}

impl std::fmt::Debug for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rate({})", self.name().unwrap_or(".."))
    }
}

/// Why [`Rate::named`] does not give a rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateNameError(String);

impl std::fmt::Display for RateNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RateNameError {}

// Names

/// A function that takes only `t`.
struct Simple {
    name: &'static str,
    f: RateFn,
    /// The type of the function itself, which no other one has.
    id: fn() -> TypeId,
}

fn type_of<F: 'static>(_: &F) -> TypeId {
    TypeId::of::<F>()
}

macro_rules! simple {
    ($($f:ident),+ $(,)?) => {
        &[$(Simple { name: stringify!($f), f: $f, id: || type_of(&$f) }),+]
    };
}

const SIMPLE: &[Simple] = simple![
    linear,
    smooth,
    smoothstep,
    double_smooth,
    rush_into,
    rush_from,
    slow_into,
    there_and_back,
    lingering,
    exponential_decay,
    ease_in_sine,
    ease_out_sine,
    ease_in_out_sine,
    ease_in_quad,
    ease_out_quad,
    ease_in_out_quad,
    ease_in_cubic,
    ease_out_cubic,
    ease_in_out_cubic,
    ease_in_quart,
    ease_out_quart,
    ease_in_out_quart,
    ease_in_quint,
    ease_out_quint,
    ease_in_out_quint,
    ease_in_expo,
    ease_out_expo,
    ease_in_out_expo,
    ease_in_circ,
    ease_out_circ,
    ease_in_out_circ,
    ease_in_back,
    ease_out_back,
    ease_in_out_back,
    ease_in_elastic,
    ease_out_elastic,
    ease_in_out_elastic,
    ease_in_bounce,
    ease_out_bounce,
    ease_in_out_bounce,
];

/// The functions that take more than `t`, each as it is written.
const WITH_ARGUMENTS: &[(&str, &str)] = &[
    ("wiggle", "wiggle(3)"),
    ("squish", "squish(smooth, 0.2, 0.8)"),
    (
        "there_and_back_with_pause",
        "there_and_back_with_pause(0.2)",
    ),
    ("not_quite_there", "not_quite_there(smooth, 0.7)"),
    ("running_start", "running_start(-0.5)"),
    ("overshoot", "overshoot(1.5)"),
];

fn simple(name: &str) -> Option<&'static Simple> {
    SIMPLE.iter().find(|s| s.name == name)
}

/// How the function `name` is written with its arguments, if it takes them.
fn example(name: &str) -> Option<&'static str> {
    let known = WITH_ARGUMENTS.iter().find(|(n, _)| *n == name);
    known.map(|(_, example)| *example)
}

/// The rate that `text` names, which may be one of the caller's: `own` finds those.
pub(crate) fn named(text: &str, own: &dyn Fn(&str) -> Option<Rate>) -> Result<Rate, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("there is no name".into());
    }
    if let Some(rate) = own(text) {
        return Ok(rate);
    }
    let (head, arguments) = match text.split_once('(') {
        Some((head, rest)) => (head.trim_end(), Some(rest)),
        None => (text, None),
    };
    let Some(example) = example(head) else {
        let simple = known(head)?;
        return match arguments {
            None => Ok(Rate {
                f: Arc::new(simple.f),
                name: Some(simple.name.into()),
            }),
            Some(_) => Err(format!("the rate `{head}` takes no arguments")),
        };
    };
    let inside = arguments
        .and_then(|a| a.strip_suffix(')'))
        .unwrap_or_default();
    // from the end, as the first one may be another rate with its own
    let count = example.split(',').count();
    let arguments: Vec<_> = inside.rsplitn(count, ',').map(str::trim).collect();
    let is_one = |a: &str| !a.is_empty() && !a.contains(',');
    let rate = match (head, &*arguments) {
        ("wiggle", [a]) if is_one(a) => wiggle(number(a)?),
        ("there_and_back_with_pause", [a]) if is_one(a) => there_and_back_with_pause(number(a)?),
        ("running_start", [a]) if is_one(a) => running_start(number(a)?),
        ("overshoot", [a]) if is_one(a) => overshoot(number(a)?),
        ("not_quite_there", [a, f]) => not_quite_there(named(f, own)?, number(a)?),
        ("squish", [b, a, f]) => squish(named(f, own)?, number(a)?, number(b)?),
        _ => return Err(format!("the rate `{head}` is written as `{example}`")),
    };
    Ok(rate)
}

/// The function `name`, or why there is none.
fn known(name: &str) -> Result<&'static Simple, String> {
    simple(name).ok_or_else(|| {
        let all = Rate::names().chain(WITH_ARGUMENTS.iter().map(|(n, _)| *n));
        match closest(name, all) {
            Some(meant) => format!("there is no rate `{name}`; did you mean `{meant}`?"),
            None => format!("there is no rate `{name}`"),
        }
    })
}

fn number(text: &str) -> Result<f32, String> {
    let n = text.parse().ok().filter(|n: &f32| n.is_finite());
    n.ok_or_else(|| format!("`{text}` is not a number"))
}

/// `f`, which is what the function `head` gives for the rate `of`, if it takes one, and these
/// numbers. It has a name if it can be read again.
fn made(
    head: &str,
    of: Option<&Rate>,
    numbers: &[f32],
    f: impl Fn(f32) -> f32 + Send + Sync + 'static,
) -> Rate {
    let of = of.map(|rate| rate.name().map(str::to_owned));
    let numbers = numbers.iter().map(|n| n.is_finite().then(|| n.to_string()));
    let arguments: Option<Vec<String>> = of.into_iter().chain(numbers).collect();
    Rate {
        f: Arc::new(f),
        name: arguments.map(|a| format!("{head}({})", a.join(", ")).into()),
    }
}

// Simple functions

/// No easing. Constant speed from 0 to 1.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::linear;
///
/// assert_eq!(linear(0.0), 0.0);
/// assert_eq!(linear(0.5), 0.5);
/// assert_eq!(linear(1.0), 1.0);
/// ```
#[inline]
pub fn linear(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

/// Smooth step (quintic): first and second derivatives are zero at `t = 0` and `t = 1`.
///
/// Produces a soft ease-in/ease-out effect. Flatter at the ends than [`smoothstep`].
///
/// # Examples
/// ```
/// use fernim_core::math::rate::smooth;
///
/// assert_eq!(smooth(0.0), 0.0);
/// assert_eq!(smooth(1.0), 1.0);
///
/// // Symmetric around 0.5
/// assert!((smooth(0.25) - (1.0 - smooth(0.75))).abs() < 1e-5);
/// ```
#[inline]
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let s = 1.0 - t;
    t * t * t * (10.0 * s * s + 5.0 * s * t + t * t)
}

/// Classic smoothstep `3t² - 2t³`: only the first derivative is zero at the endpoints.
///
/// Slightly less flat at the ends than [`smooth`].
///
/// # Examples
/// ```
/// use fernim_core::math::rate::smoothstep;
///
/// assert_eq!(smoothstep(0.0), 0.0);
/// assert_eq!(smoothstep(1.0), 1.0);
///
/// // Symmetric around 0.5
/// assert!((smoothstep(0.25) - (1.0 - smoothstep(0.75))).abs() < 1e-5);
/// ```
#[inline]
pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Double smooth: applies [`smooth`] to each half of the interval separately.
///
/// The first half eases in and the second half eases out, creating a
/// pronounced S-curve with a plateau in the middle.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::double_smooth;
///
/// assert_eq!(double_smooth(0.0), 0.0);
/// assert_eq!(double_smooth(1.0), 1.0);
/// assert_eq!(double_smooth(0.5), 0.5);
/// ```
#[inline]
pub fn double_smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        0.5 * smooth(2.0 * t)
    } else {
        0.5 * (1.0 + smooth(2.0 * t - 1.0))
    }
}

/// Accelerates into the animation (slow start, fast end).
///
/// # Examples
/// ```
/// use fernim_core::math::rate::rush_into;
///
/// assert_eq!(rush_into(0.0), 0.0);
/// assert_eq!(rush_into(1.0), 1.0);
///
/// // Spends more time in the lower half
/// assert!(rush_into(0.5) < 0.5);
/// ```
#[inline]
pub fn rush_into(t: f32) -> f32 {
    2.0 * smooth(0.5 * t.clamp(0.0, 1.0))
}

/// Decelerates out of the animation (fast start, slow end).
///
/// # Examples
/// ```
/// use fernim_core::math::rate::rush_from;
///
/// assert_eq!(rush_from(0.0), 0.0);
/// assert_eq!(rush_from(1.0), 1.0);
///
/// // Spends more time in the upper half
/// assert!(rush_from(0.5) > 0.5);
/// ```
#[inline]
pub fn rush_from(t: f32) -> f32 {
    2.0 * smooth(0.5 * (t.clamp(0.0, 1.0) + 1.0)) - 1.0
}

/// Slow approach to the target value using a circular arc.
///
/// Equivalent to `ease_out_circ`. Starts fast and decelerates sharply near 1.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::slow_into;
///
/// assert_eq!(slow_into(0.0), 0.0);
/// assert_eq!(slow_into(1.0), 1.0);
///
/// // Reaches more than halfway before t = 0.5
/// assert!(slow_into(0.5) > 0.5);
/// ```
#[inline]
pub fn slow_into(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    (1.0 - (1.0 - t) * (1.0 - t)).sqrt()
}

/// Goes to the target and comes back symmetrically.
///
/// Peaks at `t = 0.5` with value `1.0` and returns to `0.0` at `t = 1.0`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::there_and_back;
///
/// assert_eq!(there_and_back(0.0), 0.0);
/// assert_eq!(there_and_back(1.0), 0.0);
/// assert_eq!(there_and_back(0.5), 1.0);
///
/// // Symmetric around t = 0.5
/// assert!((there_and_back(0.25) - there_and_back(0.75)).abs() < 1e-5);
/// ```
#[inline]
pub fn there_and_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let s = if t < 0.5 { 2.0 * t } else { 2.0 * (1.0 - t) };
    smooth(s)
}

/// Lingers near the end of the animation.
///
/// Equivalent to applying [`linear`] squished into `[0.0, 0.8]`, so the
/// animation completes at `t = 0.8` and holds at `1.0` for the remainder.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::lingering;
///
/// assert_eq!(lingering(0.0), 0.0);
/// assert_eq!(lingering(1.0), 1.0);
///
/// // Already at 1.0 before t = 1.0
/// assert_eq!(lingering(0.9), 1.0);
/// ```
#[inline]
pub fn lingering(t: f32) -> f32 {
    linear(t.clamp(0.0, 1.0) / 0.8)
}

/// Exponential decay towards 1 with a time constant of 0.1.
///
/// Reaches approximately 0.99995 at `t = 1.0`. Useful for fast-in, asymptotic animations.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::exponential_decay;
///
/// assert_eq!(exponential_decay(0.0), 0.0);
/// assert_eq!(exponential_decay(1.0), 1.0 - (-10.0_f32).exp());
///
/// // Reaches most of its value very quickly
/// assert!(exponential_decay(0.2) > 0.8);
/// ```
#[inline]
pub fn exponential_decay(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (-t / 0.1_f32).exp()
}

// Ease In / Out

/// Ease-in using a sine curve. Starts slow, ends fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_sine;
///
/// assert_eq!(ease_in_sine(0.0), 0.0);
/// assert_eq!(ease_in_sine(1.0), 1.0);
/// assert!(ease_in_sine(0.5) < 0.5);
/// ```
#[inline]
pub fn ease_in_sine(t: f32) -> f32 {
    1.0 - ((t.clamp(0.0, 1.0) * PI) / 2.0).cos()
}

/// Ease-out using a sine curve. Starts fast, ends slow.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_sine;
///
/// assert_eq!(ease_out_sine(0.0), 0.0);
/// assert_eq!(ease_out_sine(1.0), 1.0);
/// assert!(ease_out_sine(0.5) > 0.5);
/// ```
#[inline]
pub fn ease_out_sine(t: f32) -> f32 {
    ((t.clamp(0.0, 1.0) * PI) / 2.0).sin()
}

/// Ease-in/out using a sine curve. Slow at both ends.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_sine;
///
/// assert_eq!(ease_in_out_sine(0.0), 0.0);
/// assert_eq!(ease_in_out_sine(1.0), 1.0);
/// assert_eq!(ease_in_out_sine(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_sine(t: f32) -> f32 {
    -((PI * t.clamp(0.0, 1.0)).cos() - 1.0) / 2.0
}

/// Ease-in quadratic (`t²`). Starts slow, ends fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_quad;
///
/// assert_eq!(ease_in_quad(0.0), 0.0);
/// assert_eq!(ease_in_quad(1.0), 1.0);
/// assert_eq!(ease_in_quad(0.5), 0.25);
/// ```
#[inline]
pub fn ease_in_quad(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t
}

/// Ease-out quadratic. Starts fast, ends slow.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_quad;
///
/// assert_eq!(ease_out_quad(0.0), 0.0);
/// assert_eq!(ease_out_quad(1.0), 1.0);
/// assert_eq!(ease_out_quad(0.5), 0.75);
/// ```
#[inline]
pub fn ease_out_quad(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Ease-in/out quadratic. Slow at both ends.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_quad;
///
/// assert_eq!(ease_in_out_quad(0.0), 0.0);
/// assert_eq!(ease_in_out_quad(1.0), 1.0);
/// assert_eq!(ease_in_out_quad(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_quad(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

/// Ease-in cubic (`t³`). Starts slow, ends fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_cubic;
///
/// assert_eq!(ease_in_cubic(0.0), 0.0);
/// assert_eq!(ease_in_cubic(1.0), 1.0);
/// assert_eq!(ease_in_cubic(0.5), 0.125);
/// ```
#[inline]
pub fn ease_in_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t
}

/// Ease-out cubic. Starts fast, ends slow.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_cubic;
///
/// assert_eq!(ease_out_cubic(0.0), 0.0);
/// assert_eq!(ease_out_cubic(1.0), 1.0);
/// assert_eq!(ease_out_cubic(0.5), 0.875);
/// ```
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Ease-in/out cubic. Slow at both ends.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_cubic;
///
/// assert_eq!(ease_in_out_cubic(0.0), 0.0);
/// assert_eq!(ease_in_out_cubic(1.0), 1.0);
/// assert_eq!(ease_in_out_cubic(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Ease-in quartic (`t⁴`). Starts very slow, ends very fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_quart;
///
/// assert_eq!(ease_in_quart(0.0), 0.0);
/// assert_eq!(ease_in_quart(1.0), 1.0);
/// assert_eq!(ease_in_quart(0.5), 0.0625);
/// ```
#[inline]
pub fn ease_in_quart(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t.powi(4)
}

/// Ease-out quartic. Starts very fast, ends very slow.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_quart;
///
/// assert_eq!(ease_out_quart(0.0), 0.0);
/// assert_eq!(ease_out_quart(1.0), 1.0);
/// assert_eq!(ease_out_quart(0.5), 0.9375);
/// ```
#[inline]
pub fn ease_out_quart(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// Ease-in/out quartic. Very slow at both ends.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_quart;
///
/// assert_eq!(ease_in_out_quart(0.0), 0.0);
/// assert_eq!(ease_in_out_quart(1.0), 1.0);
/// assert_eq!(ease_in_out_quart(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_quart(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        8.0 * t.powi(4)
    } else {
        1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
    }
}

/// Ease-in quintic (`t⁵`). Starts very slow, ends very fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_quint;
///
/// assert_eq!(ease_in_quint(0.0), 0.0);
/// assert_eq!(ease_in_quint(1.0), 1.0);
/// assert_eq!(ease_in_quint(0.5), 0.03125);
/// ```
#[inline]
pub fn ease_in_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t.powi(5)
}

/// Ease-out quintic. Starts very fast, ends very slow.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_quint;
///
/// assert_eq!(ease_out_quint(0.0), 0.0);
/// assert_eq!(ease_out_quint(1.0), 1.0);
/// assert_eq!(ease_out_quint(0.5), 0.96875);
/// ```
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

/// Ease-in/out quintic. Very slow at both ends.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_quint;
///
/// assert_eq!(ease_in_out_quint(0.0), 0.0);
/// assert_eq!(ease_in_out_quint(1.0), 1.0);
/// assert_eq!(ease_in_out_quint(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        16.0 * t.powi(5)
    } else {
        1.0 - (-2.0 * t + 2.0).powi(5) / 2.0
    }
}

/// Ease-in exponential (`2^(10t - 10)`). Near-zero start, explosive end.
///
/// Returns exactly `0.0` at `t = 0`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_expo;
///
/// assert_eq!(ease_in_expo(0.0), 0.0);
/// assert_eq!(ease_in_expo(1.0), 1.0);
/// assert!(ease_in_expo(0.5) < 0.05);
/// ```
#[inline]
pub fn ease_in_expo(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else {
        (2.0_f32).powf(10.0 * t.clamp(0.0, 1.0) - 10.0)
    }
}

/// Ease-out exponential. Explosive start, asymptotic end.
///
/// Returns exactly `1.0` at `t = 1`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_expo;
///
/// assert_eq!(ease_out_expo(0.0), 0.0);
/// assert_eq!(ease_out_expo(1.0), 1.0);
/// assert!(ease_out_expo(0.5) > 0.95);
/// ```
#[inline]
pub fn ease_out_expo(t: f32) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - (2.0_f32).powf(-10.0 * t.clamp(0.0, 1.0))
    }
}

/// Ease-in/out exponential. Near-zero start, asymptotic end, sharp midpoint transition.
///
/// Returns exactly `0.0` at `t = 0` and `1.0` at `t = 1`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_expo;
///
/// assert_eq!(ease_in_out_expo(0.0), 0.0);
/// assert_eq!(ease_in_out_expo(1.0), 1.0);
/// assert_eq!(ease_in_out_expo(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_expo(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t == 0.0 {
        0.0
    } else if t == 1.0 {
        1.0
    } else if t < 0.5 {
        (2.0_f32).powf(20.0 * t - 10.0) / 2.0
    } else {
        (2.0 - (2.0_f32).powf(-20.0 * t + 10.0)) / 2.0
    }
}

/// Ease-in circular. Starts slow with a circular curve, ends fast.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_circ;
///
/// assert_eq!(ease_in_circ(0.0), 0.0);
/// assert_eq!(ease_in_circ(1.0), 1.0);
/// assert!(ease_in_circ(0.5) < 0.5);
/// ```
#[inline]
pub fn ease_in_circ(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t * t).sqrt()
}

/// Ease-out circular. Starts fast, ends slow with a circular curve.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_circ;
///
/// assert_eq!(ease_out_circ(0.0), 0.0);
/// assert_eq!(ease_out_circ(1.0), 1.0);
/// assert!(ease_out_circ(0.5) > 0.5);
/// ```
#[inline]
pub fn ease_out_circ(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    (1.0 - (t - 1.0).powi(2)).sqrt()
}

/// Ease-in/out circular. Slow at both ends with circular curves.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_circ;
///
/// assert_eq!(ease_in_out_circ(0.0), 0.0);
/// assert_eq!(ease_in_out_circ(1.0), 1.0);
/// assert_eq!(ease_in_out_circ(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_circ(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        (1.0 - (1.0 - (2.0 * t).powi(2)).sqrt()) / 2.0
    } else {
        ((1.0 - (-2.0 * t + 2.0).powi(2)).sqrt() + 1.0) / 2.0
    }
}

/// Ease-in back. Starts with a slight backwards overshoot before going forward.
///
/// Uses the standard back constant `c ≈ 1.70158`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_back;
///
/// assert_eq!(ease_in_back(0.0), 0.0);
/// assert_eq!(ease_in_back(1.0), 1.0);
///
/// // Dips below 0 briefly
/// assert!(ease_in_back(0.2) < 0.0);
/// ```
#[inline]
pub fn ease_in_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c = 1.70158_f32;
    (c + 1.0) * t * t * t - c * t * t
}

/// Ease-out back. Overshoots past 1.0 before settling at the target.
///
/// Uses the standard back constant `c ≈ 1.70158`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_back;
///
/// assert_eq!(ease_out_back(0.0), 0.0);
/// assert_eq!(ease_out_back(1.0), 1.0);
///
/// // Exceeds 1.0 briefly
/// assert!(ease_out_back(0.8) > 1.0);
/// ```
#[inline]
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    let c = 1.70158_f32;
    1.0 + (c + 1.0) * t.powi(3) + c * t.powi(2)
}

/// Ease-in/out back. Slight backwards dip at start, overshoot at end.
///
/// Uses an amplified back constant `c ≈ 1.70158 × 1.525`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_back;
///
/// assert_eq!(ease_in_out_back(0.0), 0.0);
/// assert_eq!(ease_in_out_back(1.0), 1.0);
/// assert_eq!(ease_in_out_back(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c = 1.70158_f32 * 1.525;
    if t < 0.5 {
        ((2.0 * t).powi(2) * ((c + 1.0) * 2.0 * t - c)) / 2.0
    } else {
        ((2.0 * t - 2.0).powi(2) * ((c + 1.0) * (2.0 * t - 2.0) + c) + 2.0) / 2.0
    }
}

/// Ease-in elastic. Swings around the start, more and more, and then goes to the target.
///
/// Goes out of `[0, 1]`: down to `-0.37`, at `t = 0.86`. What moves, turns or changes its
/// size goes backwards for a while. Fades and [`Create`](struct@crate::anim::Create) wait at their
/// start, and a width does not go below zero.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_elastic;
///
/// assert_eq!(ease_in_elastic(0.0), 0.0);
/// assert_eq!(ease_in_elastic(1.0), 1.0);
/// assert!(ease_in_elastic(0.86) < -0.37);
/// ```
#[inline]
pub fn ease_in_elastic(t: f32) -> f32 {
    1.0 - ease_out_elastic(1.0 - t)
}

/// Ease-out elastic. Goes beyond the target at once and swings around it, less and less, as
/// a spring.
///
/// Goes out of `[0, 1]`: up to `1.37`, at `t = 0.14`. What moves, turns or changes its size
/// goes beyond its end for a while. Fades and [`Create`](struct@crate::anim::Create) wait at their
/// end, and a width does not go below zero.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_elastic;
///
/// assert_eq!(ease_out_elastic(0.0), 0.0);
/// assert_eq!(ease_out_elastic(1.0), 1.0);
/// assert!(ease_out_elastic(0.14) > 1.37);
/// ```
#[inline]
pub fn ease_out_elastic(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        (2.0_f32).powf(-10.0 * t) * ((10.0 * t - 0.75) * (2.0 * PI / 3.0)).sin() + 1.0
    }
}

/// Ease-in/out elastic. Swings around the start, crosses quickly and swings around the
/// target.
///
/// Goes out of `[0, 1]`, from `-0.12` to `1.12`: see [`ease_out_elastic`].
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_elastic;
///
/// assert_eq!(ease_in_out_elastic(0.0), 0.0);
/// assert_eq!(ease_in_out_elastic(1.0), 1.0);
/// assert_eq!(ease_in_out_elastic(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_elastic(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let swing = ((20.0 * t - 11.125) * (2.0 * PI / 4.5)).sin();
    if t < 0.5 {
        -(2.0_f32).powf(20.0 * t - 10.0) * swing / 2.0
    } else {
        (2.0_f32).powf(-20.0 * t + 10.0) * swing / 2.0 + 1.0
    }
}

/// Ease-in bounce. Leaves the start in higher and higher bounces, as [`ease_out_bounce`]
/// seen backwards.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_bounce;
///
/// assert_eq!(ease_in_bounce(0.0), 0.0);
/// assert_eq!(ease_in_bounce(1.0), 1.0);
/// assert!(ease_in_bounce(0.5) < 0.5);
/// ```
#[inline]
pub fn ease_in_bounce(t: f32) -> f32 {
    1.0 - ease_out_bounce(1.0 - t)
}

/// Ease-out bounce. Falls on the target as a ball on the floor and bounces three times,
/// without going beyond it.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_out_bounce;
///
/// assert_eq!(ease_out_bounce(0.0), 0.0);
/// assert_eq!(ease_out_bounce(1.0), 1.0);
/// assert_eq!(ease_out_bounce(0.5), 0.765625);
/// ```
#[inline]
pub fn ease_out_bounce(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // where each parabola has its middle, and how high it is there
    let (middle, height) = if t < 1.0 / 2.75 {
        (0.0, 0.0)
    } else if t < 2.0 / 2.75 {
        (1.5, 0.75)
    } else if t < 2.5 / 2.75 {
        (2.25, 0.9375)
    } else {
        (2.625, 0.984375)
    };
    7.5625 * (t - middle / 2.75).powi(2) + height
}

/// Ease-in/out bounce. Bounces at the start and at the target.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::ease_in_out_bounce;
///
/// assert_eq!(ease_in_out_bounce(0.0), 0.0);
/// assert_eq!(ease_in_out_bounce(1.0), 1.0);
/// assert_eq!(ease_in_out_bounce(0.5), 0.5);
/// ```
#[inline]
pub fn ease_in_out_bounce(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        ease_in_bounce(2.0 * t) / 2.0
    } else {
        (1.0 + ease_out_bounce(2.0 * t - 1.0)) / 2.0
    }
}

// Parametric functions

/// Goes to the target, comes back, and oscillates `wiggles` times.
///
/// Combines [`there_and_back`] with a sine wave of frequency `wiggles`.
/// The result always starts and ends at `0.0`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::wiggle;
///
/// let rate = wiggle(3.0);
///
/// assert_eq!(rate.apply(0.0), 0.0);
/// assert_eq!(rate.apply(1.0), 0.0);
///
/// // Reaches non-zero values in between
/// assert!(rate.apply(0.25).abs() > 0.0);
/// ```
pub fn wiggle(wiggles: f32) -> Rate {
    made("wiggle", None, &[wiggles], move |t| {
        let t = t.clamp(0.0, 1.0);
        there_and_back(t) * (wiggles * PI * t).sin()
    })
}

/// Applies `rate` only within the sub-interval `[a, b]`, clamping outside it.
///
/// - Before `a`: gives what `rate` does at `0.0`.
/// - After `b`: gives what `rate` does at `1.0`.
/// - Between `a` and `b`: remaps `t` to `[0, 1]` and applies `rate`.
///
/// If they are the same, it goes from one to the other at once.
///
/// Useful for delaying or shortening a rate within a larger animation. It takes a function, a
/// closure or a [`Rate`], such as that of another of these.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::{squish, linear};
///
/// let rate = squish(linear, 0.25, 0.75);
/// assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(|t| rate.apply(t)), [0.0, 0.0, 0.5, 1.0, 1.0]);
/// ```
pub fn squish(rate: impl Into<Rate>, a: f32, b: f32) -> Rate {
    let rate = rate.into();
    made("squish", Some(&rate.clone()), &[a, b], move |t| {
        let t = t.clamp(0.0, 1.0);
        rate.apply(if t < a {
            0.0
        } else if t >= b {
            1.0
        } else {
            (t - a) / (b - a)
        })
    })
}

/// Goes to the target and comes back, with a pause at peak.
///
/// `pause_ratio` is the fraction of the total duration spent at the peak value `1.0`.
/// For example, `0.2` means 20% of the animation holds at `1.0`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::there_and_back_with_pause;
///
/// let rate = there_and_back_with_pause(0.2);
///
/// assert_eq!(rate.apply(0.0), 0.0);
/// assert_eq!(rate.apply(1.0), 0.0);
///
/// // Holds at 1.0 during the pause window
/// assert_eq!(rate.apply(0.5), 1.0);
/// ```
pub fn there_and_back_with_pause(pause_ratio: f32) -> Rate {
    made(
        "there_and_back_with_pause",
        None,
        &[pause_ratio],
        move |t| {
            let t = t.clamp(0.0, 1.0);
            let a = 2.0 / (1.0 - pause_ratio);
            if t < 0.5 - pause_ratio / 2.0 {
                smooth(a * t)
            } else if t < 0.5 + pause_ratio / 2.0 {
                1.0
            } else {
                smooth(a - a * t)
            }
        },
    )
}

/// Scales `rate`, a function, a closure or a [`Rate`], so it only reaches `proportion` of its
/// full range.
///
/// For example, `not_quite_there(linear, 0.8)` reaches `0.8` at `t = 1.0`
/// instead of `1.0`. Useful for animations that intentionally fall short.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::{not_quite_there, linear};
///
/// let rate = not_quite_there(linear, 0.7);
///
/// assert_eq!(rate.apply(0.0), 0.0);
/// assert_eq!(rate.apply(1.0), 0.7);
/// assert_eq!(rate.apply(0.5), 0.35);
/// ```
pub fn not_quite_there(rate: impl Into<Rate>, proportion: f32) -> Rate {
    let rate = rate.into();
    made(
        "not_quite_there",
        Some(&rate.clone()),
        &[proportion],
        move |t| proportion * rate.apply(t.clamp(0.0, 1.0)),
    )
}

/// Starts with a backwards motion before going forward (like a running start).
///
/// `pull_factor` controls how far back the initial motion goes.
/// Negative values produce a backward dip; default usage is around `-0.5`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::running_start;
///
/// let rate = running_start(-0.5);
///
/// assert_eq!(rate.apply(0.0), 0.0);
/// assert_eq!(rate.apply(1.0), 1.0);
///
/// // Dips below 0 at the start
/// assert!(rate.apply(0.1) < 0.0);
/// ```
pub fn running_start(pull_factor: f32) -> Rate {
    // Degree-6 Bézier with control points [0, 0, p, p, 1, 1, 1].
    made("running_start", None, &[pull_factor], move |t| {
        let t = t.clamp(0.0, 1.0);
        let s = 1.0 - t;
        let p = pull_factor;
        15.0 * s.powi(4) * t * t * p
            + 20.0 * s.powi(3) * t.powi(3) * p
            + 15.0 * s * s * t.powi(4)
            + 6.0 * s * t.powi(5)
            + t.powi(6)
    })
}

/// Overshoots the target before settling.
///
/// `pull_factor` blends [`ease_out_back`] with [`ease_out_cubic`].
/// Values above `1.0` increase the overshoot; `0.0` gives plain `ease_out_cubic`.
///
/// # Examples
/// ```
/// use fernim_core::math::rate::overshoot;
///
/// let rate = overshoot(1.5);
///
/// assert_eq!(rate.apply(0.0), 0.0);
/// assert_eq!(rate.apply(1.0), 1.0);
///
/// // Exceeds 1.0 before settling
/// assert!(rate.apply(0.75) > 1.0);
/// ```
pub fn overshoot(pull_factor: f32) -> Rate {
    // Approx bezier([0, 0, pull, pull, 1, 1])
    made("overshoot", None, &[pull_factor], move |t| {
        let t = t.clamp(0.0, 1.0);
        ease_out_back(t) * pull_factor + ease_out_cubic(t) * (1.0 - pull_factor)
    })
}
