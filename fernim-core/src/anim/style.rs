//! [`Styled`]: where [`AnimBuilder::match_style`] takes a style from.

use super::AnimBuilder;
use super::builder::{LateStep, Op};
use crate::item::{IntoItem, VItem, Visual};
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;

/// What [`AnimBuilder::match_style`] takes: an item of the scene, by its handle or a [`Target`] such
/// as `g.part(&[1])`, or a `&` of one that is not in it.
///
/// It cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
    message = "expected something with a style, found `{Self}`",
    label = "expected a handle, a `Target` or a `&` of an item"
)]
pub trait Styled: Sealed {
    /// The step that gives its style.
    #[doc(hidden)]
    fn paint<T: Visual>(self, b: AnimBuilder<T>) -> AnimBuilder<T>;
}

mod sealed {
    pub trait Sealed {}
}
use sealed::Sealed;

impl<S: IntoItem<Item: Visual> + Clone> Sealed for &S {}
impl<S: IntoItem<Item: Visual> + Clone> Styled for &S {
    fn paint<T: Visual>(self, b: AnimBuilder<T>) -> AnimBuilder<T> {
        b.painted_as(self.clone().into_item().root())
    }
}

macro_rules! styled_in_scene {
    ($($t:ty),+) => {$(
        impl<S: Visual> Sealed for $t {}
        impl<S: Visual> Styled for $t {
            fn paint<T: Visual>(self, b: AnimBuilder<T>) -> AnimBuilder<T> {
                let of = self.into_target();
                b.painted_later(Painting { of })
            }
        }
    )+};
}
styled_in_scene!(Handle<S>, &Handle<S>, Target<S>, &Target<S>);

/// The step towards the style of an item of the scene.
struct Painting<S: Visual> {
    of: Target<S>,
}

impl<T: Visual, S: Visual> LateStep<T> for Painting<S> {
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let of = crate::file::value(&self.of)?;
        Ok(serde_json::json!({ "match_style": of }))
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.of = scene.resolve(&self.of).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder, _end: &T, _duration: f32) -> Op<T> {
        let of = rec.resolve(&self.of);
        let seen = rec.seen(of);
        AnimBuilder::towards_style(&VItem {
            children: Vec::new(),
            ..seen.root().clone()
        })
    }
}
