//! Recording a scene: add items, play animations, wait, then [`Scene::finish`].

pub(crate) mod aim;
mod around;
mod beside;
pub(crate) mod camera;
mod effect;
pub(crate) mod follow;
mod frame;
mod inset;
mod light;
mod link;
#[cfg(feature = "files")]
mod live;
mod look;
mod pace;
mod recorder;
mod redraw;
mod running;
mod saved;
mod slide;
mod surround;
pub(crate) mod target;
mod targets;
mod theme;
mod trace;
pub(crate) mod update;

pub(crate) use around::Around;
#[doc(hidden)]
pub use beside::Side;
pub use beside::{Beside, Edge, Near};
pub use camera::Camera;
pub use effect::{Affected, EffectView, FrameEffect, Mask};
#[cfg(feature = "files")]
pub(crate) use effect::{AnyItem, EffectData};
pub use follow::Follow;
pub(crate) use frame::FRAME_WIDTH;
pub use frame::{FRAME_HEIGHT, FrameRect};
pub use inset::{Inset, InsetGuide, InsetMotion, InsetView};
pub use light::Light;
pub use link::{Addable, Linked, OnScene};
#[cfg(feature = "files")]
pub use live::{Live, Stepped};
pub(crate) use pace::Pace;
pub use recorder::Recorder;
pub use redraw::Redraw;
#[cfg(feature = "files")]
#[doc(hidden)]
pub use running::read_run;
pub use running::{Run, RunUntil};
#[doc(hidden)]
pub use running::{Runs, Words};
pub use slide::NextSlide;
pub use surround::{InScene, Outline, Surround};
pub use target::{IntoTarget, Target};
pub use targets::Targets;
pub use theme::Theme;
pub(crate) use trace::{Spot, SpotFn};
pub use update::{SimHandle, UpdateCx};

use crate::math::consts::BACKGROUND;
use std::any::Any;
use std::collections::HashMap;
use std::panic::Location;
use std::sync::Arc;

use crate::anim::{Animation, Eval};
use crate::item::{HasValue, Interpolate, Item, Placed, RenderList, VItem, Visual, for_family_mut};
use crate::math::color::Color;
use crate::math::rate::Rate;
use crate::sound::{Audible, Cue, CutShort, Spoken};
use crate::timeline::track::{
    Fade, PartOps, PartPatch, Patch, PatchFilter, PatchFn, PatchKind, Segment, Sel, Track, subtree,
};
use crate::timeline::{Evaluator, Handle, ItemId, PartRef, SlideMark, Timeline};
use link::Link;
use look::LookEntry;
use running::RunEntry;
use target::{NewItem, or_panic};
use trace::TraceEntry;
use update::{Sim, SimRun};

/// Output settings of a scene.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let c = SceneConfig { fps: 30, ..Default::default() };
/// assert_eq!((c.fps, c.width, c.height), (30, 1920, 1080));
/// ```
#[derive(Clone, Debug)]
pub struct SceneConfig {
    /// Frames per second.
    pub fps: u32,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Background color.
    pub background: Color,
    /// How the surfaces are lit.
    pub light: Light,
}

impl Default for SceneConfig {
    /// 60 fps, 1920×1080, `BACKGROUND` background and the default light.
    fn default() -> Self {
        Self {
            fps: 60,
            width: 1920,
            height: 1080,
            background: BACKGROUND,
            light: Light::default(),
        }
    }
}

/// Why a file does not have what is done at every instant.
const IS_CODE: &str = "it is a closure";

/// The state of an item, without its type.
type State = Box<dyn Any + Send + Sync>;

/// Recording state of an item or of a part.
struct Entry {
    kind: Kind,
    // current state with its link and active updaters applied (only roots that have some)
    baked: Option<State>,
}

enum Kind {
    /// A top-level item. State and visibility are independent:
    /// `set` on a hidden item changes its state without showing it.
    Root {
        state: State,
        visible: bool,
        // set by the first `part`; the root is `Visual`
        ops: Option<PartOps>,
        link: Option<Box<Link>>,
        #[cfg(feature = "files")]
        reads: live::Reads,
    },
    /// A part: hidden = an open mask patch on the root's track.
    /// `group` only exists for several-path parts.
    Part {
        visible: bool,
        mask: Option<usize>,
        group: Option<Box<GroupView>>,
    },
}

/// How a change goes with what is recorded of its item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// After all of it.
    Last,
    /// It may go before some of it, which is only what other parts are from the end of
    /// their animations on. Of parts alone.
    AmongEnds,
}

/// Copies of the group of a several-path part, which doesn't exist in the root's
/// state. `Scene::get` returns a reference, so they are stored and rebuilt
/// whenever the root's state (`set_root`) or its baked state (`refresh_baked`)
/// changes. `None` if some path no longer exists.
struct GroupView {
    state: Option<VItem>,
    baked: Option<VItem>,
}

/// A declared simulation; it is resolved in `finish()` (pass 2).
struct SimEntry {
    root: ItemId,
    from: f64,
    until: Option<f64>,
    // position of the `Sampled` segment in the track (after the segments recorded before it)
    index: usize,
    hidden: bool,
    init: State,
    run: Box<dyn SimRun>,
}

impl SimEntry {
    /// Whether the simulation drives the item at `t` (recording time).
    fn covers(&self, t: f32) -> bool {
        t >= self.from as f32 && self.until.is_none_or(|u| t < u as f32)
    }
}

/// A scene being recorded.
///
/// Every call appends to a timeline at the current cursor ([`Scene::time`]);
/// nothing is rendered. [`Scene::finish`] returns the immutable [`Timeline`].
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// sc.wait(1.0);
/// sc.set(sq, |v| v.stroke.width = 8.0);
/// sc.wait(1.0);
/// let tl = sc.finish();
/// assert_eq!(tl.frame_count(), 120);
/// assert_eq!(tl.frame_at(1.5).unwrap().items[0].stroke.width, 8.0);
/// ```
pub struct Scene {
    config: SceneConfig,
    theme: Theme,
    timeline: Timeline,
    entries: Vec<Entry>,
    // f64 so long scenes don't accumulate error
    cursor: f64,
    // where each `play` and `wait` that lasts something starts
    starts: Vec<f64>,
    // where each slide starts, and what it says
    slides: Vec<(f64, SlideMark)>,
    // what is heard and what is said
    cues: Vec<Cue>,
    /// The items that are heard, with their last sound.
    voices: Vec<(ItemId, usize)>,
    spoken: Vec<Spoken>,
    sims: Vec<SimEntry>,
    substeps: u32,
    traces: Vec<TraceEntry>,
    looks: Vec<LookEntry>,
    // what has gone on by itself at some time
    running: Vec<RunEntry>,
    // the states that `save` has kept, one for each item or part
    kept: Vec<(ItemId, State)>,
    // those that count from zero again in the present `play`
    starting_again: Vec<ItemId>,
    // whether the camera has followed something at some time
    camera_follows: bool,
    // the items that were used as targets without adding them before
    new_items: HashMap<NewItem, ItemId>,
    // whether an animation is adding an item: that does nothing to the others
    in_animation: bool,
    // the line of the `play` that is being recorded, as an animation cannot tell who plays it
    playing: Option<&'static Location<'static>>,
    // the items that are drawn again at every instant
    redraws: Vec<Box<dyn redraw::AnyRedrawn>>,
    // the steps, if they are written down
    #[cfg(feature = "files")]
    journal: Option<Box<crate::file::Journal>>,
}

impl Scene {
    /// An empty scene with the cursor at `0`.
    ///
    /// # Panics
    ///
    /// If `config.fps` is `0`.
    #[track_caller]
    pub fn new(config: SceneConfig) -> Self {
        let mut timeline = Timeline::new(config.fps, 0.0);
        timeline.set_config(config.clone());
        let mut scene = Self {
            config,
            theme: Theme::new(),
            timeline,
            entries: Vec::new(),
            cursor: 0.0,
            starts: Vec::new(),
            slides: Vec::new(),
            cues: Vec::new(),
            voices: Vec::new(),
            spoken: Vec::new(),
            sims: Vec::new(),
            substeps: 1,
            traces: Vec::new(),
            looks: Vec::new(),
            running: Vec::new(),
            kept: Vec::new(),
            starting_again: Vec::new(),
            playing: None,
            camera_follows: false,
            new_items: HashMap::new(),
            in_animation: false,
            redraws: Vec::new(),
            #[cfg(feature = "files")]
            journal: None,
        };
        scene.add_camera();
        scene
    }

    /// The scene's settings.
    pub fn config(&self) -> &SceneConfig {
        &self.config
    }

    /// The cursor: where the next call records, in seconds.
    pub fn time(&self) -> f32 {
        self.cursor as f32
    }

    /// Adds `item`, visible from the cursor on.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let c = sc.add(Circle(1.0));
    /// assert!((sc.get(c).width() - 2.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `item` refers to an item of another scene, as `x.pin(axes.at(..))`
    /// may do.
    #[track_caller]
    pub fn add<A: Addable>(&mut self, item: A) -> Handle<A::Item> {
        self.at_line();
        item.add_to(self, true)
    }

    /// Adds `item` without showing it, for an animation that shows it later.
    ///
    /// [`x.on(sc)`](OnScene::on) does the same. If only one animation uses it, it can take
    /// the item itself: see [`IntoTarget`].
    ///
    /// # Panics
    ///
    /// As [`Scene::add`].
    #[track_caller]
    pub fn add_hidden<A: Addable>(&mut self, item: A) -> Handle<A::Item> {
        self.at_line();
        item.add_to(self, false)
    }

    /// Adds an item that is ready.
    #[doc(hidden)]
    pub fn add_item<T: Item>(&mut self, item: T, visible: bool) -> Handle<T> {
        // the camera has no number
        let name = format!("{}#{}", short_type_name::<T>(), self.entries.len() - 1);
        let h = self.register(item, name);
        if visible {
            self.show_at(h, self.time());
        } else {
            // Hold + Hidden at the same instant: hidden, but with a state for `UpdateCx::get`
            let state = self.state(h).clone();
            self.record_root_state(h.id, self.time(), Box::new(state));
        }
        self.refresh_baked();
        self.said_item(h, visible);
        h
    }

    /// The handle of what [`Handle::part`] says, or why there is none. Panics if `h` belongs to
    /// another scene.
    pub(crate) fn try_part<T: Visual>(
        &mut self,
        h: Handle<T>,
        path: &[usize],
    ) -> Result<Handle<VItem>, String> {
        self.timeline.check_handle(h);
        if path.is_empty() && matches!(self.timeline.resolve(h.id).1, Sel::Many(_)) {
            return Ok(Handle::new(h.id, self.timeline.scene_id()));
        }
        let (root, ops, mut full) = self.part_paths(h, &[path])?;
        Ok(self.intern_part(root, ops, Sel::One(full.remove(0))))
    }

    /// The same for [`Handle::parts`].
    pub(crate) fn try_parts<T: Visual>(
        &mut self,
        h: Handle<T>,
        paths: &[&[usize]],
    ) -> Result<Handle<VItem>, String> {
        self.timeline.check_handle(h);
        if paths.is_empty() {
            let name = self.timeline.name_of(h.id);
            return Err(format!("parts of {name} needs at least one path"));
        }
        for (i, a) in paths.iter().enumerate() {
            for b in &paths[i + 1..] {
                if a == b {
                    return Err(format!("path {a:?} appears twice in parts"));
                }
                let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
                if long.starts_with(short) {
                    return Err(format!(
                        "path {short:?} is a prefix of {long:?} in parts; the pieces must be \
                         disjoint subtrees"
                    ));
                }
            }
        }
        let (root, ops, full) = self.part_paths(h, paths)?;
        Ok(self.intern_part(root, ops, Sel::Many(full)))
    }

    /// Root, ops and absolute paths of `rel` (relative to `h`). Sets the root's ops
    /// with the first part. Fails if some path doesn't exist in the current state.
    fn part_paths<T: Visual>(
        &mut self,
        h: Handle<T>,
        rel: &[&[usize]],
    ) -> Result<(ItemId, PartOps, Vec<Vec<usize>>), String> {
        let (root, base) = self.timeline.resolve(h.id);
        let full: Vec<Option<Vec<usize>>> = rel.iter().map(|p| base.join(p)).collect();
        let ops = match self.root_ops(root) {
            Some(ops) => ops,
            None => {
                // `h` is the root (parts only exist once ops are set), so T is its type
                let ops = PartOps::of::<T>();
                if let Kind::Root { ops: o, .. } = &mut self.entries[root.0 as usize].kind {
                    *o = Some(ops);
                }
                ops
            }
        };
        let state = (ops.root)(self.root_state(root)).expect("fernim: part root type");
        let full = full
            .into_iter()
            .zip(rel)
            .map(|(abs, path)| match abs {
                Some(abs) if subtree(state, &abs).is_some() => Ok(abs),
                _ => Err(format!(
                    "{} has no part {path:?}",
                    self.timeline.name_of(h.id)
                )),
            })
            .collect::<Result<_, _>>()?;
        Ok((root, ops, full))
    }

    /// The handle of part `sel` of `root`; the same selection gives the same handle.
    fn intern_part(&mut self, root: ItemId, ops: PartOps, sel: Sel) -> Handle<VItem> {
        let existing = (0..self.entries.len())
            .map(|i| ItemId(i as u32))
            .find(|&id| {
                self.timeline
                    .part(id)
                    .is_some_and(|p| p.root == root && p.sel == sel)
            });
        let id = existing.unwrap_or_else(|| {
            let group = matches!(sel, Sel::Many(_)).then(|| {
                Box::new(GroupView {
                    state: None,
                    baked: None,
                })
            });
            self.entries.push(Entry {
                kind: Kind::Part {
                    visible: true,
                    mask: None,
                    group,
                },
                baked: None,
            });
            let id = self.timeline.push_part(PartRef { root, sel, ops });
            self.refresh_groups(Some(root));
            id
        });
        Handle::new(id, self.timeline.scene_id())
    }

    /// The state of `h` at the cursor, with its link and active updaters applied.
    ///
    /// For a [`Target`], such as `g.part(&[1])`, get its handle with
    /// [`Scene::resolve`] first.
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene.
    #[track_caller]
    pub fn get<T: Item>(&self, h: Handle<T>) -> &T {
        self.timeline.check_handle(h);
        self.lookup(h.id, true)
            .downcast_ref::<T>()
            .expect("fernim: handle does not match its item type")
    }

    /// The value of a tracker, or of another item that [has one](crate::item::HasValue), at the
    /// cursor.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(1.0));
    /// sc.play(x.anim().value(3.0));
    /// assert_eq!(sc.value(x), 3.0);
    /// ```
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene.
    #[track_caller]
    pub fn value<T: HasValue>(&self, h: Handle<T>) -> T::Value {
        self.get(h).item_value()
    }

    /// Changes `h` instantly at the cursor.
    ///
    /// A hidden item stays hidden; the new state shows up on [`Scene::show`].
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]), or if `f` changes a value that
    /// [goes on by itself](Handle::run).
    #[track_caller]
    pub fn set<T: Item>(&mut self, h: impl IntoTarget<Item = T>, f: impl FnOnce(&mut T)) {
        self.at_line();
        self.hand_back();
        self.renew_links(None);
        let h = self.resolve(h);
        let mut state = self.state(h).clone();
        f(&mut state);
        let t = self.time();
        let old = self.set_state_at(h, t, state, Slot::Last);
        let (root, _) = self.timeline.resolve(h.id);
        self.take_over_if_changed(root, &old, t, "`set`");
        self.refresh_baked();
        self.said_set(h, "set");
    }

    /// Keeps how an item is at the cursor, for [`Restore`](struct@crate::anim::Restore) to take it
    /// back there. It takes the place of what was saved of it before.
    ///
    /// It takes one item or [several](Targets), also the [camera](Self::camera) and the trackers.
    ///
    /// It draws nothing, takes no time and does not change the video. It is what the item has of
    /// its own: neither what follows from a link to some axes or from an updater, nor whether it
    /// is hidden.
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn save(&mut self, items: impl Targets) {
        self.at_line();
        items.each(self, targets::Save);
    }

    #[track_caller]
    fn save_one<T: Item>(&mut self, h: Target<T>) {
        self.hand_back();
        let h = self.resolve(h);
        let state: State = Box::new(self.state(h).clone());
        self.kept.retain(|(id, _)| *id != h.id);
        self.kept.push((h.id, state));
        self.said_save(h);
    }

    /// Makes an item, or [several](Targets), visible from the cursor on, in its current state.
    ///
    /// On a part, it undoes [`Scene::remove`] on that part; the item that
    /// owns the part keeps its own visibility.
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn show(&mut self, items: impl Targets) {
        items.each(self, targets::Show);
    }

    #[track_caller]
    fn show_one<T: Item>(&mut self, h: Target<T>) {
        let h = self.resolve(h);
        self.show_at(h, self.time());
        self.refresh_baked();
        self.said_show(h);
    }

    /// Hides an item, or [several](Targets), from the cursor on. It can be shown again with [`Scene::show`].
    ///
    /// On a part, the subtree is drawn fully transparent instead (stroke and
    /// fill opacity 0) until shown or animated again. An updater added to the
    /// owning item *after* the part was hidden may redraw it visible.
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn remove(&mut self, items: impl Targets) {
        items.each(self, targets::Remove);
    }

    #[track_caller]
    fn remove_one<T: Item>(&mut self, h: Target<T>) {
        let h = self.resolve(h);
        self.hide_at(h, self.time());
        self.refresh_baked();
        self.said_remove(h);
    }

    /// Advances the cursor by `d` seconds.
    ///
    /// # Panics
    ///
    /// If `d` is negative or not finite.
    #[track_caller]
    pub fn wait(&mut self, d: f32) {
        check_duration(d, "wait");
        if d > 0.0 {
            self.starts.push(self.cursor);
        }
        self.cursor += f64::from(d);
        self.refresh_baked();
        self.said_wait(d);
    }

    /// Makes `sound` be heard from the cursor on, which stays where it is.
    ///
    /// The crate `fernim-audio`, or the feature `audio` of `fernim`, has the sounds, and gives a
    /// scene the methods to use them. This is what they are made with.
    #[track_caller]
    pub fn add_audible(&mut self, sound: Arc<dyn Audible>) {
        self.at_line();
        self.said_sound(&*sound);
        self.add_cue(Cue {
            start: self.cursor,
            sound,
        });
    }

    fn add_cue(&mut self, cue: Cue) {
        self.spoken.extend(cue.sound.spoken().into_iter().map(|s| {
            let [from, to] = [s.from, s.to].map(|t| t + cue.start);
            Spoken { from, to, ..s }
        }));
        self.cues.push(cue);
    }

    /// Makes `h` not be heard from `time` on, if a sound was [its own](Recorder::add_audible_of).
    fn silence(&mut self, h: ItemId, time: f64) {
        let Some(&(_, i)) = self.voices.iter().find(|(item, _)| *item == h) else {
            return;
        };
        let Cue { start, sound } = &mut self.cues[i];
        if *start + sound.duration() > time {
            *sound = Arc::new(CutShort::new(sound.clone(), time - *start));
        }
    }

    /// Notes what is said during a part of the scene, for its subtitles. They draw nothing: see
    /// [`Soundtrack::srt`](crate::sound::Soundtrack::srt).
    ///
    /// What a sound [says](Audible::spoken) is noted with the sound.
    pub fn add_spoken(&mut self, spoken: impl IntoIterator<Item = Spoken>) {
        let known = self.spoken.len();
        self.spoken.extend(spoken);
        self.said_spoken(known);
    }

    /// Records `anim` at the cursor, then advances the cursor by its duration.
    ///
    /// Every [`Target`] in `anim` is resolved before anything is recorded, and the
    /// [new items](IntoTarget#new-items) in it are added, hidden. For
    /// this, an animation of yours that wraps others must forward
    /// [`Animation::prepare`]; otherwise their targets are resolved while
    /// recording.
    ///
    /// # Panics
    ///
    /// If a target cannot be resolved, if the duration is invalid, or if the
    /// animation targets the same item twice at overlapping times (an item and
    /// one of its parts count as the same).
    #[track_caller]
    pub fn play(&mut self, mut anim: impl Animation + 'static) {
        self.at_line();
        self.hand_back();
        self.renew_links(None);
        self.redraw_at(self.time(), None);
        let known = self.entries.len();
        self.starting_again.clear();
        self.playing = Some(Location::caller());
        self.quietly(|sc| anim.prepare(sc));
        let d = anim.duration();
        check_duration(d, "play");
        let start = self.cursor;
        if d > 0.0 {
            self.starts.push(start);
        }
        let before = self.said_play(&anim);
        self.quietly(|sc| {
            let mut rec = Recorder::new(sc, start, f64::from(d), known);
            Box::new(anim).record(&mut rec);
            rec.finish();
        });
        self.playing = None;
        self.cursor = start + f64::from(d);
        self.refresh_baked();
        self.said_played(before);
    }

    /// Adds an updater: from the cursor on, `f` adjusts `h` after its recorded
    /// state, at every instant, during `play`s and `wait`s alike.
    ///
    /// `cx.get(other)` evaluates another item at the same time. Active until
    /// [`Scene::clear_updaters`] or the end of the scene.
    ///
    /// **Updaters keep applying on top while `h` is animated**, instead of
    /// being suspended: animations start from the state *without* updaters
    /// ([`Recorder::state`]) and the updaters run after them. Call
    /// [`Scene::clear_updaters`] first to animate the item freely.
    ///
    /// An updater on a part that reads a sibling part or its own item with
    /// `cx.get` is reported as a dependency cycle (parts share their item's evaluation).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.always(dot, move |dot, cx| {
    ///     dot.move_to(RIGHT * cx.value(x));
    /// });
    /// sc.play(x.anim().value(3.0));
    /// assert!((sc.get(dot).center().x - 3.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn always<T: Item>(
        &mut self,
        h: impl IntoTarget<Item = T>,
        f: impl Fn(&mut T, &mut UpdateCx) + Send + Sync + 'static,
    ) {
        self.at_line();
        self.said_code("always", IS_CODE);
        self.hand_back();
        let h = self.resolve(h);
        self.said_always(h);
        let span = (self.time(), None);
        self.push_change(h, span, PatchKind::Updater(h.id), f);
        self.refresh_baked();
    }

    /// Makes `f` change `h`, an item or a part, from an instant until another one or for ever.
    fn push_change<T: Item>(
        &mut self,
        h: Handle<T>,
        (from, until): (f32, Option<f32>),
        kind: PatchKind,
        f: impl Fn(&mut T, &mut UpdateCx) + Send + Sync + 'static,
    ) {
        if let Some(p) = self.timeline.part(h.id) {
            let (root, sel, ops) = (p.root, p.sel.clone(), p.ops);
            let apply: PatchFn<VItem> = Box::new(move |v: &mut VItem, cx: &mut UpdateCx<'_>| {
                let v = (v as &mut dyn Any)
                    .downcast_mut::<T>()
                    .expect("fernim: a part is a VItem");
                f(v, cx);
            });
            let track = self
                .timeline
                .track_mut(root)
                .expect("fernim: part without root");
            (ops.push_patch)(
                track,
                PartPatch {
                    sel,
                    from,
                    until,
                    rate: Rate::default(),
                    kind,
                    apply,
                },
            );
        } else {
            self.timeline.typed_track_mut(h).push_patch(Patch {
                from,
                until,
                rate: Rate::default(),
                kind,
                apply: Box::new(f),
            });
        }
    }

    /// Like [`Scene::always`], but `f` rebuilds the whole item at every instant.
    ///
    /// The redraw keeps applying while the item is animated, so it overrides
    /// the animation; call [`Scene::clear_updaters`] first to animate it freely. A
    /// [`Redraw`](struct@Redraw) is described once and does make way for its animations.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let len = sc.add(ValueTracker(1.0));
    /// let line = sc.add(Line(ORIGIN, RIGHT));
    /// sc.always_redraw(line, move |cx| Line(ORIGIN, RIGHT * cx.value(len)));
    /// sc.play(len.anim().value(3.0));
    /// assert!((sc.get(line).width() - 3.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn always_redraw<T: Item, R: Into<T>>(
        &mut self,
        h: impl IntoTarget<Item = T>,
        f: impl Fn(&mut UpdateCx) -> R + Send + Sync + 'static,
    ) {
        self.always(h, move |state: &mut T, cx: &mut UpdateCx<'_>| {
            *state = f(cx).into();
        });
    }

    /// Stops the updaters added on `h` at the cursor.
    ///
    /// The item stays where its updaters left it: their result at the cursor
    /// becomes its recorded state. Except while it is linked to a system that is
    /// squashed ([`Scene::attach`]): then their result is recorded as if the
    /// system still had its size, and the item may move.
    ///
    /// # Panics
    ///
    /// If `h` cannot be resolved (see [`Scene::resolve`]).
    #[track_caller]
    pub fn clear_updaters(&mut self, h: impl IntoTarget) {
        self.at_line();
        let h = self.resolve(h);
        let t = self.time();
        let (root, _) = self.timeline.resolve(h.id);
        self.hand_back();
        self.renew_links(Some(root));
        self.redraws.retain(|r| r.root() != h.id);
        let baked = {
            let mut ev = Evaluator::current(&self.timeline, t, self.current_states());
            let track = self.timeline.track(root).expect("fernim: missing track");
            let mut s = track.clone_state(self.root_state(root));
            track.patch_any(s.as_mut(), t.into(), &mut ev, PatchFilter::Owner(h.id));
            s
        };
        let track = self
            .timeline
            .track_mut(root)
            .expect("fernim: missing track");
        let had_some = track.close_updaters(h.id, t);
        if had_some {
            self.record_root_state(root, t, baked);
        }
        self.refresh_baked();
        if had_some {
            self.said_cleared(h);
        }
    }

    /// Declares a step-by-step simulation of `h` from the cursor on.
    ///
    /// `f(item, cx, dt)` advances the item by `dt` seconds. It runs in
    /// [`Scene::finish`], after recording, with `dt = 1 / (fps · substeps)`
    /// ([`Scene::substeps`]), until [`Scene::stop_simulation`] or the end of the
    /// scene. The result is stored as one sample per frame (plus the final state
    /// when the simulation stops between frames), interpolated in between, so
    /// the timeline stays deterministic and can be evaluated at any time.
    /// Substeps refine the integration without storing more samples.
    ///
    /// Does not advance the cursor: later `play`s and `wait`s run alongside.
    /// All simulations step together in time; within a step they run in the
    /// order they were declared. `cx.get(other)` returns another simulated item
    /// at the current step (already advanced if declared earlier), and any other
    /// item evaluated at that time, with its updaters.
    ///
    /// While recording, the simulated result is unknown: [`Scene::get`] keeps
    /// returning the state at the start of the simulation, also after
    /// [`Scene::stop_simulation`]. The link of `h` ([`Scene::attach`],
    /// [`Scene::pin`]) and its updaters apply on top of the simulation.
    ///
    /// Items whose updaters read a simulated item are baked against its *start*
    /// state while recording, so [`Scene::get`] and [`Scene::clear_updaters`] on
    /// them, during or after the simulation, use that start state.
    /// [`Scene::clear_updaters`] on the simulated item itself panics until
    /// [`Scene::stop_simulation`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// sc.simulate(x, |x, _cx, dt| x.value += 2.0 * dt);
    /// sc.wait(1.0);
    /// assert_eq!(sc.value(x), 0.0); // not simulated yet
    /// let tl = sc.finish();
    /// assert!((tl.eval_item(x, 0.5).unwrap().value() - 1.0).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If `h` is a part or is already simulated, or `h` comes from a different
    /// scene. Animating or changing `h` (`play`, `set`, `show`, `remove`, …)
    /// while it is simulated panics too; stop the simulation first.
    #[track_caller]
    pub fn simulate<T: Item + Interpolate>(
        &mut self,
        h: Handle<T>,
        f: impl FnMut(&mut T, &mut UpdateCx, f32) + Send + 'static,
    ) -> SimHandle {
        self.at_line();
        self.said_code("simulate", IS_CODE);
        self.timeline.check_handle(h);
        assert!(
            self.timeline.part(h.id).is_none(),
            "fernim: {} is a part; simulate its item instead",
            self.timeline.name_of(h.id)
        );
        let t = self.time();
        assert!(
            !self.is_simulated(h.id, t),
            "fernim: {} is already simulated",
            self.timeline.name_of(h.id)
        );
        self.hand_back();
        self.check_still(h.id);
        self.renew_links(None);
        let init = self.state(h).clone();
        let index = self
            .timeline
            .track(h.id)
            .expect("fernim: missing track")
            .segment_count();
        self.sims.push(SimEntry {
            root: h.id,
            from: self.cursor,
            until: None,
            index,
            hidden: !self.root_entry(h.id).1,
            init: Box::new(init.clone()),
            run: Box::new(Sim::new(init, f)),
        });
        SimHandle {
            scene: self.timeline.scene_id(),
            index: self.sims.len() - 1,
        }
    }

    /// Stops simulation `s` at the cursor; the item keeps its last simulated state.
    ///
    /// Recording never sees simulated values, so an animation recorded after
    /// stopping starts from the state the item had when the simulation began.
    ///
    /// # Panics
    ///
    /// If `s` was already stopped, also by a [`Clear`](struct@crate::anim::Clear), or comes
    /// from a different scene.
    #[track_caller]
    pub fn stop_simulation(&mut self, s: SimHandle) {
        assert!(
            s.scene == self.timeline.scene_id(),
            "fernim: simulation {s:?} belongs to another scene"
        );
        let sim = &self.sims[s.index];
        assert!(
            sim.until.is_none(),
            "fernim: simulation of {} already stopped",
            self.timeline.name_of(sim.root)
        );
        self.sims[s.index].until = Some(self.cursor);
    }

    /// Splits each frame into `n` simulation steps (default `1`), for every
    /// simulation in the scene. A [`Trace`](struct@crate::anim::Trace) gets a point for each one, so
    /// it is smoother.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.substeps(10); // dt = 1 / 600 s at 60 fps
    /// ```
    ///
    /// # Panics
    ///
    /// If `n` is `0`.
    #[track_caller]
    pub fn substeps(&mut self, n: u32) {
        assert!(n >= 1, "fernim: substeps must be at least 1");
        self.substeps = n;
    }

    /// Names `h` for error messages. The default is its type and how many items and
    /// parts there were before it, e.g. `"VItem#3"`, and `"Camera"` for the camera.
    ///
    /// # Panics
    ///
    /// If `h` is a part (parts are named after their item, e.g. `"VItem#0[1]"`).
    #[track_caller]
    pub fn name<T>(&mut self, h: Handle<T>, name: &str) {
        self.timeline.check_handle(h);
        assert!(
            self.timeline.part(h.id).is_none(),
            "fernim: {} is a part; name its item instead",
            self.timeline.name_of(h.id)
        );
        if let Some(track) = self.timeline.track_mut(h.id) {
            track.set_name(name.to_owned());
        }
        self.said_name(h.id, name);
    }

    /// Ends recording and returns the timeline; its duration is the cursor.
    ///
    /// Runs the simulations declared with [`Scene::simulate`] first.
    pub fn finish(mut self) -> Timeline {
        self.timeline.set_duration(self.cursor);
        self.timeline.set_cuts(&self.starts);
        self.timeline.set_slides(std::mem::take(&mut self.slides));
        let (cues, spoken) = (&mut self.cues, &mut self.spoken);
        (self.timeline).set_soundtrack(std::mem::take(cues), std::mem::take(spoken));
        self.run_simulations();
        for trace in self.traces {
            trace.finish(&mut self.timeline);
        }
        for look in self.looks {
            look.finish(&mut self.timeline);
        }
        self.timeline
    }

    /// Pass 2: steps every simulation together in time (at equal times, in
    /// declaration order) and records their samples as `Sampled` segments. The traces are
    /// sampled on the way, and what has to be seen at one instant is read then.
    fn run_simulations(&mut self) {
        if self.sims.is_empty() && self.traces.is_empty() && self.looks.is_empty() {
            return;
        }
        let substeps = self.substeps as usize;
        let frame = 1.0 / f64::from(self.config.fps);
        let step = frame / f64::from(self.substeps);
        let end = self.cursor;
        let mut sims = std::mem::take(&mut self.sims);
        let counts: Vec<usize> = sims
            .iter()
            .map(|s| step_count(s.until.unwrap_or(end).max(s.from) - s.from, step))
            .collect();
        let mut states: Vec<State> = sims
            .iter()
            .map(|s| {
                let tr = self.timeline.track(s.root).expect("fernim: missing track");
                tr.clone_state(s.init.as_ref())
            })
            .collect();
        // those of a step before
        let mut before: Vec<Option<State>> = sims.iter().map(|_| None).collect();
        let mut done = vec![0usize; sims.len()];
        let froms: Vec<f64> = sims.iter().map(|s| s.from).collect();
        let time = |i: usize, k: usize| froms[i] + k as f64 * step;
        // Not in the tracks yet. A simulation goes on after it is stopped, up to the end of
        // its last step, unless something else starts: that is another change.
        let changes = sims
            .iter()
            .zip(&counts)
            .flat_map(|(s, n)| [s.from, s.from + *n as f64 * step].map(|t| t as f32));
        let others = froms.iter().zip(&counts).filter(|(from, _)| {
            let k = *from / step;
            (k - k.round()).abs() > STEP_EPS / 2.0
        });
        let others = others.flat_map(|(from, n)| (0..=*n).map(move |k| from + k as f64 * step));
        let times = self.sample_times(changes, others.map(|t| t as f32));
        let mut times = times.into_iter().peekable();
        let mut traces = std::mem::take(&mut self.traces);
        let mut looks = std::mem::take(&mut self.looks);
        loop {
            let next = (0..sims.len())
                .filter(|&i| done[i] < counts[i])
                .min_by(|&i, &j| {
                    time(i, done[i])
                        .total_cmp(&time(j, done[j]))
                        .then(i.cmp(&j))
                });
            // The steps that start before each of these instants are done and the rest are
            // not, so it is in the last step of each simulation, or after its end. An instant
            // that is that of a step may be a little later, rounded.
            let until = next.map_or(f64::INFINITY, |i| time(i, done[i]) + STEP_EPS * step);
            // the states as they are shown at `t`, between those before and after the step
            let see = |t: f32, read: &mut dyn FnMut(&mut Evaluator)| {
                let part = |i: usize| 1.0 - (time(i, done[i]) - f64::from(t)) / step;
                let on: Vec<usize> = (0..sims.len())
                    .filter(|&i| self.sim_is_shown(&sims[i], t))
                    .collect();
                let between = |&i: &usize| {
                    let x = part(i);
                    let before = before[i].as_ref()?.as_ref();
                    let is_inside = x > STEP_EPS && x < 1.0 - STEP_EPS;
                    is_inside.then(|| sims[i].run.between(before, states[i].as_ref(), x as f32))
                };
                let between: Vec<Option<State>> = on.iter().map(between).collect();
                let mut overlay = Vec::with_capacity(on.len());
                for (&i, between) in on.iter().zip(&between) {
                    let state = match (between, &before[i]) {
                        (Some(state), _) => state,
                        (None, Some(before)) if part(i) < 0.5 => before,
                        _ => &states[i],
                    };
                    overlay.push((sims[i].root, state.as_ref()));
                }
                read(&mut Evaluator::overlay(&self.timeline, t, overlay));
            };
            while let Some(t) = times.next_if(|t| f64::from(*t) <= until) {
                see(t, &mut |ev| {
                    for trace in &mut traces {
                        trace.sample(ev, &see);
                    }
                    for look in &mut looks {
                        look.sample(ev);
                    }
                });
            }
            let Some(i) = next else { break };
            let t = time(i, done[i]);
            let new = {
                let overlay = (0..sims.len())
                    .filter(|&j| self.sim_overrides(&sims[j], t))
                    .map(|j| (sims[j].root, states[j].as_ref()))
                    .collect();
                let mut ev = Evaluator::overlay(&self.timeline, t as f32, overlay);
                let t_local = (t - froms[i]) as f32;
                let state = states[i].as_ref();
                // only samples on the frame grid and the final one are kept
                let k = done[i] + 1;
                let keep = k.is_multiple_of(substeps) || k == counts[i];
                sims[i]
                    .run
                    .step(state, t as f32, t_local, step as f32, keep, &mut ev)
            };
            before[i] = Some(std::mem::replace(&mut states[i], new));
            done[i] += 1;
        }
        self.traces = traces;
        self.looks = looks;
        // in reverse order: a later simulation of the same item has an index >=
        while let Some(s) = sims.pop() {
            let end = counts[sims.len()] as f64 * step;
            let track = self
                .timeline
                .track_mut(s.root)
                .expect("fernim: missing track");
            s.run
                .insert_into(track, s.index, s.from as f32, frame, end, s.hidden);
        }
    }

    /// In pass 2, at `t`, the state of `s` replaces the recorded one: from its start,
    /// and after it stops, until the track records something new.
    fn sim_overrides(&self, s: &SimEntry, t: f64) -> bool {
        if t < s.from {
            return false;
        }
        s.until.is_none_or(|u| t < u) || self.is_last(s, t as f32)
    }

    /// Like [`sim_overrides`](Self::sim_overrides), but with `t` and the times of `s` rounded
    /// as those of the segments, so it is what a frame at `t` shows.
    fn sim_is_shown(&self, s: &SimEntry, t: f32) -> bool {
        s.covers(t) || t >= s.from as f32 && self.is_last(s, t)
    }

    /// Whether the item of `s` has no new state between the end of `s` and `t`. Being
    /// hidden is not one.
    fn is_last(&self, s: &SimEntry, t: f32) -> bool {
        let track = self.timeline.track(s.root).expect("fernim: missing track");
        let until = s.until.map_or(f32::INFINITY, |u| u as f32);
        track.state_from_at(t).is_none_or(|f| f < until)
    }

    // ---- internal: used by Scene and by Recorder ----

    fn register<T: Item>(&mut self, mut item: T, name: String) -> Handle<T> {
        item.place_in(self.frame());
        settle(&mut item);
        let id: ItemId = self.timeline.push_track(Box::new(Track::<T>::new(name)));
        self.entries.push(Entry {
            kind: Kind::Root {
                state: Box::new(item),
                visible: false,
                ops: None,
                link: None,
                #[cfg(feature = "files")]
                reads: live::Reads::of::<T>(),
            },
            baked: None,
        });
        Handle::new(id, self.timeline.scene_id())
    }

    fn root_entry(&self, root: ItemId) -> (&(dyn Any + Send + Sync), bool, Option<PartOps>) {
        match &self.entries[root.0 as usize].kind {
            Kind::Root {
                state,
                visible,
                ops,
                ..
            } => (state.as_ref(), *visible, *ops),
            Kind::Part { .. } => unreachable!("fernim: a part is not a root"),
        }
    }

    fn root_state(&self, root: ItemId) -> &(dyn Any + Send + Sync) {
        self.root_entry(root).0
    }

    fn root_ops(&self, root: ItemId) -> Option<PartOps> {
        self.root_entry(root).2
    }

    /// Current states by `ItemId`, for an `Evaluator::current`.
    fn current_states(&self) -> Vec<Option<&(dyn Any + Send + Sync)>> {
        self.entries
            .iter()
            .map(|e| match &e.kind {
                Kind::Root { state, .. } => Some(state.as_ref()),
                Kind::Part { .. } => None,
            })
            .collect()
    }

    /// Current state of `id` (root or part); `baked` uses the state with updaters.
    fn lookup(&self, id: ItemId, baked: bool) -> &dyn Any {
        let (root, sel) = self.timeline.resolve(id);
        let e = &self.entries[root.0 as usize];
        let base = self.root_state(root);
        let use_baked = baked && e.baked.is_some();
        let s: &dyn Any = match (&e.baked, use_baked) {
            (Some(b), true) => b.as_ref(),
            _ => base,
        };
        if self.timeline.part(id).is_none() {
            return s;
        }
        let found = match (&self.entries[id.0 as usize].kind, sel) {
            (Kind::Part { group: Some(g), .. }, _) => {
                if use_baked { &g.baked } else { &g.state }.as_ref()
            }
            (_, Sel::One(path)) => {
                let ops = self.root_ops(root).expect("fernim: part without ops");
                (ops.root)(s).and_then(|v| subtree(v, path))
            }
            (_, Sel::Many(_)) => unreachable!("fernim: a part of several paths has a group"),
        };
        match found {
            Some(v) => v,
            None => panic!("fernim: {} has no part {sel}", self.timeline.name_of(root)),
        }
    }

    /// Rebuilds the groups of the several-path parts of `root` (of every root with
    /// `None`), from the root's current state and from its baked state.
    fn refresh_groups(&mut self, root: Option<ItemId>) {
        for i in 0..self.entries.len() {
            let id = ItemId(i as u32);
            let Some(p) = self.timeline.part(id) else {
                continue;
            };
            if !matches!(p.sel, Sel::Many(_)) || root.is_some_and(|r| r != p.root) {
                continue;
            }
            let view = |s: &(dyn Any + Send + Sync)| {
                (p.ops.root)(s)
                    .and_then(|v| p.sel.view(v))
                    .map(std::borrow::Cow::into_owned)
            };
            let state = view(self.root_state(p.root));
            let baked = self.entries[p.root.0 as usize]
                .baked
                .as_deref()
                .and_then(view);
            if let Kind::Part { group: Some(g), .. } = &mut self.entries[i].kind {
                **g = GroupView { state, baked };
            }
        }
    }

    /// Recomputes the baked state of each root with a link or updaters active at the cursor.
    ///
    /// A cycle between them doesn't panic here: the state without them is used and
    /// `Timeline::frame_at` reports it.
    ///
    /// If an animation is adding an item, it waits until the end of the `play`: before that,
    /// the states are of different instants.
    fn refresh_baked(&mut self) {
        if self.in_animation {
            return;
        }
        let t = self.time();
        for e in &mut self.entries {
            e.baked = None;
        }
        let ids: Vec<ItemId> = (0..self.entries.len())
            .map(|i| ItemId(i as u32))
            .filter(|&id| {
                self.timeline
                    .track(id)
                    .is_some_and(|tr| tr.has_live_patches_at(t))
            })
            .collect();
        if ids.is_empty() {
            self.refresh_groups(None);
            return;
        }
        let baked: Vec<_> = {
            let mut ev = Evaluator::current(&self.timeline, t, self.current_states());
            for &id in &ids {
                ev.compute(id);
            }
            ids.iter()
                .filter_map(|&id| ev.take(id).map(|b| (id, b)))
                .collect()
        };
        for (id, b) in baked {
            self.entries[id.0 as usize].baked = Some(b);
        }
        self.refresh_groups(None);
    }

    /// Current state of `h` (without its link or updaters). Panics if `h` belongs to another scene.
    #[doc(hidden)]
    pub fn state<T: Item>(&self, h: Handle<T>) -> &T {
        self.timeline.check_handle(h);
        self.lookup(h.id, false)
            .downcast_ref::<T>()
            .expect("fernim: handle does not match its item type")
    }

    /// Whether `h` is shown, as far as it is recorded: see [`Recorder::is_shown`].
    pub(crate) fn is_shown<T>(&self, h: Handle<T>) -> bool {
        self.timeline.check_handle(h);
        let (root, sel) = self.timeline.resolve(h.id);
        let removed = |(i, e): (usize, &Entry)| match e.kind {
            Kind::Part { visible: false, .. } => self.timeline.part(ItemId(i as u32)),
            _ => None,
        };
        let removed: Vec<&Sel> = (self.entries.iter().enumerate())
            .filter_map(removed)
            .filter(|p| p.root == root)
            .map(|p| &p.sel)
            .collect();
        let (state, visible, ops) = self.root_entry(root);
        let item = ops.and_then(|ops| (ops.root)(state));
        // without ops there are no parts, so it is the whole item
        let exists = |path: &[usize]| item.is_none_or(|v| subtree(v, path).is_some());
        let is_left =
            |path: &Vec<usize>| exists(path) && !removed.iter().any(|sel| sel.covers(path));
        visible && sel.paths().iter().any(is_left)
    }

    /// Whether `h` is a handle from `Handle::parts`.
    pub(crate) fn is_several_parts<T>(&self, h: Handle<T>) -> bool {
        self.timeline.check_handle(h);
        matches!(self.timeline.resolve(h.id).1, Sel::Many(_))
    }

    /// The placement that each piece of `h` inherits: one, unless it is a handle from
    /// `Handle::parts`. It is that of what is recorded or, with a time, of where the
    /// link of its item has it then.
    pub(crate) fn placed_above<T>(&self, h: Handle<T>, t: Option<f32>) -> Vec<Placed> {
        let above = self.timeline.part(h.id).and_then(|p| {
            let linked = t.and_then(|t| self.linked_root(p.root, t));
            let root = match &linked {
                Some(root) => root,
                None => (p.ops.root)(self.root_state(p.root))?,
            };
            let above: Vec<_> = p.sel.placed(root).into_iter().map(|(_, a)| a).collect();
            (!above.is_empty()).then_some(above)
        });
        above.unwrap_or_else(|| vec![Placed::World])
    }

    /// Name of `h` for messages.
    #[doc(hidden)]
    pub fn item_name<T>(&self, h: Handle<T>) -> String {
        self.timeline.check_handle(h);
        self.timeline.name_of(h.id)
    }

    /// `(root, paths)` of `h`; a top-level item is `[[]]`.
    pub(crate) fn root_and_paths<T>(&self, h: Handle<T>) -> (ItemId, Vec<Vec<usize>>) {
        let (root, sel) = self.timeline.resolve(h.id);
        (root, sel.paths().to_vec())
    }

    /// Whether a simulation drives `root` at `t`.
    fn is_simulated(&self, root: ItemId, t: f32) -> bool {
        self.sims.iter().any(|s| s.root == root && s.covers(t))
    }

    /// The line of the `play` that is being recorded, to end a message with it.
    fn where_played(&self) -> String {
        let at = self.playing.map(|at| format!(" (in the `play` of {at})"));
        at.unwrap_or_default()
    }

    /// Panics if `t` is before the last recorded segment of `root`, or if
    /// `root` is simulated at `t`.
    #[track_caller]
    fn check_order(&self, root: ItemId, t: f32) {
        let track = self.timeline.track(root).expect("fernim: missing track");
        assert!(
            !self.is_simulated(root, t),
            "fernim: cannot animate or change {} at {t}s while it is simulated; call \
             stop_simulation first{}",
            track.name(),
            self.where_played()
        );
        if let Some(last) = track.last_from() {
            assert!(
                last <= t,
                "fernim: {} recorded at {t}s, before a previously recorded segment ending at \
                 {last}s; reorder so earlier-starting animations come first, or split into \
                 separate plays{}",
                track.name(),
                self.where_played()
            );
        }
    }

    /// Records from `t` on `state`, that of `root` with part `id` as `sub`. With
    /// [`Slot::AmongEnds`], what is recorded after `t` gets `sub` too.
    #[track_caller]
    fn push_part_hold(&mut self, id: ItemId, t: f32, state: State, sub: VItem, slot: Slot) {
        let (root, sel) = self.timeline.resolve(id);
        let sel = sel.clone();
        let track = self.timeline.track(root).expect("fernim: missing track");
        let is_last = track.last_from().is_none_or(|last| last <= t);
        if is_last || slot == Slot::Last || self.is_simulated(root, t) {
            return self.push_hold(root, t, state);
        }
        let ops = self.root_ops(root).expect("fernim: part without ops");
        let mut here = track.latent_any(t.into()).expect("fernim: no state");
        let write = |state: &mut dyn Any| {
            (ops.write)(state, &sel, sub.clone());
            settle(state);
        };
        write(here.as_mut());
        let track = self.timeline.track_mut(root);
        let track = track.expect("fernim: missing track");
        for later in track.holds_after(t) {
            write(later);
        }
        track.insert_hold_any(t, here);
    }

    #[track_caller]
    fn push_hold(&mut self, root: ItemId, t: f32, state: State) {
        self.check_order(root, t);
        if let Some(tr) = self.timeline.track_mut(root) {
            tr.push_hold_any(t, state);
        }
    }

    #[track_caller]
    fn push_hidden(&mut self, root: ItemId, t: f32) {
        self.check_order(root, t);
        if let Some(tr) = self.timeline.track_mut(root) {
            tr.push_hidden(t);
        }
    }

    /// Replaces the root's state, and its visibility with `Some`.
    ///
    /// The baked state is dropped until the next `refresh_baked`: a lookup that runs
    /// while recording must not read the one from before the `play`.
    ///
    /// Returns the state that it had.
    fn set_root(&mut self, root: ItemId, new: State, vis: Option<bool>) -> State {
        let entry = &mut self.entries[root.0 as usize];
        entry.baked = None;
        let Kind::Root { state, visible, .. } = &mut entry.kind else {
            unreachable!("fernim: a part is not a root");
        };
        let old = std::mem::replace(state, new);
        if let Some(v) = vis {
            *visible = v;
        }
        self.refresh_groups(Some(root));
        old
    }

    /// Sets the root's state at `t`: `Hold`, followed by `Hidden` if it is hidden.
    /// Returns the state that it had.
    #[track_caller]
    fn record_root_state(&mut self, root: ItemId, t: f32, state: State) -> State {
        self.record_state(root, t, state, None)
    }

    /// [`record_root_state`](Self::record_root_state), or only what changes in a `part`.
    #[track_caller]
    fn record_state(
        &mut self,
        root: ItemId,
        t: f32,
        mut state: State,
        part: Option<(ItemId, VItem, Slot)>,
    ) -> State {
        settle(state.as_mut());
        let track = self.timeline.track(root).expect("fernim: missing track");
        let copy = track.clone_state(state.as_ref());
        let visible = self.root_entry(root).1;
        match part {
            Some((id, sub, slot)) => self.push_part_hold(id, t, copy, sub, slot),
            None => self.push_hold(root, t, copy),
        }
        if !visible {
            self.push_hidden(root, t);
        }
        self.set_root(root, state, None)
    }

    /// A copy of the root's current state with part `id` replaced by `sub`
    /// (see `Sel::write` for a several-path part whose new state has another
    /// number of children).
    ///
    /// Panics if one of the part's paths no longer exists.
    fn with_part(&self, id: ItemId, sub: VItem) -> State {
        let (root, sel) = self.timeline.resolve(id);
        let track = self.timeline.track(root).expect("fernim: missing track");
        let mut st = track.clone_state(self.root_state(root));
        let ops = self.root_ops(root).expect("fernim: part without ops");
        let written = (ops.write)(st.as_mut(), sel, sub);
        assert!(
            written,
            "fernim: {} has no part {sel}",
            self.timeline.name_of(root)
        );
        st
    }

    fn part_entry(&mut self, id: ItemId) -> (&mut bool, &mut Option<usize>) {
        match &mut self.entries[id.0 as usize].kind {
            Kind::Part { visible, mask, .. } => (visible, mask),
            Kind::Root { .. } => unreachable!("fernim: not a part"),
        }
    }

    /// Makes part `id` visible from `t` on (closes its mask).
    fn unmask(&mut self, id: ItemId, t: f32) {
        self.timeline.mark_shown(id, t);
        let (root, _) = self.timeline.resolve(id);
        let (visible, mask) = self.part_entry(id);
        *visible = true;
        if let Some(i) = mask.take()
            && let Some(tr) = self.timeline.track_mut(root)
        {
            tr.close_patch(i, t);
        }
    }

    /// Sets the current state at `t`; on a hidden item records `Hold` + `Hidden`.
    /// Returns the state that the root had.
    #[track_caller]
    pub(crate) fn set_state_at<T: Item>(
        &mut self,
        h: Handle<T>,
        t: f32,
        mut state: T,
        slot: Slot,
    ) -> State {
        self.timeline.check_handle(h);
        state.place_in(self.frame());
        let (root, _) = self.timeline.resolve(h.id);
        if self.timeline.part(h.id).is_some() {
            let sub = into_vitem(state);
            let st = self.with_part(h.id, sub.clone());
            self.record_state(root, t, st, Some((h.id, sub, slot)))
        } else {
            self.record_root_state(root, t, Box::new(state))
        }
    }

    /// Visible from `t` on, in the current state.
    #[track_caller]
    pub(crate) fn show_at<T: Item>(&mut self, h: Handle<T>, t: f32) {
        self.timeline.check_handle(h);
        if self.timeline.part(h.id).is_some() {
            self.unmask(h.id, t);
            return;
        }
        let state = self.state(h).clone();
        self.push_hold(h.id, t, Box::new(state));
        self.set_root_visible(h.id, true);
        self.timeline.mark_shown(h.id, t);
    }

    fn set_root_visible(&mut self, root: ItemId, v: bool) {
        if let Kind::Root { visible, .. } = &mut self.entries[root.0 as usize].kind {
            *visible = v;
        }
    }

    /// Hidden from `t` on; the current state is kept. A part gets masked.
    #[track_caller]
    pub(crate) fn hide_at<T: Item>(&mut self, h: Handle<T>, t: f32) {
        self.timeline.check_handle(h);
        let Some(p) = self.timeline.part(h.id) else {
            self.push_hidden(h.id, t);
            self.set_root_visible(h.id, false);
            return;
        };
        let (root, sel, ops) = (p.root, p.sel.clone(), p.ops);
        if !*self.part_entry(h.id).0 {
            return;
        }
        let track = self
            .timeline
            .track_mut(root)
            .expect("fernim: missing track");
        let i = (ops.push_patch)(track, PartPatch::mask(sel, t));
        let (visible, mask) = self.part_entry(h.id);
        *visible = false;
        *mask = Some(i);
    }

    /// Whether the top-level item `root` is of those that draw something, although what is
    /// recorded of it may have nothing to see yet. With its updaters, if they are known.
    fn draws(&self, root: ItemId) -> bool {
        let track = self.timeline.track(root).expect("fernim: missing track");
        let baked = self.entries[root.0 as usize].baked.as_deref();
        let mut out = RenderList::default();
        for state in [Some(self.root_state(root)), baked].into_iter().flatten() {
            track.render_any(state, &mut out);
        }
        !out.items().is_empty()
    }

    /// Fades what `root` draws over `[from, to)`, and hides it at `to`. Its state stays as it
    /// is, and its simulation, if it has one, ends there.
    fn clear_at(&mut self, root: ItemId, (from, to): (f64, f64), rate: Rate) {
        let running = |s: &&mut SimEntry| s.root == root && s.until.is_none();
        for sim in self.sims.iter_mut().filter(running) {
            sim.until = Some(to);
        }
        let (from, to) = (from as f32, to as f32);
        self.push_hidden(root, to);
        self.set_root_visible(root, false);
        if let Some(track) = self.timeline.track_mut(root) {
            track.push_fade(Fade { from, to, rate });
        }
    }

    /// Records `Anim` over `[from, to)` and a `Hold` of the final state at `to`; the item ends up visible.
    ///
    /// On a part: a `Hold` of the root at `from` with the final part, and a patch
    /// over `[from, to)` that replaces the part with `eval(alpha)`.
    ///
    /// Returns the state that the root had.
    #[track_caller]
    pub(crate) fn animate_at<T: Item>(
        &mut self,
        h: Handle<T>,
        (from, to): (f32, f32),
        rate: Rate,
        eval: Box<dyn Eval<T>>,
        slot: Slot,
    ) -> State {
        self.timeline.check_handle(h);
        let frame = self.frame();
        // it may be on its way to an item that has never been in the scene
        let eval: Box<dyn Eval<T>> = Box::new(move |a: f32| {
            let mut state = eval.eval(a);
            state.place_in(frame);
            state
        });
        if self.timeline.part(h.id).is_some() {
            let eval: Box<dyn Eval<VItem>> = Box::new(move |a: f32| into_vitem(eval.eval(a)));
            return self.animate_part_at(h.id, (from, to), rate, eval, slot);
        }
        // the same state the Anim gives at local = 1, so there is no jump at `to`
        let mut end = eval.eval(rate.apply(1.0));
        settle(&mut end);
        self.check_order(h.id, from);
        self.pause_redraw(h.id, from, to);
        let track = self.timeline.typed_track_mut(h);
        track.push_segment(Segment::Anim {
            from,
            to,
            rate,
            eval,
        });
        self.push_hold(h.id, to, Box::new(end.clone()));
        self.timeline.mark_shown(h.id, from);
        self.set_root(h.id, Box::new(end), Some(true))
    }

    #[track_caller]
    fn animate_part_at(
        &mut self,
        id: ItemId,
        (from, to): (f32, f32),
        rate: Rate,
        eval: Box<dyn Eval<VItem>>,
        slot: Slot,
    ) -> State {
        let (root, sel) = self.timeline.resolve(id);
        let sel = sel.clone();
        let ops = self.root_ops(root).expect("fernim: part without ops");
        // animating a hidden part shows it again (as with items);
        // if the root is hidden, the Hold shows all of it
        self.unmask(id, from);
        let end = eval.eval(rate.apply(1.0));
        let mut st = self.with_part(id, end.clone());
        settle(st.as_mut());
        let track = self.timeline.track(root).expect("fernim: missing track");
        let copy = track.clone_state(st.as_ref());
        self.pause_redraw(root, from, to);
        // Hold at `from` (not at `to`): disjoint parts in parallel stay in time order
        self.push_part_hold(id, from, copy, end, slot);
        let old = self.set_root(root, st, Some(true));
        self.timeline.mark_shown(root, from);
        let track = self
            .timeline
            .track_mut(root)
            .expect("fernim: missing track");
        (ops.push_patch)(
            track,
            PartPatch {
                sel,
                from,
                until: Some(to),
                rate,
                kind: PatchKind::Anim,
                apply: Box::new(move |v: &mut VItem, cx: &mut UpdateCx<'_>| {
                    *v = eval.eval(cx.alpha());
                }),
            },
        );
        old
    }
}

/// Makes all the children of a `VItem` count in the paths to its parts, also those
/// that stood for points. Nobody can see which those are, and `==` does not tell them
/// apart, so a path to a part of what is recorded has to lead to the child that has that
/// index in `children`.
///
/// Other types keep the difference: a text or an SVG finds its own pieces by their index
/// without counting the two.
fn settle(state: &mut dyn Any) {
    if let Some(v) = state.downcast_mut::<VItem>() {
        for_family_mut(v, &mut |v| v.stand_in = false);
    }
}

/// `T` is `VItem` (a part handle); converts it without knowing the type statically.
fn into_vitem<T: 'static>(x: T) -> VItem {
    *(Box::new(x) as Box<dyn Any>)
        .downcast::<VItem>()
        .expect("fernim: a part is a VItem")
}

/// An instant nearer than this part of a step to one of its ends counts as that end.
const STEP_EPS: f64 = 1e-3;

/// Steps of `step` covering `d` seconds: `ceil(d/step)`, tolerant to rounding.
fn step_count(d: f64, step: f64) -> usize {
    let n = d / step;
    let r = n.round();
    (if (n - r).abs() < 1e-6 { r } else { n.ceil() }) as usize
}

/// Panics if `d` is negative or not finite.
#[track_caller]
pub(crate) fn check_duration(d: f32, what: &str) {
    assert!(
        d.is_finite() && d >= 0.0,
        "fernim: invalid duration {d} in {what}"
    );
}

/// `fernim_core::item::vitem::VItem` → `VItem`; also inside generics.
pub(crate) fn short_type_name<T: ?Sized>() -> String {
    let full = std::any::type_name::<T>();
    let mut out = String::new();
    let mut path = String::new();
    for c in full.chars() {
        if c.is_alphanumeric() || c == '_' || c == ':' {
            path.push(c);
        } else {
            out.push_str(path.rsplit("::").next().unwrap_or(""));
            path.clear();
            out.push(c);
        }
    }
    out.push_str(path.rsplit("::").next().unwrap_or(""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{VItem, ValueTracker};

    struct Wrap<A>(A);

    #[test]
    fn short_names() {
        assert_eq!(short_type_name::<VItem>(), "VItem");
        assert_eq!(short_type_name::<ValueTracker>(), "ValueTracker");
        assert_eq!(short_type_name::<Wrap<Vec<VItem>>>(), "Wrap<Vec<VItem>>");
    }

    #[test]
    fn default_names_use_add_index() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.add(ValueTracker::new(0.0));
        let h = sc.add(VItem::empty());
        assert_eq!(sc.item_name(h), "VItem#1");
        sc.name(h, "dot");
        assert_eq!(sc.item_name(h), "dot");
    }

    fn sampled_lens(tl: &Timeline, h: Handle<ValueTracker>) -> Vec<usize> {
        tl.track(h.id)
            .unwrap()
            .as_any()
            .downcast_ref::<Track<ValueTracker>>()
            .unwrap()
            .sampled_lens()
    }

    #[test]
    fn simulation_stores_only_frame_samples() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.substeps(10);
        let x = sc.add(ValueTracker::new(0.0));
        sc.simulate(x, |x, _cx, dt| x.value += dt);
        sc.wait(10.0);
        let tl = sc.finish();
        // 600 frames plus the initial state, not 6000 substeps
        assert_eq!(sampled_lens(&tl, x), vec![601]);
        for t in [0.0, 0.0125, 2.5, 9.99, 10.0, 11.0] {
            let v = tl.eval_item(x, t).unwrap().value();
            assert!((v - t.min(10.0)).abs() < 1e-3, "t = {t}: {v}");
        }
    }

    #[test]
    fn simulation_keeps_off_grid_final_sample() {
        let mut sc = Scene::new(SceneConfig::default());
        sc.substeps(10);
        let x = sc.add(ValueTracker::new(0.0));
        let s = sc.simulate(x, |x, _cx, dt| x.value += dt);
        sc.wait(0.105); // 63 substeps: 6 frames + 3 substeps
        sc.stop_simulation(s);
        sc.wait(1.0);
        let tl = sc.finish();
        assert_eq!(sampled_lens(&tl, x), vec![8]);
        let v = |t: f32| tl.eval_item(x, t).unwrap().value();
        assert!((v(0.104) - 0.104).abs() < 1e-4, "{}", v(0.104));
        assert!((v(0.5) - 0.105).abs() < 1e-4, "{}", v(0.5));
    }

    #[test]
    #[should_panic(
        expected = "fernim: VItem#0 recorded at 0.5s, before a previously recorded segment ending at 1s"
    )]
    fn out_of_order_segment_panics() {
        let mut sc = Scene::new(SceneConfig::default());
        let h = sc.add(VItem::empty());
        sc.wait(1.0);
        sc.show(h);
        sc.hide_at(h, 0.5);
    }
}
