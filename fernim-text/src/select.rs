//! Selection of pieces from a handle: by text, by source range and by index.

use crate::frame::PieceLayout;
use crate::item::{Tex, Text};
use crate::typing::Caret;
use fernim_core::item::{VItem, Visual};
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use std::ops::Range;

mod sealed {
    use crate::frame::PieceLayout;
    use crate::typing::Caret;
    use std::ops::Range;

    /// Queries a compiled item answers; only `Tex` and `Text` implement it.
    pub trait Sealed {
        /// The user's source.
        fn source_text(&self) -> &str;
        /// Number of pieces.
        fn count(&self) -> usize;
        /// Pieces of each non-empty occurrence of `pattern`.
        fn groups(&self, pattern: &str) -> Vec<Vec<usize>>;
        /// Byte range of each non-empty occurrence of `pattern`.
        fn occurrences(&self, pattern: &str) -> Vec<Range<usize>>;
        /// Pieces whose range lies inside `range`.
        fn within(&self, range: Range<usize>) -> Vec<usize>;
        /// Source range of piece `i`, if it has one.
        fn range_of(&self, i: usize) -> Option<Range<usize>>;
        /// Piece `i` as it was typeset.
        fn layout_of(&self, i: usize) -> PieceLayout;
        /// Where the cursor is after each piece.
        fn carets(&self) -> Vec<Caret>;
        /// An error unless the root still has one child per piece.
        fn children_match(&self) -> Result<(), String>;
        /// [`children_match`](Self::children_match) as a panic.
        #[track_caller]
        fn check_children(&self) {
            if let Err(message) = self.children_match() {
                panic!("fernim: {message}");
            }
        }
    }

    /// Only handles to items with pieces implement the selection trait.
    pub trait SealedHandle {}
}

/// An item made of pieces with source ranges: [`Tex`] or [`Text`].
///
/// This trait is sealed; it only exists to let [`TextHandleExt`] and the text
/// animations accept both.
pub trait HasPieces: sealed::Sealed + Visual {}

macro_rules! has_pieces {
    ($ty:ident) => {
        impl sealed::Sealed for $ty {
            fn source_text(&self) -> &str {
                self.source()
            }
            fn count(&self) -> usize {
                self.piece_count()
            }
            fn groups(&self, pattern: &str) -> Vec<Vec<usize>> {
                self.typeset().match_groups(pattern)
            }
            fn occurrences(&self, pattern: &str) -> Vec<Range<usize>> {
                self.typeset().match_ranges(pattern)
            }
            fn within(&self, range: Range<usize>) -> Vec<usize> {
                self.pieces_in(range)
            }
            fn range_of(&self, i: usize) -> Option<Range<usize>> {
                self.piece_range(i)
            }
            fn layout_of(&self, i: usize) -> PieceLayout {
                self.typeset().layout[i]
            }
            fn carets(&self) -> Vec<Caret> {
                self.find_carets()
            }
            fn children_match(&self) -> Result<(), String> {
                self.typeset().children_match()
            }
        }
        impl HasPieces for $ty {}
    };
}

has_pieces!(Tex);
has_pieces!(Text);

/// Selecting pieces of a [`Tex`] or [`Text`] from its handle.
///
/// A piece belongs to an occurrence of a pattern if its source range lies
/// inside it; occurrences that contain no piece are skipped. Every method
/// returns a [`Target`] for a group made by
/// [`Handle::parts`](fernim_core::timeline::Handle::parts), so two selections that
/// share no piece can be animated at the same time, and overlapping ones give
/// the core's usual overlap error.
///
/// A selection is looked up each time it is used, against the state the item
/// has then; one used in a `play` is looked up when the `play` begins (see
/// [`Target`]). [`Scene::resolve`](fernim_core::scene::Scene::resolve) turns
/// it into a handle, which `Scene::get` needs. After
/// [`Scene::set`](fernim_core::scene::Scene::set) gives the item a new source,
/// a selection goes by the new source.
///
/// # After a `Transform`
///
/// A `Transform` changes the drawing but not the source, so a later selection
/// still goes by the old text: once `a + b` has turned into `b + a`,
/// `select("a")` gives the `b`. If the number of pieces changed, using a
/// selection panics. Calling `Scene::resolve` before the `Transform` does not
/// help: a handle keeps positions, not symbols. To follow the symbols, use
/// `ReplacementTransform` or
/// [`TransformMatchingStrings`](struct@crate::TransformMatchingStrings) and select on
/// the target item.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Tex, TextHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let f = sc.add(Tex("x^2 + x"));
/// sc.play(f.select("x").anim().color(RED));
/// assert_eq!(sc.get(f).root().children[0].fill.paint.color(), RED);
/// assert!(sc.try_resolve(f.select("y")).is_none());
/// ```
///
/// # Writing a formula in parts
///
/// `Write` on one selection of a hidden formula shows the rest of it at once.
/// To write it in parts, remove the rest first:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Tex, TextHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let f = sc.add_hidden(Tex("a = b"));
/// let (a, rest) = (f.select("a"), f.select("= b"));
/// sc.remove(&rest);
/// sc.play(Write(a));    // only the `a` is on screen
/// sc.play(Write(rest));
/// ```
pub trait TextHandleExt: Copy + sealed::SealedHandle {
    /// Every occurrence of `pattern`.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if nothing is selected,
    /// quoting the pattern and the source, or if children of the item's root
    /// were added or removed.
    fn select(self, pattern: &str) -> Target<VItem>;

    /// The `n`th (from 0) occurrence of `pattern` that contains a piece.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if there are not that
    /// many such occurrences, or as [`select`](Self::select) does.
    fn select_nth(self, pattern: &str, n: usize) -> Target<VItem>;

    /// The pieces whose source range lies inside `range` (bytes of the
    /// source).
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if no piece does, or if
    /// children of the item's root were added or removed.
    fn select_range(self, range: Range<usize>) -> Target<VItem>;

    /// The pieces with these indices, whether or not they have a source
    /// range.
    ///
    /// # Panics
    ///
    /// This method does not. Using the target panics if `range` is empty or
    /// reaches past the last piece, or if children of the item's root were
    /// added or removed.
    fn glyphs(self, range: Range<usize>) -> Target<VItem>;
}

/// The message for a pattern that selects nothing.
fn no_match_message(pattern: &str, source: &str) -> String {
    format!("no piece matches {pattern:?} in source {source:?}")
}

/// The panic of a pattern that selects nothing.
pub(crate) fn no_match(pattern: &str, source: &str) -> ! {
    panic!("fernim: {}", no_match_message(pattern, source));
}

/// A target for the pieces of `h` that `find` picks.
fn lookup<T: HasPieces>(h: Handle<T>, pick: Pick) -> Target<VItem> {
    #[cfg(feature = "files")]
    let (how, what) = pick.said();
    let target = Target::new(move |sc| {
        let item = sc.get(h);
        item.children_match()?;
        let paths: Vec<[usize; 1]> = pick.find(item)?.into_iter().map(|i| [i]).collect();
        let refs: Vec<&[usize]> = paths.iter().map(|p| p.as_slice()).collect();
        sc.try_resolve(h.parts(&refs)).ok_or_else(|| {
            "the selected pieces are not in the item's recorded state; an updater may be \
             showing other pieces"
                .into()
        })
    });
    #[cfg(feature = "files")]
    let target = target.said(h, how, what);
    target
}

fn flatten(groups: Vec<Vec<usize>>) -> Vec<usize> {
    let mut out = Vec::new();
    for i in groups.into_iter().flatten() {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

impl<T: HasPieces> sealed::SealedHandle for Handle<T> {}

/// The pieces that each way of picking them gives, or why there are none.
#[derive(Clone, Debug)]
enum Pick {
    Pattern(String),
    Nth(String, usize),
    Source(Range<usize>),
    Glyphs(Range<usize>),
}

impl Pick {
    fn find(&self, item: &impl HasPieces) -> Result<Vec<usize>, String> {
        match self {
            Self::Pattern(pattern) => {
                let pieces = flatten(item.groups(pattern));
                if pieces.is_empty() {
                    return Err(no_match_message(pattern, item.source_text()));
                }
                Ok(pieces)
            }
            Self::Nth(pattern, n) => {
                let mut groups = item.groups(pattern);
                if *n >= groups.len() {
                    return Err(format!(
                        "occurrence {n} of {pattern:?} requested, but source {:?} has only {} \
                     occurrence(s) that contain a piece",
                        item.source_text(),
                        groups.len()
                    ));
                }
                Ok(groups.swap_remove(*n))
            }
            Self::Source(range) => {
                let pieces = item.within(range.clone());
                if pieces.is_empty() {
                    return Err(format!(
                        "no piece lies inside bytes {range:?} of source {:?}",
                        item.source_text()
                    ));
                }
                Ok(pieces)
            }
            Self::Glyphs(range) => {
                let count = item.count();
                if range.start >= range.end || range.end > count {
                    return Err(format!(
                        "piece indices {range:?} are empty or out of bounds; the item has {count} \
                     pieces"
                    ));
                }
                Ok(range.clone().collect())
            }
        }
    }

    /// How it is in a file.
    #[cfg(feature = "files")]
    fn said(&self) -> (&'static str, fernim_core::file::Value) {
        use fernim_core::file::json;
        match self {
            Self::Pattern(pattern) => ("select", json!(pattern)),
            Self::Nth(pattern, n) => ("select_nth", json!([pattern, n])),
            Self::Source(r) => ("select_range", json!([r.start, r.end])),
            Self::Glyphs(r) => ("glyphs", json!([r.start, r.end])),
        }
    }
}

/// The pieces that a file picks in the way `how`.
#[cfg(feature = "files")]
pub(crate) fn pieces(
    item: &impl HasPieces,
    how: &str,
    what: &fernim_core::file::Value,
) -> Result<Vec<Vec<usize>>, String> {
    use fernim_core::file::args;
    let range = |(start, end): (usize, usize)| start..end;
    let pick = match how {
        "select" => Pick::Pattern(args(how, what)?),
        "select_nth" => {
            let (pattern, n) = args(how, what)?;
            Pick::Nth(pattern, n)
        }
        "select_range" => Pick::Source(range(args(how, what)?)),
        "glyphs" => Pick::Glyphs(range(args(how, what)?)),
        _ => return Err(format!("the pieces of a text are not picked with `{how}`")),
    };
    item.children_match()?;
    Ok(pick.find(item)?.into_iter().map(|i| vec![i]).collect())
}

impl<T: HasPieces> TextHandleExt for Handle<T> {
    fn select(self, pattern: &str) -> Target<VItem> {
        lookup(self, Pick::Pattern(pattern.to_string()))
    }

    fn select_nth(self, pattern: &str, n: usize) -> Target<VItem> {
        lookup(self, Pick::Nth(pattern.to_string(), n))
    }

    fn select_range(self, range: Range<usize>) -> Target<VItem> {
        lookup(self, Pick::Source(range))
    }

    fn glyphs(self, range: Range<usize>) -> Target<VItem> {
        lookup(self, Pick::Glyphs(range))
    }
}
