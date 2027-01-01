//! [`struct@Matrix`] and [`struct@Table`]: cells in rows and columns, with brackets or lines.

use crate::decimal::DecimalNumber;
use crate::item::{Tex, Text};
use fernim_core::item::{
    Interpolate, IntoItem, IntoPaint, Item, RenderList, Stroke, VItem, Visual,
};
use fernim_core::math::color::Color;
use fernim_core::math::consts::WHITE;
use fernim_core::math::line_bezier;
use fernim_core::scene::{FrameRect, Target};
use fernim_core::timeline::Handle;
use glam::Vec3;

/// The child of the root with the cells, by rows, and the one with the brackets or the lines.
const CELLS: usize = 0;
const LINES: usize = 1;

/// What is in a cell of a [`Matrix`](struct@Matrix) or a [`Table`](struct@Table).
///
/// It comes from a number, from a text, which is a formula in a matrix and a [`Text`] in a table,
/// or from an item. An array has only one type, so to have several there is `Cell::from`:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Cell, Table, Tex};
///
/// let table = Table([
///     [Cell::from("circle"), Tex("pi r^2").into()],
///     ["side".into(), 4.into()],
/// ]);
/// # let _ = table;
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct Cell(Content);

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(untagged)
)]
enum Content {
    Source(String),
    Item(Box<VItem>),
}

impl From<&str> for Cell {
    fn from(source: &str) -> Self {
        source.to_owned().into()
    }
}

impl From<String> for Cell {
    fn from(source: String) -> Self {
        Self(Content::Source(source))
    }
}

macro_rules! numbers {
    ($($t:ty)*) => {$(
        impl From<$t> for Cell {
            fn from(n: $t) -> Self {
                n.to_string().replace('-', "\u{2212}").into()
            }
        }
    )*};
}
numbers!(i32 i64 u32 u64 usize f32 f64);

macro_rules! items {
    ($($t:ty)*) => {$(
        impl From<$t> for Cell {
            fn from(item: $t) -> Self {
                Self(Content::Item(Box::new(item.into())))
            }
        }
    )*};
}
items!(VItem Tex Text DecimalNumber);

/// What a matrix and a table have in common.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
struct Cells {
    cells: Vec<Vec<Cell>>,
    font_size: f32,
    color: Color,
    /// Between two columns and between two rows.
    gaps: (f32, f32),
    stroke: Stroke,
}

/// Where the cells are: the ends of each column and of each row, from left to right and down.
struct Places {
    columns: Vec<(f32, f32)>,
    rows: Vec<(f32, f32)>,
}

impl Places {
    fn width(&self) -> f32 {
        self.columns.last().map_or(0.0, |last| last.1 * 2.0)
    }

    fn height(&self) -> f32 {
        self.rows.first().map_or(0.0, |first| first.0 * 2.0)
    }
}

impl Cells {
    #[track_caller]
    fn new<R, C>(what: &str, rows: R, gaps: (f32, f32), stroke: Stroke) -> Self
    where
        R: IntoIterator<Item = C>,
        C: IntoIterator<Item: Into<Cell>>,
    {
        let row = |row: C| row.into_iter().map(Into::into).collect();
        let cells: Vec<Vec<Cell>> = rows.into_iter().map(row).collect();
        let columns = cells.first().map_or(0, Vec::len);
        assert!(columns > 0, "fernim: a {what} needs at least one cell");
        for (i, row) in cells.iter().enumerate() {
            let count = row.len();
            assert!(
                count == columns,
                "fernim: the rows of a {what} must be as long as each other, and the row {i} has \
                 {count} cells and the first one {columns}"
            );
        }
        Self {
            cells,
            font_size: 48.0,
            color: WHITE,
            gaps,
            stroke,
        }
    }

    #[track_caller]
    fn set_gaps(&mut self, across: f32, down: f32) {
        assert!(
            across.is_finite() && down.is_finite() && across >= 0.0 && down >= 0.0,
            "fernim: the gaps between cells must be finite and not negative, got {across} and {down}"
        );
        self.gaps = (across, down);
    }

    /// The cells in their places around the origin, drawing with `write` those that have a text.
    /// It leaves each item where the middle of its row is at the height 0.
    fn draw(&self, write: impl Fn(&str) -> VItem) -> (VItem, Places) {
        let em = self.font_size / 80.0;
        let draw = |cell: &Cell| match &cell.0 {
            Content::Source(source) => write(source),
            Content::Item(item) => {
                let mut item = VItem::clone(item);
                item.move_to(Vec3::ZERO);
                item
            }
        };
        let mut rows: Vec<Vec<VItem>> = self
            .cells
            .iter()
            .map(|r| r.iter().map(draw))
            .map(Iterator::collect)
            .collect();
        let columns = rows[0].len();
        let half = |sizes: &mut dyn Iterator<Item = f32>| sizes.fold(0.3 * em, f32::max);
        // half of what each one takes
        let across: Vec<f32> = (0..columns)
            .map(|c| half(&mut rows.iter().map(|r| r[c].width() / 2.0)))
            .collect();
        let reach = |v: &VItem| {
            let ends = v.bounding_box();
            ends.map_or(0.0, |(lo, hi)| hi.y.max(-lo.y))
        };
        let down: Vec<f32> = rows
            .iter()
            .map(|r| half(&mut r.iter().map(reach)))
            .collect();
        let along = |halves: &[f32], gap: f32| {
            let total = halves.iter().sum::<f32>() * 2.0 + gap * (halves.len() - 1) as f32;
            let mut at = -total / 2.0;
            let mut ends = Vec::new();
            for half in halves {
                ends.push((at, at + 2.0 * half));
                at += 2.0 * half + gap;
            }
            ends
        };
        let columns = along(&across, self.gaps.0);
        let rows_down = along(&down, self.gaps.1);
        let middle = |ends: (f32, f32)| (ends.0 + ends.1) / 2.0;
        for (row, y) in rows.iter_mut().zip(&rows_down) {
            for (cell, x) in row.iter_mut().zip(&columns) {
                let x = middle(*x) - cell.center().x;
                cell.shift(Vec3::new(x, -middle(*y), 0.0));
            }
        }
        let places = Places {
            columns,
            rows: rows_down.into_iter().map(|(a, b)| (-a, -b)).collect(),
        };
        (VItem::group(rows.into_iter().flatten().collect()), places)
    }

    fn item(&self, cells: VItem, lines: Vec<Vec<Vec3>>) -> TableItem {
        let line = |points| {
            let mut v = VItem::empty();
            v.points = points;
            v.stroke = self.stroke.clone();
            v
        };
        let lines = VItem::group(lines.into_iter().map(line).collect());
        TableItem {
            columns: self.cells[0].len(),
            root: VItem::group(vec![cells, lines]),
        }
    }
}

/// The setters of both.
macro_rules! cells_setters {
    ($what:literal) => {
        /// Sets the size of the numbers and the texts, in points (default `48.0`). What is given
        /// as an item is as large as it is.
        ///
        /// # Panics
        ///
        /// If it is not positive and finite.
        #[track_caller]
        pub fn font_size(mut self, pt: f32) -> Self {
            assert!(
                pt.is_finite() && pt > 0.0,
                concat!(
                    "fernim: the font size of a ",
                    $what,
                    " must be positive and finite, got {}"
                ),
                pt
            );
            self.cells.font_size = pt;
            self
        }

        /// Sets the color of the numbers and the texts (default white).
        #[track_caller]
        pub fn color(mut self, color: impl fernim_core::item::IntoColor) -> Self {
            self.cells.color = color.into_color();
            self
        }

        /// Sets the space between two columns and between two rows.
        ///
        /// # Panics
        ///
        /// If one is negative or not finite.
        #[track_caller]
        pub fn gaps(mut self, across: f32, down: f32) -> Self {
            self.cells.set_gaps(across, down);
            self
        }
    };
}

/// A matrix: numbers, formulas or items in rows and columns, between brackets.
///
/// It takes its rows. A number is written as it is, and a text is a formula, as in
/// [`Tex`](struct@Tex):
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Matrix, TableHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let a = Matrix([[1, 2], [3, 4]]).on(&mut sc);
/// let b = Matrix([["a", "b^2"], ["sqrt(c)", "0"]]).brackets("(").shift(RIGHT * 4.0);
/// sc.play((Create(a), Create(b)));
/// sc.play(a.row(0).anim().color(YELLOW)); // 1 2
/// sc.play(a.column(1).anim().color(BLUE)); // 2 4
/// sc.play(Indicate(a.cell(1, 0))); // 3
/// ```
///
/// Rows and columns are counted from 0. `Tex("mat(1, 2; 3, 4)")` draws one too, in the middle of a
/// formula, but without its rows and columns.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Matrix {
    cells: Cells,
    brackets: String,
}

impl Matrix {
    /// The matrix with these rows, between square brackets.
    ///
    /// # Panics
    ///
    /// If there are no cells, or some row has more than another.
    #[track_caller]
    pub fn new<R, C>(rows: R) -> Self
    where
        R: IntoIterator<Item = C>,
        C: IntoIterator<Item: Into<Cell>>,
    {
        Self {
            cells: Cells::new("matrix", rows, (0.6, 0.35), Stroke::new(WHITE, 4.0)),
            brackets: "[".into(),
        }
    }
    cells_setters!("matrix");

    /// Sets the brackets, by the one that opens: `"["`, `"("`, `"|"` for a determinant, or `""` for
    /// none.
    ///
    /// # Panics
    ///
    /// If it is another.
    #[track_caller]
    pub fn brackets(mut self, open: &str) -> Self {
        assert!(
            matches!(open, "[" | "(" | "|" | ""),
            "fernim: the brackets of a matrix are \"[\", \"(\", \"|\" or \"\", got {open:?}"
        );
        self.brackets = open.into();
        self
    }

    /// Sets the paint and the width of the brackets (default white and `4.0`).
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.cells.stroke = Stroke::new(paint, width);
        self
    }

    fn draw_item(&self) -> TableItem {
        let c = &self.cells;
        let (cells, places) = c.draw(|source| {
            let tex = Tex::new(source).font_size(c.font_size).color(c.color);
            let mut v: VItem = match tex.try_build() {
                Ok(tex) => tex.into(),
                Err(e) => panic!("fernim: cannot typeset the cell {source:?} of a matrix: {e}"),
            };
            v.move_to(Vec3::ZERO);
            v
        });
        let em = c.font_size / 80.0;
        let half = places.height() / 2.0 + 0.2 * em;
        let x = places.width() / 2.0 + 0.25 * em;
        let foot = 0.22 * em;
        let left: Option<Vec<Vec3>> = match &*self.brackets {
            "[" => {
                let corners = [(foot, half), (0.0, half), (0.0, -half), (foot, -half)];
                let corners = corners.map(|(x, y)| Vec3::new(x, y, 0.0));
                let sides = corners.windows(2).flat_map(|s| line_bezier(s[0], s[1]));
                Some(sides.collect())
            }
            "(" => {
                let points = [
                    (foot, half),
                    (-foot, half / 2.0),
                    (-foot, -half / 2.0),
                    (foot, -half),
                ];
                Some(points.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec())
            }
            "|" => Some(line_bezier(Vec3::Y * half, Vec3::Y * -half).to_vec()),
            _ => None,
        };
        let lines = left.map_or(Vec::new(), |left| {
            let at = |side: f32| {
                let place = |p: &Vec3| Vec3::new(side * (x + foot - p.x), p.y, 0.0);
                left.iter().map(place).collect()
            };
            vec![at(-1.0), at(1.0)]
        });
        c.item(cells, lines)
    }
}

/// A table: texts, numbers or items in rows and columns, with lines between them.
///
/// It takes its rows. A text is as in [`Text`](struct@Text), where `$x^2$` is a formula:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{Table, TableHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let table = Table([["$x$", "$x^2$"], ["1", "1"], ["2", "4"]]).on(&mut sc);
/// sc.play(Create(table));
/// sc.play(table.row(0).anim().color(YELLOW));
/// let four = SurroundingRectangle(table.cell(2, 1)).on(&mut sc);
/// sc.play(Create(four));
/// ```
///
/// Rows and columns are counted from 0, and the headings are cells as the others. The texts of a
/// row are on the same line, and what is not a text of a single line is centered on it.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Table {
    cells: Cells,
    border: bool,
}

impl Table {
    /// The table with these rows, with lines between the cells and none around.
    ///
    /// # Panics
    ///
    /// If there are no cells, or some row has more than another.
    #[track_caller]
    pub fn new<R, C>(rows: R) -> Self
    where
        R: IntoIterator<Item = C>,
        C: IntoIterator<Item: Into<Cell>>,
    {
        let mut cells = Cells::new("table", rows, (0.8, 0.5), Stroke::new(WHITE, 2.0));
        cells.font_size = 36.0;
        Self {
            cells,
            border: false,
        }
    }
    cells_setters!("table");

    /// Draws lines around it too.
    pub fn border(mut self) -> Self {
        self.border = true;
        self
    }

    /// Sets the paint and the width of the lines (default white and `2.0`). With a width of `0`
    /// there are none.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.cells.stroke = Stroke::new(paint, width);
        self
    }

    fn draw_item(&self) -> TableItem {
        let c = &self.cells;
        let (cells, places) = c.draw(|source| {
            let text = Text::new(source).font_size(c.font_size).color(c.color);
            let text = match text.try_build() {
                Ok(text) => text,
                Err(e) => panic!("fernim: cannot typeset the cell {source:?} of a table: {e}"),
            };
            // by its line, and not by what hangs from its letters
            let line = match *text.baselines() {
                // a fraction goes by its middle
                [line] if text.root().height() < 2.0 * text.cap_height() => {
                    Some(line.y + text.cap_height() / 2.0)
                }
                _ => None,
            };
            let mut v: VItem = text.into();
            let middle = line.unwrap_or(v.center().y);
            let x = v.center().x;
            v.shift(Vec3::new(-x, -middle, 0.0));
            v
        });
        let (across, down) = (c.gaps.0 / 2.0, c.gaps.1 / 2.0);
        let (x, y) = (places.width() / 2.0 + across, places.height() / 2.0 + down);
        let ends = |border: bool, last: f32| border.then_some(last).into_iter();
        let rows = places.rows.windows(2).map(|r| (r[0].1 + r[1].0) / 2.0);
        let columns = places.columns.windows(2).map(|c| (c[0].1 + c[1].0) / 2.0);
        let rows = ends(self.border, y)
            .chain(rows)
            .chain(ends(self.border, -y));
        let columns = ends(self.border, -x)
            .chain(columns)
            .chain(ends(self.border, x));
        let line = |from: (f32, f32), to: (f32, f32)| {
            let at = |(x, y)| Vec3::new(x, y, 0.0);
            line_bezier(at(from), at(to)).to_vec()
        };
        let rows = rows.map(|at| line((-x, at), (x, at)));
        let columns = columns.map(|at| line((at, y), (at, -y)));
        c.item(cells, rows.chain(columns).collect())
    }
}

/// A drawn [`Matrix`](struct@Matrix) or [`Table`](struct@Table), which knows its rows and its
/// columns.
#[derive(Clone, Debug)]
pub struct TableItem {
    root: VItem,
    columns: usize,
}

impl TableItem {
    /// How many rows and columns it has.
    pub fn size(&self) -> (usize, usize) {
        let cells = self.root.children.get(CELLS);
        (
            cells.map_or(0, |c| c.children.len() / self.columns),
            self.columns,
        )
    }

    /// Where a cell is among the children of the root.
    fn path(&self, row: usize, column: usize) -> Result<[usize; 2], String> {
        let (rows, columns) = self.size();
        if row >= rows || column >= columns {
            return Err(format!(
                "there is no cell ({row}, {column}) in {rows} rows and {columns} columns, which \
                 are counted from 0"
            ));
        }
        Ok([CELLS, row * columns + column])
    }
}

impl Item for TableItem {
    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        self.describe()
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
        if how != "cell" {
            return Err(format!("a table has no {how:?}"));
        }
        let (row, column) = fernim_core::file::args(how, what)?;
        Ok(vec![self.path(row, column)?.to_vec()])
    }
}

impl Visual for TableItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        fernim_core::file::describe_made(&self.root).or_else(|_| self.root.describe())
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }

    fn cells(&self) -> Option<(usize, usize)> {
        Some((CELLS, self.columns))
    }
}

impl Interpolate for TableItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let near = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            columns: near.columns,
        }
    }
}

impl From<TableItem> for VItem {
    fn from(table: TableItem) -> VItem {
        table.root
    }
}

macro_rules! table_item {
    ($($t:ident)*) => {$(
        #[cfg(feature = "files")]
        impl fernim_core::file::Object for $t {
            const NAME: &'static str = stringify!($t);
            type Item = TableItem;
            fn draw(&self) -> TableItem {
                self.draw_item()
            }
        }

        impl IntoItem for $t {
            type Item = TableItem;
            fn into_item(self) -> TableItem {
                #[cfg(feature = "files")]
                {
                    fernim_core::file::made(self)
                }
                #[cfg(not(feature = "files"))]
                {
                    self.draw_item()
                }
            }
        }

        impl From<$t> for VItem {
            fn from(table: $t) -> VItem {
                table.into_item().root
            }
        }
    )*};
}
table_item!(Matrix Table);

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Handle<super::TableItem> {}
}

/// The parts of a [`Matrix`](struct@Matrix) or a [`Table`](struct@Table) that is in the scene, from
/// its handle. The rows and the columns are [`row`](Handle::row) and [`column`](Handle::column).
///
/// It cannot be implemented outside this crate.
pub trait TableHandleExt: Copy + sealed::Sealed {
    /// The cell in this row and this column, from 0, as a part.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{Matrix, TableHandleExt};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let m = sc.add(Matrix([[1, 2, 3], [4, 5, 6]]));
    /// sc.play(m.cell(1, 2).anim().color(RED)); // the 6
    /// ```
    ///
    /// # Panics
    ///
    /// Using it panics if there is no such cell.
    fn cell(self, row: usize, column: usize) -> Target<VItem>;

    /// All the cells, without the brackets or the lines.
    fn cells(self) -> Target<VItem>;

    /// The brackets of a matrix, or the lines of a table: first those between rows, from the top,
    /// and then those between columns.
    fn lines(self) -> Target<VItem>;
}

impl TableHandleExt for Handle<TableItem> {
    fn cell(self, row: usize, column: usize) -> Target<VItem> {
        let target = Target::new(move |sc| {
            let path = sc.get(self).path(row, column)?;
            let another = || "the table has turned into something else".to_owned();
            sc.try_resolve(self.part(&path)).ok_or_else(another)
        });
        #[cfg(feature = "files")]
        let target = target.said(self, "cell", fernim_core::file::json!([row, column]));
        target
    }

    fn cells(self) -> Target<VItem> {
        self.part(&[CELLS])
    }

    fn lines(self) -> Target<VItem> {
        self.part(&[LINES])
    }
}

/// Short for [`Matrix::new`].
#[allow(non_snake_case)]
#[track_caller]
pub fn Matrix<R, C>(rows: R) -> Matrix
where
    R: IntoIterator<Item = C>,
    C: IntoIterator<Item: Into<Cell>>,
{
    Matrix::new(rows)
}

/// Short for [`Table::new`].
#[allow(non_snake_case)]
#[track_caller]
pub fn Table<R, C>(rows: R) -> Table
where
    R: IntoIterator<Item = C>,
    C: IntoIterator<Item: Into<Cell>>,
{
    Table::new(rows)
}
