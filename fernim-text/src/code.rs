//! [`Code`] and [`CodeBlock`]: a block of code with its colors, that can be typed, pointed at and
//! edited.

use crate::Text;
use fernim_core::anim::Animation;
use fernim_core::item::{
    Interpolate, IntoItem, Item, RenderList, RoundedRectangle, VItem, Visual, align_vitems,
};
use fernim_core::math::color::Color;
use fernim_core::math::consts::TRANSPARENT;
use fernim_core::math::rate::{Rate, linear, smooth, smoothstep};
use fernim_core::scene::{FrameRect, IntoTarget, Recorder, Scene, Target};
use fernim_core::timeline::Handle;
use glam::Vec3;
use std::fmt::Write as _;
use std::ops::{Range, RangeInclusive};

/// The colors of a [`Code`](struct@Code).
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Code, CodeTheme};
///
/// let theme = CodeTheme { keyword: RED, ..CodeTheme::dark() };
/// let block = Code("let x = 1;").theme(theme).into_item();
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "files", derive(serde::Serialize, serde::Deserialize))]
pub struct CodeTheme {
    /// What has no other color.
    pub text: Color,
    /// Words of the language, such as `let` and `return`.
    pub keyword: Color,
    /// Texts between quotes.
    pub string: Color,
    /// Numbers and constants, such as `true`.
    pub number: Color,
    /// Comments.
    pub comment: Color,
    /// The names of functions.
    pub function: Color,
    /// The names of types.
    pub kind: Color,
    /// The panel behind the code. Transparent for none.
    pub panel: Color,
    /// The band behind the lines that are [focused](CodeHandleExt::focus).
    pub band: Color,
    /// The numbers of the lines.
    pub line_numbers: Color,
}

/// `0xRRGGBB` as a color.
const fn hex(rgb: u32) -> Color {
    let (r, g, b) = (rgb >> 16, (rgb >> 8) & 0xff, rgb & 0xff);
    Color::rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

impl CodeTheme {
    /// Light letters on a dark panel, which is the default.
    pub const fn dark() -> Self {
        Self {
            text: hex(0xd8dee9),
            keyword: hex(0xc792ea),
            string: hex(0xa5d6a7),
            number: hex(0xf7a072),
            comment: hex(0x6b7a90),
            function: hex(0x82aaff),
            kind: hex(0xffcb6b),
            panel: hex(0x151b26),
            band: Color(0.51, 0.67, 1.0, 0.09),
            line_numbers: hex(0x4b5870),
        }
    }

    /// Dark letters on a light panel.
    pub const fn light() -> Self {
        Self {
            text: hex(0x2e3440),
            keyword: hex(0x8b3fc7),
            string: hex(0x2f7d4f),
            number: hex(0xb8500f),
            comment: hex(0x8a94a6),
            function: hex(0x2760c9),
            kind: hex(0x9a6a00),
            panel: hex(0xf4f5f8),
            band: Color(0.15, 0.38, 0.79, 0.14),
            line_numbers: hex(0xaab2c0),
        }
    }

    /// As Typst takes it: a theme of the editors that use the `tmTheme` format.
    fn written(&self) -> String {
        let scopes = [
            (self.comment, "comment, punctuation.definition.comment"),
            (self.string, "string, punctuation.definition.string"),
            (
                self.number,
                "constant.numeric, constant.language, constant.character, constant.other",
            ),
            (
                self.keyword,
                "keyword, storage, keyword.operator.word, variable.language",
            ),
            (
                self.function,
                "entity.name.function, support.function, support.macro, variable.function, \
                 entity.name.macro",
            ),
            (
                self.kind,
                "entity.name.type, entity.name.struct, entity.name.enum, entity.name.trait, \
                 entity.name.class, entity.name.impl, support.type, support.class, \
                 storage.type.numeric, entity.other.inherited-class",
            ),
            // signs are not words
            (
                self.text,
                "keyword.operator.arithmetic, keyword.operator.assignment, \
                 keyword.operator.comparison, keyword.operator.logical, keyword.operator.bitwise",
            ),
        ];
        let hex = |c: Color| {
            let [r, g, b] = [c.0, c.1, c.2].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict>\
             <key>name</key><string>fernim</string><key>settings</key><array>",
        );
        let _ = write!(
            out,
            "<dict><key>settings</key><dict><key>foreground</key><string>{}</string></dict></dict>",
            hex(self.text)
        );
        for (color, scope) in scopes {
            let _ = write!(
                out,
                "<dict><key>scope</key><string>{scope}</string><key>settings</key><dict>\
                 <key>foreground</key><string>{}</string></dict></dict>",
                hex(color)
            );
        }
        out + "</array></dict></plist>"
    }
}

impl Default for CodeTheme {
    fn default() -> Self {
        Self::dark()
    }
}

/// The width of a character and the height of a line, as parts of the font size, and how much room
/// there is around the code.
const PITCH: f32 = 1.45;
const PAD: f32 = 0.8;
/// Where the baseline of a line is in it.
const BASE: f32 = 1.02;
/// The room between the numbers and the code, in characters.
const GUTTER: f32 = 2.0;

/// A block of code, with the colors of its language, on a panel.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Code, CodeHandleExt};
///
/// let source = "fn double(x: i32) -> i32 {\n    x * 2\n}";
/// let mut sc = Scene::new(SceneConfig::default());
/// let code = Code(source).line_numbers().on(&mut sc);
/// sc.play(code.type_in());
/// sc.play(code.focus(2)); // the rest is dimmed
/// sc.play(code.edit().replace(2, "    x + x"));
/// sc.play(code.unfocus());
/// ```
///
/// Its item is a [`CodeBlock`], and what can be played with it is in its handle:
/// [`type_in`](CodeHandleExt::type_in), [`focus`](CodeHandleExt::focus) and [`edit`](CodeHandleExt::edit). Lines count
/// from 1, as in an editor.
///
/// The language is Rust unless [`language`](Self::language) says another one. All that Typst knows
/// has colors, such as Python, C, JavaScript, HTML, JSON and Bash. A tab is four spaces.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Code {
    source: String,
    language: String,
    font_size: f32,
    #[cfg_attr(feature = "files", serde(default))]
    line_numbers: bool,
    #[cfg_attr(feature = "files", serde(default))]
    room: (usize, usize),
    #[cfg_attr(feature = "files", serde(default))]
    theme: CodeTheme,
    #[cfg_attr(feature = "files", serde(default))]
    focused: Option<(usize, usize)>,
}

impl Code {
    /// The block of `source`, in Rust. The empty lines at its start and at its end are left out,
    /// and so is what all of its lines are indented.
    pub fn new(source: impl AsRef<str>) -> Self {
        Self {
            source: tidy(source.as_ref()),
            language: "rust".into(),
            font_size: 30.0,
            line_numbers: false,
            room: (0, 0),
            theme: CodeTheme::dark(),
            focused: None,
        }
    }

    /// Sets the language, by its name or the extension of its files: `"python"`, `"js"`. One that
    /// is not known, such as `""`, has no colors.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Sets the size of the letters, in points (default `30.0`).
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Shows the number of each line.
    pub fn line_numbers(mut self) -> Self {
        self.line_numbers = true;
        self
    }

    /// Makes the panel large enough for so many `columns` and `lines` at least, for it not to
    /// change its size when the code is [edited](CodeHandleExt::edit).
    pub fn room(mut self, columns: usize, lines: usize) -> Self {
        self.room = (columns, lines);
        self
    }

    /// Sets the colors (default [`CodeTheme::dark`]).
    pub fn theme(mut self, theme: CodeTheme) -> Self {
        self.theme = theme;
        self
    }

    /// Points at some lines from the start: see [`focus`](CodeHandleExt::focus).
    ///
    /// # Panics
    ///
    /// If they are not in the code.
    #[track_caller]
    pub fn focused(mut self, lines: impl Into<Lines>) -> Self {
        let lines = lines.into();
        lines.check(self.lines().len());
        self.focused = Some((lines.first, lines.last));
        self
    }

    /// The code.
    pub fn source(&self) -> &str {
        &self.source
    }

    fn lines(&self) -> Vec<&str> {
        self.source.split('\n').collect()
    }

    /// The font size in the scene.
    fn em(&self) -> f32 {
        self.font_size / 80.0
    }

    fn draw_block(&self) -> CodeBlock {
        let em = self.em();
        let grid = Grid::set(&self.source, &self.language, self);
        let count = grid.lines.len();
        let columns = grid.columns().max(self.room.0) as f32;
        let digits = count.max(self.room.1).to_string().len();
        let gutter = if self.line_numbers {
            digits as f32 + GUTTER
        } else {
            0.0
        };
        let letter = grid.advance;
        let pad = PAD * em;
        let width = 2.0 * pad + (gutter + columns) * letter;
        let height = 2.0 * pad + count.max(self.room.1) as f32 * PITCH * em;

        let theme = &self.theme;
        let box_of = |width: f32, height: f32, radius: f32, color: Color| {
            let shape = RoundedRectangle::new(width, height, radius);
            let mut shape = shape.fill(color, color.3).stroke(TRANSPARENT, 0.0).build();
            shape.fill.paint = Color::rgb(color.0, color.1, color.2).into();
            shape.shift(Vec3::new(width / 2.0, -height / 2.0, 0.0));
            shape
        };
        let panel = box_of(width, height, 0.35 * em, theme.panel);
        let band = box_of(width, PITCH * em, 0.0, theme.band);
        let cursor = box_of(letter * 0.16, em * 1.15, 0.0, theme.text);
        let numbers = if self.line_numbers {
            let all: Vec<String> = (1..=count).map(|n| format!("{n:>digits$}")).collect();
            let dim = Code {
                theme: CodeTheme {
                    text: theme.line_numbers,
                    ..*theme
                },
                ..self.clone()
            };
            Grid::set(&all.join("\n"), "", &dim).placed(pad, pad, em)
        } else {
            VItem::group(vec![VItem::empty(); count])
        };
        let lines = grid.placed(pad + gutter * letter, pad, em);
        let mut root = VItem::group(vec![panel, band, numbers, lines, cursor]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        root.shift(Vec3::new(-width / 2.0, height / 2.0, 0.0));
        let focus = self
            .focused
            .map_or(Focus::default(), |(first, last)| Focus {
                first: first as f32 - 1.0,
                last: last as f32 - 1.0,
                amount: 1.0,
            });
        let rows: Vec<f32> = (0..count).map(|i| i as f32).collect();
        CodeBlock {
            root,
            code: self.clone(),
            size: Size {
                em,
                letter,
                left: pad + gutter * letter,
            },
            rows: (rows.clone(), rows),
            focus,
            typed: None,
            is_code: true,
        }
    }
}

/// Without the empty lines around it nor what all the lines are indented, and with spaces for tabs.
fn tidy(source: &str) -> String {
    let source = source.replace("\r\n", "\n").replace('\t', "    ");
    let lines: Vec<&str> = source.split('\n').map(str::trim_end).collect();
    let is_full = |l: &&str| !l.is_empty();
    let Some(first) = lines.iter().position(is_full) else {
        return String::new();
    };
    let last = lines.iter().rposition(is_full).unwrap_or(first);
    let lines = &lines[first..=last];
    let indent = |l: &&str| l.len() - l.trim_start().len();
    let least = lines.iter().filter(|l| is_full(l)).map(indent).min();
    let least = least.unwrap_or(0);
    let lines: Vec<&str> = lines.iter().map(|l| l.get(least..).unwrap_or("")).collect();
    lines.join("\n")
}

/// The letters of a code, each in its line and its column.
struct Grid {
    /// For each line, what is in each column: nothing in a space. The baseline of the line and the
    /// left of its first column are at the origin.
    lines: Vec<Vec<VItem>>,
    advance: f32,
}

impl Grid {
    /// Sets `source` with the size and the colors of `like`.
    fn set(source: &str, language: &str, like: &Code) -> Self {
        // Two full blocks after it, `APART` columns from each other, tell where the columns are.
        const APART: usize = 100;
        let marked = format!("{source}\n\u{2588}{}\u{2588}", " ".repeat(APART - 1));
        let quoted = |s: &str| {
            let s = s
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n");
            format!("\"{s}\"")
        };
        let lang = if language.is_empty() {
            "none".into()
        } else {
            quoted(language)
        };
        let theme = quoted(&like.theme.written());
        let markup = format!(
            "#set par(leading: 0.8em)\n#set raw(theme: bytes({theme}))\n\
             #show raw: set text(font: \"DejaVu Sans Mono\", size: {}pt, ligatures: false)\n\
             #raw(block: true, lang: {lang}, {})",
            like.font_size,
            quoted(&marked),
        );
        let text = Text::new(markup)
            .font_size(like.font_size)
            .color(like.theme.text);
        let baselines = text.baselines();
        let pieces = &text.root().children;
        let count = source.split('\n').count();
        let mut lines: Vec<Vec<VItem>> = source
            .split('\n')
            .map(|l| vec![VItem::empty(); l.chars().count()])
            .collect();
        let em = like.em();
        // the one that has its middle nearest to a third of an em over its baseline
        let line_of = |y: f32| {
            let far = |b: &Vec3| (b.y + 0.3 * em - y).abs();
            let all = baselines.iter().enumerate();
            let nearest = all.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
            nearest.map_or(0, |(i, _)| i)
        };
        let blocks = pieces.iter().filter(|p| line_of(p.center().y) == count);
        let middles: Vec<f32> = blocks.map(|b| b.center().x).collect();
        let (first, last) = (middles.first(), middles.last());
        let (first, last) = first
            .zip(last)
            .expect("fernim: Typst did not set the marks");
        let advance = (last - first) / APART as f32;
        let left = first - advance / 2.0;
        for piece in pieces {
            let middle = piece.center();
            let line = line_of(middle.y);
            let Some(columns) = lines.get_mut(line).filter(|l| !l.is_empty()) else {
                continue;
            };
            let column = ((middle.x - left) / advance).floor().max(0.0) as usize;
            let mut piece = piece.clone();
            piece.shift(Vec3::new(-left, -baselines[line].y, 0.0));
            let last = columns.len() - 1;
            let place = &mut columns[column.min(last)];
            if place.points.is_empty() && place.children.is_empty() {
                *place = piece;
            } else {
                place.add(piece); // an accent on its own
            }
        }
        Self { lines, advance }
    }

    fn columns(&self) -> usize {
        self.lines.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// A group for each line, with its first column at `left` and the first line under `top`.
    fn placed(self, left: f32, top: f32, em: f32) -> VItem {
        let lines = self.lines.into_iter().enumerate().map(|(i, columns)| {
            let mut line = VItem::group(columns);
            let base = top + (i as f32 * PITCH + BASE) * em;
            line.shift(Vec3::new(left, -base, 0.0));
            line
        });
        VItem::group(lines.collect())
    }
}

/// Some lines of a code, counted from 1: one of them as a number, or several as `2..=4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Lines {
    first: usize,
    last: usize,
}

impl Lines {
    #[track_caller]
    fn check(self, count: usize) {
        let Self { first, last } = self;
        assert!(
            1 <= first && first <= last && last <= count,
            "fernim: there are no lines {first} to {last} in a code of {count}"
        );
    }
}

impl From<usize> for Lines {
    fn from(line: usize) -> Self {
        Self {
            first: line,
            last: line,
        }
    }
}

impl From<RangeInclusive<usize>> for Lines {
    fn from(lines: RangeInclusive<usize>) -> Self {
        Self {
            first: *lines.start(),
            last: *lines.end(),
        }
    }
}

impl From<Range<usize>> for Lines {
    fn from(lines: Range<usize>) -> Self {
        Self {
            first: lines.start,
            last: lines.end.saturating_sub(1),
        }
    }
}

/// The lines that are pointed at, as rows from 0, and how much.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Focus {
    first: f32,
    last: f32,
    amount: f32,
}

impl Focus {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            first: mix(self.first, other.first),
            last: mix(self.last, other.last),
            amount: mix(self.amount, other.amount),
        }
    }

    /// How much of the row that starts at `row` is in it.
    fn covers(&self, row: f32) -> f32 {
        ((row + 1.0).min(self.last + 1.0) - row.max(self.first)).clamp(0.0, 1.0)
    }
}

/// Sizes in the units in which it is drawn first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Size {
    em: f32,
    letter: f32,
    /// Where the first column is.
    left: f32,
}

/// How much is seen of the lines that are not focused.
const DIM: f32 = 0.28;

/// The item of a [`Code`](struct@Code).
///
/// Its children are the panel, the band of the focus, the numbers, the lines and the cursor. A line
/// has a child for each column, which is empty in a space. [`line`](CodeHandleExt::line) and
/// [`find`](CodeHandleExt::find) pick parts of it.
#[derive(Clone, Debug)]
pub struct CodeBlock {
    root: VItem,
    code: Code,
    size: Size,
    /// In which row each child of the numbers and of the lines is.
    rows: (Vec<f32>, Vec<f32>),
    focus: Focus,
    /// How many letters are seen, while it is typed.
    typed: Option<f32>,
    /// Whether it still is what the code draws, and not something else since a `Transform`.
    is_code: bool,
}

/// The places of the children of the root.
const PANEL: usize = 0;
const BAND: usize = 1;
const NUMBERS: usize = 2;
const LINES: usize = 3;
const CURSOR: usize = 4;

impl CodeBlock {
    /// The code that it shows.
    pub fn source(&self) -> &str {
        &self.code.source
    }

    /// From the units in which it was drawn, from its upper left corner, to the scene.
    fn to_scene(&self) -> impl Fn(Vec3) -> Vec3 + use<> {
        let mark = |i: usize| self.root.marks.get(i).copied().unwrap_or(Vec3::ZERO);
        let (o, x, y) = (mark(0), mark(1) - mark(0), mark(2) - mark(0));
        let z = x.cross(y).normalize_or_zero();
        move |p: Vec3| o + x * p.x + y * p.y + z * p.z
    }

    /// Goes to where `other` is, with its size and its turn.
    fn place_as(&mut self, other: &Self) {
        let (own, there) = (self.root.marks[0], other.to_scene());
        self.root.map_points(&|p| there(p - own));
        self.root.placement = other.root.placement;
        self.root.pivot = other.root.pivot;
        self.root.z_index = other.root.z_index;
    }

    /// What was painted by hand in `start` is so here too, if it is still in the code.
    fn painted_as(&mut self, start: &Self, diff: &Diff) {
        let plain = start.code.draw_block();
        let paint = |end: &mut VItem, now: &VItem, plain: &VItem| {
            if now.fill != plain.fill {
                end.fill = now.fill.clone();
            }
            if now.stroke != plain.stroke {
                end.stroke = now.stroke.clone();
            }
        };
        let (was, now) = (&plain.root.children, &start.root.children);
        let end = &mut self.root.children;
        for part in [PANEL, BAND, CURSOR] {
            paint(&mut end[part], &now[part], &was[part]);
        }
        let (before, after) = (start.code.lines(), self.code.lines());
        for &(i, j) in &diff.lines {
            let (Some(i), Some(j)) = (i, j) else { continue };
            let line = |of: &[VItem], i: usize| of[LINES].children[i].children.clone();
            let (was, now) = (line(was, i), line(now, i));
            let end = &mut end[LINES].children[j].children;
            for (k, l) in letters_in_common(before[i], after[j]) {
                paint(&mut end[l], &now[k], &was[k]);
            }
        }
    }

    /// As it is seen now, with the focus and the cursor.
    fn seen(&self) -> VItem {
        let mut root = self.root.clone();
        if !self.is_code || root.children.len() != 5 || root.marks.len() != 3 {
            return root;
        }
        let there = self.to_scene();
        let Size { em, letter, left } = self.size;
        let row = |row: f32| -(PAD + row * PITCH) * em;
        // the band, on the lines that it is for
        let focus = self.focus;
        let high = focus.last - focus.first + 1.0;
        let own = self.root.marks[0];
        let (dx, dy) = (there(Vec3::X) - own, there(Vec3::Y) - own);
        let squared = dy.length_squared().max(f32::MIN_POSITIVE);
        root.children[BAND].map_points(&|p| {
            let down = (p - own).dot(dy) / squared;
            own + (p - own) + dy * (down * (high - 1.0) + row(focus.first))
        });
        root.children[BAND].scale_opacity(focus.amount);
        for (part, rows) in [(NUMBERS, &self.rows.0), (LINES, &self.rows.1)] {
            for (line, row) in root.children[part].children.iter_mut().zip(rows) {
                let away = 1.0 - focus.covers(*row);
                line.scale_opacity(1.0 - focus.amount * away * (1.0 - DIM));
                if part == NUMBERS {
                    // that of a line that is focused is as bright as the code
                    let near = focus.amount * (1.0 - away);
                    for digit in &mut line.children {
                        let color = digit.fill.paint.color();
                        digit.fill.paint = color.lerp(self.code.theme.text, near).into();
                    }
                }
            }
        }
        // what has been typed, and the cursor after it
        let Some(typed) = self.typed else {
            root.children[CURSOR].scale_opacity(0.0);
            return root;
        };
        let (mut left_to_type, mut at) = (typed, (0, 0));
        let mut reached = 0;
        for (i, line) in root.children[LINES].children.iter_mut().enumerate() {
            // what it is indented comes at once
            let is_space = |v: &VItem| v.points.is_empty() && v.children.is_empty();
            let indent = line.children.iter().take_while(|v| is_space(v)).count();
            if left_to_type <= 0.0 && i > 0 {
                line.scale_opacity(0.0);
                continue;
            }
            reached = i;
            let shown = (left_to_type as usize + indent).min(line.children.len());
            at = (i, shown);
            for letter in &mut line.children[shown..] {
                letter.scale_opacity(0.0);
            }
            left_to_type -= (line.children.len() - indent) as f32 + 1.0;
        }
        for number in root.children[NUMBERS].children.iter_mut().skip(reached + 1) {
            number.scale_opacity(0.0);
        }
        let place = Vec3::new(
            left + at.1 as f32 * letter,
            row(at.0 as f32) - 0.14 * em,
            0.0,
        );
        root.children[CURSOR].shift(dx * place.x + dy * place.y);
        root
    }

    /// How many letters there are to type, with the end of each line.
    fn letters(&self) -> f32 {
        let lines = self.code.lines();
        let all = lines.iter().map(|l| l.trim_start().chars().count() + 1);
        all.sum::<usize>() as f32
    }
}

impl Item for CodeBlock {
    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.seen());
    }

    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        if !self.is_code || !other.is_code {
            return None;
        }
        Some(Morph::new(self, other).at(t))
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        Visual::describe(self)
    }

    #[cfg(feature = "files")]
    fn drawn(&self) -> Option<&VItem> {
        Some(&self.root)
    }

    #[cfg(feature = "files")]
    fn pieces(
        &self,
        how: &str,
        what: &fernim_core::file::Value,
    ) -> Result<Vec<Vec<usize>>, String> {
        use fernim_core::file::args;
        let pick = match how {
            "line" => Pick::Line(args(how, what)?),
            "find" => Pick::Find(args(how, what)?),
            _ => return Err(format!("a code has no {how:?}")),
        };
        pick.paths(&self.code)
    }
}

impl Visual for CodeBlock {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        fernim_core::file::describe_made(&self.root).or_else(|_| {
            let mut seen = self.seen();
            seen.marks.clear();
            seen.describe()
        })
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn turned_into_another(&mut self) {
        self.is_code = false;
    }
}

impl From<CodeBlock> for VItem {
    fn from(block: CodeBlock) -> VItem {
        block.seen()
    }
}

#[cfg(feature = "files")]
impl fernim_core::file::Object for Code {
    const NAME: &'static str = "Code";
    type Item = CodeBlock;
    fn draw(&self) -> CodeBlock {
        self.draw_block()
    }
}

impl IntoItem for Code {
    type Item = CodeBlock;
    fn into_item(self) -> CodeBlock {
        #[cfg(feature = "files")]
        {
            fernim_core::file::made(self)
        }
        #[cfg(not(feature = "files"))]
        {
            self.draw_block()
        }
    }
}

impl From<Code> for VItem {
    fn from(code: Code) -> VItem {
        code.into_item().into()
    }
}

// ---- What changes ----

/// Which lines and which letters of a code are still in another one.
struct Diff {
    /// The lines of both that go together, or the one that only one of them has, in order.
    lines: Vec<(Option<usize>, Option<usize>)>,
}

/// The parts of a line that stay together: words, spaces and signs.
fn words(line: &str) -> Vec<(usize, Vec<char>)> {
    let mut out: Vec<(usize, Vec<char>)> = Vec::new();
    let kind = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    for (i, c) in line.chars().enumerate() {
        match out.last_mut() {
            Some((_, word)) if kind(c) != 2 && kind(word[0]) == kind(c) => word.push(c),
            _ => out.push((i, vec![c])),
        }
    }
    out
}

/// The pairs of the longest series that two lists have in common, by the weight of each one.
fn common<T>(a: &[T], b: &[T], weight: impl Fn(&T, &T) -> f32) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut best = vec![0.0_f32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let both = weight(&a[i], &b[j]);
            let with = if both > 0.0 {
                both + best[at(i + 1, j + 1)]
            } else {
                0.0
            };
            best[at(i, j)] = with.max(best[at(i + 1, j)]).max(best[at(i, j + 1)]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        let here = best[at(i, j)];
        let both = weight(&a[i], &b[j]);
        if both > 0.0 && here == both + best[at(i + 1, j + 1)] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if here == best[at(i + 1, j)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The columns of two lines that have the same letter of the same word.
fn letters_in_common(a: &str, b: &str) -> Vec<(usize, usize)> {
    let (a, b) = (words(a), words(b));
    let weight = |x: &(usize, Vec<char>), y: &(usize, Vec<char>)| {
        let is_space = x.1[0].is_whitespace();
        match x.1 == y.1 {
            true if is_space => 0.1,
            true => x.1.len() as f32,
            false => 0.0,
        }
    };
    let pairs = common(&a, &b, weight).into_iter();
    let letters = pairs.flat_map(|(i, j)| {
        let ((from, word), to) = (&a[i], b[j].0);
        let from = *from;
        (0..word.len()).map(move |k| (from + k, to + k))
    });
    letters.collect()
}

impl Diff {
    fn new(a: &[&str], b: &[&str]) -> Self {
        // how alike two lines are, from 0 to 1, and a bit more if they are the same
        let alike = |x: &&str, y: &&str| -> f32 {
            if x == y {
                return if x.trim().is_empty() { 0.2 } else { 1.5 };
            }
            let count = |l: &str| l.chars().filter(|c| !c.is_whitespace()).count();
            let most = count(x).max(count(y));
            if most == 0 {
                return 0.0;
            }
            let letters: Vec<char> = x.chars().collect();
            let both = letters_in_common(x, y);
            let both = both.iter().filter(|p| !letters[p.0].is_whitespace());
            let part = both.count() as f32 / most as f32;
            if part >= 0.4 { part } else { 0.0 }
        };
        let (mut i, mut j, mut lines) = (0, 0, Vec::new());
        let pairs = common(a, b, alike).into_iter();
        for (x, y) in pairs.chain([(a.len(), b.len())]) {
            lines.extend((i..x).map(|i| (Some(i), None)));
            lines.extend((j..y).map(|j| (None, Some(j))));
            if x < a.len() {
                lines.push((Some(x), Some(y)));
            }
            (i, j) = (x + 1, y + 1);
        }
        Self { lines }
    }

    /// Where the row `row` of the first one is in the second one.
    fn follow(&self, row: usize) -> Option<usize> {
        let mut lines = self.lines.iter();
        lines.find(|l| l.0 == Some(row)).and_then(|l| l.1)
    }
}

/// Something of one of the two blocks, or of both.
enum Part {
    Goes(VItem),
    Comes(VItem),
    Stays(Box<(VItem, VItem)>),
}

impl Part {
    fn new(from: Option<&VItem>, to: Option<&VItem>) -> Option<Self> {
        Some(match (from, to) {
            (Some(a), Some(b)) => Self::Stays(Box::new(align_vitems(a, b))),
            (Some(a), None) => Self::Goes(a.clone()),
            (None, Some(b)) => Self::Comes(b.clone()),
            (None, None) => return None,
        })
    }

    /// First what goes away fades, then what stays moves, and then the rest comes.
    fn at(&self, t: f32) -> VItem {
        let part = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
        match self {
            Self::Goes(a) => {
                let mut a = a.clone();
                a.scale_opacity(1.0 - smoothstep(part(0.0, 0.35)));
                a
            }
            Self::Comes(b) => {
                let mut b = b.clone();
                b.scale_opacity(smoothstep(part(0.6, 1.0)));
                b
            }
            Self::Stays(both) => both.0.interpolate(&both.1, moved(t)),
        }
    }
}

/// How far what stays has gone.
fn moved(t: f32) -> f32 {
    smooth(((t - 0.15) / 0.6).clamp(0.0, 1.0))
}

/// The way from a block to another one: a line for each one of [`Diff`].
struct Morph {
    from: CodeBlock,
    to: CodeBlock,
    panel: Part,
    band: Part,
    numbers: Vec<(Part, f32)>,
    /// The letters of each line, and its rows at both ends.
    lines: Vec<(Vec<Part>, f32, f32)>,
}

impl Morph {
    fn new(from: &CodeBlock, to: &CodeBlock) -> Self {
        let (a, b) = (&from.root.children, &to.root.children);
        let (before, after) = (from.code.lines(), to.code.lines());
        let diff = Diff::new(&before, &after);
        let child = |of: &[VItem], part: usize, i: usize| of[part].children.get(i).cloned();
        let count = before.len().max(after.len());
        let numbers = (0..count).filter_map(|i| {
            let (x, y) = (child(a, NUMBERS, i), child(b, NUMBERS, i));
            Some((Part::new(x.as_ref(), y.as_ref())?, i as f32))
        });
        let lines = diff.lines.iter().map(|&(i, j)| {
            let x = i.and_then(|i| child(a, LINES, i));
            let y = j.and_then(|j| child(b, LINES, j));
            let (x, y) = (
                x.map_or(vec![], |v| v.children),
                y.map_or(vec![], |v| v.children),
            );
            let pairs = match (i, j) {
                (Some(i), Some(j)) => letters_in_common(before[i], after[j]),
                _ => Vec::new(),
            };
            let of = |list: &[VItem], k: usize| list.get(k).cloned();
            let (mut gone, mut come) = (vec![false; x.len()], vec![false; y.len()]);
            let mut parts = Vec::new();
            for &(k, l) in &pairs {
                if k < x.len() && l < y.len() {
                    (gone[k], come[l]) = (true, true);
                    parts.extend(Part::new(of(&x, k).as_ref(), of(&y, l).as_ref()));
                }
            }
            let left = x.iter().zip(&gone).filter(|(_, done)| !**done);
            parts.extend(left.map(|(v, _)| Part::Goes(v.clone())));
            let new = y.iter().zip(&come).filter(|(_, done)| !**done);
            parts.extend(new.map(|(v, _)| Part::Comes(v.clone())));
            let row = |k: Option<usize>, other: Option<usize>| k.or(other).unwrap_or(0) as f32;
            (parts, row(i, j), row(j, i))
        });
        Self {
            panel: Part::Stays(Box::new((a[PANEL].clone(), b[PANEL].clone()))),
            band: Part::Stays(Box::new((a[BAND].clone(), b[BAND].clone()))),
            numbers: numbers.collect(),
            lines: lines.collect(),
            from: from.clone(),
            to: to.clone(),
        }
    }

    fn at(&self, t: f32) -> CodeBlock {
        if t <= 0.0 {
            return self.from.clone();
        }
        if t >= 1.0 {
            return self.to.clone();
        }
        let gone = moved(t);
        let mut out = self.to.clone();
        let (a, b) = (&self.from.root.marks, &self.to.root.marks);
        out.root.marks = a.iter().zip(b).map(|(a, b)| a.lerp(*b, gone)).collect();
        let children = &mut out.root.children;
        children[PANEL] = self.panel.at(t);
        children[BAND] = self.band.at(t);
        children[NUMBERS] = VItem::group(self.numbers.iter().map(|(n, _)| n.at(t)).collect());
        let line = |parts: &[Part]| VItem::group(parts.iter().map(|p| p.at(t)).collect());
        children[LINES] = VItem::group(self.lines.iter().map(|l| line(&l.0)).collect());
        out.rows = (
            self.numbers.iter().map(|n| n.1).collect(),
            self.lines
                .iter()
                .map(|(_, from, to)| from + (to - from) * gone)
                .collect(),
        );
        out.focus = self.from.focus.lerp(&self.to.focus, gone);
        out
    }
}

// ---- The animations ----

macro_rules! timed {
    ($rate:literal, $duration:literal) => {
        #[doc = concat!("Sets the duration in seconds (default `", $duration, "`).")]
        pub fn duration(mut self, seconds: f32) -> Self {
            self.duration = seconds;
            self
        }

        #[doc = concat!("Sets the rate function (default `", $rate, "`).")]
        pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
            self.rate = rate.into();
            self
        }
    };
}

/// How a part of a code is picked.
enum Pick {
    Line(usize),
    Find(String),
}

impl Pick {
    /// Where it is among the children of the root.
    fn paths(&self, code: &Code) -> Result<Vec<Vec<usize>>, String> {
        let lines = code.lines();
        match self {
            Self::Line(line) if (1..=lines.len()).contains(line) => Ok(vec![vec![LINES, line - 1]]),
            Self::Line(line) => {
                let count = lines.len();
                Err(format!("there is no line {line} in a code of {count}"))
            }
            Self::Find(text) => {
                let mut paths = Vec::new();
                for (i, line) in lines.into_iter().enumerate() {
                    for (at, _) in line.match_indices(text) {
                        let first = line[..at].chars().count();
                        let letters = text.chars().enumerate();
                        let seen = letters.filter(|(_, c)| !c.is_whitespace());
                        paths.extend(seen.map(|(k, _)| vec![LINES, i, first + k]));
                    }
                }
                if paths.is_empty() {
                    return Err(format!("{text:?} is nowhere in the code"));
                }
                Ok(paths)
            }
        }
    }
}

/// The part of `code` that `pick` says.
fn picked(code: Handle<CodeBlock>, pick: Pick) -> Target<VItem> {
    #[cfg(feature = "files")]
    let (how, what) = match &pick {
        Pick::Line(line) => ("line", fernim_core::file::json!(line)),
        Pick::Find(text) => ("find", fernim_core::file::json!(text)),
    };
    let target = Target::new(move |sc| {
        let block = sc.get(code);
        let another = || "the code has turned into something else".to_owned();
        if !block.is_code {
            return Err(another());
        }
        let paths = pick.paths(&block.code)?;
        let paths: Vec<&[usize]> = paths.iter().map(Vec::as_slice).collect();
        sc.try_resolve(code.parts(&paths)).ok_or_else(another)
    });
    #[cfg(feature = "files")]
    let target = target.said(code, how, what);
    target
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Handle<super::CodeBlock> {}
}

/// What can be done with a [`Code`](struct@Code) that is in the scene, from its handle.
///
/// It cannot be implemented outside this crate.
pub trait CodeHandleExt: Copy + sealed::Sealed {
    /// The line `line`, from 1, as a part: to indicate it, or to put something next to it.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Code, CodeHandleExt};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let code = sc.add(Code("let a = 1;\nlet b = 2;"));
    /// sc.play(Indicate(code.line(2)));
    /// ```
    ///
    /// # Panics
    ///
    /// Using it panics if there is no such line.
    fn line(self, line: usize) -> Target<VItem>;

    /// Every place where `text` is in a line of the code, as a part.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Code, CodeHandleExt};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let code = sc.add(Code("let x = 1;\nlet y = x + x;"));
    /// sc.play(code.find("x").anim().color(RED)); // the three of them
    /// ```
    ///
    /// # Panics
    ///
    /// Using it panics if it is nowhere.
    fn find(self, text: &str) -> Target<VItem>;

    /// Points at some lines: a band goes behind them, and the rest is dimmed. It is one line, as in
    /// `focus(3)`, or several, as in `focus(3..=5)`.
    ///
    /// It lasts 0.5 s. If there were others already, the band goes from those to these, so one
    /// after another they follow what the code does.
    ///
    /// # Panics
    ///
    /// When played, if there are no such lines.
    fn focus(self, lines: impl Into<Lines>) -> CodeFocus;

    /// Points at no line: all of them are seen as at the start.
    fn unfocus(self) -> CodeFocus;

    /// Types the code letter by letter, with a cursor. Shows it if it was hidden.
    ///
    /// It takes 0.035 s for each letter, unless there is a [`duration`](TypeIn::duration).
    fn type_in(self) -> TypeIn;

    /// Changes the code, as the methods of [`CodeEdit`] say: what is not in it any more goes away,
    /// what stays goes to its new place, letter by letter, and then the new comes.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Code, CodeHandleExt};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let code = sc.add(Code("fn main() {\n    let x = 1;\n}"));
    /// sc.play(code.edit().insert_after(2, "    println!(\"{x}\");"));
    /// sc.play(code.edit().replace(2, "    let x = 2 + 3;"));
    /// sc.play(code.edit().remove(3));
    /// assert_eq!(sc.get(code).source(), "fn main() {\n    let x = 2 + 3;\n}");
    /// ```
    fn edit(self) -> CodeEdit;
}

impl CodeHandleExt for Handle<CodeBlock> {
    fn line(self, line: usize) -> Target<VItem> {
        picked(self, Pick::Line(line))
    }

    fn find(self, text: &str) -> Target<VItem> {
        picked(self, Pick::Find(text.to_owned()))
    }

    fn focus(self, lines: impl Into<Lines>) -> CodeFocus {
        CodeFocus {
            code: self.into_target(),
            lines: Some(lines.into()),
            duration: 0.5,
            rate: Rate::default(),
        }
    }

    fn unfocus(self) -> CodeFocus {
        CodeFocus {
            code: self.into_target(),
            lines: None,
            duration: 0.5,
            rate: Rate::default(),
        }
    }

    fn type_in(self) -> TypeIn {
        TypeIn {
            code: self.into_target(),
            told: None,
            natural: 0.0,
        }
    }

    fn edit(self) -> CodeEdit {
        CodeEdit {
            code: self.into_target(),
            edits: Vec::new(),
            duration: 1.2,
            rate: Rate::new(linear),
        }
    }
}

#[cfg(feature = "files")]
mod saved {
    use super::{CodeEdit, CodeFocus, TypeIn};
    use fernim_core::anim::Animation;
    use fernim_core::file::{Registry, SavedAnimation, Value};
    use serde::Deserialize;

    impl SavedAnimation for CodeFocus {
        const NAME: &'static str = "CodeFocus";
    }
    impl SavedAnimation for TypeIn {
        const NAME: &'static str = "TypeIn";
    }
    impl SavedAnimation for CodeEdit {
        const NAME: &'static str = "CodeEdit";
    }

    /// Reads the animations of this module.
    pub(crate) fn register(registry: &mut Registry) {
        fn add<A: SavedAnimation + Animation + for<'de> Deserialize<'de>>(registry: &mut Registry) {
            registry.library_animation::<A>(|v: &Value| {
                A::deserialize(v)
                    .map(Animation::boxed)
                    .map_err(|e| e.to_string())
            });
        }
        add::<CodeFocus>(registry);
        add::<TypeIn>(registry);
        add::<CodeEdit>(registry);
    }
}
#[cfg(feature = "files")]
pub(crate) use saved::register;

/// Points at some lines of a code: [`CodeHandleExt::focus`] gives it.
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played"]
pub struct CodeFocus {
    code: Target<CodeBlock>,
    lines: Option<Lines>,
    duration: f32,
    rate: Rate,
}

impl CodeFocus {
    timed!("smooth", "0.5");
}

impl Animation for CodeFocus {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let code = rec.resolve(&self.code);
        let start = rec.state(code).clone();
        let mut from = start.focus;
        let to = match self.lines {
            Some(lines) => {
                lines.check(start.code.lines().len());
                Focus {
                    first: lines.first as f32 - 1.0,
                    last: lines.last as f32 - 1.0,
                    amount: 1.0,
                }
            }
            None => Focus {
                amount: 0.0,
                ..from
            },
        };
        if from.amount == 0.0 {
            // it appears where it has to be
            from = Focus { amount: 0.0, ..to };
        }
        let end = start.code.clone();
        let end = Code {
            focused: self.lines.map(|l| (l.first, l.last)),
            ..end
        };
        rec.animate(code, 0.0, self.duration, self.rate, move |a: f32| {
            let mut out = start.clone();
            out.focus = from.lerp(&to, a);
            if a == 1.0 {
                out.code = end.clone();
            }
            out
        });
    }
}

/// Types a code: [`CodeHandleExt::type_in`] gives it.
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played"]
pub struct TypeIn {
    code: Target<CodeBlock>,
    #[cfg_attr(feature = "files", serde(rename = "duration"))]
    told: Option<f32>,
    #[cfg_attr(feature = "files", serde(skip))]
    natural: f32,
}

impl TypeIn {
    /// Sets how long it lasts, in seconds.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.told = Some(seconds);
        self
    }
}

impl Animation for TypeIn {
    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }

    fn duration(&self) -> f32 {
        self.told.unwrap_or(self.natural)
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let code = scene.resolve(&self.code);
        self.code = code.into_target();
        self.natural = 0.035 * scene.get(code).letters();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let code = rec.resolve(&self.code);
        let start = rec.state(code).clone();
        let (all, seconds) = (start.letters(), self.duration());
        rec.animate(code, 0.0, seconds, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            out.typed = (a < 1.0).then_some(a * all);
            out
        });
    }
}

/// A change of the code.
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
enum Edit {
    To(String),
    InsertAfter(usize, String),
    Replace(Lines, String),
    Remove(Lines),
}

/// Changes a code: [`CodeHandleExt::edit`] gives it.
///
/// Several changes can go in the same one, and each counts the lines as those before it leave them.
/// The upper left corner of the block stays where it is.
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played"]
pub struct CodeEdit {
    code: Target<CodeBlock>,
    edits: Vec<Edit>,
    duration: f32,
    rate: Rate,
}

impl CodeEdit {
    /// Puts `lines` after the line `line`, or before all of them with `0`.
    pub fn insert_after(mut self, line: usize, lines: impl Into<String>) -> Self {
        self.edits.push(Edit::InsertAfter(line, lines.into()));
        self
    }

    /// Puts `by` in the place of one line or several, as in `replace(2..=3, "x")`.
    pub fn replace(mut self, lines: impl Into<Lines>, by: impl Into<String>) -> Self {
        self.edits.push(Edit::Replace(lines.into(), by.into()));
        self
    }

    /// Takes out one line or several, as in `remove(2..=3)`.
    pub fn remove(mut self, lines: impl Into<Lines>) -> Self {
        self.edits.push(Edit::Remove(lines.into()));
        self
    }

    /// Puts another code in the place of all of it.
    pub fn to(mut self, source: impl AsRef<str>) -> Self {
        self.edits.push(Edit::To(tidy(source.as_ref())));
        self
    }

    timed!("linear", "1.2");
}

impl Edit {
    #[track_caller]
    fn apply(&self, lines: &mut Vec<String>) {
        let split = |s: &str| -> Vec<String> {
            let s = s.replace('\t', "    ");
            s.split('\n').map(|l| l.trim_end().to_owned()).collect()
        };
        match self {
            Self::To(source) => *lines = split(source),
            Self::InsertAfter(line, new) => {
                let count = lines.len();
                assert!(
                    *line <= count,
                    "fernim: there is no line {line} in a code of {count}"
                );
                lines.splice(line..line, split(new));
            }
            Self::Replace(at, new) => {
                at.check(lines.len());
                lines.splice(at.first - 1..at.last, split(new));
            }
            Self::Remove(at) => {
                at.check(lines.len());
                lines.drain(at.first - 1..at.last);
            }
        }
    }
}

impl Animation for CodeEdit {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let code = rec.resolve(&self.code);
        let start = rec.state(code).clone();
        let mut lines: Vec<String> = start.code.lines().iter().map(|l| l.to_string()).collect();
        self.edits.iter().for_each(|edit| edit.apply(&mut lines));
        let source = lines.join("\n");
        let after: Vec<&str> = source.split('\n').collect();
        let diff = Diff::new(&start.code.lines(), &after);
        // the focus stays on its lines
        let focused = start.code.focused.map(|(first, last)| {
            let there = |line: usize| {
                let there = diff.follow(line - 1).map(|row| row + 1);
                there.unwrap_or(line).min(after.len())
            };
            let (first, last) = (there(first), there(last));
            (first.min(last), last.max(first))
        });
        let changed = Code {
            source: source.clone(),
            focused,
            ..start.code.clone()
        };
        let mut end = changed.into_item();
        end.place_as(&start);
        end.painted_as(&start, &diff);
        let morph = Morph::new(&start, &end);
        rec.animate(code, 0.0, self.duration, self.rate, move |a: f32| {
            morph.at(a)
        });
    }
}

/// [`Code::new`] without `::new`: a block of code, in Rust.
#[allow(non_snake_case)]
pub fn Code(source: impl AsRef<str>) -> Code {
    Code::new(source)
}
