//! [`FadeIn`] and [`FadeOut`].

use super::create::scale_points;
use super::fields::{fields, written};
use super::several::{Several, kinds, takes_several};
use super::{Animation, timing_methods};
use crate::item::{Fading, Point, VItem, Visual};
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;
use glam::Vec3;

/// No movement.
const STILL: Point = Point(Vec3::ZERO);

/// How something also changes while it fades, for several at once.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Going {
    /// It moves.
    Shift(Vec3),
    /// It has this scale where it is not seen.
    Scale(f32),
}

#[track_caller]
fn checked(scale: f32) -> f32 {
    assert!(
        scale.is_finite() && scale >= 0.0,
        "fernim: the scale of a fade must be finite and not negative, got {scale}"
    );
    scale
}

/// Moves the root of `item` by a part of `way`, and scales it by a part of `scale`: all of them
/// where it is not seen.
fn moved<T: Visual>(item: &T, way: Vec3, scale: f32) -> impl Fn(&mut VItem, f32) + use<T> {
    let center = item.root().center();
    move |v, part| {
        if scale != 1.0 && part != 0.0 {
            scale_points(v, center, 1.0 + (scale - 1.0) * part);
        }
        if way != Vec3::ZERO {
            v.shift(way * part);
        }
    }
}

/// Fades an item in: stroke and fill opacity of the whole family go from `0`
/// to their current values. Shows the item if it was hidden.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = Square(2.0).on(&mut sc);
/// sc.play(FadeIn(sq));
/// let tl = sc.finish();
/// assert_eq!(tl.eval_item(sq, 0.0).unwrap().stroke.paint.color().3, 0.0);
/// assert_eq!(tl.eval_item(sq, 1.0).unwrap().stroke.paint.color().3, 1.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct FadeIn<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    way: Point,
    scale: f32,
}

impl<T: Visual> FadeIn<T> {
    /// Fades `h` in (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            way: STILL,
            scale: 1.0,
        }
    }

    timing_methods!("smooth");
    /// Makes it move by `way` while it appears, up to where it is (default `ORIGIN`, no
    /// movement). With `UP` it comes from below.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let title = Square(1.0).on(&mut sc);
    /// sc.play(FadeIn(title).shift(UP));
    /// let tl = sc.finish();
    /// assert_eq!(tl.eval_item(title, 0.0).unwrap().center(), DOWN);
    /// assert_eq!(tl.eval_item(title, 1.0).unwrap().center(), ORIGIN);
    /// ```
    pub fn shift(mut self, way: Vec3) -> Self {
        self.way = Point(way);
        self
    }

    /// Sets the scale it has at the start (default `1.0`): with `0.5` it grows from half of its
    /// size.
    #[track_caller]
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = checked(scale);
        self
    }
}

fields!(FadeIn [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default(),
    "shift": way = STILL, "scale": scale = 1.0; checked scale);

impl<T: Visual> Animation for FadeIn<T> {
    crate::anim::takes_rate!();

    written!();

    fn going(&mut self, by: Going) {
        match by {
            Going::Shift(way) => self.way = Point(way),
            Going::Scale(scale) => self.scale = scale,
        }
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let going = moved(&s, -self.way.0, self.scale);
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut o = s.clone();
            going(o.root_mut(), 1.0 - a);
            o.root_mut().fade(Fading::In(a));
            o
        });
    }
}

/// Fades an item out, then hides it.
///
/// Afterwards the item keeps its original style, so a later
/// [`Scene::show`](crate::scene::Scene::show) displays it normally.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// sc.play(FadeOut(sq));
/// sc.wait(1.0);
/// let tl = sc.finish();
/// assert!(tl.frame_at(1.5).unwrap().items.is_empty());
/// ```
#[must_use = "it does nothing until it is played"]
pub struct FadeOut<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    way: Point,
    scale: f32,
}

impl<T: Visual> FadeOut<T> {
    /// Fades `h` out (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            way: STILL,
            scale: 1.0,
        }
    }

    timing_methods!("smooth");
    /// Makes it move by `way` while it goes away (default `ORIGIN`, no movement).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let [a, b] = [LEFT, RIGHT].map(|p| Square(1.0).shift(p).on(&mut sc));
    /// sc.play(FadeOut((a, b)).shift(DOWN).scale(0.5));
    /// // it is back where it was, hidden
    /// assert_eq!(sc.get(a).center(), LEFT);
    /// ```
    pub fn shift(mut self, way: Vec3) -> Self {
        self.way = Point(way);
        self
    }

    /// Sets the scale it has at the end (default `1.0`): with `0.5` it shrinks to half of its
    /// size.
    #[track_caller]
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = checked(scale);
        self
    }
}

fields!(FadeOut [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default(),
    "shift": way = STILL, "scale": scale = 1.0; checked scale);

impl<T: Visual> Animation for FadeOut<T> {
    crate::anim::takes_rate!();

    written!();

    fn going(&mut self, by: Going) {
        match by {
            Going::Shift(way) => self.way = Point(way),
            Going::Scale(scale) => self.scale = scale,
        }
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let going = moved(&s, self.way.0, self.scale);
        let orig = s.clone();
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut o = s.clone();
            going(o.root_mut(), a);
            o.root_mut().fade(Fading::Out(1.0 - a));
            o
        });
        hide_restoring(rec, h, self.duration, orig);
    }
}

/// Hides `h` at `offset` and leaves its current state at `orig`, without showing
/// it again.
pub(crate) fn hide_restoring<T: Visual>(rec: &mut Recorder, h: Handle<T>, offset: f32, orig: T) {
    rec.hide(h, offset);
    rec.set_state(h, offset, orig);
}

takes_several!(FadeIn FadeOut);

macro_rules! several_going {
    ($($name:ident)+) => {$(
        impl Several<kinds::$name> {
            #[doc = concat!("Makes each one move: see [`", stringify!($name), "::shift`].")]
            pub fn shift(self, way: Vec3) -> Self {
                self.going(Going::Shift(way))
            }

            #[doc = concat!("Makes each one change its size: see [`", stringify!($name), "::scale`].")]
            #[track_caller]
            pub fn scale(self, scale: f32) -> Self {
                self.going(Going::Scale(checked(scale)))
            }
        }
    )+};
}
several_going!(FadeIn FadeOut);
