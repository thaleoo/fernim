//! Text and formulas for fernim, typeset with [Typst](https://typst.app).
//!
//! Typst runs as a library inside the process: no external binaries, no
//! network, no files. The compiled layout is turned into a tree of
//! [`VItem`](fernim_core::item::VItem)s built from the real glyph outlines of
//! the font, and every piece remembers which bytes of your source produced
//! it, so parts of a formula can be picked by their text without declaring
//! anything up front.
//!
//! # `Text`, `Tex` and `Tex::inline`
//!
//! - [`Text::new`] reads its source as Typst *markup*: `*bold*`, `_emph_`,
//!   `#text(red)[..]`, `$x^2$` for inline math, `\` at the end of a line for
//!   a line break, and any Typst code (`#let`, `#set`, functions).
//! - [`Tex::new`] reads its source as Typst *math* and compiles it as a
//!   display equation, `$ src $`.
//! - [`Tex::inline`] compiles it as an inline equation, `$src$`: limits go to
//!   the side and fractions are smaller, as in running text.
//!
//! The math syntax is Typst's, not LaTeX's: `x^2`, `a_(i j)`, `a/b` or
//! `frac(a, b)`, `sqrt(x)`, `pi`, `sum_(i=0)^n`, `"text"` for upright text,
//! `mat(1, 2; 3, 4)`. See the
//! [Typst math reference](https://typst.app/docs/reference/math/).
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_text::{Tex, Text};
//!
//! let f = Tex("x^2 + x");
//! assert_eq!(f.pieces_for("x").len(), 2);      // both x, not the 2
//! let t = Text("Hello *world*").font_size(36.0);
//! assert_eq!(t.piece_count(), 10);             // spaces are not pieces
//! # let _ = (f.root(), t.root());
//! ```
//!
//! # Size, position and color
//!
//! One Typst point is 1/80 of a world unit and the default size is 48 pt,
//! so an em is 0.6 units: about 7.5 % of the 8-unit frame height. The item is
//! centered at the origin by the bounding box of its glyphs.
//!
//! [`color`](Tex::color) sets the default fill (white): it becomes
//! `#set text(fill: ..)` in front of your source, so colors set inside the
//! source win. Glyphs have no stroke.
//!
//! # Pieces
//!
//! The root has no points; its children are the *pieces*: one per glyph
//! with an outline (spaces are dropped), plus one per shape Typst draws (a
//! fraction line, the bar of a root, an underline). Lines and bars are
//! filled rectangles, so every piece colors the same way.
//!
//! Pieces are in **source order**: sorted by their source range (start,
//! then end), ties broken left to right. So `a/b + c` gives `a`, the line,
//! `b`, `+`, `c`, and wrapped text keeps each line before the next. A piece
//! whose range contains other pieces and that lies right of all of them
//! (the closing bracket of `mat(..)`) goes after them. A piece without a
//! range stays next to the piece Typst emitted just before it.
//!
//! Group clip paths (`box(clip: true)`) are ignored: clipped content is
//! drawn whole.
//!
//! # Selecting and recoloring
//!
//! [`TextHandleExt`] picks pieces from the handle of a `Tex` or `Text`:
//! `h.select("x")` picks every occurrence of `x`, `select_nth` one of them,
//! `select_range` a byte range of the source and `glyphs` a range of piece
//! indices. [`t2c`](Tex::t2c) recolors pieces by text when building.
//!
//! [`vgroup!`](fernim_core::vgroup) turns its items into plain
//! [`VItem`](fernim_core::item::VItem)s, so a grouped formula can no longer be
//! selected by text, nor a grouped [`DecimalNumber`](struct@DecimalNumber) given a value. Add them to
//! the scene on their own if you need that.
//!
//! # Animating text
//!
//! Every core animation works on text; `Write` is the usual way to bring it
//! in. Others need to know about pieces: [`AddTextLetterByLetter`](struct@AddTextLetterByLetter) shows
//! them one after another and [`RemoveTextLetterByLetter`](struct@RemoveTextLetterByLetter) takes them
//! away, with a cursor or without it, and [`TransformMatchingStrings`](struct@TransformMatchingStrings) turns a formula
//! into another while the symbols they share travel to their new place.
//!
//! # Other words in the same place
//!
//! [`Text::reworded`] gives a text with other words that looks like the one there is now,
//! wherever it has been moved, on the same baseline. [`Text::baselines`] and
//! [`Text::cap_height`] place a text by its lines and not by what hangs from its letters,
//! so "Curve" and "Page" are at the same height.
//!
//! # Numbers that change
//!
//! [`DecimalNumber`](struct@DecimalNumber) shows a number that can count, on its own
//! (`n.anim().value(10.0)`) or following a tracker from an updater. Use it
//! instead of a new `Text` per frame: it never runs Typst again.
//!
//! # Code
//!
//! [`Code`](struct@Code) is a block of code with the colors of its language.
//! [`CodeHandleExt`] has what can be done with it: typing it, pointing at some lines and
//! editing it.
//!
//! # Axes
//!
//! [`AxesTextExt`] gives [`Axes`](struct@fernim_core::coords::Axes) their numbers and
//! labels, `Axes().numbers().labels("x", "f(x)")`. [`Axes3DTextExt`] does so for
//! [`Axes3D`](struct@fernim_core::coords::Axes3D), [`NumberLineTextExt`] for a
//! [`NumberLine`](struct@fernim_core::coords::NumberLine), [`PolarPlaneTextExt`] for a
//! [`PolarPlane`](struct@fernim_core::coords::PolarPlane) and [`ComplexPlaneTextExt`] for a
//! [`ComplexPlane`](struct@fernim_core::coords::ComplexPlane).
//!
//! # Source ranges
//!
//! [`piece_range`](Tex::piece_range) is the byte range of your source that
//! produced a piece, without the `$` wrapper or fernim's preamble.
//! [`pieces_for`](Tex::pieces_for) selects the pieces whose range lies
//! *inside* an occurrence of a pattern. How fine the ranges are depends on
//! what Typst records:
//!
//! - **Markup** is exact per character: in `Hello` the `e` maps to its own
//!   byte. A ligature (`fi`) is one piece that covers both characters.
//!   Escapes and shorthands map to all of their source: in `a \* b -- c`,
//!   the `*` maps to `\*` and the en dash to `--`. Smart quotes map to the
//!   `"` they replace.
//! - **Math** is per syntax node. A one-letter variable is its own node.
//!   `pi` is one node, so the π glyph maps to `pi`; selecting `"i"` in
//!   `e^(i pi)` picks only the lone `i`, because the `i` of `pi` contains no
//!   piece. Numbers are split per character (`12` gives `1` and `2`), and so
//!   is quoted text (`"ab"` gives `a` and `b`).
//! - `^`, `_` and grouping parentheses draw nothing, so they have no piece.
//!   A fraction line or a root sign carries the range of the whole
//!   expression: in `a/b`, `"a"` selects only the `a`, while `"a/b"`
//!   selects `a`, the line and `b`.
//! - Named operators (`sin`, `lim`, `log`, `liminf`, `dif`, ...) map to
//!   their identifier, like `pi`, **only when that is unambiguous**:
//!   `"sin"` in `sin x + sin y` selects both sets of three letters. Typst
//!   gives these glyphs no location, so fernim pairs identifiers with drawn
//!   operator text, and only when the pairing cannot be wrong: a single
//!   occurrence, or several in the same plain row of the equation, with no
//!   `#let`, `#import` or other code use of the name and no `op("..")` or
//!   string showing the same text. Otherwise (operators in matrix cells, in
//!   sub- and superscripts, a shadowed name) the letters get no range and
//!   can still be reached by index. One residual case can give a wrong
//!   range: an operator identifier that is never drawn (an unused
//!   `#let f = $sin$`, or `#hide($sin$)`) while code computes the same
//!   operator text elsewhere (`op("s" + "in")`, `eval("$sin$")`); the drawn
//!   letters then get the range of the undrawn identifier.
//! - Other glyphs Typst builds itself have no range, such as the bars of
//!   `abs(x)` or the `"..."` of `op("..")`. They can still be reached by
//!   index.
//!
//! ```
//! use fernim_text::Tex;
//!
//! let f = Tex("x^12 + a/b + sin x");
//! assert_eq!(f.pieces_for("sin").len(), 3);
//! assert_eq!(f.pieces_for("1").len(), 1);
//! assert_eq!(f.pieces_for("a").len(), 1);
//! assert_eq!(f.pieces_for("a/b").len(), 3);
//! ```
//!
//! # Fonts
//!
//! Four families ship inside the binary (from `typst-assets`) and are
//! always available: "New Computer Modern" (the default for `Text`),
//! "New Computer Modern Math" (the default for `Tex`), "Libertinus Serif"
//! and "DejaVu Sans Mono". Asking for any other family, with `.font(..)` or
//! with `#set text(font: ..)` in the source, scans the system fonts once
//! per process. A family that exists nowhere is an error
//! ([`TextError::UnknownFont`]), not a silent fallback.
//!
//! # No network, no files
//!
//! The source is the only file. `#import "@preview/..."`, `#image(..)` and
//! `#read(..)` fail with a compile error; nothing is downloaded.
//!
//! # Errors
//!
//! A Typst error is a bug in the source, like a wrong path to a part, so
//! the normal path panics: the first use of the item (adding it to a scene,
//! a query, [`root`](fernim_core::item::Visual::root)) panics with Typst's
//! message, the `line:column` in *your* source, and the line with a `^`
//! under the problem. To get a [`Result`] instead, use
//! [`try_new`](Tex::try_new), or [`try_build`](Tex::try_build) after setting
//! options:
//!
//! ```
//! use fernim_text::{Text, TextError};
//!
//! let err = Text::try_new("#foo").unwrap_err();
//! assert!(err.to_string().contains("unknown variable: foo"));
//!
//! let err = Text("a").font("No Such Font").try_build().unwrap_err();
//! assert_eq!(err, TextError::UnknownFont("No Such Font".into()));
//! ```
//!
//! # Cache
//!
//! The last sources, with their options, are kept as they were compiled: building one of them
//! again clones the result. Builder methods
//! (`font_size`, `color`, ...) are meant for construction: calling one
//! discards the compiled tree, including edits made to it. Colors from
//! [`t2c`](Tex::t2c) and the [`backdrop`](Text::backdrop) are not part of the
//! cache key: they are applied to the item's own copy, and they survive builder
//! calls.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod anim;
mod axes;
mod bars;
mod code;
mod compile;
mod decimal;
mod error;
mod fonts;
mod frame;
mod item;
mod outline;
mod plane;
mod reword;
#[cfg(feature = "files")]
mod saved;
mod select;
mod short;
mod table;
mod typing;
mod world;

#[doc(hidden)]
pub use anim::MatchPlan;
pub use anim::TransformMatchingStrings;
pub use axes::{
    Axes3DTextExt, AxesTextExt, ComplexPlaneTextExt, NumberLineTextExt, PolarPlaneTextExt,
};
pub use bars::{BarChart, BarChartAnimExt, BarChartHandleExt, BarChartItem};
pub use code::{Code, CodeBlock, CodeEdit, CodeFocus, CodeHandleExt, CodeTheme, Lines, TypeIn};
pub use compile::{Align, compile_count};
pub use decimal::{DecimalAnimExt, DecimalNumber};
pub use error::TextError;
pub use item::{Tex, Text};
#[cfg(feature = "files")]
pub use saved::register;
pub use select::{HasPieces, TextHandleExt};
pub use short::{
    AddTextLetterByLetter, DecimalNumber, RemoveTextLetterByLetter, Tex, Text,
    TransformMatchingStrings,
};
pub use table::{Cell, Matrix, Table, TableHandleExt, TableItem};
pub use typing::{AddTextLetterByLetter, RemoveTextLetterByLetter};
