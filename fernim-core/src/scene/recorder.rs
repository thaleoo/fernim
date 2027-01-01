//! The recording context an [`Animation`](crate::anim::Animation) writes into.

use super::pace::{Pace, Paced};
use super::running::{ANOTHER, Driven};
use super::{Addable, Edge, IntoTarget, Scene, Slot, State};
use crate::anim::Eval;
use crate::coords::{CoordMap, Place, PlaceKind, SystemRef};
use crate::item::placement::place_like;
use crate::item::{Item, Placed, Placement, VItem, Visual};
use crate::math::rate::Rate;
use crate::sound::{Audible, Cue, Spoken};
use crate::timeline::track::PatchKind;
use crate::timeline::{Handle, ItemId};
use glam::Vec3;
use std::ops::Range;
use std::sync::Arc;

/// The most that an instant of a `play` may be off, in seconds.
const END_EPS: f64 = 1e-4;

/// Instants of a `play` nearer than this fraction of its duration are the same one: the
/// durations that lead to them are rounded to `f32`. What is capped at
/// [`END_EPS`] is its product with the duration, not the fraction itself.
const ROUNDING: f64 = 16.0 * f32::EPSILON as f64;

/// The interval `[from, to]` an item (or part) takes up inside one `play`.
///
/// The only place that holds overlap data.
#[derive(Clone, Debug)]
struct Claim {
    root: ItemId,
    // the part's paths; `[[]]` = the whole item
    paths: Vec<Vec<usize>>,
    from: f64,
    to: f64,
    /// The animation that records it. A group gives a number to each one inside.
    animation: usize,
    /// When that animation starts.
    since: f64,
    /// Whether the item was visible before.
    was_visible: bool,
    /// Whether it is for removing the item, with [`Clear`](struct@crate::anim::Clear).
    clears: bool,
}

impl Claim {
    /// Same item, some path of one related by prefix to some path of the other
    /// (parent/child or the same subtree), and overlapping open intervals. An
    /// instant only conflicts if it falls strictly inside the other interval; two
    /// equal instants don't conflict.
    fn conflicts(&self, other: &Claim) -> bool {
        self.root == other.root
            && self.from < other.to
            && other.from < self.to
            && self.shares(other)
    }

    /// Whether some path of one is that of the other, or inside of it.
    fn shares(&self, other: &Claim) -> bool {
        let related = |a: &[usize], b: &[usize]| {
            let n = a.len().min(b.len());
            a[..n] == b[..n]
        };
        let is_in_other = |a: &Vec<usize>| other.paths.iter().any(|b| related(a, b));
        self.paths.iter().any(is_in_other)
    }

    /// Whether this one can be recorded once `other` is. The animations of an item go in
    /// the order in which they start, but what one of them does to a part when it ends,
    /// such as hiding it, may come after the start of the next one, that of another part.
    fn can_follow(&self, other: &Claim) -> bool {
        let is_an_end = other.from == other.to && other.since <= self.from;
        self.root != other.root || other.from <= self.from || is_an_end && !self.shares(other)
    }
}

/// The state that an item had before something changed it in this `play`.
struct Past {
    root: ItemId,
    /// When the change starts.
    from: f64,
    state: State,
}

/// The scene while an animation adds an item, with the cursor where the animation is. When
/// this is dropped, also by a panic, the scene is as before.
struct Adding<'a> {
    scene: &'a mut Scene,
    cursor: f64,
    in_animation: bool,
}

impl<'a> Adding<'a> {
    fn new(scene: &'a mut Scene, at: f64) -> Self {
        Self {
            cursor: std::mem::replace(&mut scene.cursor, at),
            in_animation: std::mem::replace(&mut scene.in_animation, true),
            scene,
        }
    }
}

impl Drop for Adding<'_> {
    fn drop(&mut self) {
        self.scene.cursor = self.cursor;
        self.scene.in_animation = self.in_animation;
    }
}

/// Records one [`Scene::play`]: read current states and write segments.
///
/// Every offset is relative to [`Recorder::start`] and must keep the
/// segment inside the play's duration.
///
/// Offsets and durations are in the seconds of the animation. In a group with
/// its own [duration](crate::anim::GroupExt::duration) they are stretched with
/// the rest of the group.
pub struct Recorder<'a> {
    pub(super) scene: &'a mut Scene,
    start: f64,
    duration: f64,
    // extra offset from compositions (relative to `start`)
    base: f64,
    // seconds of the play per second of the animation
    scale: f64,
    // the changes of speed that this animation is in, the innermost last
    paces: Vec<Paced>,
    // when something starts or ends (relative to `start`), in order
    seams: Vec<f64>,
    claims: Vec<Claim>,
    // the claims of the steps before the current one, in each group that goes step by step
    before: Vec<Range<usize>>,
    // the number of the animation that is recording, and how many have one
    animation: usize,
    animations: usize,
    // how many items and parts there were before the play
    known: usize,
    past: Vec<Past>,
    pub(super) driven: Vec<Driven>,
    unseen: Vec<Unseen>,
}

/// An item to show, if no other animation has a say: see [`Recorder::reveal`].
struct Unseen {
    root: ItemId,
    from: f64,
    show: Box<dyn FnOnce(&mut Scene)>,
}

impl<'a> Recorder<'a> {
    pub(crate) fn new(scene: &'a mut Scene, start: f64, duration: f64, known: usize) -> Self {
        Self {
            scene,
            start,
            duration,
            base: 0.0,
            scale: 1.0,
            paces: Vec::new(),
            seams: vec![0.0, duration],
            claims: Vec::new(),
            before: Vec::new(),
            animation: 0,
            animations: 1,
            known,
            past: Vec::new(),
            driven: Vec::new(),
            unseen: Vec::new(),
        }
    }

    /// Scene time where this animation starts, in seconds.
    ///
    /// Inside a composition (e.g. [`Succession`](struct@crate::anim::Succession)) this
    /// is the child's own start, not the play's.
    ///
    /// For an instant after it, such as when a step of the animation ends, add
    /// [`in_scene(seconds)`](Self::in_scene) and not the seconds themselves.
    pub fn start(&self) -> f32 {
        (self.start + self.origin()) as f32
    }

    /// When this animation starts, relative to the start of the play.
    fn origin(&self) -> f64 {
        if self.paces.is_empty() {
            self.base
        } else {
            self.meet(self.in_play(self.base))
        }
    }

    /// When something is, relative to the start of the play, if without the changes of speed it
    /// would be at `at`.
    fn in_play(&self, at: f64) -> f64 {
        self.paces
            .iter()
            .rev()
            .fold(at, |at, paced| paced.after(at))
    }

    /// [`start`](Self::start) without rounding it, and clipped as the segments, which may be
    /// rounded to be before.
    fn now(&self) -> f64 {
        self.start + self.origin().min(self.duration)
    }

    /// Runs `f` with every offset and duration multiplied by `by`, on top of what the
    /// groups around already do; used by groups with their own duration.
    pub(crate) fn stretched<R>(&mut self, by: f64, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.scale;
        self.scale *= by;
        let out = f(self);
        self.scale = saved;
        out
    }

    /// Runs `f`, which records an animation, so that it goes at the speeds of `pace`.
    pub(crate) fn paced<R>(&mut self, pace: Pace, f: impl FnOnce(&mut Self) -> R) -> R {
        self.paces.push(Paced {
            pace: Arc::new(pace),
            base: self.base,
            scale: self.scale,
        });
        let out = f(self);
        self.paces.pop();
        out
    }

    /// `rate` for something that starts `offset` seconds after this animation and lasts
    /// `duration`: with the changes of speed that it goes through.
    pub(super) fn paced_rate(&self, offset: f32, duration: f32, rate: Rate) -> Rate {
        let from = self.base + f64::from(offset) * self.scale;
        let lasts = f64::from(duration) * self.scale;
        if self.paces.is_empty() || lasts <= 0.0 {
            return rate;
        }
        let (start, end) = (self.in_play(from), self.in_play(from + lasts));
        let paces = self.paces.clone();
        Rate::new(move |t: f32| {
            if t <= 0.0 || t >= 1.0 {
                return rate.apply(t);
            }
            let at = start + f64::from(t) * (end - start);
            let at = paces.iter().fold(at, |at, paced| paced.before(at));
            rate.apply((((at - from) / lasts) as f32).clamp(0.0, 1.0))
        })
    }

    /// How long `seconds` of this animation last in the scene. It is only different in a
    /// group with its own [duration](crate::anim::GroupExt::duration), which stretches what
    /// is inside.
    ///
    /// Offsets are stretched by themselves. This is for an animation that needs an instant
    /// of the scene:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Recorder;
    ///
    /// /// Leaves in a tracker the time of the scene at which it ends.
    /// struct EndTime(Handle<ValueTracker>);
    ///
    /// impl Animation for EndTime {
    ///     fn duration(&self) -> f32 {
    ///         1.0
    ///     }
    ///     fn record(self: Box<Self>, rec: &mut Recorder) {
    ///         let end = rec.start() + rec.in_scene(1.0);
    ///         rec.set_state(self.0, 1.0, ValueTracker(end));
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let end = sc.add(ValueTracker(0.0));
    /// sc.wait(1.0);
    /// sc.play((EndTime(end), Wait(1.0)).duration(3.0));
    /// assert_eq!(sc.value(end), 4.0);
    /// ```
    pub fn in_scene(&self, seconds: f32) -> f32 {
        let seconds = f64::from(seconds) * self.scale;
        if self.paces.is_empty() {
            return seconds as f32;
        }
        (self.in_play(self.base + seconds) - self.in_play(self.base)) as f32
    }

    /// When `offset` is, relative to the start of the play.
    fn at(&self, offset: f64) -> f64 {
        self.in_play(self.base + offset * self.scale)
    }

    /// Runs `f` with every offset shifted by `extra` seconds; used by compositions.
    ///
    /// Overlap checks and the play's end bound keep applying to the shifted segments.
    pub(crate) fn with_offset<R>(&mut self, extra: f64, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.base;
        self.base = if self.paces.is_empty() {
            self.meet(self.at(extra))
        } else {
            self.base + extra * self.scale
        };
        let out = f(self);
        self.base = saved;
        out
    }

    /// How much there is recorded, for [`after`](Self::after).
    pub(crate) fn mark(&self) -> usize {
        self.claims.len()
    }

    /// Runs `f`, which records another animation, a step that comes after all that is
    /// recorded since `mark`, even if it is at the same instant because that takes no time.
    pub(crate) fn after<R>(&mut self, mark: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        self.before.push(mark..self.claims.len());
        let outer = std::mem::replace(&mut self.animation, self.animations);
        self.animations += 1;
        let out = f(self);
        self.animation = outer;
        self.before.pop();
        out
    }

    /// The seam that is at `at` but for the rounding, or `at` itself. So what follows
    /// something starts at the very instant at which it ends.
    fn meet(&self, at: f64) -> f64 {
        let next = self.seams.partition_point(|s| *s < at);
        let around = &self.seams[next.saturating_sub(1)..self.seams.len().min(next + 1)];
        let far = |s: &f64| (s - at).abs();
        let nearest = around.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let rounding = (ROUNDING * self.duration).min(END_EPS);
        let is_same = |s: &&f64| far(s) <= rounding;
        nearest.filter(is_same).copied().unwrap_or(at)
    }

    /// Like [`meet`](Self::meet), and from now on there is a seam there.
    fn seam(&mut self, at: f64) -> f64 {
        let at = self.meet(at);
        if let Err(i) = self.seams.binary_search_by(|s| s.total_cmp(&at)) {
            self.seams.insert(i, at);
        }
        at
    }

    /// The handle `t` refers to, for the other methods.
    ///
    /// An animation that takes targets resolves them in
    /// [`Animation::prepare`](crate::anim::Animation::prepare) and calls this
    /// in `record`: a target that is already resolved gives its handle, and
    /// one that is not, because `prepare` was never called, is looked up in
    /// the state recorded so far. For an item this `play` has already changed,
    /// that is its state without updaters.
    ///
    /// # Panics
    ///
    /// As [`Scene::resolve`].
    pub fn resolve<I: IntoTarget>(&mut self, t: I) -> Handle<I::Item> {
        let h = self.scene.resolve(t);
        let (root, _) = self.scene.timeline.resolve(h.id);
        self.scene.redraw_at(self.start(), Some(root));
        self.catch_up(h, 0.0);
        h
    }

    /// Adds an item that belongs to this animation, such as an ornament. It exists from
    /// [`start`](Self::start) on, hidden: [`animate`](Self::animate) and
    /// [`show`](Self::show) show it.
    ///
    /// It is over what was added before with the same
    /// [`z_index`](VItem#structfield.z_index), and stays in the scene after the animation
    /// unless it is [hidden](Self::hide).
    ///
    /// The example measures [`state`](Self::state), which has no updaters, has links only as
    /// they were when the `play` began, and ignores the [placement](crate::item::Placement).
    /// What the built-in highlights use instead is internal.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Recorder;
    ///
    /// /// Draws a line under an item, which goes away at the end.
    /// struct Underline<T: Visual>(Target<T>);
    ///
    /// impl<T: Visual> Animation for Underline<T> {
    ///     fn duration(&self) -> f32 {
    ///         1.0
    ///     }
    ///     fn prepare(&mut self, scene: &mut Scene) {
    ///         self.0 = scene.resolve(&self.0).into_target();
    ///     }
    ///     fn record(self: Box<Self>, rec: &mut Recorder) {
    ///         let h = rec.resolve(self.0);
    ///         let v = rec.state(h).root();
    ///         let (from, to) = (v.edge(DL), v.edge(DR));
    ///         let line = Line(from, to).stroke(YELLOW, 4.0).shift(DOWN * 0.1);
    ///         let h = rec.add_hidden(line.clone());
    ///         rec.animate(h, 0.0, 1.0, Rate::default(), move |a: f32| {
    ///             let mut line = line.clone();
    ///             let from = line.points[0];
    ///             line.root_mut().scale_about(a, from);
    ///             line
    ///         });
    ///         rec.hide(h, 1.0);
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let sq = sc.add(Square(2.0));
    /// sc.play(Underline(sq.into_target()));
    /// sc.wait(1.0);
    /// let tl = sc.finish();
    /// assert_eq!(tl.frame_at(0.5).unwrap().items.len(), 2);
    /// assert_eq!(tl.frame_at(1.0).unwrap().items.len(), 1);
    /// ```
    ///
    /// Inside of [`Addable::add_to`], [`Scene::get`] may give the state that another item had
    /// when the `play` began, or one without its updaters.
    ///
    /// # Panics
    ///
    /// As [`Scene::add_hidden`], and if adding the item plays or waits.
    pub fn add_hidden<A: Addable>(&mut self, item: A) -> Handle<A::Item> {
        let start = self.now();
        let adding = Adding::new(self.scene, start);
        let h = adding.scene.add_hidden(item);
        assert!(
            adding.scene.cursor == start,
            "fernim: an item that an animation adds must not play or wait"
        );
        h
    }

    /// Current state of `h`: its state after everything recorded so far.
    ///
    /// Links and updaters are not applied: animations build on the recorded
    /// state, and they run on top of it. The first animation of a linked item
    /// in a `play` finds it where it is seen. On a part, returns its subtree.
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene.
    pub fn state<T: Item>(&self, h: Handle<T>) -> &T {
        self.scene.state(h)
    }

    /// Whether `h` is visible after everything recorded so far. One that is hidden may still
    /// have a [`state`](Self::state).
    ///
    /// A part is hidden if its item is, if it was [removed](Scene::remove), alone or with a
    /// larger part, or if there is nothing at its place in the item any more. A handle to
    /// several parts is visible if one of them is.
    ///
    /// What is recorded may still have to happen. In `(FadeOut(a), X(a))`, `X` finds `a`
    /// hidden, although it is on the screen until the end of the fade; in
    /// `(X(a), FadeOut(a))` it finds it visible.
    ///
    /// It says nothing about how the item looks: one that is transparent or out of the frame
    /// counts as visible.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Recorder;
    ///
    /// /// Shows an item, or hides it if it was there.
    /// struct Toggle<T: Item>(Handle<T>);
    ///
    /// impl<T: Item> Animation for Toggle<T> {
    ///     fn duration(&self) -> f32 {
    ///         0.0
    ///     }
    ///     fn record(self: Box<Self>, rec: &mut Recorder) {
    ///         if rec.is_shown(self.0) {
    ///             rec.hide(self.0, 0.0);
    ///         } else {
    ///             rec.show(self.0, 0.0);
    ///         }
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(Square(1.0).build());
    /// sc.play(Succession((Toggle(square), Wait(1.0), Toggle(square), Wait(1.0))));
    /// let tl = sc.finish();
    /// assert!(tl.eval_item(square, 0.5).is_none());
    /// assert!(tl.eval_item(square, 1.5).is_some());
    /// ```
    ///
    /// # Panics
    ///
    /// If `h` comes from a different scene.
    pub fn is_shown<T: Item>(&self, h: Handle<T>) -> bool {
        self.scene.is_shown(h)
    }

    /// Whether the item of `h` is shown as far as it is recorded, also if `h` is a part of it
    /// that is not.
    pub(crate) fn is_item_shown<T>(&self, h: Handle<T>) -> bool {
        self.scene.root_entry(self.root_of(h)).1
    }

    /// The state of `b`, as `a` has to be recorded to look like it: for
    /// animations that turn `a` into `b`.
    ///
    /// It is [`state`](Self::state) unless one of them is linked to a
    /// coordinate system ([`Scene::attach`], [`Scene::pin`]). Then it is `b`
    /// where its link has it at `start + offset`, taken back through the link
    /// of `a`, which applies on top of what is recorded. `offset` is when `a`
    /// has to look like `b`: the duration of the animation, as a rule. Only
    /// changes of the system that are already recorded count.
    ///
    /// It is approximate if the system has moved in this `play` and `a` is a
    /// part of a pinned item and changes its center, or follows the system in
    /// its own way ([`Visual::follow`]) and `b` does not.
    ///
    /// # Panics
    ///
    /// If either comes from a different scene.
    pub fn target_state<A: Item, B: Visual>(&self, a: Handle<A>, b: Handle<B>, offset: f32) -> B {
        self.scene.target_state(a, b, self.instant(offset))
    }

    /// The root of `path` as it is seen when this animation starts, with its points where
    /// the center of `h` has to be recorded to be seen on them.
    ///
    /// Of what is recorded for `path`, what starts with this animation or later does not
    /// count, and what started before is finished.
    pub(crate) fn path_for<A: Item, P: Visual>(&self, h: Handle<A>, path: Handle<P>) -> VItem {
        let (root, _) = self.scene.timeline.resolve(path.id);
        let now = self.start + self.origin() - END_EPS;
        // the animations of an item are recorded in time order, so the rest starts later too
        let next = self.past.iter().find(|p| p.root == root && p.from >= now);
        let state = next.map_or_else(|| self.scene.root_state(root), |p| p.state.as_ref());
        self.scene.path_for(h, path, state, self.instant(0.0))
    }

    /// Where the center of `a` has to be recorded to be seen where that of `b` is when
    /// this animation starts.
    pub(crate) fn center_for<A: Item, B: Visual>(&self, a: Handle<A>, b: Handle<B>) -> Vec3 {
        self.scene.center_for(a, b, self.instant(0.0))
    }

    /// The point around which `h` has to be scaled for the one of its box towards
    /// `direction`, as it is seen when this animation starts, to be seen still.
    pub(crate) fn edge_of<T: Visual>(&self, h: Handle<T>, direction: Vec3) -> Vec3 {
        self.scene.edge_of(h, direction, self.instant(0.0))
    }

    /// Keeps `state`, that of the root of `h` before a change over `[from, to]`. An
    /// instant is a part of the animation that records it, such as the end of a
    /// [`Transform`](crate::anim::Transform), so it starts with it.
    fn keep<T>(&mut self, h: Handle<T>, (from, to): (f64, f64), state: State) {
        let (root, _) = self.scene.timeline.resolve(h.id);
        (self.scene).take_over_if_changed(root, &state, from as f32, ANOTHER);
        let from = if from < to {
            from
        } else {
            self.start + self.origin()
        };
        self.past.push(Past { root, from, state });
    }

    /// Whether something that this `play` has recorded for the item `root` ends after `t`.
    pub(super) fn is_animated_after(&self, root: ItemId, t: f64) -> bool {
        self.claims.iter().any(|c| c.root == root && c.to > t)
    }

    /// Scene time `offset` seconds after the start of this animation, rounded and
    /// clipped as the end of the segments.
    pub(super) fn instant(&self, offset: f32) -> f32 {
        let at = self.meet(self.at(f64::from(offset)));
        let at = at.min(self.duration);
        (self.start + at) as f32
    }

    /// The state from which `h` has to start to change its shape. It is
    /// [`state`](Self::state) unless the system it is attached to has changed
    /// since this `play` began. Then it is what is seen of `h` when this
    /// animation starts, so that stretching it is enough from there on.
    ///
    /// A [`Graph`](crate::coords::Graph) that has been taken back loses its
    /// marks, so it is not drawn again.
    pub(crate) fn start_state<T: Item>(&self, h: Handle<T>) -> T {
        self.scene.start_state(h, self.start(), false)
    }

    /// Like [`start_state`](Self::start_state), for a change that stays. If
    /// nothing is seen of `h`, as with a curve out of the domain of its
    /// function, it is [`state`](Self::state): otherwise nothing would be left.
    pub(crate) fn edit_state<T: Item>(&self, h: Handle<T>) -> T {
        self.scene.start_state(h, self.start(), true)
    }

    /// The roots with which `a` starts to turn into `b` and with which it ends,
    /// `duration` seconds later.
    ///
    /// If they do not have the same placements, the first has those of the second and
    /// is where it looks the same.
    ///
    /// If `a` has several parts, only the children of the second are written back. So
    /// one that has points and no children becomes a child.
    pub(crate) fn morph_ends<A: Visual, B: Visual>(
        &self,
        a: Handle<A>,
        b: Handle<B>,
        duration: f32,
    ) -> (VItem, VItem) {
        let end = self.instant(duration);
        let explain = |v: &mut VItem, t: Option<f32>| self.explain(v, a, b, t);
        let target = self.scene.target_state_with(a, b, end, explain);
        let mut target = target.root().clone();
        if self.is_several_parts(a) && target.children.is_empty() && !target.points.is_empty() {
            target = VItem::group(vec![target]);
        }
        let mut start = self.start_state(a).root().clone();
        self.place_like(a, &mut start, &target);
        (start, target)
    }

    /// The root that `b` has to have to look as `a` does when this animation starts, and the one
    /// from there to its own: the ends of a way that `b` goes backwards.
    ///
    /// Both have the placement of `b`, or that of `a` if `b` is linked or has several parts.
    pub(crate) fn copy_ends<A: Visual, B: Visual>(
        &self,
        a: Handle<A>,
        b: Handle<B>,
    ) -> (VItem, VItem) {
        let (to, mut from) = self.morph_ends(b, a, 0.0);
        let is_linked = self.scene.linked_view(b, self.start()).is_some();
        if is_linked || self.is_several_parts(b) {
            return (from, to);
        }
        let own = self.state(b).root().clone();
        let above = self.scene.placed_above(b, None)[0];
        place_like(&mut from, above, Some(&own), above, &self.camera());
        (from, own)
    }

    /// Gives `target`, the root of `b` at `t`, the placement that it inherits, if it
    /// will inherit another one as the root of `a`. Returns whether it was so.
    fn explain<A: Item, B: Item>(
        &self,
        target: &mut VItem,
        a: Handle<A>,
        b: Handle<B>,
        t: Option<f32>,
    ) -> bool {
        let several = self.is_several_parts(a);
        let above_a = self.scene.placed_above(a, t);
        let mut above_b = self.scene.placed_above(b, t);
        let mut explained = false;
        let mut explain = |v: &mut VItem, was: Placed, is: Placed| {
            if v.placement.is_none() && was != is {
                was.set_on(v);
                explained = true;
            }
        };
        if !self.is_several_parts(b) {
            if !several || target.children.is_empty() {
                explain(target, above_b[0], above_a[0]);
                return explained;
            }
            above_b = vec![Placed::of(target, above_b[0]); target.children.len()];
        }
        let mut last = above_a[0];
        for (i, (v, was)) in target.children.iter_mut().zip(above_b).enumerate() {
            let above = if several {
                above_a.get(i)
            } else {
                above_a.first()
            };
            // the pieces that are left over go inside of the last one
            let above = above.copied().unwrap_or(last);
            explain(v, was, above);
            if i + 1 == above_a.len() {
                last = Placed::of(v, above);
            }
        }
        explained
    }

    /// Gives `start`, the root of `a` as it is recorded, the placements of `like` and
    /// its children, and moves it to where the camera of the scene sees it now, with
    /// its link. For animations that turn an item into another. Each child gets the
    /// placement of the child of `like` at the same index.
    #[doc(hidden)]
    pub fn place_like<T: Item>(&self, a: Handle<T>, start: &mut VItem, like: &VItem) {
        let (now, cam) = (self.start(), self.camera());
        let several = self.is_several_parts(a);
        let place = |v: &mut VItem, t: Option<f32>| {
            let above = self.scene.placed_above(a, t);
            if !several {
                return place_like(v, above[0], Some(like), above[0], &cam);
            }
            let mut differs = false;
            for (i, (v, above)) in v.children.iter_mut().zip(above).enumerate() {
                differs |= place_like(v, above, like.children.get(i), above, &cam);
            }
            differs
        };
        if let Some(mut seen) = self.scene.linked_view(a, now)
            && place(&mut seen, Some(now))
        {
            *start = self.scene.taken_back(a, seen, now);
        } else {
            place(start, None);
        }
    }

    /// Whether `h` is a whole [`Graph`](crate::coords::Graph).
    pub(crate) fn is_graph<T>(&self, h: Handle<T>) -> bool {
        self.scene.is_graph(h.id)
    }

    /// The point `to` for the center of `h`, in an animation that starts now.
    pub(crate) fn place_center<T>(&mut self, h: Handle<T>, to: Place) -> Vec3 {
        let to = &self.found(to);
        let t = self.start();
        self.scene.place(h, to, t) + self.scene.pin_offset(h, to)
    }

    /// `place`, looked up if the animation was not prepared.
    pub(crate) fn found(&mut self, mut place: Place) -> Place {
        if let PlaceKind::Found(_, None) = place.0 {
            place.prepare(self.scene);
        }
        place
    }

    /// The point of `near` towards `direction`, for an animation that was not prepared.
    pub(crate) fn toward(&mut self, near: &Edge, direction: Vec3) -> Vec3 {
        near.toward(self.scene, direction)
    }

    /// Panics if `place` is of a system of another scene.
    #[track_caller]
    pub(crate) fn check_place(&self, place: &Place) {
        self.scene.check_place(place);
    }

    /// The point `to` for some other point of `h`.
    pub(crate) fn place<T>(&mut self, h: Handle<T>, to: Place) -> Vec3 {
        let to = &self.found(to);
        self.scene.place(h, to, self.start())
    }

    /// The coordinates of `system` for the points of `h`, in an animation that starts now.
    pub(crate) fn map_for<T>(&self, h: Handle<T>, system: SystemRef) -> CoordMap {
        self.scene.map_for(h, system, self.start())
    }

    /// Whether `h` comes from [`Handle::parts`](crate::timeline::Handle::parts): its
    /// state is a group of copies, and only the children are written back.
    pub(crate) fn is_several_parts<T>(&self, h: Handle<T>) -> bool {
        self.scene.is_several_parts(h)
    }

    /// The placement of `h`, with what it inherits: one, or that of each piece if it
    /// comes from [`Handle::parts`](crate::timeline::Handle::parts).
    pub(crate) fn placements<T: Visual>(&self, h: Handle<T>) -> Vec<Placement> {
        let root = self.state(h).root();
        let pieces = if self.is_several_parts(h) {
            &root.children[..]
        } else {
            std::slice::from_ref(root)
        };
        let above = self.scene.placed_above(h, None);
        let placed = pieces
            .iter()
            .zip(above)
            .map(|(v, above)| Placed::of(v, above));
        placed.map(Placed::placement).collect()
    }

    /// Name of `h` for messages.
    pub(crate) fn name<T>(&self, h: Handle<T>) -> String {
        self.scene.item_name(h)
    }

    /// Animates `h` over `[start + offset, start + offset + duration]`.
    ///
    /// The timeline applies `rate`; `eval` gets the eased alpha. Afterwards
    /// `h` holds `eval(rate(1))` and is visible. On a part, only that subtree
    /// changes; animating a part of a hidden item shows the whole item.
    ///
    /// # Panics
    ///
    /// If `offset`/`duration` are invalid, the segment ends after the play,
    /// or another segment of this play targets `h` at an overlapping time.
    pub fn animate<T: Item>(
        &mut self,
        h: Handle<T>,
        offset: f32,
        duration: f32,
        rate: Rate,
        eval: impl Eval<T> + 'static,
    ) {
        let span = self.claim(h, offset, duration);
        let (from, to) = (span.0 as f32, span.1 as f32);
        let slot = self.slot();
        let rate = self.paced_rate(offset, duration, rate);
        let old = (self.scene).animate_at(h, (from, to), rate, Box::new(eval), slot);
        self.keep(h, span, old);
    }

    /// Sets `h` to `state` at `start + offset`. A hidden item stays hidden.
    ///
    /// # Panics
    ///
    /// As [`Recorder::animate`], for an instant.
    pub fn set_state<T: Item>(&mut self, h: Handle<T>, offset: f32, state: T) {
        let span = self.claim(h, offset, 0.0);
        let slot = self.slot();
        let old = (self.scene).set_state_at(h, span.0 as f32, state, slot);
        self.keep(h, span, old);
    }

    /// Shows `h` (in its current state) from `start + offset` on.
    ///
    /// # Panics
    ///
    /// As [`Recorder::animate`], for an instant.
    pub fn show<T: Item>(&mut self, h: Handle<T>, offset: f32) {
        let (t, _) = self.claim(h, offset, 0.0);
        self.scene.show_at(h, t as f32);
    }

    /// Shows `h` when this animation starts if it is hidden, as those that move it do, unless
    /// another one that starts at once says whether it is seen, in any order: one that turns
    /// something into `h` shows it at its end.
    #[doc(hidden)]
    pub fn reveal<T: Item>(&mut self, h: Handle<T>) {
        let from = self.start + self.seam(self.at(0.0).min(self.duration));
        let (root, _) = self.scene.root_and_paths(h);
        let mut others = self.claims.iter().filter(|c| c.root == root);
        if !self.is_shown(h) && others.all(|c| c.to <= from) {
            let show = Box::new(move |scene: &mut Scene| scene.show_at(h, from as f32));
            self.unseen.push(Unseen { root, from, show });
        }
    }

    /// Shows what was to be [revealed](Self::reveal) before `t`, of `root` or of all, and leaves
    /// the rest of `root` to the animation that asks.
    fn show_unseen(&mut self, root: Option<ItemId>, t: f64) {
        let is_of = |one: &mut Unseen| root.is_none_or(|root| root == one.root);
        for one in self.unseen.extract_if(.., is_of).collect::<Vec<_>>() {
            if one.from < t {
                (one.show)(self.scene);
            }
        }
    }

    /// While `h` looks like something between two items, the image of `of` goes on as it does in
    /// its own place, if it is one that changes by itself. `still` is the end that has it.
    pub(crate) fn keep_moving<A: Visual, B: Visual>(
        &mut self,
        h: Handle<A>,
        of: Handle<B>,
        still: &VItem,
        duration: f32,
    ) {
        if self.state(of).moving_picture().is_none() {
            return;
        }
        let Some(still) = still.family().into_iter().find_map(|v| v.kind.image()) else {
            return;
        };
        let still = still.clone();
        let span = (self.instant(0.0), Some(self.instant(duration)));
        (self.scene).push_change(h, span, PatchKind::Anim, move |state: &mut A, cx| {
            if let Some(now) = cx.get(of).moving_picture() {
                state
                    .root_mut()
                    .swap_image(&|image| Arc::ptr_eq(image, &still), &now);
            }
        });
    }

    /// Ends the recording, when nothing else can claim an item.
    pub(crate) fn finish(mut self) {
        self.show_unseen(None, f64::INFINITY);
    }

    /// Makes `sound` be heard from `start + offset` on: see
    /// [`Scene::add_audible`](super::Scene::add_audible).
    pub fn add_audible(&mut self, sound: Arc<dyn Audible>, offset: f32) {
        let start = self.start + self.at(f64::from(offset));
        self.scene.add_cue(Cue { start, sound });
    }

    /// Makes `sound` be heard from `start + offset` on, as what `h` sounds like: until its end, the
    /// next one of `h`, or a [`silence`](Self::silence).
    #[doc(hidden)]
    pub fn add_audible_of<T>(&mut self, h: Handle<T>, sound: Arc<dyn Audible>, offset: f32) {
        self.silence(h, offset);
        self.add_audible(sound, offset);
        let last = self.scene.cues.len() - 1;
        self.scene.voices.retain(|(item, _)| *item != h.id);
        self.scene.voices.push((h.id, last));
    }

    /// Ends what `h` sounds like when `offset` seconds of this animation have passed.
    #[doc(hidden)]
    pub fn silence<T>(&mut self, h: Handle<T>, offset: f32) {
        let time = self.start + self.at(f64::from(offset));
        self.scene.silence(h.id, time);
    }

    /// Notes what is said, at the times of the scene that they have: see
    /// [`Scene::add_spoken`](super::Scene::add_spoken).
    pub fn add_spoken(&mut self, spoken: impl IntoIterator<Item = Spoken>) {
        self.scene.add_spoken(spoken);
    }

    /// Hides `h` from `start + offset` on.
    ///
    /// # Panics
    ///
    /// As [`Recorder::animate`], for an instant.
    pub fn hide<T: Item>(&mut self, h: Handle<T>, offset: f32) {
        let (t, _) = self.claim(h, offset, 0.0);
        self.scene.hide_at(h, t as f32);
    }

    /// Hides `h` at `offset`, once it has turned into another item, and gives it
    /// back the state `orig`. What is linked to it and its trace stay where it went.
    #[doc(hidden)]
    pub fn replace<T: Item>(&mut self, h: Handle<T>, offset: f32, orig: T) {
        let span = self.claim(h, offset, 0.0);
        let t = span.0 as f32;
        self.scene.hide_at(h, t);
        let slot = self.slot();
        let old = self.scene.set_state_at(h, t, orig, slot);
        self.scene.timeline.mark_replaced(h.id, t);
        self.keep(h, span, old);
    }

    /// Notes that `h`, which is hidden at `offset`, was undrawn: its trace stays there.
    pub(crate) fn undrawn<T: Item>(&mut self, h: Handle<T>, offset: f32) {
        let t = self.instant(offset);
        self.scene.timeline.mark_undrawn(h.id, t);
    }

    /// The item that `h` is, or is a part of.
    pub(crate) fn root_of<T>(&self, h: Handle<T>) -> ItemId {
        self.scene.timeline.resolve(h.id).0
    }

    /// During `duration`, fades all that is in sight when this animation starts but `kept`,
    /// as it is drawn, and then hides it.
    pub(crate) fn clear(&mut self, duration: f32, rate: &Rate, kept: &[ItemId]) {
        let ids = (0..self.scene.entries.len()).map(|i| ItemId(i as u32));
        let is_item = |id: &ItemId| self.scene.timeline.track(*id).is_some();
        let is_removed =
            |id: &ItemId| !kept.contains(id) && self.is_in_sight(*id) && self.scene.draws(*id);
        let rate = self.paced_rate(0.0, duration, rate.clone());
        let removed: Vec<_> = ids.filter(is_item).filter(is_removed).collect();
        for id in removed {
            let h = Handle::<()>::new(id, self.scene.timeline.scene_id());
            let span = self.claim_for(h, 0.0, duration, true);
            self.scene.clear_at(id, span, rate.clone());
        }
    }

    /// What [`Scene::save`] has kept of `h`.
    ///
    /// Panics if there is nothing.
    pub(crate) fn kept<T: Item>(&self, h: Handle<T>) -> T {
        let kept = self.scene.kept.iter().find(|(id, _)| *id == h.id);
        let kept = kept.and_then(|(_, state)| state.downcast_ref::<T>());
        kept.cloned().unwrap_or_else(|| {
            panic!(
                "fernim: {} cannot be restored, as it was not saved: call `sc.save(..)` before",
                self.scene.item_name(h)
            )
        })
    }

    /// Whether the top-level item `root` was visible when this animation starts. Of the other
    /// animations of the play, only those that have ended with it count, not those with
    /// something left to do to it: what one that starts at the same instant does in no time
    /// only counts if it is in a step before.
    fn is_in_sight(&self, root: ItemId) -> bool {
        let now = self.now();
        let claims = || {
            self.claims
                .iter()
                .enumerate()
                .filter(|(_, c)| c.root == root)
        };
        let has_ended = |animation: usize| {
            let mut its = claims().filter(|(_, c)| c.animation == animation);
            its.all(|(_, c)| c.since < now && c.to <= now)
        };
        let counts = |(i, c): &(usize, &Claim)| {
            self.before.iter().any(|steps| steps.contains(i)) || has_ended(c.animation)
        };
        let mut claims = claims().peekable();
        if claims.peek().is_none() && root.0 as usize >= self.known {
            // added with an item of this play, by its description
            let track = self.scene.timeline.track(root);
            return track.is_some_and(|t| t.visible_at((now as f32).next_down().into()));
        }
        match claims.find(|c| !counts(c)) {
            Some((_, c)) => c.was_visible,
            None => {
                let h = Handle::<()>::new(root, self.scene.timeline.scene_id());
                self.scene.is_shown(h)
            }
        }
    }

    /// How the last claim goes with what is recorded of its item.
    fn slot(&self) -> Slot {
        let Some((last, before)) = self.claims.split_last() else {
            return Slot::Last;
        };
        if before.iter().all(|c| last.can_follow(c)) {
            Slot::AmongEnds
        } else {
            Slot::Last
        }
    }

    /// Validates the segment, records it, and returns `(from, to)` in scene time.
    pub(super) fn claim<T: Item>(
        &mut self,
        h: Handle<T>,
        offset: f32,
        duration: f32,
    ) -> (f64, f64) {
        self.claim_for(h, offset, duration, false)
    }

    /// [`claim`](Self::claim), and whether it is for removing `h`.
    fn claim_for<T>(
        &mut self,
        h: Handle<T>,
        offset: f32,
        duration: f32,
        clears: bool,
    ) -> (f64, f64) {
        let name = self.scene.item_name(h);
        assert!(
            offset.is_finite() && offset >= 0.0,
            "fernim: invalid offset {offset} for {name}"
        );
        assert!(
            duration.is_finite() && duration >= 0.0,
            "fernim: invalid duration {duration} for {name}"
        );
        let begin = self.at(f64::from(offset));
        let end = if self.paces.is_empty() {
            begin + f64::from(duration) * self.scale
        } else {
            self.at(f64::from(offset) + f64::from(duration))
        };
        // the start may be off too
        assert!(
            end <= self.duration + 2.0 * END_EPS,
            "fernim: segment of {name} ends at +{end}s, after its play (+{}s)",
            self.duration
        );
        // within the tolerance it is clipped to the end of the play: no segment goes past the final cursor
        let begin = self.seam(begin.min(self.duration));
        let end = self.seam(end.min(self.duration)).max(begin);
        let (root, paths) = self.scene.root_and_paths(h);
        self.show_unseen(Some(root), self.now());
        let claim = Claim {
            root,
            paths,
            from: self.start + begin,
            to: self.start + end,
            animation: self.animation,
            since: self.now(),
            was_visible: self.scene.root_entry(root).1,
            clears,
        };
        if let Some(other) = self.claims.iter().find(|c| c.conflicts(&claim)) {
            let why = if clears || other.clears {
                ": `Clear` removes it while another one animates it; leave it out with \
                 `Clear().keep(..)`, or play one after the other"
                    .to_owned()
            } else {
                self.scene.why_not_both(root).unwrap_or_default()
            };
            let line = self.scene.where_played();
            panic!("fernim: two animations target {name} at the same time{why}{line}");
        }
        let span = (claim.from, claim.to);
        self.claims.push(claim);
        span
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(from: f64, to: f64) -> Claim {
        p(&[], from, to)
    }

    fn p(path: &[usize], from: f64, to: f64) -> Claim {
        ps(&[path], from, to)
    }

    fn ps(paths: &[&[usize]], from: f64, to: f64) -> Claim {
        Claim {
            root: ItemId(0),
            paths: paths.iter().map(|p| p.to_vec()).collect(),
            from,
            to,
            animation: 0,
            since: from,
            was_visible: true,
            clears: false,
        }
    }

    #[test]
    fn conflict_rules() {
        assert!(c(0.0, 2.0).conflicts(&c(1.0, 3.0)));
        assert!(!c(0.0, 1.0).conflicts(&c(1.0, 2.0)));
        assert!(c(0.0, 1.0).conflicts(&c(0.5, 0.5)));
        assert!(!c(0.0, 1.0).conflicts(&c(1.0, 1.0)));
        assert!(!c(0.0, 1.0).conflicts(&c(0.0, 0.0)));
        assert!(!c(0.5, 0.5).conflicts(&c(0.5, 0.5)));
        let other = Claim {
            root: ItemId(1),
            ..c(0.0, 1.0)
        };
        assert!(!c(0.0, 1.0).conflicts(&other));
        // parts: a prefix conflicts, disjoint parts don't
        assert!(c(0.0, 1.0).conflicts(&p(&[1], 0.0, 1.0)));
        assert!(p(&[1], 0.0, 1.0).conflicts(&p(&[1, 0], 0.5, 1.0)));
        assert!(p(&[1], 0.0, 1.0).conflicts(&p(&[1], 0.0, 1.0)));
        assert!(!p(&[0], 0.0, 1.0).conflicts(&p(&[2], 0.0, 1.0)));
        assert!(!p(&[1, 0], 0.0, 1.0).conflicts(&p(&[1, 1], 0.0, 1.0)));
        assert!(!p(&[1], 0.0, 1.0).conflicts(&p(&[1], 1.0, 2.0)));
        // several paths: they conflict if any pair is related by prefix
        assert!(ps(&[&[0], &[1]], 0.0, 1.0).conflicts(&p(&[1], 0.0, 1.0)));
        assert!(ps(&[&[0], &[2, 1]], 0.0, 1.0).conflicts(&ps(&[&[3], &[2]], 0.5, 1.0)));
        assert!(ps(&[&[0], &[2]], 0.0, 1.0).conflicts(&c(0.0, 1.0)));
        assert!(!ps(&[&[0], &[2]], 0.0, 1.0).conflicts(&ps(&[&[1], &[3]], 0.0, 1.0)));
        assert!(!ps(&[&[0, 1], &[2]], 0.0, 1.0).conflicts(&ps(&[&[0, 0], &[1]], 0.0, 1.0)));
    }
}
