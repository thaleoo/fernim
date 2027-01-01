//! Movements of whole items: [`MoveAlongPath`], [`Swap`] and [`Cycle`].

use super::fields::{fields, written};
use super::{Animation, Subjects, timing_methods};
use crate::item::{Placement, VItem, Visual};
use crate::math::arc::{ArcStep, check_arc};
use crate::math::bezier::bezier;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;
use glam::Vec3;
use std::f32::consts::PI;

/// In how many pieces each curve is measured for an even speed.
const PIECES: usize = 128;

/// Takes the center of an item along the curves of another one, which can be hidden and
/// stays so.
///
/// The path is the curves of `path` and of all of its descendants, one after another. It
/// is that of the moment when the animation starts, without what its updaters do: what
/// changes it from that moment on does not count, and what had started before counts as
/// finished. The item jumps to its first point and stays at the last one. Progress is
/// clamped to `[0, 1]`.
///
/// Every curve takes the same time, as in [`Create`](struct@super::Create). So with the same
/// duration and rate, and a path that is a single item, it goes at the tip of what is
/// drawn. With [`even_speed`](Self::even_speed) the time goes by length.
///
/// If both are linked to the same axes ([`Scene::attach`], [`Scene::pin`]), they follow
/// them, also if they change in the same `play`. A [`Graph`](crate::coords::Graph) is
/// drawn again for the new range, and the item goes on over the part that there was. A
/// part of a pinned item follows them only if they stay still in that `play`.
///
/// It is the center that goes along the path, also if the item is pinned by another
/// point.
///
/// The points of the path are positions for the item. If it is
/// [fixed](crate::item::Placement::Screen) on the screen, they are places in the frame,
/// so the path should be fixed too.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let curve = sc.add_hidden(axes.plot(f32::sin));
/// let dot = sc.add(Dot(ORIGIN).pin(axes.at(-6.0, 0.28)));
/// sc.play((Create(curve), MoveAlongPath(dot, curve)));
/// let end = sc.get(axes).c2p(6.0, 6f32.sin());
/// assert!((sc.get(dot).center() - end).length() < 1e-4);
///
/// sc.play(MoveAlongPath(dot, Circle(2.0)).duration(3.0));
/// assert!((sc.get(dot).center() - RIGHT * 2.0).length() < 1e-4);
/// ```
///
/// # Panics
///
/// When played, if the path has no curves.
#[must_use = "it does nothing until it is played"]
pub struct MoveAlongPath<T: Visual, P: Visual> {
    target: Target<T>,
    path: Target<P>,
    duration: f32,
    rate: Rate,
    even: bool,
}

impl<T: Visual, P: Visual> MoveAlongPath<T, P> {
    /// Moves `h` along `path` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>, path: impl IntoTarget<Item = P>) -> Self {
        Self {
            target: h.into_target(),
            path: path.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            even: false,
        }
    }

    timing_methods!("smooth");

    /// Gives each curve a time in proportion to its length, so that with the
    /// [`linear`](crate::math::rate::linear) rate the speed is always the same.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(ORIGIN));
    /// let path = Polyline(vec![ORIGIN, RIGHT, RIGHT * 4.0]);
    /// sc.play(MoveAlongPath(dot, path).even_speed().rate(linear));
    /// let half = sc.finish().eval_item(dot, 0.5).unwrap();
    /// assert!((half.center() - RIGHT * 2.0).length() < 1e-4);
    /// ```
    pub fn even_speed(mut self) -> Self {
        self.even = true;
        self
    }
}

fields!(MoveAlongPath [T, P] { "item": target, "path": path }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "even_speed": even = false);

impl<T: Visual, P: Visual> Animation for MoveAlongPath<T, P> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
        self.path = scene.resolve(&self.path).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (h, path) = (rec.resolve(&self.target), rec.resolve(&self.path));
        let Some(way) = Way::new(&rec.path_for(h, path), self.even) else {
            panic!("fernim: {} has no curves to move along", rec.name(path));
        };
        let from = rec.center_for(h, h);
        shift_along(rec, h, self.duration, self.rate, move |a| way.at(a) - from);
    }
}

/// Animates `h`, which at `a` is shifted by `by(a)` from where it starts. Its shape does
/// not change, so a [`Graph`](crate::coords::Graph) is still sampled.
fn shift_along<T: Visual>(
    rec: &mut Recorder,
    h: Handle<T>,
    duration: f32,
    rate: Rate,
    by: impl Fn(f32) -> Vec3 + Send + Sync + 'static,
) {
    let start = rec.state(h).clone();
    rec.animate(h, 0.0, duration, rate, move |a: f32| {
        let mut out = start.clone();
        out.root_mut().shift(by(a));
        out
    });
}

/// The curves of a path, of which there is at least one.
struct Way {
    curves: Vec<[Vec3; 4]>,
    /// The length of the path up to the end of each curve. Empty if all of them count
    /// the same.
    ends: Vec<f64>,
}

impl Way {
    /// The curves of the family of `path`, or `None` if there are none.
    fn new(path: &VItem, even: bool) -> Option<Self> {
        let family = path.family();
        let curves = family.iter().flat_map(|v| v.curves().chunks_exact(4));
        let curves: Vec<[Vec3; 4]> = curves.map(|c| [c[0], c[1], c[2], c[3]]).collect();
        let mut total = 0.0;
        let end = |c| {
            total += lengths(c)[PIECES - 1];
            total
        };
        let ends = if even {
            curves.iter().map(end).collect()
        } else {
            Vec::new()
        };
        (!curves.is_empty()).then_some(Self { curves, ends })
    }

    /// The point at `a`, clamped to `[0, 1]`.
    fn at(&self, a: f32) -> Vec3 {
        let last = self.curves.len() - 1;
        if a >= 1.0 {
            return self.curves[last][3];
        }
        let a = a.max(0.0);
        let Some(total) = self.ends.last() else {
            let x = a * self.curves.len() as f32;
            // between two curves it is still at the end of the first one, as `Create`
            let i = (x.ceil() as usize).clamp(1, last + 1) - 1;
            return bezier(&self.curves[i], x - i as f32);
        };
        let (i, rest, _) = locate(&self.ends, f64::from(a) * total);
        let (piece, rest, size) = locate(&lengths(&self.curves[i]), rest);
        // the first piece may have no length
        let part = if size > 0.0 { rest / size } else { 0.0 };
        let u = (piece as f64 + part) / PIECES as f64;
        bezier(&self.curves[i], u.min(1.0) as f32)
    }
}

/// The length of the curve up to the end of each of its pieces.
fn lengths(c: &[Vec3; 4]) -> [f64; PIECES] {
    let (mut from, mut length) = (c[0], 0.0);
    std::array::from_fn(|i| {
        let to = bezier(c, (i + 1) as f32 / PIECES as f32);
        length += from.as_dvec3().distance(to.as_dvec3());
        from = to;
        length
    })
}

/// The first interval that gets to `x`, of those that end at `ends` and start at `0`: its
/// index, how far into it `x` is, and its size.
fn locate(ends: &[f64], x: f64) -> (usize, f64, f64) {
    let i = ends.partition_point(|end| *end < x).min(ends.len() - 1);
    let start = if i == 0 { 0.0 } else { ends[i - 1] };
    (i, x - start, ends[i] - start)
}

/// Takes the center of each of two items to where that of the other one is, in an arc.
///
/// They turn counterclockwise, a quarter of a turn by default, so they do not go
/// through each other unless they are large for the distance between them.
///
/// The centers are those of the moment when the animation starts, without what
/// updaters do. An item that is linked to some axes ([`Scene::attach`], [`Scene::pin`])
/// follows them from its new place. For that reason, some axes and an item linked to them
/// are not exchanged: the item also gets the movement of the axes. A part of a pinned
/// item changes places exactly only if the axes stay still in that `play`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(Square(1.0));
/// let b = sc.add(Circle(0.5).shift(RIGHT * 3.0));
/// sc.play(Swap(a, b));
/// assert!((sc.get(a).center() - RIGHT * 3.0).length() < 1e-4);
/// assert!(sc.get(b).center().length() < 1e-4);
/// ```
///
/// # Panics
///
/// When played, if they do not have the same [`Placement`](crate::item::Placement), if
/// they are the same item, or if one is a part of the other.
#[must_use = "it does nothing until it is played"]
pub struct Swap<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl<A: Visual, B: Visual> Swap<A, B> {
    /// Swaps `a` and `b` (1 s, `smooth`).
    pub fn new(a: impl IntoTarget<Item = A>, b: impl IntoTarget<Item = B>) -> Self {
        Self {
            a: a.into_target(),
            b: b.into_target(),
            duration: 1.0,
            rate: Rate::default(),
            path_arc: PI / 2.0,
        }
    }

    timing_methods!("smooth");

    /// Sets the angle of the arc in radians (default `PI / 2.0`). With `0.0` they go in a
    /// straight line, and with a negative one, clockwise.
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

fields!(Swap [A, B] { "item": a, "with": b }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "path_arc": path_arc = PI / 2.0;
    checked path_arc);

impl<A: Visual, B: Visual> Animation for Swap<A, B> {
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
            "swap",
        );
        // both before anything is recorded
        let (way_a, way_b) = (way_to(rec, a, b), way_to(rec, b, a));
        let (duration, angle) = (self.duration, self.path_arc);
        let along = |way: Vec3| move |t| ArcStep::new(angle, t).part_of(way);
        shift_along(rec, a, duration, self.rate.clone(), along(way_a));
        shift_along(rec, b, duration, self.rate, along(way_b));
    }
}

/// From the center of `a` to that of `b`, as `a` has to be recorded. Both are centers of
/// what is seen: if the axes have turned, that of what is recorded for `a` is another point.
pub(super) fn way_to<A: Visual, B: Visual>(rec: &Recorder, a: Handle<A>, b: Handle<B>) -> Vec3 {
    rec.center_for(a, b) - rec.center_for(a, a)
}

/// Panics if the pieces of these items, with their names, do not have the same placement.
#[track_caller]
pub(super) fn check_placed_alike(items: &[(String, Vec<Placement>)], what: &str) {
    let of_each = |(name, all): &(String, Vec<Placement>)| {
        all.iter().map(|p| (name.clone(), *p)).collect::<Vec<_>>()
    };
    let all: Vec<_> = items.iter().flat_map(of_each).collect();
    let Some((first, placement)) = all.first() else {
        return;
    };
    if let Some((_, other)) = all.iter().find(|(_, p)| p != placement) {
        // the one that differs may be a piece of the first one
        let another = all.iter().find(|(name, p)| p != placement && name != first);
        let name = another.map_or(&items[items.len() - 1].0, |(name, _)| name);
        panic!(
            "fernim: cannot {what} {first} and {name}, whose placements are not the same: \
             {placement:?} and {other:?}"
        );
    }
}

/// An item of any type, for what moves several of them.
#[doc(hidden)]
pub trait Mover: Send + Sync {
    /// See [`Animation::prepare`].
    fn prepare(&mut self, scene: &mut Scene);
    /// Its handle, only to say which item it is.
    fn handle(&self, rec: &mut Recorder) -> Handle<VItem>;
    /// Its name and its placements.
    fn placed(&self, rec: &mut Recorder) -> (String, Vec<Placement>);
    /// Where the center of `of` has to be recorded to be seen where that of this one is.
    fn center_for(&self, rec: &mut Recorder, of: Handle<VItem>) -> Vec3;
    /// Moves it along an arc of `angle`, all of `way`.
    fn go(&self, rec: &mut Recorder, duration: f32, rate: Rate, way: Vec3, angle: f32);
    /// The item, for a file.
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written;
}

impl<T: Visual> Mover for Target<T> {
    fn prepare(&mut self, scene: &mut Scene) {
        *self = scene.resolve(&*self).into_target();
    }

    fn handle(&self, rec: &mut Recorder) -> Handle<VItem> {
        let h = rec.resolve(self);
        Handle::new(h.id, h.scene)
    }

    fn placed(&self, rec: &mut Recorder) -> (String, Vec<Placement>) {
        let h = rec.resolve(self);
        (rec.name(h), rec.placements(h))
    }

    fn center_for(&self, rec: &mut Recorder, of: Handle<VItem>) -> Vec3 {
        let h = rec.resolve(self);
        rec.center_for(of, h)
    }

    fn go(&self, rec: &mut Recorder, duration: f32, rate: Rate, way: Vec3, angle: f32) {
        let h = rec.resolve(self);
        let along = move |t| ArcStep::new(angle, t).part_of(way);
        shift_along(rec, h, duration, rate, along);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        crate::file::value(self)
    }
}

/// Several items change places in a circle: the center of each one goes to that of the next one,
/// and that of the last one to that of the first one.
///
/// They come in a tuple of 2 to 12, an array or a `Vec`: see [`Subjects`]. Two of them do what
/// [`Swap`](struct@Swap) does, and one alone stays where it is.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let square = sc.add(Square(1.0).shift(LEFT * 3.0));
/// let circle = sc.add(Circle(0.5));
/// let star = sc.add(Star(5, 1.0).shift(RIGHT * 3.0));
/// sc.play(Cycle((square, circle, star)));
/// assert!((sc.get(square).center() - ORIGIN).length() < 1e-4);
/// assert!((sc.get(star).center() - LEFT * 3.0).length() < 1e-4);
/// ```
///
/// They go along arcs of a quarter of a turn, counterclockwise. The centers are those of the
/// moment when the animation starts, and what is linked to some axes does as in
/// [`Swap`](struct@Swap).
///
/// # Panics
///
/// When played, if they do not have the same [`Placement`], or if one of them is twice or is a part
/// of another.
#[must_use = "it does nothing until it is played"]
pub struct Cycle {
    items: Vec<Box<dyn Mover>>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl Cycle {
    /// Moves each of `items` to the place of the next one (1 s, `smooth`).
    pub fn new(items: impl Subjects) -> Self {
        Self::of(items.movers())
    }

    pub(crate) fn of(items: Vec<Box<dyn Mover>>) -> Self {
        Self {
            items,
            duration: 1.0,
            rate: Rate::default(),
            path_arc: PI / 2.0,
        }
    }

    timing_methods!("smooth");

    /// Sets the angle of the arcs in radians (default `PI / 2.0`). With `0.0` they go in straight
    /// lines, and with a negative one, clockwise.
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

impl Animation for Cycle {
    crate::anim::takes_rate!();

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let items = self.items.iter().map(|item| item.written());
        let mut fields = crate::file::Fields::default();
        fields.put("items", &items.collect::<Result<Vec<_>, _>>()?)?;
        fields.put_unless("duration", &self.duration, &1.0)?;
        fields.put_unless("rate", &self.rate, &Rate::default())?;
        fields.put_unless("path_arc", &self.path_arc, &(PI / 2.0))?;
        Ok(fields.named("Cycle"))
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.items.iter_mut().for_each(|item| item.prepare(scene));
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let placed: Vec<_> = self.items.iter().map(|item| item.placed(rec)).collect();
        check_placed_alike(&placed, "cycle");
        // all of them before anything is recorded
        let next = self.items.iter().cycle().skip(1);
        let mut ways = Vec::new();
        for (item, next) in self.items.iter().zip(next) {
            let h = item.handle(rec);
            ways.push(next.center_for(rec, h) - item.center_for(rec, h));
        }
        for (item, way) in self.items.iter().zip(ways) {
            item.go(rec, self.duration, self.rate.clone(), way, self.path_arc);
        }
    }
}

crate::short::short! {
    MoveAlongPath [T: Visual, P: Visual] (
        h: impl IntoTarget<Item = T>,
        path: impl IntoTarget<Item = P>
    ) -> MoveAlongPath<T, P>;
    Swap [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> Swap<A, B>;
    Cycle (items: impl Subjects) -> Cycle;
}
