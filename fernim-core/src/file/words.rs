//! How animations are written: their name, and their fields.

use super::made::to_value;
use super::record::Items;
use super::{LeftOut, NotSaved, within};
use crate::anim::{Animation, Trace};
use crate::coords::{CoordPoint, Place, PlaceKind, SystemRef};
use crate::item::{Item, Point, VItem};
use crate::math::rate::Rate;
use crate::scene::follow::{Follow, Source};
use crate::scene::{AnyItem, Target};
use crate::timeline::{Handle, ItemId};
use glam::Vec3;
use serde::de::{DeserializeOwned, Error as _};
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::any::Any;

/// How an animation is written in a file, or why it cannot be: what
/// [`Animation::written`] returns.
pub type Written = Result<Value, NotSaved>;

/// An animation of your own that a file can have, with its fields as its parameters.
///
/// It is saved under its name. For that its [`Animation::written`] returns
/// [`written(self)`](written()), and [`Registry::animation`](super::Registry::animation) lets a
/// file have it:
///
/// ```
/// use fernim_core::file::{Registry, SavedAnimation, SceneFile, Written, written};
/// use fernim_core::prelude::*;
/// use fernim_core::scene::Recorder;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct Hop {
///     item: Handle<VItem>,
///     height: f32,
/// }
///
/// impl Animation for Hop {
///     fn duration(&self) -> f32 {
///         1.0
///     }
///     fn record(self: Box<Self>, rec: &mut Recorder) {
///         let (from, height) = (rec.state(self.item).clone(), self.height);
///         rec.animate(self.item, 0.0, 1.0, Rate::new(there_and_back), move |a: f32| {
///             from.clone().shift(UP * height * a)
///         });
///     }
///     fn written(&self) -> Written {
///         written(self)
///     }
/// }
///
/// impl SavedAnimation for Hop {
///     const NAME: &'static str = "docs/hop";
/// }
///
/// let saved = SceneFile::of(SceneConfig::default(), |sc| {
///     let ball = sc.add(Circle(0.5));
///     sc.play(Hop { item: ball, height: 2.0 });
/// });
/// let mut registry = Registry::new();
/// registry.animation::<Hop>();
/// let again = saved.file.record(&registry)?;
/// assert_eq!(again.scene.time(), 1.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Its fields can be all that a parameter of an [`Object`](super::Object) can be, and also a
/// `Handle` or a [`Target`], a [`Place`], a [`Rate`] with a name, and seconds. If one of them is a
/// `Target`, it is resolved in [`Animation::prepare`].
pub trait SavedAnimation: Animation + Serialize + DeserializeOwned + 'static {
    /// Its name in the files. It has a prefix of yours and a `/`, as in `"mine/hop"`: those
    /// without it are of the library.
    const NAME: &'static str;
}

/// How an animation of your own is written: see [`SavedAnimation`].
pub fn written<A: SavedAnimation>(animation: &A) -> Written {
    let fields = to_value(animation)?;
    Ok(json!({ A::NAME: fields, "lasts": animation.duration() }))
}

/// How `anim` is written, or that it is code that lasts as long, which is noted.
pub(crate) fn written_or_code(anim: &dyn Animation) -> Value {
    anim.written().unwrap_or_else(|why| {
        within::leave_out(LeftOut::new("an animation", why.to_string()));
        json!({ "code": why.to_string(), "lasts": anim.duration() })
    })
}

/// An animation of the library, which is written with its name and its fields.
pub(crate) trait Fielded: Sized {
    const NAME: &'static str;
    fn write(&self, to: &mut Fields) -> Result<(), NotSaved>;
    fn read(from: &mut Fields) -> Result<Self, String>;
}

pub(crate) fn write<A: Fielded>(animation: &A) -> Written {
    let mut fields = Fields::default();
    animation.write(&mut fields)?;
    Ok(fields.named(A::NAME))
}

/// The fields of an animation.
#[derive(Default)]
#[doc(hidden)]
pub struct Fields(pub(crate) Map<String, Value>);

impl Fields {
    pub(crate) fn of(v: &Value) -> Result<Self, String> {
        match v {
            Value::Object(fields) => Ok(Self(fields.clone())),
            _ => Err(format!("its fields are not {v}")),
        }
    }

    /// The animation `name` with these fields.
    pub fn named(self, name: &str) -> Value {
        json!({ name: self.0 })
    }

    pub fn put(&mut self, name: &str, v: &impl Serialize) -> Result<(), NotSaved> {
        self.0.insert(name.to_owned(), to_value(v)?);
        Ok(())
    }

    /// Puts it only if it is not what it is by default.
    pub fn put_unless<T: Serialize>(
        &mut self,
        name: &str,
        v: &T,
        default: &T,
    ) -> Result<(), NotSaved> {
        let v = to_value(v)?;
        if v != to_value(default)? {
            self.0.insert(name.to_owned(), v);
        }
        Ok(())
    }

    /// Notes that `name` was read by other means.
    pub fn done_with(&mut self, name: &str) {
        self.0.shift_remove(name);
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn get<T: DeserializeOwned>(&mut self, name: &str) -> Result<Option<T>, String> {
        let read = |v: Value| T::deserialize(&v).map_err(|e| format!("`{name}`: {e}"));
        self.0.shift_remove(name).map(read).transpose()
    }

    pub fn take<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, String> {
        self.get(name)?.ok_or_else(|| format!("it has no `{name}`"))
    }

    pub fn or<T: DeserializeOwned>(&mut self, name: &str, or: T) -> Result<T, String> {
        Ok(self.get(name)?.unwrap_or(or))
    }

    /// Everything has been read, so what is left is wrong.
    pub(crate) fn end(self) -> Result<(), String> {
        match self.0.keys().next() {
            Some(name) => Err(format!("it has no field `{name}`")),
            None => Ok(()),
        }
    }
}

/// A [`Vec3`] that is a direction, which is written by its name.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Direction(#[serde(with = "super::direction")] pub(crate) Vec3);

/// The step `name` of an [`AnimBuilder`](crate::anim::AnimBuilder) with its arguments, if it has
/// to be written: `{"shift": [1, 0]}`, `{"to_edge": ["UR", 0.8]}` or `"reset"`.
pub(crate) fn step(name: &str, args: &[&dyn Fn() -> Written]) -> Option<Written> {
    within::is_saving().then(|| {
        Ok(match args {
            [] => json!(name),
            [one] => json!({ name: one()? }),
            _ => json!({ name: args.iter().map(|arg| arg()).collect::<Result<Vec<_>, _>>()? }),
        })
    })
}

/// The name of a step and its arguments: the other way of [`step`].
pub(super) fn read_step(v: &Value) -> Result<(&str, &Value), String> {
    let of = |fields: &'_ Map<String, Value>| fields.len() == 1;
    match v {
        Value::String(name) => Ok((name, &Value::Null)),
        Value::Object(fields) if of(fields) => {
            let (name, args) = fields.iter().next().ok_or("it is empty")?;
            Ok((name, args))
        }
        _ => Err(format!("{v} is nothing to do to an item")),
    }
}

/// The arguments of the step `name`.
#[doc(hidden)]
pub fn args<T: DeserializeOwned>(name: &str, args: &Value) -> Result<T, String> {
    T::deserialize(args).map_err(|e| format!("`{name}`: {e}"))
}

/// The error of a step that an item does not have.
#[doc(hidden)]
pub fn no_step(name: &str) -> String {
    format!("it has no step `{name}`")
}

/// The value as a file has it.
#[doc(hidden)]
pub fn value(x: &impl Serialize) -> Written {
    to_value(x)
}

// ---- what refers to the scene ----

/// Starts the id of an item until the file is ready: an item can still be given a name, and the
/// name of a part is where it is.
pub(super) const MARK: char = '\u{1}';

pub(crate) fn mark(id: ItemId) -> String {
    format!("{MARK}{}", id.0)
}

/// The item of a [`mark`].
pub(crate) fn marked(text: &str) -> Option<ItemId> {
    text.strip_prefix(MARK)?.parse().ok().map(ItemId)
}

fn write_id<S: Serializer>(id: ItemId, s: S) -> Result<S::Ok, S::Error> {
    if !within::is_saving() {
        return Err(S::Error::custom("an item is only written with its scene"));
    }
    mark(id).serialize(s)
}

impl<T> Serialize for Handle<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        write_id(self.id, s)
    }
}

/// The item that `v` refers to, which has to be of this type.
fn find<T: Item>(v: &Value) -> Result<Handle<T>, String> {
    let found = within::with_items(|items| items.find::<T>(v));
    found.unwrap_or_else(|| Err("an item is only read with its scene".into()))
}

impl<'de, T: Item> Deserialize<'de> for Handle<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        find(&Value::deserialize(d)?).map_err(D::Error::custom)
    }
}

impl Serialize for AnyItem {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        write_id(self.0, s)
    }
}

impl<'de> Deserialize<'de> for AnyItem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        let found = within::with_items(|items| items.id(&name));
        let found = found.unwrap_or_else(|| Err("an item is only read with its scene".into()));
        found.map(AnyItem).map_err(D::Error::custom)
    }
}

impl<T: Item> Serialize for Target<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let known = self.known();
        known
            .ok_or_else(|| S::Error::custom("its item is not resolved in `prepare`"))?
            .serialize(s)
    }
}

impl<'de, T: Item> Deserialize<'de> for Target<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use crate::scene::IntoTarget;
        Ok(Handle::deserialize(d)?.into_target())
    }
}

/// A [`CoordPoint`] in a file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedPoint {
    on: String,
    at: Point,
}

impl Serialize for CoordPoint {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !within::is_saving() {
            return Err(S::Error::custom(
                "coordinates are only written with their scene",
            ));
        }
        let (on, at) = (mark(self.system.id), Point(self.coords));
        SavedPoint { on, at }.serialize(s)
    }
}

pub(super) fn system(name: &str) -> Result<SystemRef, String> {
    let found = within::with_items(|items| items.system(name));
    found.unwrap_or_else(|| Err("coordinates are only read with their scene".into()))
}

impl<'de> Deserialize<'de> for CoordPoint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let SavedPoint { on, at } = SavedPoint::deserialize(d)?;
        let system = system(&on).map_err(D::Error::custom)?;
        Ok(Self {
            system,
            coords: at.0,
        })
    }
}

/// Coordinates, an item for its center, another point of one as [`struct@Follow`] writes it or, if it cannot
/// be written, the point where it was.
impl Serialize for Place {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            PlaceKind::Point(p) => Point(*p).serialize(s),
            PlaceKind::Coords(p) => p.serialize(s),
            PlaceKind::Found(near, at) => match (near.written(), at) {
                (Some(Ok(near)), _) => near.serialize(s),
                (_, Some(at)) => Point(*at).serialize(s),
                (_, None) => Err(S::Error::custom("it is not known where it is")),
            },
        }
    }
}

impl<'de> Deserialize<'de> for Place {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let place = if is_item(&v) {
            Target::<VItem>::deserialize(v).map(Self::from)
        } else if is_of_item(&v) {
            Follow::deserialize(v).map(Self::from)
        } else if v.is_object() {
            CoordPoint::deserialize(v).map(Self::from)
        } else {
            Point::deserialize(v).map(Self::from)
        };
        place.map_err(D::Error::custom)
    }
}

/// Whether `v` is the name of an item, or a part of one.
pub(super) fn is_item(v: &Value) -> bool {
    v.is_string() || v.get("of").is_some()
}

/// Whether `v` is a point that goes with an item: its tip or an edge.
pub(super) fn is_of_item(v: &Value) -> bool {
    v.get("tip").is_some() || v.get("edge").is_some()
}

/// A point that may move: one that is still, coordinates, an item for its center, or
/// `{"tip": "arms"}` and `{"tip": ["arms", 50]}` for that of all its vectors or of the first ones, or
/// `{"edge": ["box", "UR"]}`.
impl Serialize for Follow {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Tip<T> {
            tip: T,
        }
        match self.source() {
            Source::Place(place) => place.serialize(s),
            Source::Center(id, _) => write_id(*id, s),
            Source::Tip(..) if !within::is_saving() => {
                Err(S::Error::custom("an item is only written with its scene"))
            }
            Source::Tip(id, None, _) => Tip { tip: mark(*id) }.serialize(s),
            Source::Tip(id, Some(n), _) => {
                let tip = (mark(*id), n);
                Tip { tip }.serialize(s)
            }
            Source::Edge(..) if !within::is_saving() => {
                Err(S::Error::custom("an item is only written with its scene"))
            }
            Source::Edge(id, direction, _) => {
                json!({ "edge": (mark(*id), Direction(*direction)) }).serialize(s)
            }
            Source::Function(_) => Err(S::Error::custom("what it follows is a closure")),
        }
    }
}

impl<'de> Deserialize<'de> for Follow {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let of = |f: &dyn Fn(&Items) -> Result<Self, String>| {
            let found = within::with_items(|items| f(items));
            found.unwrap_or_else(|| Err("an item is only read with its scene".into()))
        };
        let found = if let Value::String(name) = &v {
            of(&|items| items.center(name))
        } else if v.get("of").is_some() {
            find::<VItem>(&v).map(Self::from)
        } else if let Some(tip) = v.get("tip") {
            match tip {
                Value::String(name) => of(&|items| items.tip(name, None)),
                _ => args::<(String, usize)>("tip", tip)
                    .and_then(|(name, n)| of(&|items| items.tip(&name, Some(n)))),
            }
        } else if let Some(edge) = v.get("edge") {
            args::<(String, Direction)>("edge", edge)
                .and_then(|(name, direction)| of(&|items| items.edge(&name, direction.0)))
        } else if v.is_object() {
            CoordPoint::deserialize(v)
                .map(Self::from)
                .map_err(|e| e.to_string())
        } else {
            Point::deserialize(v)
                .map(Self::from)
                .map_err(|e| e.to_string())
        };
        found.map_err(D::Error::custom)
    }
}

/// The item of a [`Trace`].
pub(crate) struct Traced {
    id: ItemId,
    /// Its trace, if it comes from a file.
    trace: Option<Trace>,
}

impl Traced {
    pub(crate) fn new(id: ItemId) -> Self {
        Self { id, trace: None }
    }

    pub(crate) fn trace(self) -> Trace {
        self.trace.expect("fernim: only a file gives the trace")
    }
}

impl Serialize for Traced {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        write_id(self.id, s)
    }
}

impl<'de> Deserialize<'de> for Traced {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let found = within::with_items(|items| items.traced(&v));
        let found = found.unwrap_or_else(|| Err("an item is only read with its scene".into()));
        let (id, trace) = found.map_err(D::Error::custom)?;
        let trace = Some(trace);
        Ok(Self { id, trace })
    }
}

impl Serialize for Rate {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let name = self.name();
        name.ok_or_else(|| {
            S::Error::custom("its rate is a closure; `Rate::with_name` gives it a name")
        })?
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Rate {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        let own = |name: &str| within::registry().and_then(|r| r.rate_named(name));
        crate::math::rate::named(&name, &own).map_err(D::Error::custom)
    }
}

/// `h` as another type, if it is of that one.
pub(super) fn as_type<T: Item>(h: &dyn Any) -> Option<Handle<T>> {
    h.downcast_ref::<Handle<T>>().copied()
}

/// What picks some pieces of an item, such as `{"select": "x^2"}`.
pub(super) fn how(v: &Map<String, Value>) -> Option<(&String, &Value)> {
    let mut others = v.iter().filter(|(k, _)| *k != "of");
    others.next().filter(|_| others.next().is_none())
}

pub(super) type Whole = Handle<VItem>;
