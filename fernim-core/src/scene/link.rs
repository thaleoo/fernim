//! Links: items that follow a coordinate system.
//!
//! A link is a patch that applies after the item's own animation and before its
//! updaters. It takes the item from where its coordinates were in a reference
//! map to where they are now. [`Scene::renew_links`] keeps the reference up to
//! date, so that own animations are measured in the scene and not in old axes.

use std::any::Any;
use std::borrow::Cow;

use super::Target;
use super::{Kind, Scene, State};
use crate::anim::{AnimBuilder, Trace};
use crate::coords::redraw::{NEAR, distance};
use crate::coords::{
    Anchor, CoordChange, CoordMap, CoordSystem, Graph, Place, PlaceKind, SystemRef,
};
use crate::item::{IntoItem, Item, VItem, Visual, for_family_mut};
use crate::math::rate::Rate;
use crate::timeline::track::{AnyTrack, PartOps, Patch, PatchFilter, PatchKind, Sel, Track, WHOLE};
use crate::timeline::{Evaluator, Handle, ItemId};
use glam::Vec3;

/// How a linked item follows its system.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// Every point goes with its coordinates.
    Attach,
    /// The whole item is shifted with one point, which is its center minus
    /// this offset.
    Pin(Vec3),
}

type OpenFn = fn(&mut dyn AnyTrack, f32, SystemRef, CoordMap, How) -> usize;

/// The link of a root item.
pub(super) struct Link {
    system: SystemRef,
    how: How,
    /// Where the coordinates were when the item's own state was recorded.
    reference: CoordMap,
    /// The open patch in the track of the item.
    patch: usize,
    /// [`open`] for the type of the item.
    open: OpenFn,
    /// The root of a state of the item.
    ops: PartOps,
}

impl Link {
    #[cfg(feature = "files")]
    pub(super) fn ops(&self) -> PartOps {
        self.ops
    }

    /// Where its system is at the time of `ev`, if the link moves the item then and there
    /// is a way back.
    fn moved(&self, ev: &mut Evaluator) -> Option<CoordMap> {
        let now = self.system.read(ev)?;
        (now.moved_from(&self.reference) && !now.is_squashed()).then_some(now)
    }
}

/// Adds a link patch to `track`, whose items are `T`, and returns its index.
fn open<T: Visual>(
    track: &mut dyn AnyTrack,
    from: f32,
    system: SystemRef,
    reference: CoordMap,
    how: How,
) -> usize {
    let track = track
        .as_any_mut()
        .downcast_mut::<Track<T>>()
        .expect("fernim: linked item does not match its track type");
    track.push_patch(Patch {
        from,
        until: None,
        rate: Rate::default(),
        kind: PatchKind::Link,
        apply: Box::new(move |item: &mut T, cx| {
            if let Some(now) = cx.coord_map(system)
                && now.moved_from(&reference)
            {
                carry(item, how, &CoordChange::new(reference.clone(), now));
            }
        }),
    })
}

fn carry<T: Visual>(item: &mut T, how: How, change: &CoordChange) {
    match how {
        How::Attach => change.carry(item, |i| i.root_mut(), |i| i.follow(change)),
        How::Pin(offset) => {
            if let Some(by) = pin_shift(item.root(), offset, change) {
                item.root_mut().shift(by);
            }
        }
    }
}

/// How far `change` moves something pinned. `None` without points, as when
/// `Create` starts, because there is no center.
fn pin_shift(root: &VItem, offset: Vec3, change: &CoordChange) -> Option<Vec3> {
    let (lo, hi) = root.bounding_box()?;
    let p = (lo + hi) * 0.5 - offset;
    Some(change.apply(p) - p).filter(|by| by.is_finite())
}

/// What [`Scene::add`] and [`Scene::add_hidden`] take.
///
/// Every [`IntoItem`] is one: items and geometry builders. So are descriptions
/// that need the scene to become an item, such as the result of
/// [`ItemExt::pin`](crate::item::ItemExt::pin). Animations take them too, if they can be
/// cloned: see [`IntoTarget`](super::IntoTarget).
///
/// ```
/// use fernim_core::prelude::*;
///
/// /// A dot at coordinates of some axes, with the color of their x axis.
/// struct Mark(Handle<Axes>, f32, f32);
///
/// impl Addable for Mark {
///     type Item = VItem;
///     fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
///         let color = scene.get(self.0).root().children[1].children[0].stroke.paint.color();
///         let dot = Dot(ORIGIN).color(color);
///         dot.pin(self.0.at(self.1, self.2)).add_to(scene, visible)
///     }
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().stroke(BLUE, 2.0));
/// let mark = sc.add(Mark(axes, 1.0, 1.0));
/// assert_eq!(sc.get(mark).fill.paint, BLUE.into());
/// ```
pub trait Addable {
    /// The item type stored in the scene.
    type Item: Item;
    /// Adds the item to `scene` at the cursor, hidden unless `visible`.
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Self::Item>;
}

impl<I: IntoItem> Addable for I {
    type Item = I::Item;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<I::Item> {
        scene.add_item(self.into_item(), visible)
    }
}

/// Adding an item at the end of its description, so that the variable is the item.
/// All that [`Scene::add`] takes has this method.
pub trait OnScene: Addable + Sized {
    /// Adds the item to `scene`, hidden, and gives its handle. It is
    /// [`Scene::add_hidden`] written at the end.
    ///
    /// It is for what is used more than once: the handle can be copied, so it goes in any
    /// number of animations and updaters. An animation shows the item, and so does
    /// [`Scene::show`]. For something to be seen from the start there is [`Scene::add`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// fn sine(sc: &mut Scene) {
    ///     let axes = Axes().on(sc);
    ///     let curve = axes.plot(f32::sin).stroke(BLUE, 4.0).on(sc);
    ///     sc.play(Create(axes));
    ///     sc.play(Create(curve));
    ///     sc.play((FadeOut(axes), FadeOut(curve)));
    /// }
    /// # sine(&mut Scene::new(SceneConfig::default()));
    /// ```
    ///
    /// What is used only once does not need it: `sc.play(Create(Circle(1.0)))`.
    ///
    /// # Without it
    ///
    /// An animation keeps the item that it is given, so using the variable again does not
    /// compile:
    ///
    /// ```compile_fail,E0382
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let circle = Circle(1.0); // `.on(&mut sc)` is missing
    /// sc.play(Create(circle));
    /// sc.play(FadeOut(circle)); // error[E0382]: use of moved value: `circle`
    /// ```
    ///
    /// Nor does what only something that is in the scene has:
    ///
    /// ```compile_fail,E0277
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let circle = Circle(1.0);
    /// sc.play(circle.anim().shift(UP)); // error[E0277]: this `Circle` is not in the scene yet
    /// ```
    ///
    /// For the first one, the compiler suggests `circle.clone()`. That compiles, but a clone is another item:
    /// a second circle would fade out, and the first one would stay. What is missing is
    /// `.on(sc)`.
    ///
    /// # Panics
    ///
    /// As [`Scene::add`].
    #[must_use = "the item is hidden until its handle is used; `sc.add(..)` shows it at once"]
    #[track_caller]
    fn on(self, scene: &mut Scene) -> Handle<Self::Item> {
        scene.add_hidden(self)
    }

    // What only something that is in the scene has. They are here for the message of the compiler,
    // which would be that there is no such method. With `&mut self` they come after any method of
    // the same name that an item has.

    /// [`Handle::anim`], with [`on`](Self::on) before it.
    #[doc(hidden)]
    fn anim(&mut self) -> AnimBuilder<Self::Item>
    where
        Self: InScene,
    {
        unreachable!()
    }

    /// [`Handle::part`], with [`on`](Self::on) before it.
    #[doc(hidden)]
    fn part(&mut self, _: &[usize]) -> Target<VItem>
    where
        Self: InScene,
    {
        unreachable!()
    }

    /// [`Handle::trace`], with [`on`](Self::on) before it.
    #[doc(hidden)]
    fn trace(&mut self) -> Trace
    where
        Self: InScene,
    {
        unreachable!()
    }
}

impl<A: Addable> OnScene for A {}

/// What is in a scene. Nothing that can be added to one is.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this `{Self}` is not in the scene yet",
    label = "only what is in the scene has this method",
    note = "add it with `.on(sc)` at its end, and use what that gives: `let x = Circle(1.0).on(sc);`"
)]
pub trait InScene {}

impl<T> InScene for Handle<T> {}

/// An item that will be linked to a coordinate system when it is added; see
/// [`ItemExt::attach`](crate::item::ItemExt::attach) and [`pin`](crate::item::ItemExt::pin).
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Linked<I> {
    item: I,
    /// `None` attaches it.
    pin: Option<Option<Vec3>>,
    system: SystemRef,
}

impl<I> Linked<I> {
    /// `item`, attached to `system`, or pinned if there is a `pin`.
    pub(crate) fn to(item: I, system: SystemRef, pin: Option<Option<Vec3>>) -> Self {
        Self { item, pin, system }
    }

    /// The same link of what `f` makes of the item.
    pub(crate) fn map(self, f: impl FnOnce(I) -> I) -> Self {
        Self {
            item: f(self.item),
            ..self
        }
    }
}

impl<I: IntoItem> Addable for Linked<I>
where
    I::Item: Visual,
{
    type Item = I::Item;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<I::Item> {
        let mut item = self.item.into_item();
        #[cfg(feature = "files")]
        let is = scene.described(&item);
        if let Some(Some(coords)) = self.pin {
            let map = scene.map_at(self.system, scene.time());
            item.root_mut().move_to(map.point_of(coords));
        }
        let h = scene.quietly(|scene| {
            let h = scene.add_item(item, visible);
            scene.link(h, self.system, self.pin);
            h
        });
        #[cfg(feature = "files")]
        if let Some(is) = is {
            scene.said_linked(h, visible, is, (self.system, self.pin));
        }
        h
    }
}

impl Scene {
    /// Makes `h` follow the coordinate system `to` from the cursor on, bending
    /// and stretching with it: each point stays at its coordinates when the
    /// system moves or changes its range. For curves and areas. For things that
    /// keep their size, such as dots and labels, use [`Scene::pin`].
    ///
    /// It does not move `h`, which can be hidden, and can still be animated on
    /// its own, even in the same `play` that changes the system: the link
    /// applies on top of its animation and under its updaters. Each `play`,
    /// [`set`](Scene::set) or [`simulate`](Scene::simulate) starts from the item
    /// as it is seen and is measured in units of the scene, whatever the system
    /// did before.
    ///
    /// An item has one link: a new one replaces it. [`Scene::detach`] ends it.
    ///
    /// If the system is squashed into a line or a point, the item is squashed
    /// with it, and comes back when the system does. What is done to the item
    /// meanwhile is recorded, but not seen until then. An item that is linked
    /// while the system is squashed stays as it is, and follows the system from
    /// the first `play` that starts with it unsquashed.
    ///
    /// While recording, the result of a simulation is not known. After one of
    /// `to` has stopped, linking an item takes the place where the simulation
    /// began for that of the system, so the item moves at once; link before
    /// the simulation starts.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let line = sc.add(Line(ORIGIN, UR));
    /// sc.attach(line, axes);
    /// sc.play((axes.anim().x_range(-3.0..=3.0, 1.0), line.anim().color(RED)));
    /// assert!((sc.get(line).width() - 2.0).abs() < 1e-4);
    /// sc.play(line.anim().shift(RIGHT)); // one unit of the scene
    /// assert!((sc.get(line).left() - RIGHT - UP * 0.5).length() < 1e-4);
    /// ```
    ///
    /// Items that are linked to each other in a circle make
    /// [`Timeline::frame_at`](crate::timeline::Timeline::frame_at) return
    /// [`EvalError::Cycle`](crate::timeline::EvalError::Cycle).
    ///
    /// # Panics
    ///
    /// If `h` is a part or is being simulated, or if `h` or `to` come from a
    /// different scene.
    #[track_caller]
    pub fn attach<T: Visual, S: CoordSystem>(&mut self, h: Handle<T>, to: Handle<S>) {
        self.link(h, SystemRef::new(to), None);
        self.said_link(h, SystemRef::new(to), None);
    }

    /// Makes `h` follow a coordinate from the cursor on. It is only moved: it
    /// keeps its size, its rotation and its distance to the coordinate. For
    /// dots and labels.
    ///
    /// `at` is a coordinate such as `axes.at(2.0, 1.0)`, or the handle of the
    /// system for the coordinate where the center of `h` is. In everything
    /// else it works as [`Scene::attach`], and it does not move `h` either:
    /// [`ItemExt::pin`](crate::item::ItemExt::pin) is what places an item at a coordinate.
    ///
    /// Animating `h` moves the coordinate it is pinned to, not the distance. If
    /// a label is pinned half a unit above a point, `move_to(axes.at(..))`
    /// takes it to half a unit above the new one. `move_to` with a point of the
    /// scene is for its center, and it follows what is then half a unit below.
    /// To change the distance, pin it again.
    ///
    /// Whatever else changes the center moves the coordinate too: moving a part
    /// of `h`, a [`Transform`](struct@crate::anim::Transform) into something wider, a
    /// number that gains digits. Pin it again after that.
    ///
    /// During [`Create`](struct@crate::anim::Create) or [`Write`](struct@crate::anim::Write)
    /// the center is that of what is drawn so far, so a wide label drifts a
    /// little if the system changes its scale at the same time. So it does with any other
    /// animation that moves the center on its way, such as
    /// [`GrowFromEdge`](struct@crate::anim::GrowFromEdge). With [`FadeIn`](struct@crate::anim::FadeIn)
    /// it does not.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// let label = sc.add(Square(0.2));
    /// sc.set(label, |l| {
    ///     l.shift(RIGHT * 2.0 + UP * 0.5);
    /// });
    /// sc.pin(label, axes.at(2.0, 0.0));
    /// sc.play(axes.anim().x_range(0.0..=4.0, 1.0).scale(2.0));
    /// let gap = sc.get(label).center() - sc.get(axes).c2p(2.0, 0.0);
    /// assert!((gap - UP * 0.5).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// As [`Scene::attach`].
    #[track_caller]
    pub fn pin<T: Visual>(&mut self, h: Handle<T>, at: impl Into<Anchor>) {
        let at = at.into();
        self.link(h, at.system, Some(at.coords));
        self.said_link(h, at.system, Some(at.coords));
    }

    /// Ends the link of `h` at the cursor. The item stays where it is seen.
    /// Does nothing if it has no link.
    ///
    /// The result of a simulation of `h` is not known while recording, as in
    /// [`Scene::stop_simulation`]: if one has stopped and the system has changed
    /// since it began, `h` goes back to the state it had then.
    ///
    /// # Panics
    ///
    /// If `h` is a part, is being simulated or comes from a different scene.
    #[track_caller]
    pub fn detach<T: Visual>(&mut self, h: Handle<T>) {
        self.unlink(h);
        self.refresh_baked();
        self.said_detach(h);
    }

    /// Replaces the link of `h`. `pin` is `None` to attach it, or the
    /// coordinates to pin it to, which default to those of its center.
    #[track_caller]
    pub(crate) fn link<T: Visual>(
        &mut self,
        h: Handle<T>,
        system: SystemRef,
        pin: Option<Option<Vec3>>,
    ) {
        self.check_system(system);
        self.unlink(h);
        let t = self.time();
        let reference = self.map_at(system, t);
        let how = match pin {
            None => How::Attach,
            Some(None) => How::Pin(Vec3::ZERO),
            Some(Some(c)) => {
                let root = self.state(h).root();
                // without points there is no center to measure from
                let there = reference.point_of(c);
                let gap = |_| root.center() - there;
                How::Pin(root.bounding_box().map_or(Vec3::ZERO, gap))
            }
        };
        let track = self
            .timeline
            .track_mut(h.id)
            .expect("fernim: missing track");
        let patch = open::<T>(track, t, system, reference.clone(), how);
        *self.link_mut(h.id) = Some(Box::new(Link {
            system,
            how,
            reference,
            patch,
            open: open::<T>,
            ops: PartOps::of::<T>(),
        }));
        self.refresh_baked();
    }

    /// Records `h` where its link has it, and ends the link.
    #[track_caller]
    fn unlink<T: Visual>(&mut self, h: Handle<T>) {
        self.timeline.check_handle(h);
        assert!(
            self.timeline.part(h.id).is_none(),
            "fernim: {} is a part; link its item instead",
            self.timeline.name_of(h.id)
        );
        let t = self.time();
        self.check_order(h.id, t);
        self.hand_back();
        self.renew_links(Some(h.id));
        // Not renewed because the system is squashed, but what is seen has to
        // stay without the link.
        if let Some(link) = self.link_of(h.id) {
            let mut ev = Evaluator::current(&self.timeline, t, self.current_states());
            let now = link.system.read(&mut ev);
            if now.is_some_and(|now| now.moved_from(&link.reference)) {
                let state = self.linked_state(h.id, self.root_state(h.id), &mut ev);
                if ev.error.is_none() {
                    self.record_root_state(h.id, t, state);
                }
            }
        }
        if let Some(link) = self.link_mut(h.id).take()
            && let Some(track) = self.timeline.track_mut(h.id)
        {
            track.close_patch(link.patch, t);
        }
    }

    /// Records every linked item whose system has changed where it is seen
    /// (without updaters), and takes the present system as its reference.
    ///
    /// No frame changes: the link does nothing where both maps are equal. A
    /// squashed system is skipped, because the old reference is what brings
    /// the item back later. If it is the reference that is squashed, the item
    /// has not moved, and there is nothing to record: it only takes a new one.
    ///
    /// An item with a simulated state is skipped too, unless it is `forced`:
    /// the result is not known yet, and its link goes on applying to it.
    ///
    /// Nothing is done if an animation is adding an item: it was done when the `play` began,
    /// and the states may already be those of later instants.
    pub(super) fn renew_links(&mut self, forced: Option<ItemId>) {
        if self.in_animation {
            return;
        }
        let t = self.time();
        let linked: Vec<(ItemId, &Link)> = (0..self.entries.len())
            .map(|i| ItemId(i as u32))
            .filter_map(|id| Some((id, self.link_of(id)?)))
            .collect();
        if linked.is_empty() {
            return;
        }
        // What a system looks like does not depend on whether it has been
        // renewed itself, so the order of the items does not matter.
        let mut ev = Evaluator::current(&self.timeline, t, self.current_states());
        let mut renewed: Vec<(ItemId, CoordMap, Option<State>)> = Vec::new();
        for (id, link) in linked {
            let Some(now) = link.system.read(&mut ev) else {
                continue;
            };
            if now.is_squashed() || now == link.reference {
                continue;
            }
            if link.reference.is_squashed() {
                renewed.push((id, now, None));
            } else if !self.has_simulated_state(id, t, forced == Some(id)) {
                let state = self.linked_state(id, self.root_state(id), &mut ev);
                renewed.push((id, now, Some(state)));
            }
        }
        // In a cycle nobody is anywhere; the timeline reports it.
        if renewed.is_empty() || ev.error.is_some() {
            return;
        }
        for (id, now, state) in renewed {
            if let Some(state) = state {
                self.record_root_state(id, t, state);
            }
            let Kind::Root {
                link: Some(link), ..
            } = &mut self.entries[id.0 as usize].kind
            else {
                continue;
            };
            let track = self.timeline.track_mut(id).expect("fernim: missing track");
            track.close_patch(link.patch, t);
            link.patch = (link.open)(track, t, link.system, now.clone(), link.how);
            link.reference = now;
        }
        self.refresh_baked();
    }

    /// Whether what `root` looks like at `t` comes from a simulation, so it is
    /// not known while recording. If `only_running`, simulations that have
    /// stopped do not count.
    fn has_simulated_state(&self, root: ItemId, t: f32, only_running: bool) -> bool {
        let recorded = self.timeline.track(root).map(AnyTrack::segment_count);
        self.sims
            .iter()
            .any(|s| s.root == root && (s.covers(t) || !only_running && recorded == Some(s.index)))
    }

    /// `state`, which is of `root`, where its link has it at the time of `ev`.
    fn linked_state(&self, root: ItemId, state: &dyn Any, ev: &mut Evaluator) -> State {
        let track = self.timeline.track(root).expect("fernim: missing track");
        let mut state = track.clone_state(state);
        track.patch_any(state.as_mut(), ev.moment(), ev, PatchFilter::Links);
        state
    }

    /// The root of `id` recorded so far, where its link has it at `t`. `None` if its
    /// link does nothing then.
    pub(super) fn linked_root(&self, id: ItemId, t: f32) -> Option<VItem> {
        let (root, _) = self.timeline.resolve(id);
        let link = self.link_of(root)?;
        let mut ev = Evaluator::frame(&self.timeline, t);
        link.moved(&mut ev)?;
        let state = self.linked_state(root, self.root_state(root), &mut ev);
        (link.ops.root)(state.as_ref()).cloned()
    }

    /// Like [`linked_root`](Self::linked_root), but only what `h` has of it.
    pub(super) fn linked_view<T>(&self, h: Handle<T>, t: f32) -> Option<VItem> {
        let root = self.linked_root(h.id, t)?;
        let (_, sel) = self.timeline.resolve(h.id);
        sel.view(&root).map(Cow::into_owned)
    }

    /// See [`Recorder::target_state`](super::Recorder::target_state). `t` is
    /// when `a` has to look like `b`.
    pub(super) fn target_state<A: Item, B: Visual>(&self, a: Handle<A>, b: Handle<B>, t: f32) -> B {
        self.target_state_with(a, b, t, |_, _| false)
    }

    /// Like [`target_state`](Self::target_state), but does `edit` to the root of `b`
    /// before it is taken back through the link of `a`. `edit` returns whether it has
    /// changed something, and gets `t` if `b` is where its link has it then, or `None`
    /// if it is as it was recorded.
    pub(super) fn target_state_with<A: Item, B: Visual>(
        &self,
        a: Handle<A>,
        b: Handle<B>,
        t: f32,
        edit: impl FnOnce(&mut VItem, Option<f32>) -> bool,
    ) -> B {
        self.timeline.check_handle(a);
        let mut out = self.state(b).clone();
        if let Some(root) = self.state_through(a.id, b.id, out.root(), t, edit) {
            *out.root_mut() = root;
        }
        out
    }

    /// See [`Recorder::path_for`](super::Recorder::path_for). `state` is that of the
    /// root of `path`.
    pub(super) fn path_for<A: Item, P: Visual>(
        &self,
        h: Handle<A>,
        path: Handle<P>,
        state: &dyn Any,
        t: f32,
    ) -> VItem {
        let mut ev = Evaluator::frame(&self.timeline, t);
        let mut path = self.seen_with(h, path, state, &mut ev);
        // point by point: what is linked is not the path, but what goes along it
        path.map_points(&self.back_through(h, &mut ev));
        path
    }

    /// See [`Recorder::center_for`](super::Recorder::center_for).
    pub(super) fn center_for<A: Item, B: Visual>(
        &self,
        a: Handle<A>,
        b: Handle<B>,
        t: f32,
    ) -> Vec3 {
        let mut ev = Evaluator::frame(&self.timeline, t);
        let (root, _) = self.timeline.resolve(b.id);
        let b = self.seen_with(a, b, self.root_state(root), &mut ev);
        self.back_through(a, &mut ev)(b.center())
    }

    /// See [`Recorder::edge_of`](super::Recorder::edge_of).
    pub(super) fn edge_of<T: Visual>(&self, h: Handle<T>, direction: Vec3, t: f32) -> Vec3 {
        let mut ev = Evaluator::frame(&self.timeline, t);
        let (root, _) = self.timeline.resolve(h.id);
        let seen = self.seen_with(h, h, self.root_state(root), &mut ev);
        self.back_through(h, &mut ev)(seen.edge(direction))
    }

    /// What is seen of `other` at the time of `ev` if `state` is what is recorded for its
    /// root. But if `h` and it follow the same system and that is squashed, it is `other`
    /// as it is recorded: both are a point then, and have to be together when the system
    /// comes back.
    fn seen_with<A: Item, B: Visual>(
        &self,
        h: Handle<A>,
        other: Handle<B>,
        state: &dyn Any,
        ev: &mut Evaluator,
    ) -> VItem {
        let part = self.timeline.part(other.id);
        let ops = part.map_or_else(PartOps::of::<B>, |p| p.ops);
        let link = |id| self.link_of(self.timeline.resolve(id).0);
        if let (Some(x), Some(y)) = (link(h.id), link(other.id))
            && (x.system.id, &x.reference) == (y.system.id, &y.reference)
            && x.system.read(ev).is_some_and(|now| now.is_squashed())
        {
            return self.view_of(other.id, ops, state);
        }
        self.seen(other.id, ops, state, ev)
    }

    /// Takes the points where the center of `h` has to be seen at the time of `ev` to
    /// where it has to be recorded.
    fn back_through<T>(&self, h: Handle<T>, ev: &mut Evaluator) -> Box<dyn Fn(Vec3) -> Vec3> {
        let (root, sel) = self.timeline.resolve(h.id);
        let link = self.link_of(root);
        let Some((link, now)) = link.and_then(|link| Some((link, link.moved(ev)?))) else {
            return Box::new(|p| p);
        };
        let offset = match link.how {
            How::Attach => Vec3::ZERO,
            How::Pin(offset) if *sel == WHOLE => offset,
            How::Pin(offset) => {
                let by = self.pinned_by(link, root, offset, now);
                let by = by.unwrap_or_default();
                return Box::new(move |p| p - by);
            }
        };
        let back = CoordChange::new(now, link.reference.clone());
        Box::new(move |p| back.apply(p - offset) + offset)
    }

    /// How far `link` moves `root`, which is pinned, when its system is at `now`.
    fn pinned_by(&self, link: &Link, root: ItemId, offset: Vec3, now: CoordMap) -> Option<Vec3> {
        let there = CoordChange::new(link.reference.clone(), now);
        pin_shift((link.ops.root)(self.root_state(root))?, offset, &there)
    }

    /// What is seen of `id` at the time of `ev`, without its updaters, if `state` is what
    /// is recorded for its root, on which `ops` work.
    fn seen(&self, id: ItemId, ops: PartOps, state: &dyn Any, ev: &mut Evaluator) -> VItem {
        let (root, _) = self.timeline.resolve(id);
        let state = self.linked_state(root, state, ev);
        self.view_of(id, ops, state.as_ref())
    }

    /// What `id` has of `state`, which is of its root, on which `ops` work.
    fn view_of(&self, id: ItemId, ops: PartOps, state: &dyn Any) -> VItem {
        let (_, sel) = self.timeline.resolve(id);
        let view = (ops.root)(state).and_then(|v| sel.view(v));
        view.expect("fernim: missing part").into_owned()
    }

    /// `seen`, which is how `h` has to be seen at `t`, taken back through its link.
    pub(super) fn taken_back<T>(&self, h: Handle<T>, seen: VItem, t: f32) -> VItem {
        let edit = |v: &mut VItem, _: Option<f32>| {
            *v = seen;
            true
        };
        // it is always there: something was changed
        self.state_through(h.id, h.id, &VItem::empty(), t, edit)
            .unwrap_or_default()
    }

    /// Whether `id` is a whole [`Graph`]. Without marks it is not drawn again.
    pub(super) fn is_graph(&self, id: ItemId) -> bool {
        let (root, sel) = self.timeline.resolve(id);
        *sel == WHOLE && self.root_state(root).is::<Graph>()
    }

    /// See [`Recorder::start_state`](super::Recorder::start_state). With `edit`,
    /// [`Recorder::edit_state`](super::Recorder::edit_state).
    pub(super) fn start_state<T: Item>(&self, h: Handle<T>, t: f32, edit: bool) -> T {
        let mut out = self.state(h).clone();
        let (root, sel) = self.timeline.resolve(h.id);
        // Something pinned is only moved, whatever it has become.
        let Some(link) = self.link_of(root).filter(|l| l.how == How::Attach) else {
            return out;
        };
        let own = (link.ops.root)(self.root_state(root)).and_then(|v| sel.view(v));
        let own = own.expect("fernim: missing part");
        let seen = self.state_through(h.id, h.id, &own, t, |_, _| false);
        if let Some(seen) = seen.filter(|v| !edit || v.bounding_box().is_some()) {
            let out: &mut dyn Any = &mut out;
            let out = if self.timeline.part(h.id).is_some() {
                out.downcast_mut::<VItem>()
            } else {
                (link.ops.root_mut)(out)
            };
            *out.expect("fernim: handle does not match its item type") = seen;
        }
        out
    }

    /// The root of `b` as its link has it at `t`, taken back through the link
    /// of `a`, which will be applied on top of it. `None` if `own`, the root
    /// recorded for `b`, is what `a` needs. For `edit` see
    /// [`target_state_with`](Self::target_state_with).
    fn state_through(
        &self,
        a: ItemId,
        b: ItemId,
        own: &VItem,
        t: f32,
        edit: impl FnOnce(&mut VItem, Option<f32>) -> bool,
    ) -> Option<VItem> {
        // Where the systems are at `t`, and not at the end of what is recorded:
        // they may go on changing.
        let mut ev = Evaluator::frame(&self.timeline, t);
        let ((root_a, sel_a), (root_b, sel_b)) =
            (self.timeline.resolve(a), self.timeline.resolve(b));
        let (link_a, link_b) = (self.link_of(root_a), self.link_of(root_b));
        let whole = *sel_a == WHOLE && *sel_b == WHOLE;
        let same = root_a == root_b
            || match (link_a, link_b) {
                (None, None) => true,
                (Some(x), Some(y)) => {
                    x.system.id == y.system.id
                        && x.reference == y.reference
                        && x.how == y.how
                        && (whole || x.how == How::Attach)
                }
                _ => false,
            };
        // The link of `a` would do the same to `b` as its own, but only while
        // `a` is what it is: a graph stops being sampled again when it changes.
        if same && link_a.is_none_or(|link| link.moved(&mut ev).is_none()) {
            let mut out = own.clone();
            return edit(&mut out, None).then_some(out);
        }
        let mut seen = match link_b {
            Some(link) => self.seen(b, link.ops, self.root_state(root_b), &mut ev),
            None => own.clone(),
        };
        let edited = edit(&mut seen, Some(t));
        let Some(link) = link_a else {
            return Some(seen);
        };
        let Some(now) = link.moved(&mut ev) else {
            return Some(seen);
        };
        let by = match link.how {
            How::Attach => {
                let back = CoordChange::new(now.clone(), link.reference.clone());
                let mut out = seen.clone();
                back.carry(
                    &mut out,
                    |v| v,
                    |v| {
                        v.map_points(&|p| back.apply(p));
                    },
                );
                if self.is_graph(a) {
                    // An edit may take it through the old drawing, which is no
                    // reason to draw it again. Without marks it is only
                    // stretched.
                    out.marks.clear();
                    return Some(out);
                }
                // Whether `a` looks like `seen` with `v` as its state.
                let mut looks_right = |v: &VItem| {
                    let mut shown = self.shown_through(link, root_a, sel_a, v, Some(&mut ev));
                    let mut wanted = self.shown_through(link, root_a, sel_a, &seen, None);
                    if let Sel::Many(_) = sel_a {
                        // The pieces left over go to the nearest child, which
                        // may be another one in the reference.
                        let count = seen.children.len().max(1);
                        shown.children.truncate(count);
                        wanted.children.truncate(count);
                    }
                    distance(&shown, &wanted, &now) <= NEAR
                };
                if looks_right(&out) {
                    return Some(out);
                }
                // An item made from graphs may draw them again where it should
                // not. Without marks they are only stretched.
                let mut bare = out.clone();
                for_family_mut(&mut bare, &mut |v| v.marks.clear());
                if looks_right(&bare) {
                    return Some(bare);
                }
                // Stretching is not the way back for an item that follows in
                // its own way, such as a bar that keeps its width. If nothing
                // is right, `out` is the better guess.
                return (edited || !looks_right(own)).then_some(out);
            }
            How::Pin(offset) if *sel_a == WHOLE => {
                let back = CoordChange::new(now, link.reference.clone());
                pin_shift(&seen, offset, &back)
            }
            How::Pin(offset) => {
                // The item moves as a whole. Its center is taken from before
                // the morph, which may change it a little: also when it starts,
                // if the part gets another placement. It does not matter if the
                // system has only been shifted.
                self.pinned_by(link, root_a, offset, now).map(|by| -by)
            }
        };
        let mut out = seen;
        if let Some(by) = by {
            out.shift(by);
        }
        Some(out)
    }

    /// What is seen of the part `sel` of `root` if `v` is recorded there: as
    /// its link has it in `ev`, or without the link.
    fn shown_through(
        &self,
        link: &Link,
        root: ItemId,
        sel: &Sel,
        v: &VItem,
        ev: Option<&mut Evaluator>,
    ) -> VItem {
        let track = self.timeline.track(root).expect("fernim: missing track");
        let mut state = track.clone_state(self.root_state(root));
        (link.ops.write)(state.as_mut(), sel, v.clone());
        if let Some(ev) = ev {
            track.patch_any(state.as_mut(), ev.moment(), ev, PatchFilter::Links);
        }
        let shown = (link.ops.root)(state.as_ref()).and_then(|r| sel.view(r));
        shown.expect("fernim: missing part").into_owned()
    }

    /// The distance that `h` keeps to the coordinates `to`, if it is pinned to
    /// their system. Zero for its parts.
    pub(super) fn pin_offset<T>(&self, h: Handle<T>, to: &Place) -> Vec3 {
        let (root, sel) = self.timeline.resolve(h.id);
        match (&to.0, self.link_of(root)) {
            (PlaceKind::Coords(p), Some(link)) if link.system.id == p.system.id => match link.how {
                How::Pin(offset) if *sel == WHOLE => offset,
                _ => Vec3::ZERO,
            },
            _ => Vec3::ZERO,
        }
    }

    /// The point `to` for an animation of `h` that starts at `t`.
    ///
    /// If `h` is linked to the system of `to`, the point is where the
    /// coordinates were in the reference, and the link takes it from there.
    pub(super) fn place<T>(&self, h: Handle<T>, to: &Place, t: f32) -> Vec3 {
        let p = match &to.0 {
            PlaceKind::Point(p) => return *p,
            PlaceKind::Coords(p) => *p,
            PlaceKind::Found(_, at) => return at.expect("fernim: a place that was not looked up"),
        };
        self.check_system(p.system);
        let (root, _) = self.timeline.resolve(h.id);
        match self.link_of(root) {
            Some(link) if link.system.id == p.system.id => link.reference.point_of(p.coords),
            _ => self.map_at(p.system, t).point_of(p.coords),
        }
    }

    /// Where the coordinates of `system` are for the points of the state of `h`, in an animation
    /// that starts at `t`: as in [`place`](Self::place).
    pub(super) fn map_for<T>(&self, h: Handle<T>, system: SystemRef, t: f32) -> CoordMap {
        self.check_system(system);
        let (root, _) = self.timeline.resolve(h.id);
        match self.link_of(root) {
            Some(link) if link.system.id == system.id => link.reference.clone(),
            _ => self.map_at(system, t),
        }
    }

    #[track_caller]
    pub(super) fn check_place(&self, to: &Place) {
        if let PlaceKind::Coords(p) = &to.0 {
            self.check_system(p.system);
        }
    }

    /// Where the coordinates of `system` are, from the states recorded so far
    /// and the links and updaters active at `t`.
    #[track_caller]
    pub(super) fn map_at(&self, system: SystemRef, t: f32) -> CoordMap {
        self.check_system(system);
        let mut ev = Evaluator::current(&self.timeline, t, self.current_states());
        system.read(&mut ev).expect("fernim: system without state")
    }

    #[track_caller]
    fn check_system(&self, system: SystemRef) {
        let h: Handle<()> = Handle::new(system.id, system.scene);
        self.timeline.check_handle(h);
    }

    fn link_of(&self, root: ItemId) -> Option<&Link> {
        match &self.entries[root.0 as usize].kind {
            Kind::Root { link, .. } => link.as_deref(),
            Kind::Part { .. } => None,
        }
    }

    fn link_mut(&mut self, root: ItemId) -> &mut Option<Box<Link>> {
        match &mut self.entries[root.0 as usize].kind {
            Kind::Root { link, .. } => link,
            Kind::Part { .. } => unreachable!("fernim: a part is not a root"),
        }
    }
}
