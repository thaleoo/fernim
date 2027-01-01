//! [`ItemExt::live`](crate::item::ItemExt::live) and [`Scene::live`]: what changes by itself,
//! with a formula that is text.

use super::{Addable, Redraw, Scene, UpdateCx};
use crate::anim::AnimBuilder;
use crate::coords::on_axes::Saved;
use crate::coords::{CoordMap, CoordSystem, Graph, SystemRef};
use crate::file::{
    Description, Maker, NotSaved, describe_bare, is_opening, mark, no_step, visual_step,
};
use crate::item::{ComplexTracker, Item, VItem, ValueTracker, Visual};
use crate::math::expr::formula::{Ask, Formula, Val};
use crate::scene::{Camera, IntoTarget};
use crate::timeline::{Handle, ItemId};
use glam::Vec3;
use serde_json::{Map, Value, json};
use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// An item of which something follows a formula: what
/// [`ItemExt::live`](crate::item::ItemExt::live) gives.
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Live<T: Visual> {
    from: Origin<T>,
    formulas: Vec<(String, Formula)>,
}

/// What an item is before any formula.
#[derive(Clone)]
enum Origin<T: Visual> {
    Item(T),
    Axes(OnAxes<T>),
}

/// What is drawn again on some axes, as they are then.
#[derive(Clone)]
struct OnAxes<T> {
    axes: SystemRef,
    saved: Saved,
    /// `T` is always a [`Graph`].
    item: fn(Graph) -> T,
}

impl<T> OnAxes<T> {
    fn draw(&self, params: &Value, cx: &mut UpdateCx) -> Result<T, String> {
        let (drawing, _) = (self.saved.read)(params)?;
        let axes = cx.any(self.axes.id, true);
        let axes = axes.ok_or("its axes are not there")?;
        let (map, placed) = ((self.axes.map)(axes), (self.axes.placed)(axes));
        let graph = Graph::placed(drawing, &map, placed);
        Ok((self.item)(graph))
    }
}

impl Live<Graph> {
    /// What `saved` tells, drawn on `axes` at every instant.
    pub(crate) fn on_axes<S: CoordSystem>(axes: Handle<S>, saved: Saved) -> Self {
        let item = |graph| graph;
        let axes = SystemRef::new(axes);
        Self {
            from: Origin::Axes(OnAxes { axes, saved, item }),
            formulas: Vec::new(),
        }
    }
}

impl<T: Visual> Live<T> {
    /// `item`, with no formulas yet.
    pub(crate) fn of(item: T) -> Self {
        Self {
            from: Origin::Item(item),
            formulas: Vec::new(),
        }
    }

    /// Makes something else follow a formula too: see
    /// [`ItemExt::live`](crate::item::ItemExt::live).
    ///
    /// # Panics
    ///
    /// The same.
    #[track_caller]
    pub fn live(mut self, what: &str, formula: &str) -> Self {
        assert!(
            self.formulas.iter().all(|(other, _)| other != what),
            "fernim: there are two formulas for `{what}`"
        );
        let formula = Formula::parse(formula).unwrap_or_else(|e| panic!("fernim: {e}"));
        self.formulas.push((what.to_owned(), formula));
        self
    }

    /// The same with the formulas that a file has.
    pub(crate) fn with(self, live: &Map<String, Value>) -> Result<Self, String> {
        let formulas = live.iter().map(|(what, formula)| {
            let read = text(formula).and_then(read);
            Ok((what.clone(), read.map_err(|e| format!("`{what}`: {e}"))?))
        });
        Ok(Self {
            from: self.from,
            formulas: formulas.collect::<Result<_, String>>()?,
        })
    }

    /// Adds it to the scene, or tells why it cannot be.
    pub(crate) fn try_add_to(self, sc: &mut Scene, visible: bool) -> Result<Handle<T>, String> {
        let (is, drawing) = Drawing::new(sc, self)?;
        let draw = Arc::new(move |cx: &mut UpdateCx| {
            let drawn = drawing.draw(cx);
            drawn.unwrap_or_else(|e| panic!("fernim: {e}, at {}s", cx.t()))
        });
        let h = sc.quietly(|sc| Redraw { draw }.add_to(sc, visible));
        sc.said_formulas(h, visible, is);
        Ok(h)
    }
}

impl<T: Visual> fmt::Debug for Live<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let formulas = self.formulas.iter();
        f.debug_map()
            .entries(formulas.map(|(what, formula)| (what, formula.as_str())))
            .finish()
    }
}

impl<T: Visual> Addable for Live<T> {
    type Item = T;
    #[track_caller]
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<T> {
        let added = self.try_add_to(scene, visible);
        added.unwrap_or_else(|e| panic!("fernim: {e}"))
    }
}

fn text(formula: &Value) -> Result<&str, String> {
    let text = formula.as_str();
    text.ok_or_else(|| format!("{formula} is not the text of a formula"))
}

fn read(formula: &str) -> Result<Formula, String> {
    Formula::parse(formula).map_err(|e| e.to_string())
}

// ---- The steps ----

/// An item whose steps can follow a formula in [`Scene::live`]: any that is drawn, the camera and
/// the trackers.
pub trait Stepped: Item {
    /// Does the step `name` with `args`.
    #[doc(hidden)]
    fn do_step(b: AnimBuilder<Self>, name: &str, args: &Value)
    -> Result<AnimBuilder<Self>, String>;
}

impl<T: Visual> Stepped for T {
    fn do_step(b: AnimBuilder<T>, name: &str, args: &Value) -> Result<AnimBuilder<T>, String> {
        visual_step(b, name, args)
    }
}

macro_rules! stepped {
    ($($t:ty),+) => {$(
        impl Stepped for $t {
            fn do_step(
                b: AnimBuilder<Self>,
                name: &str,
                args: &Value,
            ) -> Result<AnimBuilder<Self>, String> {
                Self::step(b, name, args)
            }
        }
    )+};
}
stepped!(Camera, ValueTracker, ComplexTracker);

/// `item` after the step `name`. The step is that of an animation of `h`, which is not played.
fn stepped<T: Stepped>(item: &T, h: Handle<T>, name: &str, args: &Value) -> Result<T, String> {
    T::do_step(h.anim(), name, args)?.at_once(item)
}

// ---- The items that a formula reads ----

/// Reads the state of an item without knowing its type.
#[derive(Clone, Copy)]
pub(super) struct Reads {
    number: fn(&dyn Any, &str) -> Option<f64>,
    drawn: fn(&dyn Any) -> Option<&VItem>,
    coords: fn(&dyn Any) -> Option<CoordMap>,
}

impl Reads {
    pub(super) fn of<T: Item>() -> Self {
        fn state<T: Item>(state: &dyn Any) -> Option<&T> {
            state.downcast_ref()
        }
        Self {
            number: |s, field| state::<T>(s)?.number(field),
            drawn: |s| state::<T>(s)?.drawn(),
            coords: |s| state::<T>(s)?.coords(),
        }
    }
}

/// An item in a formula, with what is asked of it: nothing, or `x` in `dot.x`.
struct Read {
    id: ItemId,
    reads: Reads,
    field: String,
}

impl Read {
    fn value(&self, cx: &mut UpdateCx, ask: Ask) -> Result<Val, String> {
        let gone = "it is not there";
        if let Ask::At(at) = ask {
            let state = cx.any(self.id, true).ok_or(gone)?;
            if let Some(map) = (self.reads.coords)(state).filter(|_| self.field.is_empty()) {
                let mut c = [0.0; 3];
                for (to, v) in c.iter_mut().zip(at) {
                    *to = v.number()? as f32;
                }
                return Ok(map.c2p(Vec3::from(c)).into());
            }
            // the product of a number and what is in the parentheses
            let [by] = at else {
                return Err("it has no coordinates: it is not axes or a number line".into());
            };
            return self.value(cx, Ask::Is)?.times(*by);
        }
        let state = cx.any(self.id, false).ok_or(gone)?;
        if let Some(number) = (self.reads.number)(state, &self.field) {
            return Ok(Val::Number(number));
        }
        let Some(v) = (self.reads.drawn)(state) else {
            return Err(match &*self.field {
                "" => "it is no number and it is not drawn".into(),
                field => format!("it has no `{field}`"),
            });
        };
        Ok(match &*self.field {
            "" | "center" => v.center().into(),
            "x" => Val::Number(v.center().x.into()),
            "y" => Val::Number(v.center().y.into()),
            "z" => Val::Number(v.center().z.into()),
            "width" => Val::Number(v.width().into()),
            "height" => Val::Number(v.height().into()),
            "top" => v.top().into(),
            "bottom" => v.bottom().into(),
            "left" => v.left().into(),
            "right" => v.right().into(),
            "start" => (*v.curves().first().ok_or("it has no points")?).into(),
            "end" => (*v.curves().last().ok_or("it has no points")?).into(),
            field => {
                return Err(format!(
                    "it has no `{field}`; it has `x`, `y`, `z`, `width`, `height`, `center`, \
                     `top`, `bottom`, `left`, `right`, `start` and `end`"
                ));
            }
        })
    }
}

/// A formula with the items that its names are.
struct Bound {
    formula: Formula,
    items: Vec<Read>,
}

impl Bound {
    /// Finds the names of `formula` in the scene.
    fn new(sc: &Scene, formula: Formula) -> Result<Self, String> {
        check_names(sc, &formula)?;
        let mut items = Vec::new();
        for (i, name) in formula.names().enumerate() {
            let (name, field) = name.split_once('.').unwrap_or((name, ""));
            let Some(id) = sc.named(name) else {
                let known = sc.timeline.names().map(|(_, name)| name);
                return Err(formula.not_there(i, known).to_string());
            };
            items.push(Read {
                id,
                reads: sc.reads(id),
                field: field.to_owned(),
            });
        }
        Ok(Self { formula, items })
    }

    /// Its value as a parameter: a number, a point as a list, or a list of them.
    fn value(&self, cx: &mut UpdateCx) -> Result<Value, String> {
        let t = cx.t_local();
        let mut at = None;
        let read = |i: usize, ask: Ask| {
            let value = self.items[i].value(cx, ask);
            if value.is_err() {
                at = Some(i);
            }
            value
        };
        let values = self.formula.eval(t, read);
        let values = values.and_then(|all| all.into_iter().map(json).collect::<Result<_, _>>());
        let mut values: Vec<Value> = values.map_err(|e| match at {
            Some(i) => self.formula.wrong(i, e).to_string(),
            None => format!("`{}`: {e}", self.formula.as_str()),
        })?;
        Ok(match values.len() {
            1 => values.remove(0),
            _ => Value::Array(values),
        })
    }

    /// The text, with the mark of each item in the place of its name.
    fn marked(&self) -> Value {
        json!(self.formula.renamed(|i| mark(self.items[i].id)))
    }
}

/// A number without decimals is written without them, so that it can be how many there are of
/// something.
fn json(v: Val) -> Result<Value, String> {
    let number = |n: f64| {
        if !n.is_finite() {
            return Err(format!("it gives {n}, which is not a number"));
        }
        Ok(if n.fract() == 0.0 && n.abs() < 1e15 {
            json!(n as i64)
        } else {
            json!(n)
        })
    };
    let list = |all: &[f64]| {
        let all: Result<Vec<_>, _> = all.iter().map(|n| number(*n)).collect();
        all.map(Value::Array)
    };
    match v {
        Val::Number(n) => number(n),
        Val::Two(p) => list(&p),
        Val::Three(p) => list(&p),
    }
}

// ---- The item ----

/// Draws an item from what its formulas give.
struct Drawing<T: Visual> {
    /// How it is without formulas.
    item: T,
    /// What draws it again, with its parameters. `None` if none of them has a formula.
    again: Option<(Again<T>, Value)>,
    /// Where each of those that have one is.
    params: Vec<(Vec<String>, Bound)>,
    /// The steps that are done to it then.
    steps: Vec<(String, Bound)>,
    /// Stands for the item in the steps.
    h: Handle<T>,
}

/// Draws an item from other parameters.
enum Again<T> {
    Maker(Maker),
    Axes(OnAxes<T>),
}

impl<T: Visual> Again<T> {
    /// The parameters that it knows of these, as it writes them.
    fn known(&self, params: &Value) -> Result<Value, String> {
        match self {
            Self::Maker(maker) => maker.known(params),
            Self::Axes(on) => Ok((on.saved.read)(params)?.1),
        }
    }

    fn draw(&self, params: &Value, cx: &mut UpdateCx) -> Result<T, String> {
        match self {
            Self::Maker(maker) => maker.draw(params),
            Self::Axes(on) => on.draw(params, cx),
        }
    }
}

type Described = Result<Description, NotSaved>;

/// How the item of `from` is in a file and now, and what draws it again.
type Start<T> = (Described, T, Option<(Again<T>, Value)>);

fn start<T: Visual>(sc: &Scene, from: Origin<T>) -> Result<Start<T>, String> {
    let on = match from {
        Origin::Axes(on) => on,
        Origin::Item(item) => {
            let (is, maker) = Maker::of(&item);
            let made = is.as_ref().ok().and_then(Description::made_with);
            let params = made.map(|(_, params)| params.clone()).unwrap_or_default();
            let again = maker.map(|maker| (Again::Maker(maker), params));
            return Ok((is, item, again));
        }
    };
    sc.map_at(on.axes, sc.time()); // of this scene
    let params = on.saved.params.clone();
    let item = sc.look_now(|cx| on.draw(&params, cx))?;
    let is = describe_bare(on.saved.name, &on.saved.on(on.axes.id));
    Ok((is, item, Some((Again::Axes(on), params))))
}

impl<T: Visual> Drawing<T> {
    fn new(sc: &Scene, live: Live<T>) -> Result<(Described, Self), String> {
        let (mut is, item, again) = start(sc, live.from)?;
        let mut out = Self {
            item,
            again: None,
            params: Vec::new(),
            steps: Vec::new(),
            h: Handle::new(ItemId(u32::MAX), sc.timeline.scene_id()),
        };
        for (what, formula) in live.formulas {
            let wrong = |e: String| format!("`{what}`: {e}");
            let bound = Bound::new(sc, formula).map_err(wrong)?;
            let value = sc.look_now(|cx| bound.value(cx)).map_err(wrong)?;
            let is_param = out.is_param(again.as_ref(), &what, &value).map_err(wrong)?;
            if let Ok(is) = &mut is {
                is.live.insert(what.clone(), bound.marked());
            }
            if is_param {
                let path = what.split('.').map(str::to_owned).collect();
                out.params.push((path, bound));
            } else {
                out.steps.push((what, bound));
            }
        }
        // the axes may change too
        let has_axes = matches!(again, Some((Again::Axes(_), _)));
        out.again = again.filter(|_| has_axes || !out.params.is_empty());
        // what they give together may be of no use
        sc.look_now(|cx| out.draw(cx))?;
        Ok((is, out))
    }

    /// Whether `what` is a parameter, and not a step. It is an error if it is none of them.
    fn is_param(
        &self,
        again: Option<&(Again<T>, Value)>,
        what: &str,
        value: &Value,
    ) -> Result<bool, String> {
        let path: Vec<String> = what.split('.').map(str::to_owned).collect();
        let is_there = |params: &Value| {
            let mut at = Some(params);
            for key in &path {
                at = at.and_then(|v| v.get(key));
            }
            at.is_some()
        };
        if again.is_some_and(|(_, params)| is_there(params)) {
            return Ok(true);
        }
        let step = stepped(&self.item, self.h, what, value);
        let Err(why) = step else { return Ok(false) };
        if why != no_step(what) {
            return Err(why);
        }
        let Some((again, base)) = again else {
            return Err("it is not one of its steps, and nothing says its parameters".into());
        };
        // one that is as it is by default is not written, and one that it does not have may be read
        // as nothing
        let known = |value: &Value| {
            let mut params = base.clone();
            put(&mut params, &path, value.clone());
            again.known(&params)
        };
        let other = value.as_f64().map(|n| json!(n + 1.0));
        let first = known(value);
        let is_known = first.as_ref().is_ok_and(is_there)
            || other.is_some_and(|other| known(&other).is_ok_and(|known| is_there(&known)));
        if is_known {
            return Ok(true);
        }
        let all: Vec<_> = base.as_object().into_iter().flat_map(Map::keys).collect();
        let all: Vec<_> = all.iter().map(|name| format!("`{name}`")).collect();
        Err(match first {
            Err(why) => why,
            Ok(_) => format!(
                "it is not one of its steps, nor of its parameters, which are {}",
                all.join(", ")
            ),
        })
    }

    fn draw(&self, cx: &mut UpdateCx) -> Result<T, String> {
        let mut item = match &self.again {
            None => self.item.clone(),
            Some((again, base)) => {
                let mut params = base.clone();
                for (path, bound) in &self.params {
                    put(&mut params, path, bound.value(cx)?);
                }
                again.draw(&params, cx)?
            }
        };
        for (name, bound) in &self.steps {
            item = stepped(&item, self.h, name, &bound.value(cx)?)?;
        }
        Ok(item)
    }
}

/// Puts `value` at `path` inside of `params`.
fn put(params: &mut Value, path: &[String], value: Value) {
    let mut at = params;
    for key in path {
        if !at.is_object() {
            *at = json!({});
        }
        at = &mut at[key.as_str()];
    }
    *at = value;
}

// ---- The scene ----

impl Scene {
    /// Does the step `what` to `h` at every instant from now on, with what `formula` gives. It is
    /// [`Scene::always`] with a formula, which can be in a [file](crate::file), in the place of a
    /// closure.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let x = sc.add(ValueTracker(0.0));
    /// sc.name(x, "x");
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.live(dot, "move_to", "(x, x^2)");
    /// sc.play(x.anim().value(2.0));
    /// assert!((sc.get(dot).center() - Vec3::new(2.0, 4.0, 0.0)).length() < 1e-4);
    /// sc.clear_updaters(dot); // it stays there
    /// ```
    ///
    /// The steps and the formulas are those of [`ItemExt::live`](crate::item::ItemExt::live). The
    /// parameters of what draws an item are only for that, before it is added. The camera and the
    /// trackers have their own steps: `sc.live(sc.camera(), "zoom", "1 + t")`.
    ///
    /// # Panics
    ///
    /// The same as [`ItemExt::live`](crate::item::ItemExt::live), and if `h` cannot be resolved
    /// (see [`Scene::resolve`]).
    #[track_caller]
    pub fn live<T: Stepped>(&mut self, h: impl IntoTarget<Item = T>, what: &str, formula: &str) {
        self.at_line();
        let h = self.resolve(h);
        let done = read(formula).and_then(|formula| self.try_live(h, what, formula));
        done.unwrap_or_else(|e| panic!("fernim: {e}"));
    }

    /// [`live`](Self::live) of what comes from a file.
    pub(crate) fn live_value<T: Stepped>(
        &mut self,
        h: Handle<T>,
        what: &str,
        formula: &Value,
    ) -> Result<(), String> {
        let formula = text(formula).and_then(read);
        self.try_live(h, what, formula.map_err(|e| format!("`{what}`: {e}"))?)
    }

    fn try_live<T: Stepped>(
        &mut self,
        h: Handle<T>,
        what: &str,
        formula: Formula,
    ) -> Result<(), String> {
        let wrong = |e: String| format!("`{what}`: {e}");
        let bound = Bound::new(self, formula).map_err(wrong)?;
        let (root, _) = self.timeline.resolve(h.id);
        if let Some(i) = bound.items.iter().position(|item| item.id == root) {
            let e = bound.formula.wrong(i, "it would follow itself");
            return Err(wrong(e.to_string()));
        }
        let value = self.look_now(|cx| bound.value(cx)).map_err(wrong)?;
        stepped(self.get(h), h, what, &value).map_err(wrong)?;
        let marked = bound.marked();
        let name = what.to_owned();
        self.quietly(|sc| {
            sc.always(h, move |item: &mut T, cx| {
                let value = bound.value(cx);
                match value.and_then(|value| stepped(item, h, &name, &value)) {
                    Ok(now) => *item = now,
                    Err(e) => panic!("fernim: `{name}`: {e}, at {}s", cx.t()),
                }
            });
        });
        self.said_live_step(h, what, marked);
        Ok(())
    }

    /// The item that `name` is in a formula: the last one that has it.
    fn named(&self, name: &str) -> Option<ItemId> {
        let mut names = self.timeline.names().rev();
        let found = names.find(|(_, other)| *other == name).map(|(id, _)| id);
        found.or_else(|| (name == "camera").then(|| self.camera().id))
    }
}

/// Refuses the names that are always something else in a formula, unless they come from a file,
/// where any item has a name.
#[track_caller]
fn check_names(sc: &Scene, formula: &Formula) -> Result<(), String> {
    if is_opening() {
        return Ok(());
    }
    let mut names = sc.timeline.names().map(|(_, name)| name);
    match names.find(|name| Formula::is_taken(name) && formula.has_word(name)) {
        Some(name) => Err(format!(
            "`{}`: `{name}` is always the same in a formula; give another name to the item",
            formula.as_str()
        )),
        None => Ok(()),
    }
}
