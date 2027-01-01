//! [`Restore`].

use super::several::Several;
use super::{Animation, Eval, timing_methods};
use crate::item::{ComplexTracker, Interpolate, Item, ValueTracker, Visual, align_vitems};
use crate::math::rate::Rate;
use crate::scene::{Camera, IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;
use std::any::Any;

/// Takes an item back to how it was when [`Scene::save`] was called, whatever has happened to it
/// since then.
///
/// At the end it is exactly what was saved: its place, its shape and its style, and what its type
/// has of its own, such as the range of some [`Axes`](struct@crate::coords::Axes), which take their
/// graphs along. It can be restored as many times as wanted, to the last time that it was saved.
///
/// It takes one item or several, as [`FadeOut`](struct@super::FadeOut) does, and also the
/// [camera](Scene::camera) and the trackers, together or not.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = Square(1.0).on(&mut sc);
/// let cam = sc.camera();
/// sc.save((square, cam));
/// sc.play(square.anim().shift(RIGHT * 3.0).color(RED));
/// sc.play(cam.anim().zoom(3.0).move_to(RIGHT * 3.0));
/// sc.play(Restore((square, cam)).duration(2.0));
/// assert_eq!(sc.get(square).center(), ORIGIN);
/// ```
///
/// Nothing else is saved. A hidden item is hidden after it, and what is linked to axes or has an
/// updater still has that on top. A camera that was [following](super::AnimBuilder::follow)
/// something goes back to it, wherever it is now, and one that
/// [turns by itself](Handle::spin) stops at the angle that it had.
///
/// # Panics
///
/// When played, if the item was not saved, or if it has a value that
/// [goes on by itself](Handle::run).
#[must_use = "it does nothing until it is played"]
pub struct Restore<T: Item> {
    item: Target<T>,
    duration: f32,
    rate: Rate,
    way: Way<T>,
}

/// How to go from one state to another.
type Way<T> = fn(&T, &T) -> Box<dyn Eval<T>>;

impl<T: Visual> Restore<T> {
    /// Takes `item` back to what was saved of it (1 s, `smooth`).
    pub fn new(item: impl IntoTarget<Item = T>) -> Self {
        Self::by(item.into_target(), as_drawn)
    }
}

impl<T: Item> Restore<T> {
    /// For what is not drawn, but has a way of its own to go to another state.
    pub(crate) fn of_value(h: Handle<T>) -> Self {
        Self::by(h.into_target(), as_value)
    }

    fn by(item: Target<T>, way: Way<T>) -> Self {
        Self {
            item,
            duration: 1.0,
            rate: Rate::default(),
            way,
        }
    }

    /// With the duration and the rate of a file.
    #[cfg(feature = "files")]
    pub(crate) fn timed(mut self, from: &mut crate::file::Fields) -> Result<Self, String> {
        self.duration = from.or("duration", 1.0)?;
        self.rate = from.or("rate", Rate::default())?;
        Ok(self)
    }

    timing_methods!("smooth");
}

/// In the way of its type, if it has one, and point by point if that only leaves the drawing as it
/// is until the end, as when it has turned into something else.
fn as_drawn<T: Visual>(from: &T, to: &T) -> Box<dyn Eval<T>> {
    let (from, to) = (from.clone(), to.clone());
    let goes = |half: T| half.root() != from.root() || from.root() == to.root();
    if from.mixed(&to, 0.5).is_some_and(goes) {
        return as_value(&from, &to);
    }
    let (a, b) = align_vitems(from.root(), to.root());
    Box::new(move |t: f32| {
        let mut now = from.mixed(&to, t).unwrap_or_else(|| from.clone());
        *now.root_mut() = a.interpolate(&b, t);
        now
    })
}

/// For what is not drawn.
fn as_value<T: Item>(from: &T, to: &T) -> Box<dyn Eval<T>> {
    let (from, to) = (from.clone(), to.clone());
    Box::new(move |a: f32| from.mixed(&to, a).unwrap_or_else(|| to.clone()))
}

impl<T: Item> Animation for Restore<T> {
    crate::anim::takes_rate!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.item = scene.resolve(&self.item).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.item);
        let end = rec.kept(h);
        let mut to = end.clone();
        let turn = (&to as &dyn Any).downcast_ref::<Camera>().map(Camera::turn);
        let turns = turn.is_some_and(|turn| {
            rec.turn_meanwhile(h, self.duration, &self.rate, true, move |_| turn)
        });
        if !turns {
            rec.drive(h, self.duration, "`Restore`");
        }
        let from = rec.state(h).clone();
        if turns {
            Camera::keep_turn(&mut to, &from);
        }
        let way = (self.way)(&from, &to);
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            if a == 1.0 { to.clone() } else { way.eval(a) }
        });
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let mut fields = crate::file::Fields::default();
        fields.put("item", &self.item)?;
        fields.put_unless("duration", &self.duration, &1.0)?;
        fields.put_unless("rate", &self.rate, &Rate::default())?;
        Ok(fields.named("Restore"))
    }
}

/// What [`Restore`](fn@Restore) takes: an item, the camera or a tracker, or several of any of them in
/// a tuple of 2 to 12, an array or a `Vec`.
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected something to restore, found `{Self}`",
    label = "expected an item, the camera or a tracker, or a tuple of 2 to 12, an array or a `Vec` \
             of them"
)]
pub trait Restorable: sealed::Sealed {
    /// The animation: a [`Restore`](struct@Restore), or a [`Several`].
    type Out;
    /// Makes it.
    #[doc(hidden)]
    fn restored(self) -> Self::Out;
}

/// One of what [`Restorable`] is made of.
#[doc(hidden)]
pub trait One {
    type Item: Item;
    fn restore(self) -> Restore<Self::Item>;
}

mod sealed {
    pub trait Sealed {}
}

impl<X: IntoTarget<Item: Visual>> One for X {
    type Item = X::Item;
    fn restore(self) -> Restore<X::Item> {
        Restore::new(self)
    }
}

macro_rules! restorable_values {
    ($($t:ty),+) => {$(
        impl One for Handle<$t> {
            type Item = $t;
            fn restore(self) -> Restore<$t> {
                Restore::of_value(self)
            }
        }
    )+};
}
restorable_values!(Camera, ValueTracker, ComplexTracker);

impl<X: One> sealed::Sealed for X {}
impl<X: One> Restorable for X {
    type Out = Restore<X::Item>;
    fn restored(self) -> Self::Out {
        self.restore()
    }
}

impl<X: One> sealed::Sealed for Vec<X> {}
impl<X: One> Restorable for Vec<X> {
    type Out = Several;
    fn restored(self) -> Several {
        Several::new(self.into_iter().map(|x| x.restore().boxed()).collect())
    }
}

impl<X: One, const N: usize> sealed::Sealed for [X; N] {}
impl<X: One, const N: usize> Restorable for [X; N] {
    type Out = Several;
    fn restored(self) -> Several {
        Several::new(self.map(|x| x.restore().boxed()).into())
    }
}

macro_rules! tuple_restorable {
    ($($name:ident),+) => {
        impl<$($name: One),+> sealed::Sealed for ($($name,)+) {}
        impl<$($name: One),+> Restorable for ($($name,)+) {
            type Out = Several;
            fn restored(self) -> Several {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                Several::new(vec![$($name.restore().boxed()),+])
            }
        }
    };
}
crate::short::tuples!(tuple_restorable);

/// [`Restore::new`] for one item, the camera or a tracker, or for several of them at once in a
/// tuple, an array or a `Vec`.
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played"]
pub fn Restore<R: Restorable>(items: R) -> R::Out {
    items.restored()
}
