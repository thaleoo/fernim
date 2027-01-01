//! [`struct@Clear`]: takes away all that is in sight.

use super::fields::written;
use super::{Animation, timing_methods};
use crate::item::Item;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::ItemId;

/// Fades out all that is in sight, and hides it. [`keep`](Self::keep) leaves an item out.
///
/// It also takes away what has no variable, such as the dot here:
///
/// ```
/// use fernim_core::anim::Clear;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let title = sc.add(Square(1.0).shift(UP * 3.0));
/// sc.play(FadeIn(Dot(ORIGIN)));
/// // the circle comes in while the dot goes
/// sc.play((Clear().keep(title), FadeIn(Circle(1.0))));
/// sc.play(Clear());
/// assert_eq!(sc.time(), 2.5);
/// let tl = sc.finish();
/// assert_eq!(tl.frame_at(1.75).unwrap().items.len(), 2);
/// assert!(tl.frame_at(2.5).unwrap().items.is_empty());
/// ```
///
/// Each item keeps its state and its look, so [`Scene::show`] or
/// [`FadeIn`](struct@super::FadeIn) bring it back as it was. The camera does not change.
///
/// # What is in sight
///
/// What is visible when the `Clear` starts. In a [`Succession`](struct@super::Succession)
/// that is what the steps before have left. What another animation brings in at that moment
/// does not count, so it stays: the order in `(Clear(), FadeIn(b))` does not matter.
///
/// An item that is out of the frame or transparent counts. One that draws nothing, such as a
/// [`ValueTracker`](struct@crate::item::ValueTracker), does not, and goes on as it was. An item of
/// yours draws if its [`render`](Item::render) adds something for the state that is known
/// when the `Clear` is recorded; if a simulation fills it later, [remove](Scene::remove) it.
///
/// A group prepares all its steps when it starts, so something visible that a later step
/// adds by itself is in sight from then on, and a `Clear` before that step takes it away.
///
/// In a group, a `Clear` does not know about what is recorded after it. If one that starts
/// late has to take away what another branch of the group shows before that, put that branch
/// first.
///
/// # What moves
///
/// What fades is what is drawn at each instant, so an item with updaters, a link or a
/// [simulation](Scene::simulate) goes on moving meanwhile. Its simulation ends when it is
/// hidden: [`Scene::stop_simulation`] finds it already stopped, and panics. As after any
/// simulation, what is recorded next starts from the state that the item had when it began.
///
/// # Panics
///
/// When played, if another animation changes at the same time an item that is taken away.
/// Keep it, or play one after the other.
#[must_use = "it does nothing until it is played"]
pub struct Clear {
    kept: Vec<Box<dyn Kept>>,
    duration: f32,
    rate: Rate,
}

/// An item to keep, whatever its type.
trait Kept {
    fn prepare(&mut self, scene: &mut Scene);
    fn root(&self, rec: &mut Recorder) -> ItemId;
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written;
}

impl<T: Item> Kept for Target<T> {
    fn prepare(&mut self, scene: &mut Scene) {
        *self = scene.resolve(&*self).into_target();
    }

    fn root(&self, rec: &mut Recorder) -> ItemId {
        let h = rec.resolve(self);
        rec.root_of(h)
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        crate::file::value(self)
    }
}

impl Clear {
    /// Takes away all that is in sight (0.5 s, `smooth`).
    pub fn new() -> Self {
        Self {
            kept: Vec::new(),
            duration: 0.5,
            rate: Rate::default(),
        }
    }

    /// Leaves `item` as it is. It can be called several times. With a part, its whole item
    /// is kept.
    ///
    /// # Panics
    ///
    /// When played, if `item` cannot be resolved (see [`Scene::resolve`]).
    pub fn keep(mut self, item: impl IntoTarget) -> Self {
        self.kept.push(Box::new(item.into_target()));
        self
    }

    timing_methods!("smooth", "0.5");
}

impl Default for Clear {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "files")]
impl crate::file::Fielded for Clear {
    const NAME: &'static str = "Clear";
    fn write(&self, to: &mut crate::file::Fields) -> Result<(), crate::file::NotSaved> {
        let kept = self.kept.iter().map(|item| item.written());
        to.put_unless("keep", &kept.collect::<Result<Vec<_>, _>>()?, &Vec::new())?;
        to.put_unless("duration", &self.duration, &0.5)?;
        to.put_unless("rate", &self.rate, &Rate::default())
    }
    /// Without those that it keeps, whose type is not known here.
    fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
        Ok(Self::new()
            .duration(from.or("duration", 0.5)?)
            .rate(from.or("rate", Rate::default())?))
    }
}

impl Animation for Clear {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.kept.iter_mut().for_each(|item| item.prepare(scene));
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let kept: Vec<ItemId> = self.kept.iter().map(|item| item.root(rec)).collect();
        rec.clear(self.duration, &self.rate, &kept);
    }
}

crate::short::short! {
    Clear () -> Clear;
}
