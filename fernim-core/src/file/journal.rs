//! What a scene writes down while it is recorded, for [`SceneFile::of`].

use super::made::to_value;
use super::steps::{At, LeftOut, Link, Step};
use super::words::{MARK, mark};
use super::{Description, NotSaved, ObjectEntry, SceneFile, record, within};
use crate::item::VItem;
use crate::scene::{Scene, SceneConfig, Target};
use crate::timeline::{ItemId, SlideMark};
use serde_json::{Value, json};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::panic::Location;

/// A scene that was recorded, as a file: see [`SceneFile::of`].
#[must_use]
pub struct SavedScene {
    /// The objects and the steps of the scene.
    pub file: SceneFile,
    /// What the file does not have, because it is code.
    pub left_out: Vec<LeftOut>,
    /// The scene itself. It can go on, though the file does not know.
    pub scene: Scene,
}

impl fmt::Debug for SavedScene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedScene")
            .field("file", &self.file)
            .field("left_out", &self.left_out)
            .finish_non_exhaustive()
    }
}

impl SceneFile {
    /// Records `scene`, and writes down its objects and its steps.
    ///
    /// ```
    /// use fernim_core::file::{Registry, SceneFile};
    /// use fernim_core::prelude::*;
    ///
    /// fn lesson(sc: &mut Scene) {
    ///     sc.next_slide().name("a circle");
    ///     let circle = Circle(1.0).color(YELLOW).on(sc);
    ///     sc.play(Create(circle));
    ///     sc.play(circle.anim().to_edge(LEFT, 0.5).duration(2.0));
    /// }
    ///
    /// let saved = SceneFile::of(SceneConfig::default(), lesson);
    /// assert!(saved.left_out.is_empty());
    /// let text = saved.file.to_string();
    /// assert!(text.contains(r#"{"play": {"Create": {"item": "circle"}}}"#));
    ///
    /// // the same frames
    /// let again = SceneFile::parse(&text)?.record(&Registry::new())?;
    /// let (a, b) = (saved.scene.finish(), again.scene.finish());
    /// assert_eq!(a.frame_at(1.7)?, b.frame_at(1.7)?);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// An object has the name that [`Scene::name`] gives it, or else one from what it is:
    /// `circle`, `circle2`.
    ///
    /// What is code, such as the closure of [`Scene::always`], is not in the file.
    /// [`left_out`](SavedScene::left_out) tells each of those things with its line. The rest is
    /// saved. In the place of an animation that is left out, the file has one that lasts as long,
    /// and then the items as it left them.
    pub fn of(config: SceneConfig, scene: impl FnOnce(&mut Scene)) -> SavedScene {
        let mut sc = Scene::new(config);
        sc.start_journal();
        within::saving(|| scene(&mut sc));
        let journal = sc.end_journal();
        let (file, left_out) = journal.finish(&sc);
        SavedScene {
            file,
            left_out,
            scene: sc,
        }
    }
}

/// How some pieces of an item were picked, such as `{"select": "x^2"}`.
#[derive(Clone)]
pub(crate) struct Selection {
    /// The item.
    pub(crate) of: ItemId,
    pub(crate) how: (&'static str, Value),
    /// The same pieces, if the item still has them.
    pub(crate) again: Target<VItem>,
}

/// Tells how an item is made from its state.
pub(crate) type SaveState = fn(&dyn Any) -> Result<Description, NotSaved>;

/// An object that is in the scene.
pub(crate) struct Draft {
    pub(crate) id: ItemId,
    pub(crate) is: Result<Description, NotSaved>,
    pub(crate) link: Option<Link>,
    /// The name of its type.
    pub(crate) kind: String,
    /// The line of code that added it.
    pub(crate) at: Line,
    pub(crate) save: SaveState,
}

/// A step, and the line of code that did it.
struct Entry {
    step: Step,
    lasts: f32,
    at: Line,
}

pub(crate) type Line = Option<&'static Location<'static>>;

/// Why a step is not in the file, though it could be.
const NOT_THERE: &str = "it has an item that some code added, which the file does not have";

#[derive(Default)]
pub(crate) struct Journal {
    pub(crate) objects: Vec<Draft>,
    steps: Vec<Entry>,
    left_out: Vec<LeftOut>,
    /// What is done now is not written down.
    pub(crate) is_muted: bool,
    names: HashMap<ItemId, String>,
    /// The items that a formula changes at every instant, and those that a closure does.
    pub(crate) live: HashSet<ItemId>,
    pub(crate) coded: HashSet<ItemId>,
    pub(crate) selections: HashMap<ItemId, Selection>,
    /// The line of code that is running.
    pub(crate) at: Line,
    /// What runs now was called by that line, however deep it is.
    pub(crate) is_inside: bool,
}

impl Journal {
    pub(crate) fn add(&mut self, draft: Draft, visible: bool) {
        let id = mark(draft.id);
        self.objects.push(draft);
        match (visible, self.steps.last_mut().map(|entry| &mut entry.step)) {
            (true, Some(Step::Add(ids))) | (false, Some(Step::On(ids))) => ids.push(id),
            (true, _) => self.step(Step::Add(vec![id])),
            // before any step it is there from the start, which needs none
            (false, None) => {}
            (false, Some(_)) => self.step(Step::On(vec![id])),
        }
    }

    pub(crate) fn name(&mut self, id: ItemId, name: &str) {
        self.names.insert(id, name.to_owned());
    }

    pub(crate) fn step(&mut self, step: Step) {
        self.play(step, 0.0);
    }

    /// A slide, or the last one again with all that is said of it.
    pub(crate) fn slide(&mut self, mark: SlideMark, is_new: bool) {
        match self.steps.last_mut().map(|entry| &mut entry.step) {
            Some(Step::NextSlide(last)) if !is_new => *last = mark,
            _ => self.step(Step::NextSlide(mark)),
        }
    }

    /// A step that takes `lasts` seconds.
    pub(crate) fn play(&mut self, step: Step, lasts: f32) {
        let at = self.at;
        self.steps.push(Entry { step, lasts, at });
    }

    pub(crate) fn leave_out(&mut self, what: LeftOut) {
        self.left_out.push(what.done_at(self.at));
    }

    /// Something that is code: it is left out, and told.
    pub(crate) fn code(&mut self, what: &str, why: &str) {
        self.leave_out(LeftOut::new(what, why));
        self.step(Step::Code(format!("{what}: {why}")));
    }

    /// The names of the objects, by their marks.
    fn names(&self, camera: Option<ItemId>) -> HashMap<String, String> {
        let mut taken: HashSet<String> = HashSet::from([record::CAMERA.to_owned()]);
        let mut names = HashMap::new();
        if let Some(camera) = camera {
            names.insert(mark(camera), record::CAMERA.to_owned());
        }
        // those that were given go first
        let (given, others): (Vec<_>, Vec<_>) =
            (self.objects.iter()).partition(|o| self.names.contains_key(&o.id));
        for o in given.into_iter().chain(others) {
            let base = match (self.names.get(&o.id), &o.is) {
                (Some(name), _) => name.clone(),
                (None, Ok(d)) if d.kind() != Some("shape") => {
                    name_from(d.kind().unwrap_or("object"))
                }
                (None, _) if o.kind == "VItem" => "shape".into(),
                (None, _) => name_from(&o.kind),
            };
            let numbered = (2..).map(|n| format!("{base}{n}"));
            let mut free = std::iter::once(base.clone()).chain(numbered);
            let name = free.find(|name| !taken.contains(name)).unwrap_or(base);
            taken.insert(name.clone());
            names.insert(mark(o.id), name);
        }
        names
    }

    fn finish(mut self, sc: &Scene) -> (SceneFile, Vec<LeftOut>) {
        let names = self.names(sc.camera_id());
        let mut file = SceneFile {
            settings: Some(sc.config().into()),
            ..SceneFile::new()
        };
        let mut left_out = Vec::new();
        for mut o in std::mem::take(&mut self.objects) {
            let id = names.get(&mark(o.id)).cloned().unwrap_or_default();
            if let Ok(is) = &mut o.is
                && !(rename(&mut is.make, &names)
                    && is.live.values_mut().all(|formula| rename(formula, &names)))
            {
                o.is = Err(NotSaved::new(NOT_THERE));
            }
            let is = o.is.unwrap_or_else(|why| {
                left_out.push(LeftOut::new(format!("`{id}`"), why.to_string()).done_at(o.at));
                Description {
                    seen: sc.seen_box(o.id),
                    ..Description::new("code", json!(o.kind))
                }
            });
            let link = o.link.and_then(|link| known_link(link, &names));
            file.objects.push(ObjectEntry { id, is, link });
        }
        left_out.append(&mut self.left_out);
        for Entry {
            mut step,
            lasts,
            at,
        } in self.steps
        {
            if !rename_step(&mut step, &names) {
                left_out.push(LeftOut::new("a step", NOT_THERE).done_at(at));
                step = match step {
                    Step::Play(_) => Step::Play(json!({ "code": NOT_THERE, "lasts": lasts })),
                    _ => Step::Code(NOT_THERE.into()),
                };
            }
            file.steps.push(step);
        }
        (file, left_out)
    }
}

/// `Circle` is `circle`, `Axes3D` is `axes_3d` and `mine/gear` is `gear`.
fn name_from(kind: &str) -> String {
    let last = kind.rsplit('/').next().unwrap_or(kind);
    let mut name = String::new();
    let mut after_digit = false;
    for c in last.chars() {
        let is_digit = c.is_ascii_digit();
        let begins = c.is_uppercase() || is_digit;
        if begins && !after_digit && !name.is_empty() {
            name.push('_');
        }
        after_digit = is_digit;
        name.extend(c.to_lowercase());
    }
    name
}

type Names = HashMap<String, String>;

/// Puts the names of the items in the place of their marks. It is `false` if one of them is not in
/// the file.
fn rename(v: &mut Value, names: &Names) -> bool {
    // all of them, also after one that is not there
    let mut is_known = true;
    match v {
        Value::String(text) => return rename_text(text, names),
        Value::Array(all) => all.iter_mut().for_each(|v| is_known &= rename(v, names)),
        Value::Object(all) => all.values_mut().for_each(|v| is_known &= rename(v, names)),
        _ => {}
    }
    is_known
}

fn rename_text(text: &mut String, names: &Names) -> bool {
    if !text.contains(MARK) {
        return true;
    }
    let mut is_known = true;
    let mut out = String::new();
    // a formula may have several
    let mut pieces = text.split(MARK);
    out.push_str(pieces.next().unwrap_or_default());
    for piece in pieces {
        let end = piece.find(|c: char| !c.is_ascii_digit());
        let (id, rest) = piece.split_at(end.unwrap_or(piece.len()));
        match names.get(&format!("{MARK}{id}")) {
            Some(name) => out.push_str(name),
            None => is_known = false,
        }
        out.push_str(rest);
    }
    *text = out;
    is_known
}

fn known_link(mut link: Link, names: &Names) -> Option<Link> {
    let on = match &mut link {
        Link::Attach(on) | Link::Pin(At { on, .. }) => on,
    };
    rename_text(on, names).then_some(link)
}

fn rename_step(step: &mut Step, names: &Names) -> bool {
    match step {
        Step::On(ids) | Step::Add(ids) => ids.iter_mut().all(|id| rename_text(id, names)),
        Step::Show(v) | Step::Remove(v) | Step::Play(v) | Step::Detach(v) | Step::Save(v) => {
            rename(v, names)
        }
        Step::Set { item, .. } => rename(item, names),
        Step::ClearUpdaters(v) => rename(v, names),
        Step::Live { item, steps } => {
            rename(item, names) && steps.values_mut().all(|formula| rename(formula, names))
        }
        Step::Attach { item, to } => rename(item, names) && rename_text(to, names),
        Step::Pin { item, to } => rename(item, names) && rename_text(&mut to.on, names),
        Step::NextSlide(_) | Step::Wait(_) | Step::Sound(_) | Step::Spoken(_) | Step::Code(_) => {
            true
        }
    }
}

/// How something of the library that is not an [`Object`](super::Object) is described.
pub(crate) fn describe_bare(
    name: &str,
    params: &impl serde::Serialize,
) -> Result<Description, NotSaved> {
    Ok(Description::new(name, to_value(params)?))
}
