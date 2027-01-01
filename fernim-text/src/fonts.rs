//! Fonts for the Typst world: the bundled ones, plus the system ones when a
//! family is asked for that is not bundled.
//!
//! The bundled fonts come from `typst-assets` and are always available. The
//! system fonts are scanned at most once per process, the first time a
//! compile needs a family that is not bundled. Their files are read only when
//! Typst actually uses a face.

use crate::error::TextError;
use std::sync::OnceLock;
use typst::foundations::Bytes;
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;

/// Family that `Text` uses unless `.font(..)` says otherwise.
pub(crate) const TEXT_FAMILY: &str = "New Computer Modern";
/// Family that `Tex` uses for the equation unless `.font(..)` says otherwise.
pub(crate) const MATH_FAMILY: &str = "New Computer Modern Math";

/// A set of fonts with the book Typst selects from.
pub(crate) struct FontSet {
    pub(crate) book: LazyHash<FontBook>,
    /// Bundled fonts, indices `0..bundled.len()` in the book.
    bundled: &'static [Font],
    /// System faces, indices after the bundled ones; loaded on first use.
    system: Vec<SystemFace>,
}

struct SystemFace {
    id: fontdb::ID,
    font: OnceLock<Option<Font>>,
}

impl FontSet {
    /// The font at book index `index`, loading a system face on first use.
    pub(crate) fn font(&self, index: usize) -> Option<Font> {
        if let Some(f) = self.bundled.get(index) {
            return Some(f.clone());
        }
        let face = self.system.get(index - self.bundled.len())?;
        face.font
            .get_or_init(|| {
                system_db()
                    .with_face_data(face.id, |data, i| Font::new(Bytes::new(data.to_vec()), i))?
            })
            .clone()
    }
}

fn bundled_fonts() -> &'static [Font] {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect()
    })
}

/// Only the fonts bundled with `typst-assets`. Never touches the disk.
pub(crate) fn bundled() -> &'static FontSet {
    static SET: OnceLock<FontSet> = OnceLock::new();
    SET.get_or_init(|| {
        let bundled = bundled_fonts();
        FontSet {
            book: LazyHash::new(FontBook::from_fonts(bundled)),
            bundled,
            system: Vec::new(),
        }
    })
}

/// The bundled fonts followed by every system font. Scans the system the
/// first time it is called.
pub(crate) fn with_system() -> &'static FontSet {
    static SET: OnceLock<FontSet> = OnceLock::new();
    SET.get_or_init(|| {
        let bundled = bundled_fonts();
        let mut book = FontBook::from_fonts(bundled);
        let db = system_db();
        let mut system = Vec::new();
        for face in db.faces() {
            let info = db.with_face_data(face.id, FontInfo::new);
            if let Some(Some(info)) = info {
                book.push(info);
                system.push(SystemFace {
                    id: face.id,
                    font: OnceLock::new(),
                });
            }
        }
        FontSet {
            book: LazyHash::new(book),
            bundled,
            system,
        }
    })
}

fn system_db() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// The smallest set that has `family`: the bundled fonts, or the system ones
/// too if it is not bundled.
pub(crate) fn for_family(family: &str) -> Result<&'static FontSet, TextError> {
    if is_bundled(family) {
        return Ok(bundled());
    }
    let all = with_system();
    if has_family(&all.book, family) {
        Ok(all)
    } else {
        Err(TextError::UnknownFont(family.to_string()))
    }
}

/// Whether `family` is one of the bundled families (case-insensitive).
fn is_bundled(family: &str) -> bool {
    has_family(&bundled().book, family)
}

/// Whether `book` has a face of `family` (case-insensitive).
fn has_family(book: &FontBook, family: &str) -> bool {
    book.select_family(&family.to_lowercase()).next().is_some()
}
