//! [`Redraw`]: an item that is drawn again at every instant.

use std::fmt;
use std::sync::Arc;

use super::{Addable, Scene, State, UpdateCx, settle};
use crate::item::{IntoItem, Item};
use crate::math::rate::Rate;
use crate::timeline::track::{Patch, PatchFn, PatchKind};
use crate::timeline::{Evaluator, Handle, ItemId, Moment};

pub(super) type Draw<T> = Arc<dyn Fn(&mut UpdateCx) -> T + Send + Sync>;

/// An item that `f` draws again at every instant, from the others at that instant.
///
/// It is described once and added as any other item. An animation of its own, such as
/// [`Create`](struct@crate::anim::Create) or [`FadeOut`](struct@crate::anim::FadeOut), takes
/// it as it is when that begins, and it is not drawn again until the animation ends:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let x = sc.add(ValueTracker(1.0));
/// let line = Redraw(move |cx| Line(ORIGIN, RIGHT * cx.value(x))).on(&mut sc);
/// sc.play(Create(line));
/// sc.play(x.anim().value(3.0));
/// assert!((sc.get(line).width() - 3.0).abs() < 1e-4);
/// sc.play(FadeOut(line));
/// ```
///
/// So what an animation of its own changes, such as a color, is only seen while it lasts.
/// For something to change for good, `f` has to read it, from a [`ValueTracker`] for example.
/// If what it reads changes at the same time as an animation of its own, it goes to where it
/// has to be all at once when that ends.
///
/// `f` returns what [`Scene::add`] takes that is ready: an item or a builder. It must depend
/// only on what it reads from [`UpdateCx`], because the timeline runs it at any instant and
/// in any order.
///
/// To draw again an item that is already in the scene there is [`Scene::always_redraw`],
/// which does not stop for its animations. [`Scene::clear_updaters`] ends both.
///
/// [`ValueTracker`]: struct@crate::item::ValueTracker
#[must_use = "it does nothing until it is added to a scene"]
pub struct Redraw<T: Item> {
    pub(super) draw: Draw<T>,
}

impl<T: Item> Redraw<T> {
    /// What `f` draws at each instant.
    pub fn new<I: IntoItem<Item = T>>(
        f: impl Fn(&mut UpdateCx) -> I + Send + Sync + 'static,
    ) -> Self {
        Self {
            draw: Arc::new(move |cx| f(cx).into_item()),
        }
    }
}

/// [`Redraw::new`] without `::new`: what `f` draws at each instant.
#[allow(non_snake_case)]
pub fn Redraw<I: IntoItem>(
    f: impl Fn(&mut UpdateCx) -> I + Send + Sync + 'static,
) -> Redraw<I::Item> {
    Redraw::new(f)
}

impl<T: Item> Clone for Redraw<T> {
    fn clone(&self) -> Self {
        Self {
            draw: Arc::clone(&self.draw),
        }
    }
}

impl<T: Item> fmt::Debug for Redraw<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Redraw(..)")
    }
}

impl<T: Item> Addable for Redraw<T> {
    type Item = T;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<T> {
        let item = scene.look_now(|cx| (self.draw)(cx));
        let h = scene.quietly(|scene| scene.add_item(item, visible));
        let from = scene.time();
        let patch = scene.timeline.typed_track_mut(h).push_patch(Patch {
            from,
            until: None,
            rate: Rate::default(),
            kind: PatchKind::Updater(h.id),
            apply: redrawing(&self.draw, &[]),
        });
        scene.redraws.push(Box::new(Redrawn {
            h,
            draw: self.draw,
            patch,
            pauses: Vec::new(),
        }));
        scene.refresh_baked();
        scene.said_drawn_by_code(h, visible, "Redraw");
        h
    }
}

/// Draws the item again, but during `pauses`.
fn redrawing<T: Item>(draw: &Draw<T>, pauses: &[(f32, f32)]) -> PatchFn<T> {
    let (draw, pauses) = (Arc::clone(draw), pauses.to_vec());
    Box::new(move |item: &mut T, cx: &mut UpdateCx<'_>| {
        if !is_paused(&pauses, cx.moment()) {
            *item = draw(cx);
        }
    })
}

fn is_paused(pauses: &[(f32, f32)], at: Moment) -> bool {
    pauses.iter().any(|(from, to)| at.is_in(*from, *to))
}

/// A [`Redraw`] that is in the scene.
struct Redrawn<T: Item> {
    h: Handle<T>,
    draw: Draw<T>,
    /// Its patch in the track of the item.
    patch: usize,
    /// When there is an animation of the item, `[from, to)`.
    pauses: Vec<(f32, f32)>,
}

/// A [`Redrawn`] without its type.
pub(super) trait AnyRedrawn: Send {
    /// The item that is drawn.
    fn root(&self) -> ItemId;
    /// How it is at the time of `cx`, unless an animation has it then.
    fn draw(&self, cx: &mut UpdateCx) -> Option<State>;
    /// Leaves the item to an animation over `[from, to)`.
    fn pause(&mut self, from: f32, to: f32) -> Repatch;
}

/// Changes the patch of a [`Redrawn`] in the scene.
type Repatch = Box<dyn FnOnce(&mut Scene)>;

impl<T: Item> AnyRedrawn for Redrawn<T> {
    fn root(&self) -> ItemId {
        self.h.id
    }

    fn draw(&self, cx: &mut UpdateCx) -> Option<State> {
        let is_free = !is_paused(&self.pauses, cx.moment());
        is_free.then(|| {
            let mut item = (self.draw)(cx);
            item.place_in(cx.frame());
            Box::new(item) as State
        })
    }

    fn pause(&mut self, from: f32, to: f32) -> Repatch {
        self.pauses.push((from, to));
        let (h, patch) = (self.h, self.patch);
        let apply = redrawing(&self.draw, &self.pauses);
        Box::new(move |scene| scene.timeline.typed_track_mut(h).set_patch(patch, apply))
    }
}

impl Scene {
    /// Takes the state of what is drawn again to how it is at `t`, for the animations that
    /// start then: all of them, or only `one`. What an animation has at `t` is left to it.
    ///
    /// Nothing is recorded, because until an animation begins it is drawn anyway.
    pub(super) fn redraw_at(&mut self, t: f32, one: Option<ItemId>) {
        // one after another: they may read those before
        for i in 0..self.redraws.len() {
            let redrawn = &self.redraws[i];
            let root = redrawn.root();
            if one.is_some_and(|id| id != root) {
                continue;
            }
            let mut ev = Evaluator::frame(&self.timeline, t);
            let state = redrawn.draw(&mut UpdateCx::new(t, 0.0, 0.0, &mut ev));
            // in a cycle nobody is anywhere; the timeline reports it
            if let Some(mut state) = state.filter(|_| ev.error.is_none()) {
                settle(state.as_mut());
                self.set_root(root, state, None);
            }
        }
    }

    /// Leaves `root` to an animation over `[from, to)`, if it is drawn again.
    pub(super) fn pause_redraw(&mut self, root: ItemId, from: f32, to: f32) {
        let mut redraws = self.redraws.iter_mut();
        if let Some(redrawn) = redraws.find(|r| r.root() == root) {
            let repatch = redrawn.pause(from, to);
            repatch(self);
        }
    }
}
