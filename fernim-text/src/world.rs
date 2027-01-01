//! The Typst [`World`]: one main source, the fonts, and nothing else.
//!
//! There are no files and no packages: `#import "@preview/..."`, `#image(..)`
//! and `#read(..)` fail with a compile error. Nothing touches the network.

use crate::fonts::FontSet;
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult, PackageError};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

pub(crate) struct TextWorld {
    main: Source,
    fonts: &'static FontSet,
}

impl TextWorld {
    pub(crate) fn new(text: String, fonts: &'static FontSet) -> Self {
        Self {
            main: Source::detached(text),
            fonts,
        }
    }

    pub(crate) fn main_source(&self) -> &Source {
        &self.main
    }
}

fn library() -> &'static LazyHash<Library> {
    static LIB: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIB.get_or_init(|| LazyHash::new(Library::default()))
}

impl World for TextWorld {
    fn library(&self) -> &LazyHash<Library> {
        library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(no_file(id))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(no_file(id))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// The error for every file other than the main source.
fn no_file(id: FileId) -> FileError {
    match id.get().root() {
        VirtualRoot::Package(spec) => FileError::Package(PackageError::NotFound(spec.clone())),
        VirtualRoot::Project => FileError::AccessDenied,
    }
}
