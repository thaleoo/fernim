//! [`TransformMatchingShapes`]: a transformation where the shapes in common travel.

use super::fields::{fields, written};
use super::{Animation, timing_methods};
use crate::item::{Placed, VItem, Visual, align_vitems_arc};
use crate::math::arc::check_arc;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use glam::Vec3;

/// How far apart, as a fraction of their size, are at most the points of two shapes that are the
/// same.
const SAME: f32 = 2e-3;

/// Turns `a` into `b` while the shapes that both have travel to their new place.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = sc.add(vgroup![Square(1.0).shift(LEFT), Star(5, 1.0).shift(RIGHT)]);
/// let b = vgroup![Star(5, 1.0).shift(LEFT * 3.0), Circle(1.0), Square(2.0).shift(RIGHT * 3.0)];
/// let b = b.on(&mut sc);
/// // the star and the square change places, and the circle appears
/// sc.play(TransformMatchingShapes(a, b));
/// let tl = sc.finish();
/// let half = tl.eval_item(a, 0.5).unwrap();
/// assert!((half.children[1].center().x + 1.0).abs() < 1e-3); // the star, from 1 to -3
/// ```
///
/// # What is matched
///
/// The pieces are all that has points in each item, also inside of groups in groups. Two of them
/// match if they have the same outline: the same curves in the same order, but for where they are
/// and how large they are. The color does not count, and a shape that is turned is another one.
/// Each piece of `a`, in order, goes with the first one of `b` that matches and is free.
///
/// What is left of `a` fades out towards the center of `b`, and what is left of `b` comes in from
/// that of `a`, over the rest.
///
/// It works with any items, such as two texts. For texts and formulas, `TransformMatchingStrings`
/// of `fernim-text` pairs what is written instead, so it does not take one `a` for another.
///
/// # What is recorded
///
/// Only `a` moves. At the end it is hidden, with the state it had, and `b` is shown, as in
/// [`ReplacementTransform`](struct@super::ReplacementTransform). If they do not have the same
/// [`Placement`](crate::item::Placement) or are linked to coordinates, it is also as there.
///
/// Parts of `a` that were hidden stay so during the animation.
#[must_use = "it does nothing until it is played"]
pub struct TransformMatchingShapes<A: Visual, B: Visual> {
    a: Target<A>,
    b: Target<B>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl<A: Visual, B: Visual> TransformMatchingShapes<A, B> {
    /// Turns `a` into `b` (1 s, `smooth`).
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

    /// Makes every piece go along an arc of `angle` radians instead of a straight line (default
    /// `0.0`): see [`Transform::path_arc`](super::Transform::path_arc).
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

fields!(TransformMatchingShapes [A, B] { "from": a, "to": b }
    "duration": duration = 1.0, "rate": rate = Rate::default(), "path_arc": path_arc = 0.0;
    checked path_arc);

/// `v` without its children.
fn alone(v: &VItem) -> VItem {
    VItem {
        children: Vec::new(),
        ..v.clone()
    }
}

/// The pieces of `v`, without children. Each has the placement that it inherits from inside of `v`.
fn pieces(v: &VItem) -> Vec<VItem> {
    fn add(v: &VItem, above: Option<Placed>, out: &mut Vec<VItem>) {
        let own = v.placement.map(|_| Placed::of(v, Placed::World));
        let placed = own.or(above);
        if !v.points.is_empty() {
            let mut piece = alone(v);
            if let Some(placed) = placed {
                placed.set_on(&mut piece);
            }
            out.push(piece);
        }
        v.children.iter().for_each(|c| add(c, placed, out));
    }
    let mut out = Vec::new();
    if !v.points.is_empty() {
        out.push(alone(v));
    }
    v.children.iter().for_each(|c| add(c, None, &mut out));
    out
}

/// The points of `v` from its center and in parts of its size, if they are curves.
fn outline(v: &VItem) -> Option<Vec<Vec3>> {
    if !v.kind.is_curves() {
        return None;
    }
    let (lo, hi) = v.bounding_box()?;
    let size = (hi - lo).max_element();
    (size.is_finite() && size > 0.0).then(|| {
        let center = (lo + hi) / 2.0;
        v.points.iter().map(|p| (*p - center) / size).collect()
    })
}

/// Which piece of `b` each one of `a` goes with.
fn matches(a: &[VItem], b: &[VItem]) -> Vec<Option<usize>> {
    let outlines: Vec<_> = b.iter().map(outline).collect();
    let mut free = vec![true; b.len()];
    let find = |piece: &VItem| {
        let shape = outline(piece)?;
        let found = (0..b.len()).find(|&j| {
            free[j]
                && b[j].points.len() == piece.points.len()
                && b[j].subpath_starts == piece.subpath_starts
                && outlines[j].as_ref().is_some_and(|other| {
                    let mut points = shape.iter().zip(other);
                    points.all(|(p, q)| p.abs_diff_eq(*q, SAME))
                })
        })?;
        free[found] = false;
        Some(found)
    };
    a.iter().map(find).collect()
}

/// `v` where `to` is, if that is somewhere, and not seen.
fn faded_at(v: &VItem, to: Option<Vec3>) -> VItem {
    let mut v = v.clone();
    if let Some(to) = to {
        v.move_to(to);
    }
    v.scale_opacity(0.0);
    v
}

/// What each piece of an item turns into, which are asked for in order.
struct Plan<'a> {
    pairs: std::slice::Iter<'a, Option<usize>>,
    into: &'a [VItem],
    /// The center of the other item.
    center: Option<Vec3>,
    angle: f32,
}

impl Plan<'_> {
    fn next(&mut self) -> Option<&VItem> {
        self.pairs.next().copied().flatten().map(|j| &self.into[j])
    }

    /// Something like `v`, with the pieces that those of `v` turn into. `root` is the other item
    /// if `v` is a whole one.
    fn like(&mut self, v: &VItem, root: Option<&VItem>) -> VItem {
        let mut out = VItem::empty();
        if !v.points.is_empty() {
            out = self.next().cloned().unwrap_or(out);
        }
        if let Some(root) = root {
            (out.placement, out.pivot) = (root.placement, root.pivot);
        }
        out.children = v.children.iter().map(|c| self.like(c, None)).collect();
        out
    }

    /// `v` and what it turns into, with the same children.
    fn morph(&mut self, v: &VItem, root: Option<&VItem>) -> (VItem, VItem) {
        let from = alone(v);
        let (center, angle) = (self.center, self.angle);
        let (mut from, mut to) = if v.points.is_empty() {
            let mut to = from.clone();
            if let Some(root) = root {
                to = alone(root);
                to.points.clear();
                to.subpath_starts.clone_from(&from.subpath_starts);
                to.kind = from.kind.clone();
            }
            (from, to)
        } else if let Some(other) = self.next() {
            // the points of the same outline go each to its own
            if other.points.len() == from.points.len() {
                (from, other.clone())
            } else {
                align_vitems_arc(&from, other, angle)
            }
        } else {
            let to = faded_at(&from, center);
            (from, to)
        };
        if let Some(root) = root {
            (to.placement, to.pivot) = (root.placement, root.pivot);
        }
        for child in &v.children {
            let (a, b) = self.morph(child, None);
            from.children.push(a);
            to.children.push(b);
        }
        (from, to)
    }
}

impl<A: Visual, B: Visual> Animation for TransformMatchingShapes<A, B> {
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
        let (duration, angle) = (self.duration, self.path_arc);
        rec.catch_up(b, duration);
        let orig = rec.state(a).clone();
        let mut target = rec.target_state(a, b, duration).root().clone();
        let mut start = rec.start_state(a).root().clone();
        if rec.is_graph(a) {
            start.marks.clear();
            target.marks.clear();
        }
        let into = pieces(&target);
        let pairs = matches(&pieces(&start), &into);
        let center = |v: &VItem| v.bounding_box().map(|_| v.center());
        let mut plan = Plan {
            pairs: pairs.iter(),
            into: &into,
            center: center(&target),
            angle,
        };
        let like = plan.like(&start, Some(&target));
        rec.place_like(a, &mut start, &like);

        plan.pairs = pairs.iter();
        let (mut from, mut to) = plan.morph(&start, Some(&target));
        let from_center = center(&start);
        let is_free = |j: &usize| !pairs.contains(&Some(*j));
        let mut fresh = (0..into.len())
            .filter(is_free)
            .map(|j| (faded_at(&into[j], from_center), into[j].clone()));
        if rec.is_several_parts(a) {
            // the root is not written back, so they go with the last part
            let (more_from, more_to): (Vec<_>, Vec<_>) = fresh.unzip();
            if let (false, Some(last_from), Some(last_to)) =
                (more_from.is_empty(), from.children.pop(), to.children.pop())
            {
                let with = |last: VItem, more: Vec<VItem>| {
                    VItem::group(std::iter::once(last).chain(more).collect())
                };
                from.children.push(with(last_from, more_from));
                to.children.push(with(last_to, more_to));
            }
        } else {
            for (a, b) in &mut fresh {
                from.children.push(a);
                to.children.push(b);
            }
        }

        let base = orig.clone();
        rec.animate(a, 0.0, duration, self.rate, move |t: f32| {
            let mut o = base.clone();
            *o.root_mut() = from.interpolate_arc(&to, t, angle);
            o.turned_into_another();
            o
        });
        rec.replace(a, duration, orig);
        rec.show(b, duration);
    }
}

crate::short::short! {
    TransformMatchingShapes [A: Visual, B: Visual] (
        a: impl IntoTarget<Item = A>,
        b: impl IntoTarget<Item = B>
    ) -> TransformMatchingShapes<A, B>;
}
