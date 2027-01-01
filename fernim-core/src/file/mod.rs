//! Scenes and objects in files. An object is saved as what draws it and with which parameters, and
//! not as its points.
//!
//! ```
//! use fernim_core::file::{Registry, SceneFile};
//! use fernim_core::prelude::*;
//!
//! let mut file = SceneFile::new();
//! file.add("sun", Circle(1.0).fill(YELLOW, 1.0).shift(LEFT * 3.0))?;
//! file.add("axes", Axes().x_range(0.0..=4.0, 1.0))?;
//! let text = file.to_string();
//! assert!(text.contains(r#"{"id": "sun", "make": {"Circle": {"radius": 1.0"#));
//!
//! let opened = SceneFile::parse(&text)?.open(&Registry::new())?;
//! let axes: Axes = opened.get("axes").unwrap();
//! assert_eq!(axes.coord_map().x_range(), (0.0, 4.0));
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! opened.add_to(&mut sc); // all of them, in order
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # What is saved
//!
//! An item remembers what drew it, and what [`ItemExt`](crate::item::ItemExt) did to it
//! then. When it is saved, it is drawn
//! again from what is written:
//!
//! - **If the result is the same**, that is what the file has: `{"Circle": {"radius": 1, ..}}`
//!   and `[{"shift": [-3, 0]}]`.
//! - **If it is not**, as after [`apply_fn`](crate::item::VItem::apply_fn) or a change by hand,
//!   the file has the points: `{"shape": ..}`. The same goes for what never had parameters: a
//!   closure, or a [`VItem`] of your own. It looks the same and moves the same, but is
//!   heavier and has no radius to edit. [`Description::kind`] tells which it was.
//! - **If that would lose something**, there is a [`NotSaved`] with the reason, as for axes
//!   that were changed by hand, which would no longer be axes.
//!
//! In a [`vgroup!`](crate::vgroup) each item is saved in its own way.
//!
//! What `.build()` returns does not remember anything. An animation gives its item as it is
//! left, so after `anim().shift(..)` it is not what was drawn, and its points are saved. One that
//! is moved more than 1000 times, as by a program that does it for each frame, forgets those
//! moves, instead of remembering more and more, and its points are saved too.
//!
//! # Objects of your own
//!
//! [`Object`] lets a file have them. If the program that opens it does not have one of them in
//! its [`Registry`], there is a box in its place: see [`Objects::missing`].
//!
//! # Scenes
//!
//! [`SceneFile::of`] records a scene and writes down also its [steps](Step): what is added, played
//! and removed, the camera and the slides. [`SceneFile::record`] does them again:
//!
//! ```
//! use fernim_core::file::{Registry, SceneFile};
//! use fernim_core::prelude::*;
//!
//! let saved = SceneFile::of(SceneConfig::default(), |sc| {
//!     let axes = Axes().on(sc);
//!     let curve = axes.plot_expr("sin(x)").on(sc);
//!     sc.play((FadeIn(axes), Create(curve)));
//!     sc.play(sc.camera().anim().frame(curve, 0.5));
//! });
//! let again = saved.file.record(&Registry::new())?;
//! assert_eq!(again.scene.time(), 2.0);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The steps are those of the code, and not what they became in the timeline. So an animation has
//! its name and its parameters, and a change of the radius of a circle reaches all that comes
//! after it.
//!
//! # What is code
//!
//! A closure cannot be in a file: that of [`Scene::always`](crate::scene::Scene::always), of
//! [`Redraw`](struct@crate::scene::Redraw), of [`op`](crate::anim::AnimBuilder::op). Each one is in
//! [`SavedScene::left_out`], with its line of code. The rest is saved, and the items are as those
//! closures left them. What changes by itself can be saved if it follows a formula, which is text:
//! see [`ItemExt::live`](crate::item::ItemExt::live). An animation of your own can be saved if
//! it is a [`SavedAnimation`], and an item with a type of your own, if it has
//! [`Item::saved`](crate::item::Item::saved).

mod data;
mod journal;
mod made;
mod record;
mod registry;
mod shape;
mod steps;
mod text;
mod within;
mod words;

pub(crate) use data::is_default;
pub use data::{direction, point, points};
pub use journal::SavedScene;
pub(crate) use journal::{Draft, Journal, Selection, describe_bare};
pub(crate) use made::{Made, Maker, describe_vitem};
pub use made::{Object, made};
#[doc(hidden)]
pub use made::{describe_as, describe_changed, describe_made, forget, forget_all, remember_before};
pub use record::OpenedScene;
pub(crate) use record::visual_step;
#[doc(hidden)]
pub use registry::SceneObject;
pub use registry::{FileError, Objects, Registry};
pub(crate) use shape::Shape;
pub use steps::{At, LeftOut, Link, Settings, Step};
pub use within::FilePath;
pub(crate) use within::is_opening;
pub(crate) use within::left_out;
#[cfg(feature = "images")]
pub(crate) use within::{note_pixels, pixels_of};
pub(crate) use words::{Direction, Fielded, Traced, mark, marked, step, write, written_or_code};
#[doc(hidden)]
pub use words::{Fields, args, no_step, value};
pub use words::{SavedAnimation, Written, written};

use crate::item::{IntoItem, Point, VItem, Visual};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use serde_json::Map;
/// What the parameters and the steps of a file are: `serde_json::Value`.
pub use serde_json::Value;
#[doc(hidden)]
pub use serde_json::json;
use std::fmt;

/// The version of the format that this library writes.
pub const FORMAT: u32 = 5;

/// How many lists and objects there may be inside each other: what `serde_json` can read is
/// a bit more.
const MOST_NESTED: usize = 100;
const TOO_DEEP: &str = "it has too many groups inside each other";

/// Why something cannot be saved.
#[derive(Clone, Debug, PartialEq)]
pub struct NotSaved {
    message: String,
}

impl NotSaved {
    #[doc(hidden)]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for NotSaved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for NotSaved {}

/// The objects of a scene, as they are in a file: see [the module](self).
///
/// Its text, from [`to_string`](ToString::to_string), is JSON with one object in each line. So
/// the difference between two versions of a file is what was changed.
///
/// All of it can be read and changed: an editor changes this and opens it again.
///
/// ```
/// use fernim_core::file::{Registry, SceneFile};
/// use fernim_core::prelude::*;
///
/// let mut file = SceneFile::new();
/// file.add("ball", Circle(1.0))?;
/// file.objects[0].is.make["Circle"]["radius"] = 2.5.into();
/// let ball: VItem = file.open(&Registry::new())?.get("ball").unwrap();
/// assert!((ball.width() - 5.0).abs() < 1e-5);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneFile {
    /// The version of the format: see [`FORMAT`].
    pub fernim: u32,
    /// The settings of the scene. Without them they are those of
    /// [`SceneConfig`](crate::scene::SceneConfig) by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// The objects, in the order in which they are added to a scene.
    pub objects: Vec<ObjectEntry>,
    /// What the scene does, in order: see [`record`](Self::record).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// An object of a [`SceneFile`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ObjectEntry {
    /// Its name, which no other object of the file has.
    pub id: String,
    /// How it is made.
    #[serde(flatten)]
    pub is: Description,
    /// The coordinate system that it follows, if there is one.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
}

impl<'de> Deserialize<'de> for ObjectEntry {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // by hand, because with `flatten` a field with a wrong name would be ignored
        let mut fields = Map::<String, Value>::deserialize(d)?;
        let id = fields.remove("id");
        let id = id.ok_or_else(|| D::Error::missing_field("id"))?;
        let id = String::deserialize(id).map_err(D::Error::custom)?;
        let wrong = |e: serde_json::Error| D::Error::custom(format!("object `{id}`: {e}"));
        let link = ["attach", "pin"].into_iter().find_map(|name| {
            let link = fields.shift_remove(name)?;
            Some(Link::deserialize(json!({ name: link })))
        });
        let link = link.transpose().map_err(wrong)?;
        let is = Description::deserialize(Value::Object(fields)).map_err(wrong)?;
        Ok(Self { id, is, link })
    }
}

/// How an item is made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// What draws it, with its parameters: `{"Circle": {"radius": 1, ..}}`.
    ///
    /// Besides the name of an [`Object`], it can be `group`, with the list of its children, and
    /// `shape`, with the points of something that nothing says how to make.
    pub make: Value,
    /// What is done to it then, in order: `[{"shift": [1, 0]}, "fixed"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<Value>,
    /// The parameters and the steps that follow a formula, with it: `{"radius": "2 r"}`. See
    /// [`ItemExt::live`](crate::item::ItemExt::live). Only an object of a scene has them.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub live: Map<String, Value>,
    /// The box that it had, for whoever does not have the code that draws it. Those of the
    /// library do not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Seen>,
}

/// The box of an object before what is done to it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// Its center.
    pub center: Point,
    /// Its width and height.
    pub size: (f32, f32),
}

impl Seen {
    /// `None` if it is not finite: JSON has no such numbers, and the `null` that would be
    /// written cannot be read back.
    pub(crate) fn of(v: &VItem) -> Option<Self> {
        let (center, size) = (v.center(), (v.width(), v.height()));
        let finite = center.is_finite() && size.0.is_finite() && size.1.is_finite();
        finite.then_some(Self {
            center: Point(center),
            size,
        })
    }
}

impl Description {
    fn new(name: &str, params: Value) -> Self {
        Self {
            make: json!({ name: params }),
            then: Vec::new(),
            live: Map::new(),
            seen: None,
        }
    }

    /// The name of what draws it, such as `Circle` or `shape`.
    pub fn kind(&self) -> Option<&str> {
        self.made_with().map(|(name, _)| name)
    }

    pub(crate) fn made_with(&self) -> Option<(&str, &Value)> {
        let mut all = self.make.as_object()?.iter();
        let (name, params) = all.next()?;
        all.next().is_none().then_some((name, params))
    }
}

impl Default for SceneFile {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneFile {
    /// One with no objects.
    pub fn new() -> Self {
        Self {
            fernim: FORMAT,
            settings: None,
            objects: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// Adds an item, or what becomes one, as it is now. One that is in a scene is
    /// `sc.get(handle).clone()`.
    ///
    /// Returns [`NotSaved`], and adds nothing, if it cannot be saved or there is another object
    /// with the same `id`.
    pub fn add<I: IntoItem<Item: Visual>>(
        &mut self,
        id: impl Into<String>,
        item: I,
    ) -> Result<(), NotSaved> {
        let id = id.into();
        if self.objects.iter().any(|o| o.id == id) {
            return Err(NotSaved::new(format!("there is another object `{id}`")));
        }
        let is = item.into_item().describe()?;
        if nested(&is.make) > MOST_NESTED {
            return Err(NotSaved::new(TOO_DEEP));
        }
        self.objects.push(ObjectEntry { id, is, link: None });
        Ok(())
    }
}

/// How many lists and objects there are inside each other.
fn nested(v: &Value) -> usize {
    let most = |all: &mut dyn Iterator<Item = &Value>| all.map(nested).max().unwrap_or(0) + 1;
    match v {
        Value::Array(all) => most(&mut all.iter()),
        Value::Object(all) => most(&mut all.values()),
        _ => 0,
    }
}
