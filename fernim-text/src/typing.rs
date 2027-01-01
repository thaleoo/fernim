//! [`AddTextLetterByLetter`] and [`RemoveTextLetterByLetter`].

use crate::select::HasPieces;
use fernim_core::anim::Animation;
#[cfg(feature = "files")]
use fernim_core::file::{Registry, SavedAnimation, Written, written};
use fernim_core::item::{Polygon, VItem};
use fernim_core::math::rate::{Rate, linear};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use glam::Vec3;

macro_rules! typing {
    ($(#[$doc:meta])* $name:ident, $new:literal, $when:literal, $appear:literal) => {
        $(#[$doc])*
        #[must_use = "it does nothing until it is played"]
        #[cfg_attr(
            feature = "files",
            derive(serde::Serialize, serde::Deserialize),
            serde(deny_unknown_fields, bound = "")
        )]
        pub struct $name<T: HasPieces> {
            #[cfg_attr(feature = "files", serde(rename = "item"))]
            target: Target<T>,
            time_per_char: f32,
            #[cfg_attr(
                feature = "files",
                serde(default, skip_serializing_if = "std::ops::Not::not")
            )]
            cursor: bool,
            #[cfg_attr(feature = "files", serde(default, skip_serializing_if = "is_zero"))]
            blinks: usize,
            // number of pieces, set by `prepare`
            #[cfg_attr(feature = "files", serde(skip))]
            pieces: Option<usize>,
        }

        impl<T: HasPieces> $name<T> {
            #[doc = $new]
            pub fn new(h: impl IntoTarget<Item = T>) -> Self {
                Self {
                    target: h.into_target(),
                    time_per_char: 0.06,
                    cursor: false,
                    blinks: 0,
                    pieces: None,
                }
            }

            /// Sets the seconds between one piece and the next (default `0.06`).
            ///
            /// # Panics
            ///
            /// If `seconds` is not finite and positive.
            #[track_caller]
            pub fn time_per_char(mut self, seconds: f32) -> Self {
                assert!(
                    seconds.is_finite() && seconds > 0.0,
                    "fernim: time_per_char must be a positive number of seconds, got {seconds}"
                );
                self.time_per_char = seconds;
                self
            }

            /// Draws a cursor after the last piece that is seen, with its color, while it lasts.
            ///
            /// ```
            /// use fernim_core::prelude::*;
            /// use fernim_text::{AddTextLetterByLetter, RemoveTextLetterByLetter, Text};
            ///
            /// let mut sc = Scene::new(SceneConfig::default());
            /// let t = Text("cargo run").on(&mut sc);
            /// sc.play(AddTextLetterByLetter(t).cursor());
            /// sc.wait(1.0);
            /// sc.play(RemoveTextLetterByLetter(t).cursor());
            /// ```
            pub fn cursor(mut self) -> Self {
                self.cursor = true;
                self
            }

            #[doc = concat!("Draws the [`cursor`](Self::cursor), and makes it blink `times` times ", $when, ",")]
            /// one per second. The animation takes that much longer.
            pub fn blinks(mut self, times: usize) -> Self {
                self.blinks = times;
                self.cursor()
            }
        }

        #[cfg(feature = "files")]
        impl<T: HasPieces> SavedAnimation for $name<T> {
            const NAME: &'static str = stringify!($name);
        }

        impl<T: HasPieces> Animation for $name<T> {
            #[cfg(feature = "files")]
            fn written(&self) -> Written {
                written(self)
            }

            fn duration(&self) -> f32 {
                self.pieces.unwrap_or(0) as f32 * self.time_per_char + self.blinks as f32
            }

            fn prepare(&mut self, scene: &mut Scene) {
                let h = scene.resolve(&self.target);
                self.target = h.into_target();
                self.pieces = Some(scene.get(h).root().own_children().len());
            }

            fn record(self: Box<Self>, rec: &mut Recorder) {
                let h = rec.resolve(&self.target);
                let typing = Typing {
                    name: stringify!($name),
                    pieces: self.pieces,
                    duration: self.duration(),
                    step: self.time_per_char,
                    cursor: self.cursor,
                    blinks: self.blinks,
                    appear: $appear,
                };
                typing.record(h, rec);
            }
        }
    };
}

typing! {
    /// Shows the pieces of a [`Tex`](struct@crate::Tex) or [`Text`](struct@crate::Text) one
    /// after another, like typing.
    ///
    /// Piece `i` (from 0, in source order) appears at `i * time_per_char` seconds,
    /// all at once: there is no fade and no rate function. The first piece is
    /// there from the start, and the last one has `time_per_char` to be read
    /// before the animation ends, so the whole takes `n * time_per_char` for `n`
    /// pieces. Spaces are not pieces and take no time.
    ///
    /// A hidden item is shown. One that was already visible disappears and is
    /// typed again; it ends exactly as it was.
    ///
    /// The pieces are counted when [`Scene::play`] starts, because the duration
    /// depends on them. Inside a composition such as
    /// [`Succession`](struct@fernim_core::anim::Succession), the number must still be the
    /// same when this animation's turn comes: to type an item that an earlier
    /// child gives other pieces (with a `Transform`, say), use a separate `play`.
    ///
    /// # Panics
    ///
    /// When played, if the number of pieces changed after `play` started, or if
    /// it is wrapped in an [`Animation`] that does not forward
    /// [`prepare`](Animation::prepare).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{AddTextLetterByLetter, Text};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let t = sc.add_hidden(Text("Word"));
    /// sc.play(AddTextLetterByLetter(t).time_per_char(0.25));
    /// assert_eq!(sc.time(), 1.0);
    ///
    /// let tl = sc.finish();
    /// let half = tl.eval_item(t, 0.5).unwrap();
    /// let seen = half.root().children.iter().filter(|c| c.has_fill()).count();
    /// assert_eq!(seen, 3); // `r` has just appeared
    /// ```
    AddTextLetterByLetter, "Types `h` at 0.06 s per piece.", "after the last piece", true
}

typing! {
    /// Takes the pieces of a [`Tex`](struct@crate::Tex) or [`Text`](struct@crate::Text) away one
    /// after another, from the last one, and hides it: the opposite of
    /// [`AddTextLetterByLetter`](struct@AddTextLetterByLetter), which has the same details.
    ///
    /// It starts with all of them, and the first one goes when it ends. The hidden item keeps all
    /// its pieces, so it can be shown or typed again.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{RemoveTextLetterByLetter, Text};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let t = sc.add(Text("Word"));
    /// sc.play(RemoveTextLetterByLetter(t).time_per_char(0.25));
    /// sc.wait(1.0);
    ///
    /// let tl = sc.finish();
    /// let half = tl.eval_item(t, 0.5).unwrap();
    /// let seen = half.root().children.iter().filter(|c| c.has_fill()).count();
    /// assert_eq!(seen, 2);
    /// assert!(tl.eval_item(t, 1.5).is_none());
    /// ```
    RemoveTextLetterByLetter, "Takes away the pieces of `h` at 0.06 s per piece.",
    "before the first one goes", false
}

struct Typing {
    name: &'static str,
    pieces: Option<usize>,
    duration: f32,
    step: f32,
    cursor: bool,
    /// How many seconds it only blinks: at the end if the pieces come, and at the start if not.
    blinks: usize,
    /// Whether the pieces come, and do not go.
    appear: bool,
}

/// For what is not written in a file.
#[cfg(feature = "files")]
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Typing {
    fn record<T: HasPieces>(self, h: Handle<T>, rec: &mut Recorder) {
        let Self {
            name,
            duration: d,
            step,
            appear,
            ..
        } = self;
        let s = rec.state(h).clone();
        let Some(prepared) = self.pieces else {
            panic!(
                "fernim: {name} was recorded without `prepare`, so its duration \
                 is unknown; an animation that wraps others must forward `prepare` to them"
            );
        };
        let n = s.root().own_children().len();
        assert!(
            n == prepared,
            "fernim: {name} starts on an item with {n} pieces that had {prepared} \
             when `play` began and set the duration; if an earlier animation of the same `play` \
             changes them, use a separate `play`, and if an updater does, clear it first"
        );
        // A frame that falls on `i * step` may be computed a few ulps early.
        // Scene times are f32, so the error grows with the time at which the
        // animation ends. Half a step at most, however short the step is.
        let end = rec.start() + rec.in_scene(d);
        let slack = (8.0 * f32::EPSILON * end / rec.in_scene(step)).min(0.5);
        let carets = if self.cursor { s.carets() } else { Vec::new() };
        let blinks = self.blinks as f32;
        let base = s.clone();
        rec.animate(h, 0.0, d, Rate::new(linear), move |alpha: f32| {
            let mut o = base.clone();
            if alpha < 1.0 {
                let time = if appear {
                    alpha * d
                } else {
                    alpha * d - blinks
                };
                let steps = (time.max(0.0) / step + slack) as usize;
                let blinking = if appear {
                    time - n as f32 * step
                } else {
                    alpha * d
                };
                let is_on = blinking < 0.0
                    || (if appear { false } else { time >= 0.0 })
                    || (blinking + slack * step).fract() >= 0.5;
                let seen = if appear { steps + 1 } else { n - steps.min(n) };
                let pieces = o.root_mut().own_children_mut();
                for piece in pieces.iter_mut().skip(seen) {
                    piece.scale_opacity(0.0);
                }
                let last = seen.min(n).checked_sub(1);
                if let Some((last, caret)) = last
                    .filter(|_| is_on)
                    .and_then(|i| Some((i, carets.get(i)?)))
                {
                    // inside of the piece, as what looks for the pieces counts the children
                    let cursor = caret.drawn(&pieces[last]);
                    pieces[last].children.push(cursor);
                }
            }
            o
        });
        if !appear {
            rec.set_state(h, d, s);
            rec.hide(h, d);
        }
    }
}

/// Where the cursor is after a piece.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Caret {
    /// The middle of its lower side and of its upper side.
    pub(crate) ends: [Vec3; 2],
    /// From its middle to its right side.
    pub(crate) half: Vec3,
}

impl Caret {
    fn drawn(&self, piece: &VItem) -> VItem {
        let ([low, high], half) = (self.ends, self.half);
        let corners = [low - half, low + half, high + half, high - half];
        let color = piece.fill.paint.color();
        Polygon(corners)
            .fill(color, piece.fill.opacity)
            .stroke(color, 0.0)
            .build()
    }
}

/// Reads both, of an item with pieces.
#[cfg(feature = "files")]
pub(crate) fn register(registry: &mut Registry) {
    use crate::item::{Tex, Text};
    use serde::Deserialize;
    macro_rules! read {
        ($($name:ident)+) => {$(
            registry.library_animation::<$name<Text>>(|v| {
                $name::<Text>::deserialize(v)
                    .map(Animation::boxed)
                    .or_else(|_| $name::<Tex>::deserialize(v).map(Animation::boxed))
                    .map_err(|e| e.to_string())
            });
        )+};
    }
    read!(AddTextLetterByLetter RemoveTextLetterByLetter);
}
