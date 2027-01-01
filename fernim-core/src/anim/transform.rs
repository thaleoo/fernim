//! [`Transform`], [`ReplacementTransform`] and [`FadeTransform`].

use super::create::scale_points;
use super::fields::{fields, written};
use super::path::{check_placed_alike, way_to};
use super::{Animation, timing_methods};
use crate::item::{Fading, VItem, Visual, align_vitems_arc};
use crate::math::arc::check_arc;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;
use glam::Vec3;

/// Morphs `a`'s root into `b`'s root. `b` is only read; its visibility doesn't change.
///
/// The two roots are aligned with [`align_vitems`](crate::item::align_vitems) for the
/// morph; at the end `a.root()` is `b.root()` (geometry and style), unless they are linked.
/// In an arc, outlines with the same number of curves keep the order of their points
/// instead: see [`path_arc`](Self::path_arc).
///
/// A handle from [`Handle::parts`](crate::timeline::Handle::parts) is the exception:
/// its pieces take `b`'s children (or `b` itself if it has points but no
/// children), as described there.
///
/// If `a` and `b` do not have the same [`Placement`](crate::item::Placement), `a`
/// has that of `b` from the start, but it starts where the camera of the scene sees
/// it in that moment. What the updaters of `a` do to it does not count: clear them
/// before ([`Scene::clear_updaters`](crate::scene::Scene::clear_updaters)). If the
/// camera moves in the same `play`, write its animation before this one.
///
/// If `b` is linked to a coordinate system
/// ([`Scene::attach`](crate::scene::Scene::attach)), `a` ends in what is seen of
/// it when the morph ends. A change of the system that is written later in the
/// same `play` is not in it. For that, link both items to the system in the
/// same way: both attached, or both pinned at the same distance. When the system
/// has moved in the same `play`, two things are approximate: the place of a part
/// of a pinned item, if the morph changes the center of the item, and an `a`
/// that follows the system in its own way ([`Visual::follow`]) if `b` does not. If
/// the placements differ and the system was scaled or turned, or its range became wider
/// or narrower, the first is so from the start.
///
/// A [`Graph`](crate::coords::Graph) is not sampled again while it turns into
/// something else, only stretched. To change the x range of its axes in the
/// same `play`, write that before the morph: `a` then ends in `b` as it is in
/// the range of that moment. If the range goes on changing after the morph, `a`
/// is only stretched; with [`ReplacementTransform`](struct@ReplacementTransform), `b` is sampled.
/// Written after the morph, the change is not known to it, and `a` ends in the old range.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Square(2.0));
/// let b = Circle(1.0).on(&mut sc);
/// sc.play(Transform(a, b));
/// assert_eq!(sc.get(a), sc.get(b));
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Transform<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl<A: Visual, B: Visual> Transform<A, B> {
    /// Morphs `a` into `b` (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item = A>, b: impl IntoTarget<Item = B>) -> Self {
        Self {
            a: a.into_target(),
            b: b.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            path_arc: 0.0,
        }
    }

    timing_methods!("smooth");

    /// Makes every point go along an arc of `angle` radians instead of a straight line
    /// (default `0.0`), as in [`VItem::interpolate_arc`](crate::item::VItem::interpolate_arc).
    ///
    /// With a positive angle they turn counterclockwise: what goes to the right passes
    /// below, and what goes to the left, above. So two items that swap places do not
    /// go through each other.
    ///
    /// Two outlines with the same number of curves are paired in the order of their
    /// points, and not from their nearest corners as in a straight line. So a square that
    /// ends turned by `angle` turns on the way and keeps its size.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Dot(LEFT));
    /// let b = Dot(RIGHT).on(&mut sc);
    /// sc.play(Transform(a, b).path_arc(PI));
    /// let half = sc.finish().eval_item(a, 0.5).unwrap();
    /// assert!((half.center() - DOWN).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[track_caller]
    pub fn path_arc(mut self, angle: f32) -> Self {
        check_arc(angle);
        self.path_arc = angle;
        self
    }
}

/// Records the morph of `a` towards `b`'s root. At the end it leaves exactly `b`'s root or, if
/// one of them is linked, the root with which `a` looks like `b`. Returns `a`'s original state.
fn record_morph<A: Visual, B: Visual>(
    rec: &mut Recorder,
    a: Handle<A>,
    b: Handle<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
) -> A {
    // `a` turns into what is seen of `b` at the end, also if it goes on by itself
    rec.catch_up(b, duration);
    let s = rec.state(a).clone();
    let (mut start, mut target) = rec.morph_ends(a, b, duration);
    // It is no longer the graph of its function, not even if it goes through
    // something like it, such as the first half of a line.
    if rec.is_graph(a) {
        start.marks.clear();
        target.marks.clear();
    }
    let (from, to) = align_vitems_arc(&start, &target, path_arc);
    let last = target.clone();
    let base = s.clone();
    rec.animate(a, 0.0, duration, rate, move |t: f32| {
        let mut o = base.clone();
        *o.root_mut() = from.interpolate_arc(&to, t, path_arc);
        o.turned_into_another();
        o
    });
    let mut end = s.clone();
    *end.root_mut() = target;
    end.turned_into_another();
    rec.set_state(a, duration, end);
    rec.keep_moving(a, b, &last, duration);
    s
}

fields!(Transform [A, B] { "from": a, "to": b }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "path_arc": path_arc = 0.0);

impl<A: Visual, B: Visual> Animation for Transform<A, B> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.a = scene.resolve(&self.a).into_target();
        self.b = scene.resolve(&self.b).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (a, b) = (rec.resolve(&self.a), rec.resolve(&self.b));
        record_morph(rec, a, b, self.duration, self.rate, self.path_arc);
    }
}

/// Like [`Transform`](struct@Transform), but at the end hides `a` and shows `b`.
///
/// `a` keeps its original state while hidden, so a later
/// [`Scene::show`](crate::scene::Scene::show) displays it as before.
///
/// Linked items work as in [`Transform`](struct@Transform): to change the system in the same
/// `play`, link both to it as described there, or `b` jumps when it is shown.
/// Between graphs, write a change of the x range before this.
///
/// If `a` is a coordinate system, what is linked to it goes with it and stays
/// there while `a` is hidden. It does not follow `b`, and goes back if `a` is
/// shown again. To replace it too, do it in the same `play`, written after the
/// system, or later. If `a` and `b` have the same ranges, linking it to `b` is
/// enough. An updater that reads `a` sees it back in its original state: make it
/// read `b` from then on.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Axes());
/// let b = sc.add_hidden(Axes().size(6.0, 3.0));
/// let curve = sc.add(a.plot(f32::sin));
/// let dot = sc.add(Dot(ORIGIN).pin(a.at(2.0, 1.0)));
/// let cos = sc.add_hidden(b.plot(f32::cos));
/// sc.play((ReplacementTransform(a, b), ReplacementTransform(curve, cos)));
/// sc.pin(dot, b);
/// sc.play(b.anim().shift(UP));
/// assert!((sc.get(dot).center() - sc.get(b).c2p(2.0, 1.0)).length() < 1e-4);
/// ```
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Square(2.0));
/// let b = sc.add_hidden(Circle(1.0));
/// sc.play(ReplacementTransform(a, b));
/// sc.wait(1.0);
/// let tl = sc.finish();
/// assert!(tl.eval_item(a, 1.5).is_none());
/// assert!(tl.eval_item(b, 1.5).is_some());
/// ```
#[must_use = "it does nothing until it is played"]
pub struct ReplacementTransform<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl<A: Visual, B: Visual> ReplacementTransform<A, B> {
    /// Morphs `a` into `b`, then swaps them (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item = A>, b: impl IntoTarget<Item = B>) -> Self {
        Self {
            a: a.into_target(),
            b: b.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            path_arc: 0.0,
        }
    }

    timing_methods!("smooth");

    /// Makes every point go along an arc of `angle` radians instead of a straight line
    /// (default `0.0`): see [`Transform::path_arc`].
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[track_caller]
    pub fn path_arc(mut self, angle: f32) -> Self {
        check_arc(angle);
        self.path_arc = angle;
        self
    }
}

fields!(ReplacementTransform [A, B] { "from": a, "to": b }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "path_arc": path_arc = 0.0);

impl<A: Visual, B: Visual> Animation for ReplacementTransform<A, B> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.a = scene.resolve(&self.a).into_target();
        self.b = scene.resolve(&self.b).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (a, b) = (rec.resolve(&self.a), rec.resolve(&self.b));
        let orig = record_morph(rec, a, b, self.duration, self.rate, self.path_arc);
        rec.replace(a, self.duration, orig);
        rec.show(b, self.duration);
    }
}

/// Turns a copy of `a` into `b`, and leaves `a` as it is.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Square(1.0).shift(LEFT * 3.0));
/// let b = Circle(0.5).shift(RIGHT * 3.0).on(&mut sc);
/// sc.play(TransformFromCopy(a, b));
/// let tl = sc.finish();
/// assert_eq!(tl.eval_item(a, 0.5).unwrap().center(), LEFT * 3.0);
/// assert!(tl.eval_item(b, 0.5).unwrap().center().length() < 1e-4);
/// assert_eq!(tl.eval_item(b, 1.0).unwrap().center(), RIGHT * 3.0);
/// ```
///
/// It is `b` that comes from the place and the shape of `a`, in its own layer. There is no copy
/// left on the scene, so doing it to several from the same one needs no names:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sun = sc.add(Circle(1.0));
/// let planets = [LEFT, UP, RIGHT].map(|p| Dot(p * 3.0).on(&mut sc));
/// sc.play(planets.map(|planet| TransformFromCopy(sun, planet)));
/// ```
#[must_use = "it does nothing until it is played"]
pub struct TransformFromCopy<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl<A: Visual, B: Visual> TransformFromCopy<A, B> {
    /// Turns a copy of `a` into `b` (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item = A>, b: impl IntoTarget<Item = B>) -> Self {
        Self {
            a: a.into_target(),
            b: b.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            path_arc: 0.0,
        }
    }

    timing_methods!("smooth");

    /// Makes every point go along an arc of `angle` radians instead of a straight line
    /// (default `0.0`): see [`Transform::path_arc`].
    ///
    /// # Panics
    ///
    /// If `angle` is not finite or is a full turn or more, in either direction.
    #[track_caller]
    pub fn path_arc(mut self, angle: f32) -> Self {
        check_arc(angle);
        self.path_arc = angle;
        self
    }
}

fields!(TransformFromCopy [A, B] { "from": a, "to": b }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "path_arc": path_arc = 0.0);

impl<A: Visual, B: Visual> Animation for TransformFromCopy<A, B> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.a = scene.resolve(&self.a).into_target();
        self.b = scene.resolve(&self.b).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (a, b) = (rec.resolve(&self.a), rec.resolve(&self.b));
        let (duration, arc) = (self.duration, self.path_arc);
        let end = rec.state(b).clone();
        let (mut from, mut to) = rec.copy_ends(a, b);
        if rec.is_graph(b) {
            from.marks.clear();
            to.marks.clear();
        }
        let first = from.clone();
        let (from, to) = align_vitems_arc(&from, &to, arc);
        rec.animate(b, 0.0, duration, self.rate, move |t: f32| {
            let mut o = end.clone();
            if t != 1.0 {
                *o.root_mut() = from.interpolate_arc(&to, t, arc);
                o.turned_into_another();
            }
            o
        });
        rec.keep_moving(b, a, &first, duration);
    }
}

/// Turns `a` into `b` by fading one out while the other one comes in, both on the way from the
/// place and the size of `a` to those of `b`.
///
/// It is for two items that have little to do with each other, such as a picture and a text, for
/// which the way of a [`ReplacementTransform`](struct@ReplacementTransform) makes no sense.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Square(1.0).shift(LEFT * 3.0));
/// let b = Circle(1.0).shift(RIGHT * 3.0).on(&mut sc);
/// sc.play(FadeTransform(a, b));
/// let tl = sc.finish();
/// let [x, y] = [a, b].map(|h| tl.eval_item(h, 0.5).unwrap());
/// assert!((x.center() - y.center()).length() < 1e-4);
/// assert!((x.width() - 1.5).abs() < 1e-4 && (y.width() - 1.5).abs() < 1e-4);
/// ```
///
/// Each one is stretched to the width and the height of the other one. At the end `a` is hidden,
/// with the state it had, and `b` is as it was. Their places and sizes are those of the moment when
/// the animation starts.
///
/// # Panics
///
/// When played, if they do not have the same [`Placement`](crate::item::Placement), if
/// they are the same item, or if one is a part of the other.
#[must_use = "it does nothing until it is played"]
pub struct FadeTransform<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
}

impl<A: Visual, B: Visual> FadeTransform<A, B> {
    /// Fades from `a` to `b` (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item = A>, b: impl IntoTarget<Item = B>) -> Self {
        Self {
            a: a.into_target(),
            b: b.into_target(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

fields!(FadeTransform [A, B] { "from": a, "to": b }
    "duration": duration = 1.0, "rate": rate = Rate::default());

/// The size of what is drawn of `v`, or zero.
fn size(v: &VItem) -> Vec3 {
    v.bounding_box().map_or(Vec3::ZERO, |(lo, hi)| hi - lo)
}

/// What takes an item of the size `from` to the size `to`, by its center. What has no width stays
/// without it.
fn stretch_to(from: Vec3, to: Vec3) -> Vec3 {
    let by = |from: f32, to: f32| if from > 0.0 { to / from } else { 1.0 };
    Vec3::new(by(from.x, to.x), by(from.y, to.y), by(from.z, to.z))
}

/// Moves the root `v` with the center `c` a part of `way`, and stretches it a part of `by`.
fn go(v: &mut VItem, c: Vec3, way: Vec3, by: Vec3, part: f32) {
    if part == 0.0 {
        return;
    }
    let k = Vec3::ONE.lerp(by, part);
    if k.x == k.y && k.y == k.z {
        scale_points(v, c, k.x);
    } else {
        v.map_points(&|p| c + (p - c) * k);
    }
    v.shift(way * part);
}

impl<A: Visual, B: Visual> Animation for FadeTransform<A, B> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.a = scene.resolve(&self.a).into_target();
        self.b = scene.resolve(&self.b).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (a, b) = (rec.resolve(&self.a), rec.resolve(&self.b));
        check_placed_alike(
            &[
                (rec.name(a), rec.placements(a)),
                (rec.name(b), rec.placements(b)),
            ],
            "fade between",
        );
        let duration = self.duration;
        let (from, to) = (rec.state(a).clone(), rec.state(b).clone());
        let (size_a, size_b) = (size(from.root()), size(to.root()));
        // both before anything is recorded
        let (way_a, way_b) = (way_to(rec, a, b), way_to(rec, b, a));
        let orig = from.clone();
        let (center, by) = (from.root().center(), stretch_to(size_a, size_b));
        rec.animate(a, 0.0, duration, self.rate.clone(), move |t: f32| {
            let mut o = from.clone();
            go(o.root_mut(), center, way_a, by, t);
            o.root_mut().fade(Fading::Out(1.0 - t));
            o
        });
        rec.replace(a, duration, orig);
        let (center, by) = (to.root().center(), stretch_to(size_b, size_a));
        rec.animate(b, 0.0, duration, self.rate, move |t: f32| {
            let mut o = to.clone();
            go(o.root_mut(), center, way_b, by, 1.0 - t);
            o.root_mut().fade(Fading::In(t));
            o
        });
    }
}

crate::short::short! {
    TransformFromCopy [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> TransformFromCopy<A, B>;
    FadeTransform [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> FadeTransform<A, B>;
    Transform [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> Transform<A, B>;
    ReplacementTransform [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> ReplacementTransform<A, B>;
}
