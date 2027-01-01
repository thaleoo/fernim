//! The steps of a scene, as they are in a file.

use super::{Description, FORMAT, FileError, SceneFile};
use crate::item::Point;
use crate::math::color::Color;
use crate::scene::{Light, SceneConfig};
use crate::sound::Spoken;
use crate::timeline::SlideMark;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;

/// The settings of a scene in a [`SceneFile`]: a [`SceneConfig`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Frames per second.
    pub fps: u32,
    /// Width and height in pixels.
    pub size: (u32, u32),
    /// Color of the background.
    pub background: Color,
    /// How much light comes from everywhere, and how much from the camera, if it is not that of a
    /// scene by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<(f32, f32)>,
}

impl From<&SceneConfig> for Settings {
    fn from(c: &SceneConfig) -> Self {
        let Light {
            ambient,
            directional,
        } = c.light;
        Self {
            fps: c.fps,
            size: (c.width, c.height),
            background: c.background,
            light: (c.light != Light::default()).then_some((ambient, directional)),
        }
    }
}

impl From<Settings> for SceneConfig {
    fn from(s: Settings) -> Self {
        let light = |(ambient, directional)| Light::new(ambient, directional);
        Self {
            fps: s.fps,
            width: s.size.0,
            height: s.size.1,
            background: s.background,
            light: s.light.map(light).unwrap_or_default(),
        }
    }
}

/// One step of a scene in a [`SceneFile`]: what a line of its code does.
///
/// An item is told by its `id`. A part of it is `{"of": "row", "part": [1]}`, and some pieces of
/// a formula are `{"of": "formula", "select": "x^2"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// [`sc.next_slide()`](crate::scene::Scene::next_slide), such as
    /// `{"next_slide": {"name": "proof", "notes": "Slowly", "end": "loop"}}`, or `{}` with none of
    /// them.
    NextSlide(SlideMark),
    /// [`x.on(sc)`](crate::scene::OnScene::on): these objects are in the scene from here on,
    /// hidden. Those that no step names are there from the start.
    On(Vec<String>),
    /// [`sc.add(..)`](crate::scene::Scene::add): these objects are in the scene from here on, and
    /// they are seen.
    Add(Vec<String>),
    /// [`sc.show(..)`](crate::scene::Scene::show).
    Show(Value),
    /// [`sc.remove(..)`](crate::scene::Scene::remove).
    Remove(Value),
    /// [`sc.play(..)`](crate::scene::Scene::play) of an animation, such as
    /// `{"Create": {"item": "curve"}}`, or of a list of them.
    Play(Value),
    /// [`sc.wait(..)`](crate::scene::Scene::wait), in seconds.
    Wait(f32),
    /// [`sc.add_audible(..)`](crate::scene::Scene::add_audible): what is heard from here on, such
    /// as `{"Sound": {"file": "music.mp3", "volume": 0.5}}`.
    Sound(Value),
    /// [`sc.add_spoken(..)`](crate::scene::Scene::add_spoken), in seconds of the scene.
    Spoken(Vec<Spoken>),
    /// What [`sc.set(..)`](crate::scene::Scene::set) left: the item is as described, at once.
    Set {
        /// The item.
        item: Value,
        /// How it is made from now on.
        to: Description,
    },
    /// [`sc.attach(..)`](crate::scene::Scene::attach).
    Attach {
        /// The item.
        item: Value,
        /// The axes or the number line that it follows.
        to: String,
    },
    /// [`sc.pin(..)`](crate::scene::Scene::pin).
    Pin {
        /// The item.
        item: Value,
        /// Where it is pinned.
        to: At,
    },
    /// [`sc.detach(..)`](crate::scene::Scene::detach).
    Detach(Value),
    /// [`sc.save(..)`](crate::scene::Scene::save).
    Save(Value),
    /// [`sc.live(..)`](crate::scene::Scene::live): `{"item": "dot", "do": {"move_to": "(x, x^2)"}}`.
    Live {
        /// The item.
        item: Value,
        /// The steps that it does at every instant, with the formula of each one.
        #[serde(rename = "do")]
        steps: Map<String, Value>,
    },
    /// [`sc.clear_updaters(..)`](crate::scene::Scene::clear_updaters), of the formulas of the item.
    ClearUpdaters(Value),
    /// Something that is code, and that a file cannot have: opening it does nothing.
    Code(String),
}

/// A place in a coordinate system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct At {
    /// The axes or the number line.
    pub on: String,
    /// The coordinates. Without them, those of where the item is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
}

/// How an object follows a coordinate system from the moment that it is in the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// [`x.attach(axes)`](crate::item::ItemExt::attach): bending and stretching with it.
    Attach(String),
    /// [`x.pin(axes.at(..))`](crate::item::ItemExt::pin): with its center there.
    Pin(At),
}

/// Something of a scene that a file cannot have, because it is code and not data.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftOut {
    pub(super) what: String,
    pub(super) why: String,
    pub(super) at: Option<String>,
}

impl LeftOut {
    pub(crate) fn new(what: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            why: why.into(),
            at: None,
        }
    }

    /// The same, done by that line of code.
    pub(super) fn done_at(mut self, line: super::journal::Line) -> Self {
        self.at = line.map(|at| format!("{}:{}", at.file(), at.line()));
        self
    }

    /// What it is, such as `always` or the name of an object.
    pub fn what(&self) -> &str {
        &self.what
    }

    /// Why a file cannot have it.
    pub fn why(&self) -> &str {
        &self.why
    }

    /// The line of code that did it, as `src/main.rs:12`, if it is known.
    pub fn at(&self) -> Option<&str> {
        self.at.as_deref()
    }
}

impl fmt::Display for LeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(at) = &self.at {
            write!(f, "{at}: ")?;
        }
        write!(f, "{}: {}", self.what, self.why)
    }
}

impl SceneFile {
    /// Reads the text of a file. It does not draw anything yet: [`record`](Self::record) and
    /// [`open`](Self::open) do.
    ///
    /// A file of an older format is read as one of this.
    pub fn parse(text: &str) -> Result<Self, FileError> {
        #[derive(Deserialize)]
        struct Version {
            fernim: u32,
        }
        let wrong = |e: serde_json::Error| FileError::new(e.to_string());
        let version: Version = serde_json::from_str(text).map_err(wrong)?;
        if version.fernim > FORMAT {
            let theirs = version.fernim;
            return Err(FileError::new(format!(
                "it was saved by a newer fernim: its format is {theirs}, and this one reads up \
                 to {FORMAT}"
            )));
        }
        let mut file: Self;
        if version.fernim == FORMAT {
            file = serde_json::from_str(text).map_err(wrong)?;
        } else {
            let mut all: Value = serde_json::from_str(text).map_err(wrong)?;
            if version.fernim < NEW_NAMES {
                rename_from_older(&mut all);
            }
            rename_slides(&mut all);
            file = serde_json::from_value(all).map_err(wrong)?;
            file.fernim = FORMAT;
        }
        Ok(file)
    }
}

/// Before the 5, a slide was only its name.
fn rename_slides(file: &mut Value) {
    let steps = file.get_mut("steps").and_then(Value::as_array_mut);
    for step in steps.into_iter().flatten().filter_map(Value::as_object_mut) {
        if let Some(name) = step.remove("slide") {
            step.insert("next_slide".to_owned(), serde_json::json!({ "name": name }));
        }
    }
}

/// The first format with the names of now.
const NEW_NAMES: u32 = 3;

/// Gives the names of now to what had another one in the 1 or the 2.
fn rename_from_older(v: &mut Value) {
    match v {
        Value::Array(all) => all.iter_mut().for_each(rename_from_older),
        Value::Object(all) => {
            let old = std::mem::take(all);
            all.extend(old.into_iter().map(|(name, mut v)| {
                rename_from_older(&mut v);
                if let ("SmallDot", Value::Object(dot)) = (name.as_str(), &mut v) {
                    dot.insert("radius".to_owned(), 0.04.into());
                }
                let now = match name.as_str() {
                    "SmallDot" => "Dot",
                    "ThreeDAxes" => "Axes3D",
                    "set_width" => "fit_width",
                    "set_height" => "fit_height",
                    "set_color" | "set_fill" | "set_fill_color" | "set_fill_opacity"
                    | "set_stroke" | "set_stroke_color" | "set_stroke_width" | "set_opacity"
                    | "set_shine" | "set_intensity" | "set_reach" | "set_value" | "set_param" => {
                        &name["set_".len()..]
                    }
                    _ => return (name, v),
                };
                (now.to_owned(), v)
            }));
        }
        _ => {}
    }
}
