//! [`Indicate`] and [`Wiggle`]: brief highlights.

use super::create::scale_points;
use super::fields::{fields, written};
use super::several::takes_several;
use super::{Animation, timing_methods};
use crate::item::{IntoColor, Kind, Paint, Visual, for_family_mut};
use crate::math::color::Color;
use crate::math::consts::YELLOW;
use crate::math::rate::{Rate, there_and_back, wiggle};
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use std::f32::consts::TAU;

/// Briefly scales an item up and tints it, then returns it to its original state.
///
/// Defaults: scale `1.2`, color `YELLOW`, rate `there_and_back`, so the item
/// ends exactly as it started. Of a [view](Kind::View) only the stroke is tinted.
///
/// It only returns to the original state with a rate where `rate(1) == 0`,
/// such as the default `there_and_back`. The highlight follows the eased
/// progress directly, so with e.g. `linear` (`rate(1) == 1`) the item ends
/// scaled by `scale` and tinted with `color`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// let before = sc.get(sq).clone();
/// sc.play(Indicate(sq));
/// assert_eq!(sc.get(sq), &before);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Indicate<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    scale: f32,
    color: Color,
}

impl<T: Visual> Indicate<T> {
    /// Highlights `h` (1 s, `there_and_back`, scale 1.2, `YELLOW`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::new(there_and_back),
            scale: 1.2,
            color: YELLOW,
        }
    }

    timing_methods!("there_and_back");

    /// Sets the peak scale factor (default `1.2`).
    pub fn scale(mut self, factor: f32) -> Self {
        self.scale = factor;
        self
    }

    /// Sets the highlight color (default `YELLOW`).
    #[track_caller]
    pub fn color(mut self, c: impl IntoColor) -> Self {
        self.color = c.into_color();
        self
    }
}

/// `from` towards `to` at `t`, keeping `from`'s alpha.
fn tint(from: &Paint, to: Color, t: f32) -> Paint {
    if let Paint::Image(picture) = from {
        let to = Color(to.0, to.1, to.2, picture.max_alpha());
        return from.lerp(&to.into(), t);
    }
    from.map_colors(|from| {
        let mut c = from.lerp(to, t);
        c.3 = from.3;
        c
    })
}

fields!(Indicate [T] { "item": target }
    "duration": duration = 1.0, "rate": rate = Rate::new(there_and_back),
    "scale": scale = 1.2, "color": color = YELLOW);

impl<T: Visual> Animation for Indicate<T> {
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
        let from = rec.start_state(h);
        let c = from.root().center();
        let (k, color) = (self.scale, self.color);
        rec.animate(h, 0.0, self.duration, self.rate, move |t: f32| {
            // t = 0 (start, and end with there_and_back): exactly the original state
            if t == 0.0 {
                return s.clone();
            }
            let mut o = from.clone();
            scale_points(o.root_mut(), c, 1.0 + (k - 1.0) * t);
            for_family_mut(o.root_mut(), &mut |n| {
                n.stroke.paint = tint(&n.stroke.paint, color, t);
                // that of a view is what is behind the scene in it
                if !matches!(n.kind, Kind::View { .. }) {
                    n.fill.paint = tint(&n.fill.paint, color, t);
                }
            });
            o
        });
    }
}

/// Shakes an item: it turns to one side and to the other a few times while it grows a little, and
/// ends as it started.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// let before = sc.get(sq).clone();
/// sc.play(Wiggle(sq));
/// sc.play(Wiggle(sq).angle(0.3).times(4.0).duration(1.0));
/// assert_eq!(sc.get(sq), &before);
/// ```
///
/// It turns around its center on the XY plane. The rate only says when each thing happens: to be
/// back at the end it has to end at `1.0`.
#[must_use = "it does nothing until it is played"]
pub struct Wiggle<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    scale: f32,
    angle: f32,
    times: f32,
}

impl<T: Visual> Wiggle<T> {
    /// Shakes `h` (2 s, `smooth`, scale 1.1, 6 times, up to 3.6 degrees).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 2.0,
            rate: Rate::default(),
            scale: 1.1,
            angle: 0.01 * TAU,
            times: 6.0,
        }
    }

    timing_methods!("smooth", "2.0");

    /// Sets the largest scale factor (default `1.1`).
    pub fn scale(mut self, factor: f32) -> Self {
        self.scale = factor;
        self
    }

    /// Sets how far it turns to each side, in radians (default `0.01 * TAU`).
    pub fn angle(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }

    /// Sets how many times it goes to one side (default `6.0`).
    pub fn times(mut self, times: f32) -> Self {
        self.times = times;
        self
    }
}

fields!(Wiggle [T] { "item": target }
    "duration": duration = 2.0, "rate": rate = Rate::default(),
    "scale": scale = 1.1, "angle": angle = 0.01 * TAU, "times": times = 6.0);

impl<T: Visual> Animation for Wiggle<T> {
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
        let from = rec.start_state(h);
        let c = from.root().center();
        let (k, angle, sides) = (self.scale, self.angle, wiggle(self.times));
        rec.animate(h, 0.0, self.duration, self.rate, move |t: f32| {
            if t == 0.0 || t == 1.0 {
                return s.clone();
            }
            let mut o = from.clone();
            scale_points(o.root_mut(), c, 1.0 + (k - 1.0) * there_and_back(t));
            o.root_mut().rotate_about(angle * sides.apply(t), c);
            o
        });
    }
}

takes_several!(Indicate Wiggle);
