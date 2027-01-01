//! What is known while something is written or read, for which serde has no argument.

use super::made::DrawnBy;
use super::record::Items;
use super::{Description, LeftOut, Registry};
use crate::coords::{NumberFn, NumberStyle};
use crate::item::VItem;
#[cfg(feature = "images")]
use crate::item::{ImageError, Pixels};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Something inside of an object that only a [`Registry`] can read.
#[derive(Clone)]
enum Part {
    Item(Description, Box<VItem>),
    Numbers(NumberStyle, NumberFn),
    Path(FilePath),
    #[cfg(feature = "images")]
    Pixels(PathBuf, Arc<Pixels>),
}

enum Within {
    /// The parts that were written are put aside, to read the object back without a registry.
    Checking(Vec<Part>),
    Opening(Opening),
    /// An item is described, and what draws it is noted.
    Describing(Option<DrawnBy>),
    /// A scene is recorded that writes down its steps. What could not be written since the last
    /// step is put aside.
    Saving(Vec<LeftOut>),
}

/// What is known while a file is opened.
struct Opening {
    registry: Arc<Registry>,
    /// The names that the registry did not have.
    missing: Vec<String>,
    /// The items that are in the scene already, by their name.
    items: Items,
    /// The images that were read, by where they are.
    #[cfg(feature = "images")]
    images: Vec<(PathBuf, Arc<Pixels>)>,
}

thread_local! {
    static WITHIN: RefCell<Option<Within>> = const { RefCell::new(None) };
}

/// Runs `f` within `w`, and gives back what became of it.
fn within<R>(w: Within, f: impl FnOnce() -> R) -> (R, Option<Within>) {
    /// Puts back what was there, also if `f` panics.
    struct Back(Option<Within>);
    impl Drop for Back {
        fn drop(&mut self) {
            WITHIN.replace(self.0.take());
        }
    }
    let _back = Back(WITHIN.replace(Some(w)));
    let out = f();
    (out, WITHIN.take())
}

/// Runs `f`, which writes an object and reads it back.
pub(super) fn checking<R>(f: impl FnOnce() -> R) -> R {
    within(Within::Checking(Vec::new()), f).0
}

/// What was put aside when an object was written, to read it again without a registry.
#[derive(Default)]
pub(super) struct Parts(Vec<Part>);

/// The parts of what `f` writes.
pub(super) fn parts_of<R>(f: impl FnOnce() -> R) -> Parts {
    match within(Within::Checking(Vec::new()), f) {
        (_, Some(Within::Checking(parts))) => Parts(parts),
        _ => Parts::default(),
    }
}

impl Parts {
    /// Runs `f`, which reads what has these parts.
    pub(super) fn within<R>(&self, f: impl FnOnce() -> R) -> R {
        within(Within::Checking(self.0.clone()), f).0
    }
}

/// Runs `f`, which describes an item, and tells what draws it.
pub(super) fn describing<R>(f: impl FnOnce() -> R) -> (R, Option<DrawnBy>) {
    match within(Within::Describing(None), f) {
        (out, Some(Within::Describing(by))) => (out, by),
        (out, _) => (out, None),
    }
}

/// Notes what draws the item that is being described.
pub(super) fn note_by(by: impl FnOnce() -> DrawnBy) {
    WITHIN.with_borrow_mut(|w| {
        if let Some(Within::Describing(noted)) = w {
            *noted = Some(by());
        }
    });
}

/// Runs `f`, which reads objects with `registry`, and tells the names that were missing.
pub(super) fn opening<R>(registry: &Registry, f: impl FnOnce() -> R) -> (R, Vec<String>, Items) {
    let opening = Opening {
        registry: Arc::new(registry.clone()),
        missing: Vec::new(),
        items: Items::default(),
        #[cfg(feature = "images")]
        images: Vec::new(),
    };
    match within(Within::Opening(opening), f) {
        (out, Some(Within::Opening(o))) => (out, o.missing, o.items),
        (out, _) => (out, Vec::new(), Items::default()),
    }
}

/// Runs `f`, which records a scene that writes down its steps.
pub(super) fn saving<R>(f: impl FnOnce() -> R) -> R {
    within(Within::Saving(Vec::new()), f).0
}

/// Whether what is done now is written down.
pub(crate) fn is_saving() -> bool {
    WITHIN.with_borrow(|w| matches!(w, Some(Within::Saving(_))))
}

/// Whether a file is being opened.
pub(crate) fn is_opening() -> bool {
    WITHIN.with_borrow(|w| matches!(w, Some(Within::Opening(_))))
}

/// Notes that something is not in the file.
pub(super) fn leave_out(what: LeftOut) {
    WITHIN.with_borrow_mut(|w| {
        if let Some(Within::Saving(all)) = w {
            all.push(what);
        }
    });
}

/// What was left out since the last time.
pub(crate) fn left_out() -> Vec<LeftOut> {
    WITHIN.with_borrow_mut(|w| match w {
        Some(Within::Saving(all)) => std::mem::take(all),
        _ => Vec::new(),
    })
}

/// How many pieces the scene that is being opened uses of the object that is being added.
pub(super) fn pieces() -> usize {
    with_items(|items| items.pieces).unwrap_or(0)
}

/// Reads or changes the items of the scene that is being opened. `None` if there is none.
pub(super) fn with_items<R>(f: impl FnOnce(&mut Items) -> R) -> Option<R> {
    WITHIN.with_borrow_mut(|w| match w {
        Some(Within::Opening(o)) => Some(f(&mut o.items)),
        _ => None,
    })
}

/// The registry of the file that is being opened.
pub(super) fn registry() -> Option<Arc<Registry>> {
    WITHIN.with_borrow(|w| match w {
        Some(Within::Opening(o)) => Some(o.registry.clone()),
        _ => None,
    })
}

/// Notes that `name` is not in the registry.
pub(super) fn missing(name: &str) {
    WITHIN.with_borrow_mut(|w| {
        if let Some(Within::Opening(o)) = w
            && !o.missing.iter().any(|n| n == name)
        {
            o.missing.push(name.to_owned());
        }
    });
}

fn put_aside(part: Part) {
    WITHIN.with_borrow_mut(|w| {
        if let Some(Within::Checking(parts)) = w {
            parts.push(part);
        }
    });
}

/// What `known` finds in what was put aside, or else what `new` makes with the registry.
fn find<T>(
    known: impl Fn(&Part) -> Option<T>,
    new: impl FnOnce(&Registry) -> Result<T, String>,
) -> Result<T, String> {
    let registry = WITHIN.with_borrow(|w| match w {
        Some(Within::Checking(parts)) => Ok(parts.iter().find_map(known)),
        Some(Within::Opening(o)) => Err(o.registry.clone()),
        Some(Within::Saving(_) | Within::Describing(_)) | None => Ok(None),
    });
    match registry {
        Ok(found) => found.ok_or_else(|| "it is only read when a file is opened".into()),
        // not inside of the borrow, because what it draws may have parts too
        Err(registry) => new(&registry),
    }
}

/// How it is made, so an object can have items among its parameters.
///
/// It is read by [`SceneFile::open`](super::SceneFile::open), whose registry draws it.
impl Serialize for VItem {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let d = super::describe_vitem(self).map_err(ser::Error::custom)?;
        put_aside(Part::Item(d.clone(), Box::new(self.clone())));
        d.serialize(s)
    }
}

impl<'de> Deserialize<'de> for VItem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let d = Description::deserialize(d)?;
        let known = |part: &Part| match part {
            Part::Item(of, v) if *of == d => Some(VItem::clone(v)),
            _ => None,
        };
        find(known, |registry| registry.draw(&d)).map_err(de::Error::custom)
    }
}

/// Where a file is that an object reads, such as an image: a parameter for an
/// [`Object`](super::Object).
///
/// It is written as it was given. One that is relative goes from the folder that the program
/// runs in, as any other, or from that of [`Registry::folder`] when it is read.
#[derive(Clone, Debug)]
pub struct FilePath {
    written: PathBuf,
    real: PathBuf,
}

impl FilePath {
    /// The one that `path` says.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let written = path.into();
        Self {
            real: written.clone(),
            written,
        }
    }

    /// Where to read it.
    pub fn real(&self) -> &Path {
        &self.real
    }
}

impl Serialize for FilePath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        put_aside(Part::Path(self.clone()));
        self.written.serialize(s)
    }
}

impl<'de> Deserialize<'de> for FilePath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let written = PathBuf::deserialize(d)?;
        let known = |part: &Part| match part {
            Part::Path(path) if path.written == written => Some(path.clone()),
            _ => None,
        };
        let from_folder = |registry: &Registry| {
            Ok(Self {
                real: registry.in_folder(&written),
                written: written.clone(),
            })
        };
        // outside of a file it is a path as any other
        Ok(find(known, from_folder).unwrap_or_else(|_| Self::new(written)))
    }
}

/// Puts aside the pixels of the file at `path`, if an object that has them is written, so that
/// they are not read again only to see whether it can be.
#[cfg(feature = "images")]
pub(crate) fn note_pixels(path: &FilePath, pixels: &Arc<Pixels>) {
    put_aside(Part::Pixels(path.real.clone(), pixels.clone()));
}

/// The pixels of the file at `path`, which `read` reads. Within a file that is opened, all that
/// has the same image shares them.
#[cfg(feature = "images")]
pub(crate) fn pixels_of(
    path: &FilePath,
    read: impl FnOnce() -> Result<Arc<Pixels>, ImageError>,
) -> Result<Arc<Pixels>, ImageError> {
    let known = WITHIN.with_borrow(|w| match w {
        Some(Within::Checking(parts)) => parts.iter().find_map(|part| match part {
            Part::Pixels(of, pixels) if *of == path.real => Some(pixels.clone()),
            _ => None,
        }),
        Some(Within::Opening(o)) => {
            let mut images = o.images.iter();
            images
                .find(|(of, _)| *of == path.real)
                .map(|(_, p)| p.clone())
        }
        _ => None,
    });
    if let Some(pixels) = known {
        return Ok(pixels);
    }
    let pixels = read()?;
    WITHIN.with_borrow_mut(|w| {
        if let Some(Within::Opening(o)) = w {
            o.images.push((path.real.clone(), pixels.clone()));
        }
    });
    Ok(pixels)
}

/// How the numbers of some axes are written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NumberData {
    draw: String,
    font_size: f32,
}

impl Serialize for NumberFn {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let style = self.style().ok_or_else(|| {
            ser::Error::custom("its numbers are drawn by a closure; `numbers` can be saved")
        })?;
        put_aside(Part::Numbers(style, self.clone()));
        NumberData {
            draw: style.name.to_owned(),
            font_size: style.font_size,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for NumberFn {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let NumberData { draw, font_size } = NumberData::deserialize(d)?;
        let known = |part: &Part| match part {
            Part::Numbers(style, f) if (style.name, style.font_size) == (&*draw, font_size) => {
                Some(f.clone())
            }
            _ => None,
        };
        find(known, |registry| registry.number_fn(&draw, font_size)).map_err(de::Error::custom)
    }
}
