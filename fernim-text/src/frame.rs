//! Walking a compiled Typst frame: one piece per glyph or shape, each with
//! its range in the user's source, then the pieces in source order. And the
//! baseline of each line.

use crate::compile::{Align, PT_PER_UNIT};
use crate::outline::{self, PathBuilder};
use fernim_core::item::{FillRule, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::TRANSPARENT;
use fernim_core::scene::FRAME_HEIGHT;
use glam::Vec3;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use ttf_parser::OutlineBuilder;
use typst::foundations::{Content, Packed, StyleChain};
use typst::introspection::{Location, Tag};
use typst::layout::{Abs, Frame, FrameItem, GridCell, GroupItem, Point, Transform};
use typst::math::EquationElem;
use typst::model::{ParElem, ParLineMarker, TableCell};
use typst::pdf::{ArtifactElem, ArtifactKind, PdfMarkerTag};
use typst::syntax::{LinkedNode, Source, Span, SpanKind, SyntaxKind, ast};
use typst::text::{Glyph, TextItem};
use typst::visualize::{self, CurveItem, FixedStroke, Geometry, LineCap, Paint, Shape};

/// Baselines nearer than this, in world units, are the same line.
const SAME_LINE: f32 = 1e-3;

/// Output height in pixels that stroke widths are expressed against.
const STROKE_REF_PX: f32 = 1080.0;

/// A glyph or shape, with its range in the user's source.
pub(crate) struct Piece {
    item: VItem,
    range: Option<Range<usize>>,
    kind: PieceKind,
}

/// What [`walk`] finds in the pages.
pub(crate) struct Walked {
    pieces: Vec<Piece>,
    lines: Vec<TextLine>,
}

/// A line of text, or an equation in a block of its own.
struct TextLine {
    /// Its baseline.
    y: f32,
    /// Its pieces.
    pieces: Range<usize>,
}

/// An element that has started and has not ended.
struct Open {
    location: Location,
    /// Whether it is inside of a line.
    in_line: bool,
    is_equation: bool,
    /// The element, if it is an equation in a block of its own whose frame has not come yet.
    block: Option<Packed<EquationElem>>,
    has_whole_lines: bool,
}

/// What a piece is for Typst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    /// A glyph.
    Glyph,
    /// A shape without a fill, such as a fraction line, even if it is made into a
    /// filled rectangle here.
    Line,
    /// A shape with a fill that can be seen, such as the background of a box.
    Filled,
}

/// A piece as it was typeset, wherever the item is now. The bounds of all of them are in
/// the same coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceLayout {
    /// What it is.
    pub kind: PieceKind,
    /// Its bounding box.
    pub bounds: (Vec3, Vec3),
}

/// A 2D affine map in Typst's page space (pt, y down):
/// `(x, y) -> (a x + c y + e, b x + d y + f)`.
#[derive(Clone, Copy)]
struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn from_typst(t: Transform) -> Self {
        Self {
            a: t.sx.get(),
            b: t.ky.get(),
            c: t.kx.get(),
            d: t.sy.get(),
            e: t.tx.to_pt(),
            f: t.ty.to_pt(),
        }
    }

    /// `self ∘ other`: apply `other` first.
    fn then(self, other: Self) -> Self {
        Self {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    fn translated(self, p: Point) -> Self {
        self.then(Self {
            e: p.x.to_pt(),
            f: p.y.to_pt(),
            ..Self::IDENTITY
        })
    }

    /// Maps a page point (pt, y down) to world units (y up).
    fn world(self, x: f64, y: f64) -> Vec3 {
        let px = self.a * x + self.c * y + self.e;
        let py = self.b * x + self.d * y + self.f;
        Vec3::new(
            (px / f64::from(PT_PER_UNIT)) as f32,
            (-py / f64::from(PT_PER_UNIT)) as f32,
            0.0,
        )
    }

    /// How much the map scales lengths, for stroke widths.
    fn linear_scale(self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

/// Whether `group` is the number of a line, that Typst draws in the margin.
fn is_line_number(group: &GroupItem) -> bool {
    let is_number = |elem: &Content| {
        let artifact = elem.to_packed::<ArtifactElem>();
        artifact.is_some_and(|a| a.kind.get(StyleChain::default()) == ArtifactKind::LineNumber)
    };
    match group.frame.items().next() {
        Some((_, FrameItem::Tag(Tag::Start(elem, _)))) => is_number(elem),
        _ => false,
    }
}

/// Whether a line can not go on after the end of `elem`: a paragraph, a cell or the mark of an
/// item of a list. It can after that of any other, such as a word in bold.
fn has_whole_lines(elem: &Content) -> bool {
    elem.is::<ParElem>()
        || elem.is::<GridCell>()
        || elem.is::<TableCell>()
        || elem.is::<PdfMarkerTag>()
}

/// `elem`, if it is an equation in a block of its own.
fn block_equation(elem: &Content) -> Option<&Packed<EquationElem>> {
    let equation = elem.to_packed::<EquationElem>();
    equation.filter(|e| e.block.get(StyleChain::default()))
}

/// Whether `group` is a line that has a number.
fn is_line(group: &GroupItem) -> bool {
    let is_mark = |item: &FrameItem| match item {
        FrameItem::Tag(Tag::Start(elem, _)) => elem.is::<ParLineMarker>(),
        _ => false,
    };
    group.frame.items().any(|(_, item)| is_mark(item))
}

struct Walker<'a> {
    source: &'a Source,
    /// Byte range of the user's source inside the main source.
    user: Range<usize>,
    /// How many glyphs of each math number have been seen, to split it per
    /// character.
    seen: HashMap<Span, usize>,
    /// Text runs whose glyphs all have detached spans, as (displayed text,
    /// piece indices), in walk order. Candidates for named operators.
    detached: Vec<(String, Vec<usize>)>,
    /// Lowercased family of the equation font. Only runs in this font can
    /// be operators.
    math_family: String,
    out: Vec<Piece>,
    lines: Vec<TextLine>,
    open: Vec<Open>,
}

/// The pieces and lines of `frames` (the pages), in frame order. The lines are those of
/// the paragraphs that Typst was told to number.
pub(crate) fn walk<'f>(
    frames: impl IntoIterator<Item = &'f Frame>,
    source: &Source,
    user: Range<usize>,
    math_family: &str,
) -> Walked {
    let mut w = Walker {
        source,
        user,
        math_family: math_family.to_lowercase(),
        seen: HashMap::new(),
        detached: Vec::new(),
        out: Vec::new(),
        lines: Vec::new(),
        open: Vec::new(),
    };
    for frame in frames {
        w.frame(frame, Affine::IDENTITY, false);
    }
    w.assign_operators();
    Walked {
        pieces: w.out,
        lines: w.lines,
    }
}

impl Walker<'_> {
    /// Walks a frame. If it `is_inner`, it is a part of a line, and the lines in it do not
    /// count.
    ///
    /// Typst puts a short line directly in the frame of what it is in, so what comes after
    /// the line can be next to its pieces.
    fn frame(&mut self, frame: &Frame, ts: Affine, is_inner: bool) {
        // the baseline of the line that has not ended, in `frame`
        let mut line: Option<Abs> = None;
        for (pos, item) in frame.items() {
            let ts = ts.translated(*pos);
            let first = self.out.len();
            match item {
                FrameItem::Group(g) => {
                    line = line.filter(|y| self.is_in_line(g, pos.y, *y));
                    let is_inner = is_inner || line.is_some() || is_line_number(g);
                    let equation = match is_inner {
                        true => None,
                        false => self.take_equation(g),
                    };
                    let inside = ts.then(Affine::from_typst(g.transform));
                    self.frame(&g.frame, inside, is_inner || equation.is_some());
                    if let Some(equation) = equation {
                        // that of its first row
                        let baseline = g.frame.baseline().to_pt();
                        self.lines.push(TextLine {
                            y: inside.world(0.0, baseline).y,
                            pieces: first..self.end_of_equation(first, &equation),
                        });
                    }
                }
                FrameItem::Text(text) => {
                    self.text(text, ts);
                }
                FrameItem::Shape(shape, span) => {
                    // those of a line are in an equation, or underline something
                    line = line.filter(|_| self.open.iter().any(|o| o.in_line));
                    if let Some(item) = shape_item(shape, ts) {
                        let range = self.span_range(*span).and_then(|r| self.to_user(r));
                        let fill = shape.fill.as_ref().and_then(paint_color);
                        let kind = if fill.is_some_and(|c| c.3 > 0.0) {
                            PieceKind::Filled
                        } else {
                            PieceKind::Line
                        };
                        self.out.push(Piece { item, range, kind });
                    }
                }
                // Typst puts one on the baseline of each line that has a number, before
                // what is in the line.
                FrameItem::Tag(Tag::Start(elem, _)) if elem.is::<ParLineMarker>() => {
                    if !is_inner {
                        line = Some(pos.y);
                        // an equation at the start can have started before the line
                        for equation in self.open.iter_mut().filter(|o| o.is_equation) {
                            equation.in_line = true;
                        }
                        self.lines.push(TextLine {
                            y: ts.world(0.0, 0.0).y,
                            pieces: first..first,
                        });
                    }
                }
                FrameItem::Tag(Tag::Start(elem, _)) => {
                    let is_inner = is_inner || self.in_equation();
                    let block = block_equation(elem).filter(|_| !is_inner).cloned();
                    if block.is_some() {
                        line = None;
                    }
                    self.open.extend(elem.location().map(|location| Open {
                        location,
                        in_line: is_inner || line.is_some(),
                        is_equation: elem.is::<EquationElem>(),
                        block,
                        has_whole_lines: has_whole_lines(elem),
                    }))
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    let at = self.open.iter().rposition(|o| o.location == *location);
                    let ended = at.map(|at| self.open.remove(at));
                    if ended.is_some_and(|o| o.has_whole_lines && !o.in_line) {
                        line = None;
                    }
                }
                // Images and links draw nothing we keep.
                FrameItem::Image(..) | FrameItem::Link(..) => {}
            }
            if line.is_some() {
                let end = self.out.len();
                self.lines.last_mut().expect("it is open").pieces.end = end;
            }
        }
    }

    /// Whether `group`, which is at the height `y`, is in the line before it, whose baseline is
    /// at `line`. Typst puts everything in a line with its own baseline on that of the line,
    /// but the parts of an equation. The tag of an equation that starts the next line can come
    /// before that line.
    fn is_in_line(&self, group: &GroupItem, y: Abs, line: Abs) -> bool {
        let is_on_it = (y + group.frame.baseline()).approx_eq(line);
        (is_on_it || self.in_equation() && !is_line(group)) && !is_line_number(group)
    }

    /// The equation in a block that has started, if `group` is its frame.
    ///
    /// Typst knows the baseline of that frame, but puts what is in a small one directly in the
    /// frame that has it. With the numbers of the lines, the blocks of the equations are
    /// clipped, and then it does not.
    fn take_equation(&mut self, group: &GroupItem) -> Option<Packed<EquationElem>> {
        group.clip.as_ref()?;
        self.open.iter_mut().rev().find_map(|o| o.block.take())
    }

    /// Where the pieces of `equation`, which are the last ones from `first` on, end without
    /// those of its number. Typst puts it after the rest, and it comes from other places of the
    /// source, or from the whole equation.
    fn end_of_equation(&self, first: usize, equation: &Packed<EquationElem>) -> usize {
        let end = self.out.len();
        let source = self.span_range(equation.span());
        let source = source.and_then(|r| self.to_user(r));
        let (Some(source), Some(_)) = (source, equation.numbering.get_ref(StyleChain::default()))
        else {
            return end;
        };
        let is_inside = |piece: &Piece| {
            let range = piece.range.as_ref();
            range.is_none_or(|r| source.start < r.start && r.end < source.end)
        };
        let last = self.out[first..].iter().rposition(is_inside);
        last.map_or(end, |last| first + last + 1)
    }

    /// Whether what comes next is a part of an equation that is in a line.
    fn in_equation(&self) -> bool {
        self.open.iter().any(|o| o.in_line && o.is_equation)
    }

    fn text(&mut self, text: &TextItem, ts: Affine) {
        let face = text.font.ttf();
        let size = text.size.to_pt();
        let scale = size / text.font.units_per_em();
        let fill = paint_color(&text.fill);
        // Operator candidates: runs with no location set in the equation's
        // math font. Markers of lists, headings and footnotes use the text
        // font (which may itself have a MATH table, as New Computer Modern
        // does, so the family is what tells them apart).
        let operator_candidate = text.glyphs.iter().all(|g| g.span.0.is_detached())
            && face.tables().math.is_some()
            && text.font.font().info().family.to_lowercase() == self.math_family;
        let first = self.out.len();
        let mut x = 0.0;
        let mut y = 0.0;
        for g in &text.glyphs {
            let ox = x + g.x_offset.at(text.size).to_pt();
            let oy = y + g.y_offset.at(text.size).to_pt();
            x += g.x_advance.at(text.size).to_pt();
            y += g.y_advance.at(text.size).to_pt();
            // Glyph space is y up; the page is y down.
            let map =
                |u: f32, v: f32| ts.world(ox + f64::from(u) * scale, -(oy + f64::from(v) * scale));
            // Glyphs without an outline (spaces) are not pieces.
            let Some(mut item) = outline::glyph(face, g.id, map) else {
                continue;
            };
            style(&mut item, fill, text.stroke.as_ref(), ts, FillRule::NonZero);
            let range = self.glyph_range(text, g).and_then(|r| self.to_user(r));
            self.out.push(Piece {
                item,
                range,
                kind: PieceKind::Glyph,
            });
        }
        if operator_candidate && self.out.len() > first {
            self.detached
                .push((text.text.to_string(), (first..self.out.len()).collect()));
        }
    }

    /// Gives the glyphs of named operators (`sin`, `lim`, `dif`) the range
    /// of the identifier that produced them.
    ///
    /// Typst lays out an operator's text with a detached span, so the
    /// glyphs carry no location. The operator identifiers of the user's
    /// source are matched with the detached text runs of the same displayed
    /// text only when the pairing is unambiguous (see `Operators::pairable`);
    /// otherwise those glyphs keep no range.
    fn assign_operators(&mut self) {
        if self.detached.is_empty() {
            return;
        }
        let mut ops = Operators::default();
        ops.collect(&LinkedNode::new(self.source.root()), &self.user);
        let mut runs: HashMap<&str, Vec<&Vec<usize>>> = HashMap::new();
        for (text, pieces) in &self.detached {
            runs.entry(text.as_str()).or_default().push(pieces);
        }
        let mut assigned = Vec::new();
        for (text, found) in &ops.idents {
            let Some(group) = runs.get(text) else {
                continue;
            };
            if !ops.pairable(text, found, group.len()) {
                continue;
            }
            for (pieces, r) in group.iter().zip(found.iter().map(|f| &f.range)) {
                for &i in pieces.iter() {
                    assigned.push((i, r.clone()));
                }
            }
        }
        for (i, r) in assigned {
            self.out[i].range = self.to_user(r);
        }
    }

    /// The whole range of the syntax node a span points at.
    fn span_range(&self, span: Span) -> Option<Range<usize>> {
        match span.get() {
            SpanKind::Detached => None,
            SpanKind::Range { id, range } => (id == self.source.id()).then_some(range),
            SpanKind::Number { .. } => self.source.find(span).map(|n| n.range()),
        }
    }

    /// The source range of one glyph, in the main source.
    fn glyph_range(&mut self, text: &TextItem, g: &Glyph) -> Option<Range<usize>> {
        let (span, offset) = g.span;
        let offset = usize::from(offset);
        let node = match span.get() {
            SpanKind::Number { .. } => self.source.find(span)?,
            _ => return self.span_range(span),
        };
        let r = node.range();
        let shown = text.text.get(g.range()).map_or(1, str::len);
        match node.kind() {
            // Plain text: the offset counts bytes from the node start.
            // Ligatures cover several characters.
            SyntaxKind::Text | SyntaxKind::MathText if !is_math_number(&node) => {
                let start = r.start + offset;
                Some(clamp(start..start + shown, &r))
            }
            // A string literal (`"abc"` in math, `#"abc"` in markup): the
            // offset counts from the first character inside the quotes.
            SyntaxKind::Str if r.len() >= 2 => {
                let inner = r.start + 1..r.end - 1;
                let text = &self.source.text()[inner.clone()];
                if is_number(text) && in_math(&node) {
                    // A quoted number in math is laid out like a number.
                    Some(self.nth_char(span, inner))
                } else {
                    let start = inner.start + offset;
                    Some(clamp(start..start + shown, &inner))
                }
            }
            // A math number is laid out one glyph per character, but every
            // glyph carries the whole number's span: split it in order.
            _ if is_math_number(&node) => Some(self.nth_char(span, r)),
            // Identifiers (`pi`), escapes, shorthands, smart quotes, function
            // calls: the glyph stands for the whole node.
            _ => Some(r),
        }
    }

    /// The next character of `r` for a glyph of `span`: the k-th glyph seen
    /// with this span gets the k-th character (cycling if the node is laid
    /// out more than once).
    fn nth_char(&mut self, span: Span, r: Range<usize>) -> Range<usize> {
        let chars: Vec<(usize, char)> = self.source.text()[r.clone()].char_indices().collect();
        let k = self.seen.entry(span).or_insert(0);
        let (at, c) = chars[*k % chars.len()];
        *k += 1;
        r.start + at..r.start + at + c.len_utf8()
    }

    /// Converts a main-source range into the user's source: drops the
    /// preamble and the `$` wrapper, snaps to character boundaries.
    fn to_user(&self, r: Range<usize>) -> Option<Range<usize>> {
        let r = clamp(r, &self.user);
        if r.is_empty() {
            return None;
        }
        let text = self.source.text();
        let mut start = r.start;
        while !text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = r.end;
        while !text.is_char_boundary(end) {
            end += 1;
        }
        Some(start - self.user.start..end - self.user.start)
    }
}

/// Whether `node` is a number inside an equation, which Typst lays out one
/// glyph per character (digits and at most one dot).
fn is_math_number(node: &LinkedNode<'_>) -> bool {
    is_number(node.get().leaf_text()) && in_math(node)
}

/// Digits with at most one dot, more than one character long (a single
/// character needs no splitting).
fn is_number(t: &str) -> bool {
    let dots = t.chars().filter(|&c| c == '.').count();
    t.chars().count() > 1
        && dots <= 1
        && dots < t.len()
        && t.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn in_math(node: &LinkedNode<'_>) -> bool {
    std::iter::successors(node.parent(), |n| n.parent()).any(|n| n.kind() == SyntaxKind::Math)
}

/// Typst's predefined text operators and the text they display
/// (`typst-library` `math/op.rs`).
const OPERATORS: &[(&str, &str)] = &[
    ("arccos", "arccos"),
    ("arcsin", "arcsin"),
    ("arctan", "arctan"),
    ("arg", "arg"),
    ("cos", "cos"),
    ("cosh", "cosh"),
    ("cot", "cot"),
    ("coth", "coth"),
    ("csc", "csc"),
    ("csch", "csch"),
    ("ctg", "ctg"),
    ("deg", "deg"),
    ("det", "det"),
    ("dim", "dim"),
    ("exp", "exp"),
    ("gcd", "gcd"),
    ("lcm", "lcm"),
    ("hom", "hom"),
    ("id", "id"),
    ("im", "im"),
    ("inf", "inf"),
    ("ker", "ker"),
    ("lg", "lg"),
    ("lim", "lim"),
    ("liminf", "lim\u{2009}inf"),
    ("limsup", "lim\u{2009}sup"),
    ("ln", "ln"),
    ("log", "log"),
    ("max", "max"),
    ("min", "min"),
    ("mod", "mod"),
    ("Pr", "Pr"),
    ("sec", "sec"),
    ("sech", "sech"),
    ("sin", "sin"),
    ("sinc", "sinc"),
    ("sinh", "sinh"),
    ("sup", "sup"),
    ("tan", "tan"),
    ("tanh", "tanh"),
    ("tg", "tg"),
    ("tr", "tr"),
    ("dif", "d"),
    ("Dif", "D"),
];

/// An operator identifier found in the source.
struct OpIdent {
    name: &'static str,
    range: Range<usize>,
    /// Range of the parent node, identifying it.
    parent: Range<usize>,
    /// Whether the parent is a plain math row: the `Math` node directly
    /// under the equation, where Typst pushes glyphs in source order.
    plain_row: bool,
}

/// What the source says about operators, gathered in one pass over the
/// syntax tree inside the user's range.
#[derive(Default)]
struct Operators {
    /// Operator identifiers by displayed text, in source order.
    idents: HashMap<&'static str, Vec<OpIdent>>,
    /// Every code identifier (`#let sin = ..`, `#import ..: sin`, `#sin`).
    code_idents: Vec<String>,
    /// The text inside every string literal (`op("sin")`, `"sin"`).
    strings: Vec<String>,
}

impl Operators {
    fn collect(&mut self, node: &LinkedNode<'_>, user: &Range<usize>) {
        let r = node.range();
        if r.end <= user.start || r.start >= user.end {
            return;
        }
        let text = node.get().leaf_text();
        match node.kind() {
            SyntaxKind::MathIdent => {
                if let Some(&(name, shown)) =
                    OPERATORS.iter().find(|(name, _)| *name == text.as_str())
                {
                    let parent = node.parent();
                    let plain_row = parent.is_some_and(|p| {
                        p.kind() == SyntaxKind::Math
                            && p.parent_kind() == Some(SyntaxKind::Equation)
                    });
                    self.idents.entry(shown).or_default().push(OpIdent {
                        name,
                        range: r,
                        parent: parent.map_or(0..0, |p| p.range()),
                        plain_row,
                    });
                }
            }
            SyntaxKind::Ident => self.code_idents.push(text.to_string()),
            SyntaxKind::Str => {
                // The value, with escapes resolved: `"s\u{69}n"` is "sin".
                if let Some(value) = node.get().cast::<ast::Str>() {
                    self.strings.push(value.get().to_string());
                }
            }
            _ => {}
        }
        for child in node.children() {
            self.collect(&child, user);
        }
    }

    /// Whether `runs` detached runs showing `shown` can be paired, in
    /// order, with the identifiers `found`.
    ///
    /// Typst does not push glyphs in source order everywhere (matrix cells
    /// go column by column, a superscript before its subscript), and other
    /// code can draw the same text (`op("sin")`, a shadowed `sin`). So the
    /// pairing is used only when it cannot be wrong:
    /// - one identifier and one run, or several identifiers that all sit in
    ///   the same plain math row, with as many runs; and
    /// - no code binding or use of the name, and no string literal with the
    ///   displayed text.
    fn pairable(&self, shown: &str, found: &[OpIdent], runs: usize) -> bool {
        if found.len() != runs || found.is_empty() {
            return false;
        }
        let same_row = found
            .iter()
            .all(|f| f.plain_row && f.parent == found[0].parent);
        if found.len() > 1 && !same_row {
            return false;
        }
        let shadowed = found
            .iter()
            .any(|f| self.code_idents.iter().any(|c| c == f.name));
        let drawn_elsewhere = self.strings.iter().any(|t| t == shown);
        !shadowed && !drawn_elsewhere
    }
}

fn clamp(r: Range<usize>, to: &Range<usize>) -> Range<usize> {
    let start = r.start.clamp(to.start, to.end);
    let end = r.end.clamp(start, to.end);
    start..end
}

fn style(
    item: &mut VItem,
    fill: Option<Color>,
    stroke: Option<&FixedStroke>,
    ts: Affine,
    rule: FillRule,
) {
    item.fill.rule = rule;
    match fill {
        Some(c) => {
            item.fill.paint = c.into();
            item.fill.opacity = 1.0;
        }
        None => {
            item.fill.paint = TRANSPARENT.into();
            item.fill.opacity = 0.0;
        }
    }
    item.stroke.width = 0.0;
    if let Some(s) = stroke
        && let Some(c) = paint_color(&s.paint)
    {
        item.stroke.paint = c.into();
        let world = s.thickness.to_pt() * ts.linear_scale() / f64::from(PT_PER_UNIT);
        item.stroke.width = world as f32 * (STROKE_REF_PX / FRAME_HEIGHT);
    }
}

/// The color of a paint: solid colors as they are, gradients by their
/// first stop, tilings not at all.
fn paint_color(paint: &Paint) -> Option<Color> {
    let color = match paint {
        Paint::Solid(c) => c.clone(),
        Paint::Gradient(g) => g.stops_ref().first()?.0.clone(),
        Paint::Tiling(_) => return None,
    };
    let c = color.to_rgb();
    Some(Color(c.red, c.green, c.blue, c.alpha))
}

fn shape_item(shape: &Shape, ts: Affine) -> Option<VItem> {
    if let Geometry::Line(to) = shape.geometry
        && let Some(stroke) = &shape.stroke
        && stroke.cap == LineCap::Butt
        && stroke.dash.is_none()
    {
        return line_as_rect(to, stroke, ts);
    }
    let mut b = PathBuilder::new(|x: f32, y: f32| ts.world(f64::from(x), f64::from(y)));
    let pt = |p: Point| (p.x.to_pt() as f32, p.y.to_pt() as f32);
    match &shape.geometry {
        Geometry::Line(to) => {
            b.move_to(0.0, 0.0);
            let (x, y) = pt(*to);
            b.line_to(x, y);
        }
        Geometry::Rect(size) => {
            let (w, h) = (size.x.to_pt() as f32, size.y.to_pt() as f32);
            b.move_to(0.0, 0.0);
            b.line_to(w, 0.0);
            b.line_to(w, h);
            b.line_to(0.0, h);
            b.close();
        }
        Geometry::Curve(curve) => {
            for c in &curve.0 {
                match *c {
                    CurveItem::Move(p) => {
                        let (x, y) = pt(p);
                        b.move_to(x, y);
                    }
                    CurveItem::Line(p) => {
                        let (x, y) = pt(p);
                        b.line_to(x, y);
                    }
                    CurveItem::Cubic(c1, c2, e) => {
                        let ((x1, y1), (x2, y2), (x, y)) = (pt(c1), pt(c2), pt(e));
                        b.curve_to(x1, y1, x2, y2, x, y);
                    }
                    CurveItem::Close => b.close(),
                }
            }
        }
    }
    let mut item = b.finish();
    if item.points.is_empty() {
        return None;
    }
    let rule = match shape.fill_rule {
        visualize::FillRule::NonZero => FillRule::NonZero,
        visualize::FillRule::EvenOdd => FillRule::EvenOdd,
    };
    let fill = shape.fill.as_ref().and_then(paint_color);
    style(&mut item, fill, shape.stroke.as_ref(), ts, rule);
    Some(item)
}

/// A stroked line with butt caps and no dashes (fraction line, radical
/// bar) as a filled rectangle as thick as the stroke, so it colors like a
/// glyph. Other lines keep their stroke.
fn line_as_rect(to: Point, stroke: &FixedStroke, ts: Affine) -> Option<VItem> {
    let (dx, dy) = (to.x.to_pt(), to.y.to_pt());
    let len = dx.hypot(dy);
    let half = stroke.thickness.to_pt() / 2.0;
    if len <= 0.0 || half <= 0.0 {
        return None;
    }
    // Normal to the line, scaled to half the thickness.
    let (nx, ny) = (-dy / len * half, dx / len * half);
    let corners = [(nx, ny), (dx + nx, dy + ny), (dx - nx, dy - ny), (-nx, -ny)];
    let mut b = PathBuilder::new(|x: f32, y: f32| ts.world(f64::from(x), f64::from(y)));
    let (x0, y0) = corners[0];
    b.move_to(x0 as f32, y0 as f32);
    for &(x, y) in &corners[1..] {
        b.line_to(x as f32, y as f32);
    }
    b.close();
    let mut item = b.finish();
    let fill = paint_color(&stroke.paint);
    style(&mut item, fill, None, ts, FillRule::NonZero);
    Some(item)
}

/// What [`assemble`] makes of the pieces.
pub(crate) struct Assembled {
    pub(crate) root: VItem,
    /// The range of each child of the root.
    pub(crate) ranges: Vec<Option<Range<usize>>>,
    pub(crate) layout: Vec<PieceLayout>,
}

/// The baseline of a line, and from where to where its pieces go, if it has any.
struct Line {
    y: f32,
    x: Option<(f32, f32)>,
}

/// The smallest interval that has those of `all`.
fn hull(all: impl IntoIterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
    let all = all.into_iter();
    all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// A point on the baseline of each line, on the side that `align` says of what is drawn in
/// it. They are where the pieces were before [`assemble`].
pub(crate) fn baselines(walked: &Walked, align: Align) -> Vec<Vec3> {
    let Walked { pieces, lines } = walked;
    let boxes = boxes(pieces);
    let across = |i: usize| (boxes[i].0.x, boxes[i].1.x);
    let Some(whole) = hull((0..pieces.len()).map(across)) else {
        return Vec::new();
    };
    let mut all: Vec<Line> = lines
        .iter()
        .map(|line| Line {
            y: line.y,
            x: hull(line.pieces.clone().map(across)),
        })
        .collect();
    if all.is_empty() {
        // only shapes: they stand on the bottom
        let y = boxes.iter().map(|b| b.0.y).fold(f32::INFINITY, f32::min);
        all.push(Line { y, x: Some(whole) });
    }

    // two cells of a table can have lines at the same height
    all.sort_by(|a, b| b.y.total_cmp(&a.y));
    all.dedup_by(|b, a| {
        let is_same = a.y - b.y < SAME_LINE;
        if is_same {
            a.x = hull(a.x.into_iter().chain(b.x));
        }
        is_same
    });
    let point = |line: Line| {
        let (left, right) = line.x.unwrap_or(whole);
        let x = match align {
            Align::Left => left,
            Align::Center => (left + right) * 0.5,
            Align::Right => right,
        };
        Vec3::new(x, line.y, 0.0)
    };
    all.into_iter().map(point).collect()
}

fn boxes(pieces: &[Piece]) -> Vec<(Vec3, Vec3)> {
    let bounds = |p: &Piece| p.item.bounding_box().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    pieces.iter().map(bounds).collect()
}

/// The center of all the `boxes`, or the origin if there are none.
pub(crate) fn center(boxes: impl Iterator<Item = (Vec3, Vec3)>) -> Vec3 {
    let whole = boxes.reduce(|(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1)));
    whole.map_or(Vec3::ZERO, |(min, max)| (min + max) * 0.5)
}

/// Centers the pieces at the origin, puts them in source order and builds
/// the root.
pub(crate) fn assemble(walked: Walked) -> Assembled {
    let mut pieces = walked.pieces;
    let boxes = boxes(&pieces);
    let center = center(boxes.iter().copied());
    for p in &mut pieces {
        p.item.shift(-center);
    }

    let ranges: Vec<Option<Range<usize>>> = pieces.iter().map(|p| p.range.clone()).collect();
    let order = source_order(&ranges, &boxes);
    let mut slots: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    let mut root = VItem::empty();
    root.stroke.width = 0.0;
    let mut out_ranges = Vec::with_capacity(order.len());
    let mut layout = Vec::with_capacity(order.len());
    for i in order {
        let p = slots[i].take().expect("each piece is placed once");
        root.children.push(p.item);
        out_ranges.push(p.range);
        layout.push(PieceLayout {
            kind: p.kind,
            bounds: boxes[i],
        });
    }
    Assembled {
        root,
        ranges: out_ranges,
        layout,
    }
}

/// Indices of the pieces (given in Typst push order) in source order.
///
/// - Pieces with a range are sorted by `(start, end, left x)`.
/// - A piece whose range strictly contains the ranges of other pieces, and
///   whose left edge is right of all of their right edges, goes after them:
///   the closing delimiter of `mat(..)` or `abs(..)` comes after the
///   content, while a fraction line or a radical bar stays before it.
/// - A piece without a range keeps its place in push order: right after the
///   nearest ranged piece pushed before it.
fn source_order(ranges: &[Option<Range<usize>>], boxes: &[(Vec3, Vec3)]) -> Vec<usize> {
    let cmp = |a: f32, b: f32| a.partial_cmp(&b).unwrap_or(Ordering::Equal);
    let mut ranged: Vec<usize> = (0..ranges.len()).filter(|&i| ranges[i].is_some()).collect();
    let range = |i: usize| ranges[i].clone().expect("ranged piece");
    ranged.sort_by(|&i, &j| {
        let (a, b) = (range(i), range(j));
        a.start
            .cmp(&b.start)
            .then(a.end.cmp(&b.end))
            .then(cmp(boxes[i].0.x, boxes[j].0.x))
            .then(i.cmp(&j))
    });

    // Closing pieces: move each after the last piece it contains.
    let closers: Vec<usize> = ranged
        .iter()
        .copied()
        .filter(|&p| {
            let rp = range(p);
            let inside: Vec<usize> = ranged
                .iter()
                .copied()
                .filter(|&q| {
                    let rq = range(q);
                    q != p && rp.start <= rq.start && rq.end <= rp.end && rq != rp
                })
                .collect();
            !inside.is_empty() && inside.iter().all(|&q| boxes[p].0.x >= boxes[q].1.x - 1e-4)
        })
        .collect();
    for p in closers {
        let rp = range(p);
        let from = ranged.iter().position(|&x| x == p).expect("present");
        ranged.remove(from);
        let last = ranged
            .iter()
            .rposition(|&q| {
                let rq = range(q);
                rp.start <= rq.start && rq.end <= rp.end
            })
            .map_or(from, |at| at + 1);
        ranged.insert(last.max(from), p);
    }

    // Unranged pieces follow the nearest ranged piece pushed before them.
    let mut after: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    let mut prev = None;
    for (i, r) in ranges.iter().enumerate() {
        if r.is_some() {
            prev = Some(i);
        } else {
            after.entry(prev).or_default().push(i);
        }
    }
    let mut order = after.remove(&None).unwrap_or_default();
    for p in ranged {
        order.push(p);
        order.extend(after.remove(&Some(p)).unwrap_or_default());
    }
    order
}
