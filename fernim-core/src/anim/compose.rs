//! Composition: [`LaggedStart`], [`Succession`], [`Wait`], and tuples and lists of animations.
//!
//! Compositions only shift and stretch their children's offsets; each child records itself.

use super::Animation;
use crate::math::rate::Rate;
use crate::scene::{Recorder, Scene, check_duration};

/// Several animations: a tuple of 2 to 12, an array or a `Vec`.
///
/// They are an animation too, with all of them at once. A group such as
/// [`Succession`](struct@Succession) plays them in another way.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let [a, b] = [LEFT, RIGHT].map(|at| sc.add(Square(1.0).shift(at)));
/// // of several kinds
/// sc.play(Succession((FadeIn(a), Wait(0.5), b.anim().shift(UP))));
/// // of the same one
/// sc.play(LaggedStart([a, b].map(FadeOut), 0.5));
/// // as many as there are, of several kinds
/// let mut anims = vec![FadeIn(a).boxed()];
/// anims.push(b.anim().shift(DOWN).boxed());
/// sc.play(anims);
/// ```
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected several animations, found `{Self}`",
    label = "expected a tuple of 2 to 12 animations, an array or a `Vec`",
    note = "an iterator ends in `.collect::<Vec<_>>()`"
)]
pub trait Animations: Sealed {
    /// All of them, in order.
    fn into_boxes(self) -> Vec<Box<dyn Animation>>;
}

impl<A: Animation + 'static> Animations for Vec<A> {
    fn into_boxes(self) -> Vec<Box<dyn Animation>> {
        self.into_iter().map(Animation::boxed).collect()
    }
}

impl<A: Animation + 'static, const N: usize> Animations for [A; N] {
    fn into_boxes(self) -> Vec<Box<dyn Animation>> {
        self.into_iter().map(Animation::boxed).collect()
    }
}

mod sealed {
    /// Keeps [`Animations`](super::Animations) and [`GroupExt`](super::GroupExt) for the
    /// types of this module.
    pub trait Sealed {}

    impl<A> Sealed for Vec<A> {}
    impl<A, const N: usize> Sealed for [A; N] {}
}
use sealed::Sealed;

/// By how much to stretch something that lasts `natural` seconds to last `seconds`. What
/// takes no time stays so.
pub(super) fn stretch(natural: f32, seconds: f32) -> f64 {
    if natural > 0.0 {
        f64::from(seconds) / f64::from(natural)
    } else {
        1.0
    }
}

/// Children with their offset inside the composition.
struct Staged {
    // f64 so that many steps don't accumulate error
    children: Vec<(f64, Box<dyn Animation>)>,
    /// What the children take by themselves.
    natural: f32,
    /// What the composition has been told to last.
    told: Option<f32>,
    lag: f32,
    what: &'static str,
}

impl Staged {
    /// Child `i + 1` starts `lag · d_i` after child `i`.
    #[track_caller]
    fn new(anims: Vec<Box<dyn Animation>>, lag: f32, what: &'static str) -> Self {
        assert!(
            lag.is_finite() && lag >= 0.0,
            "fernim: invalid lag ratio {lag} in {what}"
        );
        let mut staged = Self {
            children: anims.into_iter().map(|a| (0.0, a)).collect(),
            natural: 0.0,
            told: None,
            lag,
            what,
        };
        staged.layout();
        staged
    }

    fn duration(&self) -> f32 {
        self.told.unwrap_or(self.natural)
    }

    /// Computes every child's offset and the natural duration from the children's durations.
    #[track_caller]
    fn layout(&mut self) {
        let mut offset = 0.0f64;
        let mut duration = 0.0f64;
        for (start, child) in &mut self.children {
            let d = child.duration();
            check_duration(d, self.what);
            let d = f64::from(d);
            duration = duration.max(offset + d);
            *start = offset;
            offset += f64::from(self.lag) * d;
        }
        self.natural = duration as f32;
    }

    /// Prepares every child against `scene`, then lays them out again.
    ///
    /// Children see the scene as it is when the composition is played, not
    /// after their earlier siblings have run.
    fn prepare(&mut self, scene: &mut Scene) {
        for (_, child) in &mut self.children {
            child.prepare(scene);
        }
        self.layout();
    }

    fn set_rate(&mut self, rate: &Rate) {
        for (_, child) in &mut self.children {
            child.set_rate(rate);
        }
    }

    #[cfg(feature = "files")]
    fn written(&self, name: &str, default_lag: f32, told: Option<f32>) -> crate::file::Written {
        let anims = self.children.iter().map(|(_, child)| &**child);
        written_group(name, anims, told, |fields| {
            fields.put_unless("lag_ratio", &self.lag, &default_lag)
        })
    }

    fn record(self, rec: &mut Recorder) {
        let by = stretch(self.natural, self.duration());
        let mut children = self.children;
        // each item must be recorded in time order; stable sort by start
        children.sort_by(|x, y| x.0.total_cmp(&y.0));
        let one_by_one = self.lag >= 1.0;
        rec.stretched(by, |rec| {
            let mark = rec.mark();
            for (offset, child) in children {
                let since = if one_by_one { mark } else { rec.mark() };
                rec.with_offset(offset, |rec| rec.after(since, |rec| child.record(rec)));
            }
        });
    }
}

/// How a group is written. An animation that is code is only itself left out.
#[cfg(feature = "files")]
pub(super) fn written_group<'a>(
    name: &str,
    anims: impl Iterator<Item = &'a dyn Animation>,
    told: Option<f32>,
    more: impl FnOnce(&mut crate::file::Fields) -> Result<(), crate::file::NotSaved>,
) -> crate::file::Written {
    let anims = anims.map(crate::file::written_or_code).collect();
    group_of(name, anims, told, more)
}

#[cfg(feature = "files")]
fn group_of(
    name: &str,
    anims: Vec<serde_json::Value>,
    told: Option<f32>,
    more: impl FnOnce(&mut crate::file::Fields) -> Result<(), crate::file::NotSaved>,
) -> crate::file::Written {
    let mut fields = crate::file::Fields::default();
    fields.put("anims", &anims)?;
    more(&mut fields)?;
    fields.put_unless("duration", &told, &None)?;
    Ok(fields.named(name))
}

/// The duration and the rate of a composition, and its `impl Animation`.
macro_rules! staged_animation {
    ($name:ident, $lag:expr) => {
        impl $name {
            /// Sets how long the whole lasts, in seconds. What is inside is stretched or
            /// shortened in proportion. If what is inside takes no time by itself, it
            /// happens at the start.
            ///
            /// So of those that start together, what is shorter than the longest one ends before
            /// the whole, also if it was given exactly `seconds`: 0.6 s next to 1 s, in a group
            /// of 0.6 s, end at 0.36 s.
            ///
            /// With `0.0`, nothing inside takes any time. So a
            /// [`MoveAlongPath`](struct@crate::anim::MoveAlongPath) after a change of its path in
            /// the same [`Succession`](struct@Succession) does not see that change.
            ///
            /// # Panics
            ///
            /// When played or put in another group, if `seconds` is negative or not finite.
            pub fn duration(mut self, seconds: f32) -> Self {
                self.staged.told = Some(seconds);
                self
            }

            /// Sets the rate function of each animation inside, whatever it had. When each one
            /// starts does not change.
            pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
                self.staged.set_rate(&rate.into());
                self
            }
        }

        impl Animation for $name {
            fn duration(&self) -> f32 {
                self.staged.duration()
            }

            fn prepare(&mut self, scene: &mut Scene) {
                self.staged.prepare(scene);
            }

            fn record(self: Box<Self>, rec: &mut Recorder) {
                self.staged.record(rec);
            }

            fn set_rate(&mut self, rate: &Rate) {
                self.staged.set_rate(rate);
            }

            #[cfg(feature = "files")]
            fn written(&self) -> crate::file::Written {
                (self.staged).written(stringify!($name), $lag, self.staged.told)
            }
        }
    };
}

staged_animation!(LaggedStart, LaggedStart::DEFAULT_LAG);
staged_animation!(Succession, 1.0);

/// Starts each animation when the previous one is `lag_ratio` done.
///
/// `0.0` plays them together, `1.0` one after another. The default is
/// [`LaggedStart::DEFAULT_LAG`] (`0.05`).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let squares = [LEFT, ORIGIN, RIGHT].map(|at| sc.add(Square(0.5).shift(at)));
/// sc.play(LaggedStart(squares.map(|h| h.anim().shift(UP)), 0.5)); // starts at 0, 0.5, 1.0
/// assert_eq!(sc.time(), 2.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct LaggedStart {
    staged: Staged,
}

impl LaggedStart {
    /// How it is written if it lasts `told`.
    #[cfg(feature = "files")]
    pub(super) fn written_in(&self, told: Option<f32>) -> crate::file::Written {
        (self.staged).written("LaggedStart", Self::DEFAULT_LAG, told)
    }

    /// The usual lag ratio, `0.05`.
    pub const DEFAULT_LAG: f32 = 0.05;

    /// `anims`, each starting `lag_ratio` × the previous one's duration after it.
    ///
    /// # Panics
    ///
    /// If `lag_ratio` or a child's duration is negative or not finite. When
    /// played, if two children animate the same item at overlapping times.
    ///
    /// Each item must be recorded in time order. Children are recorded sorted by
    /// start time, but a nested composition records all of its own children
    /// together: if it animates an item later than a sibling that starts at the
    /// same time or after it and also touches that item, recording panics
    /// (`"recorded at …, before a previously recorded segment"`). Reorder so the
    /// animation that touches the item earliest comes first, or split them into
    /// separate `play`s.
    #[track_caller]
    pub fn new(anims: impl Animations, lag_ratio: f32) -> Self {
        Self {
            staged: Staged::new(anims.into_boxes(), lag_ratio, "LaggedStart"),
        }
    }
}

/// Plays animations one after another; lasts the sum of their durations.
///
/// Each child reads the state left by the previous ones.
///
/// Three things use the scene as it is when the `play` begins, not after the
/// earlier siblings: which part a [`Target`](crate::scene::Target) such as
/// `g.part(&[1])` is, a default duration that depends on the item (as in
/// [`Write`](struct@crate::anim::Write)), and where
/// [`next_to`](crate::item::ItemExt::next_to) puts an item next to a handle or
/// coordinates. The state that is animated is still the one the previous children
/// leave.
///
/// An item linked to a coordinate system ([`Scene::attach`], [`Scene::pin`])
/// is animated in the system as it is when the `Succession` starts: a `shift`
/// after a change of range is measured with the old range. `move_to(axes.at(..))`
/// does end at those coordinates. To measure in the new range, use separate
/// `play`s.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(1.0));
/// sc.play(Succession((
///     sq.anim().shift(RIGHT),
///     sq.anim().shift(UP).duration(2.0),
/// )));
/// assert_eq!(sc.time(), 3.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Succession {
    staged: Staged,
}

impl Succession {
    /// `anims`, each starting when the previous one ends.
    ///
    /// # Panics
    ///
    /// If a child's duration is negative or not finite. When played, if two
    /// children animate the same item at overlapping times.
    #[track_caller]
    pub fn new(anims: impl Animations) -> Self {
        Self {
            staged: Staged::new(anims.into_boxes(), 1.0, "Succession"),
        }
    }
}

/// Does nothing for the given seconds; useful as a pause inside a
/// [`Succession`](struct@Succession).
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(1.0));
/// sc.play(Succession((Wait(0.5), FadeOut(sq))));
/// assert_eq!(sc.time(), 1.5);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Wait(pub f32);

impl Animation for Wait {
    fn duration(&self) -> f32 {
        self.0
    }

    fn record(self: Box<Self>, _rec: &mut Recorder) {}

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        Ok(serde_json::json!({ "Wait": crate::file::value(&self.0)? }))
    }
}

/// The duration and the rate of a whole tuple or list of animations. The other groups have methods
/// of their own.
///
/// It cannot be implemented outside this crate.
pub trait GroupExt: Animation + Sized + Sealed {
    /// Sets how long the whole lasts, in seconds. What is inside is stretched or
    /// shortened in proportion. If what is inside takes no time by itself, it happens at
    /// the start.
    ///
    /// So what is shorter than the longest one ends before the whole, also if it was given
    /// exactly `seconds`: 0.6 s next to 1 s, in one of 0.6 s, end at 0.36 s.
    ///
    /// With `0.0`, nothing inside takes any time. So a
    /// [`MoveAlongPath`](struct@crate::anim::MoveAlongPath) after a change of its path in the
    /// same [`Succession`](struct@Succession) does not see that change.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Square(1.0));
    /// let b = sc.add(Circle(1.0));
    /// // the first one ends at 1.5 s
    /// sc.play((a.anim().shift(UP), FadeOut(b).duration(2.0)).duration(3.0));
    /// assert_eq!(sc.time(), 3.0);
    /// ```
    ///
    /// # Panics
    ///
    /// When played or put in another group, if `seconds` is negative or not finite.
    fn duration(self, seconds: f32) -> Timed<Self> {
        Timed {
            group: self,
            seconds,
        }
    }

    /// Sets the rate function of each animation, whatever it had.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Square(1.0));
    /// let b = sc.add(Circle(1.0));
    /// sc.play((a.anim().shift(UP), b.anim().shift(DOWN)).rate(linear));
    /// let quarter = sc.finish().eval_item(a, 0.25).unwrap();
    /// assert_eq!(quarter.center(), UP * 0.25);
    /// ```
    fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.set_rate(&rate.into());
        self
    }
}

/// A tuple or a list of animations with its own duration, from [`GroupExt::duration`].
#[must_use = "it does nothing until it is played"]
pub struct Timed<G> {
    group: G,
    seconds: f32,
}

impl<G: Animation> Timed<G> {
    /// Sets the rate function of each animation, as [`GroupExt::rate`].
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.group.set_rate(&rate.into());
        self
    }
}

impl<G: Animation> Animation for Timed<G> {
    fn duration(&self) -> f32 {
        self.seconds
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.group.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let by = stretch(self.group.duration(), self.seconds);
        rec.stretched(by, |rec| Box::new(self.group).record(rec));
    }

    fn set_rate(&mut self, rate: &Rate) {
        self.group.set_rate(rate);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        // what is all at once is a list
        let anims = match self.group.written()? {
            serde_json::Value::Array(anims) => anims,
            one => vec![one],
        };
        group_of("AnimationGroup", anims, Some(self.seconds), |_| Ok(()))
    }
}

/// Records `anims` all at once.
///
/// Children are recorded sorted by when they start, but a composition inside records all of its own
/// together: if it animates an item later than one next to it that starts at the same time or after
/// it and also touches that item, recording panics.
fn record_together(anims: impl Animations, rec: &mut Recorder) {
    Staged::new(anims.into_boxes(), 0.0, "a group of animations").record(rec);
}

/// What lists of animations are: all at once, or what another group is made of.
macro_rules! list_animation {
    ($([$($n:tt)*] $list:ty),+) => {$(
        impl<A: Animation + 'static $($n)*> Animation for $list {
            fn duration(&self) -> f32 {
                self.iter().map(Animation::duration).fold(0.0, f32::max)
            }

            fn prepare(&mut self, scene: &mut Scene) {
                self.iter_mut().for_each(|anim| anim.prepare(scene));
            }

            fn record(self: Box<Self>, rec: &mut Recorder) {
                record_together(*self, rec);
            }

            fn set_rate(&mut self, rate: &Rate) {
                self.iter_mut().for_each(|anim| anim.set_rate(rate));
            }

            #[cfg(feature = "files")]
            fn written(&self) -> crate::file::Written {
                let anims = self.iter().map(|anim| crate::file::written_or_code(anim));
                Ok(serde_json::Value::Array(anims.collect()))
            }
        }

        impl<A: Animation + 'static $($n)*> GroupExt for $list {}
    )+};
}
list_animation!([] Vec<A>, [, const N: usize] [A; N]);

/// What tuples of animations are, as lists.
macro_rules! tuple_animation {
    ($($name:ident),+) => {
        impl<$($name: Animation + 'static),+> Animation for ($($name,)+) {
            fn duration(&self) -> f32 {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                let mut d = 0.0f32;
                $(d = d.max($name.duration());)+
                d
            }

            fn prepare(&mut self, scene: &mut Scene) {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                $($name.prepare(scene);)+
            }

            fn record(self: Box<Self>, rec: &mut Recorder) {
                record_together(*self, rec);
            }

            fn set_rate(&mut self, rate: &Rate) {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                $($name.set_rate(rate);)+
            }

            #[cfg(feature = "files")]
            fn written(&self) -> crate::file::Written {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                Ok(serde_json::Value::Array(vec![
                    $(crate::file::written_or_code($name)),+
                ]))
            }
        }

        impl<$($name),+> Sealed for ($($name,)+) {}

        impl<$($name: Animation + 'static),+> Animations for ($($name,)+) {
            fn into_boxes(self) -> Vec<Box<dyn Animation>> {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                vec![$($name.boxed()),+]
            }
        }

        impl<$($name: Animation + 'static),+> GroupExt for ($($name,)+) {}
    };
}

crate::short::tuples!(tuple_animation);

crate::short::short! {
    Succession (anims: impl Animations) -> Succession;
    LaggedStart (anims: impl Animations, lag_ratio: f32) -> LaggedStart;
}
