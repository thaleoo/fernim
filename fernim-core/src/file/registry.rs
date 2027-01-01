//! Opening a file: a [`Registry`] knows what draws each object of a [`SceneFile`].

use super::made::{DRAWN, Missing, read_step, remember_missing, try_made};
use super::record::{Actor, Drawn, Linking, Made, add_drawn};
use super::shape::Shape;
use super::{Description, Link, Object, SavedAnimation, SceneFile, Seen, within};
use crate::anim::TraceData;
use crate::coords::{
    AxesData, ComplexPlaneData, NumberFn, NumberLineData, PolarPlaneData, on_axes,
};
use crate::item::ext::Step;
use crate::item::{
    AmbientLight, Arrow3D, BraceData, Cone, Cube, Cylinder, DashedLine, DirectionalLight, Dot3D,
    Dots, GlowDot, Line3D, PointLight, Polygon, Sphere, SpotLight, Torus, VItem, Visual, geometry,
};
use crate::math::consts::GRAY;
use crate::math::rate::Rate;
use crate::scene::{Addable, EffectData, Inset, InsetGuide, Live, Scene};
use crate::sound::Audible;
use glam::Vec3;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) const NOT_ONE: &str = "`make` has to be one name with its parameters";
pub(super) const TWICE: &str = "there are two with this name";

/// Why a file cannot be opened.
#[derive(Clone, Debug, PartialEq)]
pub struct FileError {
    object: Option<String>,
    step: Option<usize>,
    message: String,
}

impl FileError {
    pub(super) fn new(message: impl Into<String>) -> Self {
        Self {
            object: None,
            step: None,
            message: message.into(),
        }
    }

    pub(super) fn in_object(mut self, id: &str) -> Self {
        self.object = Some(id.to_owned());
        self
    }

    pub(super) fn in_step(mut self, i: usize) -> Self {
        self.step = Some(i);
        self
    }

    /// The `id` of the object that is wrong, if it is one of them.
    pub fn object(&self) -> Option<&str> {
        self.object.as_deref()
    }

    /// Which of the [`steps`](SceneFile::steps) is wrong, from `0`, if it is one of them. In the
    /// message they are counted from 1.
    pub fn step(&self) -> Option<usize> {
        self.step
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(id) = &self.object {
            write!(f, "object `{id}`: ")?;
        }
        if let Some(i) = self.step {
            write!(f, "step {}: ", i + 1)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for FileError {}

/// An item, whatever its type.
pub(super) trait Held: Any + Send + Sync {
    fn vitem(&self) -> &VItem;
    fn vitem_mut(&mut self) -> &mut VItem;
    fn as_any(&self) -> &dyn Any;
    fn add_copy_to(&self, sc: &mut Scene);
    /// Adds a copy that follows `link`, or that has the formulas `live`.
    fn put(
        &self,
        sc: &mut Scene,
        link: Linking,
        live: &Map<String, Value>,
        visible: bool,
    ) -> Result<Arc<dyn Actor>, String>;
}

impl<T: Visual> Held for T {
    fn vitem(&self) -> &VItem {
        self.root()
    }
    fn vitem_mut(&mut self) -> &mut VItem {
        self.root_mut()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn add_copy_to(&self, sc: &mut Scene) {
        self.clone().add_to(sc, true);
    }
    fn put(
        &self,
        sc: &mut Scene,
        link: Linking,
        live: &Map<String, Value>,
        visible: bool,
    ) -> Result<Arc<dyn Actor>, String> {
        add_drawn(self.clone(), sc, link, live, visible)
    }
}

/// An object that needs the scene to be what it is, such as a curve on some axes: all of it is
/// its parameters, with the items that it needs.
#[doc(hidden)]
pub trait SceneObject: Addable<Item: Visual> + Serialize + DeserializeOwned + 'static {
    const NAME: &'static str;

    /// What draws it again at every instant, for those that can have formulas.
    fn live(self) -> Result<Live<Self::Item>, String> {
        Err(format!("a `{}` can have no formulas", Self::NAME))
    }
}

/// Adds it to a scene, with its formulas.
type Place =
    Box<dyn FnOnce(&mut Scene, &Map<String, Value>, bool) -> Result<Arc<dyn Actor>, String>>;

fn place<O: SceneObject>(params: &Value) -> Result<Place, String> {
    let object = O::deserialize(params).map_err(|e| e.to_string())?;
    Ok(Box::new(move |sc, live, visible| {
        let h = if live.is_empty() {
            object.add_to(sc, visible)
        } else {
            object.live()?.with(live)?.try_add_to(sc, visible)?
        };
        Ok(Arc::new(Drawn(h)))
    }))
}

fn animate<A: SavedAnimation>(params: &Value) -> Result<Made, String> {
    Ok(A::deserialize(params).map_err(|e| e.to_string())?.boxed())
}

type Draw = fn(&Value) -> Result<Box<dyn Held>, String>;

fn draw<O: Object>(params: &Value) -> Result<Box<dyn Held>, String> {
    let object = O::deserialize(params).map_err(|e| e.to_string())?;
    Ok(Box::new(try_made(object)?))
}

/// The objects, the animations and the rates that a file may have, by their name.
#[derive(Clone)]
pub struct Registry {
    /// With the type of each one, which tells two apart.
    objects: HashMap<&'static str, (TypeId, Draw)>,
    /// Those that need a scene.
    scene_objects: HashMap<&'static str, Read<Place>>,
    animations: HashMap<&'static str, (TypeId, Read<Made>)>,
    rates: HashMap<String, Rate>,
    sounds: HashMap<&'static str, Read<Arc<dyn Audible>>>,
    /// What draws the numbers of axes with a size.
    numbers: HashMap<&'static str, fn(f32) -> DrawNumber>,
    /// Where relative paths go from.
    folder: PathBuf,
}

/// Reads something with its parameters.
#[doc(hidden)]
pub type Read<T> = fn(&Value) -> Result<T, String>;

/// What draws a number with so many decimals.
#[doc(hidden)]
pub type DrawNumber = Box<dyn Fn(f64, usize) -> VItem + Send + Sync>;

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names: Vec<_> = self.objects.keys().collect();
        names.sort();
        f.debug_tuple("Registry").field(&names).finish()
    }
}

impl Registry {
    /// What this crate draws. `fernim::file::registry` has what the others do too, such as
    /// formulas.
    pub fn new() -> Self {
        let mut r = Self {
            objects: HashMap::new(),
            scene_objects: HashMap::new(),
            animations: HashMap::new(),
            rates: HashMap::new(),
            sounds: HashMap::new(),
            numbers: HashMap::new(),
            folder: PathBuf::new(),
        };
        geometry::register(&mut r);
        r.object::<Dots>().object::<Sphere>().object::<BraceData>();
        r.object::<crate::item::Network>();
        r.object::<crate::item::FernimLogo>()
            .object::<crate::item::FernimBanner>();
        r.object::<crate::item::Polyhedron>();
        r.object::<Torus>().object::<Cylinder>();
        r.object::<Cone>().object::<Cube>();
        r.object::<Line3D>().object::<Arrow3D>().object::<Dot3D>();
        r.object::<GlowDot>();
        r.object::<PointLight>().object::<SpotLight>();
        r.object::<DirectionalLight>().object::<AmbientLight>();
        r.object::<crate::coords::Axes3DData>();
        #[cfg(feature = "images")]
        r.object::<crate::item::ImageItem>();
        r.object::<AxesData>().object::<NumberLineData>();
        r.object::<PolarPlaneData>().object::<ComplexPlaneData>();
        on_axes::register(&mut r);
        r.in_scene::<EffectData>();
        r.in_scene::<TraceData>();
        r.in_scene::<Inset>().in_scene::<InsetGuide>();
        r
    }

    #[doc(hidden)]
    pub fn in_scene<O: SceneObject>(&mut self) -> &mut Self {
        self.scene_objects.insert(O::NAME, place::<O>);
        self
    }

    /// Adds an object of your own.
    ///
    /// # Panics
    ///
    /// If there is another one with its [name](Object::NAME), or if that is `group` or
    /// `shape`.
    #[track_caller]
    pub fn object<O: Object>(&mut self) -> &mut Self {
        let free = !matches!(O::NAME, "group" | "shape");
        let own = TypeId::of::<O>();
        let known = self.objects.get(O::NAME);
        assert!(
            free && known.is_none_or(|(known, _)| *known == own),
            "fernim: there are two objects with the name `{}`",
            O::NAME
        );
        self.objects.insert(O::NAME, (own, draw::<O>));
        self
    }

    /// Adds an animation of your own.
    ///
    /// # Panics
    ///
    /// If its [name](SavedAnimation::NAME) has no `/`, or there is another one with it.
    #[track_caller]
    pub fn animation<A: SavedAnimation>(&mut self) -> &mut Self {
        let own = TypeId::of::<A>();
        let known = self.animations.get(A::NAME);
        assert!(
            A::NAME.contains('/'),
            "fernim: the name of an animation of your own has a prefix and a `/`, unlike `{}`",
            A::NAME
        );
        assert!(
            known.is_none_or(|(known, _)| *known == own),
            "fernim: there are two animations with the name `{}`",
            A::NAME
        );
        self.animations.insert(A::NAME, (own, animate::<A>));
        self
    }

    /// Adds an animation of the crates of fernim, with what reads its fields.
    #[doc(hidden)]
    pub fn library_animation<A: SavedAnimation>(
        &mut self,
        read: fn(&Value) -> Result<Made, String>,
    ) -> &mut Self {
        self.animations.insert(A::NAME, (TypeId::of::<A>(), read));
        self
    }

    /// Adds a rate of your own, with the [name that it has](Rate::with_name).
    ///
    /// # Panics
    ///
    /// If it has no name.
    #[track_caller]
    pub fn rate(&mut self, rate: Rate) -> &mut Self {
        let name = rate
            .name()
            .expect("fernim: a rate needs a name to be in a file");
        self.rates.insert(name.to_owned(), rate.clone());
        self
    }

    /// Adds a kind of sound, with what reads its parameters.
    #[doc(hidden)]
    pub fn sound(&mut self, name: &'static str, read: Read<Arc<dyn Audible>>) -> &mut Self {
        self.sounds.insert(name, read);
        self
    }

    /// The sound that `v` says, or `None` if nothing here makes it, which is noted.
    pub(super) fn sound_of(&self, v: &Value) -> Result<Option<Arc<dyn Audible>>, String> {
        let one = v.as_object().filter(|all| all.len() == 1);
        let (name, params) = one
            .and_then(|all| all.iter().next())
            .ok_or("a sound has to be one name with its parameters")?;
        let Some(read) = self.sounds.get(name.as_str()) else {
            within::missing(name);
            return Ok(None);
        };
        read(params).map(Some).map_err(|e| format!("{name}: {e}"))
    }

    pub(super) fn rate_named(&self, name: &str) -> Option<Rate> {
        self.rates.get(name).cloned()
    }

    pub(super) fn animation_named(&self, name: &str) -> Option<Read<Made>> {
        self.animations.get(name).map(|(_, read)| *read)
    }

    pub(super) fn scene_object(&self, name: &str) -> Option<Read<Place>> {
        self.scene_objects.get(name).copied()
    }

    /// Whether it draws `name`.
    pub(super) fn has(&self, name: &str) -> bool {
        matches!(name, "group" | "shape") || self.objects.contains_key(name)
    }

    /// Reads the images and SVGs with a relative path from `folder`, which is usually that of
    /// the file. Without it, they are read from the folder that the program runs in.
    ///
    /// The paths stay as they are when the objects are saved again.
    pub fn folder(&mut self, folder: impl Into<PathBuf>) -> &mut Self {
        self.folder = folder.into();
        self
    }

    pub(super) fn in_folder(&self, path: &Path) -> PathBuf {
        self.folder.join(path)
    }

    /// Adds what draws the numbers of axes.
    #[doc(hidden)]
    pub fn numbers(&mut self, name: &'static str, of_size: fn(f32) -> DrawNumber) -> &mut Self {
        self.numbers.insert(name, of_size);
        self
    }

    pub(super) fn number_fn(&self, name: &str, font_size: f32) -> Result<NumberFn, String> {
        let known = self.numbers.get_key_value(name);
        let (name, of_size) =
            known.ok_or_else(|| format!("nothing here draws numbers as `{name}`"))?;
        Ok(NumberFn::styled(name, font_size, of_size(font_size)))
    }

    pub(super) fn draw(&self, d: &Description) -> Result<VItem, String> {
        if !d.live.is_empty() {
            return Err("only an object of a scene, and not one inside of it, has `live`".into());
        }
        Ok(self.held(d)?.vitem().clone())
    }

    pub(super) fn held(&self, d: &Description) -> Result<Box<dyn Held>, String> {
        let Some((name, params)) = d.made_with() else {
            return Err(NOT_ONE.into());
        };
        let steps = d.then.iter().map(|step| match step.get(DRAWN) {
            Some(points) => Shape::read(points).map(|v| Done::Drawn(Box::new(v))),
            None => read_step(step).map(Done::Step),
        });
        let steps: Vec<Done> = steps.collect::<Result<_, _>>()?;
        let mut held = match name {
            "group" => {
                let all = Vec::<Description>::deserialize(params).map_err(|e| e.to_string())?;
                let all = all.iter().map(|d| self.draw(d));
                Box::new(VItem::group(all.collect::<Result<_, _>>()?))
            }
            "shape" => Box::new(Shape::read(params)?),
            _ => match self.objects.get(name) {
                Some((_, draw)) => draw(params)?,
                None => {
                    // that of what is code was told when it was saved
                    if name != "code" {
                        within::missing(name);
                    }
                    Box::new(stand_in(name, d, within::pieces()))
                }
            },
        };
        for step in steps {
            match step {
                Done::Step(step) => step.on(held.vitem_mut()),
                Done::Drawn(points) => *held.vitem_mut() = *points,
            }
        }
        Ok(held)
    }
}

/// What was done to an object after it was drawn.
enum Done {
    Step(Step),
    Drawn(Box<VItem>),
}

/// How many children the box of [`stand_in`] has before its pieces.
pub(super) const SIDES: usize = 4;

/// The box in the place of what nothing here draws, with as many `pieces` as the scene uses of it.
/// Each one is a thin box over it, so that they can change at the same time.
fn stand_in(name: &str, d: &Description, pieces: usize) -> VItem {
    let seen = d.seen.unwrap_or(Seen {
        center: Vec3::ZERO.into(),
        size: (2.0, 1.0),
    });
    let (w, h) = seen.size;
    let corner = |x: f32, y: f32| seen.center.0 + Vec3::new(x * w / 2.0, y * h / 2.0, 0.0);
    let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let corners = corners.map(|(x, y)| corner(x, y));
    let side = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let length = (b - a).length();
        // as many as fit, so that a very large one does not have too many
        let dash = (length / 200.0).max(0.2);
        let line = DashedLine::new(a, b).dash_length(dash);
        line.stroke(GRAY, 3.0).build()
    };
    let mut v = VItem::group((0..SIDES).map(side).collect());
    // a single line for each one, as there can be hundreds
    let piece = Polygon::new(corners).stroke(GRAY, 1.0).build();
    v.children.extend(std::iter::repeat_n(piece, pieces));
    let missing = Missing {
        name: name.to_owned(),
        is: Description {
            then: Vec::new(),
            ..d.clone()
        },
        drawn: v.clone(),
    };
    remember_missing(&mut v, missing);
    v
}

/// The items of a file that was opened.
pub struct Objects {
    all: Vec<(String, Box<dyn Held>)>,
    /// Where each `id` is in `all`.
    places: HashMap<String, usize>,
    missing: Vec<String>,
}

impl fmt::Debug for Objects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<_> = self.ids().collect();
        f.debug_struct("Objects")
            .field("ids", &ids)
            .field("missing", &self.missing)
            .finish()
    }
}

impl Objects {
    /// The `id` of each one, in order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.all.iter().map(|(id, _)| id.as_str())
    }

    /// A copy of the item with this `id`, or `None` if there is none or it is of another type.
    /// Any of them can be a [`VItem`].
    pub fn get<T: Visual>(&self, id: &str) -> Option<T> {
        let (_, held) = &self.all[*self.places.get(id)?];
        // `**held`, or the box itself would be the item
        let item = (**held).as_any().downcast_ref::<T>();
        let root = || (held.vitem() as &dyn Any).downcast_ref::<T>();
        item.or_else(root).cloned()
    }

    /// Adds all of them to `sc`, shown, in order.
    pub fn add_to(&self, sc: &mut Scene) {
        for (_, held) in &self.all {
            held.add_copy_to(sc);
        }
    }

    /// The names of the objects that the registry does not have. There is a box of dashes in
    /// the place of each one, as large as it was. It can be saved again: the file keeps the
    /// object, and not the box.
    pub fn missing(&self) -> &[String] {
        &self.missing
    }
}

impl SceneFile {
    /// Draws the objects of the file, with what `registry` knows, without its steps: for the whole
    /// scene there is [`record`](Self::record).
    ///
    /// Returns a [`FileError`] with the first object that is wrong. That includes one that
    /// panics as it is drawn, as a polygon with one vertex, though the message of the panic is
    /// printed too.
    pub fn open(&self, registry: &Registry) -> Result<Objects, FileError> {
        let (all, missing, _) = within::opening(registry, || {
            let mut all: Vec<(String, Box<dyn Held>)> = Vec::new();
            let mut places = HashMap::new();
            for (i, o) in self.objects.iter().enumerate() {
                let wrong = |message: String| FileError::new(message).in_object(&o.id);
                if places.insert(o.id.clone(), i).is_some() {
                    return Err(wrong(TWICE.into()));
                }
                let name = o.is.kind().unwrap_or_default();
                let needs_scene = matches!(o.link, Some(Link::Pin(_)))
                    || matches!(name, "ValueTracker" | "ComplexTracker")
                    || registry.scene_objects.contains_key(name);
                if needs_scene {
                    let why = "it is only something with its scene, which `record` gives";
                    return Err(wrong(why.into()));
                }
                // drawing it is also the first use of what it is made of, such as a font
                let draw = || {
                    let held = registry.held(&o.is)?;
                    held.vitem();
                    Ok(held)
                };
                let drawn = catch_unwind(AssertUnwindSafe(draw));
                let held = drawn.unwrap_or_else(|panic| Err(message_of(&*panic)));
                all.push((o.id.clone(), held.map_err(wrong)?));
            }
            Ok((all, places))
        });
        let (all, places) = all?;
        Ok(Objects {
            all,
            places,
            missing,
        })
    }
}

pub(super) fn message_of(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
    let text = text.unwrap_or("it cannot be drawn");
    text.trim_start_matches("fernim: ").to_owned()
}
