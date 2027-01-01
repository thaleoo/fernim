//! The recorded, immutable timeline and its evaluation into [`Frame`]s.

mod capture;
mod handle;
mod moment;
mod slide;
pub(crate) mod track;

use crate::math::consts::TRANSPARENT;
use capture::Capture;
pub(crate) use capture::Captured;
pub use handle::Handle;
pub(crate) use handle::{ItemId, SceneId};
pub(crate) use moment::Moment;
pub use slide::{Slide, SlideEnd, SlideMark};

use crate::item::placement::known_center;
use crate::item::{Item, Placed, Placement, RenderList, VItem, members};
use crate::math::color::Color;
use crate::scene::update::ItemSource;
use crate::scene::{Camera, FrameRect, Light, SceneConfig, Spot};
use crate::sound::{Cue, Soundtrack, Spoken};
use glam::Vec3;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use track::{AnyTrack, PartOps, PatchFilter, Sel, Track, WHOLE};

/// An entry of the item table: a track (a top-level item) or a part of one.
pub(crate) enum Slot {
    Track(Box<dyn AnyTrack>),
    Part(PartRef),
}

/// A part: the subtrees `sel` of the item `root` (which is always a track).
pub(crate) struct PartRef {
    pub(crate) root: ItemId,
    pub(crate) sel: Sel,
    pub(crate) ops: PartOps,
}

/// Everything to draw at one instant: items without children, from where they are seen
/// and the light on them.
///
/// Items are sorted (stably) by `z_index`, then by the order they were added.
/// Children are flattened first and keep their own `z_index`, so they are
/// sorted globally alongside every other item, not relative to their parent.
///
/// Those with the same `z_index` are drawn from the farthest to the nearest to the
/// camera, and those on the same plane in the order they have here. One that
/// [faces](crate::item::Placement::Facing) the camera counts as the point from which it
/// does. If a flat one overlaps it but not at that point, the nearest point where they
/// overlap counts instead. Those that are [fixed](crate::item::Placement::Screen) on the
/// screen come after the rest, in the order they have here.
///
/// Items that cross each other, as two planes or a curve and a ball of glass, are drawn in
/// the order of each pixel, whether they are seen through or not. If more than 8 are seen one
/// over another there, only the 7 farthest are sure to be in their order.
///
/// Those that have only strokes are not cut by others that have only strokes too, nor by
/// [dots](crate::item::Kind::Dots), and one is entirely in front. If two flat ones cross each
/// other, or each crosses the plane that the other is on, it is the smaller if most of it
/// is on the near side of the plane of the larger, and the last one here if it is
/// about half and half. Between a flat one and one that is not, the plane is that of the
/// flat one, whatever their sizes.
///
/// With more than 256 groups in a `z_index`, counting each plane, loose line and figure that
/// is not flat, only the distance to their centers counts, and only opaque meshes cut what
/// crosses them.
///
/// Opaque [meshes](crate::item::Kind::Mesh) in the scene are drawn before the rest of their
/// `z_index` and hide, point by point, what is behind them. One that is seen through is drawn
/// among the rest, as a figure that is not flat, and so is one that faces the camera.
///
/// [Images](crate::item::Kind::Image) and [dots](crate::item::Kind::Dots) are drawn among
/// the rest too. All the dots of an item go together, from the farthest to the nearest: only
/// what crosses them goes between them.
///
/// A [view](crate::item::Kind::View) is one more of those that are fixed on the screen. The
/// scene inside of it is drawn in the same way, on its own.
///
/// An opaque mesh that appears or fades away does it as a whole: its far side is not seen
/// through it, nor what fades at the same time and is behind it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Frame {
    /// The (clamped) time this frame was evaluated at.
    pub time: f32,
    /// Flattened items, without children, sorted by `z_index`. All have a
    /// [placement](VItem#structfield.placement).
    pub items: Vec<VItem>,
    /// From where the items are seen: the [camera](crate::scene::Scene::camera) of
    /// the scene.
    pub camera: Camera,
    /// Background color, that of the [`SceneConfig`].
    pub background: Color,
    /// How the surfaces are lit, as the [`SceneConfig`] says.
    pub light: Light,
}

impl Frame {
    /// One without items, over nothing.
    pub(crate) fn empty() -> Self {
        Self {
            time: 0.0,
            items: Vec::new(),
            camera: Camera::default(),
            background: TRANSPARENT,
            light: Light::default(),
        }
    }
}

/// Errors from evaluating a [`Timeline`].
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::timeline::EvalError;
///
/// let e = EvalError::Cycle { items: vec!["a".into(), "b".into()] };
/// assert_eq!(e.to_string(), "dependency cycle between items: a -> b");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EvalError {
    /// The requested time is NaN.
    InvalidTime,
    /// Items read each other at the same time; names in cycle order.
    Cycle {
        /// Names of the items involved.
        items: Vec<String>,
    },
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::InvalidTime => f.write_str("invalid time: NaN"),
            EvalError::Cycle { items } => {
                write!(f, "dependency cycle between items: {}", items.join(" -> "))
            }
        }
    }
}

impl std::error::Error for EvalError {}

/// An item that was hidden and got back a state from before the animation that hid it.
struct Gone {
    id: ItemId,
    from: f32,
    /// When it is shown again.
    until: f32,
    /// Whether it had turned into another item.
    replaced: bool,
}

impl Gone {
    fn is_at(&self, at: Moment) -> bool {
        at.is_in(self.from, self.until)
    }
}

/// A finished scene: one track per item, evaluable at any time.
///
/// Immutable and `Send + Sync`; renderers call [`Timeline::frame_at`].
pub struct Timeline {
    // indexed by ItemId; parts share their root's track
    tracks: Vec<Slot>,
    fps: u32,
    // f64 so long scenes don't accumulate error
    duration: f64,
    scene: SceneId,
    config: SceneConfig,
    // frame indices, ascending
    cuts: Vec<usize>,
    // in order
    slides: Vec<Slide>,
    soundtrack: Soundtrack,
    // items that are hidden and have gone back to a state in which they were not seen
    gone: Vec<Gone>,
    // the item the scene is seen through; a timeline without a scene has none
    camera: Option<ItemId>,
    // the items that draw others, in order
    captures: Vec<Capture>,
}

impl Timeline {
    /// An empty timeline with a new `SceneId`; tracks are registered in add order with `push_track`.
    #[track_caller]
    pub(crate) fn new(fps: u32, duration: f32) -> Self {
        assert!(fps > 0, "fernim: fps must be positive");
        Self {
            tracks: Vec::new(),
            fps,
            duration: f64::from(duration.max(0.0)),
            scene: SceneId::next(),
            config: SceneConfig {
                fps,
                ..SceneConfig::default()
            },
            cuts: Vec::new(),
            slides: Vec::new(),
            soundtrack: Soundtrack::default(),
            gone: Vec::new(),
            camera: None,
            captures: Vec::new(),
        }
    }

    /// From now on, while `by` is seen it is what draws the items `of`.
    pub(crate) fn capture(&mut self, by: ItemId, of: Captured) {
        self.captures.push(Capture { by, of, mask: None });
    }

    /// From `since` on, the items `mask` are only seen as the mask of `by`, which
    /// [takes others](Self::capture).
    pub(crate) fn capture_mask(&mut self, by: ItemId, mask: Vec<ItemId>, since: f32) {
        if let Some(capture) = self.captures.iter_mut().find(|c| c.by == by) {
            capture.mask = Some((mask, since));
        }
    }

    /// The item of the scene's camera, if it has one.
    pub(crate) fn camera(&self) -> Option<ItemId> {
        self.camera
    }

    pub(crate) fn set_camera(&mut self, id: ItemId) {
        self.camera = Some(id);
    }

    /// Stores the scene's config (set by `Scene::new` and `Scene::set_theme`).
    pub(crate) fn set_config(&mut self, config: SceneConfig) {
        self.config = config;
    }

    /// The settings of the scene that recorded this timeline.
    pub fn config(&self) -> &SceneConfig {
        &self.config
    }

    /// The scene that owns this timeline (and its handles).
    pub(crate) fn scene_id(&self) -> SceneId {
        self.scene
    }

    /// Sets the duration (the scene's final cursor).
    pub(crate) fn set_duration(&mut self, duration: f64) {
        self.duration = duration.max(0.0);
    }

    /// Sets the cuts from the times at which they happen, in order. Needs the duration.
    pub(crate) fn set_cuts(&mut self, starts: &[f64]) {
        let end = self.frame_count();
        // the first frame at or after `t` is the number of frames before `t`
        self.cuts = starts.iter().map(|&t| frame_count(t, self.fps)).collect();
        self.cuts.dedup();
        self.cuts.retain(|&k| k < end);
    }

    /// Sets what is heard and what is said. Needs the duration.
    pub(crate) fn set_soundtrack(&mut self, cues: Vec<Cue>, spoken: Vec<Spoken>) {
        self.soundtrack = Soundtrack::new(cues, spoken, self.duration);
    }

    /// Sets the slides from where each one starts, in order. Needs the duration.
    pub(crate) fn set_slides(&mut self, marks: Vec<(f64, SlideMark)>) {
        self.slides = slide::slides(marks, self.duration, self.fps);
    }

    fn push_slot(&mut self, slot: Slot) -> ItemId {
        let id = ItemId(u32::try_from(self.tracks.len()).expect("fernim: too many items"));
        self.tracks.push(slot);
        id
    }

    /// Registers a track; its `ItemId` is its index.
    pub(crate) fn push_track(&mut self, track: Box<dyn AnyTrack>) -> ItemId {
        self.push_slot(Slot::Track(track))
    }

    /// Registers a part; parts share the `ItemId` numbering with tracks.
    pub(crate) fn push_part(&mut self, part: PartRef) -> ItemId {
        self.push_slot(Slot::Part(part))
    }

    /// The track of `id` (`None` for a part), to downcast with `as_any`.
    pub(crate) fn track(&self, id: ItemId) -> Option<&dyn AnyTrack> {
        match self.tracks.get(id.0 as usize) {
            Some(Slot::Track(b)) => Some(b.as_ref()),
            _ => None,
        }
    }

    /// The track of `id`, mutable, to downcast with `as_any_mut`.
    pub(crate) fn track_mut(&mut self, id: ItemId) -> Option<&mut dyn AnyTrack> {
        match self.tracks.get_mut(id.0 as usize) {
            Some(Slot::Track(b)) => Some(b.as_mut()),
            _ => None,
        }
    }

    /// Calls `f` with the instants where something that is recorded starts or ends.
    pub(crate) fn for_changes(&self, f: &mut dyn FnMut(f32)) {
        for slot in &self.tracks {
            if let Slot::Track(track) = slot {
                track.for_changes(f);
            }
        }
    }

    /// Notes that `id` is hidden at `t` because it has turned into another item.
    /// Until it is shown again, what is linked to it stays where it is then.
    pub(crate) fn mark_replaced(&mut self, id: ItemId, t: f32) {
        self.mark_gone(id, t, true);
    }

    /// Notes that `id` is hidden at `t`, once it has been undrawn. Until it is shown again,
    /// its trace stays where it is then.
    pub(crate) fn mark_undrawn(&mut self, id: ItemId, t: f32) {
        self.mark_gone(id, t, false);
    }

    fn mark_gone(&mut self, id: ItemId, from: f32, replaced: bool) {
        self.gone.push(Gone {
            id,
            from,
            until: f32::INFINITY,
            replaced,
        });
    }

    /// Notes that `id` is visible from `t` on.
    pub(crate) fn mark_shown(&mut self, id: ItemId, t: f32) {
        for gone in self.gone.iter_mut().filter(|g| g.id == id) {
            gone.until = gone.until.min(t);
        }
    }

    /// When `id` was hidden because it had turned into another item, if it still is.
    fn replaced_at(&self, id: ItemId, at: Moment) -> Option<f32> {
        let mut replaced = self.gone.iter().filter(|g| g.replaced);
        let found = replaced.find(|g| g.id == id && g.is_at(at));
        found.map(|g| g.from)
    }

    /// Whether `id`, or something that it is a part of, is hidden in a state in which it
    /// was not seen.
    fn is_gone(&self, id: ItemId, at: Moment) -> bool {
        let (root, sel) = self.resolve(id);
        let mut now = self.gone.iter().filter(|g| g.is_at(at));
        now.any(|g| {
            let (other_root, other) = self.resolve(g.id);
            root == other_root && sel.is_inside(other)
        })
    }

    /// The part `id`, if it is one.
    pub(crate) fn part(&self, id: ItemId) -> Option<&PartRef> {
        match self.tracks.get(id.0 as usize) {
            Some(Slot::Part(p)) => Some(p),
            _ => None,
        }
    }

    /// `(root, selection)`: a top-level item selects itself whole (`One([])`).
    pub(crate) fn resolve(&self, id: ItemId) -> (ItemId, &Sel) {
        match self.part(id) {
            Some(p) => (p.root, &p.sel),
            None => (id, &WHOLE),
        }
    }

    /// Name for messages; a part is `"{root}[path]"`, or `"{root}[[path], …]"`
    /// with several paths.
    pub(crate) fn name_of(&self, id: ItemId) -> String {
        match self.tracks.get(id.0 as usize) {
            Some(Slot::Track(t)) => t.name().to_owned(),
            Some(Slot::Part(p)) => format!("{}{}", self.name_of(p.root), p.sel),
            None => "?".to_owned(),
        }
    }

    /// The items, with the name of each one.
    #[cfg(feature = "files")]
    pub(crate) fn names(&self) -> impl DoubleEndedIterator<Item = (ItemId, &str)> {
        let tracks = self.tracks.iter().enumerate();
        tracks.filter_map(|(i, slot)| match slot {
            Slot::Track(t) => Some((ItemId(i as u32), t.name())),
            Slot::Part(_) => None,
        })
    }

    /// The typed track of `h`, mutable. Panics if `h` belongs to another scene.
    pub(crate) fn typed_track_mut<T: Item>(&mut self, h: Handle<T>) -> &mut Track<T> {
        self.check_handle(h);
        self.track_mut(h.id)
            .and_then(|tr| tr.as_any_mut().downcast_mut::<Track<T>>())
            .expect("fernim: handle does not match its item type")
    }

    /// Panics, with the `fernim: ` prefix, if `h` does not belong to this timeline's scene.
    #[track_caller]
    pub(crate) fn check_handle<T>(&self, h: Handle<T>) {
        assert!(
            h.scene == self.scene,
            "fernim: handle {h:?} belongs to another scene"
        );
    }

    /// Evaluates the item behind `h` at `t` (clamped to `[0, duration]`).
    ///
    /// Links and updaters are applied. Works on parts (handles from
    /// [`Handle::part`](crate::timeline::Handle::part) and
    /// [`Handle::parts`](crate::timeline::Handle::parts)).
    ///
    /// Returns `None` if the item (for a part, its root item) is hidden at `t`,
    /// if `t` is NaN, if the part's path no longer exists, or if evaluating it
    /// hits a dependency cycle. A part hidden with
    /// [`Scene::remove`](crate::scene::Scene::remove) while its root is visible
    /// is not `None`: it is masked, returned with stroke and fill opacity `0`.
    ///
    /// It is the state of the item, which [`Clear`](struct@crate::anim::Clear) does not
    /// change: the opacity that is lost while it fades is only in [`Timeline::frame_at`].
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let h = sc.add(ValueTracker(3.0));
    /// sc.wait(1.0);
    /// let tl = sc.finish();
    /// assert_eq!(tl.eval_item(h, 0.5).unwrap().value(), 3.0);
    /// ```
    #[track_caller]
    pub fn eval_item<T: Item>(&self, h: Handle<T>, t: f32) -> Option<T> {
        self.check_handle(h);
        let t = self.clamp_time(t).ok()?;
        let (root, _) = self.resolve(h.id);
        if !self.track(root)?.visible_at(t.into()) {
            return None;
        }
        let mut ev = Evaluator::frame(self, t);
        let v = ev.read(h.id).map(|a| {
            a.downcast_ref::<T>()
                .expect("fernim: handle does not match its item type")
                .clone()
        });
        if ev.error.is_some() { None } else { v }
    }

    /// Total duration in seconds.
    pub fn duration(&self) -> f32 {
        self.duration as f32
    }

    /// Frames per second.
    pub fn fps(&self) -> u32 {
        self.fps
    }

    /// Number of frames: `ceil(duration · fps)`, tolerant to float rounding
    /// (a product within `1e-3` of an integer counts as that integer).
    pub fn frame_count(&self) -> usize {
        frame_count(self.duration, self.fps)
    }

    /// The frames at which each [`play`](crate::scene::Scene::play) and
    /// [`wait`](crate::scene::Scene::wait) of the scene starts, ascending and without
    /// repeats. Calls that last nothing add no cut. The first cut is `0` if there is any
    /// frame, and all are less than [`Timeline::frame_count`].
    ///
    /// The cut of a call that starts at `s` seconds is the first frame `k` with
    /// `k / fps >= s`, with the tolerance of [`Timeline::frame_count`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.wait(1.0);
    /// sc.wait(0.5);
    /// assert_eq!(sc.finish().cuts(), [0, 60]);
    /// ```
    pub fn cuts(&self) -> &[usize] {
        &self.cuts
    }

    /// What is heard in the scene, and what is said.
    pub fn soundtrack(&self) -> &Soundtrack {
        &self.soundtrack
    }

    /// The slides of the scene, in order: one after another they are all of it. They start where
    /// [`Scene::next_slide`](crate::scene::Scene::next_slide) says, and the first one with the
    /// scene. A scene that lasts nothing has none.
    ///
    /// The first frame of each one is found as that of a [cut](Self::cuts). If nothing comes after
    /// a `next_slide`, at the end of the scene, it is left out.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.wait(1.0);
    /// sc.next_slide().name("proof");
    /// sc.wait(2.0);
    /// let tl = sc.finish();
    /// let slides: Vec<_> = tl.slides().iter().map(|s| (s.name.as_deref(), s.frames.clone())).collect();
    /// assert_eq!(slides, [(None, 0..60), (Some("proof"), 60..180)]);
    /// ```
    pub fn slides(&self) -> &[Slide] {
        &self.slides
    }

    /// Time of frame `k`: `k / fps`.
    pub fn frame_time(&self, k: usize) -> f32 {
        k as f32 / self.fps as f32
    }

    /// Evaluates every item and the camera at `t`, clamped to `[0, duration]`.
    ///
    /// Items are evaluated lazily, once per call, so updaters can read each other.
    ///
    /// Returns [`EvalError::InvalidTime`] if `t` is NaN, and
    /// [`EvalError::Cycle`] if updaters or links read each other in a cycle.
    pub fn frame_at(&self, t: f32) -> Result<Frame, EvalError> {
        self.draw(Moment::from(self.clamp_time(t)?))
    }

    /// The picture just before `t`: what ends at `t` is at its very end, and what starts there
    /// is not seen yet. Before `0` there is only the background.
    ///
    /// It is what a video shows last before `t`, but not its last frame, which is from an
    /// instant before. To stop at the end of a [slide](Self::slides):
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let circle = sc.add(Circle(1.0));
    /// sc.play(circle.anim().shift(UP));
    /// sc.next_slide();
    /// sc.add(Square(1.0));
    /// sc.wait(1.0);
    ///
    /// let tl = sc.finish();
    /// let end = tl.slides()[0].times.end;
    /// assert_eq!(tl.frame_before(end)?.items.len(), 1); // the circle, where it has gone
    /// assert_eq!(tl.frame_at(end)?.items.len(), 2); // the square is of the next one
    /// # Ok::<(), fernim_core::timeline::EvalError>(())
    /// ```
    ///
    /// The errors are those of [`frame_at`](Self::frame_at).
    pub fn frame_before(&self, t: f32) -> Result<Frame, EvalError> {
        self.draw(Moment::before(self.clamp_time(t)?))
    }

    fn draw(&self, at: Moment) -> Result<Frame, EvalError> {
        let mut ev = Evaluator::frame(self, at);
        let mut out = RenderList::default();
        // which items of the list are of each one, if some take others
        let mut ends = Vec::new();
        for (i, slot) in self.tracks.iter().enumerate() {
            let Slot::Track(track) = slot else { continue };
            if !track.visible_at(at) {
                continue;
            }
            let id = ItemId(i as u32);
            ev.compute(id);
            if let Some(s) = ev.memo.get(&id) {
                track.render_at(s.as_ref(), at, &mut out);
            }
            if !self.captures.is_empty() {
                ends.push((id, out.items().len()));
            }
        }
        // a camera that was removed is still looked through
        let camera = ev.camera();
        if let Some(e) = ev.error {
            return Err(e);
        }
        let mut frame = Frame {
            time: at.t,
            items: out.into_items(),
            camera,
            background: self.config.background,
            light: self.config.light,
        };
        capture::take(&self.captures, &ends, at, &mut frame);
        // stable: items with equal z_index keep their add order
        frame.items.sort_by_key(|v| v.z_index);
        Ok(frame)
    }

    fn clamp_time(&self, t: f32) -> Result<f32, EvalError> {
        if t.is_nan() {
            return Err(EvalError::InvalidTime);
        }
        Ok(t.clamp(0.0, self.duration()))
    }
}

/// Less than a frame, but enough for most animations that start slowly to have drawn
/// something.
const INSTANT: f32 = 1e-3;

/// Where each item's base state comes from.
pub(crate) enum Base<'s> {
    /// The segments recorded at `t` (rendering).
    Recorded,
    /// The recording's current states, indexed by `ItemId` (`None` for parts).
    Current(Vec<Option<&'s (dyn Any + Send + Sync)>>),
    /// Simulation (pass 2): the recorded segments, except for the listed items,
    /// which use the given state (the current step's; with repeats the last one wins).
    Overlay(Vec<(ItemId, &'s (dyn Any + Send + Sync))>),
}

/// Lazy evaluation of items at one instant, with a memo, a "being evaluated" stack
/// and a deferred cycle error. Everything is local to one evaluation; pass it as `&mut`.
pub(crate) struct Evaluator<'s> {
    tl: &'s Timeline,
    at: Moment,
    base: Base<'s>,
    filter: PatchFilter,
    memo: HashMap<ItemId, Box<dyn Any + Send + Sync>>,
    // state without patches of an item requested while it was on the stack
    fallback: HashMap<ItemId, Box<dyn Any + Send + Sync>>,
    // groups built for several-path parts, which don't exist in the root
    groups: HashMap<ItemId, VItem>,
    // the instant when each replaced item was last seen
    before: HashMap<ItemId, Evaluator<'s>>,
    stack: Vec<ItemId>,
    pub(crate) error: Option<EvalError>,
    // it looks for something that has no points at another instant: there it does not look
    // for others, and only notes that they have none
    is_probe: bool,
    is_lost: bool,
}

impl<'s> Evaluator<'s> {
    /// Rendering: recorded segments plus every patch.
    pub(crate) fn frame(tl: &'s Timeline, at: impl Into<Moment>) -> Self {
        Self::new(tl, at.into(), Base::Recorded, PatchFilter::All)
    }

    /// Recording: current states plus the links and updaters active at `t` (the baked state).
    pub(crate) fn current(
        tl: &'s Timeline,
        t: f32,
        states: Vec<Option<&'s (dyn Any + Send + Sync)>>,
    ) -> Self {
        Self::new(tl, t.into(), Base::Current(states), PatchFilter::Live)
    }

    /// Simulation: recorded segments with the states of `overlay` on top, plus every
    /// patch (like `Timeline::eval_item`).
    pub(crate) fn overlay(
        tl: &'s Timeline,
        t: f32,
        overlay: Vec<(ItemId, &'s (dyn Any + Send + Sync))>,
    ) -> Self {
        Self::new(tl, t.into(), Base::Overlay(overlay), PatchFilter::All)
    }

    fn new(tl: &'s Timeline, at: Moment, base: Base<'s>, filter: PatchFilter) -> Self {
        Self {
            tl,
            at,
            base,
            filter,
            memo: HashMap::new(),
            fallback: HashMap::new(),
            groups: HashMap::new(),
            before: HashMap::new(),
            stack: Vec::new(),
            error: None,
            is_probe: false,
            is_lost: false,
        }
    }

    fn base_state(&self, root: ItemId) -> Option<Box<dyn Any + Send + Sync>> {
        let track = self.tl.track(root)?;
        match &self.base {
            Base::Recorded => track.latent_any(self.at),
            Base::Current(states) => states
                .get(root.0 as usize)
                .copied()
                .flatten()
                .map(|s| track.clone_state(s)),
            Base::Overlay(over) => match over.iter().rev().find(|(id, _)| *id == root) {
                Some((_, s)) => Some(track.clone_state(*s)),
                None => track.latent_any(self.at),
            },
        }
    }

    /// Evaluates the top-level item `root` and leaves it in the memo.
    ///
    /// If it is already on the stack there is a cycle: the first one is recorded and the
    /// item's base state without patches is used.
    pub(crate) fn compute(&mut self, root: ItemId) {
        if self.memo.contains_key(&root) {
            return;
        }
        if let Some(pos) = self.stack.iter().position(|&s| s == root) {
            if self.error.is_none() {
                let items = self.stack[pos..]
                    .iter()
                    .map(|&i| self.tl.name_of(i))
                    .collect();
                self.error = Some(EvalError::Cycle { items });
            }
            if !self.fallback.contains_key(&root)
                && let Some(b) = self.base_state(root)
            {
                self.fallback.insert(root, b);
            }
            return;
        }
        let tl = self.tl;
        let Some(track) = tl.track(root) else { return };
        let Some(mut state) = self.base_state(root) else {
            return;
        };
        self.stack.push(root);
        let (at, filter) = (self.at, self.filter);
        track.patch_any(state.as_mut(), at, self, filter);
        self.stack.pop();
        self.memo.insert(root, state);
    }

    /// The evaluated state of `root`: the memo's, or the fallback one after a cycle.
    fn root_state(&self, root: ItemId) -> Option<&(dyn Any + Send + Sync)> {
        match self.memo.get(&root) {
            Some(b) => Some(b.as_ref()),
            None => self.fallback.get(&root).map(|b| b.as_ref()),
        }
    }

    /// The root of the item that `id` is, or is a part of, once it is evaluated. `ops` are
    /// those of the root, if `id` is one.
    fn visual_root(&self, id: ItemId, ops: PartOps) -> Option<&VItem> {
        let (root, _) = self.tl.resolve(id);
        let ops = self.tl.part(id).map_or(ops, |p| p.ops);
        self.root_state(root).and_then(|s| (ops.root)(s))
    }

    /// The center of `id`, if it has points, and its placement, if it is there. `ops` are
    /// those of the root, if `id` is one.
    fn center(&mut self, id: ItemId, ops: PartOps) -> (Option<Vec3>, Option<Placed>) {
        let (root, sel) = self.tl.resolve(id);
        self.compute(root);
        let state = self.visual_root(id, ops);
        let pieces = state.map_or_else(Vec::new, |v| sel.placed(v));
        let mut placed = pieces.into_iter().map(|(v, above)| Placed::of(v, above));
        let first = placed.next();
        let from = match first {
            // several that do it from different places are as a group of them in the scene
            Some(Placed::Facing(_)) if placed.any(|p| Some(p) != first) => Some(Placed::World),
            _ => first,
        };
        let center = state.and_then(|v| known_center(sel.view(v)?.as_ref()));
        (center, from)
    }

    /// The center of `id`, which has no points now, at the nearest instant in `direction` in
    /// which it has them, to within [`INSTANT`], while it is shown or hidden as now.
    ///
    /// The step is doubled until there are points or it goes too far, and then the instant is
    /// between the last two. So it takes few steps, and that of an animation that starts slowly
    /// is the first one.
    fn nearest_center(
        &mut self,
        id: ItemId,
        ops: PartOps,
        direction: f32,
    ) -> Option<(Vec3, Placed)> {
        let tl = self.tl;
        let (root, _) = tl.resolve(id);
        let is_shown = self.is_shown(root);
        let mut end = tl.duration();
        tl.track(root)?.for_changes(&mut |t| end = end.max(t));

        // there are no points at the first distance; at the second there are, or it is too far
        let (mut without, mut beyond) = (0.0, None);
        let (mut found, mut lost) = (None, None);
        loop {
            let step = match beyond {
                Some(beyond) if beyond - without <= INSTANT => return found.or(lost),
                Some(beyond) => f32::midpoint(without, beyond),
                None => f32::max(2.0 * without, INSTANT),
            };
            let t = self.at.t + direction * step;
            let mut near = Evaluator::frame(tl, t);
            near.is_probe = true;
            if !(0.0..=end).contains(&t) || near.is_shown(root) != is_shown {
                beyond = Some(step);
                continue;
            }
            let (center, placed) = near.center(id, ops);
            if near.error.is_some() {
                self.error = near.error;
                return None;
            }
            let center = center.zip(placed);
            // what it follows may still have no points
            if center.is_some() && !near.is_lost {
                (found, beyond) = (center, Some(step));
            } else {
                lost = lost.or(center);
                without = step;
            }
        }
    }

    /// The time for what depends on when an item was shown or hidden.
    fn last(&self) -> Moment {
        match self.base {
            Base::Current(_) => f32::MAX.into(), // after all that is recorded
            _ => self.at,
        }
    }

    /// The camera of the scene.
    fn camera(&mut self) -> Camera {
        let state = self.tl.camera.and_then(|id| self.read(id));
        let camera = state.and_then(|s| s.downcast_ref::<Camera>());
        camera.copied().unwrap_or_default()
    }

    /// The instant it evaluates at.
    pub(crate) fn time(&self) -> f32 {
        self.at.t
    }

    /// The same, or whether it is just before it.
    pub(crate) fn moment(&self) -> Moment {
        self.at
    }

    /// Takes the already evaluated state of `root` out of the memo.
    pub(crate) fn take(&mut self, root: ItemId) -> Option<Box<dyn Any + Send + Sync>> {
        self.memo.remove(&root)
    }
}

impl ItemSource for Evaluator<'_> {
    fn read(&mut self, id: ItemId) -> Option<&dyn Any> {
        let tl = self.tl;
        let part = tl.part(id);
        let root = part.map_or(id, |p| p.root);
        self.compute(root);
        let Some(p) = part else {
            return self.root_state(root).map(|s| s as &dyn Any);
        };
        match &p.sel {
            Sel::One(path) => {
                let s = self.root_state(root)?;
                track::subtree((p.ops.root)(s)?, path).map(|v| v as &dyn Any)
            }
            Sel::Many(_) => {
                // the group doesn't exist in the root: build it and keep it so a reference can be returned
                let group = {
                    let s = self.root_state(root)?;
                    p.sel.view((p.ops.root)(s)?)?.into_owned()
                };
                self.groups.insert(id, group);
                self.groups.get(&id).map(|v| v as &dyn Any)
            }
        }
    }

    /// An item that was replaced has gone back to its own state, hidden. What goes with it
    /// must not go back too, so it gets the item as it was when it was last seen.
    fn read_last_seen(&mut self, id: ItemId) -> Option<&dyn Any> {
        let tl = self.tl;
        let Some(from) = tl.replaced_at(id, self.last()) else {
            return self.read(id);
        };
        let is_probe = self.is_probe;
        let before = self.before.entry(id).or_insert_with(|| {
            let mut before = Evaluator::frame(tl, from.next_down());
            before.is_probe = is_probe;
            before
        });
        before.compute(tl.resolve(id).0);
        self.error = self.error.take().or(before.error.take());
        self.is_lost |= before.is_lost;
        before.read(id)
    }

    fn read_spot(&mut self, id: ItemId, ops: PartOps) -> Spot {
        let (center, from) = self.center(id, ops);
        let center = center.filter(|_| !self.tl.is_gone(id, self.at));
        match from {
            Some(from @ Placed::Facing(_)) => Spot {
                point: center.and_then(|p| from.in_scene(p, || self.camera())),
                placement: Some(Placement::World),
            },
            _ => Spot {
                point: center,
                placement: from.map(Placed::placement),
            },
        }
    }

    /// As a system, an item that was replaced stays where it was seen for the last time. One
    /// that has no points, as at the start of `Create`, is where it is an instant later or
    /// before.
    fn read_center(&mut self, id: ItemId, ops: PartOps) -> Option<(Vec3, Placed)> {
        let (root, _) = self.tl.resolve(id);
        let at = self.last();
        let replaced = [id, root].map(|id| self.tl.replaced_at(id, at));
        if let Some(from) = replaced.into_iter().flatten().next() {
            let mut before = Evaluator::frame(self.tl, from.next_down());
            before.is_probe = self.is_probe;
            let found = before.read_center(id, ops);
            self.error = self.error.take().or(before.error);
            self.is_lost |= before.is_lost;
            return found;
        }
        let (center, placed) = self.center(id, ops);
        let is_recorded = !matches!(self.base, Base::Current(_));
        // after a cycle there may be nothing for that reason, and it would never end
        if center.is_none() && is_recorded && self.error.is_none() {
            if self.is_probe {
                self.is_lost = true;
                return None;
            }
            return (self.nearest_center(id, ops, 1.0))
                .or_else(|| self.nearest_center(id, ops, -1.0));
        }
        center.zip(placed)
    }

    fn read_family(&mut self, id: ItemId, ops: PartOps) -> Vec<(VItem, Placed)> {
        let (root, sel) = self.tl.resolve(id);
        self.compute(root);
        let state = self.visual_root(id, ops);
        let pieces = state.map_or_else(Vec::new, |v| sel.placed(v));
        let members = pieces.into_iter().flat_map(|(v, above)| members(v, above));
        let bare = |(v, placed): (&VItem, Placed)| {
            let v = VItem {
                kind: v.kind.clone(),
                points: v.points.clone(),
                subpath_starts: v.subpath_starts.clone(),
                z_index: v.z_index,
                ..VItem::empty()
            };
            (v, placed)
        };
        members.map(bare).collect()
    }

    fn read_camera(&mut self) -> Camera {
        self.camera()
    }

    fn is_shown(&self, root: ItemId) -> bool {
        let track = self.tl.track(root);
        track.is_some_and(|track| track.visible_at(self.last()))
    }

    fn background(&self) -> Color {
        self.tl.config.background
    }

    fn frame(&self) -> FrameRect {
        self.tl.config.frame()
    }

    fn scene(&self) -> SceneId {
        self.tl.scene
    }

    fn name(&self, id: ItemId) -> String {
        self.tl.name_of(id)
    }
}

/// `ceil(d·f)` with tolerance: a product within 1e-3 of an integer counts as that integer.
/// In f64 so long durations keep their precision.
fn frame_count(duration: f64, fps: u32) -> usize {
    let n = duration * f64::from(fps);
    let r = n.round();
    (if (n - r).abs() < 1e-3 { r } else { n.ceil() }) as usize
}

#[cfg(test)]
mod tests {
    use super::track::{Segment, Track};
    use super::*;
    use crate::item::ValueTracker;

    fn vitem(z: i32, w: f32) -> VItem {
        let mut v = VItem::empty();
        v.z_index = z;
        v.stroke.width = w;
        v
    }

    fn timeline() -> Timeline {
        let mut tl = Timeline::new(30, 2.0);
        for (i, z) in [1, 0, 1].into_iter().enumerate() {
            let mut tr = Track::new(format!("v{i}"));
            tr.push_segment(Segment::Hold {
                from: 0.0,
                state: vitem(z, i as f32),
            });
            tl.push_track(Box::new(tr));
        }
        let mut hidden = Track::new("hidden");
        hidden.push_segment(Segment::Hold {
            from: 0.0,
            state: vitem(-5, 9.0),
        });
        hidden.push_segment(Segment::Hidden { from: 1.0 });
        tl.push_track(Box::new(hidden));
        let mut tracker = Track::new("tracker");
        tracker.push_segment(Segment::Hold {
            from: 0.0,
            state: ValueTracker::new(1.0),
        });
        tl.push_track(Box::new(tracker));
        tl
    }

    #[test]
    fn frame_counts_and_times() {
        let tl = Timeline::new(30, 1.01);
        assert_eq!(tl.frame_count(), 31);
        assert_eq!(tl.frame_time(15), 0.5);
        assert_eq!(Timeline::new(24, 0.0).frame_count(), 0);
    }

    #[test]
    fn frame_count_tolerates_float_sums() {
        let ten_tenths: f32 = (0..10).map(|_| 0.1f32).sum();
        assert!(ten_tenths != 1.0, "precondition: sum is inexact");
        assert_eq!(frame_count(1.0, 60), 60);
        assert_eq!(frame_count(f64::from(ten_tenths), 60), 60);
        assert_eq!(frame_count(0.5, 30), 15);
        assert_eq!(frame_count(1.01, 60), 61);
        let six_hundred: f64 = (0..6000).map(|_| 0.1f64).sum();
        assert_eq!(frame_count(six_hundred, 60), 36000);
    }

    #[test]
    #[should_panic(expected = "fernim: ")]
    fn zero_fps_panics_with_prefix() {
        let _ = Timeline::new(0, 1.0);
    }

    #[test]
    fn clamps_and_rejects_nan() {
        let tl = timeline();
        assert_eq!(tl.frame_at(f32::NAN), Err(EvalError::InvalidTime));
        assert_eq!(tl.frame_at(-3.0).unwrap().time, 0.0);
        assert_eq!(tl.frame_at(10.0).unwrap().time, 2.0);
        assert_eq!(tl.frame_at(f32::INFINITY).unwrap().time, 2.0);
    }

    #[test]
    fn frame_sorted_by_z_then_add_order_and_skips_hidden() {
        let tl = timeline();
        let ws = |f: Frame| f.items.iter().map(|v| v.stroke.width).collect::<Vec<_>>();
        assert_eq!(ws(tl.frame_at(0.5).unwrap()), vec![9.0, 1.0, 0.0, 2.0]);
        assert_eq!(ws(tl.frame_at(1.5).unwrap()), vec![1.0, 0.0, 2.0]);
    }

    #[test]
    fn track_lookup_and_downcast() {
        let tl = timeline();
        let tr = tl.track(ItemId(4)).unwrap();
        assert_eq!(tr.name(), "tracker");
        assert!(tr.as_any().downcast_ref::<Track<ValueTracker>>().is_some());
        assert!(tl.track(ItemId(5)).is_none());
    }
}
