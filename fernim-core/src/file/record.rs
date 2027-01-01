//! Recording the scene of a [`SceneFile`] again.

use super::registry::{SIDES, message_of};
use super::steps::{At, Link, Step};
use super::words::{
    Fielded, Fields, Whole, args, as_type, how, is_item, is_of_item, no_step, read_step, system,
};
use super::{FileError, ObjectEntry, Registry, SceneFile, within};
use crate::anim::{
    Add, AnimBuilder, Animation, ApplyWave, Blink, Broadcast, ChangeSpeed, Circumscribe, Clear,
    Create, Cycle, DrawBorderThenFill, FadeIn, FadeOut, FadeTransform, Flash, FocusOn, GroupExt,
    GrowFromCenter, GrowFromEdge, GrowFromPoint, Indicate, LaggedStart, MoveAlongPath, Mover,
    ReplacementTransform, Restore, ShowPassingFlash, Succession, Swap, Trace, Transform,
    TransformFromCopy, TransformMatchingShapes, Uncreate, Wait, Wiggle, Write,
};
use crate::coords::{
    Axes, Axes3D, ComplexPlane, CoordPoint, CoordSystem, NumberLine, Place, PolarPlane, SystemRef,
};
use crate::item::{BraceItem, ComplexTracker, Item, Paint, Point, VItem, ValueTracker, Visual};
use crate::math::rate::Rate;
use crate::scene::{
    Addable, Camera, Follow, FrameRect, InsetMotion, InsetView, IntoTarget, Linked, Live, Recorder,
    Scene, Stepped, Target, read_run,
};
use crate::timeline::{Handle, ItemId};
use glam::{Mat4, Vec3};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::any::Any;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// The name of the camera, which is in every scene.
pub(super) const CAMERA: &str = "camera";

/// A scene that comes from a file: see [`SceneFile::record`].
pub struct OpenedScene {
    /// The scene, as if its code had just run. It can go on, and
    /// [`finish`](crate::scene::Scene::finish) gives its timeline.
    pub scene: Scene,
    items: Items,
    missing: Vec<String>,
}

impl OpenedScene {
    /// The handle of the object with this `id`, or `None` if there is none or it is of another
    /// type.
    pub fn get<T: Item>(&self, id: &str) -> Option<Handle<T>> {
        as_type(self.items.all.get(id)?.handle())
    }

    /// The names of the objects and the animations that the registry does not have. There is a
    /// box of dashes in the place of an object, as large as it was, and nothing moves while an
    /// animation lasts.
    pub fn missing(&self) -> &[String] {
        &self.missing
    }
}

impl fmt::Debug for OpenedScene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut ids: Vec<_> = self.items.all.keys().collect();
        ids.sort();
        f.debug_struct("OpenedScene")
            .field("ids", &ids)
            .field("missing", &self.missing)
            .finish_non_exhaustive()
    }
}

/// The items of the scene that is being opened.
#[derive(Default)]
pub(super) struct Items {
    all: HashMap<String, Arc<dyn Actor>>,
    /// The parts that are used, by how they are written, and the whole of an item with a type of
    /// its own where a [`VItem`] is asked for.
    parts: HashMap<String, Whole>,
    /// One of those last that is not there yet.
    wanted: Option<String>,
    /// How many pieces the scene uses of the object that is being added, if nothing draws it.
    pub(super) pieces: usize,
}

impl Items {
    /// The item that `v` refers to.
    pub(super) fn find<T: Item>(&mut self, v: &Value) -> Result<Handle<T>, String> {
        let wrong = |name: &str| {
            let kind = std::any::type_name::<T>().rsplit("::").next();
            format!("{name} is not a `{}`", kind.unwrap_or_default())
        };
        let Value::String(name) = v else {
            let part = self.parts.get(&v.to_string());
            let part = part.ok_or_else(|| format!("{v} is not an item"))?;
            return as_type(part).ok_or_else(|| wrong(&v.to_string()));
        };
        let actor = self.actor(name)?;
        if let Some(h) = as_type(actor.handle()) {
            return Ok(h);
        }
        if let Some(whole) = self.parts.get(name) {
            return as_type(whole).ok_or_else(|| wrong(&format!("`{name}`")));
        }
        if std::any::TypeId::of::<T>() == std::any::TypeId::of::<VItem>() {
            self.wanted = Some(name.clone());
        }
        Err(wrong(&format!("`{name}`")))
    }

    fn actor(&self, name: &str) -> Result<&Arc<dyn Actor>, String> {
        let actor = self.all.get(name);
        actor.ok_or_else(|| format!("there is no object `{name}` in the scene"))
    }

    pub(super) fn id(&self, name: &str) -> Result<ItemId, String> {
        Ok(self.actor(name)?.id())
    }

    /// The center of `name`, wherever it goes.
    pub(super) fn center(&self, name: &str) -> Result<Follow, String> {
        let center = self.actor(name)?.center();
        center.ok_or_else(|| format!("`{name}` cannot be followed: {NOT_DRAWN}"))
    }

    /// The edge of `name` towards `direction`, wherever it goes.
    pub(super) fn edge(&self, name: &str, direction: Vec3) -> Result<Follow, String> {
        let edge = self.actor(name)?.edge(direction);
        edge.ok_or_else(|| format!("`{name}` has no edges: {NOT_DRAWN}"))
    }

    /// The item that `v` refers to, and its trace.
    pub(super) fn traced(&mut self, v: &Value) -> Result<(ItemId, Trace), String> {
        let Value::String(name) = v else {
            let part = self.find::<VItem>(v)?;
            return Ok((part.id, part.trace()));
        };
        let actor = self.actor(name)?;
        let trace = actor.trace();
        let trace = trace.ok_or_else(|| format!("`{name}` leaves no trace: {NOT_DRAWN}"))?;
        Ok((actor.id(), trace))
    }

    /// The tip of `name`, or that of its first `n` vectors, wherever it goes.
    pub(super) fn tip(&self, name: &str, n: Option<usize>) -> Result<Follow, String> {
        let tip = self.actor(name)?.tip(n);
        tip.ok_or_else(|| format!("`{name}` has no such tip"))
    }

    pub(super) fn system(&self, name: &str) -> Result<SystemRef, String> {
        let system = self.actor(name)?.system();
        system
            .ok_or_else(|| format!("`{name}` has no coordinates: it is not axes or a number line"))
    }
}

/// Reads or changes the items of the scene that is being opened.
fn items<R>(f: impl FnOnce(&mut Items) -> R) -> R {
    within::with_items(f).expect("fernim: no scene is being opened")
}

const NOT_DRAWN: &str = "it is only a value, which is not drawn";

/// The handle of an item, whatever its type.
pub(super) trait Actor: Send + Sync {
    fn handle(&self) -> &dyn Any;
    fn id(&self) -> ItemId;
    fn name(&self, sc: &mut Scene, name: &str);
    fn show(&self, sc: &mut Scene);
    fn remove(&self, sc: &mut Scene);
    /// Puts the state `to` in its place, whose root is `root` if it is drawn.
    fn set(&self, sc: &mut Scene, to: &dyn Any, root: Option<&VItem>) -> Result<(), String>;
    /// Leaves it out of what `clear` hides.
    fn keep_in(&self, clear: Clear) -> Clear;
    /// The steps of its `.anim()`.
    fn anim(&self, a: Steps) -> Result<Box<dyn Animation>, String>;
    /// Does the step `what` at every instant, with what `formula` gives.
    fn live(&self, sc: &mut Scene, what: &str, formula: &Value) -> Result<(), String>;
    fn clear_updaters(&self, sc: &mut Scene);
    fn save(&self, sc: &mut Scene);
    /// The animation that takes it back to what was saved.
    fn restore(&self, fields: &mut Fields) -> Result<Made, String>;
    /// Shows it when `offset` seconds of an animation have passed.
    fn show_at(&self, rec: &mut Recorder, offset: f32);

    /// It, for what moves several items.
    fn mover(&self) -> Result<Box<dyn Mover>, String> {
        Err(NOT_DRAWN.into())
    }
    /// Whether it is only in the place of another one: see [`Stand`].
    fn is_unknown(&self) -> bool {
        false
    }
    fn system(&self) -> Option<SystemRef> {
        None
    }
    /// Its center, for what follows it.
    fn center(&self) -> Option<Follow> {
        None
    }
    /// Its edge towards a direction, for what follows it.
    fn edge(&self, _: Vec3) -> Option<Follow> {
        None
    }
    fn trace(&self) -> Option<Trace> {
        None
    }
    /// Its tip, or that of its first `n` vectors.
    fn tip(&self, _n: Option<usize>) -> Option<Follow> {
        None
    }
    /// The pieces that `what` picks in the way `how`.
    fn pieces(&self, _: &mut Scene, _how: &str, _what: &Value) -> Result<Whole, String> {
        Err(NOT_DRAWN.into())
    }
    /// Follows a system: see `Scene::link`.
    fn link(&self, _: &mut Scene, _: SystemRef, _: Option<Option<Vec3>>) -> Result<(), String> {
        Err(NOT_DRAWN.into())
    }
    fn detach(&self, _: &mut Scene) -> Result<(), String> {
        Err(NOT_DRAWN.into())
    }
    /// The animation `name` of what goes on by itself, if it does.
    fn by_itself(&self, _name: &str, _: &mut Fields) -> Option<Result<Option<Made>, String>> {
        None
    }
    /// The animation `name` of the library, if there is one.
    fn animation(&self, _name: &str, _: &mut Fields) -> Result<Option<Made>, String> {
        Err(NOT_DRAWN.into())
    }
}

pub(super) type Made = Box<dyn Animation>;

/// What `anim` has in a file.
pub(super) struct Steps {
    steps: Vec<Value>,
    duration: f32,
    rate: Rate,
    path_arc: f32,
}

impl Steps {
    fn read(f: &mut Fields) -> Result<Self, String> {
        Ok(Self {
            steps: f.take("do")?,
            duration: f.or("duration", 1.0)?,
            rate: f.or("rate", Rate::default())?,
            path_arc: f.or("path_arc", 0.0)?,
        })
    }

    fn all<T: Item>(
        &self,
        h: Handle<T>,
        mut step: impl FnMut(AnimBuilder<T>, &str, &Value) -> Result<AnimBuilder<T>, String>,
    ) -> Result<AnimBuilder<T>, String> {
        let mut b = h.anim().duration(self.duration).rate(self.rate.clone());
        for v in &self.steps {
            let (name, args) = read_step(v)?;
            b = step(b, name, args)?;
        }
        Ok(b)
    }
}

/// An item that is drawn.
pub(super) struct Drawn<T: Visual>(pub(super) Handle<T>);

impl<T: Visual> Actor for Drawn<T> {
    fn mover(&self) -> Result<Box<dyn Mover>, String> {
        Ok(Box::new(self.0.into_target()))
    }
    fn handle(&self) -> &dyn Any {
        &self.0
    }
    fn id(&self) -> ItemId {
        self.0.id
    }
    fn name(&self, sc: &mut Scene, name: &str) {
        sc.name(self.0, name);
    }
    fn show(&self, sc: &mut Scene) {
        sc.show(self.0);
    }
    fn remove(&self, sc: &mut Scene) {
        sc.remove(self.0);
    }
    fn set(&self, sc: &mut Scene, to: &dyn Any, root: Option<&VItem>) -> Result<(), String> {
        let same = to.downcast_ref::<T>();
        let root = same.map(Visual::root).or(root);
        let root = root.ok_or("it is of another kind")?;
        sc.set(self.0, |v| match same {
            Some(same) => *v = same.clone(),
            None => *v.root_mut() = root.clone(),
        });
        Ok(())
    }
    fn keep_in(&self, clear: Clear) -> Clear {
        clear.keep(self.0)
    }
    fn anim(&self, a: Steps) -> Result<Made, String> {
        let b = a.all(self.0, visual_step)?;
        Ok(if a.path_arc == 0.0 {
            b.boxed()
        } else {
            b.path_arc(a.path_arc).boxed()
        })
    }
    fn live(&self, sc: &mut Scene, what: &str, formula: &Value) -> Result<(), String> {
        sc.live_value(self.0, what, formula)
    }
    fn clear_updaters(&self, sc: &mut Scene) {
        sc.clear_updaters(self.0);
    }
    fn save(&self, sc: &mut Scene) {
        sc.save(self.0);
    }
    fn restore(&self, fields: &mut Fields) -> Result<Made, String> {
        Ok(Restore::new(self.0).timed(fields)?.boxed())
    }
    fn show_at(&self, rec: &mut Recorder, offset: f32) {
        rec.show(self.0, offset);
    }
    fn system(&self) -> Option<SystemRef> {
        fn of<S: CoordSystem>(h: &dyn Any) -> Option<SystemRef> {
            as_type::<S>(h).map(SystemRef::new)
        }
        let known = [
            of::<Axes>,
            of::<Axes3D>,
            of::<NumberLine>,
            of::<PolarPlane>,
            of::<ComplexPlane>,
        ];
        known.iter().find_map(|of| of(&self.0))
    }
    fn center(&self) -> Option<Follow> {
        Some(self.0.into())
    }
    fn edge(&self, direction: Vec3) -> Option<Follow> {
        Some(self.0.edge(direction))
    }
    fn trace(&self) -> Option<Trace> {
        Some(self.0.trace())
    }
    fn tip(&self, n: Option<usize>) -> Option<Follow> {
        let own = T::tip_in_file(self.0, n);
        if own.is_some() {
            return own;
        }
        let brace = as_type::<BraceItem>(&self.0).filter(|_| n.is_none());
        brace.map(Handle::<BraceItem>::tip)
    }
    fn pieces(&self, sc: &mut Scene, how: &str, what: &Value) -> Result<Whole, String> {
        let target = match how {
            "part" => self.0.part(&args::<Vec<usize>>(how, what)?),
            "parts" => parts(self.0, &args::<Vec<Vec<usize>>>(how, what)?),
            _ => parts(self.0, &sc.get(self.0).pieces(how, what)?),
        };
        sc.find(target)
    }
    fn link(
        &self,
        sc: &mut Scene,
        system: SystemRef,
        pin: Option<Option<Vec3>>,
    ) -> Result<(), String> {
        sc.link(self.0, system, pin);
        Ok(())
    }
    fn detach(&self, sc: &mut Scene) -> Result<(), String> {
        sc.detach(self.0);
        Ok(())
    }
    fn animation(&self, name: &str, fields: &mut Fields) -> Result<Option<Made>, String> {
        visual::<T>(name, fields)
    }
    fn by_itself(&self, name: &str, fields: &mut Fields) -> Option<Result<Option<Made>, String>> {
        T::by_itself(self.0, name, fields)
    }
}

/// The box in the place of an object that is not known. What its type can do is not known either,
/// so what a box cannot do is not done. With the pieces that the file uses of it, each one a child of
/// the box after its sides.
struct Stand(Drawn<VItem>, Vec<String>);

impl Actor for Stand {
    fn mover(&self) -> Result<Box<dyn Mover>, String> {
        self.0.mover()
    }
    fn is_unknown(&self) -> bool {
        true
    }
    /// The coordinates of the scene.
    fn system(&self) -> Option<SystemRef> {
        Some(SystemRef::plain(self.0.0))
    }
    fn center(&self) -> Option<Follow> {
        self.0.center()
    }
    fn edge(&self, direction: Vec3) -> Option<Follow> {
        self.0.edge(direction)
    }
    fn trace(&self) -> Option<Trace> {
        self.0.trace()
    }
    /// The middle of the box.
    fn tip(&self, _: Option<usize>) -> Option<Follow> {
        self.0.center()
    }
    fn handle(&self) -> &dyn Any {
        self.0.handle()
    }
    fn id(&self) -> ItemId {
        self.0.id()
    }
    fn name(&self, sc: &mut Scene, name: &str) {
        self.0.name(sc, name);
    }
    fn show(&self, sc: &mut Scene) {
        self.0.show(sc);
    }
    fn remove(&self, sc: &mut Scene) {
        self.0.remove(sc);
    }
    fn set(&self, sc: &mut Scene, to: &dyn Any, root: Option<&VItem>) -> Result<(), String> {
        self.0.set(sc, to, root)
    }
    fn keep_in(&self, clear: Clear) -> Clear {
        self.0.keep_in(clear)
    }
    fn anim(&self, mut a: Steps) -> Result<Made, String> {
        let known = |v: &Value| {
            let step = read_step(v)
                .and_then(|(name, args)| visual_step(self.0.0.anim(), name, args).map(|_| ()));
            step.is_ok()
        };
        a.steps.retain(known);
        self.0.anim(a)
    }
    fn live(&self, sc: &mut Scene, what: &str, formula: &Value) -> Result<(), String> {
        // the steps of its own type are not known
        let own = no_step(what);
        match self.0.live(sc, what, formula) {
            Err(e) if e.ends_with(&own) => Ok(()),
            done => done,
        }
    }
    fn clear_updaters(&self, sc: &mut Scene) {
        self.0.clear_updaters(sc);
    }
    fn save(&self, sc: &mut Scene) {
        self.0.save(sc);
    }
    fn restore(&self, fields: &mut Fields) -> Result<Made, String> {
        self.0.restore(fields)
    }
    fn show_at(&self, rec: &mut Recorder, offset: f32) {
        self.0.show_at(rec, offset);
    }
    /// The box that is there for them, or all of it.
    fn pieces(&self, sc: &mut Scene, how: &str, what: &Value) -> Result<Whole, String> {
        let name = piece(how, what);
        let place = self.1.iter().position(|p| *p == name);
        let path: Vec<Value> = place.map(|i| (SIDES + i).into()).into_iter().collect();
        self.0.pieces(sc, "part", &Value::Array(path))
    }
    fn link(&self, _: &mut Scene, _: SystemRef, _: Option<Option<Vec3>>) -> Result<(), String> {
        Ok(())
    }
    fn detach(&self, sc: &mut Scene) -> Result<(), String> {
        self.0.detach(sc)
    }
    fn animation(&self, name: &str, fields: &mut Fields) -> Result<Option<Made>, String> {
        self.0.animation(name, fields)
    }
}

fn parts<T: Visual>(h: Handle<T>, paths: &[Vec<usize>]) -> Target<VItem> {
    let paths: Vec<&[usize]> = paths.iter().map(Vec::as_slice).collect();
    h.parts(&paths)
}

/// An item that is not drawn: a number or the camera.
pub(super) struct Plain<T: Stepped>(pub(super) Handle<T>);

impl<T: Stepped> Actor for Plain<T> {
    fn handle(&self) -> &dyn Any {
        &self.0
    }
    fn id(&self) -> ItemId {
        self.0.id
    }
    fn name(&self, sc: &mut Scene, name: &str) {
        sc.name(self.0, name);
    }
    fn show(&self, sc: &mut Scene) {
        sc.show(self.0);
    }
    fn remove(&self, sc: &mut Scene) {
        sc.remove(self.0);
    }
    fn set(&self, sc: &mut Scene, to: &dyn Any, _: Option<&VItem>) -> Result<(), String> {
        let to = to.downcast_ref::<T>().ok_or("it is of another kind")?;
        sc.set(self.0, |v| {
            let before = (v as &dyn Any).downcast_ref::<Camera>().copied();
            *v = to.clone();
            // it is not in the state of a file
            if let (Some(before), Some(now)) = (before, (v as &mut dyn Any).downcast_mut()) {
                Camera::keep_following(now, &before);
            }
        });
        Ok(())
    }
    fn keep_in(&self, clear: Clear) -> Clear {
        clear.keep(self.0)
    }
    fn anim(&self, a: Steps) -> Result<Made, String> {
        Ok(a.all(self.0, T::do_step)?.boxed())
    }
    fn live(&self, sc: &mut Scene, what: &str, formula: &Value) -> Result<(), String> {
        sc.live_value(self.0, what, formula)
    }
    fn clear_updaters(&self, sc: &mut Scene) {
        sc.clear_updaters(self.0);
    }
    fn save(&self, sc: &mut Scene) {
        sc.save(self.0);
    }
    fn restore(&self, fields: &mut Fields) -> Result<Made, String> {
        Ok(Restore::of_value(self.0).timed(fields)?.boxed())
    }
    fn show_at(&self, rec: &mut Recorder, offset: f32) {
        rec.show(self.0, offset);
    }
}

/// The step `name` of the builder of any item that is drawn, or else that of its type.
pub(crate) fn visual_step<T: Visual>(
    b: AnimBuilder<T>,
    name: &str,
    a: &Value,
) -> Result<AnimBuilder<T>, String> {
    /// A direction by its name.
    #[derive(Deserialize)]
    struct To(#[serde(with = "super::direction")] Vec3);
    Ok(match name {
        "shift" => b.shift(args::<Point>(name, a)?.0),
        "move_to" => b.move_to(args::<Place>(name, a)?),
        "to_edge" => {
            let (To(direction), buff) = args(name, a)?;
            b.to_edge(direction, buff)
        }
        "to_edge_of" => {
            let (frame, To(direction), buff) = args::<(FrameRect, _, _)>(name, a)?;
            b.to_edge_of(frame, direction, buff)
        }
        "next_to" => {
            let (near, To(direction), buff) = args::<(Value, _, _)>(name, a)?;
            if is_item(&near) {
                b.next_to(args::<Target<VItem>>(name, &near)?, direction, buff)
            } else if is_of_item(&near) {
                b.next_to(args::<Follow>(name, &near)?, direction, buff)
            } else if near.is_object() {
                b.next_to(args::<CoordPoint>(name, &near)?, direction, buff)
            } else {
                b.next_to(args::<Point>(name, &near)?, direction, buff)
            }
        }
        "align_to" => {
            let (near, To(direction)) = args::<(Value, _)>(name, a)?;
            if is_item(&near) {
                b.align_to(args::<Target<VItem>>(name, &near)?, direction)
            } else if is_of_item(&near) {
                b.align_to(args::<Follow>(name, &near)?, direction)
            } else if near.is_object() {
                b.align_to(args::<CoordPoint>(name, &near)?, direction)
            } else {
                b.align_to(args::<Point>(name, &near)?, direction)
            }
        }
        "scale" => b.scale(args(name, a)?),
        "scale_about" => {
            let (factor, about) = args::<(_, Place)>(name, a)?;
            b.scale_about(factor, about)
        }
        "stretch" => {
            let (factor, dim) = args(name, a)?;
            b.stretch(factor, dim)
        }
        "fit_width" => b.fit_width(args(name, a)?),
        "fit_height" => b.fit_height(args(name, a)?),
        "rotate" => b.rotate(args(name, a)?),
        "rotate_about" => {
            let (angle, about) = args::<(_, Place)>(name, a)?;
            b.rotate_about(angle, about)
        }
        "rotate_axis" => {
            let (angle, To(axis), about) = args::<(_, _, Place)>(name, a)?;
            b.rotate_axis(angle, axis, about)
        }
        "apply_matrix" => b.apply_matrix(args::<Mat4>(name, a)?),
        "stroke_color" => b.stroke_color(args::<Paint>(name, a)?),
        "stroke_width" => b.stroke_width(args(name, a)?),
        "fill_color" => b.fill_color(args::<Paint>(name, a)?),
        "fill_opacity" => b.fill_opacity(args(name, a)?),
        "stroke" => {
            let (paint, width) = args::<(Paint, _)>(name, a)?;
            b.stroke(paint, width)
        }
        "fill" => {
            let (paint, opacity) = args::<(Paint, _)>(name, a)?;
            b.fill(paint, opacity)
        }
        "opacity" => b.opacity(args(name, a)?),
        "backdrop" => {
            let (paint, width) = args::<(Paint, _)>(name, a)?;
            b.backdrop(paint, width)
        }
        "z_index" => b.z_index(args(name, a)?),
        "shine" => b.shine(args(name, a)?),
        "intensity" => b.intensity(args(name, a)?),
        "reach" => b.reach(args(name, a)?),
        "aim_at" => b.aim_at(args::<Place>(name, a)?),
        "color" => b.color(args::<Paint>(name, a)?),
        "put_start_on" => b.put_start_on(args::<Place>(name, a)?),
        "put_end_on" => b.put_end_on(args::<Place>(name, a)?),
        "match_style" if is_item(a) => b.match_style(args::<Target<VItem>>(name, a)?),
        "match_style" => b.match_style(&args::<VItem>(name, a)?),
        _ => T::step(b, name, a)?,
    })
}

/// The animation `name` of an item of type `T`.
fn visual<T: Visual>(name: &str, fields: &mut Fields) -> Result<Option<Made>, String> {
    macro_rules! named {
        ($($kind:ident $(<$other:ident>)?),+ $(,)?) => {
            match name {
                $(stringify!($kind) => $kind::<T $(, $other)?>::read(fields)?.boxed(),)+
                _ => return Ok(None),
            }
        };
    }
    Ok(Some(named!(
        FadeIn,
        FadeOut,
        Create,
        Uncreate,
        DrawBorderThenFill,
        Write,
        GrowFromCenter,
        GrowFromPoint,
        GrowFromEdge,
        Indicate,
        Wiggle,
        Add,
        Blink,
        ApplyWave,
        Flash,
        FocusOn,
        Circumscribe,
        ShowPassingFlash,
        Broadcast,
        Transform<VItem>,
        ReplacementTransform<VItem>,
        TransformMatchingShapes<VItem>,
        FadeTransform<VItem>,
        TransformFromCopy<VItem>,
        MoveAlongPath<VItem>,
        Swap<VItem>,
    )))
}

/// A [`ReplacementTransform`], or one that ends as it does, into an item with a type of its own, of which it has only the root:
/// at the end it is the item itself that is shown.
struct Replace {
    anim: Made,
    by: Arc<dyn Actor>,
}

impl Animation for Replace {
    fn duration(&self) -> f32 {
        self.anim.duration()
    }
    fn prepare(&mut self, scene: &mut Scene) {
        self.anim.prepare(scene);
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let d = self.anim.duration();
        self.anim.record(rec);
        self.by.show_at(rec, d);
    }
    fn set_rate(&mut self, rate: &Rate) {
        self.anim.set_rate(rate);
    }
}

/// The name of an animation, or of an object: the first field that is not `lasts`.
fn name_of(v: &Map<String, Value>) -> Option<&String> {
    v.keys().find(|k| *k != "lasts")
}

fn animations(all: &[Value]) -> Result<Vec<Made>, String> {
    all.iter().map(animation).collect()
}

/// The animation that `v` says.
fn animation(v: &Value) -> Result<Made, String> {
    let all = match v {
        Value::Array(all) => return Ok(animations(all)?.boxed()),
        Value::Object(all) => all,
        _ => return Err(format!("{v} is not an animation")),
    };
    let name = name_of(all).ok_or("it does not say which animation it is")?;
    let of = &all[name];
    if name == "Wait" {
        return Ok(Wait(args(name, of)?).boxed());
    }
    let named = |e: String| format!("{name}: {e}");
    if let Some(read) = within::registry().and_then(|r| r.animation_named(name)) {
        return read(of).map_err(named);
    }
    let known = Fields::of(of).and_then(|mut fields| {
        let anim = library(name, &mut fields)?;
        if anim.is_some() {
            fields.end()?;
        }
        Ok(anim)
    });
    // what is code is only a text
    if let Some(anim) = known.or_else(|e| {
        if name == "code" {
            Ok(None)
        } else {
            Err(named(e))
        }
    })? {
        return Ok(anim);
    }
    let lasts = all.get("lasts").and_then(Value::as_f64);
    let lasts = lasts.ok_or_else(|| format!("there is no animation `{name}`"))?;
    if name != "code" {
        within::missing(name);
    }
    Ok(Wait(lasts as f32).boxed())
}

/// One of the animations of the library.
fn library(name: &str, fields: &mut Fields) -> Result<Option<Made>, String> {
    macro_rules! group {
        ($group:expr) => {{
            let group = $group;
            match fields.get("duration")? {
                Some(d) => group.duration(d).boxed(),
                None => group.boxed(),
            }
        }};
    }
    let anims = |fields: &mut Fields| animations(&fields.take::<Vec<Value>>("anims")?);
    Ok(Some(match name {
        "AnimationGroup" => group!(anims(fields)?),
        "Succession" => group!(Succession::new(anims(fields)?)),
        "LaggedStart" => {
            let lag = fields.or("lag_ratio", LaggedStart::DEFAULT_LAG)?;
            group!(LaggedStart::new(anims(fields)?, lag))
        }
        "ChangeSpeed" => {
            let speeds: Vec<(f32, f32)> = fields.take("speeds")?;
            group!(ChangeSpeed::new(anims(fields)?, speeds))
        }
        "Cycle" => {
            let items: Vec<Value> = fields.take("items")?;
            let movers = items.iter().map(|v| subject(v)?.mover());
            let mut cycle = Cycle::of(movers.collect::<Result<_, _>>()?);
            cycle = cycle.duration(fields.or("duration", 1.0)?);
            cycle = cycle.rate(fields.or("rate", Rate::default())?);
            cycle.path_arc(fields.or("path_arc", FRAC_PI_2)?).boxed()
        }
        "Clear" => {
            let kept: Vec<Value> = fields.or("keep", Vec::new())?;
            let mut clear = Clear::read(fields)?;
            for v in &kept {
                clear = subject(v)?.keep_in(clear);
            }
            clear.boxed()
        }
        "InsetMotion" => InsetMotion::read(fields)?.boxed(),
        "anim" => {
            let item = subject(&fields.take("item")?)?;
            item.anim(Steps::read(fields)?)?
        }
        _ => {
            let key = ["item", "from"].into_iter().find(|key| fields.has(key));
            let Some(key) = key else {
                return visual::<VItem>(name, fields); // it may be at a place
            };
            let to = fields.0.get("to").cloned();
            let item = subject(&fields.0[key])?;
            if matches!(name, "Run" | "RunUntil" | "Restart" | "Finish") {
                if let Some(own) = item.by_itself(name, fields) {
                    return own;
                }
                if let Some(h) = as_type::<ValueTracker>(item.handle()) {
                    return read_run(h, name, fields);
                }
                if let Some(h) = as_type::<Camera>(item.handle()) {
                    return read_run(h, name, fields);
                }
                let h = as_type::<VItem>(item.handle()).filter(|_| item.is_unknown());
                h.ok_or("it does not go on by itself")?;
                let d = fields.or("duration", 1.0)?;
                fields.0.clear();
                return Ok(Some(Wait(d).boxed()));
            }
            if name == "Restore" {
                fields.0.shift_remove(key);
                return item.restore(fields).map(Some);
            }
            let Some(anim) = item.animation(name, fields)? else {
                return Ok(None);
            };
            match to.as_ref().and_then(Value::as_str) {
                Some(to) if matches!(name, "ReplacementTransform" | "TransformMatchingShapes") => {
                    let by = items(|items| items.actor(to).cloned())?;
                    Replace { anim, by }.boxed()
                }
                _ => anim,
            }
        }
    }))
}

/// The item that `v` refers to, whatever its type.
fn subject(v: &Value) -> Result<Arc<dyn Actor>, String> {
    items(|items| match v {
        Value::String(name) => items.actor(name).cloned(),
        _ => Ok(Arc::new(Drawn(items.find::<VItem>(v)?)) as Arc<dyn Actor>),
    })
}

/// Finds the parts of items that `v` has, for when it is read.
fn find_parts(sc: &mut Scene, v: &Value) -> Result<(), String> {
    match v {
        Value::Array(all) => all.iter().try_for_each(|v| find_parts(sc, v)),
        Value::Object(all) => {
            let of = all.get("of").and_then(Value::as_str);
            if let (Some(of), Some((how, what))) = (of, how(all)) {
                let actor = items(|items| items.actor(of).cloned())?;
                let part = actor.pieces(sc, how, what)?;
                items(|items| items.parts.insert(v.to_string(), part));
                return Ok(());
            }
            all.values().try_for_each(|v| find_parts(sc, v))
        }
        _ => Ok(()),
    }
}

/// The name of a piece that `what` picks in the way `how`.
fn piece(how: &str, what: &Value) -> String {
    format!("{how} {what}")
}

/// Finds the pieces of the object `id` that `v` uses, each one once.
fn find_pieces(v: &Value, id: &str, out: &mut Vec<String>) {
    match v {
        Value::Array(all) => all.iter().for_each(|v| find_pieces(v, id, out)),
        Value::Object(all) => {
            if let (Some(of), Some((how, what))) = (all.get("of"), how(all)) {
                let name = piece(how, what);
                // `[]` is all of it
                let is_new = of == id && *what != Value::Array(Vec::new()) && !out.contains(&name);
                out.extend(is_new.then_some(name));
            }
            all.values().for_each(|v| find_pieces(v, id, out));
        }
        _ => {}
    }
}

/// Reads `v`, which refers to items of the scene.
fn read_in<R>(
    sc: &mut Scene,
    v: &Value,
    read: impl Fn(&Value) -> Result<R, String>,
) -> Result<R, String> {
    find_parts(sc, v)?;
    loop {
        let out = read(v);
        let Some(name) = items(|items| items.wanted.take()).filter(|_| out.is_err()) else {
            return out;
        };
        let actor = items(|items| items.actor(&name).cloned())?;
        let whole = actor.pieces(sc, "part", &Value::Array(Vec::new()))?;
        items(|items| items.parts.insert(name, whole));
    }
}

/// What a [`Link`] has, with its system.
pub(super) type Linking = Option<(SystemRef, Option<Option<Vec3>>)>;

fn linking(link: Option<&Link>) -> Result<Linking, String> {
    Ok(match link {
        None => None,
        Some(Link::Attach(on)) => Some((system(on)?, None)),
        Some(Link::Pin(At { on, at })) => Some((system(on)?, Some(at.map(|p| p.0)))),
    })
}

/// Adds `item`, which is drawn.
pub(super) fn add_drawn<T: Visual>(
    item: T,
    sc: &mut Scene,
    link: Linking,
    live: &Map<String, Value>,
    visible: bool,
) -> Result<Arc<dyn Actor>, String> {
    Ok(Arc::new(Drawn(match link {
        None if live.is_empty() => item.add_to(sc, visible),
        None => Live::of(item).with(live)?.try_add_to(sc, visible)?,
        Some((system, pin)) => Linked::to(item, system, pin).add_to(sc, visible),
    })))
}

/// What is not drawn, so that only a scene can have it.
fn bare(name: &str, params: &Value) -> Result<Option<Box<dyn Bare>>, String> {
    Ok(Some(match name {
        "ValueTracker" => Box::new(args::<ValueTracker>(name, params)?),
        "ComplexTracker" => Box::new(args::<ComplexTracker>(name, params)?),
        "Camera" => Box::new(args::<Camera>(name, params)?),
        "InsetView" => Box::new(Still(args::<InsetView>(name, params)?)),
        _ => return Ok(None),
    }))
}

trait Bare {
    fn as_any(&self) -> &dyn Any;
    fn add(&self, sc: &mut Scene, visible: bool) -> Arc<dyn Actor>;
}

impl<T: Stepped> Bare for T {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn add(&self, sc: &mut Scene, visible: bool) -> Arc<dyn Actor> {
        Arc::new(Plain(self.clone().add_to(sc, visible)))
    }
}

/// Something that is drawn, as it was at some instant.
struct Still<T>(T);

impl<T: Visual> Bare for Still<T> {
    fn as_any(&self) -> &dyn Any {
        &self.0
    }
    fn add(&self, sc: &mut Scene, visible: bool) -> Arc<dyn Actor> {
        Arc::new(Drawn(self.0.clone().add_to(sc, visible)))
    }
}

struct Recording<'a> {
    file: &'a SceneFile,
    registry: &'a Registry,
    places: HashMap<&'a str, (usize, &'a ObjectEntry)>,
    at: &'a Cell<Where>,
    scene: Scene,
}

impl Recording<'_> {
    /// Puts the object `id` in the scene.
    fn add(&mut self, id: &str, visible: bool) -> Result<(), String> {
        let &(i, o) = self.places.get(id).ok_or_else(|| no_object(id))?;
        // what goes wrong now is the object, and not the step that adds it
        let step = self.at.replace(Where::Object(i));
        let (name, params) = o.is.made_with().ok_or(super::registry::NOT_ONE)?;
        let link = linking(o.link.as_ref())?;
        let has_live = !o.is.live.is_empty();
        let needs_scene = self.registry.scene_object(name);
        let actor = if let Some(v) = bare(name, params)? {
            if has_live {
                return Err(format!("a `{name}` can have no formulas"));
            }
            v.add(&mut self.scene, visible)
        } else if has_live && link.is_some() {
            return Err("with formulas it can follow no axes".into());
        } else if let Some(add) = needs_scene {
            read_in(&mut self.scene, params, |v| add(v))?(&mut self.scene, &o.is.live, visible)?
        } else {
            let is_missing = !self.registry.has(name);
            let mut pieces = Vec::new();
            if is_missing {
                for step in &self.file.steps {
                    let step = serde_json::to_value(step).map_err(|e| e.to_string())?;
                    find_pieces(&step, id, &mut pieces);
                }
            }
            items(|items| items.pieces = pieces.len());
            let held = self.registry.held(&o.is);
            items(|items| items.pieces = 0);
            let held = held?;
            // the box is where the object was, so it follows nothing
            if is_missing {
                let h = held.vitem().clone().add_to(&mut self.scene, visible);
                Arc::new(Stand(Drawn(h), pieces))
            } else {
                held.put(&mut self.scene, link, &o.is.live, visible)?
            }
        };
        actor.name(&mut self.scene, id);
        items(|items| items.all.insert(id.to_owned(), actor));
        self.at.set(step);
        Ok(())
    }

    fn actor(&mut self, v: &Value) -> Result<Arc<dyn Actor>, String> {
        read_in(&mut self.scene, v, subject)
    }

    fn step(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::NextSlide(mark) => self.scene.put_slide(mark.clone()),
            Step::On(ids) => ids.iter().try_for_each(|id| self.add(id, false))?,
            Step::Add(ids) => ids.iter().try_for_each(|id| self.add(id, true))?,
            Step::Show(v) => self.actor(v)?.show(&mut self.scene),
            Step::Remove(v) => self.actor(v)?.remove(&mut self.scene),
            Step::Play(v) => {
                let anim = read_in(&mut self.scene, v, animation)?;
                self.scene.play(anim);
            }
            Step::Wait(d) => self.scene.wait(*d),
            Step::Sound(v) => {
                if let Some(sound) = self.registry.sound_of(v)? {
                    self.scene.add_audible(sound);
                }
            }
            Step::Spoken(lines) => self.scene.add_spoken(lines.iter().cloned()),
            Step::Set { item, to } => {
                let item = self.actor(item)?;
                let (name, params) = to.made_with().ok_or(super::registry::NOT_ONE)?;
                if let Some(v) = bare(name, params)? {
                    item.set(&mut self.scene, v.as_any(), None)?;
                } else {
                    let to = self.registry.held(to)?;
                    item.set(&mut self.scene, to.as_any(), Some(to.vitem()))?;
                }
            }
            Step::Attach { item, to } => {
                let system = system(to)?;
                self.actor(item)?.link(&mut self.scene, system, None)?;
            }
            Step::Pin { item, to } => {
                let (system, at) = (system(&to.on)?, to.at.map(|p| p.0));
                self.actor(item)?.link(&mut self.scene, system, Some(at))?;
            }
            Step::Detach(v) => self.actor(v)?.detach(&mut self.scene)?,
            Step::Save(v) => self.actor(v)?.save(&mut self.scene),
            Step::Live { item, steps } => {
                let item = self.actor(item)?;
                for (what, formula) in steps {
                    item.live(&mut self.scene, what, formula)?;
                }
            }
            Step::ClearUpdaters(v) => self.actor(v)?.clear_updaters(&mut self.scene),
            Step::Code(_) => {}
        }
        Ok(())
    }

    /// Records it, and leaves in `at` where it is.
    fn run(&mut self) -> Result<(), String> {
        let at = self.at;
        let camera = Arc::new(Plain(self.scene.camera()));
        items(|items| items.all.insert(CAMERA.to_owned(), camera));
        let mut later = HashSet::new();
        for step in &self.file.steps {
            if let Step::On(ids) | Step::Add(ids) = step {
                later.extend(ids.iter().map(String::as_str));
            }
        }
        for (i, o) in self.file.objects.iter().enumerate() {
            at.set(Where::Object(i));
            if o.id == CAMERA {
                return Err("only the camera of the scene has this name".into());
            }
            if self.places.insert(&o.id, (i, o)).is_some() {
                return Err(super::registry::TWICE.into());
            }
        }
        for (i, o) in self.file.objects.iter().enumerate() {
            at.set(Where::Object(i));
            if !later.contains(o.id.as_str()) {
                self.add(&o.id, false)?;
            }
        }
        for (i, step) in self.file.steps.iter().enumerate() {
            at.set(Where::Step(i));
            self.step(step)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Where {
    Start,
    Object(usize),
    Step(usize),
}

fn no_object(id: &str) -> String {
    format!("the file has no object `{id}`")
}

impl SceneFile {
    /// Records the scene of the file: its objects and its steps, with what `registry` knows.
    ///
    /// ```
    /// use fernim_core::file::{Registry, SceneFile};
    /// use fernim_core::prelude::*;
    ///
    /// let text = r#"{
    ///   "fernim": 5,
    ///   "objects": [
    ///     {"id": "ball", "make": {"Circle": {"radius": 0.5,
    ///         "stroke": {"paint": "WHITE", "width": 4}, "fill": {"paint": "BLUE", "opacity": 1}}}}
    ///   ],
    ///   "steps": [
    ///     {"play": {"FadeIn": {"item": "ball"}}},
    ///     {"play": {"anim": {"item": "ball", "do": [{"shift": [2, 0]}], "duration": 3}}}
    ///   ]
    /// }"#;
    /// let opened = SceneFile::parse(text)?.record(&Registry::new())?;
    /// let ball: Handle<VItem> = opened.get("ball").unwrap();
    /// assert_eq!(opened.scene.time(), 4.0);
    /// assert_eq!(opened.scene.get(ball).center(), RIGHT * 2.0);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// Returns a [`FileError`] with the first object or step that is wrong. That includes what the
    /// library refuses with a panic, whose message is printed too.
    pub fn record(&self, registry: &Registry) -> Result<OpenedScene, FileError> {
        let config = self.settings.map(Into::into).unwrap_or_default();
        let at = Cell::new(Where::Start);
        let run = || {
            let mut recording = Recording {
                file: self,
                registry,
                places: HashMap::new(),
                at: &at,
                scene: Scene::new(config),
            };
            recording.run()?;
            Ok(recording.scene)
        };
        // the scene is not used again after a panic
        let run = || catch_unwind(AssertUnwindSafe(run));
        let (out, missing, items) = within::opening(registry, run);
        let out = out.unwrap_or_else(|panic| Err(message_of(&*panic)));
        let scene = out.map_err(|message| {
            let e = FileError::new(message);
            match at.get() {
                Where::Start => e,
                Where::Object(i) => e.in_object(&self.objects[i].id),
                Where::Step(i) => e.in_step(i),
            }
        })?;
        Ok(OpenedScene {
            scene,
            items,
            missing,
        })
    }
}
