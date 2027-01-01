//! [`Fading`]: how much there is of an item that comes in or goes away.

use super::{Kind, VItem, for_family_mut};

/// How much there is, from `0` to `1`, of an item that an animation brings in or takes out:
/// what [`VItem::fade`] leaves in [`VItem::fading`](VItem#structfield.fading).
///
/// Its opacity is already multiplied by it. This tells an opaque solid that fades, of which
/// only what is seen of it at the end is drawn, from one that is made to be seen through.
///
/// The solids with the same `Fading` in a frame hide each other, and the rest of what has it, as
/// they do when they are opaque. So what comes in is not mixed with what goes away at the same
/// time, even when there is a half of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fading {
    /// This much of it has come in.
    In(f32),
    /// This much of it is left.
    Out(f32),
}

impl Fading {
    /// How much there is of it.
    pub fn amount(self) -> f32 {
        match self {
            Self::In(k) | Self::Out(k) => k,
        }
    }

    /// The same way, with `k` times as much.
    fn times(self, k: f32) -> Self {
        match self {
            Self::In(own) => Self::In(own * k),
            Self::Out(own) => Self::Out(own * k),
        }
    }

    /// `None` if all of it is there, or nothing.
    fn partial(self) -> Option<Self> {
        let k = self.amount();
        (k > 0.0 && k < 1.0).then_some(self)
    }

    /// The one at `t` on the way from having `from` of something to having `to` of it.
    pub(crate) fn between(from: f32, to: f32, t: f32) -> Option<Self> {
        // the same operations as for the opacity, so that both are the same
        let k = from + (to - from) * t;
        let way = if to > from { Self::In(k) } else { Self::Out(k) };
        way.partial().filter(|_| from != to)
    }
}

impl VItem {
    /// How much there is of the item without its children: `1`, unless it is
    /// [fading](Fading) or it has nothing that is seen.
    pub(crate) fn presence(&self) -> f32 {
        let is_seen = self.has_fill() || self.has_stroke();
        let whole = if is_seen { 1.0 } else { 0.0 };
        self.fading.map_or(whole, Fading::amount)
    }

    /// For a step that takes the opacity of this fill from that of `start` to `opacity`, and is
    /// at `t`. Only one of a mesh is all that there is of the item.
    pub(crate) fn fade_fill_from(&mut self, start: &VItem, opacity: f32, t: f32) {
        if matches!(self.kind, Kind::Mesh(_)) {
            let to = if opacity > 0.0 { 1.0 } else { 0.0 };
            self.fading = Fading::between(start.presence(), to, t);
        }
    }

    /// Leaves only a part of the whole family, as [`FadeIn`](struct@crate::anim::FadeIn) and
    /// [`FadeOut`](struct@crate::anim::FadeOut) do. It is for an animation of your own that
    /// brings an item in or takes it out.
    ///
    /// The opacity changes as with [`scale_opacity`](Self::scale_opacity), which is for making it
    /// translucent. The difference is in the solids: the far side of an opaque ball is not seen
    /// through the near one while it fades.
    ///
    /// ```
    /// use fernim_core::item::Fading;
    /// use fernim_core::prelude::*;
    ///
    /// let mut ball = Sphere(1.0).fill(RED, 1.0).build();
    /// ball.fade(Fading::Out(0.25));
    /// assert_eq!(ball.fill.opacity, 0.25);
    /// assert_eq!(ball.fading, Some(Fading::Out(0.25)));
    /// ```
    pub fn fade(&mut self, by: Fading) -> &mut Self {
        for_family_mut(self, &mut |v| v.fade_own(by));
        self
    }

    /// Like [`fade`](Self::fade), for this item without its children.
    pub(crate) fn fade_own(&mut self, by: Fading) {
        let k = by.amount().clamp(0.0, 1.0);
        self.scale_own_opacity(k);
        let both = self.fading.map_or(by, |own| own.times(k));
        self.fading = both.partial();
    }
}
