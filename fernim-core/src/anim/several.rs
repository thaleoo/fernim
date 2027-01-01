//! [`Subjects`] and [`Several`]: one kind of animation for several items at once.

use super::Animation;
use super::compose::stretch;
use super::fade::Going;
use super::path::Mover;
use crate::item::Visual;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target, check_duration};
use std::marker::PhantomData;

/// What animations such as [`FadeOut`](struct@super::FadeOut) and
/// [`Create`](struct@super::Create) take: an item, or several to animate at the same time, in
/// a tuple of 2 to 12, an array or a `Vec`.
///
/// An item is any [`IntoTarget`]: a handle, a [`Target`] or a new item. With one, the
/// result is the animation itself, such as a `FadeOut<VItem>`. With several it is a
/// [`Several`].
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().on(&mut sc);
/// let dots = [LEFT, RIGHT].map(|p| Dot(p).on(&mut sc));
/// sc.play(FadeIn((axes, Circle(1.0))));
/// sc.play(Create(dots));
/// sc.play(FadeOut((axes, dots[0], dots[1])).duration(2.0));
/// assert_eq!(sc.time(), 4.0);
/// ```
///
/// To change something of each animation, make them one by one:
/// `sc.play(dots.map(|dot| Indicate(dot).color(RED)))`.
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected something to animate, found `{Self}`",
    label = "expected an item, or a tuple of 2 to 12, an array or a `Vec` of them",
    note = "an item is a handle, a `Target`, or a new item that can be cloned; an iterator ends \
            in `.collect::<Vec<_>>()`"
)]
pub trait Subjects: Sealed {
    /// The animation of the kind `K` for them.
    type Out<K: Kind>;
    /// Makes it.
    #[doc(hidden)]
    fn animated<K: Kind>(self, kind: K) -> Self::Out<K>;
    /// Them, to move them.
    #[doc(hidden)]
    fn movers(self) -> Vec<Box<dyn Mover>>;
}

/// A kind of animation that takes [`Subjects`], with what it needs apart from the item.
#[doc(hidden)]
pub trait Kind: 'static {
    /// The animation of one item.
    type Of<T: Visual>: Animation + 'static;
    fn of<T: Visual>(&self, item: Target<T>) -> Self::Of<T>;
}

mod sealed {
    use super::*;

    /// Keeps [`Subjects`] for the types of this module.
    pub trait Sealed {}

    impl<X: IntoTarget<Item: Visual>> Sealed for X {}
    impl<X: IntoTarget<Item: Visual>> Sealed for Vec<X> {}
    impl<X: IntoTarget<Item: Visual>, const N: usize> Sealed for [X; N] {}
}
use sealed::Sealed;

/// The same kind of animation for several items, which start together: what
/// `FadeOut((a, b))` gives. See [`Subjects`].
///
/// It lasts as long as the longest one, which is only different from the rest with
/// [`Write`](struct@super::Write), whose default duration depends on the item.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let squares = [LEFT, RIGHT].map(|at| Square(1.0).shift(at));
/// let circle = sc.add(Circle(1.0));
/// sc.play((
///     Create(squares).rate(linear),
///     FadeOut(circle),
/// ));
/// assert_eq!(sc.time(), 1.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Several<K = ()> {
    anims: Vec<Box<dyn Animation>>,
    /// What it has been told to last.
    told: Option<f32>,
    kind: PhantomData<fn() -> K>,
}

impl<K> Several<K> {
    pub(super) fn new(anims: Vec<Box<dyn Animation>>) -> Self {
        Self {
            anims,
            told: None,
            kind: PhantomData,
        }
    }

    pub(super) fn going(mut self, by: Going) -> Self {
        self.anims.iter_mut().for_each(|anim| anim.going(by));
        self
    }

    /// Sets how long it lasts, in seconds. If the animations did not last the same, they
    /// keep their proportion.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.told = Some(seconds);
        self
    }

    /// Sets the rate function of each one.
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.set_rate(&rate.into());
        self
    }

    /// What the longest one lasts by itself.
    fn natural(&self) -> f32 {
        let durations = self.anims.iter().map(|a| Animation::duration(&**a));
        durations.fold(0.0, f32::max)
    }
}

impl<K> Animation for Several<K> {
    fn duration(&self) -> f32 {
        self.told.unwrap_or_else(|| self.natural())
    }

    fn prepare(&mut self, scene: &mut Scene) {
        for anim in &mut self.anims {
            anim.prepare(scene);
        }
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let duration = Animation::duration(&*self);
        check_duration(duration, "an animation of several items");
        rec.stretched(stretch(self.natural(), duration), |rec| {
            for anim in self.anims {
                rec.after(rec.mark(), |rec| anim.record(rec));
            }
        });
    }

    fn set_rate(&mut self, rate: &Rate) {
        self.anims.iter_mut().for_each(|anim| anim.set_rate(rate));
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let anims = self.anims.iter().map(|anim| &**anim);
        super::compose::written_group("AnimationGroup", anims, self.told, |_| Ok(()))
    }
}

fn boxed<K: Kind, X: IntoTarget<Item: Visual>>(kind: &K, item: X) -> Box<dyn Animation> {
    kind.of(item.into_target()).boxed()
}

fn mover(item: impl IntoTarget<Item: Visual>) -> Box<dyn Mover> {
    Box::new(item.into_target())
}

impl<X: IntoTarget<Item: Visual>> Subjects for X {
    type Out<K: Kind> = K::Of<X::Item>;
    fn animated<K: Kind>(self, kind: K) -> K::Of<X::Item> {
        kind.of(self.into_target())
    }
    fn movers(self) -> Vec<Box<dyn Mover>> {
        vec![mover(self)]
    }
}

impl<X: IntoTarget<Item: Visual>> Subjects for Vec<X> {
    type Out<K: Kind> = Several<K>;
    fn animated<K: Kind>(self, kind: K) -> Several<K> {
        Several::new(self.into_iter().map(|item| boxed(&kind, item)).collect())
    }
    fn movers(self) -> Vec<Box<dyn Mover>> {
        self.into_iter().map(mover).collect()
    }
}

impl<X: IntoTarget<Item: Visual>, const N: usize> Subjects for [X; N] {
    type Out<K: Kind> = Several<K>;
    fn animated<K: Kind>(self, kind: K) -> Several<K> {
        Several::new(self.map(|item| boxed(&kind, item)).into())
    }
    fn movers(self) -> Vec<Box<dyn Mover>> {
        self.map(mover).into()
    }
}

macro_rules! tuple_subjects {
    ($($name:ident),+) => {
        impl<$($name: IntoTarget<Item: Visual>),+> Sealed for ($($name,)+) {}

        impl<$($name: IntoTarget<Item: Visual>),+> Subjects for ($($name,)+) {
            type Out<Of: Kind> = Several<Of>;
            fn animated<Of: Kind>(self, kind: Of) -> Several<Of> {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                Several::new(vec![$(boxed(&kind, $name)),+])
            }
            fn movers(self) -> Vec<Box<dyn Mover>> {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                vec![$(mover($name)),+]
            }
        }
    };
}

crate::short::tuples!(tuple_subjects);

/// The function of each animation that takes [`Subjects`], in the module that defines its
/// type, as those of [`short!`](crate::short::short) are.
macro_rules! takes_several {
    ($($name:ident $(($arg:ident: $given:ty as $ty:ty))?)+) => {$(
        impl $crate::anim::several::Kind for $crate::anim::several::kinds::$name {
            type Of<T: $crate::item::Visual> = $name<T>;
            fn of<T: $crate::item::Visual>(&self, item: $crate::scene::Target<T>) -> $name<T> {
                $name::new(item $(, { let $arg: &$ty = &self.0; $arg.clone() })?)
            }
        }

        #[doc = concat!("[`", stringify!($name), "::new`] for one item, or for several at once in a")]
        /// tuple, an array or a `Vec`: see [`Subjects`](crate::anim::Subjects).
        #[allow(non_snake_case)]
        #[must_use = $crate::short::unused!()]
        pub fn $name<S: $crate::anim::Subjects>(
            items: S,
            $($arg: $given,)?
        ) -> S::Out<$crate::anim::several::kinds::$name> {
            items.animated($crate::anim::several::kinds::$name $(({ let $arg: $ty = $arg.into(); $arg }))?)
        }
    )+};
}
pub(super) use takes_several;

/// The names of the animations that take [`Subjects`], as types without an item.
#[doc(hidden)]
pub mod kinds {
    use crate::coords::Place;
    use glam::Vec3;

    macro_rules! kinds {
        ($($name:ident)+) => {$(pub struct $name;)+};
    }
    kinds!(FadeIn FadeOut Create Uncreate DrawBorderThenFill Write GrowFromCenter Indicate);
    kinds!(Flash FocusOn Circumscribe ShowPassingFlash ApplyWave Wiggle Broadcast Add Blink);
    pub struct GrowFromPoint(pub Place);
    pub struct GrowFromEdge(pub Vec3);
}
