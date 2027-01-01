//! Compiling a source with Typst: the preamble, the process-wide cache and
//! diagnostic formatting.

use crate::error::TextError;
use crate::fonts::{self, FontSet};
use crate::frame::{self, PieceLayout, Walked};
use crate::world::TextWorld;
use fernim_core::item::VItem;
use fernim_core::math::color::Color;
use fernim_core::math::consts::WHITE;
use glam::Vec3;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};
use typst::WorldExt;
use typst::diag::{Severity, SourceDiagnostic};
use typst_layout::PagedDocument;

/// Typst points per world unit: 1 pt = 1/80 world units.
pub(crate) const PT_PER_UNIT: f32 = 80.0;

/// An empty number for each line of text, which tells where its baseline is. It does not
/// change where the text goes, but it does change the numbers that the source gives to some
/// of its lines.
///
/// The words of an equation and the lines of a box would have one too, so it is turned off in
/// them. Without the space, which takes no room, a paragraph with nothing else would lose its
/// own, because Typst gives it the style that all of its parts share. In an equation that
/// space would count, but there they are off already.
///
/// An equation in a block of its own is clipped, so that its frame is a group, with its
/// baseline. What sticks out of it is still in the frame, and nobody draws it.
const NUMBER_LINES: &str = "\
#set par.line(numbering: (..) => none)
#show math.equation.where(block: true): set par.line(numbering: none)
#show math.equation.where(block: true): set block(clip: true)
#show selector.or(math.equation.where(block: false), box): it => context {
  if par.line.numbering == none { return it }
  h(0pt)
  set par.line(numbering: none)
  it
}
";

/// How the user's source is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    /// Typst markup (`Text`).
    Markup,
    /// A block equation, `$ src $` (`Tex::new`).
    Display,
    /// An inline equation, `$src$` (`Tex::inline`).
    Inline,
}

/// Horizontal alignment of the lines of a [`Text`](struct@crate::Text).
///
/// It matters only when the text has several lines, from line breaks in the
/// source or from [`Text::wrap`](crate::Text::wrap).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Align {
    /// Lines start at the left edge.
    #[default]
    Left,
    /// Lines are centered.
    Center,
    /// Lines end at the right edge.
    Right,
}

/// Everything that decides the compiled result; the cache key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Options {
    pub(crate) mode: Mode,
    pub(crate) src: String,
    /// `f32::to_bits` of the font size in pt.
    font_size: u32,
    /// `f32::to_bits` of the RGBA components.
    color: [u32; 4],
    pub(crate) family: Option<String>,
    /// `f32::to_bits` of the line width in world units.
    width: Option<u32>,
    pub(crate) align: Align,
}

impl Options {
    pub(crate) fn new(mode: Mode, src: String) -> Self {
        let mut o = Self {
            mode,
            src,
            font_size: 0,
            color: [0; 4],
            family: None,
            width: None,
            align: Align::Left,
        };
        o.set_font_size(48.0);
        o.set_color(WHITE);
        o
    }

    pub(crate) fn set_font_size(&mut self, size: f32) {
        self.font_size = size.to_bits();
    }

    pub(crate) fn set_color(&mut self, c: Color) {
        self.color = [c.0.to_bits(), c.1.to_bits(), c.2.to_bits(), c.3.to_bits()];
    }

    pub(crate) fn font_size(&self) -> f32 {
        f32::from_bits(self.font_size)
    }

    #[cfg(feature = "files")]
    pub(crate) fn width(&self) -> Option<f32> {
        self.width.map(f32::from_bits)
    }

    pub(crate) fn color(&self) -> Color {
        let [r, g, b, a] = self.color.map(f32::from_bits);
        Color(r, g, b, a)
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = Some(width.to_bits());
    }

    /// Those of a capital letter in the font and size of these.
    pub(crate) fn capital(&self) -> Self {
        Self {
            font_size: self.font_size,
            family: self.family.clone(),
            ..Self::new(Mode::Markup, "H".into())
        }
    }

    /// The Typst text that precedes the user's source, wrapper included.
    fn prefix(&self) -> String {
        let width = match self.width {
            Some(w) => format!("{}pt", f32::from_bits(w) * PT_PER_UNIT),
            None => "auto".into(),
        };
        let pct = |bits: u32| format!("{}%", f32::from_bits(bits).clamp(0.0, 1.0) * 100.0);
        let [r, g, b, a] = self.color.map(pct);
        let size = f32::from_bits(self.font_size);
        let mut p = String::new();
        let _ = writeln!(
            p,
            "#set page(width: {width}, height: auto, margin: 0pt, fill: none)"
        );
        let text_family = match self.mode {
            Mode::Markup => self.family.as_deref().unwrap_or(fonts::TEXT_FAMILY),
            Mode::Display | Mode::Inline => fonts::TEXT_FAMILY,
        };
        let _ = writeln!(
            p,
            "#set text(size: {size}pt, fill: rgb({r}, {g}, {b}, {a}), font: {})",
            typst_str(text_family)
        );
        match self.mode {
            Mode::Markup => {
                let align = match self.align {
                    Align::Left => "left",
                    Align::Center => "center",
                    Align::Right => "right",
                };
                let _ = writeln!(p, "#set align({align})");
            }
            Mode::Display | Mode::Inline => {
                let math = self.math_family();
                let _ = writeln!(
                    p,
                    "#show math.equation: set text(font: {})",
                    typst_str(math)
                );
            }
        }
        // The closing `$` goes on its own line so a `//` comment at the end
        // of the source cannot swallow it. A block equation needs whitespace
        // after the opening `$`; an inline one must not have it.
        match self.mode {
            Mode::Markup => {}
            Mode::Display => p.push_str("$ "),
            Mode::Inline => p.push('$'),
        }
        p
    }

    /// The family equations are set in: the `.font(..)` of a `Tex`, or
    /// Typst's default math font (also what `Text` uses for `$..$`).
    fn math_family(&self) -> &str {
        match self.mode {
            Mode::Display | Mode::Inline => self.family.as_deref().unwrap_or(fonts::MATH_FAMILY),
            Mode::Markup => fonts::MATH_FAMILY,
        }
    }

    fn suffix(&self) -> &'static str {
        match self.mode {
            Mode::Markup => "",
            Mode::Display | Mode::Inline => "\n$",
        }
    }
}

/// A Typst string literal for `s`.
fn typst_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A compiled source: the root with one child per piece, and the source
/// range of each piece in the user's `src`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typeset {
    pub(crate) root: VItem,
    pub(crate) ranges: Vec<Option<Range<usize>>>,
    pub(crate) layout: Vec<PieceLayout>,
    pub(crate) source: String,
}

thread_local! {
    static COMPILES: Cell<usize> = const { Cell::new(0) };
}

/// How many times Typst has actually been run on the calling thread. A cache
/// hit does not count. Per thread, so parallel tests do not disturb it.
#[doc(hidden)]
pub fn compile_count() -> usize {
    COMPILES.with(Cell::get)
}

/// Most results that each cache keeps: a scene with a new text in each frame would fill the
/// memory.
const KEPT: usize = 1000;

/// What was made for the last options that were asked for, with when each one was.
struct Cache<T> {
    all: HashMap<Options, (u64, Result<T, TextError>)>,
    now: u64,
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            now: 0,
        }
    }
}

impl<T: Clone> Cache<T> {
    fn get(&mut self, opts: &Options) -> Option<Result<T, TextError>> {
        self.now += 1;
        let (last, result) = self.all.get_mut(opts)?;
        *last = self.now;
        Some(result.clone())
    }

    fn insert(&mut self, opts: Options, result: Result<T, TextError>) {
        if self.all.len() >= KEPT {
            // half of them at once, so that it is not done for each text
            let mut times: Vec<u64> = self.all.values().map(|v| v.0).collect();
            let (_, middle, _) = times.select_nth_unstable(KEPT / 2);
            let middle = *middle;
            self.all.retain(|_, v| v.0 > middle);
        }
        self.now += 1;
        self.all.insert(opts, (self.now, result));
    }
}

fn cache() -> &'static Mutex<Cache<Typeset>> {
    static CACHE: OnceLock<Mutex<Cache<Typeset>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn baselines_cache() -> &'static Mutex<Cache<Vec<Vec3>>> {
    static CACHE: OnceLock<Mutex<Cache<Vec<Vec3>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Compiles `opts`, or returns the cached result of an earlier compile.
pub(crate) fn typeset(opts: &Options) -> Result<Typeset, TextError> {
    cached(cache(), opts, compile)
}

/// A point on the baseline of each line of `set`, which `opts` compile to, from top to
/// bottom, on the side of the line that the alignment says.
///
/// The lines are found in another compile of the source, so that `set` is what the source
/// says and nothing else.
pub(crate) fn baselines(opts: &Options, set: &Typeset) -> Result<Vec<Vec3>, TextError> {
    let mut points = cached(baselines_cache(), opts, |opts| {
        let prefix = match opts.mode {
            Mode::Markup => opts.prefix() + NUMBER_LINES,
            Mode::Display | Mode::Inline => opts.prefix(),
        };
        let walked = with_fonts(opts, |fonts| run(&prefix, opts, fonts))?;
        Ok(frame::baselines(&walked, opts.align))
    })?;
    let center = frame::center(set.layout.iter().map(|l| l.bounds));
    for p in &mut points {
        *p -= center;
    }
    Ok(points)
}

/// What `make` gives for `opts`, or what it gave before.
fn cached<T: Clone>(
    cache: &Mutex<Cache<T>>,
    opts: &Options,
    make: impl FnOnce(&Options) -> Result<T, TextError>,
) -> Result<T, TextError> {
    let hit = lock(cache).get(opts);
    if let Some(hit) = hit {
        return hit;
    }
    // Compile without holding the lock; two threads may compile the same
    // source at once, which is wasteful but gives the same result.
    let result = make(opts);
    lock(cache).insert(opts.clone(), result.clone());
    result
}

/// Compiles `opts` without reading or writing the cache.
pub(crate) fn typeset_uncached(opts: &Options) -> Result<Typeset, TextError> {
    compile(opts)
}

fn lock<T>(m: &Mutex<Cache<T>>) -> std::sync::MutexGuard<'_, Cache<T>> {
    // A panic while holding the lock cannot leave the map half-written, so a
    // poisoned lock is still usable.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn compile(opts: &Options) -> Result<Typeset, TextError> {
    let walked = with_fonts(opts, |fonts| run(&opts.prefix(), opts, fonts))?;
    let frame::Assembled {
        root,
        ranges,
        layout,
    } = frame::assemble(walked);
    Ok(Typeset {
        root,
        ranges,
        layout,
        source: opts.src.clone(),
    })
}

/// Calls `run` with the fonts that `opts` need.
fn with_fonts<T>(
    opts: &Options,
    run: impl Fn(&'static FontSet) -> Result<T, TextError>,
) -> Result<T, TextError> {
    // System fonts are scanned only if a family is not bundled.
    let fonts = match &opts.family {
        Some(f) => fonts::for_family(f)?,
        None => fonts::bundled(),
    };
    match run(fonts) {
        // The source itself asked for a family that is not bundled: retry
        // with the system fonts before calling it unknown.
        Err(TextError::UnknownFont(_)) if std::ptr::eq(fonts, fonts::bundled()) => {
            run(fonts::with_system())
        }
        other => other,
    }
}

/// Compiles the source of `opts` after `prefix`.
fn run(prefix: &str, opts: &Options, fonts: &'static FontSet) -> Result<Walked, TextError> {
    let text = format!("{prefix}{}{}", opts.src, opts.suffix());
    let world = TextWorld::new(text, fonts);
    COMPILES.with(|c| c.set(c.get() + 1));
    let warned = typst::compile::<PagedDocument>(&world);
    // Typst keeps the parts of what it compiles too: those that the last texts did not use go
    typst::comemo::evict(10);
    let user = prefix.len()..prefix.len() + opts.src.len();

    let doc = warned.output.map_err(|errors| TextError::Compile {
        message: format_diagnostics(&world, &errors, &opts.src, user.clone()),
    })?;
    if let Some(family) = warned
        .warnings
        .iter()
        .find_map(|w| unknown_family(&world, w))
    {
        return Err(TextError::UnknownFont(family));
    }

    Ok(frame::walk(
        doc.pages().iter().map(|p| &p.frame),
        world.main_source(),
        user,
        opts.math_family(),
    ))
}

/// The family named by an "unknown font family" warning, with the case the
/// user wrote (Typst reports it lowercased).
fn unknown_family(world: &TextWorld, w: &SourceDiagnostic) -> Option<String> {
    let lower = w.message.strip_prefix("unknown font family: ")?.to_string();
    let written = world
        .range(w.span)
        .and_then(|r| world.main_source().text().get(r))
        .and_then(|s| {
            let at = s.to_lowercase().find(&lower)?;
            // Lowercasing can change byte lengths outside ASCII; only trust
            // the slice if it lines up.
            s.get(at..at + lower.len())
                .filter(|o| o.to_lowercase() == lower)
                .map(str::to_string)
        });
    Some(written.unwrap_or(lower))
}

/// Formats Typst's errors against the user's source: offsets are shifted
/// past the preamble so line and column numbers match what the user wrote.
fn format_diagnostics(
    world: &TextWorld,
    diags: &[SourceDiagnostic],
    src: &str,
    user: Range<usize>,
) -> String {
    let mut out = String::new();
    for d in diags.iter().filter(|d| d.severity == Severity::Error) {
        if !out.is_empty() {
            out.push('\n');
        }
        let _ = writeln!(out, "error: {}", d.message);
        if let Some(r) = world.range(d.span) {
            let at = r.start.clamp(user.start, user.end) - user.start;
            let end = r.end.clamp(user.start, user.end) - user.start;
            write_snippet(&mut out, src, at, end.max(at));
        }
        for hint in &d.hints {
            let _ = writeln!(out, "hint: {}", hint.v);
        }
    }
    out
}

/// Writes `line:column`, the source line and a `^` marker under
/// `start..end` (byte offsets into `src`).
fn write_snippet(out: &mut String, src: &str, start: usize, end: usize) {
    let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = src[start..].find('\n').map_or(src.len(), |i| start + i);
    let line_no = src[..start].matches('\n').count() + 1;
    let col = src[line_start..start].chars().count() + 1;
    let width = src[start..end.min(line_end)].chars().count().max(1);
    let gutter = " ".repeat(line_no.to_string().len());
    let _ = writeln!(out, "{gutter}--> {line_no}:{col}");
    let _ = writeln!(out, "{gutter} |");
    let _ = writeln!(out, "{line_no} | {}", &src[line_start..line_end]);
    let _ = writeln!(
        out,
        "{gutter} | {}{}",
        " ".repeat(col - 1),
        "^".repeat(width)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If the numbers moved something, the lines would not be those of the text.
    #[test]
    fn numbering_the_lines_moves_nothing() {
        for src in [
            "a #box[b \\ c] d, $x + y$ e \\ $f(x)$",
            "$x$ $y$$z$#box[a]#box[b] \"$x$\" ($y$)",
            "a#box[b]$x$c - $x$-$y$",
            "a\n\n$(x)$\n\n#box[b \\ c]",
            "$x + #box[b] - #box[c] = -#box[d], #box[e] sin #box[f]$ g",
            "$ x + #box[b] - #box[c] = -#box[d], #box[e] sin #box[f] $",
            "$x_#box[b]^#box[c] / #box[d] sqrt(#box[e]) mat(#box[a], b; #box[c], d)$",
            "$ sum_#box[i]^#box[n] lr((#box[a] / b)) $",
            "$ x &= \"a b\" + $y$ \\ &= #[$z$] $",
            "= A $x$ #box[b]\n- $x$\n- #box[c]\n+ a #footnote[$x$ b]",
            "$ x $ a $ y $",
            "$ m = (y_2 - y_1)/(x_2 - x_1) $ a $ x \\ &= #block[a] \\ &= #box[$ y $] $",
            "#set math.equation(numbering: \"(1)\")\n$ a/b $ c\n- $ x \\ y $\n- d $ z $",
            "#set block(stroke: red, inset: 4pt)\n$ a/b $ c #block[$ x $ d]",
            "#set par(justify: true, first-line-indent: 1em)\n$x$ #lorem(12) $y + z$ #lorem(9)",
            "#set par(first-line-indent: (amount: 1em, all: true))\n$x$\n\n#box[a]",
        ] {
            for width in [None, Some(2.0_f32)] {
                let mut opts = Options::new(Mode::Markup, src.to_string());
                opts.width = width.map(f32::to_bits);
                let layout = |prefix: String| {
                    let walked = with_fonts(&opts, |fonts| run(&prefix, &opts, fonts));
                    frame::assemble(walked.unwrap()).layout
                };
                let numbered = layout(opts.prefix() + NUMBER_LINES);
                assert_eq!(numbered, layout(opts.prefix()), "{src:?} {width:?}");
            }
        }
    }
}
