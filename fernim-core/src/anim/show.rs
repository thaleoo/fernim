//! [`Add`] and [`Blink`]: things that are there or are not, without anything in between.

use super::fields::{fields, written};
use super::several::takes_several;
use super::{Animation, timing_methods};
use crate::item::{Fading, Visual};
use crate::math::rate::{Rate, linear};
use crate::scene::{IntoTarget, Recorder, Scene, Target};

/// Shows an item at once, when its turn comes in a [`Succession`](struct@super::Succession) or a
/// [`LaggedStart`](struct@super::LaggedStart).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let [a, b] = [LEFT, RIGHT].map(|p| Dot(p).on(&mut sc));
/// sc.play(Succession((Create(a), Add(b), Indicate(b))));
/// let tl = sc.finish();
/// assert!(tl.eval_item(b, 0.9).is_none());
/// assert!(tl.eval_item(b, 1.0).is_some());
/// ```
///
/// Between two `play`, [`Scene::add`](crate::scene::Scene::add) does the same.
///
/// It takes no time. In a `LaggedStart`, where each one waits for a part of what the one before
/// lasts, give it a [`duration`](Self::duration): the item is there from its start.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dots = [LEFT, ORIGIN, RIGHT].map(|p| Dot(p).on(&mut sc));
/// // one every quarter of a second
/// sc.play(LaggedStart(dots.map(|dot| Add(dot).duration(0.5)), 0.5));
/// assert_eq!(sc.time(), 1.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Add<T: Visual> {
    target: Target<T>,
    duration: f32,
}

impl<T: Visual> Add<T> {
    /// Shows `h` at once.
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 0.0,
        }
    }

    /// Sets how long it lasts, in seconds, with the item already there (default `0.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }
}

fields!(Add [T] { "item": target } "duration": duration = 0.0);

impl<T: Visual> Animation for Add<T> {
    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        if rec.is_item_shown(h) {
            rec.show(h, 0.0);
        } else {
            // a part of something hidden brings all of it, as in any other animation
            let state = rec.state(h).clone();
            rec.animate(h, 0.0, self.duration, Rate::new(linear), move |_: f32| {
                state.clone()
            });
        }
    }
}

/// Makes an item blink: it goes and comes back, at once, a few times.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let dot = sc.add(Dot(ORIGIN).color(RED));
/// sc.play(Blink(dot)); // twice in a second
/// sc.play(Blink(dot).times(5).duration(5.0));
/// let tl = sc.finish();
/// let seen = |t| tl.eval_item(dot, t).unwrap().fill.opacity > 0.0;
/// assert_eq!([0.1, 0.3, 0.6, 0.8].map(seen), [false, true, false, true]);
/// ```
///
/// Each time it is not there for the first half and it is for the second one, so at the end it is
/// as it was.
#[must_use = "it does nothing until it is played"]
pub struct Blink<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    times: usize,
}

impl<T: Visual> Blink<T> {
    /// Makes `h` blink (1 s, `linear`, 2 times).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::new(linear),
            times: 2,
        }
    }

    timing_methods!("linear");

    /// Sets how many times it goes (default `2`), in the whole of the duration.
    pub fn times(mut self, times: usize) -> Self {
        self.times = times;
        self
    }
}

fields!(Blink [T] { "item": target }
    "duration": duration = 1.0, "rate": rate = Rate::new(linear), "times": times = 2);

impl<T: Visual> Animation for Blink<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let halves = self.times as f32 * 2.0;
        rec.animate(h, 0.0, self.duration, self.rate, move |t: f32| {
            let mut o = s.clone();
            // a frame that falls on a change may be computed a little early
            let half = (t * halves + 1e-3).floor();
            if t < 1.0 && half < halves && half % 2.0 == 0.0 {
                o.root_mut().fade(Fading::In(0.0));
            }
            o
        });
    }
}

takes_several!(Add Blink);
