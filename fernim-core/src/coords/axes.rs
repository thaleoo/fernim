//! [`Axes`]: two number lines that cross, and an optional grid.

use super::Interval;
use super::axis::{
    Axis, AxisStyle, axis_marks, check_tick_size, interpolate_drawings, move_line, placed_group,
};
use super::pieces::{NumberFn, Numbers, draw_strokes, group_marks, marks_of, strokes_marks};
use super::scale::Scale;
use super::ticks::{Span, check_range};
use super::{CoordMap, CoordPoint, CoordSystem};
use crate::anim::{AnimBuilder, step};
use crate::item::IntoPaint;
use crate::item::{Interpolate, Item, Kept, RenderList, Stroke, VItem, Visual};
use crate::math::color::Color;
use crate::math::consts::{DOWN, LEFT};
use crate::scene::{FrameRect, Target};
use crate::timeline::Handle;
use glam::Vec3;
use std::sync::OnceLock;

mod complex;
#[cfg(feature = "files")]
mod saved;
pub use complex::ComplexPlane;
#[cfg(feature = "files")]
pub(crate) use complex::ComplexPlaneData;
#[cfg(feature = "files")]
pub(crate) use saved::AxesData;

// Children of the root.
const GRID: usize = 0;
const AXES: [usize; 2] = [1, 2];

// All of them, and their groups, start with the marks of the root: the corner
// of the box where both ranges start, the end of the x range and the end of
// the y range. The fourth one of an axis is where its line starts. The root
// and the axes repeat the corner until they have these many, so that none is
// taken for another, or for a `NumberLine`, after a `Transform`.
const ROOT_MARKS: usize = 5;
const AXES_MARKS: [usize; 2] = [6, 7];
const LINE_START: usize = 3;

/// A dark gray: the minus sign of a number to the left of the y axis lies on a
/// grid line, and has to stand out.
const GRID_COLOR: Color = Color::rgb(0.38, 0.38, 0.38);

/// The blue of the grid of a [`NumberPlane`](fn@NumberPlane).
pub(super) const PLANE_COLOR: Color = Color::rgb(0.16, 0.46, 0.62);

/// The most faded lines between two others.
pub(super) const MOST_FADED: usize = 99;
/// How the width and the opacity of a faded line compare with those of the others.
pub(super) const FADED: f32 = 0.5;

/// What each axis shows.
#[derive(Clone, Debug, PartialEq)]
struct Ranges {
    x: Span,
    y: Span,
}

#[derive(Clone, Debug)]
struct Options {
    size: (f32, f32),
    /// Whether the box is as large as the ranges, a unit for each unit.
    in_units: bool,
    style: AxisStyle,
    /// What draws the numbers of the y axis, if it is not what draws those of x.
    y_numbers: Option<NumberFn>,
    grid: bool,
    /// The stroke of the grid, if it is not the usual one.
    grid_stroke: Option<Stroke>,
    /// How many faded lines there are between two others.
    faded: usize,
    /// Numbers left out of each axis.
    exclude: [Vec<f32>; 2],
    labels: [Option<VItem>; 2],
}

impl Options {
    /// The layout: the box is centered at the origin. The arguments go from 0
    /// to 1 along each side.
    fn at(&self, x: f64, y: f64) -> Vec3 {
        let (w, h) = self.size;
        Vec3::new(w * (x as f32 - 0.5), h * (y as f32 - 0.5), 0.0)
    }

    /// The stroke of the lines of the grid that are not faded.
    fn grid_stroke(&self) -> Stroke {
        let usual = || Stroke::new(GRID_COLOR, (self.style.stroke.width / 2.0).min(1.0));
        self.grid_stroke.clone().unwrap_or_else(usual)
    }

    /// The marks of a new drawing, before it is taken anywhere.
    fn marks(&self) -> [Vec3; 3] {
        [self.at(0.0, 0.0), self.at(1.0, 0.0), self.at(0.0, 1.0)]
    }

    /// From the layout to the scene.
    fn map(&self, marks: [Vec3; 3]) -> CoordMap {
        let (w, h) = (f64::from(self.size.0) / 2.0, f64::from(self.size.1) / 2.0);
        CoordMap::new(marks, (-w, w), (-h, h))
    }

    fn axes<'a>(&'a self, r: &'a Ranges) -> [Axis<'a>; 2] {
        let (x, y) = (r.x.crossing(), r.y.crossing());
        [
            Axis {
                style: &self.style,
                numbers: self.style.numbers.as_ref(),
                span: &r.x,
                ends: [self.at(0.0, y), self.at(1.0, y)],
                side: DOWN,
                exclude: &self.exclude[0],
                zero: 1.0 - r.y.crosses_at_zero(),
                label: self.labels[0].as_ref(),
                in_space: false,
            },
            Axis {
                style: &self.style,
                numbers: self.y_numbers.as_ref().or(self.style.numbers.as_ref()),
                span: &r.y,
                ends: [self.at(x, 0.0), self.at(x, 1.0)],
                side: LEFT,
                exclude: &self.exclude[1],
                zero: 1.0 - r.x.crosses_at_zero(),
                label: self.labels[1].as_ref(),
                in_space: false,
            },
        ]
    }
}

/// The drawn axes.
#[derive(Clone, Debug)]
struct Built {
    root: VItem,
    /// The last marks the root had, for when it is no longer a pair of axes.
    marks: [Vec3; 3],
    numbers: [Numbers; 2],
    /// The ranges that are drawn.
    drawn: Ranges,
}

/// The marks of `root` if it is still a grid and two axes. Each of them may be
/// something else by now.
fn root_marks(root: &VItem) -> Option<[Vec3; 3]> {
    placed_group(root, ROOT_MARKS).filter(|_| root.children.len() >= 3)
}

impl Built {
    fn new(opts: &Options, ranges: &Ranges) -> Self {
        let marks = opts.marks();
        let mut grid = VItem::empty();
        if opts.grid {
            let mut lines = VItem::empty();
            lines.stroke = opts.grid_stroke();
            lines.marks = marks.to_vec();
            grid.children = vec![lines.clone(); 2];
            if opts.faded > 0 {
                lines.stroke.width *= FADED;
                lines.scale_opacity(FADED);
                grid.children.extend([lines.clone(), lines]);
            }
        }
        grid.stroke = opts.grid_stroke();
        grid.marks = marks.to_vec();
        let mut children = vec![grid];
        for (a, count) in opts.axes(ranges).iter().zip(AXES_MARKS) {
            let mut axis = a.build(marks, &opts.map(marks));
            axis.marks.push(a.ends[0]);
            axis.marks.resize(count, marks[0]);
            children.push(axis);
        }
        let mut root = VItem::group(children);
        root.marks = marks.to_vec();
        root.marks.resize(ROOT_MARKS, marks[0]);
        let mut built = Self {
            root,
            marks,
            numbers: [Numbers::new(), Numbers::new()],
            drawn: ranges.clone(),
        };
        built.draw(opts);
        for (axis, i) in opts.axes(ranges).iter().zip(AXES) {
            axis.add_label(&mut built.root.children[i]);
        }
        built
    }

    fn marks(&self) -> [Vec3; 3] {
        marks_of(&self.root, ROOT_MARKS).unwrap_or(self.marks)
    }

    /// Draws `ranges` where the box is now, unless they are drawn already.
    fn show(&mut self, opts: &Options, ranges: &Ranges) {
        if self.drawn != *ranges {
            self.drawn = ranges.clone();
            self.draw(opts);
        }
    }

    /// Draws the ranges in `drawn`. What is no longer an axis or a grid is
    /// left as it is.
    fn draw(&mut self, opts: &Options) {
        let Some(marks) = root_marks(&self.root) else {
            return;
        };
        draw_grid(&mut self.root.children[GRID], opts, &self.drawn, marks);
        let axes = opts.axes(&self.drawn);
        for (i, axis) in axes.iter().enumerate() {
            let v = &mut self.root.children[AXES[i]];
            if let Some(marks) = axis_marks(v, AXES_MARKS[i]) {
                move_line(v, LINE_START, opts.map(marks).c2p(axis.ends[0]));
                axis.draw(v, marks, &mut self.numbers[i], |m| opts.map(m));
            }
        }
    }
}

/// One line per tick, from side to side of the box, and the faded ones between
/// them. Those that fade outside it stay on its edge.
fn draw_grid(grid: &mut VItem, opts: &Options, r: &Ranges, marks: [Vec3; 3]) {
    if grid.stand_ins() > 0 {
        return; // it is turning into something else
    }
    let marks = group_marks(grid, strokes_marks(3), marks);
    // columns and rows, and then those that are faded
    for (i, group) in grid.children.iter_mut().take(4).enumerate() {
        if !group.is_group() {
            continue;
        }
        let is_column = i % 2 == 0;
        let span = if is_column { &r.x } else { &r.y };
        let ticks = if i < 2 {
            span.ticks()
        } else if span.scale().is_log() {
            let (width, height) = opts.size;
            span.small_ticks(if is_column { width } else { height }.into())
        } else {
            span.ticks_between(opts.faded)
        };
        let map = opts.map(group_marks(group, strokes_marks(3), marks));
        draw_strokes(group, &ticks, &map, |t| {
            let v = span.fraction(t.value).clamp(0.0, 1.0);
            if is_column {
                [[opts.at(v, 0.0), opts.at(v, 1.0)]]
            } else {
                [[opts.at(0.0, v), opts.at(1.0, v)]]
            }
        });
    }
}

/// Two axes with ticks and tips and, optionally, numbers, labels and a grid.
///
/// By default x goes from -6 to 6 and y from -3 to 3 with step 1, in a box of
/// 12 × 6 centered at the origin, so the coordinates are those of the scene.
/// The axes cross at 0 or, if a range does not contain it, at the end nearest
/// to 0.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes().x_range(-3.0..=3.0, 1.0).y_range(0.0..=9.0, 3.0).size(8.0, 5.0));
/// let dot = sc.add(Dot(ORIGIN));
/// sc.always(dot, move |dot, cx| {
///     let p = cx.get(axes).c2p(2.0, 4.0);
///     dot.move_to(p);
/// });
/// sc.play(axes.anim().x_range(-4.0..=4.0, 1.0).y_range(0.0..=16.0, 4.0));
/// assert!((sc.get(axes).c2p(4.0, 16.0) - Vec3::new(4.0, 2.5, 0.0)).length() < 1e-4);
/// ```
///
/// # Parts
///
/// The root has three children: the grid, the x axis and the y axis.
///
/// - The grid has the group of lines across the x axis and that of lines
///   across the y axis, and then, if there are [`faded_lines`](Self::faded_lines),
///   the same two groups of those. Without a grid it is empty.
/// - Each axis has the children of a [`NumberLine`](struct@super::NumberLine#parts):
///   line, ticks, numbers and tip. On a [logarithmic](Axes::x_log) one, the
///   smaller ticks go after the others. So the numbers of the x axis are
///   `axes.part(&[1, 2])`. A label, if there is one, comes after them:
///   `axes.part(&[1, 4])` is that of the x axis. Any item added there moves
///   with the line too.
///
/// [`x_axis`](Handle::x_axis) and [`y_axis`](Handle::y_axis) give a whole axis.
///
/// # Changing the ranges
///
/// `axes.anim().x_range(..).y_range(..)` animates them, and
/// [`set_x_range`](Self::set_x_range) and [`set_y_range`](Self::set_y_range)
/// change them at once. The box stays where it is, wherever it has been moved.
/// Ticks, numbers and grid are drawn again as in a
/// [`NumberLine`](struct@super::NumberLine#changing-the-range), with the same rules
/// for styles and fades, and each axis moves to where the 0 of the other is.
/// An axis that was moved or colored on its own stays so.
///
/// To make other items follow the axes, see
/// [`Scene::attach`](crate::scene::Scene::attach) and
/// [`Scene::pin`](crate::scene::Scene::pin).
///
/// # After a `Transform`
///
/// As in a [`NumberLine`](struct@super::NumberLine#after-a-transform), a
/// [`Transform`](struct@crate::anim::Transform) changes the drawing and not the
/// ranges, and axes turned into something else keep their last coordinates.
/// Between axes of different size use
/// [`ReplacementTransform`](struct@crate::anim::ReplacementTransform): after a
/// `Transform`, a change of range squashes the numbers. What is linked to the
/// old axes goes with them and stays there, but does not follow the new ones:
/// replace it too, or link it to them, as shown there.
#[derive(Clone, Debug)]
pub struct Axes {
    opts: Options,
    ranges: Ranges,
    /// Where the drawing was, if an option has dropped it.
    kept: Option<Kept>,
    built: OnceLock<Built>,
}

impl Default for Axes {
    fn default() -> Self {
        Self::new()
    }
}

impl Axes {
    /// White axes with ticks and tips and without numbers: x from -6 to 6 and
    /// y from -3 to 3, with step 1, in a box of 12 × 6.
    pub fn new() -> Self {
        Self {
            opts: Options {
                size: (12.0, 6.0),
                in_units: false,
                style: AxisStyle::new(true),
                y_numbers: None,
                grid: false,
                grid_stroke: None,
                faded: 0,
                exclude: [Vec::new(), Vec::new()],
                labels: [None, None],
            },
            ranges: Ranges {
                x: Span::of(Scale::Linear, -6.0, 6.0, 1.0),
                y: Span::of(Scale::Linear, -3.0, 3.0, 1.0),
            },
            kept: None,
            built: OnceLock::new(),
        }
    }

    /// Axes for a plane, with a grid; see [`NumberPlane`](fn@super::NumberPlane).
    pub fn number_plane() -> Self {
        let plane = Self::new().ticks(false).tips(false);
        let mut plane = plane.grid_stroke(PLANE_COLOR, 2.0);
        plane.opts.in_units = true;
        plane.opts.style.beside_lines = true;
        plane.x_range(-8.0..=8.0, 1.0).y_range(-4.0..=4.0, 1.0)
    }

    /// Changes an option, which drops the drawing. What was done to that is done to the next one.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        if let Some(b) = self.built.take() {
            self.kept = Some(Kept::between_flat(&b.root, self.opts.marks(), b.marks()));
        }
        f(&mut self.opts);
        if self.opts.in_units {
            let length = |span: &Span| (span.ends().1 - span.ends().0) as f32;
            self.opts.size = (length(&self.ranges.x), length(&self.ranges.y));
        }
        self
    }

    /// Sets the first and last x and the distance between ticks, which are at
    /// the multiples of `step`.
    ///
    /// Like the other builder methods, it goes before or after the axes are moved and painted:
    /// they are drawn anew, and all of that is done to them again. What was changed by hand,
    /// with `root_mut`, only keeps its place: for that, use
    /// [`set_x_range`](Self::set_x_range).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes().color(RED).to_edge(LEFT, 0.5).x_range(0.0..=4.0, 1.0).size(5.0, 3.0);
    /// let same = Axes().x_range(0.0..=4.0, 1.0).size(5.0, 3.0).color(RED).to_edge(LEFT, 0.5);
    /// assert_eq!(axes.root(), same.root());
    /// ```
    ///
    /// # Panics
    ///
    /// If the range is empty, `step <= 0`, any of them is not finite or there would
    /// be more than 100 000 ticks.
    #[track_caller]
    pub fn x_range(mut self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        self.ranges.x = Span::of(self.ranges.x.scale(), min, max, step);
        self.with(|_| ())
    }

    /// Like [`x_range`](Self::x_range), for y.
    ///
    /// # Panics
    ///
    /// Like [`x_range`](Self::x_range).
    #[track_caller]
    pub fn y_range(mut self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        self.ranges.y = Span::of(self.ranges.y.scale(), min, max, step);
        self.with(|_| ())
    }

    /// Makes the x axis logarithmic with base 10: from each tick to the next one, x is ten times as
    /// large. For another base there is [`x_log_base`](Self::x_log_base).
    ///
    /// The range is still that of the numbers that are seen, and its `step` is how many powers
    /// there are from a tick to the next: `1.0` for all of them. Between two powers, if there is
    /// room, there are smaller ticks at 2, 3... 9 times the first one. Without a range of its own, it
    /// goes from 1 to 1000.
    ///
    /// What is drawn on the axes is where its coordinates are: `x.powi(2)` is a straight line if
    /// both axes are logarithmic. What has an `x` of 0 or less is nowhere, and is not seen.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = Axes().x_log().x_range(1.0..=1e6, 1.0).y_range(0.0..=6.0, 1.0).on(&mut sc);
    /// // 1000 is halfway from 1 to a million
    /// assert!((sc.get(axes).c2p(1000.0, 3.0)).length() < 1e-4);
    /// sc.play(Create(axes.plot(|x| x.log10())));
    /// sc.play(axes.anim().x_range(0.01..=100.0, 1.0));
    /// ```
    ///
    /// # Panics
    ///
    /// If it has a range with 0 or negative numbers, or whose step is not a whole number of powers.
    #[track_caller]
    pub fn x_log(self) -> Self {
        self.x_log_base(10.0)
    }

    /// Makes the y axis logarithmic, like [`x_log`](Self::x_log).
    ///
    /// # Panics
    ///
    /// Like [`x_log`](Self::x_log).
    #[track_caller]
    pub fn y_log(self) -> Self {
        self.y_log_base(10.0)
    }

    /// Makes the x axis logarithmic, like [`x_log`](Self::x_log), with ticks at the powers of
    /// `base`. There are smaller ones between them if it is a whole number.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// // 1, 2, 4, 8, 16
    /// let axes = Axes().x_log_base(2.0).x_range(1.0..=16.0, 1.0);
    /// assert_eq!(axes.root().children[1].children[1].children.len(), 5);
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`x_log`](Self::x_log), and if `base` is not finite or not greater than 1.
    #[track_caller]
    pub fn x_log_base(mut self, base: f32) -> Self {
        let usual = [Self::new(), Self::number_plane()].map(|a| a.ranges.x);
        self.ranges.x = self.ranges.x.on_log(Scale::log(base), &usual);
        self.with(|_| ())
    }

    /// Makes the y axis logarithmic, like [`x_log_base`](Self::x_log_base).
    ///
    /// # Panics
    ///
    /// Like [`x_log_base`](Self::x_log_base).
    #[track_caller]
    pub fn y_log_base(mut self, base: f32) -> Self {
        let usual = [Self::new(), Self::number_plane()].map(|a| a.ranges.y);
        self.ranges.y = self.ranges.y.on_log(Scale::log(base), &usual);
        self.with(|_| ())
    }

    /// Sets the width and height of the box that the ranges fill (default
    /// 12 × 6). Tips, numbers and labels stick out of it, and so do the ticks
    /// of an axis at its edge.
    ///
    /// # Panics
    ///
    /// If either is not positive and finite.
    #[track_caller]
    pub fn size(self, width: f32, height: f32) -> Self {
        let ok = |s: f32| s.is_finite() && s > 0.0;
        assert!(
            ok(width) && ok(height),
            "fernim: the size of Axes must be positive and finite, got {width} x {height}"
        );
        self.with(|o| (o.size, o.in_units) = ((width, height), false))
    }

    /// Sets the paint of lines, ticks and tips, and the width of lines and
    /// ticks (default white, 2). The grid has its own color and at most half
    /// that width. Numbers have their own style.
    #[track_caller]
    pub fn stroke(self, paint: impl IntoPaint, width: f32) -> Self {
        self.with(|o| {
            o.style.stroke.paint = paint.into_paint();
            o.style.stroke.width = width;
        })
    }

    /// Whether there are ticks (default `true`).
    pub fn ticks(self, show: bool) -> Self {
        self.with(|o| o.style.ticks = show)
    }

    /// How far ticks reach to each side of their axis (default 0.1).
    ///
    /// # Panics
    ///
    /// If `size` is negative or not finite.
    #[track_caller]
    pub fn tick_size(self, size: f32) -> Self {
        check_tick_size(size);
        self.with(|o| o.style.tick_size = size)
    }

    /// Whether there is an arrow tip after the end of each range (default
    /// `true`).
    pub fn tips(self, show: bool) -> Self {
        self.with(|o| o.style.tip = show)
    }

    /// Draws a grid behind the axes, with a line at every tick.
    pub fn grid(self) -> Self {
        self.with(|o| o.grid = true)
    }

    /// Shows the grid with lines of this paint and width. By default they are of a dark gray
    /// and half as wide as those of the axes, and never more than 1.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes().grid_stroke(TEAL, 1.5);
    /// let columns = &axes.root().children[0].children[0].children;
    /// assert_eq!(columns[0].stroke, Stroke::new(TEAL, 1.5));
    /// ```
    #[track_caller]
    pub fn grid_stroke(self, paint: impl IntoPaint, width: f32) -> Self {
        let stroke = Stroke::new(paint, width);
        self.with(|o| (o.grid, o.grid_stroke) = (true, Some(stroke)))
    }

    /// Shows the grid with `n` fainter lines between each two of the others (default `0`).
    /// They have half their width and half their opacity.
    ///
    /// `n` counts the lines, not the parts: with `1` there is one halfway between each two.
    /// If there would be more than 100 000 of them along an axis, they are not drawn. Along a
    /// [logarithmic](Self::x_log) one they are where its small ticks are, for any `n` but 0.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes().x_range(0.0..=3.0, 1.0).faded_lines(1);
    /// // at 0.5, 1.5 and 2.5
    /// assert_eq!(axes.root().children[0].children[2].children.len(), 3);
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than 99.
    #[track_caller]
    pub fn faded_lines(self, n: usize) -> Self {
        assert!(
            n <= MOST_FADED,
            "fernim: at most {MOST_FADED} faded lines fit between two of a grid, got {n}"
        );
        self.with(|o| (o.grid, o.faded) = (true, n))
    }

    /// Leaves out these numbers of the x axis. Their ticks stay.
    pub fn exclude_x(self, numbers: impl IntoIterator<Item = f32>) -> Self {
        self.with(|o| o.exclude[0] = numbers.into_iter().collect())
    }

    /// Leaves out these numbers of the y axis. Their ticks stay.
    pub fn exclude_y(self, numbers: impl IntoIterator<Item = f32>) -> Self {
        self.with(|o| o.exclude[1] = numbers.into_iter().collect())
    }

    /// Draws a number at each tick with `f`, below the x axis and to the left
    /// of the y axis. `f` gets the value and the decimals that the step needs;
    /// see [`NumberLine::numbers_with`](super::NumberLine::numbers_with).
    ///
    /// Both axes leave out the 0 if they cross there. If they cross elsewhere,
    /// the number at the crossing is drawn, and the other axis may run through
    /// it; [`exclude_x`](Self::exclude_x) and [`exclude_y`](Self::exclude_y)
    /// leave it out.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes().numbers_with(|_, _| Dot(ORIGIN).into());
    /// let count = |axis: usize| axes.root().children[axis].children[2].children.len();
    /// assert_eq!((count(1), count(2)), (12, 6));
    /// ```
    pub fn numbers_with(self, f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static) -> Self {
        self.with(|o| o.style.numbers = Some(NumberFn::new(f)))
    }

    /// Like [`numbers_with`](Self::numbers_with), for what a file can name.
    #[doc(hidden)]
    pub fn numbers_styled(
        self,
        name: &'static str,
        font_size: f32,
        f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
    ) -> Self {
        self.with(|o| o.style.numbers = Some(NumberFn::styled(name, font_size, f)))
    }

    /// Puts `label` to the right of the x axis, past its tip. It keeps its size
    /// and style, and stays at the end when the ranges change. With numbers, a
    /// tall one is raised so that it does not reach down to them.
    ///
    /// At the default size, labels up to 0.7 wide fit in the frame; for a
    /// longer one make the axes narrower. For labels from text, `fernim-text`
    /// has `x_label("x")` and `labels("x", "y")`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes().x_label_with(Dot(ORIGIN)).y_label_with(Square(0.2));
    /// let (x, y) = (&axes.root().children[1], &axes.root().children[2]);
    /// assert!(x.children[4].left().x > 6.25);
    /// assert!(y.children[4].bottom().y > 3.25);
    /// ```
    pub fn x_label_with(self, label: impl Into<VItem>) -> Self {
        self.with(|o| o.labels[0] = Some(label.into()))
    }

    /// Puts `label` above the y axis, past its tip, like
    /// [`x_label_with`](Self::x_label_with). At the default size, labels up to 0.6 high
    /// fit in the frame, and up to 2.2 wide if the y axis is at one side.
    pub fn y_label_with(self, label: impl Into<VItem>) -> Self {
        self.with(|o| o.labels[1] = Some(label.into()))
    }

    /// The point of the scene at the coordinates `(x, y)`, also outside the
    /// ranges. For many points, [`coord_map`](CoordSystem::coord_map) once is
    /// faster.
    pub fn c2p(&self, x: f32, y: f32) -> Vec3 {
        self.coord_map().c2p(Vec3::new(x, y, 0.0))
    }

    /// The coordinates of the point `p` of the scene, projected onto the plane
    /// of the axes, or `None` if the axes are squashed into a line or a point.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut axes = Axes();
    /// axes.root_mut().shift(UP);
    /// let (x, y) = axes.p2c(ORIGIN).unwrap();
    /// assert!(x.abs() < 1e-4 && (y + 1.0).abs() < 1e-4);
    /// ```
    pub fn p2c(&self, p: Vec3) -> Option<(f32, f32)> {
        self.coord_map().p2c(p).map(|c| (c.x, c.y))
    }

    /// Changes the x range at once; see
    /// [the type](struct@Axes#changing-the-ranges).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut axes = Axes();
    /// axes.root_mut().shift(UP);
    /// axes.set_x_range(0.0..=1.0, 0.25);
    /// assert!((axes.c2p(1.0, 0.0) - (RIGHT * 6.0 + UP)).length() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`x_range`](Self::x_range).
    #[track_caller]
    pub fn set_x_range(&mut self, range: impl Into<Interval>, step: f32) {
        let Interval(min, max) = range.into();
        self.ranges.x = Span::of(self.ranges.x.scale(), min, max, step);
        self.draw_ranges();
    }

    /// Changes the y range at once, like [`set_x_range`](Self::set_x_range).
    ///
    /// # Panics
    ///
    /// Like [`x_range`](Self::x_range).
    #[track_caller]
    pub fn set_y_range(&mut self, range: impl Into<Interval>, step: f32) {
        let Interval(min, max) = range.into();
        self.ranges.y = Span::of(self.ranges.y.scale(), min, max, step);
        self.draw_ranges();
    }

    /// Brings the drawing up to date with the ranges, if there is one.
    fn draw_ranges(&mut self) {
        if let Some(b) = self.built.get_mut() {
            b.show(&self.opts, &self.ranges);
            // the root may look the same with other ranges
            #[cfg(feature = "files")]
            crate::file::forget(&mut b.root);
        }
    }

    fn get(&self) -> &Built {
        self.built.get_or_init(|| {
            let mut built = Built::new(&self.opts, &self.ranges);
            if let Some(kept) = &self.kept {
                kept.put(&mut built.root);
            }
            built
        })
    }
}

impl Item for Axes {
    crate::anim::fields::mixed!();

    #[cfg(feature = "files")]
    fn coords(&self) -> Option<super::CoordMap> {
        Some(super::CoordSystem::coord_map(self))
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(self.root());
    }

    crate::anim::fields::saved_visual!();

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &serde_json::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use crate::file::{args as arg, no_step};
        Ok(match name {
            "x_range" => {
                let (min, max, step) = arg(name, args)?;
                b.x_range(min..=max, step)
            }
            "y_range" => {
                let (min, max, step) = arg(name, args)?;
                b.y_range(min..=max, step)
            }
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for Axes {
    fn coordinate_marks(&self) -> usize {
        3
    }

    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        saved::describe(self)
    }

    fn root(&self) -> &VItem {
        &self.get().root
    }

    fn root_mut(&mut self) -> &mut VItem {
        self.get();
        let b = self.built.get_mut().expect("just built");
        // Every edit comes through here, including the one that turns the
        // axes into something without marks.
        b.marks = b.marks();
        &mut b.root
    }
}

impl CoordSystem for Axes {
    fn coord_map(&self) -> CoordMap {
        let (x, y) = (self.ranges.x.ends(), self.ranges.y.ends());
        let map = CoordMap::new(self.get().marks(), x, y);
        let map = map.scaled([self.ranges.x.scale(), self.ranges.y.scale(), Scale::Linear]);
        map.placed_as(self.root())
    }
}

impl From<Axes> for VItem {
    fn from(a: Axes) -> VItem {
        #[allow(unused_mut)]
        let mut v = a.root().clone();
        #[cfg(feature = "files")]
        if let Ok(data) = AxesData::of(&a) {
            crate::file::remember_before(&mut v, data);
        }
        v
    }
}

impl Interpolate for Axes {
    /// Interpolates place and style, and the ranges as their animation does.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let a = Axes().x_range(0.0..=10.0, 1.0);
    /// let b = Axes().x_range(0.0..=20.0, 1.0);
    /// assert_eq!(a.interpolate(&b, 0.5).coord_map().x_range(), (0.0, 15.0));
    /// ```
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        // With the same ranges in both, only place and style are left.
        let ranges = Ranges {
            x: self.ranges.x.blend(&other.ranges.x, t.into()),
            y: self.ranges.y.blend(&other.ranges.y, t.into()),
        };
        let (mut out, mut to) = (self.clone(), other.clone());
        for a in [&mut out, &mut to] {
            a.get();
            // between two scales there are no ranges: each one keeps its own
            for (own, both) in [(&mut a.ranges.x, &ranges.x), (&mut a.ranges.y, &ranges.y)] {
                if own.scale() == both.scale() {
                    *own = both.clone();
                }
            }
            a.draw_ranges();
        }
        let (a, b) = (out.get(), to.get());
        let (from, to_marks) = (a.marks(), b.marks());
        let built = Built {
            root: interpolate_drawings(
                &a.root,
                &b.root,
                t,
                |v| root_marks(v).is_some(),
                |v| &mut v.children[AXES[0]..=AXES[1]],
            ),
            marks: std::array::from_fn(|i| from[i].lerp(to_marks[i], t)),
            numbers: std::array::from_fn(|i| a.numbers[i].interpolate(&b.numbers[i], t)),
            drawn: ranges.clone(),
        };
        let mix = |a: f32, b: f32| a + (b - a) * t.clamp(0.0, 1.0);
        let (from, to) = (&self.opts, &other.opts);
        out.opts.size = (mix(from.size.0, to.size.0), mix(from.size.1, to.size.1));
        out.opts.style.tick_size = mix(from.style.tick_size, to.style.tick_size);
        out.ranges = ranges;
        out.built = OnceLock::from(built);
        out
    }
}

impl AnimBuilder<Axes> {
    /// Animates the x range; see [the type](struct@Axes#changing-the-ranges).
    ///
    /// It goes together with [`y_range`](Self::y_range) and the other steps in
    /// any order: the ranges change after the others have acted. Of two
    /// changes of the same range in one builder, only the last one counts.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// sc.play(axes.anim().x_range(0.0..=100.0, 10.0).y_range(0.0..=1.0, 0.5).color(BLUE));
    /// let map = sc.get(axes).coord_map();
    /// assert_eq!((map.x_range(), map.y_range()), ((0.0, 100.0), (0.0, 1.0)));
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`Axes::x_range`].
    #[track_caller]
    pub fn x_range(self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        check_range(min, max, step);
        step!(self, x_range(min, max, step), {
            self.final_op("x_range", move |start, a, out| {
                let to = Span::of(start.ranges.x.scale(), min, max, step);
                out.ranges.x = start.ranges.x.blend(&to, a.into());
            })
            .draw_ranges()
        })
    }

    /// Animates the y range, like [`x_range`](Self::x_range).
    ///
    /// # Panics
    ///
    /// Like [`Axes::x_range`].
    #[track_caller]
    pub fn y_range(self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        check_range(min, max, step);
        step!(self, y_range(min, max, step), {
            self.final_op("y_range", move |start, a, out| {
                let to = Span::of(start.ranges.y.scale(), min, max, step);
                out.ranges.y = start.ranges.y.blend(&to, a.into());
            })
            .draw_ranges()
        })
    }

    /// Draws once, after both ranges have changed.
    fn draw_ranges(self) -> Self {
        self.final_op("draw_ranges", |_, _, out| out.draw_ranges())
    }
}

impl Handle<Axes> {
    /// The coordinates `(x, y)` of these axes, wherever they are when an
    /// animation or the scene uses the result; see [`CoordPoint`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes().x_range(0.0..=3.0, 1.0));
    /// let dot = sc.add(Dot(ORIGIN).pin(axes.at(1.0, 2.0)));
    /// sc.play((
    ///     axes.anim().x_range(0.0..=9.0, 3.0),
    ///     dot.anim().move_to(axes.at(9.0, 3.0)),
    /// ));
    /// assert!((sc.get(dot).center() - sc.get(axes).c2p(9.0, 3.0)).length() < 1e-4);
    /// ```
    pub fn at(self, x: f32, y: f32) -> CoordPoint {
        CoordPoint::new(self, Vec3::new(x, y, 0.0))
    }

    /// The x axis, with its ticks, numbers, tip and label, to animate it on its
    /// own.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes());
    /// sc.play(axes.x_axis().anim().color(RED));
    /// sc.play(axes.anim().x_range(0.0..=5.0, 1.0)); // still red
    /// assert_eq!(sc.get(axes).root().children[1].children[0].stroke.paint, RED.into());
    /// ```
    pub fn x_axis(self) -> Target<VItem> {
        self.part(&[AXES[0]])
    }

    /// The y axis, like [`x_axis`](Self::x_axis).
    pub fn y_axis(self) -> Target<VItem> {
        self.part(&[AXES[1]])
    }
}

crate::short::short! {
    Axes () -> Axes;
}

/// A plane with its grid: [`Axes`](struct@Axes) with a blue grid and neither ticks nor tips, in
/// which a unit of each axis is one of the scene.
///
/// By default x goes from -8 to 8 and y from -4 to 4, which covers a 16:9 frame. With another
/// [`x_range`](Axes::x_range) or [`y_range`](Axes::y_range) it is as long as the range is, until
/// it is given a [`size`](Axes::size). A later change of the range, as with
/// `plane.anim().x_range(..)`, keeps the box, as in any other axes.
///
/// It gives an `Axes`, so it has all that they have: `at`, `plot`, `anim().x_range(..)`,
/// [`grid_stroke`](Axes::grid_stroke), [`faded_lines`](Axes::faded_lines), and the numbers and
/// labels of `fernim-text`. Its numbers go below and to the left of their lines, so that no
/// line goes through them.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let plane = NumberPlane().faded_lines(1).on(&mut sc);
/// let v = Vector((2.0, 1.0)).color(YELLOW).attach(plane).on(&mut sc);
/// sc.play((Create(plane), Create(v)));
/// // the vector goes with the plane
/// sc.play(plane.anim().apply_matrix([[1.0, 1.0], [0.0, 1.0]]));
/// assert!((sc.get(plane).c2p(2.0, 1.0) - Vec3::new(3.0, 1.0, 0.0)).length() < 1e-4);
/// ```
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn NumberPlane() -> Axes {
    Axes::number_plane()
}
