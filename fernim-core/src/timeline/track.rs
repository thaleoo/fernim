//! Tracks: per-item time-ordered segments plus patches.

use std::any::Any;
use std::borrow::Cow;

use crate::anim::Eval;
use crate::item::interpolate::degenerate_copy;
use crate::item::{Fading, Item, Placed, RenderList, VItem, Visual};
use crate::math::rate::Rate;
use crate::scene::update::{ItemSource, UpdateCx};
use crate::timeline::{ItemId, Moment};
use glam::Vec3;

/// One stretch of the track, in effect from `from` until the next segment's `from`.
pub(crate) enum Segment<T> {
    /// A fixed state from `from` on.
    Hold { from: f32, state: T },
    /// `eval(rate(local))` over `[from, to)`; at `t == to` the next segment takes over.
    Anim {
        from: f32,
        to: f32,
        rate: Rate,
        eval: Box<dyn Eval<T>>,
    },
    /// The item is not drawn from `from` on. Its state is still the one of the last
    /// segment that has a state (for `UpdateCx::get`).
    Hidden { from: f32 },
    /// Simulation: sample `k` holds at `from + min(k·step, end)` (the last one, at
    /// `from + end`, may fall off the grid). Between neighbouring samples it
    /// interpolates with `lerp`; past the last sample it keeps the last one.
    Sampled {
        from: f32,
        step: f64,
        end: f64,
        samples: Vec<T>,
        lerp: fn(&T, &T, f32) -> T,
    },
}

impl<T> Segment<T> {
    pub(crate) fn from(&self) -> f32 {
        match self {
            Segment::Hold { from, .. }
            | Segment::Anim { from, .. }
            | Segment::Hidden { from }
            | Segment::Sampled { from, .. } => *from,
        }
    }
}

impl<T: 'static> Segment<T> {
    /// A `Hold` of `state`, which is a `T`.
    fn hold(from: f32, state: Box<dyn Any + Send + Sync>) -> Self {
        let state = *(state as Box<dyn Any>)
            .downcast::<T>()
            .expect("fernim: state does not match its track type");
        Segment::Hold { from, state }
    }
}

/// Where a patch comes from; decides which patches apply when baking during recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatchKind {
    /// A time updater added with `Scene::always` on the handle `owner`.
    Updater(ItemId),
    /// A part animation (replaces the subtree over `[from, until)`).
    Anim,
    /// The value of an item that goes on by itself (`Run`).
    Run,
    /// Follows a coordinate system (`Scene::attach`, `Scene::pin`).
    Link,
    /// A hidden part (opacity 0 on the subtree).
    Mask,
}

/// Which patches to apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatchFilter {
    /// All of them (rendering).
    All,
    /// Links, updaters and what goes on by itself (the baked state during recording).
    Live,
    /// Links only (to record where they have taken the item).
    Links,
    /// Only the updaters of one handle (`clear_updaters`).
    Owner(ItemId),
}

impl PatchFilter {
    fn accepts(self, kind: PatchKind) -> bool {
        match self {
            PatchFilter::All => true,
            PatchFilter::Live => {
                matches!(
                    kind,
                    PatchKind::Run | PatchKind::Link | PatchKind::Updater(_)
                )
            }
            PatchFilter::Links => kind == PatchKind::Link,
            PatchFilter::Owner(o) => kind == PatchKind::Updater(o),
        }
    }
}

/// A patch function: edits the base state in place.
pub(crate) type PatchFn<T> = Box<dyn Fn(&mut T, &mut UpdateCx<'_>) + Send + Sync>;

/// A change applied on top of the base state over `[from, until)` (or `[from, ∞)`).
pub(crate) struct Patch<T> {
    pub(crate) from: f32,
    pub(crate) until: Option<f32>,
    pub(crate) rate: Rate,
    pub(crate) kind: PatchKind,
    pub(crate) apply: PatchFn<T>,
}

impl<T> Patch<T> {
    fn is_active(&self, at: Moment) -> bool {
        at.is_in(self.from, self.until.unwrap_or(f32::INFINITY))
    }

    /// `(t_local, alpha)` at `t`; alpha only makes sense with `until`.
    fn local(&self, t: f32) -> (f32, f32) {
        let t_local = t - self.from;
        let alpha = match self.until {
            Some(u) if u > self.from => {
                self.rate.apply((t_local / (u - self.from)).clamp(0.0, 1.0))
            }
            _ => 0.0,
        };
        (t_local, alpha)
    }
}

/// Over `[from, to)`, what the item draws loses its opacity. Unlike a patch, it does not
/// change the state, and it works for what is not `Visual`.
pub(crate) struct Fade {
    pub(crate) from: f32,
    pub(crate) to: f32,
    pub(crate) rate: Rate,
}

impl Fade {
    /// The opacity that is left at `t`, from `1` to `0`. `None` out of the interval.
    fn left_at(&self, at: Moment) -> Option<f32> {
        let gone = |t: f32| (t - self.from) / (self.to - self.from);
        let is_active = at.is_in(self.from, self.to);
        is_active.then(|| 1.0 - self.rate.apply(gone(at.t)))
    }
}

/// An item's track: segments sorted by `from`, plus patches in recording order.
pub(crate) struct Track<T: Item> {
    segments: Vec<Segment<T>>,
    patches: Vec<Patch<T>>,
    // they do not overlap
    fades: Vec<Fade>,
    name: String,
}

impl<T: Item> Track<T> {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Self {
            segments: Vec::new(),
            patches: Vec::new(),
            fades: Vec::new(),
            name: name.into(),
        }
    }

    /// Appends a segment. `from` values must not decrease; with equal `from` the last one wins.
    pub(crate) fn push_segment(&mut self, seg: Segment<T>) {
        debug_assert!(
            self.segments.last().is_none_or(|l| l.from() <= seg.from()),
            "fernim: segments must be pushed in time order"
        );
        self.segments.push(seg);
    }

    /// Inserts a segment at position `index` (see `AnyTrack::segment_count`).
    pub(crate) fn insert_segment(&mut self, index: usize, seg: Segment<T>) {
        debug_assert!(
            index <= self.segments.len()
                && (index == 0 || self.segments[index - 1].from() <= seg.from())
                && self
                    .segments
                    .get(index)
                    .is_none_or(|n| seg.from() <= n.from()),
            "fernim: segments must stay in time order"
        );
        self.segments.insert(index, seg);
    }

    /// The `from` of the last segment, if there is one.
    pub(crate) fn last_from(&self) -> Option<f32> {
        self.segments.last().map(Segment::from)
    }

    /// Appends a patch and returns its index; patches apply in recording order.
    pub(crate) fn push_patch(&mut self, patch: Patch<T>) -> usize {
        self.patches.push(patch);
        self.patches.len() - 1
    }

    /// Replaces what patch `index` does.
    pub(crate) fn set_patch(&mut self, index: usize, apply: PatchFn<T>) {
        self.patches[index].apply = apply;
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Whether it is visible: some segment has started and the last such one is not `Hidden`.
    pub(crate) fn visible_at(&self, at: impl Into<Moment>) -> bool {
        let at = at.into();
        let n = self.segments.partition_point(|s| at.has_reached(s.from()));
        n > 0 && !matches!(self.segments[n - 1], Segment::Hidden { .. })
    }

    fn seg_state(seg: &Segment<T>, t: f32) -> Option<T> {
        match seg {
            Segment::Hold { state, .. } => Some(state.clone()),
            Segment::Hidden { .. } => None,
            Segment::Anim {
                from,
                to,
                rate,
                eval,
            } => {
                // t >= to with no next segment covering it: stays at the final state.
                let local = if to > from {
                    ((t - from) / (to - from)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                Some(eval.eval(rate.apply(local)))
            }
            Segment::Sampled {
                from,
                step,
                end,
                samples,
                lerp,
            } => {
                let d = f64::from(t) - f64::from(*from);
                let n = samples.len();
                if n < 2 || d >= *end {
                    return samples.last().cloned();
                }
                let k = ((d / step).max(0.0).floor() as usize).min(n - 2);
                let t0 = k as f64 * step;
                let t1 = ((k + 1) as f64 * step).min(*end);
                let x = if t1 > t0 { (d - t0) / (t1 - t0) } else { 1.0 };
                Some(lerp(&samples[k], &samples[k + 1], x.clamp(0.0, 1.0) as f32))
            }
        }
    }

    /// Base state, ignoring visibility: the one of the last segment with a state that has
    /// started; before the first segment, the first recorded state.
    pub(crate) fn latent(&self, at: impl Into<Moment>) -> Option<T> {
        let at = at.into();
        let t = at.t;
        let n = self.segments.partition_point(|s| at.has_reached(s.from()));
        self.segments[..n]
            .iter()
            .rev()
            .find_map(|s| Self::seg_state(s, t))
            .or_else(|| self.segments.iter().find_map(|s| Self::seg_state(s, t)))
    }

    /// Number of samples in each `Sampled` segment, in order.
    #[cfg(test)]
    pub(crate) fn sampled_lens(&self) -> Vec<usize> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                Segment::Sampled { samples, .. } => Some(samples.len()),
                _ => None,
            })
            .collect()
    }

    /// Base state at `t` (without patches). `None` if hidden or not there yet.
    #[cfg(test)]
    pub(crate) fn eval_base(&self, t: f32) -> Option<T> {
        if self.visible_at(t) {
            self.latent(t)
        } else {
            None
        }
    }

    /// Applies to `state` the patches active then that `filter` accepts: part
    /// animations first, then what goes on by itself, then the link, then updaters,
    /// then masks; within each phase, in recording order.
    pub(crate) fn apply_patches(
        &self,
        state: &mut T,
        at: impl Into<Moment>,
        src: &mut dyn ItemSource,
        filter: PatchFilter,
    ) {
        let at = at.into();
        // In phases: part animations and what goes on by itself (part of the base state),
        // then the link, which carries that state, then updaters (always after the base),
        // then masks; recording order within each phase
        let phases: [fn(PatchKind) -> bool; 5] = [
            |k| k == PatchKind::Anim,
            |k| k == PatchKind::Run,
            |k| k == PatchKind::Link,
            |k| matches!(k, PatchKind::Updater(_)),
            |k| k == PatchKind::Mask,
        ];
        for phase in phases {
            for p in self
                .patches
                .iter()
                .filter(|p| phase(p.kind) && p.is_active(at) && filter.accepts(p.kind))
            {
                let (t_local, alpha) = p.local(at.t);
                let mut cx = UpdateCx::new(at, t_local, alpha, &mut *src);
                (p.apply)(state, &mut cx);
                state.place_in(cx.frame());
            }
        }
    }

    /// Visible state at `t`: the base plus every active patch. `None` if hidden.
    #[cfg(test)]
    pub(crate) fn eval(&self, t: f32, src: &mut dyn ItemSource) -> Option<T> {
        let mut state = self.eval_base(t)?;
        self.apply_patches(&mut state, t, src, PatchFilter::All);
        Some(state)
    }
}

/// A track with its type erased, stored in the `Timeline`.
pub(crate) trait AnyTrack: Send + Sync {
    /// For downcasting to `Track<T>`.
    #[cfg(test)]
    fn as_any(&self) -> &dyn Any;
    /// For downcasting to `&mut Track<T>` while recording.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// Name for error messages.
    fn name(&self) -> &str;
    /// Renames the track (`Scene::name`).
    fn set_name(&mut self, name: String);
    /// See `Track::visible_at`.
    fn visible_at(&self, at: Moment) -> bool;
    /// See `Track::latent`.
    fn latent_any(&self, at: Moment) -> Option<Box<dyn Any + Send + Sync>>;
    /// Clones a state of this type.
    fn clone_state(&self, s: &dyn Any) -> Box<dyn Any + Send + Sync>;
    /// See `Track::apply_patches`.
    fn patch_any(&self, s: &mut dyn Any, at: Moment, src: &mut dyn ItemSource, filter: PatchFilter);
    /// Adds the drawable parts of a state of this type to `out`.
    fn render_any(&self, s: &dyn Any, out: &mut RenderList);
    /// Like `render_any`, with the fade that there is at `t`.
    fn render_at(&self, s: &dyn Any, at: Moment, out: &mut RenderList);
    /// Records a fade.
    fn push_fade(&mut self, fade: Fade);
    /// The `from` of the last segment.
    fn last_from(&self) -> Option<f32>;
    /// Appends `Hold { from, state }`.
    fn push_hold_any(&mut self, from: f32, state: Box<dyn Any + Send + Sync>);
    /// Inserts `Hold { from, state }` before what is recorded after `from`.
    fn insert_hold_any(&mut self, from: f32, state: Box<dyn Any + Send + Sync>);
    /// The states of the `Hold`s after `t`.
    fn holds_after(&mut self, t: f32) -> Vec<&mut dyn Any>;
    /// Appends `Hidden { from }`.
    fn push_hidden(&mut self, from: f32);
    /// Whether some link or updater is active at `t`, or it goes on by itself: the item has
    /// a baked state.
    fn has_live_patches_at(&self, t: f32) -> bool;
    /// Closes the open updaters of `owner` at `t`; returns whether it closed any.
    fn close_updaters(&mut self, owner: ItemId, t: f32) -> bool;
    /// Closes patch `index` at `t`.
    fn close_patch(&mut self, index: usize, t: f32);
    /// Number of recorded segments (where a simulation gets inserted).
    fn segment_count(&self) -> usize;
    /// The `from` of the segment that gives the state at `t`: the last one with
    /// `from <= t` that is not `Hidden`.
    fn state_from_at(&self, t: f32) -> Option<f32>;
    /// Calls `f` with the instants where a segment or a patch starts or ends.
    fn for_changes(&self, f: &mut dyn FnMut(f32));
}

fn downcast<T: 'static>(s: &dyn Any) -> &T {
    s.downcast_ref::<T>()
        .expect("fernim: state does not match its track type")
}

impl<T: Item> AnyTrack for Track<T> {
    #[cfg(test)]
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn name(&self) -> &str {
        Track::name(self)
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }

    fn visible_at(&self, at: Moment) -> bool {
        Track::visible_at(self, at)
    }

    fn latent_any(&self, at: Moment) -> Option<Box<dyn Any + Send + Sync>> {
        self.latent(at)
            .map(|s| Box::new(s) as Box<dyn Any + Send + Sync>)
    }

    fn clone_state(&self, s: &dyn Any) -> Box<dyn Any + Send + Sync> {
        Box::new(downcast::<T>(s).clone())
    }

    fn patch_any(
        &self,
        s: &mut dyn Any,
        at: Moment,
        src: &mut dyn ItemSource,
        filter: PatchFilter,
    ) {
        let state = s
            .downcast_mut::<T>()
            .expect("fernim: state does not match its track type");
        self.apply_patches(state, at, src, filter);
    }

    fn render_any(&self, s: &dyn Any, out: &mut RenderList) {
        downcast::<T>(s).render(out);
    }

    fn render_at(&self, s: &dyn Any, at: Moment, out: &mut RenderList) {
        let before = out.items().len();
        self.render_any(s, out);
        if let Some(left) = self.fades.iter().find_map(|f| f.left_at(at)) {
            out.fade_from(before, Fading::Out(left));
        }
    }

    fn push_fade(&mut self, fade: Fade) {
        self.fades.push(fade);
    }

    fn last_from(&self) -> Option<f32> {
        Track::last_from(self)
    }

    fn push_hold_any(&mut self, from: f32, state: Box<dyn Any + Send + Sync>) {
        self.push_segment(Segment::hold(from, state));
    }

    fn insert_hold_any(&mut self, from: f32, state: Box<dyn Any + Send + Sync>) {
        let index = self.segments.partition_point(|s| s.from() <= from);
        self.insert_segment(index, Segment::hold(from, state));
    }

    fn holds_after(&mut self, t: f32) -> Vec<&mut dyn Any> {
        let later = self.segments.iter_mut().filter(|s| s.from() > t);
        later
            .filter_map(|s| match s {
                Segment::Hold { state, .. } => Some(state as &mut dyn Any),
                _ => None,
            })
            .collect()
    }

    fn push_hidden(&mut self, from: f32) {
        self.push_segment(Segment::Hidden { from });
    }

    fn has_live_patches_at(&self, t: f32) -> bool {
        self.patches
            .iter()
            .any(|p| PatchFilter::Live.accepts(p.kind) && p.is_active(t.into()))
    }

    fn close_updaters(&mut self, owner: ItemId, t: f32) -> bool {
        let mut any = false;
        for p in &mut self.patches {
            if p.kind == PatchKind::Updater(owner) && p.until.is_none_or(|u| u > t) {
                p.until = Some(t.max(p.from));
                any = true;
            }
        }
        any
    }

    fn close_patch(&mut self, index: usize, t: f32) {
        if let Some(p) = self.patches.get_mut(index) {
            p.until = Some(t.max(p.from));
        }
    }

    fn segment_count(&self) -> usize {
        self.segments.len()
    }

    fn state_from_at(&self, t: f32) -> Option<f32> {
        let n = self.segments.partition_point(|s| s.from() <= t);
        let mut before = self.segments[..n].iter().rev();
        let has_state = |s: &&Segment<T>| !matches!(s, Segment::Hidden { .. });
        before.find(has_state).map(Segment::from)
    }

    fn for_changes(&self, f: &mut dyn FnMut(f32)) {
        // a segment ends where the next one starts
        self.segments.iter().for_each(|s| f(s.from()));
        for p in &self.patches {
            f(p.from);
            p.until.into_iter().for_each(&mut *f);
        }
    }
}

// ---- parts: subtrees of the root of a `Visual` item ----

/// The descendant of `v` at `path` (child indices); `[]` is `v` itself.
///
/// Children that stand for the points of their parent, during a `Transform`
/// between kinds, do not count, so a path leads to the same part all the time.
pub(crate) fn subtree<'a>(v: &'a VItem, path: &[usize]) -> Option<&'a VItem> {
    path.iter().try_fold(v, |v, &i| v.own_children().get(i))
}

/// Mutable version of [`subtree`].
pub(crate) fn subtree_mut<'a>(v: &'a mut VItem, path: &[usize]) -> Option<&'a mut VItem> {
    path.iter()
        .try_fold(v, |v, &i| v.own_children_mut().get_mut(i))
}

/// Which subtrees of the root a part covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sel {
    /// One subtree (`Handle::part`); the part is that subtree. `[]` is the whole root.
    One(Vec<usize>),
    /// Disjoint subtrees (`Handle::parts`); the part is a group with no points holding a
    /// copy of each one, in this order, and child `i` is written back at path `i`.
    Many(Vec<Vec<usize>>),
}

/// The selection of a top-level item: the whole root.
pub(crate) static WHOLE: Sel = Sel::One(Vec::new());

impl Sel {
    /// The paths covered (for conflicts between animations).
    pub(crate) fn paths(&self) -> &[Vec<usize>] {
        match self {
            Sel::One(p) => std::slice::from_ref(p),
            Sel::Many(ps) => ps,
        }
    }

    /// Whether the subtree at `path` is one of those covered, or inside of one.
    pub(crate) fn covers(&self, path: &[usize]) -> bool {
        self.paths().iter().any(|p| path.starts_with(p))
    }

    /// Whether all that it covers is covered by `other`, of the same root.
    pub(crate) fn is_inside(&self, other: &Sel) -> bool {
        self.paths().iter().all(|p| other.covers(p))
    }

    /// The part as seen in `root`; `None` if some path no longer exists.
    pub(crate) fn view<'a>(&self, root: &'a VItem) -> Option<Cow<'a, VItem>> {
        match self {
            Sel::One(p) => subtree(root, p).map(Cow::Borrowed),
            Sel::Many(ps) => ps
                .iter()
                .map(|p| subtree(root, p).cloned())
                .collect::<Option<Vec<_>>>()
                .map(|cs| Cow::Owned(VItem::group(cs))),
        }
    }

    /// The subtrees covered that exist in `root`, each with the placement of what it
    /// is in.
    pub(crate) fn placed<'a>(&self, root: &'a VItem) -> Vec<(&'a VItem, Placed)> {
        let walk = |path: &Vec<usize>| {
            path.iter()
                .try_fold((root, Placed::World), |(v, above), &i| {
                    Some((v.own_children().get(i)?, Placed::of(v, above)))
                })
        };
        self.paths().iter().filter_map(walk).collect()
    }

    /// Writes `sub` into `root`. `One` replaces the subtree. `Many` puts child `i`
    /// of `sub` at path `i`. A `sub` with points but no children (e.g. a circle)
    /// counts as one child: itself. A `sub` with both points and children loses
    /// its own points. If the child count is different:
    /// - fewer children than paths: each leftover piece becomes a degenerate copy
    ///   of itself (zero opacity, all points on the center of the nearest new
    ///   child, or on its own center if `sub` is empty);
    /// - more children than paths: the extra ones are appended to the children
    ///   of the last piece.
    ///
    /// Apart from those dropped root points, the result draws like `sub`.
    ///
    /// Returns `false`, changing nothing, if a path no longer exists.
    pub(crate) fn write(&self, root: &mut VItem, sub: VItem) -> bool {
        match self {
            Sel::One(p) => match subtree_mut(root, p) {
                Some(v) => {
                    *v = sub;
                    true
                }
                None => false,
            },
            Sel::Many(ps) => {
                if ps.iter().any(|p| subtree(root, p).is_none()) {
                    return false;
                }
                let mut kids = if sub.children.is_empty() && !sub.points.is_empty() {
                    vec![sub]
                } else {
                    // those that stand for its points are lost with them
                    let first = sub.stand_ins();
                    sub.children.into_iter().skip(first).collect()
                };
                let extra = kids.split_off(kids.len().min(ps.len()));
                let centers: Vec<Vec3> = kids.iter().map(VItem::center).collect();
                let mut kids = kids.into_iter();
                for p in ps {
                    let Some(v) = subtree_mut(root, p) else {
                        continue;
                    };
                    *v = match kids.next() {
                        Some(c) => c,
                        None => {
                            let own = v.center();
                            let to = centers
                                .iter()
                                .copied()
                                .min_by(|a, b| {
                                    a.distance_squared(own).total_cmp(&b.distance_squared(own))
                                })
                                .unwrap_or(own);
                            degenerate_copy(v, to)
                        }
                    };
                }
                if let Some(last) = ps.last().and_then(|p| subtree_mut(root, p)) {
                    last.children.extend(extra);
                }
                true
            }
        }
    }

    /// Applies `f` to the part inside `root`. With `Many`, `f` runs on a group built from
    /// copies, which is then written back. Does nothing if some path no longer exists.
    pub(crate) fn apply(&self, root: &mut VItem, f: impl FnOnce(&mut VItem)) {
        match self {
            Sel::One(p) => {
                if let Some(v) = subtree_mut(root, p) {
                    f(v);
                }
            }
            Sel::Many(_) => {
                if let Some(mut g) = self.view(root).map(Cow::into_owned) {
                    f(&mut g);
                    self.write(root, g);
                }
            }
        }
    }

    /// The absolute path of `rel`, which is relative to this part. With `Many` the first
    /// index picks the piece; `None` if it is out of range or `rel` is empty (the whole
    /// group is not a single subtree).
    pub(crate) fn join(&self, rel: &[usize]) -> Option<Vec<usize>> {
        match self {
            Sel::One(p) => Some(p.iter().chain(rel).copied().collect()),
            Sel::Many(ps) => {
                let (first, rest) = rel.split_first()?;
                let p = ps.get(*first)?;
                Some(p.iter().chain(rest).copied().collect())
            }
        }
    }
}

/// `[1, 0]` with one path, `[[0], [2]]` with several.
impl std::fmt::Display for Sel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Sel::One(p) => write!(f, "{p:?}"),
            Sel::Many(ps) => write!(f, "{ps:?}"),
        }
    }
}

type RootFn = for<'a> fn(&'a dyn Any) -> Option<&'a VItem>;
type RootMutFn = for<'a> fn(&'a mut dyn Any) -> Option<&'a mut VItem>;
type WriteFn = fn(&mut dyn Any, &Sel, VItem) -> bool;
type PushFn = fn(&mut dyn AnyTrack, PartPatch) -> usize;

/// Part operations, monomorphized for the root's type (which is `Visual`).
#[derive(Clone, Copy)]
pub(crate) struct PartOps {
    /// The root `VItem` of a root state.
    pub(crate) root: RootFn,
    /// The root `VItem`, mutable.
    pub(crate) root_mut: RootMutFn,
    /// [`Sel::write`] in a root state. `false` too if it is of another type.
    pub(crate) write: WriteFn,
    /// Records a part patch on the root's track.
    pub(crate) push_patch: PushFn,
}

impl PartOps {
    pub(crate) fn of<R: Visual>() -> Self {
        Self {
            root: root_of::<R>,
            root_mut: root_mut_of::<R>,
            write: write_of::<R>,
            push_patch: push_part_patch::<R>,
        }
    }
}

fn root_of<R: Visual>(s: &dyn Any) -> Option<&VItem> {
    s.downcast_ref::<R>().map(Visual::root)
}

fn root_mut_of<R: Visual>(s: &mut dyn Any) -> Option<&mut VItem> {
    s.downcast_mut::<R>().map(Visual::root_mut)
}

fn write_of<R: Visual>(s: &mut dyn Any, sel: &Sel, sub: VItem) -> bool {
    s.downcast_mut::<R>().is_some_and(|root| {
        let written = sel.write(root.root_mut(), sub);
        root.part_changed();
        written
    })
}

/// A patch on the part `sel` of the root.
pub(crate) struct PartPatch {
    pub(crate) sel: Sel,
    pub(crate) from: f32,
    pub(crate) until: Option<f32>,
    pub(crate) rate: Rate,
    pub(crate) kind: PatchKind,
    pub(crate) apply: PatchFn<VItem>,
}

impl PartPatch {
    /// A hidden-part patch: opacity 0 on the whole part from `from` on.
    pub(crate) fn mask(sel: Sel, from: f32) -> Self {
        Self {
            sel,
            from,
            until: None,
            rate: Rate::default(),
            kind: PatchKind::Mask,
            apply: Box::new(|v: &mut VItem, _: &mut UpdateCx<'_>| {
                v.scale_opacity(0.0);
            }),
        }
    }
}

fn push_part_patch<R: Visual>(track: &mut dyn AnyTrack, p: PartPatch) -> usize {
    let tr = track
        .as_any_mut()
        .downcast_mut::<Track<R>>()
        .expect("fernim: part root does not match its track type");
    let PartPatch {
        sel,
        from,
        until,
        rate,
        kind,
        apply,
    } = p;
    tr.push_patch(Patch {
        from,
        until,
        rate,
        kind,
        apply: Box::new(move |root: &mut R, cx: &mut UpdateCx<'_>| {
            // a path that no longer exists (e.g. after a Transform) does nothing
            sel.apply(root.root_mut(), |sub| apply(sub, cx));
            root.part_changed();
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Interpolate, ValueTracker};
    use crate::math::rate::{Rate, linear, smooth};
    use crate::scene::update::NoItems;

    fn vt(x: f32) -> ValueTracker {
        ValueTracker::new(x)
    }

    fn anim(from: f32, to: f32, rate: Rate, a: f32, b: f32) -> Segment<ValueTracker> {
        Segment::Anim {
            from,
            to,
            rate,
            eval: Box::new(move |alpha: f32| vt(a + (b - a) * alpha)),
        }
    }

    #[test]
    fn hold_then_anim_then_hold() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: vt(0.0),
        });
        tr.push_segment(anim(
            1.0,
            3.0,
            Rate::from(linear as fn(f32) -> f32),
            0.0,
            10.0,
        ));
        tr.push_segment(Segment::Hold {
            from: 3.0,
            state: vt(10.0),
        });
        assert_eq!(tr.eval_base(0.5).unwrap().value(), 0.0);
        assert_eq!(tr.eval_base(2.0).unwrap().value(), 5.0);
        assert_eq!(tr.eval_base(3.0).unwrap().value(), 10.0);
    }

    #[test]
    fn anim_end_boundary_uses_next_segment() {
        // at t == to the next segment wins, even if its state differs from eval(1)
        let mut tr = Track::new("x");
        tr.push_segment(anim(
            0.0,
            1.0,
            Rate::from(linear as fn(f32) -> f32),
            0.0,
            10.0,
        ));
        tr.push_segment(Segment::Hold {
            from: 1.0,
            state: vt(42.0),
        });
        assert_eq!(tr.eval_base(1.0).unwrap().value(), 42.0);
    }

    #[test]
    fn anim_past_end_without_next_holds_final_state() {
        let mut tr = Track::new("x");
        tr.push_segment(anim(
            0.0,
            1.0,
            Rate::from(linear as fn(f32) -> f32),
            0.0,
            10.0,
        ));
        assert_eq!(tr.eval_base(5.0).unwrap().value(), 10.0);
    }

    #[test]
    fn zero_duration_anim_yields_end_state() {
        let mut tr = Track::new("x");
        tr.push_segment(anim(
            1.0,
            1.0,
            Rate::from(linear as fn(f32) -> f32),
            0.0,
            10.0,
        ));
        let v = tr.eval_base(1.0).unwrap().value();
        assert!(!v.is_nan());
        assert_eq!(v, 10.0);
        assert_eq!(tr.eval_base(2.0).unwrap().value(), 10.0);
    }

    #[test]
    fn hidden_returns_none() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: vt(1.0),
        });
        tr.push_segment(Segment::Hidden { from: 2.0 });
        assert!(tr.eval_base(1.5).is_some());
        assert!(tr.eval_base(2.5).is_none());
    }

    #[test]
    fn before_first_segment_is_none() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 1.0,
            state: vt(1.0),
        });
        assert!(tr.eval_base(0.5).is_none());
        assert!(Track::<ValueTracker>::new("empty").eval_base(0.0).is_none());
    }

    #[test]
    fn same_from_last_segment_wins() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 1.0,
            state: vt(1.0),
        });
        tr.push_segment(Segment::Hold {
            from: 1.0,
            state: vt(2.0),
        });
        assert_eq!(tr.eval_base(1.0).unwrap().value(), 2.0);
    }

    #[test]
    fn rate_applied_once() {
        let mut tr = Track::new("x");
        tr.push_segment(anim(0.0, 1.0, Rate::new(smooth), 0.0, 1.0));
        assert!((tr.eval_base(0.25).unwrap().value() - smooth(0.25)).abs() < 1e-6);
    }

    #[test]
    fn patch_active_interval() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: vt(3.0),
        });
        tr.push_patch(Patch {
            from: 1.0,
            until: Some(2.0),
            rate: Rate::default(),
            kind: PatchKind::Anim,
            apply: Box::new(|x: &mut ValueTracker, _cx: &mut UpdateCx<'_>| x.value += 1.0),
        });
        let base = 3.0;
        let eval = |t: f32| tr.eval(t, &mut NoItems).unwrap().value();
        assert_eq!(eval(0.5), base);
        assert_eq!(eval(1.0), base + 1.0);
        assert_eq!(eval(1.5), base + 1.0);
        assert_eq!(eval(2.0), base);
    }

    #[test]
    fn patches_apply_in_order_with_times() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: vt(1.0),
        });
        tr.push_patch(Patch {
            from: 1.0,
            until: None,
            rate: Rate::default(),
            kind: PatchKind::Anim,
            apply: Box::new(|x: &mut ValueTracker, cx: &mut UpdateCx<'_>| x.value *= cx.t_local()),
        });
        tr.push_patch(Patch {
            from: 0.0,
            until: Some(4.0),
            rate: Rate::from(linear as fn(f32) -> f32),
            kind: PatchKind::Anim,
            apply: Box::new(|x: &mut ValueTracker, cx: &mut UpdateCx<'_>| {
                x.value += cx.alpha() + cx.t()
            }),
        });
        // t=3: (1 * 2) + 0.75 + 3
        let v = tr.eval(3.0, &mut NoItems).unwrap().value();
        assert!((v - 5.75).abs() < 1e-6, "{v}");
    }

    #[test]
    fn sampled_interpolates_and_holds_last() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: vt(-1.0),
        });
        tr.push_segment(Segment::Sampled {
            from: 1.0,
            step: 0.5,
            end: 1.0,
            samples: vec![vt(0.0), vt(10.0), vt(20.0)],
            lerp: |a: &ValueTracker, b: &ValueTracker, t: f32| a.interpolate(b, t),
        });
        let at = |t: f32| tr.eval_base(t).unwrap().value();
        assert_eq!(at(0.5), -1.0);
        assert_eq!(at(1.0), 0.0);
        assert!((at(1.25) - 5.0).abs() < 1e-5);
        assert!((at(1.75) - 15.0).abs() < 1e-5);
        assert_eq!(at(2.0), 20.0);
        assert_eq!(at(9.0), 20.0);
        assert_eq!(AnyTrack::state_from_at(&tr, 0.5), Some(0.0));
        assert_eq!(AnyTrack::state_from_at(&tr, 3.0), Some(1.0));
        // hiding it does not change its state
        tr.push_segment(Segment::Hidden { from: 2.0 });
        assert_eq!(AnyTrack::state_from_at(&tr, 3.0), Some(1.0));
        assert_eq!(AnyTrack::state_from_at(&tr, -1.0), None);
    }

    #[test]
    fn latent_ignores_visibility() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hold {
            from: 1.0,
            state: vt(1.0),
        });
        tr.push_segment(Segment::Hidden { from: 2.0 });
        assert_eq!(tr.latent(0.0).unwrap().value(), 1.0);
        assert_eq!(tr.latent(3.0).unwrap().value(), 1.0);
        assert!(!tr.visible_at(0.0) && tr.visible_at(1.5) && !tr.visible_at(3.0));
    }

    #[test]
    fn subtree_paths() {
        let g = VItem::group(vec![VItem::empty(), VItem::group(vec![VItem::empty()])]);
        assert!(subtree(&g, &[]).is_some());
        assert!(subtree(&g, &[1, 0]).is_some());
        assert!(subtree(&g, &[0, 0]).is_none());
        assert!(subtree(&g, &[2]).is_none());
    }

    #[test]
    fn sel_view_write_and_join() {
        let leaf = |w: f32| {
            let mut v = VItem::empty();
            v.stroke.width = w;
            v
        };
        let mut g = VItem::group(vec![leaf(0.0), VItem::group(vec![leaf(1.0)]), leaf(2.0)]);
        let many = Sel::Many(vec![vec![2], vec![1, 0]]);
        let view = many.view(&g).unwrap().into_owned();
        let ws: Vec<f32> = view.children.iter().map(|c| c.stroke.width).collect();
        assert_eq!(ws, vec![2.0, 1.0]);
        assert!(Sel::Many(vec![vec![0], vec![5]]).view(&g).is_none());
        assert!(many.write(&mut g, VItem::group(vec![leaf(7.0), leaf(8.0)])));
        assert_eq!(g.children[2].stroke.width, 7.0);
        assert_eq!(g.children[1].children[0].stroke.width, 8.0);
        assert_eq!(g.children[0].stroke.width, 0.0);
        many.apply(&mut g, |v| v.children[1].stroke.width = 9.0);
        assert_eq!(g.children[1].children[0].stroke.width, 9.0);
        assert_eq!(many.join(&[1, 3]), Some(vec![1, 0, 3]));
        assert_eq!(many.join(&[]), None);
        assert_eq!(many.join(&[2]), None);
        assert_eq!(Sel::One(vec![1]).join(&[0]), Some(vec![1, 0]));
        assert_eq!(many.to_string(), "[[2], [1, 0]]");
        assert_eq!(WHOLE.paths(), &[Vec::<usize>::new()]);
    }

    #[test]
    fn hidden_skips_patches() {
        let mut tr = Track::new("x");
        tr.push_segment(Segment::Hidden { from: 0.0 });
        tr.push_patch(Patch {
            from: 0.0,
            until: None,
            rate: Rate::default(),
            kind: PatchKind::Anim,
            apply: Box::new(|x: &mut ValueTracker, _: &mut UpdateCx<'_>| x.value = 9.0),
        });
        assert!(tr.eval(1.0, &mut NoItems).is_none());
    }

    #[test]
    fn any_track_renders_and_downcasts() {
        use crate::item::{RenderList, VItem};
        let mut tr = Track::new("v");
        tr.push_segment(Segment::Hold {
            from: 0.0,
            state: VItem::empty(),
        });
        let boxed: Box<dyn AnyTrack> = Box::new(tr);
        assert_eq!(boxed.name(), "v");
        let mut out = RenderList::default();
        assert!(boxed.visible_at(0.0.into()));
        let s = boxed.latent_any(0.0.into()).unwrap();
        boxed.render_any(s.as_ref(), &mut out);
        assert_eq!(out.items().len(), 1);
        assert!(boxed.as_any().downcast_ref::<Track<VItem>>().is_some());
        assert!(
            boxed
                .as_any()
                .downcast_ref::<Track<ValueTracker>>()
                .is_none()
        );
    }
}
