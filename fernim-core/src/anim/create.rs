//! Drawing animations, such as [`Create`] and [`Write`], and those that make an item grow, such
//! as [`GrowFromCenter`].

use super::fade::hide_restoring;
use super::fields::{fields, written};
use super::several::takes_several;
use super::{Animation, timing_methods};
use crate::coords::Place;
use crate::item::interpolate::respread;
use crate::item::rod::Rod;
use crate::item::{Fading, Kind, VItem, Visual, for_family_mut};
use crate::math::bezier::subdivide_bezier;
use crate::math::rate::Rate;
use crate::scene::{IntoTarget, Recorder, Scene, Target};
use crate::timeline::Handle;
use glam::Vec3;
use std::sync::Arc;

/// Upper bound of [`Write`]'s lag between consecutive leaves, as a fraction of each leaf's time slice.
const WRITE_LAG: f32 = 0.2;

/// From this many leaves on, [`Write`] defaults to 2 s instead of 1 s.
const LONG_WRITE_LEAVES: usize = 15;

/// Trims the points of a node (without children) to the fraction `a` of its curves: the
/// same as [`partial_range`] from `0`.
pub(crate) fn partial_points(v: &mut VItem, a: f32) {
    partial_range(v, 0.0, a);
}

/// Trims the points of a node (without children) to those of its curves between the
/// fractions `from` and `to`. If `to` is not after `from`, none is left.
///
/// Every curve counts the same; those at the ends are cut with `subdivide_bezier`.
/// Colors along the stroke are cut with them. Points that are not curves stay as they are.
pub(crate) fn partial_range(v: &mut VItem, from: f32, to: f32) {
    let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
    let n = v.curves().len() / 4;
    if n == 0 || from <= 0.0 && to >= 1.0 {
        return;
    }
    let start = from * n as f32;
    // a `to` that is not a number leaves nothing
    let end = (to * n as f32).max(start);
    let first = (start as usize).min(n);
    let mut points = Vec::new();
    // where each curve that is left was
    let mut left = Vec::new();
    for (i, c) in v.points.chunks_exact(4).enumerate().skip(first) {
        let i = i as f32;
        let (a, b) = (start.max(i), end.min(i + 1.0));
        if a >= b {
            break;
        }
        let mut c = [c[0], c[1], c[2], c[3]];
        if b < i + 1.0 {
            c = subdivide_bezier(&c, b - i).0;
        }
        if a > i {
            c = subdivide_bezier(&c, (a - i) / (b - i)).1;
        }
        points.extend(c);
        left.push((a, b));
    }
    respread(v, n, &left);
    let kept = 4 * first..4 * first + points.len();
    v.subpath_starts.retain(|s| kept.contains(s));
    for s in &mut v.subpath_starts {
        *s -= kept.start;
    }
    if v.subpath_starts.first() != Some(&0) {
        v.subpath_starts.insert(0, 0);
    }
    v.points = points;
}

/// A node drawn up to `a`: partial stroke, and a fill and a backdrop that appear in the
/// second half. The triangles of a mesh appear one after another, and so do dots. A rod grows
/// from its start. An image and a view fade in.
fn draw_node(v: &mut VItem, a: f32) {
    if a < 1.0
        && let Some(rod) = Rod::of(v)
    {
        rod.drawn(a.max(0.0)).put(v);
        return;
    }
    match &mut v.kind {
        Kind::Curves => {
            partial_points(v, a);
            let k = (2.0 * a - 1.0).clamp(0.0, 1.0);
            v.fill.opacity *= k;
            v.scale_backdrop_opacity(k);
        }
        Kind::Mesh(topology) => {
            if a < 1.0 {
                *topology = Arc::new(topology.part(a.max(0.0)));
            }
        }
        Kind::Image(_)
        | Kind::Glow { .. }
        | Kind::Light(_)
        | Kind::View { .. }
        | Kind::Offscreen(_) => {
            v.scale_own_opacity(a.clamp(0.0, 1.0));
        }
        Kind::Dots { .. } => {
            let shown = f64::from(a.clamp(0.0, 1.0)) * v.points.len() as f64;
            v.points.truncate(shown as usize);
        }
    }
}

/// The whole family drawn up to `a`, with a partial stroke.
pub(crate) fn draw_family(v: &mut VItem, a: f32) {
    for_family_mut(v, &mut |n| draw_node(n, a));
}

/// Draws an item's stroke along its curves, then fades its fill and its backdrop in
/// during the second half. A [mesh](crate::item::Kind::Mesh) is uncovered triangle by
/// triangle, in the order they have: a [`Surface`](struct@crate::item::Surface) row by row. A
/// [`Line3D`](struct@crate::item::Line3D) and an [`Arrow3D`](struct@crate::item::Arrow3D) grow
/// from their start.
/// [`Dots`](struct@crate::item::Dots) appear one after another, and an
/// [image](crate::item::ImageItem), a [`GlowDot`](struct@crate::item::GlowDot) or a
/// [view](crate::item::Kind::View) fades in.
/// Shows the item if it was hidden.
///
/// Progress is clamped to `[0, 1]` for the partial curves, so overshooting
/// rates such as `ease_in_out_back` are fine.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = Square(2.0).on(&mut sc);
/// sc.play(Create(sq).rate(linear));
/// let tl = sc.finish();
/// assert_eq!(tl.eval_item(sq, 0.25).unwrap().points.len(), 4); // 1 of 4 curves
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Create<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> Create<T> {
    /// Draws `h` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

fields!(Create [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default());

impl<T: Visual> Animation for Create<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut o = s.clone();
            o.draw_upto(a);
            o
        });
    }
}

/// The reverse of [`Create`](struct@Create); hides the item at the end.
///
/// Afterwards the item keeps its original state, so a later
/// [`Scene::show`](crate::scene::Scene::show) displays it whole.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let c = sc.add(Circle(1.0));
/// sc.play(Uncreate(c));
/// sc.wait(1.0);
/// assert!(sc.finish().eval_item(c, 1.5).is_none());
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Uncreate<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> Uncreate<T> {
    /// Undraws `h` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

fields!(Uncreate [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default());

impl<T: Visual> Animation for Uncreate<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let orig = s.clone();
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut o = s.clone();
            o.draw_upto(1.0 - a);
            o
        });
        hide_restoring(rec, h, self.duration, orig);
        rec.undrawn(h, self.duration);
    }
}

/// Draws every leaf's outline, then fades its fill in. Works on a whole family
/// at once, with no lag between leaves; [`Write`](struct@Write) is the staggered version.
///
/// A leaf is a family member that has points; groups only carry children and
/// are left alone. For a leaf at local progress `p`:
///
/// | `p`          | points                | stroke                                   | fill opacity            |
/// |--------------|-----------------------|------------------------------------------|-------------------------|
/// | `0`          | none                  | 1 px (at 1080), in the leaf's fill color | `0`                     |
/// | `0.25`       | half of the curves    | 1 px, in the leaf's fill color           | `0`                     |
/// | `0.5`        | all                   | 1 px, in the leaf's fill color           | `0`                     |
/// | `0.75`       | all                   | halfway to the original                  | half of the original    |
/// | `1`          | all                   | the original                             | the original            |
///
/// That is for [curves](crate::item::Kind::Curves). A leaf of another kind fades
/// in as a whole from `0` to `1`.
///
/// The temporary stroke uses the fill color, with the alpha the fill had. A
/// leaf without a visible fill keeps its own stroke color instead. A backdrop
/// appears with the fill. At the end
/// the leaf's original style is restored exactly. Progress is clamped to
/// `[0, 1]`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = Square(2.0).fill(RED, 1.0);
/// let h = sc.add_hidden(sq.clone());
/// sc.play(DrawBorderThenFill(h).rate(linear));
/// let tl = sc.finish();
/// let quarter = tl.eval_item(h, 0.25).unwrap();
/// assert_eq!(quarter.points.len(), 8); // 2 of 4 curves
/// assert_eq!(quarter.fill.opacity, 0.0);
/// assert_eq!(tl.eval_item(h, 1.0).unwrap(), sq.build());
/// ```
#[must_use = "it does nothing until it is played"]
pub struct DrawBorderThenFill<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> DrawBorderThenFill<T> {
    /// Draws `h` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

/// Width in pixels (at 1080) of the temporary outline.
const OUTLINE_WIDTH: f32 = 1.0;

/// One leaf at local progress `a`; see [`DrawBorderThenFill`]. One that is not made of
/// curves has no border, and fades in.
fn border_then_fill(v: &mut VItem, a: f32) {
    let a = a.clamp(0.0, 1.0);
    if v.points.is_empty() || a >= 1.0 {
        return;
    }
    match v.kind {
        Kind::Curves => {}
        Kind::Mesh(_)
        | Kind::Image(_)
        | Kind::Dots { .. }
        | Kind::Glow { .. }
        | Kind::Light(_)
        | Kind::View { .. }
        | Kind::Offscreen(_) => {
            return v.fade_own(Fading::In(a));
        }
    }
    let (stroke, width, fill) = (v.stroke.paint.clone(), v.stroke.width, v.fill.opacity);
    let mut filling = v.fill.paint.of_region();
    filling.scale_alpha(fill);
    let outline = if filling.is_visible() {
        filling
    } else {
        stroke.clone()
    };
    if a < 0.5 {
        partial_points(v, 2.0 * a);
        v.stroke.paint = outline;
        v.stroke.width = OUTLINE_WIDTH;
        v.fill.opacity = 0.0;
        v.scale_backdrop_opacity(0.0);
    } else {
        let t = 2.0 * a - 1.0;
        v.stroke.paint = outline.lerp(&stroke, t);
        v.stroke.width = OUTLINE_WIDTH + (width - OUTLINE_WIDTH) * t;
        v.fill.opacity = fill * t;
        v.scale_backdrop_opacity(t);
    }
}

fields!(DrawBorderThenFill [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default());

impl<T: Visual> Animation for DrawBorderThenFill<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            let mut o = s.clone();
            for_family_mut(o.root_mut(), &mut |n| border_then_fill(n, a));
            o
        });
    }
}

/// Number of leaves (family members with points) in the family of `v`.
fn leaf_count(v: &VItem) -> usize {
    usize::from(!v.points.is_empty()) + v.children.iter().map(leaf_count).sum::<usize>()
}

/// Writes an item as if by hand, one piece after another: each leaf runs
/// [`DrawBorderThenFill`](struct@DrawBorderThenFill), staggered in family order.
///
/// Leaves are the family members with points; those that are not made of
/// [curves](crate::item::Kind::Curves) fade in instead. With `n` leaves, each one starts
/// `min(4 / (n + 1), 0.2)` of the way through the previous one's time slice,
/// so a long text does not take forever to finish. The default duration is 1 s
/// for fewer than 15 leaves and 2 s otherwise; [`Write::duration`] overrides it.
///
/// The default is chosen by [`Scene::play`](crate::scene::Scene::play), which
/// looks at the item when the animation starts. Inside a composition such as
/// [`Succession`](struct@crate::anim::Succession) the item is read at that same
/// moment, not after the earlier children have run.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let g = vgroup![Square(1.0), Circle(1.0)].on(&mut sc);
/// sc.play(Write(g));
/// assert_eq!(sc.time(), 1.0); // 2 leaves
///
/// let row = (0..20).map(|_| VItem::from(Dot(ORIGIN))).collect();
/// let many = VItem::group(row).on(&mut sc);
/// sc.play(Write(many));
/// assert_eq!(sc.time(), 3.0); // 20 leaves: 2 s more
/// ```
#[must_use = "it does nothing until it is played"]
pub struct Write<T: Visual> {
    target: Target<T>,
    told: Option<f32>,
    natural: f32,
    rate: Rate,
}

impl<T: Visual> Write<T> {
    /// Writes `h` (`smooth`; 1 s, or 2 s from 15 leaves on).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            told: None,
            natural: 1.0,
            rate: Rate::default(),
        }
    }

    /// Sets the duration in seconds, replacing the default that depends on the leaf count.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.told = Some(seconds);
        self
    }

    /// Sets the rate function (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

/// Progress of leaf `i` of `n` with lag ratio `lag`.
fn lagged_alpha(a: f32, i: usize, n: usize, lag: f32) -> f32 {
    // at a >= 1 they all finish exactly, without relying on how `span - i·lag` rounds
    if a >= 1.0 {
        return 1.0;
    }
    let span = 1.0 + lag * n.saturating_sub(1) as f32;
    (a * span - i as f32 * lag).clamp(0.0, 1.0)
}

#[cfg(feature = "files")]
impl<T: Visual> crate::file::Fielded for Write<T> {
    const NAME: &'static str = "Write";
    fn write(&self, to: &mut crate::file::Fields) -> Result<(), crate::file::NotSaved> {
        to.put("item", &self.target)?;
        to.put_unless("duration", &self.told, &None)?;
        to.put_unless("rate", &self.rate, &Rate::default())
    }
    fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
        let mut out = Self::new(from.take::<Target<T>>("item")?);
        out.told = from.get("duration")?;
        Ok(out.rate(from.or("rate", Rate::default())?))
    }
}

impl<T: Visual> Animation for Write<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.told.unwrap_or(self.natural)
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let h = scene.resolve(&self.target);
        self.target = h.into_target();
        let n = leaf_count(scene.state(h).root());
        self.natural = if n < LONG_WRITE_LEAVES { 1.0 } else { 2.0 };
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let s = rec.state(h).clone();
        let n = leaf_count(s.root());
        let lag = (4.0 / (n as f32 + 1.0)).min(WRITE_LAG);
        let d = Animation::duration(&*self);
        rec.animate(h, 0.0, d, self.rate, move |a: f32| {
            let mut o = s.clone();
            let mut i = 0;
            for_family_mut(o.root_mut(), &mut |node| {
                if !node.points.is_empty() {
                    border_then_fill(node, lagged_alpha(a, i, n, lag));
                    i += 1;
                }
            });
            o
        });
    }
}

/// Grows an item from its center while fading it in. Shows the item if it was hidden.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// sc.play(GrowFromCenter(sq).rate(linear));
/// let tl = sc.finish();
/// assert!((tl.eval_item(sq, 0.5).unwrap().width() - 1.0).abs() < 1e-4);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct GrowFromCenter<T: Visual> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> GrowFromCenter<T> {
    /// Grows `h` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>) -> Self {
        Self {
            target: h.into_target(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

/// Scales the points and marks of the whole family by `k` around `c`.
pub(crate) fn scale_points(v: &mut VItem, c: Vec3, k: f32) {
    v.map_points(&|p| c + (p - c) * k);
}

fields!(GrowFromCenter [T] { "item": target } "duration": duration = 1.0, "rate": rate = Rate::default());

impl<T: Visual> Animation for GrowFromCenter<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let about = rec.start_state(h).root().center();
        grow(rec, h, about, None, self.duration, self.rate);
    }
}

/// Records `h` as it grows from the point `about` while it fades in. If there is a `pivot`,
/// it faces the camera from there all the time.
fn grow<T: Visual>(
    rec: &mut Recorder,
    h: Handle<T>,
    about: Vec3,
    pivot: Option<Vec3>,
    duration: f32,
    rate: Rate,
) {
    let s = rec.state(h).clone();
    let from = rec.start_state(h);
    rec.animate(h, 0.0, duration, rate, move |a: f32| {
        // at a = 1, exactly the original state (c + (p - c) is not always p in f32)
        if a == 1.0 {
            return s.clone();
        }
        let mut o = from.clone();
        let root = o.root_mut();
        scale_points(root, about, a);
        root.fade(Fading::In(a));
        root.pivot = pivot.or(root.pivot);
        o
    });
}

/// Like [`GrowFromCenter`](struct@GrowFromCenter), but the item comes out of a point: one of the
/// scene, or coordinates such as `axes.at(2.0, 1.0)` (see [`Place`]).
///
/// If the item is linked to the axes of those coordinates ([`Scene::attach`],
/// [`Scene::pin`]), it comes out of them wherever they are at each moment, even if the axes
/// change in the same `play`. If not, it comes out of where they are when it starts, or
/// where they end if they change in the same `play` and are written before.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let label = Square(1.0).shift(UR * 2.0);
/// let label = sc.add_hidden(label);
/// sc.play(GrowFromPoint(label, axes.at(1.0, 0.0)).rate(linear));
/// let from = sc.get(axes).c2p(1.0, 0.0);
/// let half = sc.finish().eval_item(label, 0.5).unwrap();
/// assert!((half.center() - (from + UR * 2.0) / 2.0).length() < 1e-4);
/// ```
///
/// # Panics
///
/// When played, if the coordinates are of a system of another scene.
#[must_use = "it does nothing until it is played"]
pub struct GrowFromPoint<T: Visual> {
    target: Target<T>,
    from: Place,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> GrowFromPoint<T> {
    /// Grows `h` out of `from` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>, from: impl Into<Place>) -> Self {
        Self {
            target: h.into_target(),
            from: from.into(),
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

fields!(GrowFromPoint [T] { "item": target, "at": from } "duration": duration = 1.0, "rate": rate = Rate::default());

impl<T: Visual> Animation for GrowFromPoint<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
        self.from.prepare(scene);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let about = rec.place(h, self.from);
        grow(rec, h, about, None, self.duration, self.rate);
    }
}

/// Like [`GrowFromCenter`](struct@GrowFromCenter), but from an edge or a corner of the item, which
/// stays still.
///
/// It is that of the box of the item as it is seen when the animation starts, as in
/// [`VItem::edge`]: `DOWN` is the middle of the lower side and `DL` the lower left
/// corner.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let bar = sc.add_hidden(Rectangle(1.0, 4.0));
/// sc.play(GrowFromEdge(bar, DOWN).rate(linear));
/// let half = sc.finish().eval_item(bar, 0.5).unwrap();
/// assert!((half.bottom() - DOWN * 2.0).length() < 1e-4);
/// assert!((half.height() - 2.0).abs() < 1e-4);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct GrowFromEdge<T: Visual> {
    target: Target<T>,
    edge: Vec3,
    duration: f32,
    rate: Rate,
}

impl<T: Visual> GrowFromEdge<T> {
    /// Grows `h` from its side or corner towards `edge` (1 s, `smooth`).
    pub fn new(h: impl IntoTarget<Item = T>, edge: Vec3) -> Self {
        Self {
            target: h.into_target(),
            edge,
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    timing_methods!("smooth");
}

#[cfg(feature = "files")]
impl<T: Visual> crate::file::Fielded for GrowFromEdge<T> {
    const NAME: &'static str = "GrowFromEdge";
    fn write(&self, to: &mut crate::file::Fields) -> Result<(), crate::file::NotSaved> {
        to.put("item", &self.target)?;
        to.put("edge", &crate::file::Direction(self.edge))?;
        to.put_unless("duration", &self.duration, &1.0)?;
        to.put_unless("rate", &self.rate, &Rate::default())
    }
    fn read(from: &mut crate::file::Fields) -> Result<Self, String> {
        let edge: crate::file::Direction = from.take("edge")?;
        let out = Self::new(from.take::<Target<T>>("item")?, edge.0);
        Ok(out
            .duration(from.or("duration", 1.0)?)
            .rate(from.or("rate", Rate::default())?))
    }
}

impl<T: Visual> Animation for GrowFromEdge<T> {
    crate::anim::takes_rate!();

    written!();

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let about = rec.edge_of(h, self.edge);
        // with a zoom, the edge would move with it
        let pivot = rec.start_state(h).root().faced_from();
        grow(rec, h, about, pivot, self.duration, self.rate);
    }
}

takes_several!(Create Uncreate DrawBorderThenFill Write GrowFromCenter);
takes_several!(GrowFromPoint(from: impl Into<Place> as Place) GrowFromEdge(edge: Vec3 as Vec3));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::bezier::bezier;
    use crate::prelude::*;

    /// How `partial_points` was before it was a case of `partial_range`.
    fn first_part(v: &mut VItem, a: f32) {
        let a = a.clamp(0.0, 1.0);
        let n = v.curves().len() / 4;
        if n == 0 || a >= 1.0 {
            return;
        }
        let x = a * n as f32;
        let full = (x.floor() as usize).min(n);
        let frac = x - full as f32;
        let mut pts = v.points[..full * 4].to_vec();
        if full < n && frac > 0.0 {
            let c = &v.points[full * 4..][..4];
            pts.extend(subdivide_bezier(&[c[0], c[1], c[2], c[3]], frac).0);
        }
        let ends = (0..pts.len() / 4).map(|i| (i as f32, ((i + 1) as f32).min(x)));
        respread(v, n, &ends.collect::<Vec<_>>());
        let len = pts.len();
        v.subpath_starts.retain(|&s| s < len);
        if v.subpath_starts.is_empty() {
            v.subpath_starts.push(0);
        }
        v.points = pts;
    }

    /// Closed, open, with several subpaths, dashed, with colors along the stroke, and with
    /// nothing to cut.
    fn items() -> Vec<VItem> {
        let colors = |mut v: VItem| {
            let n = v.points.len() / 4;
            let color = |i: usize| BLUE.lerp(RED, i as f32 / n as f32);
            v.stroke = Stroke::new(Paint::PerPoint((0..=n).map(color).collect()), 5.0);
            v
        };
        let mut dashes = DashedLine::new(LEFT * 3.0, RIGHT * 2.0).build();
        let children = std::mem::take(&mut dashes.children);
        dashes.points = children.into_iter().flat_map(|c| c.points).collect();
        dashes.subpath_starts = (0..dashes.points.len()).step_by(4).collect();
        vec![
            Square::new(2.0).build(),
            Circle::new(1.0).build(),
            Line::new(LEFT, UP).build(),
            Annulus::new(0.5, 1.0).build(),
            dashes.clone(),
            colors(Annulus::new(0.5, 1.0).build()),
            colors(dashes),
            Dots::new([UP, DOWN]).build(),
            VItem::empty(),
        ]
    }

    fn range(v: &VItem, from: f32, to: f32) -> VItem {
        let mut v = v.clone();
        partial_range(&mut v, from, to);
        v
    }

    #[test]
    fn partial_range_matches_partial_points() {
        let odd = [-1.0, -0.0, 1e-9, 1.0f32.next_down(), 1.5, f32::NAN];
        for (k, v) in items().iter().enumerate() {
            for a in (0..=96).map(|i| i as f32 / 96.0).chain(odd) {
                let (mut old, mut new) = (v.clone(), v.clone());
                first_part(&mut old, a);
                partial_points(&mut new, a);
                assert_eq!(old, new, "{k} up to {a}");
                assert_eq!(range(v, 0.0, a), new, "{k} up to {a}");
            }
        }
    }

    #[test]
    fn partial_range_cuts_both_ends() {
        for (k, v) in items().iter().enumerate() {
            let n = v.curves().len() / 4;
            if n == 0 {
                assert_eq!(&range(v, 0.2, 0.6), v);
                continue;
            }
            // the point of the whole that is at the fraction `x`, seen from curve `i`
            let at = |x: f32, i: usize| {
                bezier(
                    &v.points[4 * i..][..4],
                    (x * n as f32 - i as f32).clamp(0.0, 1.0),
                )
            };
            for (i, j) in (0..=24).flat_map(|i| (0..=24).map(move |j| (i, j))) {
                let (from, to) = (i as f32 / 24.0, j as f32 / 24.0);
                let part = range(v, from, to);
                let case = format!("{k}, {from}..{to}");
                assert_eq!(part.subpath_starts[0], 0, "{case}");
                if from >= to {
                    assert!(part.points.is_empty(), "{case}");
                    continue;
                }
                let first = (from * n as f32) as usize;
                let last = (to * n as f32).ceil() as usize - 1;
                assert_eq!(part.points.len(), 4 * (last - first + 1), "{case}");
                assert!((part.points[0] - at(from, first)).length() < 1e-4, "{case}");
                let end = part.points[part.points.len() - 1];
                assert!((end - at(to, last)).length() < 1e-4, "{case}");
                // each curve goes along the old one
                for (c, i) in part.points.chunks_exact(4).zip(first..) {
                    let ends = (
                        from.max(i as f32 / n as f32),
                        to.min((i + 1) as f32 / n as f32),
                    );
                    let middle = at((ends.0 + ends.1) / 2.0, i);
                    assert!((bezier(c, 0.5) - middle).length() < 1e-4, "{case}, {i}");
                }
                // and the subpaths are the same ones
                let starts = part.subpath_starts.windows(2);
                assert!(starts.into_iter().all(|s| s[0] < s[1]), "{case}");
                for s in 1..=last - first {
                    let was = v.subpath_starts.contains(&(4 * (first + s)));
                    assert_eq!(part.subpath_starts.contains(&(4 * s)), was, "{case}, {s}");
                }
            }
        }
    }

    /// The colors stay where they were along the stroke.
    #[test]
    fn partial_range_keeps_colors_in_their_place() {
        let mut v = Line::new(ORIGIN, RIGHT * 4.0).build();
        v.stroke = Stroke::new(Paint::PerPoint([BLUE, RED].into()), 5.0);
        let part = range(&v, 0.25, 0.75);
        let want = [0.25, 0.75].map(|t| BLUE.lerp(RED, t));
        let got: Vec<Color> = part.stroke.paint.colors().collect();
        for (got, want) in [(got[0], want[0]), (got[got.len() - 1], want[1])] {
            let off = [got.0 - want.0, got.1 - want.1, got.2 - want.2];
            assert!(
                off.iter().all(|x| x.abs() < 1e-5),
                "{got:?} is not {want:?}"
            );
        }
    }
}
