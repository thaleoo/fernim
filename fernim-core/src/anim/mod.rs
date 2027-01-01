//! Animations: how an item's state is computed over the course of a segment.

use crate::math::rate::Rate;

mod builder;
mod camera;
mod clear;
mod complex;
mod compose;
mod create;
mod deform;
mod fade;
pub(crate) mod fields;
mod flow;
mod highlight;
mod indicate;
mod map;
mod matching;
mod path;
mod restore;
mod several;
mod show;
mod speed;
mod style;
mod trace;
mod transform;

pub use builder::AnimBuilder;
pub(crate) use builder::step;
pub use clear::Clear;
pub use compose::{Animations, GroupExt, LaggedStart, Succession, Timed, Wait};
pub use create::{
    Create, DrawBorderThenFill, GrowFromCenter, GrowFromEdge, GrowFromPoint, Uncreate, Write,
};
pub(crate) use create::{draw_family, partial_points};
pub(crate) use deform::flat_within;
pub use deform::{ApplyWave, Homotopy};
pub use fade::{FadeIn, FadeOut, Going};
pub use flow::PhaseFlow;
pub use highlight::{Broadcast, Circumscribe, Flash, FocusOn, ShowPassingFlash};
pub use indicate::{Indicate, Wiggle};
pub use map::LaggedStartMap;
pub use matching::TransformMatchingShapes;
pub use path::{Cycle, MoveAlongPath, Mover, Swap};
pub use restore::{Restorable, Restore};
pub use several::{Several, Subjects};
pub use show::{Add, Blink};
pub use speed::ChangeSpeed;
pub use style::Styled;
pub use trace::Trace;
#[cfg(feature = "files")]
pub(crate) use trace::TraceData;
pub use transform::{FadeTransform, ReplacementTransform, Transform, TransformFromCopy};

/// `duration` and `rate` methods shared by animations with `duration: f32` and `rate: Rate` fields.
/// It takes the default rate, for its docs, and the default duration if it is not 1 s.
macro_rules! timing_methods {
    ($rate_default:literal) => {
        $crate::anim::timing_methods!($rate_default, "1.0");
    };
    ($rate_default:literal, $duration_default:literal) => {
        #[doc = concat!("Sets the duration in seconds (default `", $duration_default, "`).")]
        pub fn duration(mut self, seconds: f32) -> Self {
            self.duration = seconds;
            self
        }

        #[doc = concat!("Sets the rate function (default `", $rate_default, "`).")]
        pub fn rate(mut self, rate: impl Into<$crate::math::rate::Rate>) -> Self {
            self.rate = rate.into();
            self
        }
    };
}
pub(crate) use timing_methods;

/// Lets a group set the rate of an animation with a field `rate`, inside of its `impl Animation`.
macro_rules! takes_rate {
    () => {
        fn set_rate(&mut self, rate: &$crate::math::rate::Rate) {
            self.rate = rate.clone();
        }
    };
}
pub(crate) use takes_rate;

/// Computes an item's state for an already-eased progress `alpha`.
///
/// The timeline applies the rate function once; `eval` receives the result.
/// Any `Fn(f32) -> T + Send + Sync` closure is an `Eval<T>`.
///
/// ```
/// use fernim_core::anim::Eval;
/// use fernim_core::prelude::*;
///
/// let e: Box<dyn Eval<ValueTracker>> = Box::new(|a: f32| ValueTracker(10.0 * a));
/// assert_eq!(e.eval(0.5).value(), 5.0);
/// ```
pub trait Eval<T>: Send + Sync {
    /// The state at progress `alpha` (usually in `[0, 1]`).
    fn eval(&self, alpha: f32) -> T;
}

impl<T, F> Eval<T> for F
where
    F: Fn(f32) -> T + Send + Sync,
{
    fn eval(&self, alpha: f32) -> T {
        self(alpha)
    }
}

/// Something [`Scene::play`](crate::scene::Scene::play) can record.
///
/// `record` runs once, at recording time, and writes segments through the
/// [`Recorder`](crate::scene::Recorder), starting at `rec.start()`.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::scene::Recorder;
///
/// struct Count(Handle<ValueTracker>);
///
/// impl Animation for Count {
///     fn duration(&self) -> f32 {
///         1.0
///     }
///     fn record(self: Box<Self>, rec: &mut Recorder) {
///         let from = rec.state(self.0).value();
///         rec.animate(self.0, 0.0, 1.0, Rate::new(linear), move |a: f32| {
///             ValueTracker(from + a)
///         });
///     }
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let h = sc.add(ValueTracker(0.0));
/// sc.play(Count(h));
/// assert_eq!(sc.value(h), 1.0);
/// ```
#[diagnostic::on_unimplemented(
    message = "expected an animation, found `{Self}`",
    label = "expected one such as `Create(x)` or `x.anim().shift(UP)`, or a tuple of 2 to 12, an \
             array or a `Vec` of them"
)]
pub trait Animation {
    /// Length in seconds; the scene cursor advances by this much, unless it is in
    /// a group with its own [duration](GroupExt::duration).
    ///
    /// Groups also have a `duration` that sets it, so theirs is read with
    /// `Animation::duration(&group)`.
    fn duration(&self) -> f32;

    /// Called by [`Scene::play`](crate::scene::Scene::play) before it reads
    /// [`Animation::duration`] and before anything is recorded.
    ///
    /// Here an animation resolves its [`Target`](crate::scene::Target)s, which adds
    /// those that are [new items](crate::scene::IntoTarget#new-items), and may pick
    /// a default duration from the current state of the scene (as [`Write`](struct@Write) does).
    /// It must not record anything itself.
    ///
    /// The default does nothing. An animation that wraps others must forward
    /// the call to each of them: without it, their targets are resolved while
    /// recording, [`Write`](struct@Write) always lasts its shortest default and other
    /// animations may panic. Compositions and tuples do so, and then recompute
    /// their own timing.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Recorder;
    ///
    /// struct Hop(Target<VItem>);
    ///
    /// impl Animation for Hop {
    ///     fn duration(&self) -> f32 {
    ///         1.0
    ///     }
    ///     fn prepare(&mut self, scene: &mut Scene) {
    ///         self.0 = scene.resolve(&self.0).into_target();
    ///     }
    ///     fn record(self: Box<Self>, rec: &mut Recorder) {
    ///         let h = rec.resolve(self.0);
    ///         let from = rec.state(h).clone();
    ///         rec.animate(h, 0.0, 1.0, Rate::new(there_and_back), move |a: f32| {
    ///             from.clone().shift(UP * a)
    ///         });
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// sc.play(Hop(g.part(&[1])));
    /// ```
    fn prepare(&mut self, _scene: &mut crate::scene::Scene) {}

    /// Records the animation into `rec`, starting at `rec.start()`.
    fn record(self: Box<Self>, rec: &mut crate::scene::Recorder);

    /// Sets the rate function, for a group that sets that of all that it has:
    /// `(a, b).rate(linear)`.
    ///
    /// By default it does nothing, as for a [`Wait`]. An animation with a rate changes it here, and
    /// one that wraps others forwards the call to each of them.
    fn set_rate(&mut self, _rate: &Rate) {}

    /// Changes how it moves while it fades, for several fades at once.
    #[doc(hidden)]
    fn going(&mut self, _by: Going) {}

    /// How it is written in a [file](crate::file) with its scene, for an animation of your own:
    /// see [`SavedAnimation`](crate::file::SavedAnimation). It is asked after
    /// [`prepare`](Self::prepare).
    ///
    /// By default it is not known, so the file has nothing but how long it lasts and how it left
    /// the items. An animation that wraps another one can give what that returns.
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let kind = crate::scene::short_type_name::<Self>();
        Err(crate::file::NotSaved::new(format!(
            "`{kind}` does not say how it is saved: see `SavedAnimation`"
        )))
    }

    /// Boxes this animation, e.g. to put several kinds in one `Vec`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let sq = sc.add(Square(1.0));
    /// let anims = vec![FadeIn(sq).boxed(), sq.anim().shift(UP).boxed()];
    /// sc.play(Succession(anims));
    /// assert_eq!(sc.time(), 2.0);
    /// ```
    fn boxed(self) -> Box<dyn Animation>
    where
        Self: Sized + 'static,
    {
        Box::new(self)
    }
}

impl<A: Animation + ?Sized> Animation for Box<A> {
    fn duration(&self) -> f32 {
        (**self).duration()
    }

    fn prepare(&mut self, scene: &mut crate::scene::Scene) {
        (**self).prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut crate::scene::Recorder) {
        A::record(*self, rec);
    }

    fn set_rate(&mut self, rate: &Rate) {
        (**self).set_rate(rate);
    }

    fn going(&mut self, by: Going) {
        (**self).going(by);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        (**self).written()
    }
}
