//! [`Tex`] and [`Text`]: builders that are also scene items.

use crate::compile::{self, Align, Mode, Options, Typeset};
use crate::error::TextError;
use crate::reword::{Colors, Look, Seen};
use crate::typing::Caret;
use fernim_core::item::{Item, Paint, Placement, RenderList, Stroke, VItem, Visual};
use fernim_core::math::color::Color;
use fernim_core::scene::FrameRect;
use glam::Vec3;
use std::ops::Range;
use std::sync::OnceLock;

/// The options plus the compiled result, computed on first use.
///
/// Each item owns its own cell; nothing is shared between items except the
/// process-wide compile cache.
#[derive(Clone, Debug)]
struct Lazy {
    opts: Options,
    /// Color overrides, applied to every fresh build. Not part of `opts`,
    /// which is the cache key: the cached tree is never recolored.
    t2c: Vec<(String, Color)>,
    /// The backdrop of every piece, applied like `t2c`.
    backdrop: Option<Stroke>,
    /// The placement of the drawing, if an option has dropped it.
    placement: Option<Placement>,
    /// The other edits of the drawing, if an option has dropped it.
    kept: Option<Kept>,
    /// What was done to the text before it was [reworded](Text::reworded), with its gradients
    /// measured from the start of the first line.
    look: Look,
    built: OnceLock<Typeset>,
}

/// Where a text was and what it looked like when an option dropped its drawing.
#[derive(Clone, Debug)]
struct Kept {
    /// Where it was. Its center is the origin of a new drawing, so that is what stays in place.
    seen: Seen,
    /// With its gradients measured from the center.
    look: Look,
    pivot: Option<Vec3>,
    pull: f32,
    z_index: i32,
    marks: Vec<Vec3>,
}

impl Lazy {
    fn new(mode: Mode, src: String) -> Self {
        Self {
            opts: Options::new(mode, src),
            t2c: Vec::new(),
            backdrop: None,
            placement: None,
            kept: None,
            look: Look::default(),
            built: OnceLock::new(),
        }
    }

    /// Changes an option, dropping any earlier compiled result. The next build has again the
    /// `t2c` pairs and the backdrop, and what was done to the whole text: where it was
    /// taken, turned and scaled, and how it was painted.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        self.drop_built();
        let size = self.opts.font_size();
        f(&mut self.opts);
        if let Some(kept) = &mut self.kept {
            let factor = self.opts.font_size() / size;
            if factor.is_finite() && factor != 1.0 {
                kept.look = kept.look.scaled(factor);
            }
        }
        self
    }

    /// [`with`](Self::with) for the color of the text, which wins over how it was painted.
    fn with_color(self, color: Color) -> Self {
        let pairs = self.t2c.clone();
        let mut out = self.with(|o| o.set_color(color));
        out.t2c = pairs;
        if let Some(kept) = &mut out.kept {
            kept.look.paint = None;
        }
        out
    }

    fn drop_built(&mut self) {
        if let Some(t) = self.built.take() {
            self.keep(&t.root);
        }
        self.look = Look::default();
    }

    /// Notes what was done to the drawing `root` since it was built.
    fn keep(&mut self, root: &VItem) {
        self.placement = root.placement;
        let set = as_set(&self.opts);
        let mut as_built = set.clone();
        self.dress(&mut as_built);
        if as_built.root == *root {
            return; // and what was kept before stays
        }
        let seen = Seen::new(&set, None, root);
        let colors = Colors {
            base: self.opts.color(),
            pairs: &self.t2c,
        };
        let last = self.kept.as_ref().map_or(&self.look, |kept| &kept.look);
        let (look, is_over_pairs) = Look::new(&set, colors, &last.in_scene(&seen), &seen, root);
        self.kept = Some(Kept {
            look: look.in_text(&seen),
            seen,
            pivot: root.pivot,
            pull: root.center_pull(),
            z_index: root.z_index,
            marks: root.marks.clone(),
        });
        if is_over_pairs {
            self.t2c.clear();
        }
    }

    fn try_build(self) -> Result<Self, TextError> {
        if self.built.get().is_none() {
            let mut t = compile::typeset(&self.opts)?;
            self.dress(&mut t);
            let _ = self.built.set(t);
        }
        Ok(self)
    }

    fn try_build_uncached(mut self) -> Result<Self, TextError> {
        self.drop_built();
        let mut t = compile::typeset_uncached(&self.opts)?;
        self.dress(&mut t);
        Ok(Self {
            built: OnceLock::from(t),
            ..self
        })
    }

    /// Applies to a fresh build what is not part of `opts`.
    #[track_caller]
    fn dress(&self, t: &mut Typeset) {
        let Some(kept) = &self.kept else {
            apply_t2c(t, &self.t2c);
            return self.back_and_place(t);
        };
        t.root
            .put_on_plane(kept.seen.map.axes(), kept.pull, kept.z_index);
        let look = kept.look.in_scene(&kept.seen);
        let colors = Colors {
            base: self.opts.color(),
            pairs: &self.t2c,
        };
        look.give(t, colors);
        self.back_and_place(t);
        look.give_backdrop(t);
        t.root.pivot = kept.pivot;
        if t.root.children.is_empty() {
            t.root.marks.clone_from(&kept.marks);
        }
    }

    fn back_and_place(&self, t: &mut Typeset) {
        if let Some(b) = &self.backdrop {
            t.root.backdrop(b.paint.clone(), b.width);
        }
        t.root.place(self.placement);
    }

    #[track_caller]
    fn get(&self) -> &Typeset {
        if let Some(t) = self.built.get() {
            return t;
        }
        // not in a closure, which would not say who asks for it
        let mut t = as_set(&self.opts);
        self.dress(&mut t);
        self.built.get_or_init(|| t)
    }

    /// Records color pairs; if already built, recolors in place so edits
    /// made to the tree survive.
    #[track_caller]
    fn add_t2c(&mut self, pairs: Vec<(String, Color)>) {
        if let Some(t) = self.built.get_mut() {
            apply_t2c(t, &pairs);
        }
        self.t2c.extend(pairs);
    }

    /// Records the backdrop; if already built, sets it in place.
    fn set_backdrop(&mut self, paint: Paint, width: f32) {
        if let Some(t) = self.built.get_mut() {
            t.root.backdrop(paint.clone(), width);
        }
        self.backdrop = Some(Stroke::new(paint, width));
        self.look.backdrop = None;
        if let Some(kept) = &mut self.kept {
            kept.look.backdrop = None;
        }
    }

    #[cfg(feature = "files")]
    fn common(&self) -> crate::saved::Common<'_> {
        crate::saved::Common {
            opts: &self.opts,
            t2c: &self.t2c,
            backdrop: &self.backdrop,
        }
    }

    /// Where the cursor is after each piece: in its line, a bit higher and lower than a capital.
    fn carets(&self) -> Vec<Caret> {
        let set = as_set(&self.opts);
        let lines = lines(&self.opts, &set);
        let capital = as_set(&self.opts.capital()).root.height();
        let root = &self.get().root;
        let seen = Seen::new(&set, lines.first().copied(), root);
        let at = |x: f32, low: f32, high: f32| Caret {
            ends: [low, high].map(|y| seen.at(Vec3::new(x + 0.2 * capital, y, 0.0))),
            half: seen.at(Vec3::X * 0.05 * capital) - seen.at(Vec3::ZERO),
        };
        if !seen.is_own {
            // something else since a `Transform`: as high as all of it
            let boxes = root
                .own_children()
                .iter()
                .map(|v| v.bounding_box().unwrap_or_default());
            let boxes: Vec<_> = boxes.collect();
            let (low, high) = root.bounding_box().unwrap_or_default();
            let half = Vec3::X * 0.03 * (high.y - low.y);
            let caret = |(_, b): &(Vec3, Vec3)| Caret {
                ends: [low.y, high.y].map(|y| Vec3::new(b.x, y, b.z) + half * 3.0),
                half,
            };
            return boxes.iter().map(caret).collect();
        }
        let line_of = |middle: f32| {
            let away = |line: &Vec3| (line.y + 0.5 * capital - middle).abs();
            let line = lines.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
            line.map_or(0.0, |p| p.y)
        };
        let pieces = set.root.children.iter();
        pieces
            .map(|piece| {
                let (a, b) = piece.bounding_box().unwrap_or_default();
                let line = line_of((a.y + b.y) * 0.5);
                at(b.x, line - 0.3 * capital, line + 1.2 * capital)
            })
            .collect()
    }

    #[track_caller]
    fn get_mut(&mut self) -> &mut Typeset {
        self.get();
        self.built.get_mut().expect("just built")
    }
}

/// What `opts` compile to, without what is not part of them and what is done to it later.
#[track_caller]
fn as_set(opts: &Options) -> Typeset {
    match compile::typeset(opts) {
        Ok(set) => set,
        Err(e) => panic!("{e}"),
    }
}

/// The baselines of the text `set`, which `opts` compile to.
#[track_caller]
fn lines(opts: &Options, set: &Typeset) -> Vec<Vec3> {
    match compile::baselines(opts, set) {
        Ok(points) => points,
        Err(e) => panic!("{e}"),
    }
}

impl Typeset {
    pub(crate) fn pieces_for(&self, pattern: &str) -> Vec<usize> {
        self.match_groups(pattern).into_iter().flatten().collect()
    }

    /// The pieces of each occurrence of `pattern`, skipping occurrences that
    /// contain no piece.
    pub(crate) fn match_groups(&self, pattern: &str) -> Vec<Vec<usize>> {
        self.match_ranges(pattern)
            .into_iter()
            .map(|r| self.pieces_in(r))
            .collect()
    }

    /// The byte range of each occurrence of `pattern` that contains a piece.
    pub(crate) fn match_ranges(&self, pattern: &str) -> Vec<Range<usize>> {
        if pattern.is_empty() {
            return Vec::new();
        }
        self.source
            .match_indices(pattern)
            .map(|(start, m)| start..start + m.len())
            .filter(|r| !self.pieces_in(r.clone()).is_empty())
            .collect()
    }

    /// Panics unless the root still has one child per piece. Everything that
    /// looks pieces up by their position among the children calls this first.
    #[track_caller]
    pub(crate) fn check_children(&self) {
        if let Err(message) = self.children_match() {
            panic!("fernim: {message}");
        }
    }

    /// [`Typeset::check_children`] with the message as an error.
    pub(crate) fn children_match(&self) -> Result<(), String> {
        let (children, pieces) = (self.root.own_children().len(), self.ranges.len());
        if children == pieces {
            return Ok(());
        }
        Err(format!(
            "the item has {children} children but {pieces} pieces; children of a Tex/Text root \
             must not be added or removed, or replaced by a Transform, if its pieces are to be \
             selected, recolored (t2c) or matched"
        ))
    }

    fn pieces_in(&self, range: Range<usize>) -> Vec<usize> {
        self.ranges
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.as_ref()
                    .is_some_and(|r| range.start <= r.start && r.end <= range.end)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Applies color pairs in order; later pairs win.
///
/// # Panics
///
/// If there are pairs and the root no longer has one child per piece.
#[track_caller]
pub(crate) fn apply_t2c(t: &mut Typeset, pairs: &[(String, Color)]) {
    if pairs.is_empty() {
        return;
    }
    t.check_children();
    for (pattern, color) in pairs {
        for i in t.pieces_for(pattern) {
            recolor(&mut t.root.own_children_mut()[i], *color);
        }
    }
}

/// Sets `color` on the fill and stroke of `v` and its descendants, wherever
/// each is present. "Present" means opacity or width above zero, whatever the
/// alpha of the current color.
fn recolor(v: &mut VItem, color: Color) {
    if !v.points.is_empty() && v.fill.opacity > 0.0 {
        v.fill.paint = color.into();
    }
    if v.stroke.width > 0.0 {
        v.stroke.paint = color.into();
    }
    for c in &mut v.children {
        recolor(c, color);
    }
}

/// Methods shared by `Tex` and `Text`, written once.
macro_rules! common {
    ($ty:ident, $data:ident) => {
        impl $ty {
            /// Font size in Typst points (default 48). One point is 1/80 of
            /// a world unit, so at 48 an em is 0.6 units.
            ///
            /// Like the other options, it can go after what places the item or
            /// paints it as a whole, and that stays: its center does not move. To be
            /// against an edge with its new size, it goes before `to_edge`. What was
            /// done to only some pieces is lost.
            pub fn font_size(self, size: f32) -> Self {
                Self(self.0.with(|o| o.set_font_size(size)))
            }

            /// Default fill color (white by default). Colors set inside
            /// the source, such as `#text(red)[..]`, win over it.
            #[track_caller]
            pub fn color(self, color: impl fernim_core::item::IntoColor) -> Self {
                let color = fernim_core::item::IntoColor::into_color(color);
                Self(self.0.with_color(color))
            }

            /// Compiles now and returns the error instead of panicking later.
            ///
            /// Typst runs once per distinct source and options in the
            /// process; building the same thing again is a cache hit.
            pub fn try_build(self) -> Result<Self, TextError> {
                self.0.try_build().map(Self)
            }

            /// Like [`try_build`](Self::try_build), but always runs Typst and
            /// leaves the cache alone. For determinism tests.
            #[doc(hidden)]
            pub fn try_build_uncached(self) -> Result<Self, TextError> {
                self.0.try_build_uncached().map(Self)
            }

            /// The user's source, exactly as given (without the `$` wrapper
            /// or fernim's preamble). Piece ranges index into it.
            pub fn source(&self) -> &str {
                &self.0.opts.src
            }

            /// Number of pieces: the children of the root, one per glyph
            /// or shape, in source order.
            pub fn piece_count(&self) -> usize {
                self.0.get().ranges.len()
            }

            /// Byte range in [`source`](Self::source) of piece `i`, or `None`
            /// if Typst gave it no source location (or `i` is out of range).
            pub fn piece_range(&self, i: usize) -> Option<Range<usize>> {
                self.0.get().ranges.get(i).cloned().flatten()
            }

            /// Pieces selected by every occurrence of `pattern` in the source.
            ///
            /// Occurrences are found left to right without overlapping, as
            /// [`str::match_indices`] does. A piece belongs to an occurrence
            /// if its range lies inside it. Occurrences that contain no
            /// piece select nothing. The result is in occurrence order, then
            /// piece order; it is empty if nothing matched.
            pub fn pieces_for(&self, pattern: &str) -> Vec<usize> {
                self.0.get().pieces_for(pattern)
            }

            /// Pieces whose source range lies inside `range` (bytes of the
            /// source), in piece order.
            pub fn pieces_in(&self, range: Range<usize>) -> Vec<usize> {
                self.0.get().pieces_in(range)
            }

            /// Recolors the pieces selected by each pattern.
            ///
            /// Patterns select pieces as [`pieces_for`](Self::pieces_for)
            /// does. A selected piece gets the color in its fill and, if it
            /// has a stroke, its stroke. The color's alpha replaces the
            /// piece's own alpha; the fill opacity is left alone. This wins
            /// over colors set inside the source and over
            /// [`color`](Self::color). Later pairs win over earlier ones, and
            /// a pattern that selects nothing is ignored.
            ///
            /// The pairs are remembered and applied whenever the item is
            /// compiled, so they survive later builder calls such as
            /// `font_size`. Nothing compiles here: a Typst error shows up
            /// at the first use, as usual.
            ///
            /// # Panics
            ///
            /// If the item is already compiled and children of its root were
            /// added or removed since: the pieces can no longer be told apart.
            #[track_caller]
            pub fn t2c<'a>(mut self, pairs: impl IntoIterator<Item = (&'a str, Color)>) -> Self {
                self.0
                    .add_t2c(pairs.into_iter().map(|(p, c)| (p.to_string(), c)).collect());
                self
            }

            /// Puts an outline of this paint and width behind all the pieces, to
            /// read them over a drawing: see
            /// [`VItem::backdrop`](VItem#structfield.backdrop). Like
            /// [`t2c`](Self::t2c), it survives later builder calls.
            ///
            /// ```
            /// use fernim_core::prelude::*;
            /// use fernim_text::Text;
            ///
            /// let t = Text("sin x").backdrop(BLACK, 12.0);
            /// let behind = Some(Stroke::new(BLACK, 12.0));
            /// assert!(t.root().children.iter().all(|c| c.backdrop == behind));
            /// ```
            #[track_caller]
            pub fn backdrop(
                mut self,
                paint: impl fernim_core::item::IntoPaint,
                width: f32,
            ) -> Self {
                self.0
                    .set_backdrop(fernim_core::item::IntoPaint::into_paint(paint), width);
                self
            }

            /// Where the cursor is after each piece.
            pub(crate) fn find_carets(&self) -> Vec<Caret> {
                self.0.carets()
            }

            /// The compiled result, for the selection traits.
            pub(crate) fn typeset(&self) -> &Typeset {
                self.0.get()
            }
        }

        impl Item for $ty {
            fn place_in(&mut self, frame: FrameRect) {
                self.place_root_in(frame);
            }

            fn render(&self, out: &mut RenderList) {
                out.push(&self.0.get().root);
            }

            #[cfg(feature = "files")]
            fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
                self.describe()
            }

            #[cfg(feature = "files")]
            fn drawn(&self) -> Option<&VItem> {
                Some(self.root())
            }

            #[cfg(feature = "files")]
            fn pieces(
                &self,
                how: &str,
                what: &fernim_core::file::Value,
            ) -> Result<Vec<Vec<usize>>, String> {
                crate::select::pieces(self, how, what)
            }
        }

        impl Visual for $ty {
            #[cfg(feature = "files")]
            fn describe(
                &self,
            ) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
                crate::saved::describe(&crate::saved::$data::of(&self.0.common()), self)
            }

            #[track_caller]
            fn root(&self) -> &VItem {
                &self.0.get().root
            }
            #[track_caller]
            fn root_mut(&mut self) -> &mut VItem {
                &mut self.0.get_mut().root
            }
        }

        impl From<$ty> for VItem {
            fn from(t: $ty) -> VItem {
                let mut lazy = t.0;
                lazy.get();
                #[allow(unused_mut)]
                let mut root = lazy.built.take().expect("just built").root;
                #[cfg(feature = "files")]
                {
                    let data = crate::saved::$data::of(&lazy.common());
                    fernim_core::file::remember_before(&mut root, data);
                }
                root
            }
        }
    };
}

/// A formula in Typst math syntax.
///
/// [`Tex::new`] typesets a display (block) equation, `$ src $`, and
/// [`Tex::inline`] an inline one, `$src$`: inline math has smaller limits
/// and fractions. The source is compiled on first use (or by
/// [`try_build`](Tex::try_build)); a Typst error then panics with the
/// formatted diagnostic.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::Tex;
///
/// let f = Tex("e^(i pi) + 1 = 0").color(YELLOW);
/// let pi = f.pieces_for("pi");
/// assert_eq!(pi.len(), 1);
/// assert_eq!(f.piece_range(pi[0]), Some(5..7));
/// assert!((f.root().center()).length() < 1e-3);
/// ```
#[derive(Clone, Debug)]
pub struct Tex(Lazy);

impl Tex {
    /// A display equation: `src` is compiled as `$ src $`.
    pub fn new(src: impl Into<String>) -> Self {
        Self(Lazy::new(Mode::Display, src.into()))
    }

    /// An inline equation: `src` is compiled as `$src$`. Start `src` with
    /// a non-space character, or Typst treats it as a display equation.
    pub fn inline(src: impl Into<String>) -> Self {
        Self(Lazy::new(Mode::Inline, src.into()))
    }

    /// [`Tex::new`] followed by [`try_build`](Tex::try_build).
    pub fn try_new(src: impl Into<String>) -> Result<Self, TextError> {
        Self::new(src).try_build()
    }

    /// Math font family (default "New Computer Modern Math"). It must be
    /// an OpenType math font; ordinary fonts lay out math poorly. A family
    /// that is not bundled is looked up among the system fonts; if it is not
    /// there either, building fails with [`TextError::UnknownFont`].
    pub fn font(self, family: &str) -> Self {
        let family = family.to_string();
        Self(self.0.with(|o| o.family = Some(family)))
    }
}

common!(Tex, TexData);

/// Text in Typst markup: `*bold*`, `_emph_`, `#text(red)[..]`, and any other
/// Typst code.
///
/// The source is compiled on first use (or by [`try_build`](Text::try_build));
/// a Typst error then panics with the formatted diagnostic. Inline math,
/// `$x^2$`, works inside it.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Align, Text};
///
/// let t = Text("Hello *world*").wrap(3.0).align(Align::Center);
/// assert_eq!(t.pieces_for("world").len(), 5);
/// assert!(t.root().width() <= 3.0);
/// ```
#[derive(Clone, Debug)]
pub struct Text(Lazy);

impl Text {
    /// Text from Typst markup.
    pub fn new(src: impl Into<String>) -> Self {
        Self(Lazy::new(Mode::Markup, src.into()))
    }

    /// [`Text::new`] followed by [`try_build`](Text::try_build).
    pub fn try_new(src: impl Into<String>) -> Result<Self, TextError> {
        Self::new(src).try_build()
    }

    /// Font family (default "New Computer Modern"). A family that is not
    /// bundled is looked up among the system fonts; if it is not there
    /// either, building fails with [`TextError::UnknownFont`].
    pub fn font(self, family: &str) -> Self {
        let family = family.to_string();
        Self(self.0.with(|o| o.family = Some(family)))
    }

    /// Wraps lines at `width` world units. Without it, lines break only
    /// where the source asks: a `\` at the end of a line, or a blank line
    /// between paragraphs.
    pub fn wrap(self, width: f32) -> Self {
        Self(self.0.with(|o| o.set_width(width)))
    }

    /// Horizontal alignment of the lines (default [`Align::Left`]).
    pub fn align(self, align: Align) -> Self {
        Self(self.0.with(|o| o.align = align))
    }

    /// A point on the baseline of each line, from top to bottom: at the left end of what is
    /// drawn in the line, in its middle or at its right end, as [`align`](Self::align)
    /// says. They go with the text when it is moved, turned or scaled.
    ///
    /// The baseline is what the letters stand on, so it does not depend on which ones there
    /// are, as the box of the text does:
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::Text;
    ///
    /// let mut t = Text("Page \\ two");
    /// let lines = t.baselines();
    /// assert_eq!(lines.len(), 2);
    /// assert!(lines[0].y > lines[1].y);
    /// assert!(t.root().bottom().y < lines[1].y + 1e-3);
    /// // the first line at the height of the origin
    /// t.root_mut().shift(DOWN * lines[0].y);
    /// assert!(t.baselines()[0].y.abs() < 1e-4);
    /// ```
    ///
    /// An equation in a block of its own, `$ x $`, counts as one line, and it stands where it
    /// would in a line of text: on the baseline of its first row, if it has several. The lines
    /// inside of a box do not count. A text with only shapes stands on its bottom, and one that
    /// draws nothing has no lines. With `#set par.line(numbering: none)` in the source, all
    /// its lines count as one, at the bottom. An equation in a block has no line of its own if a
    /// `show` rule of the source turns it into something else, or turns its `clip` off.
    ///
    /// If the points of the text are not its own any more, because of a `Transform` or
    /// because it was bent, they are those of a text with its center and its height.
    ///
    /// # Panics
    ///
    /// If the source does not compile, as every first use of the item. The lines are found by
    /// compiling it with `par.line.numbering` set and the blocks of the equations clipped, so a
    /// source that reads the first in a `context`, or asserts on the `clip` of a block, can fail
    /// here, or give the lines of another text. So it is in [`reworded`](Self::reworded).
    #[track_caller]
    pub fn baselines(&self) -> Vec<Vec3> {
        let set = as_set(&self.0.opts);
        let lines = lines(&self.0.opts, &set);
        let seen = Seen::new(&set, lines.first().copied(), self.root());
        lines.iter().map(|p| seen.at(*p)).collect()
    }

    /// The height of a capital letter in the font and size of the text, as it is seen: if
    /// the text is scaled, so is this. What the source changes, as in `#text(size: 9pt)[..]`,
    /// does not count.
    ///
    /// # Panics
    ///
    /// As [`baselines`](Self::baselines).
    #[track_caller]
    pub fn cap_height(&self) -> f32 {
        let capital = as_set(&self.0.opts.capital());
        let seen = Seen::new(&as_set(&self.0.opts), None, self.root());
        capital.root.height() * seen.map.y.length() as f32
    }

    /// The same text with other words: `src` in the font, size, width and alignment of this
    /// one, with its [`t2c`](Self::t2c), its backdrop and its placement. It is where this one
    /// is seen, turned and scaled like it, and its first [baseline](Self::baselines) starts
    /// at the same point.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::Text;
    ///
    /// let mut t = Text("Curve");
    /// t.root_mut().scale_about(0.5, ORIGIN).shift(UP).fill(RED, 1.0);
    /// let new = t.reworded("Page");
    /// assert_eq!(new.source(), "Page");
    /// assert!(new.baselines()[0].distance(t.baselines()[0]) < 1e-4);
    /// assert!((new.cap_height() - t.cap_height()).abs() < 1e-4);
    /// assert_eq!(new.root().children[0].fill.paint.color(), RED);
    /// ```
    ///
    /// The new letters have the colors of the options and of the pairs of `t2c`, or those
    /// that `src` gives them. If the text was given another color or a gradient as a whole,
    /// it takes the place of the color of the options, now and in later words, also if some
    /// words in between do not show it. If that was done over words that `t2c` selects, the
    /// pairs are gone. The opacity of the fill and the stroke last too. A stroke set over the
    /// words of a pair keeps its color, and the pair still fills them. What was done to only
    /// some letters is lost.
    ///
    /// A text that draws nothing has no place, so new words are centered at the origin. One
    /// that is empty because it was reworded remembers where it was. It has no box either, so
    /// place a text before emptying it: `move_to` would not take an empty one where it says.
    ///
    /// # Panics
    ///
    /// If `src` does not compile, or this text does not.
    #[track_caller]
    pub fn reworded(&self, src: impl Into<String>) -> Self {
        let (set, root) = (as_set(&self.0.opts), self.root());
        let start = lines(&self.0.opts, &set).first().copied();
        let seen = Seen::new(&set, start, root);
        let colors = Colors {
            base: self.0.opts.color(),
            pairs: &self.0.t2c,
        };
        let last = self.0.look.in_scene(&seen);
        let (look, is_over_pairs) = Look::new(&set, colors, &last, &seen, root);

        let mut lazy = Lazy {
            opts: self.0.opts.clone(),
            t2c: self.0.t2c.clone(),
            backdrop: self.0.backdrop.clone(),
            placement: root.placement,
            kept: None,
            look: look.in_text(&seen),
            built: OnceLock::new(),
        };
        lazy.opts.src = src.into();
        if let Some(Paint::Solid(color)) = look.paint {
            lazy.opts.set_color(color);
        }
        if is_over_pairs {
            lazy.t2c.clear();
        }

        let mut new = as_set(&lazy.opts);
        let starts = seen.start.zip(lines(&lazy.opts, &new).first().copied());
        let shift = starts.map_or(Vec3::ZERO, |(old, new)| old - new);
        new.root.map_points(&|p| seen.at(p + shift));
        if new.root.children.is_empty() {
            seen.mark(&mut new.root);
        }
        let colors = Colors {
            base: lazy.opts.color(),
            pairs: &lazy.t2c,
        };
        look.give(&mut new, colors);
        lazy.back_and_place(&mut new);
        look.give_backdrop(&mut new);
        (new.root.pivot, new.root.z_index) = (root.pivot, root.z_index);
        lazy.built = OnceLock::from(new);
        Self(lazy)
    }
}

common!(Text, TextData);
