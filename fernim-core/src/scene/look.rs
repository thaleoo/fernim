//! Items whose shape depends on what is seen at one instant, such as the ornaments of the
//! highlights.
//!
//! That is only known when the recording ends: what is written later in the same `play` may
//! change it, and simulations have not run. Then it is read once, and each frame only draws.

use super::{Recorder, Scene, UpdateCx};
use crate::anim::Eval;
use crate::item::VItem;
use crate::math::rate::Rate;
use crate::timeline::track::{Patch, PatchFn, PatchKind};
use crate::timeline::{Evaluator, Handle, Timeline};
use std::sync::Arc;

/// Looks at the scene and says what is drawn at each eased progress, if something is.
type LookFn = dyn Fn(&mut UpdateCx) -> Option<Box<dyn Eval<VItem>>> + Send + Sync;

/// Something to read at one instant, for an item that is empty until then.
pub(super) struct LookEntry {
    item: Handle<VItem>,
    /// The patch in the track of `item` that draws.
    patch: usize,
    at: f32,
    look: Arc<LookFn>,
    found: Option<PatchFn<VItem>>,
}

impl LookEntry {
    /// The instant at which it has to be read.
    pub(super) fn at(&self) -> f32 {
        self.at
    }

    /// Reads it, if `ev` is at its instant.
    pub(super) fn sample(&mut self, ev: &mut Evaluator) {
        if ev.time() != self.at || self.found.is_some() {
            return;
        }
        let eval = (self.look)(&mut UpdateCx::new(self.at, 0.0, 0.0, ev));
        // If something went wrong, maybe in another item, each frame looks again: that
        // leaves the error in it.
        let again = ev.error.is_some().then(|| self.look.clone());
        self.found = Some(Box::new(move |v: &mut VItem, cx: &mut UpdateCx<'_>| {
            if let Some(look) = &again {
                look(cx);
            }
            if let Some(eval) = &eval {
                *v = eval.eval(cx.alpha());
            }
        }));
    }

    /// Leaves what it draws in the timeline.
    pub(super) fn finish(self, timeline: &mut Timeline) {
        if let Some(found) = self.found {
            timeline
                .typed_track_mut(self.item)
                .set_patch(self.patch, found);
        }
    }
}

impl Recorder<'_> {
    /// Shows something during this animation, and nothing afterwards. `look` decides what
    /// it is from the scene as it is seen when the animation starts: with all that is
    /// recorded, also later, and with the simulations.
    pub(crate) fn adorn(
        &mut self,
        duration: f32,
        rate: Rate,
        look: impl Fn(&mut UpdateCx) -> Option<Box<dyn Eval<VItem>>> + Send + Sync + 'static,
    ) {
        let item = self.add_hidden(VItem::empty());
        self.show(item, 0.0);
        self.hide(item, duration);
        let (at, until) = (self.instant(0.0), self.instant(duration));
        let rate = self.paced_rate(0.0, duration, rate);
        let scene: &mut Scene = self.scene;
        let patch = scene.timeline.typed_track_mut(item).push_patch(Patch {
            from: at,
            until: Some(until),
            rate,
            kind: PatchKind::Anim,
            apply: Box::new(|_, _| {}),
        });
        scene.looks.push(LookEntry {
            item,
            patch,
            at,
            look: Arc::new(look),
            found: None,
        });
    }
}
