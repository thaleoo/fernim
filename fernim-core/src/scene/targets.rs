//! [`Targets`]: one item or several, for the methods of the scene.

use super::{IntoTarget, Scene, Target};
use crate::item::Item;

/// What [`Scene::save`], [`Scene::show`] and [`Scene::remove`] take: an item, or several in a tuple
/// of 2 to 12, an array or a `Vec`.
///
/// An item is any [`IntoTarget`], also the [camera](Scene::camera) and the trackers.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let dots = [LEFT, RIGHT].map(|p| sc.add(Dot(p)));
/// sc.remove((axes, dots[0]));
/// sc.show(axes);
/// sc.remove(dots);
/// ```
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected an item of the scene, found `{Self}`",
    label = "expected a handle, or a tuple of 2 to 12, an array or a `Vec` of them",
    note = "an iterator ends in `.collect::<Vec<_>>()`"
)]
pub trait Targets: sealed::Sealed {
    /// Does something with each one, in order.
    #[doc(hidden)]
    fn each(self, scene: &mut Scene, act: impl Act);
}

/// What is done with each item.
#[doc(hidden)]
pub trait Act {
    fn on<T: Item>(&self, scene: &mut Scene, item: Target<T>);
}

mod sealed {
    pub trait Sealed {}
}

impl<X: IntoTarget> sealed::Sealed for X {}
impl<X: IntoTarget> Targets for X {
    #[track_caller]
    fn each(self, scene: &mut Scene, act: impl Act) {
        act.on(scene, self.into_target());
    }
}

macro_rules! list_targets {
    ($([$($n:tt)*] $list:ty),+) => {$(
        impl<X: IntoTarget $($n)*> sealed::Sealed for $list {}
        impl<X: IntoTarget $($n)*> Targets for $list {
            #[track_caller]
            fn each(self, scene: &mut Scene, act: impl Act) {
                for item in self {
                    act.on(scene, item.into_target());
                }
            }
        }
    )+};
}
list_targets!([] Vec<X>, [, const N: usize] [X; N]);

macro_rules! tuple_targets {
    ($($name:ident),+) => {
        impl<$($name: IntoTarget),+> sealed::Sealed for ($($name,)+) {}
        impl<$($name: IntoTarget),+> Targets for ($($name,)+) {
            #[track_caller]
            fn each(self, scene: &mut Scene, act: impl Act) {
                #[allow(non_snake_case)]
                let ($($name,)+) = self;
                $(act.on(scene, $name.into_target());)+
            }
        }
    };
}
crate::short::tuples!(tuple_targets);

/// The methods of [`Scene`] for each item, as [`Act`].
macro_rules! acts {
    ($($name:ident => $method:ident),+) => {$(
        pub(super) struct $name;
        impl Act for $name {
            #[track_caller]
            fn on<T: Item>(&self, scene: &mut Scene, item: Target<T>) {
                scene.$method(item);
            }
        }
    )+};
}
acts!(Save => save_one, Show => show_one, Remove => remove_one);
