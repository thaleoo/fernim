//! [`AnimBuilder`]: a fluent description of "what changes" for one item.

use super::style::Styled;
use crate::anim::Animation;
use crate::coords::Place;
#[cfg(feature = "files")]
use crate::coords::PlaceKind;
use crate::item::bend::{BEND_LEN, BEND_PARTS, map_points_of};
use crate::item::fading::Fading;
use crate::item::interpolate::lerp_point;
use crate::item::light::reach_between;
use crate::item::rod::Rod;
use crate::item::style::lerp_backdrop;
use crate::item::vitem::aim_of;
use crate::item::{
    ComplexTracker, Interpolate, IntoMatrix, IntoPaint, Item, Kind, Lamp, Paint, Stroke, VItem,
    ValueTracker, Visual, for_family_mut,
};
use crate::math::arc::{ArcStep, check_arc};
use crate::math::complex::Complex;
use crate::math::consts::OUT;
use crate::math::rate::Rate;
use crate::scene::{Edge, FrameRect, IntoTarget, Near, Recorder, Scene, Target};
use crate::timeline::Handle;
use glam::{Mat4, Vec3, Vec4};
use std::sync::Arc;

/// One step: gets the initial state, the already eased alpha and the state so far.
pub(super) type Op<T> = Arc<dyn Fn(&T, f32, &mut T) + Send + Sync>;

/// A step that moves the item along the arc of the animation: gets how much of it has
/// been made and the state so far.
type MoveOp<T> = Arc<dyn Fn(ArcStep, &mut T) + Send + Sync>;

/// Like [`MoveOp`], but also gets the point it goes to.
type OpTo<T> = Arc<dyn Fn(Vec3, ArcStep, &mut T) + Send + Sync>;

/// What a step takes to a [`Place`].
pub(super) enum Goal {
    /// The center, or the point that the item is pinned by.
    Center,
    /// Another point: one of the item, or one that it turns around.
    Point,
}

/// A step as it is written in the builder.
enum Step<T> {
    Ready(Op<T>),
    Move(MoveOp<T>),
    /// Towards a point that is known when the animation is recorded.
    To(Goal, Place, OpTo<T>),
    /// Towards the point of an edge, in a direction, as it is when the `play` begins.
    Near(Edge, Vec3, Option<Vec3>, OpTo<T>),
    /// To the edge of the frame in a direction, this far from it. The last is
    /// [`Visual::root_mut`].
    Edge(Vec3, f32, fn(&mut T) -> &mut VItem),
    Late(Box<dyn LateStep<T>>),
}

/// A step that depends on other items of the scene, or on the other steps.
pub(super) trait LateStep<T: Item>: Send + Sync {
    /// What it is in a file, once it is prepared.
    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written;
    /// See [`Animation::prepare`].
    fn prepare(&mut self, scene: &mut Scene);
    /// The step, for an animation of `duration` seconds. `end` is where the
    /// others take the item, without those that are late.
    fn record(self: Box<Self>, rec: &mut Recorder, end: &T, duration: f32) -> Op<T>;
}

/// Describes how one item changes over a `play`.
///
/// Created with [`Handle::anim`] or [`Target::anim`]; implements [`Animation`].
/// The rate (default `smooth`) is applied once, by the timeline.
///
/// Operations chain in the order they are written: each one acts on the state left by
/// the previous ones, pivoting on that state's current center. So
/// `.shift(RIGHT).rotate(PI)` spins in place around the shifted center, and
/// `.shift(v).scale(k)` does not scale the shift. Rotation interpolates the
/// angle, so the shape never shrinks midway. Changes of range, those of
/// [`Axes`](struct@crate::coords::Axes) and [`NumberLine`](struct@crate::coords::NumberLine),
/// are the exception: they act after all the other steps.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let sq = sc.add(Square(2.0));
/// sc.play(sq.anim().shift(RIGHT).color(RED).duration(2.0));
/// assert!((sc.get(sq).center() - RIGHT).length() < 1e-4);
/// assert_eq!(sc.time(), 2.0);
/// ```
#[must_use = "it does nothing until it is played"]
pub struct AnimBuilder<T: Item> {
    target: Target<T>,
    duration: f32,
    rate: Rate,
    ops: Vec<Step<T>>,
    // the angle of the arc of the steps that move it
    path_arc: f32,
    // run after `ops`; at most one of each kind
    final_ops: Vec<(&'static str, Op<T>)>,
    // whether some step can do more than moving or painting the item
    reshapes: bool,
    // the step that gives the item a value that may go on by itself, if there is one
    drives: Option<&'static str>,
    // how the steps change a turn that may go on by itself meanwhile, if they do
    turns: Option<Turns<T>>,
    // what each step is in a file
    #[cfg(feature = "files")]
    said: Vec<Said>,
}

/// How to read and to keep the turn of an item, for the steps that change it.
struct Turns<T> {
    /// Whether they take it to an angle, and not so much further.
    stops: bool,
    read: fn(&T) -> f64,
    keep: fn(&mut T, &T),
}

/// What a step of an [`AnimBuilder`] is in a file.
#[cfg(feature = "files")]
pub(super) enum Said {
    /// Its name and its arguments, if it can be saved.
    Words(crate::file::Written),
    /// `next_to`, or `align_to` if there is no distance: which of the steps it is, and its other
    /// arguments.
    Near(usize, Vec3, Option<f32>),
    /// The name of a step towards a place, which of the steps it is, and its other arguments. The
    /// place goes last.
    To(
        &'static str,
        usize,
        Result<Vec<serde_json::Value>, crate::file::NotSaved>,
    ),
    /// Which of the steps it is, as it is not known until it is played.
    Late(usize),
    /// A closure.
    Code,
}

/// Does `$body`, which is a step of the builder `$b`: in a file, `$name` with these arguments. The
/// steps that it takes to do it are not in the file.
macro_rules! step {
    ($b:ident, $name:ident($($arg:expr),*), $body:expr) => {{
        #[cfg(feature = "files")]
        let (from, words) = (
            $b.said_so_far(),
            crate::file::step(stringify!($name), &[$(&|| crate::file::value(&$arg)),*]),
        );
        #[allow(unused_mut)]
        let mut out = $body;
        #[cfg(feature = "files")]
        out.says(from, words);
        out
    }};
}
pub(crate) use step;

/// As [`step!`], for a step towards the place `$to`, its last argument, whose first operation is
/// the one that goes there. Where that is may not be known until it is played.
macro_rules! step_to {
    ($b:ident, $name:ident($($arg:expr,)* => $to:ident), $body:expr) => {{
        #[cfg(feature = "files")]
        let (from, said) = (
            $b.said_so_far(),
            $b.towards(stringify!($name), &[$(&|| crate::file::value(&$arg)),*]),
        );
        #[allow(unused_mut)]
        let mut out = $body;
        #[cfg(feature = "files")]
        out.says_towards(from, said);
        out
    }};
}
pub(super) use step_to;

impl<T: Item> Handle<T> {
    /// Starts describing an animation of this item (1 s, `smooth`).
    pub fn anim(self) -> AnimBuilder<T> {
        self.into_target().anim()
    }
}

impl<T: Item> Target<T> {
    /// Starts describing an animation of the item this refers to, like
    /// [`Handle::anim`]. The target can be used again afterwards.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let g = sc.add(vgroup![Square(1.0), Circle(1.0)]);
    /// let square = g.part(&[0]);
    /// sc.play(square.anim().color(RED));
    /// sc.play(square.anim().shift(UP));
    /// assert_eq!(sc.get(g).children[0].stroke.paint, RED.into());
    /// ```
    pub fn anim(&self) -> AnimBuilder<T> {
        AnimBuilder {
            target: self.clone(),
            duration: 1.0,
            rate: Rate::default(),
            ops: Vec::new(),
            path_arc: 0.0,
            final_ops: Vec::new(),
            reshapes: false,
            drives: None,
            turns: None,
            #[cfg(feature = "files")]
            said: Vec::new(),
        }
    }
}

impl<T: Item> AnimBuilder<T> {
    /// Sets the duration in seconds (default `1.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets the rate function (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }

    /// Appends a custom step; the hook for extension traits that add their own
    /// changes to `AnimBuilder<T>`.
    ///
    /// `f` gets the item's state when the animation started, the progress
    /// after the rate function (not clamped, so overshooting rates reach it
    /// as is) and the state left by the previous steps, which it edits in
    /// place. It must be a pure function of its arguments, because the
    /// timeline evaluates it at arbitrary times and in any order.
    ///
    /// It counts as a change of shape, whatever it does: a
    /// [`Graph`](crate::coords::Graph) is only stretched from then on.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// trait Pulse {
    ///     /// Grows by half at the middle of the animation and returns to its size.
    ///     fn pulse(self) -> Self;
    /// }
    ///
    /// impl Pulse for AnimBuilder<VItem> {
    ///     fn pulse(self) -> Self {
    ///         self.op(|_, a, out| {
    ///             let c = out.center();
    ///             out.scale_about(1.0 + 0.5 * (a * std::f32::consts::PI).sin(), c);
    ///         })
    ///     }
    /// }
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let sq = sc.add(Square(2.0));
    /// sc.play(sq.anim().pulse().rate(linear));
    /// let tl = sc.finish();
    /// assert!((tl.eval_item(sq, 0.5).unwrap().width() - 3.0).abs() < 1e-4);
    /// assert!((tl.eval_item(sq, 1.0).unwrap().width() - 2.0).abs() < 1e-4);
    /// ```
    pub fn op(mut self, f: impl Fn(&T, f32, &mut T) + Send + Sync + 'static) -> Self {
        self.reshapes = true;
        self.keeping_shape(f)
    }

    /// Notes a step that is a closure. That of a method that can be saved is taken back by
    /// [`step!`](step).
    #[cfg_attr(not(feature = "files"), allow(clippy::unused_self))]
    fn says_code(&mut self) {
        #[cfg(feature = "files")]
        self.said.push(Said::Code);
    }

    #[cfg(feature = "files")]
    pub(crate) fn said_so_far(&self) -> usize {
        self.said.len()
    }

    /// Says `words` in the place of the steps since `from`.
    #[cfg(feature = "files")]
    pub(crate) fn says(&mut self, from: usize, words: Option<crate::file::Written>) {
        if let Some(words) = words {
            self.said.truncate(from);
            self.said.push(Said::Words(words));
        }
    }

    /// What the next operation, which is towards a place, is in a file.
    #[cfg(feature = "files")]
    pub(super) fn towards(
        &self,
        name: &'static str,
        args: &[&dyn Fn() -> crate::file::Written],
    ) -> Said {
        Said::To(name, self.ops.len(), args.iter().map(|arg| arg()).collect())
    }

    /// Says `said` in place of what the steps since `from` said.
    #[cfg(feature = "files")]
    pub(super) fn says_towards(&mut self, from: usize, said: Said) {
        self.said.truncate(from);
        self.said.push(said);
    }

    /// Does `f`, of which a file does not have to know.
    pub(super) fn unsaid(self, f: impl FnOnce(Self) -> Self) -> Self {
        #[cfg(feature = "files")]
        let so_far = self.said_so_far();
        #[allow(unused_mut)]
        let mut out = f(self);
        #[cfg(feature = "files")]
        out.said.truncate(so_far);
        out
    }

    /// Does `f`, which in a file is the step `name` with the argument `arg`: for the builders of
    /// the items of other crates.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    pub fn as_step(
        self,
        name: &'static str,
        arg: &impl serde::Serialize,
        f: impl FnOnce(Self) -> Self,
    ) -> Self {
        let words = crate::file::step(name, &[&|| crate::file::value(arg)]);
        let from = self.said_so_far();
        let mut out = f(self);
        out.says(from, words);
        out
    }

    /// Like [`op`](Self::op), for steps that only move or paint the item.
    fn keeping_shape(mut self, f: impl Fn(&T, f32, &mut T) + Send + Sync + 'static) -> Self {
        self.says_code();
        self.ops.push(Step::Ready(Arc::new(f)));
        self
    }

    /// Like [`op`](Self::op), for a step that goes along the arc of the animation.
    /// `reshapes` is whether it can do more than moving the item.
    fn moving(
        mut self,
        reshapes: bool,
        f: impl Fn(ArcStep, &mut T) + Send + Sync + 'static,
    ) -> Self {
        self.reshapes |= reshapes;
        self.says_code();
        self.ops.push(Step::Move(Arc::new(f)));
        self
    }

    /// Like [`op`](Self::op), for a step towards `to`: `f` gets the point
    /// instead of the initial state, and the progress along the arc.
    pub(super) fn op_to(
        mut self,
        goal: Goal,
        to: impl Into<Place>,
        f: impl Fn(Vec3, ArcStep, &mut T) + Send + Sync + 'static,
    ) -> Self {
        self.reshapes |= matches!(goal, Goal::Point);
        self.says_code();
        self.ops.push(Step::To(goal, to.into(), Arc::new(f)));
        self
    }

    /// Like [`op`](Self::op), for a step that is not known until the animation
    /// is recorded.
    pub(super) fn late(mut self, step: impl LateStep<T> + 'static) -> Self {
        self.reshapes = true;
        #[cfg(feature = "files")]
        self.said.push(Said::Late(self.ops.len()));
        self.ops.push(Step::Late(Box::new(step)));
        self
    }

    /// Like [`op`](Self::op), but runs after all the steps added with it, and
    /// replaces the previous one of the same `kind`.
    ///
    /// For steps that draw children again from the place and style of the
    /// item: a `color` after them would undo their fades.
    #[doc(hidden)]
    pub fn final_op(
        mut self,
        kind: &'static str,
        f: impl Fn(&T, f32, &mut T) + Send + Sync + 'static,
    ) -> Self {
        self.says_code();
        self.final_ops.retain(|(k, _)| *k != kind);
        self.final_ops.push((kind, Arc::new(f)));
        self
    }

    /// Notes that the step `what` gives the item its value, so it cannot be played while that
    /// goes on by itself.
    #[doc(hidden)]
    pub fn driving(mut self, what: &'static str) -> Self {
        self.drives = Some(what);
        self
    }

    /// Notes that the last step changes the turn of the item, which `read` gives, also if it goes
    /// on by itself. If it `stops`, it takes it to an angle and leaves it there.
    pub(super) fn turning(
        mut self,
        stops: bool,
        read: fn(&T) -> f64,
        keep: fn(&mut T, &T),
    ) -> Self {
        let stops = stops || self.turns.is_some_and(|turns| turns.stops);
        self.turns = Some(Turns { stops, read, keep });
        self
    }
}

#[cfg(feature = "files")]
impl<T: Item> AnimBuilder<T> {
    /// What the step `said` is in a file.
    fn written_step(&self, said: &Said) -> crate::file::Written {
        use crate::file::{Direction, NotSaved, value};
        let code = || NotSaved::new("one of its steps is a closure");
        match said {
            Said::Words(words) => words.clone(),
            Said::Near(i, direction, buff) => {
                let Some(Step::Near(near, _, at, _)) = self.ops.get(*i) else {
                    return Err(code());
                };
                // what cannot be written is where it is now
                let near = match (near.written(), at) {
                    (Some(Ok(near)), _) => near,
                    (_, Some(at)) => value(&crate::item::Point(*at))?,
                    (_, None) => return Err(code()),
                };
                let direction = Direction(*direction);
                Ok(match buff {
                    Some(buff) => {
                        serde_json::json!({ "next_to": value(&(near, direction, buff))? })
                    }
                    None => serde_json::json!({ "align_to": value(&(near, direction))? }),
                })
            }
            Said::To(name, i, args) => {
                let Some(Step::To(_, place, _)) = self.ops.get(*i) else {
                    return Err(code());
                };
                let (mut args, place) = (args.clone()?, value(place)?);
                if args.is_empty() {
                    return Ok(serde_json::json!({ *name: place }));
                }
                args.push(place);
                Ok(serde_json::json!({ *name: args }))
            }
            Said::Late(i) => match self.ops.get(*i) {
                Some(Step::Late(step)) => step.written(),
                _ => Err(code()),
            },
            Said::Code => Err(code()),
        }
    }
}

impl<T: Item> Animation for AnimBuilder<T> {
    crate::anim::takes_rate!();

    #[cfg(feature = "files")]
    fn written(&self) -> crate::file::Written {
        let mut fields = crate::file::Fields::default();
        fields.put("item", &self.target)?;
        let steps = self.said.iter().map(|said| self.written_step(said));
        fields.put("do", &steps.collect::<Result<Vec<_>, _>>()?)?;
        fields.put_unless("duration", &self.duration, &1.0)?;
        fields.put_unless("rate", &self.rate, &Rate::default())?;
        fields.put_unless("path_arc", &self.path_arc, &0.0)?;
        Ok(fields.named("anim"))
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        self.target = scene.resolve(&self.target).into_target();
        for step in &mut self.ops {
            match step {
                Step::Near(near, direction, at, _) => *at = Some(near.toward(scene, *direction)),
                Step::To(_, place, _) => place.prepare(scene),
                Step::Late(step) => step.prepare(scene),
                _ => {}
            }
        }
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        if let Some(what) = self.drives {
            rec.drive(h, self.duration, what);
        }
        // A graph is not sampled again once its shape changes, so it starts
        // from what is seen. Otherwise it keeps its own state, and is sampled.
        let start = if self.reshapes {
            rec.edit_state(h)
        } else {
            rec.state(h).clone()
        };
        let angle = self.path_arc;
        let mut ops: Vec<Op<T>> = Vec::new();
        let mut late = Vec::new();
        for step in self.ops {
            ops.push(match step {
                Step::Ready(op) => op,
                Step::Move(f) => Arc::new(move |_, a, out| f(ArcStep::new(angle, a), out)),
                Step::To(goal, to, f) => {
                    let p = match goal {
                        Goal::Center => rec.place_center(h, to),
                        Goal::Point => rec.place(h, to),
                    };
                    Arc::new(move |_, a, out| f(p, ArcStep::new(angle, a), out))
                }
                Step::Near(near, direction, at, f) => {
                    let p = at.unwrap_or_else(|| rec.toward(&near, direction));
                    Arc::new(move |_, a, out| f(p, ArcStep::new(angle, a), out))
                }
                Step::Edge(direction, buff, root) => {
                    let frame = rec.frame();
                    Arc::new(move |_, a, out| {
                        let root = root(out);
                        let by = moved_by(root, |v| v.to_edge_of(frame, direction, buff));
                        root.shift(ArcStep::new(angle, a).part_of(by));
                    })
                }
                Step::Late(step) => {
                    late.push((ops.len(), step));
                    Arc::new(|_, _, _| {})
                }
            });
        }
        ops.extend(self.final_ops.into_iter().map(|(_, op)| op));
        if let Some(Turns { stops, read, keep }) = self.turns {
            let turn = {
                let (ops, start) = (ops.clone(), start.clone());
                move |a: f32| read(&run(&ops, &start, a))
            };
            if rec.turn_meanwhile(h, self.duration, &self.rate, stops, turn) {
                ops.push(Arc::new(move |start, _, out| keep(out, start)));
            }
        }
        if !late.is_empty() {
            let end = run(&ops, &start, 1.0);
            for (i, step) in late {
                ops[i] = step.record(rec, &end, self.duration);
            }
        }
        rec.animate(h, 0.0, self.duration, self.rate, move |a: f32| {
            run(&ops, &start, a)
        });
    }
}

/// The state at `a` of an animation with these steps.
#[cfg(feature = "files")]
impl<T: Item> AnimBuilder<T> {
    /// `item` as the steps leave it, for those that need nothing of the scene.
    pub(crate) fn at_once(self, item: &T) -> Result<T, String> {
        let end = ArcStep::new(0.0, 1.0);
        let needs_scene = || Err("it needs something of the scene".to_owned());
        let mut out = item.clone();
        for step in self.ops {
            match step {
                Step::Ready(op) => op(item, 1.0, &mut out),
                Step::Move(f) => f(end, &mut out),
                Step::To(_, Place(PlaceKind::Point(p)), f) => f(p, end, &mut out),
                Step::To(..) => return needs_scene(),
                Step::Near(near, _, _, f) => match near.point() {
                    Some(p) => f(p, end, &mut out),
                    None => return needs_scene(),
                },
                Step::Edge(direction, buff, root) => {
                    root(&mut out).to_edge(direction, buff);
                }
                Step::Late(_) => return needs_scene(),
            }
        }
        for (_, op) in self.final_ops {
            op(item, 1.0, &mut out);
        }
        Ok(out)
    }
}

fn run<T: Item>(ops: &[Op<T>], start: &T, a: f32) -> T {
    let mut out = start.clone();
    for op in ops {
        op(start, a, &mut out);
    }
    out
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

/// A width does not go below zero, although the rate goes beyond the end.
fn lerp_width(a: f32, b: f32, t: f32) -> f32 {
    lerp(a, b, t).max(0.0)
}

/// How far `edit` moves the center of `v`.
fn moved_by(v: &VItem, edit: impl FnOnce(&mut VItem) -> &mut VItem) -> Vec3 {
    let mut moved = v.clone();
    edit(&mut moved).center() - v.center()
}

/// The paint of the start, where the steps before have taken it. `now` is the one that
/// they leave, and `divided` is whether they have made the stroke of other curves.
fn carried(start: &Paint, now: &Paint, divided: bool) -> Paint {
    if divided && start.is_along_stroke() {
        now.clone()
    } else {
        start.between_ends_of(now)
    }
}

fn is_divided(start: &VItem, now: &VItem) -> bool {
    start.curves().len() != now.curves().len()
}

// Walks `out`'s family together with `start`'s. The structure is usually the same, but a
// custom step may have added children (a number that gains digits): those start from the
// first child of `start`, or from `start` itself if it has none.
fn zip_family(start: &VItem, out: &mut VItem, f: &impl Fn(&VItem, &mut VItem)) {
    f(start, out);
    for (i, o) in out.children.iter_mut().enumerate() {
        let s = start.children.get(i).or(start.children.first());
        zip_family(s.unwrap_or(start), o, f);
    }
}

// Rotation/scale taking vector `v0` to `v1` in the XY plane, around `pivot`.
fn pivot_matrix(pivot: Vec3, v0: Vec3, v1: Vec3) -> Option<Mat4> {
    if v0.length_squared() < 1e-12 {
        return None;
    }
    let v0p = Vec3::new(-v0.y, v0.x, 0.0);
    let v1p = Vec3::new(-v1.y, v1.x, 0.0);
    let b0 = Mat4::from_cols(v0.extend(0.0), v0p.extend(0.0), Vec4::Z, Vec4::W);
    let b1 = Mat4::from_cols(v1.extend(0.0), v1p.extend(0.0), Vec4::Z, Vec4::W);
    Some(Mat4::from_translation(pivot) * b1 * b0.inverse() * Mat4::from_translation(-pivot))
}

/// Divides the long curves of `v`, so that a function can bend them.
pub(super) fn split_to_bend(v: &mut VItem) {
    v.split_long_curves(BEND_LEN, BEND_PARTS, Vec3::length);
}

impl<T: Visual> AnimBuilder<T> {
    /// Makes what moves go along an arc of a circle of `angle` radians instead of a
    /// straight line (default `0.0`).
    ///
    /// It is for [`shift`](Self::shift), [`move_to`](Self::move_to),
    /// [`put_start_on`](Self::put_start_on), [`put_end_on`](Self::put_end_on),
    /// [`apply_fn`](Self::apply_fn) and [`apply_matrix`](Self::apply_matrix), those
    /// written before it too. Each one makes its own arc. The last angle counts.
    ///
    /// With a positive angle they turn counterclockwise: what goes to the right passes
    /// below, and what goes to the left, above. The depth goes in a straight line.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(LEFT));
    /// sc.play(dot.anim().move_to(RIGHT).path_arc(PI));
    /// let half = sc.finish().eval_item(dot, 0.5).unwrap();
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

    /// Translates by `v`.
    pub fn shift(self, v: Vec3) -> Self {
        step!(self, shift(crate::item::Point(v)), {
            self.moving(false, move |step, out| {
                out.root_mut().shift(step.part_of(v));
            })
        })
    }

    /// Moves the current center to `target`: a point, coordinates such as `axes.at(2.0, 1.0)`,
    /// another item, for its center, or an edge of one, as `square.edge(UR)` (see [`Place`]). What
    /// is in the scene counts where it is when the `play` begins.
    ///
    /// If the item is pinned to the system of those coordinates
    /// ([`Scene::pin`]), they are for the point it is pinned by, and the item
    /// keeps its distance to it. So a dot and its label can go to the same
    /// `axes.at(..)`.
    ///
    /// # Panics
    ///
    /// When played, if it is a place of another scene.
    pub fn move_to(self, target: impl Into<Place>) -> Self {
        let target = target.into();
        step_to!(self, move_to(=> target), {
            self.op_to(Goal::Center, target, |target, step, out| {
                let c = out.root().center();
                out.root_mut().shift(step.part_of(target - c));
            })
        })
    }

    /// Moves it to the edge or the corner of the frame in `direction`, `buff` away from
    /// it: see [`VItem::to_edge`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let title = sc.add(Rectangle(4.0, 1.0));
    /// sc.play(title.anim().scale(0.5).to_edge(UP, 0.5));
    /// assert!((sc.get(title).top().y - 3.5).abs() < 1e-4);
    /// ```
    pub fn to_edge(mut self, direction: Vec3, buff: f32) -> Self {
        step!(self, to_edge(crate::file::Direction(direction), buff), {
            self.says_code();
            self.ops.push(Step::Edge(direction, buff, T::root_mut));
            self
        })
    }

    /// Like [`to_edge`](Self::to_edge), for the edges of `frame`, which
    /// [`Scene::frame`] gives.
    pub fn to_edge_of(self, frame: FrameRect, direction: Vec3, buff: f32) -> Self {
        step!(
            self,
            to_edge_of(frame, crate::file::Direction(direction), buff),
            {
                self.moving(false, move |step, out| {
                    let by = moved_by(out.root(), |v| v.to_edge_of(frame, direction, buff));
                    out.root_mut().shift(step.part_of(by));
                })
            }
        )
    }

    /// Moves it next to `near`, on its side towards `direction` and `buff` away from it:
    /// see [`VItem::next_to`].
    ///
    /// `near` is a point, a `&` of an item or a builder, a handle, a [`Target`] or
    /// coordinates such as `axes.at(2.0, 1.0)`. What is in the scene counts where it is
    /// when the `play` begins, although something else moves it meanwhile.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(Square(2.0));
    /// let dot = sc.add(Dot(LEFT * 3.0).radius(0.1));
    /// sc.play(dot.anim().next_to(square, RIGHT, 0.5));
    /// assert!((sc.get(dot).center() - RIGHT * 1.6).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if `near` is of another scene or cannot be resolved (see
    /// [`Scene::resolve`]).
    pub fn next_to(mut self, near: impl Near, direction: Vec3, buff: f32) -> Self {
        let op: OpTo<T> = Arc::new(move |p, step, out| {
            let by = moved_by(out.root(), |v| v.next_to(p, direction, buff));
            out.root_mut().shift(step.part_of(by));
        });
        let near = near.edges();
        #[cfg(feature = "files")]
        self.said
            .push(Said::Near(self.ops.len(), direction, Some(buff)));
        self.ops.push(Step::Near(near, direction, None, op));
        self
    }

    /// Moves it until its edge in `direction` is at the height of that of `near`, or as far to the
    /// side: with `LEFT`, both begin at the same x. It takes what [`next_to`](Self::next_to) takes.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let title = sc.add(Rectangle(4.0, 1.0).shift(UP * 3.0));
    /// let text = sc.add(Rectangle(2.0, 1.0));
    /// sc.play(text.anim().align_to(title, LEFT));
    /// assert!((sc.get(text).center() - LEFT).length() < 1e-5);
    /// ```
    pub fn align_to(mut self, near: impl Near, direction: Vec3) -> Self {
        let near = near.edges();
        let op: OpTo<T> = Arc::new(move |p, step, out| {
            let by = moved_by(out.root(), |v| v.align_to(p, direction));
            out.root_mut().shift(step.part_of(by));
        });
        #[cfg(feature = "files")]
        self.said.push(Said::Near(self.ops.len(), direction, None));
        self.ops.push(Step::Near(near, direction, None, op));
        self
    }

    /// Scales by `factor` around the current center.
    pub fn scale(self, factor: f32) -> Self {
        step!(self, scale(factor), {
            self.op(move |_, a, out| {
                let c = out.root().center();
                out.root_mut().scale_about(lerp(1.0, factor, a), c);
            })
        })
    }

    /// Scales by `factor` around `about`: a point, coordinates, an item or an edge of one (see
    /// [`Place`]).
    ///
    /// # Panics
    ///
    /// As [`move_to`](Self::move_to).
    #[track_caller]
    pub fn scale_about(self, factor: f32, about: impl Into<Place>) -> Self {
        let about = about.into();
        step_to!(self, scale_about(factor, => about), {
            self.op_to(Goal::Point, about, move |about, step, out| {
                out.root_mut().scale_about(lerp(1.0, factor, step.t), about);
            })
        })
    }

    /// Stretches by `factor` along an axis (0 = X, 1 = Y, otherwise Z), around the current center.
    pub fn stretch(self, factor: f32, dim: usize) -> Self {
        step!(self, stretch(factor, dim), {
            self.moving(true, move |step, out| {
                out.root_mut().stretch(lerp(1.0, factor, step.t), dim);
            })
        })
    }

    /// Scales it in proportion around the current center, until it is `width` wide.
    /// Does nothing to what has no width.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let bar = sc.add(Rectangle(4.0, 1.0));
    /// sc.play(bar.anim().fit_width(2.0));
    /// assert!((sc.get(bar).height() - 0.5).abs() < 1e-4);
    /// ```
    pub fn fit_width(self, width: f32) -> Self {
        step!(self, fit_width(width), { self.set_length(0, width) })
    }

    /// Like [`fit_width`](Self::fit_width), until it is `height` high.
    pub fn fit_height(self, height: f32) -> Self {
        step!(self, fit_height(height), { self.set_length(1, height) })
    }

    fn set_length(self, dim: usize, length: f32) -> Self {
        self.op(move |_, a, out| {
            let now = out.root().length_over_dim(dim);
            if now > 1e-6 {
                let c = out.root().center();
                out.root_mut().scale_about(lerp(1.0, length / now, a), c);
            }
        })
    }

    /// Rotates `angle` radians around the current center (axis `OUT`).
    ///
    /// The angle is interpolated, so the shape keeps its size midway.
    pub fn rotate(self, angle: f32) -> Self {
        step!(self, rotate(angle), {
            self.op(move |_, a, out| {
                let c = out.root().center();
                out.root_mut().rotate_about(angle * a, c);
            })
        })
    }

    /// Rotates `angle` radians around `about` (axis `OUT`): a point, coordinates, an
    /// item or an edge of one (see [`Place`]).
    ///
    /// It goes around the point, at the same distance all the way.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let dot = sc.add(Dot(RIGHT * 2.0));
    /// sc.play(dot.anim().rotate_about(PI, ORIGIN));
    /// assert!((sc.get(dot).center() - LEFT * 2.0).length() < 1e-4);
    /// let half = sc.finish().eval_item(dot, 0.5).unwrap();
    /// assert!((half.center() - UP * 2.0).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// As [`move_to`](Self::move_to).
    #[track_caller]
    pub fn rotate_about(self, angle: f32, about: impl Into<Place>) -> Self {
        let about = about.into();
        step_to!(self, rotate_about(angle, => about), {
            self.rotate_axis(angle, OUT, about)
        })
    }

    /// Rotates `angle` radians around the line through `about` along `axis`, which does
    /// not need to be a unit vector. See [`rotate_about`](Self::rotate_about).
    ///
    /// # Panics
    ///
    /// If `axis` is zero or not finite. When played, as [`move_to`](Self::move_to).
    #[track_caller]
    pub fn rotate_axis(self, angle: f32, axis: Vec3, about: impl Into<Place>) -> Self {
        let Some(axis) = axis.try_normalize() else {
            panic!("fernim: the axis of a rotation must be finite and not zero, got {axis}");
        };
        let about = about.into();
        step_to!(
            self,
            rotate_axis(angle, crate::file::Direction(axis), => about),
            {
                self.op_to(Goal::Point, about, move |about, step, out| {
                    out.root_mut().rotate_axis(angle * step.t, axis, about);
                })
            }
        )
    }

    /// Takes every point `p` to `f(p)`, in a straight line or in an [arc](Self::path_arc).
    ///
    /// `f` gets points of the scene, as the steps before leave them. Long curves are
    /// divided first, into pieces of 0.25 units at most and no more than 64, so that a line
    /// can bend, and they stay so. A point where `f` is not finite is lost as soon as
    /// it starts to move.
    ///
    /// Some axes or a plane that `f` bends keep their coordinates where they were, because in
    /// the bent ones they are not even: `c2p` gives the point from which `f` starts. So what is
    /// drawn on them does not bend on its own, and goes with them with the same `f`:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let plane = sc.add(NumberPlane());
    /// let curve = sc.add(plane.plot(f32::cos));
    /// let bend = |p: Vec3| p + UP * 0.3 * p.x.sin();
    /// sc.play((plane.anim().apply_fn(bend), curve.anim().apply_fn(bend)));
    /// ```
    ///
    /// The square of each point as a complex number:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let line = sc.add(Line(RIGHT + DOWN, RIGHT + UP)); // 1 - i to 1 + i
    /// sc.play(line.anim().apply_fn(|p| {
    ///     let z = Complex::new(p.x, p.y);
    ///     (z * z).into()
    /// }));
    /// let curve = sc.get(line); // from -2i to 2i, through 1
    /// assert!((curve.points[0] - DOWN * 2.0).length() < 1e-4);
    /// assert!((curve.point_from_proportion(0.5) - RIGHT).length() < 1e-2);
    /// ```
    pub fn apply_fn(self, f: impl Fn(Vec3) -> Vec3 + Send + Sync + 'static) -> Self {
        self.moving(true, move |step, out| {
            split_to_bend(out.root_mut());
            map_points_of(out, &|p| lerp_point(p, f(p), step));
        })
    }

    /// Transforms every point by `mat`, a matrix or its rows (see [`IntoMatrix`]), with
    /// respect to the origin of the scene.
    ///
    /// Each point goes in a straight line, or in an [arc](Self::path_arc). So a turn of
    /// more than a few degrees shrinks on the way: for one that does not, there are
    /// [`rotate`](Self::rotate) and [`rotate_about`](Self::rotate_about).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let line = sc.add(Line(ORIGIN, UP));
    /// sc.play(line.anim().apply_matrix([[1.0, 1.0], [0.0, 1.0]]));
    /// assert!((sc.get(line).points[3] - UR).length() < 1e-5);
    /// ```
    pub fn apply_matrix(self, mat: impl IntoMatrix) -> Self {
        let mat = mat.into_matrix();
        step!(self, apply_matrix(mat), {
            self.moving(true, move |step, out| {
                let f = |p: Vec3| (mat * p.extend(1.0)).truncate();
                out.root_mut().map_points(&|p| lerp_point(p, f(p), step));
            })
        })
    }

    /// Fades the stroke paint to `paint`.
    #[track_caller]
    pub fn stroke_color(self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        step!(self, stroke_color(paint), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    let from = carried(&st.stroke.paint, &o.stroke.paint, is_divided(st, o));
                    o.stroke.paint = from.lerp(&paint, a);
                });
            })
        })
    }

    /// Animates the stroke width to `w`.
    pub fn stroke_width(self, w: f32) -> Self {
        step!(self, stroke_width(w), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    o.stroke.width = lerp_width(st.stroke.width, w, a);
                });
            })
        })
    }

    /// Fades the fill paint to `paint`.
    #[track_caller]
    pub fn fill_color(self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        step!(self, fill_color(paint), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    o.fill.paint = carried(&st.fill.paint, &o.fill.paint, false).lerp(&paint, a);
                });
            })
        })
    }

    /// Animates the fill opacity to `opacity`.
    pub fn fill_opacity(self, opacity: f32) -> Self {
        step!(self, fill_opacity(opacity), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    if a != 0.0 {
                        o.paint_fill();
                    }
                    o.fill.opacity = lerp(st.fill.opacity, opacity, a);
                    o.fade_fill_from(st, opacity, a);
                });
            })
        })
    }

    /// Fades the stroke paint to `paint` and animates its width to `width`.
    #[track_caller]
    pub fn stroke(self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        step!(self, stroke(paint, width), {
            self.stroke_color(paint).stroke_width(width)
        })
    }

    /// Fades the fill paint to `paint` and its opacity to `opacity`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let circle = sc.add(Circle(1.0));
    /// sc.play(circle.anim().fill(BLUE, 0.5).stroke(WHITE, 2.0));
    /// assert_eq!(sc.get(circle).fill, Fill::new(BLUE, 0.5));
    /// ```
    #[track_caller]
    pub fn fill(self, paint: impl IntoPaint, opacity: f32) -> Self {
        let paint = paint.into_paint();
        step!(self, fill(paint, opacity), {
            self.fill_color(paint).fill_opacity(opacity)
        })
    }

    /// Takes to `opacity` that of the strokes, the fills and the backdrops of the whole
    /// family.
    ///
    /// What has no fill stays without it. A gradient keeps its differences: its most
    /// opaque color goes to `opacity`, and the rest in proportion.
    ///
    /// A paint that is set after it brings its own opacity. And after `opacity(0.0)`
    /// nothing tells a fill that was there from one that was not, so `opacity(1.0)`
    /// does not bring it back. To hide something and show it again there are
    /// [`FadeOut`](struct@crate::anim::FadeOut) and [`FadeIn`](struct@crate::anim::FadeIn),
    /// which keep its style.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let square = sc.add(Square(1.0).fill(RED, 0.8));
    /// sc.play(square.anim().opacity(0.3));
    /// assert_eq!(sc.get(square).stroke.paint.color().3, 0.3);
    /// assert_eq!(sc.get(square).fill.opacity, 0.3);
    /// ```
    pub fn opacity(self, opacity: f32) -> Self {
        step!(self, opacity(opacity), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    let part = |from: &Paint, now: &Paint| {
                        let from = lerp(from.max_alpha(), opacity, a);
                        now.with_opacity(from)
                    };
                    o.stroke.paint = part(&st.stroke.paint, &o.stroke.paint);
                    if st.fill.opacity > 0.0 {
                        o.fill.opacity = lerp(st.fill.opacity, opacity, a);
                    }
                    let to = if opacity > 0.0 { 1.0 } else { 0.0 };
                    o.fading = Fading::between(st.presence(), to, a);
                    if let (Some(from), Some(now)) = (&st.backdrop, &mut o.backdrop) {
                        now.paint = part(&from.paint, &now.paint);
                    }
                });
            })
        })
    }

    /// Takes the outline behind it to one of this paint and width, which appears if there was none:
    /// see [`VItem::backdrop`].
    #[track_caller]
    pub fn backdrop(self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        step!(self, backdrop(paint, width), {
            let to = Some(Stroke::new(paint, width));
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    let mut from = st.backdrop.clone();
                    if let (Some(from), Some(now)) = (&mut from, &o.backdrop) {
                        from.paint = carried(&from.paint, &now.paint, is_divided(st, o));
                    }
                    o.backdrop = lerp_backdrop(&from, &to, ArcStep::new(0.0, a));
                });
            })
        })
    }

    /// Draws it over what has a lower `z` and under what has a higher one, from the start of the
    /// animation on.
    pub fn z_index(self, z: i32) -> Self {
        step!(self, z_index(z), {
            self.keeping_shape(move |_, _, out| {
                out.root_mut().z_index(z);
            })
        })
    }

    /// Animates how much the surfaces [shine](crate::item::Fill#structfield.shine), from `0` to
    /// `1`.
    pub fn shine(self, shine: f32) -> Self {
        step!(self, shine(shine), {
            self.keeping_shape(move |s, a, out| {
                zip_family(s.root(), out.root_mut(), &|st, o| {
                    o.fill.shine = lerp(st.fill.shine, shine, a);
                });
            })
        })
    }

    /// Animates how much light a [light](struct@crate::item::PointLight) gives. With `0` it is
    /// off, and everything is as dark as without the light of the camera.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.add(Sphere(1.0));
    /// let lamp = sc.add(PointLight((2.0, 2.0, 4.0)));
    /// sc.play(lamp.anim().intensity(0.0)); // the light goes off
    /// ```
    pub fn intensity(self, intensity: f32) -> Self {
        step!(self, intensity(intensity), {
            self.on_lamps(move |from, a, now| now.intensity = lerp(from.intensity, intensity, a))
        })
    }

    /// Animates how far a [light](struct@crate::item::PointLight) gets, in units of the scene.
    pub fn reach(self, reach: f32) -> Self {
        step!(self, reach(reach), {
            self.on_lamps(move |from, a, now| now.reach = reach_between(from.reach, reach, a))
        })
    }

    /// Changes the lights of the family, from what each one is at the start.
    fn on_lamps(self, change: impl Fn(&Lamp, f32, &mut Lamp) + Send + Sync + 'static) -> Self {
        self.keeping_shape(move |s, a, out| {
            zip_family(s.root(), out.root_mut(), &|st, o| {
                if let (Kind::Light(from), Kind::Light(now)) = (&st.kind, &mut o.kind) {
                    change(from, a, now);
                }
            });
        })
    }

    /// Points a [spot light](struct@crate::item::SpotLight) at `target`, which is a place
    /// as in [`move_to`](Self::move_to). It stays where it is.
    ///
    /// # Panics
    ///
    /// As [`move_to`](Self::move_to).
    #[track_caller]
    pub fn aim_at(self, target: impl Into<Place>) -> Self {
        let target = target.into();
        step_to!(self, aim_at(=> target), {
            self.op_to(Goal::Point, target, |target, step, out| {
                for_family_mut(out.root_mut(), &mut |v| {
                    if let Some(aim) = aim_of(v) {
                        *aim += step.part_of(target - *aim);
                    }
                });
            })
        })
    }

    /// Fades both stroke and fill paint to `paint`.
    #[track_caller]
    pub fn color(self, paint: impl IntoPaint) -> Self {
        let paint = paint.into_paint();
        step!(self, color(paint), {
            self.stroke_color(paint.clone()).fill_color(paint)
        })
    }

    /// Moves the first point to `target`, keeping the last point fixed (rotates
    /// and scales). A [`Line3D`](struct@crate::item::Line3D) and an
    /// [`Arrow3D`](struct@crate::item::Arrow3D) stay as thick as they are, and other points that
    /// are not those of curves, where they are.
    /// `target` is a place as in [`move_to`](Self::move_to).
    ///
    /// # Panics
    ///
    /// As [`move_to`](Self::move_to).
    #[track_caller]
    pub fn put_start_on(self, target: impl Into<Place>) -> Self {
        let target = target.into();
        step_to!(self, put_start_on(=> target), {
            self.op_to(Goal::Point, target, |target, step, out| {
                if let Some(rod) = Rod::of(out.root()) {
                    let now = rod.start + step.part_of(target - rod.start);
                    return rod.between(now, rod.end).put(out.root_mut());
                }
                let pts = out.root().curves();
                let (Some(&p0), Some(&end)) = (pts.first(), pts.last()) else {
                    return;
                };
                if pts.len() < 2 {
                    return;
                }
                let now = p0 + step.part_of(target - p0);
                if let Some(m) = pivot_matrix(end, p0 - end, now - end) {
                    out.root_mut().apply_matrix(m);
                }
            })
        })
    }

    /// Moves the last point to `target`, keeping the first point fixed (rotates
    /// and scales). A [`Line3D`](struct@crate::item::Line3D) and an
    /// [`Arrow3D`](struct@crate::item::Arrow3D) stay as thick as they are, and other points that
    /// are not those of curves, where they are.
    /// `target` is a place as in [`move_to`](Self::move_to).
    ///
    /// # Panics
    ///
    /// As [`move_to`](Self::move_to).
    #[track_caller]
    pub fn put_end_on(self, target: impl Into<Place>) -> Self {
        let target = target.into();
        step_to!(self, put_end_on(=> target), {
            self.op_to(Goal::Point, target, |target, step, out| {
                if let Some(rod) = Rod::of(out.root()) {
                    let now = rod.end + step.part_of(target - rod.end);
                    return rod.between(rod.start, now).put(out.root_mut());
                }
                let pts = out.root().curves();
                let (Some(&p0), Some(&end)) = (pts.first(), pts.last()) else {
                    return;
                };
                if pts.len() < 2 {
                    return;
                }
                let now = end + step.part_of(target - end);
                if let Some(m) = pivot_matrix(p0, end - p0, now - p0) {
                    out.root_mut().apply_matrix(m);
                }
            })
        })
    }

    /// Fades stroke, fill and backdrop (paints, width, opacity) to those of `target`, which is an
    /// item of the scene, by its handle, or a `&` of one that is not in it. The cap and the join
    /// change at the start, and each item keeps its fill rule. Its place and its shape do not
    /// change.
    ///
    /// The style of an item of the scene is the one that is seen when the animation starts.
    ///
    /// The style of the target's root is applied to the whole family. A group has none of its
    /// own: take that of one of its parts, as `g.part(&[0])`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let a = sc.add(Square(1.0));
    /// let b = sc.add(Circle(1.0).fill(RED, 0.5));
    /// sc.play(a.anim().match_style(b));
    /// assert_eq!(sc.get(a).fill, sc.get(b).fill);
    /// sc.play(a.anim().match_style(&Dot(ORIGIN).color(BLUE)));
    /// ```
    pub fn match_style(self, target: impl Styled) -> Self {
        target.paint(self)
    }

    /// [`match_style`](Self::match_style) for an item that is not in the scene.
    pub(super) fn painted_as(self, target: &VItem) -> Self {
        step!(self, match_style(target), {
            let mut out = self;
            out.says_code();
            out.ops.push(Step::Ready(Self::towards_style(target)));
            out
        })
    }

    /// The same, for one of the scene.
    pub(super) fn painted_later(mut self, step: impl LateStep<T> + 'static) -> Self {
        let reshapes = self.reshapes;
        self = self.late(step);
        self.reshapes = reshapes;
        self
    }

    /// The step that takes the whole family to the style of `target`.
    pub(super) fn towards_style(target: &VItem) -> Op<T> {
        let t = target.clone();
        Arc::new(move |s: &T, a, out: &mut T| {
            zip_family(s.root(), out.root_mut(), &|st, o| {
                o.fade_fill_from(st, t.fill.opacity, a);
                let discrete = if a == 0.0 { st } else { &t };
                let divided = is_divided(st, o);
                o.stroke = Stroke {
                    paint: carried(&st.stroke.paint, &o.stroke.paint, divided)
                        .lerp(&t.stroke.paint, a),
                    width: lerp_width(st.stroke.width, t.stroke.width, a),
                    cap: discrete.stroke.cap,
                    join: discrete.stroke.join,
                };
                o.fill.paint = carried(&st.fill.paint, &o.fill.paint, false).lerp(&t.fill.paint, a);
                o.fill.opacity = lerp(st.fill.opacity, t.fill.opacity, a);
                o.fill.shine = lerp(st.fill.shine, t.fill.shine, a);
                let mut from = st.backdrop.clone();
                if let (Some(from), Some(now)) = (&mut from, &o.backdrop) {
                    from.paint = carried(&from.paint, &now.paint, divided);
                }
                o.backdrop = lerp_backdrop(&from, &t.backdrop, ArcStep::new(0.0, a));
            });
        })
    }
}

impl<T: Item + Interpolate> AnimBuilder<T> {
    /// Takes it to how `edit` leaves it, for a change that has no method of its own.
    ///
    /// `edit` changes a copy of what the steps before leave. That is where this step ends,
    /// and on the way the two are [interpolated](Interpolate): every point goes in a
    /// straight line and every color fades. So a turn in here shrinks midway, unlike
    /// [`rotate`](Self::rotate): a change that has its own method is better with it.
    ///
    /// If `edit` changes how many points or children there are, there is nothing between the
    /// two, and the item changes all at once at the end. For that there is
    /// [`Transform`](struct@crate::anim::Transform).
    ///
    /// It must depend only on what it gets, because the timeline runs it at any instant and
    /// in any order.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let bars = sc.add(vgroup![Rectangle(1.0, 2.0), Rectangle(1.0, 1.0)]);
    /// sc.play(bars.anim().shift(LEFT).to(|v| {
    ///     v.arrange(RIGHT, 0.5);
    ///     v.children[1].root_mut().fill(YELLOW, 1.0);
    /// }));
    /// assert_eq!(sc.get(bars).children[1].fill.opacity, 1.0);
    /// ```
    pub fn to(self, edit: impl Fn(&mut T) + Send + Sync + 'static) -> Self {
        self.op(move |_, a, out| {
            if a == 0.0 {
                return;
            }
            let mut end = out.clone();
            edit(&mut end);
            *out = if a == 1.0 {
                end
            } else {
                out.interpolate(&end, a)
            };
        })
    }
}

impl AnimBuilder<ValueTracker> {
    /// Animates the value to `v`.
    ///
    /// # Panics
    ///
    /// When played, if the value [goes on by itself](Handle::run).
    pub fn value(self, v: f32) -> Self {
        step!(self, value(v), {
            self.op(move |s, a, out| out.value = lerp(s.value, v, a))
                .driving("`value`")
        })
    }

    /// Adds `d` to the value, relative to what earlier ops left.
    ///
    /// Sequential: `value(v).increment(d)` ends at `v + d`; a `value`
    /// after `increment` overwrites it.
    ///
    /// # Panics
    ///
    /// As [`value`](Self::value).
    #[track_caller]
    pub fn increment(self, d: f32) -> Self {
        step!(self, increment(d), {
            self.op(move |_, a, out| out.value += d * a)
                .driving("`increment`")
        })
    }
}

impl AnimBuilder<ComplexTracker> {
    /// Animates the number to `z`, in a straight line: a [`Complex`], a real number, or
    /// `(re, im)`. To go around `0` there is [`turn_to`](Self::turn_to).
    pub fn value(self, z: impl Into<Complex>) -> Self {
        let Complex { re, im } = z.into();
        step!(self, value(re, im), {
            self.op(move |s, a, out| {
                out.re = lerp(s.re, re, a);
                out.im = lerp(s.im, im, a);
            })
        })
    }

    /// Adds `d` to the number, relative to what earlier ops left.
    ///
    /// Sequential: `value(z).increment(d)` ends at `z + d`; a `value` or a `turn_to` after
    /// `increment` overwrites it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let z = sc.add(ComplexTracker(1.0, 2.0));
    /// sc.play(z.anim().increment(Complex::I));
    /// sc.play(z.anim().increment(-1.0));
    /// assert_eq!(sc.value(z), Complex::new(0.0, 3.0));
    /// ```
    pub fn increment(self, d: impl Into<Complex>) -> Self {
        let Complex { re, im } = d.into();
        step!(self, increment(re, im), {
            self.op(move |_, a, out| {
                out.re += re * a;
                out.im += im * a;
            })
        })
    }

    /// Animates the number to `z` around `0`: its angle and its distance to `0` change, each one
    /// evenly. It turns to the side that is nearer, and counterclockwise for half a turn.
    ///
    /// From `0`, or to it, there is no angle to change, and it goes in a straight line. For
    /// another side, or for more turns, there is [`rotate`](Self::rotate).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let z = sc.add(ComplexTracker(1.0, 0.0));
    /// sc.play(z.anim().turn_to(Complex::new(0.0, 3.0)).rate(linear));
    /// let halfway = sc.finish().eval_item(z, 0.5).unwrap().value();
    /// assert!((halfway - Complex::polar(2.0, PI / 4.0)).abs() < 1e-5);
    /// ```
    pub fn turn_to(self, z: impl Into<Complex>) -> Self {
        let z = z.into();
        step!(self, turn_to(z.re, z.im), {
            self.op(move |s, a, out| out.set_value(s.value().turned_to(z, a)))
        })
    }

    /// Turns the number around `0`, counterclockwise if `angle`, in radians, is positive. It
    /// starts from what earlier ops left, and gives as many turns as the angle has.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let z = sc.add(ComplexTracker(2.0, 0.0));
    /// sc.play(z.anim().rotate(-1.5 * PI).duration(3.0)); // three quarters of a turn
    /// assert!((sc.value(z) - 2.0 * Complex::I).abs() < 1e-5);
    /// ```
    pub fn rotate(self, angle: f32) -> Self {
        step!(self, rotate(angle), {
            self.op(move |_, a, out| out.set_value(out.value() * Complex::polar(1.0, angle * a)))
        })
    }
}
