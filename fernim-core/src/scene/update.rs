//! Updaters: functions of time that adjust an item on top of its recorded state.

use std::any::Any;

use super::{Camera, FrameRect, Spot};
use crate::coords::{CoordMap, Place, PlaceKind, SystemRef};
use crate::item::{HasValue, Interpolate, Item, Placed, VItem, Visual};
use crate::math::color::Color;
use crate::timeline::track::{AnyTrack, PartOps, Segment, Track};
use crate::timeline::{Handle, ItemId, Moment, SceneId};
use glam::Vec3;

/// Where the states read by `UpdateCx::get` come from.
///
/// Implementations: the timeline's evaluator (rendering, with memo, stack and deferred
/// error) and the recording's (the scene's current states).
pub(crate) trait ItemSource {
    /// State of `id` (root or part) at the source's time, ignoring visibility.
    /// `None` if it has no state (e.g. a part whose path no longer exists).
    fn read(&mut self, id: ItemId) -> Option<&dyn Any>;
    /// As `read`, for what goes with `id`: if it has turned into another item, its state when
    /// it was last seen.
    fn read_last_seen(&mut self, id: ItemId) -> Option<&dyn Any>;
    /// Where the center of `id` is, for its trace, and its placement. `ops` are those of the
    /// root, if `id` is one.
    fn read_spot(&mut self, id: ItemId, ops: PartOps) -> Spot;
    /// The center of `id` and its placement, for what follows it. `None` if it has no
    /// points. `ops` are those of the root, if `id` is one.
    fn read_center(&mut self, id: ItemId, ops: PartOps) -> Option<(Vec3, Placed)>;
    /// The members of the family of `id`, each with its placement and without its children
    /// and its style. `ops` are those of the root, if `id` is one.
    fn read_family(&mut self, id: ItemId, ops: PartOps) -> Vec<(VItem, Placed)>;
    /// The camera of the scene.
    fn read_camera(&mut self) -> Camera;
    /// Whether the top-level item `root` is shown.
    fn is_shown(&self, root: ItemId) -> bool;
    /// The background of the video.
    fn background(&self) -> Color;
    /// The frame of the video.
    fn frame(&self) -> FrameRect;
    /// The scene that owns the valid handles.
    fn scene(&self) -> SceneId;
    /// Name for messages.
    fn name(&self, id: ItemId) -> String;
}

/// What an updater sees: the time and the other items at that time.
///
/// Updaters are closures `|item, cx| …` passed to
/// [`Scene::always`](crate::scene::Scene::always); you never need to write
/// this type. [`UpdateCx::get`] evaluates another item at the same `t`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let tracker = sc.add(ValueTracker(0.0));
/// let dot = sc.add(Dot(ORIGIN));
/// sc.always(dot, move |dot, cx| {
///     dot.move_to(RIGHT * cx.value(tracker));
/// });
/// sc.play(tracker.anim().value(4.0).rate(linear));
/// let tl = sc.finish();
/// assert!((tl.eval_item(dot, 0.5).unwrap().center().x - 2.0).abs() < 1e-4);
/// ```
pub struct UpdateCx<'a> {
    at: Moment,
    t_local: f32,
    alpha: f32,
    src: &'a mut dyn ItemSource,
}

impl<'a> UpdateCx<'a> {
    pub(crate) fn new(
        at: impl Into<Moment>,
        t_local: f32,
        alpha: f32,
        src: &'a mut dyn ItemSource,
    ) -> Self {
        Self {
            at: at.into(),
            t_local,
            alpha,
            src,
        }
    }

    /// Scene time, in seconds.
    pub fn t(&self) -> f32 {
        self.at.t
    }

    /// The instant, or whether it is just before it.
    pub(crate) fn moment(&self) -> Moment {
        self.at
    }

    /// Seconds since this updater was added.
    pub fn t_local(&self) -> f32 {
        self.t_local
    }

    /// Eased progress of a bounded patch (part animations).
    pub(crate) fn alpha(&self) -> f32 {
        self.alpha
    }

    /// Where the coordinates of `system` are at the same time. `None` if it has
    /// no state.
    pub(crate) fn coord_map(&mut self, system: SystemRef) -> Option<CoordMap> {
        system.read(self.src)
    }

    /// Where the center of `h` is at the same time, for its trace.
    pub(crate) fn spot<T: Visual>(&mut self, h: Handle<T>) -> Spot {
        self.src.read_spot(h.id, PartOps::of::<T>())
    }

    /// The members of the family of `h` at the same time, also if it is hidden: each with
    /// its placement and without its children and its style.
    pub(crate) fn family<T: Visual>(&mut self, h: Handle<T>) -> Vec<(VItem, Placed)> {
        self.src.read_family(h.id, PartOps::of::<T>())
    }

    /// The camera of the scene at the same time.
    pub(crate) fn camera(&mut self) -> Camera {
        self.src.read_camera()
    }

    /// The center of `h` at the same time and its placement, also if it is hidden. `None`
    /// if it has no points.
    pub(crate) fn known_center<T: Visual>(&mut self, h: Handle<T>) -> Option<(Vec3, Placed)> {
        self.src.read_center(h.id, PartOps::of::<T>())
    }

    /// Whether `h`, which is not a part, is shown at the same time.
    pub(crate) fn is_shown<T>(&self, h: Handle<T>) -> bool {
        self.src.is_shown(h.id)
    }

    /// The background of the video.
    pub(crate) fn background(&self) -> Color {
        self.src.background()
    }

    /// The frame of the video, as [`Scene::frame`](crate::scene::Scene::frame) gives it.
    pub fn frame(&self) -> FrameRect {
        self.src.frame()
    }

    /// The same instant, for something that does not start when the updater does.
    pub(crate) fn of_the_scene(&mut self) -> UpdateCx<'_> {
        UpdateCx::new(self.at, self.at.t, 0.0, &mut *self.src)
    }

    /// Panics if `h` belongs to another scene.
    #[track_caller]
    pub(crate) fn check_handle<T>(&self, h: Handle<T>) {
        assert!(
            h.scene == self.src.scene(),
            "fernim: handle {h:?} belongs to another scene"
        );
    }

    /// Panics if `place` is of a system of another scene.
    #[track_caller]
    pub(crate) fn check_place(&self, place: &Place) {
        if let PlaceKind::Coords(p) = &place.0 {
            self.check_handle(Handle::<()>::new(p.system.id, p.system.scene));
        }
    }

    /// Where `place` is at the same time, with the placement of its system. `None` if it is
    /// not finite.
    pub(crate) fn place(&mut self, place: &Place) -> Option<(Vec3, Placed)> {
        let (p, placed) = match &place.0 {
            PlaceKind::Point(p) => (*p, Placed::World),
            PlaceKind::Found(_, at) => ((*at)?, Placed::World),
            PlaceKind::Coords(p) => {
                let at = self.coord_map(p.system)?.c2p(p.coords);
                (at, (p.system.placed)(self.src.read_last_seen(p.system.id)?))
            }
        };
        p.is_finite().then_some((p, placed))
    }

    /// A copy of the item behind `h`, evaluated at the same time (with its own link and
    /// updaters).
    ///
    /// Takes a handle; use [`Scene::resolve`](crate::scene::Scene::resolve) to
    /// get that of a [`Target`](crate::scene::Target) before adding the updater.
    ///
    /// Works on parts too. Hidden items return their latest state. Reading
    /// items in a cycle makes [`Timeline::frame_at`](crate::timeline::Timeline::frame_at)
    /// return [`EvalError::Cycle`](crate::timeline::EvalError::Cycle).
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene, or is a part whose path no longer exists.
    #[track_caller]
    pub fn get<T: Item>(&mut self, h: Handle<T>) -> T {
        self.check_handle(h);
        let found = self.src.read(h.id).map(cloned);
        self.found(h, found)
    }

    /// The value of a tracker, or of another item that [has one](crate::item::HasValue), at the
    /// same time.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.always(dot, move |dot, cx| {
    ///     dot.move_to((cx.value(x), 1.0));
    /// });
    /// sc.play(x.anim().value(3.0));
    /// assert_eq!(sc.get(dot).center(), Vec3::new(3.0, 1.0, 0.0));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`get`](Self::get).
    #[track_caller]
    pub fn value<T: HasValue>(&mut self, h: Handle<T>) -> T::Value {
        self.get(h).item_value()
    }

    /// As [`get`](Self::get), for what goes with `h`: if it has turned into another item, as it
    /// was when it was last seen.
    #[doc(hidden)]
    pub fn last_seen<T: Item>(&mut self, h: Handle<T>) -> T {
        self.check_handle(h);
        let found = self.src.read_last_seen(h.id).map(cloned);
        self.found(h, found)
    }

    /// The state of an item at the same time, whatever its type: that of the
    /// [`last_seen`](Self::last_seen) if `last_seen`.
    #[cfg(feature = "files")]
    pub(crate) fn any(&mut self, id: ItemId, last_seen: bool) -> Option<&dyn Any> {
        if last_seen {
            self.src.read_last_seen(id)
        } else {
            self.src.read(id)
        }
    }

    fn found<T>(&self, h: Handle<T>, state: Option<T>) -> T {
        match state {
            Some(v) => v,
            None => panic!(
                "fernim: {} has no state at {}s",
                self.src.name(h.id),
                self.at.t
            ),
        }
    }
}

fn cloned<T: Item>(state: &dyn Any) -> T {
    let state = state.downcast_ref::<T>();
    state
        .expect("fernim: handle does not match its item type")
        .clone()
}

/// A simulation declared with [`Scene::simulate`](crate::scene::Scene::simulate).
///
/// Pass it to [`Scene::stop_simulation`](crate::scene::Scene::stop_simulation)
/// to freeze the item; only valid for the scene that created it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimHandle {
    pub(crate) scene: SceneId,
    pub(crate) index: usize,
}

/// A simulation with its type erased; it lives in the `Scene` until `finish()`.
pub(crate) trait SimRun: Send {
    /// Advances one step of `dt` from `state` (of type `T`) at time `t`; keeps the
    /// sample only if `keep` (frame grid or final state) and returns the new state.
    fn step(
        &mut self,
        state: &dyn Any,
        t: f32,
        t_local: f32,
        dt: f32,
        keep: bool,
        src: &mut dyn ItemSource,
    ) -> Box<dyn Any + Send + Sync>;

    /// The state at the fraction `x` of the step from `a` to `b`.
    fn between(&self, a: &dyn Any, b: &dyn Any, x: f32) -> Box<dyn Any + Send + Sync>;

    /// Inserts into `track`, at position `index`, the `Sampled` segment with the
    /// samples (plus `Hidden` at the same instant if the item was hidden).
    /// `step` separates the samples; the last one holds at `from + end`.
    fn insert_into(
        self: Box<Self>,
        track: &mut dyn AnyTrack,
        index: usize,
        from: f32,
        step: f64,
        end: f64,
        hidden: bool,
    );
}

/// A typed simulation: the step function and the samples (sample 0 is the initial state).
pub(crate) struct Sim<T, F> {
    samples: Vec<T>,
    f: F,
}

impl<T, F> Sim<T, F> {
    pub(crate) fn new(init: T, f: F) -> Self {
        Self {
            samples: vec![init],
            f,
        }
    }
}

fn lerp<T: Interpolate>(a: &T, b: &T, t: f32) -> T {
    a.interpolate(b, t)
}

impl<T, F> SimRun for Sim<T, F>
where
    T: Item + Interpolate,
    F: FnMut(&mut T, &mut UpdateCx, f32) + Send + 'static,
{
    fn step(
        &mut self,
        state: &dyn Any,
        t: f32,
        t_local: f32,
        dt: f32,
        keep: bool,
        src: &mut dyn ItemSource,
    ) -> Box<dyn Any + Send + Sync> {
        let mut cur = state
            .downcast_ref::<T>()
            .expect("fernim: state does not match its track type")
            .clone();
        let mut cx = UpdateCx::new(t, t_local, 0.0, src);
        (self.f)(&mut cur, &mut cx, dt);
        cur.place_in(cx.frame());
        if keep {
            self.samples.push(cur.clone());
        }
        Box::new(cur)
    }

    fn between(&self, a: &dyn Any, b: &dyn Any, x: f32) -> Box<dyn Any + Send + Sync> {
        let [a, b] = [a, b].map(|s| {
            s.downcast_ref::<T>()
                .expect("fernim: state does not match its track type")
        });
        Box::new(lerp(a, b, x))
    }

    fn insert_into(
        self: Box<Self>,
        track: &mut dyn AnyTrack,
        index: usize,
        from: f32,
        step: f64,
        end: f64,
        hidden: bool,
    ) {
        let tr = track
            .as_any_mut()
            .downcast_mut::<Track<T>>()
            .expect("fernim: state does not match its track type");
        tr.insert_segment(
            index,
            Segment::Sampled {
                from,
                step,
                end,
                samples: self.samples,
                lerp: lerp::<T>,
            },
        );
        if hidden {
            tr.insert_segment(index + 1, Segment::Hidden { from });
        }
    }
}

/// An empty source for testing tracks without dependencies.
#[cfg(test)]
pub(crate) struct NoItems;

#[cfg(test)]
impl ItemSource for NoItems {
    fn read(&mut self, _id: ItemId) -> Option<&dyn Any> {
        None
    }
    fn read_last_seen(&mut self, _id: ItemId) -> Option<&dyn Any> {
        None
    }
    fn read_spot(&mut self, _id: ItemId, _ops: PartOps) -> Spot {
        unreachable!()
    }
    fn read_family(&mut self, _id: ItemId, _ops: PartOps) -> Vec<(VItem, Placed)> {
        unreachable!()
    }
    fn read_center(&mut self, _id: ItemId, _ops: PartOps) -> Option<(Vec3, Placed)> {
        unreachable!()
    }
    fn read_camera(&mut self) -> Camera {
        unreachable!()
    }
    fn is_shown(&self, _root: ItemId) -> bool {
        unreachable!()
    }
    fn background(&self) -> Color {
        unreachable!()
    }
    fn frame(&self) -> FrameRect {
        FrameRect::FROM_CONSTS
    }
    fn scene(&self) -> SceneId {
        SceneId(u64::MAX)
    }
    fn name(&self, id: ItemId) -> String {
        format!("#{}", id.0)
    }
}
