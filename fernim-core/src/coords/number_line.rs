//! [`NumberLine`]: a line with coordinates, ticks and numbers.

use super::Interval;
use super::axis::{Axis, AxisStyle, axis_marks, check_tick_size, interpolate_drawings};
use super::map::{project, to_f32};
use super::pieces::{NumberFn, Numbers, marks_of};
use super::scale::Scale;
use super::ticks::{Span, check_range};
use super::{CoordMap, CoordPoint, CoordSystem};
use crate::anim::{AnimBuilder, step};
use crate::item::IntoPaint;
use crate::item::{Interpolate, Item, Kept, RenderList, VItem, Visual};
use crate::math::consts::{DOWN, LEFT, RIGHT, UP};
use crate::scene::FrameRect;
use crate::timeline::Handle;
use glam::{DVec3, Vec3};
use std::sync::OnceLock;

/// How many marks the root has: the two ends of the range and the first one
/// moved a unit across the line.
const LINE_MARKS: usize = 3;

#[cfg(feature = "files")]
mod saved;
#[cfg(feature = "files")]
pub(crate) use saved::NumberLineData;

#[derive(Clone, Debug)]
struct Options {
    length: f32,
    style: AxisStyle,
    exclude: Vec<f32>,
    label: Option<VItem>,
}

impl Options {
    /// The layout: the line is centered at the origin, along x.
    fn axis<'a>(&'a self, span: &'a Span) -> Axis<'a> {
        let half = self.length / 2.0;
        Axis {
            style: &self.style,
            numbers: self.style.numbers.as_ref(),
            span,
            ends: [LEFT * half, RIGHT * half],
            side: DOWN,
            exclude: &self.exclude,
            zero: 1.0,
            label: self.label.as_ref(),
            in_space: false,
        }
    }

    /// The marks of a new drawing, before it is taken anywhere.
    fn marks(&self) -> [Vec3; 3] {
        let [start, end] = [LEFT, RIGHT].map(|way| way * (self.length / 2.0));
        [start, end, start + UP]
    }

    /// From the layout to the scene.
    fn map(&self, marks: [Vec3; 3]) -> CoordMap {
        let half = f64::from(self.length) / 2.0;
        CoordMap::new(marks, (-half, half), (0.0, 1.0))
    }
}

/// The drawn line.
#[derive(Clone, Debug)]
struct Built {
    root: VItem,
    /// The last marks the root had, for when it is no longer a line.
    marks: [Vec3; 3],
    numbers: Numbers,
}

impl Built {
    fn new(opts: &Options, span: &Span) -> Self {
        let axis = opts.axis(span);
        let marks = opts.marks();
        let mut built = Self {
            root: axis.build(marks, &opts.map(marks)),
            marks,
            numbers: Numbers::new(),
        };
        built.draw_range(opts, span);
        axis.add_label(&mut built.root);
        built
    }

    fn marks(&self) -> [Vec3; 3] {
        marks_of(&self.root, LINE_MARKS).unwrap_or(self.marks)
    }

    /// Draws the ticks and numbers of `span` where the line is now. If the
    /// root is no longer a line, it is left as it is.
    fn draw_range(&mut self, opts: &Options, span: &Span) {
        if let Some(marks) = axis_marks(&self.root, LINE_MARKS) {
            let axis = opts.axis(span);
            axis.draw(&mut self.root, marks, &mut self.numbers, |m| opts.map(m));
        }
    }
}

/// A line with coordinates, a tick at every multiple of its step and,
/// optionally, numbers, a tip and a label.
///
/// By default it goes from -6 to 6 with step 1 and is 12 long, centered at the
/// origin, so the coordinate `x` is at `RIGHT * x`.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let line = sc.add(NumberLine().range(0.0..=10.0, 1.0).length(5.0));
/// let dot = sc.add(Dot(sc.get(line).n2p(4.0)));
/// sc.always(dot, move |dot, cx| {
///     let p = cx.get(line).n2p(4.0);
///     dot.move_to(p);
/// });
/// sc.play(line.anim().range(0.0..=20.0, 5.0).shift(UP));
/// assert!((sc.get(line).n2p(20.0) - (RIGHT * 2.5 + UP)).length() < 1e-4);
/// ```
///
/// # Parts
///
/// The root has four children: the line, the group of ticks, the group of
/// numbers and the tip. What is not shown is empty. To color only the
/// numbers: `line.part(&[2]).anim().color(YELLOW)`. A label is a fifth
/// child, `line.part(&[4])`, and exists only if it was set.
///
/// # Changing the range
///
/// `line.anim().range(..)` animates it and [`set_range`](Self::set_range)
/// changes it at once. The line stays where it is, wherever it has been moved,
/// and ticks and numbers are drawn again.
///
/// - Ticks have the style of their group; that of a single tick is lost.
/// - Numbers that were there keep their style, and new ones take the changes
///   made to the group.
/// - [`Scene::remove`](crate::scene::Scene::remove) on `line.part(&[2, 3])`
///   hides whatever number is in that position; to leave out a value use
///   [`exclude`](Self::exclude).
/// - If an updater changes the range during a [`Create`](struct@crate::anim::Create)
///   or a [`Write`](struct@crate::anim::Write), the ticks are drawn whole.
///
/// During the animation, the ticks that both steps have stay and the others
/// fade. Those that an end of the range reaches or leaves behind fade just
/// outside it, in the quarter of a step next to the end. In a large zoom, the
/// step that would fill the line with numbers fades out sooner; its round
/// multiples stay until the other step has a tick in the range. A number whose
/// text changes, as from `1` to `1.0`, disappears in the first half and comes
/// back in the second.
///
/// Numbers also wait until there is room for them along the line, and those of
/// the other step stay meanwhile. Once the animation ends all of them are
/// shown, even if they overlap.
///
/// # After a `Transform`
///
/// A [`Transform`](struct@crate::anim::Transform) changes the drawing, not the range.
/// After one into another line, use `.range(..)` to take its range too. If the
/// line becomes something else, such as a circle, its coordinates stay where
/// they last were, and changing the range no longer draws anything. Between
/// lines of different length use
/// [`ReplacementTransform`](struct@crate::anim::ReplacementTransform): after a
/// `Transform`, a change of range squashes or stretches the numbers. What is
/// linked to the old line stays where that went, and does not follow the new
/// one.
#[derive(Clone, Debug)]
pub struct NumberLine {
    opts: Options,
    span: Span,
    /// Where the drawing was, if an option has dropped it.
    kept: Option<Kept>,
    built: OnceLock<Built>,
}

impl Default for NumberLine {
    fn default() -> Self {
        Self::new()
    }
}

impl NumberLine {
    /// A white line from -6 to 6 with step 1, 12 long, with ticks and without
    /// numbers or tip.
    pub fn new() -> Self {
        Self {
            opts: Options {
                length: 12.0,
                style: AxisStyle::new(false),
                exclude: Vec::new(),
                label: None,
            },
            span: Span::of(Scale::Linear, -6.0, 6.0, 1.0),
            kept: None,
            built: OnceLock::new(),
        }
    }

    /// Changes an option, which drops the drawing. What was done to that is done to the next one.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        if let Some(b) = self.built.take() {
            self.kept = Some(Kept::between_flat(&b.root, self.opts.marks(), b.marks()));
        }
        f(&mut self.opts);
        self
    }

    /// Sets the first and last coordinate and the distance between ticks,
    /// which are at the multiples of `step`: `range(3.0..=7.0, 2.0)` has them at
    /// 4 and 6.
    ///
    /// Like the other builder methods, it goes before or after the line is moved and painted:
    /// it is drawn anew, and all of that is done to it again. What was changed by hand, with
    /// `root_mut`, only keeps its place: for that, use [`set_range`](Self::set_range).
    ///
    /// # Panics
    ///
    /// If the range is empty, `step <= 0`, any of them is not finite or there would
    /// be more than 100 000 ticks.
    #[track_caller]
    pub fn range(mut self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        self.span = Span::of(self.span.scale(), min, max, step);
        self.with(|_| ())
    }

    /// Makes it logarithmic with base 10: from each tick to the next one, numbers are ten times as
    /// large. For another base there is [`log_base`](Self::log_base).
    ///
    /// It is as [`Axes::x_log`](super::Axes::x_log) says, so the `step` of its range counts powers,
    /// and without a range of its own it goes from 1 to 1000.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let line = NumberLine().log().range(1.0..=100.0, 1.0);
    /// assert!(line.n2p(10.0).length() < 1e-4);
    /// assert!((line.p2n(ORIGIN).unwrap() - 10.0).abs() < 1e-4);
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`Axes::x_log`](super::Axes::x_log).
    #[track_caller]
    pub fn log(self) -> Self {
        self.log_base(10.0)
    }

    /// Makes it logarithmic, like [`log`](Self::log), with ticks at the powers of `base`.
    ///
    /// # Panics
    ///
    /// Like [`Axes::x_log_base`](super::Axes::x_log_base).
    #[track_caller]
    pub fn log_base(mut self, base: f32) -> Self {
        self.span = self.span.on_log(Scale::log(base), &[Self::new().span]);
        self.with(|_| ())
    }

    /// Sets the distance between the two ends of the range (default 12).
    ///
    /// # Panics
    ///
    /// If `length` is not positive and finite.
    #[track_caller]
    pub fn length(self, length: f32) -> Self {
        assert!(
            length.is_finite() && length > 0.0,
            "fernim: the length of a NumberLine must be positive and finite, got {length}"
        );
        self.with(|o| o.length = length)
    }

    /// Sets the paint of line, ticks and tip, and the width of line and ticks
    /// (default white, 2). Numbers have their own.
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

    /// How far ticks reach to each side of the line (default 0.1).
    ///
    /// # Panics
    ///
    /// If `size` is negative or not finite.
    #[track_caller]
    pub fn tick_size(self, size: f32) -> Self {
        check_tick_size(size);
        self.with(|o| o.style.tick_size = size)
    }

    /// Draws an arrow tip after the end of the range.
    pub fn tip(self) -> Self {
        self.with(|o| o.style.tip = true)
    }

    /// Leaves out these numbers. Their ticks stay.
    pub fn exclude(self, numbers: impl IntoIterator<Item = f32>) -> Self {
        self.with(|o| o.exclude = numbers.into_iter().collect())
    }

    /// Draws a number below each tick with `f`, which gets the value and the
    /// decimals that the step needs: `(0.5, 1)` for step 0.5, `(200.0, 0)` for
    /// step 100. A step such as 1/3 asks for 7 decimals; round them in `f`.
    ///
    /// It does not matter where `f` places what it returns. While the range is
    /// animated, `f` runs for every number in every frame.
    ///
    /// If `f` draws with gradients, the numbers that appear after the line has
    /// been bent with `apply_fn`, or has become one of another length in a
    /// `Transform`, may have the gradient of the first number, not their own.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// // dots instead of numbers, larger away from 0
    /// let line = NumberLine()
    ///     .numbers_with(|v, _| Dot(ORIGIN).radius(0.05 + 0.01 * v.abs() as f32).into())
    ///     .exclude([0.0]);
    /// assert_eq!(line.root().children[2].children.len(), 12);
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

    /// Puts `label` past the end of the line and its tip. It keeps its size and
    /// style, and stays there when the range changes. With numbers, a tall one
    /// is raised so that it does not reach down to them.
    ///
    /// For a label from text, `fernim-text` has `label("x")`.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let line = NumberLine().label_with(Dot(ORIGIN));
    /// let label = &line.root().children[4];
    /// assert!(label.left().x > 6.0 && label.center().y.abs() < 1e-4);
    /// ```
    pub fn label_with(self, label: impl Into<VItem>) -> Self {
        self.with(|o| o.label = Some(label.into()))
    }

    /// The point of the scene at the coordinate `x`, also outside the range.
    pub fn n2p(&self, x: f32) -> Vec3 {
        self.coord_map().c2p(RIGHT * x)
    }

    /// The coordinate of the point of the line nearest to `p`, or `None` if
    /// the line is squashed into a point.
    pub fn p2n(&self, p: Vec3) -> Option<f32> {
        let [start, end, _] = self.get().marks();
        let (lo, hi) = self.span.ends();
        let place = lo + project(p, start, end)? * (hi - lo);
        let x = self.span.scale().number(place);
        Some(to_f32(DVec3::X * x).x)
    }

    /// Changes the range at once; see
    /// [the type](struct@NumberLine#changing-the-range).
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut line = NumberLine();
    /// line.root_mut().shift(UP).stroke(RED, 3.0);
    /// line.set_range(0.0..=1.0, 0.25);
    /// assert!((line.n2p(1.0) - (RIGHT * 6.0 + UP)).length() < 1e-4);
    /// assert_eq!(line.root().children[1].children[0].stroke.paint, RED.into());
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`range`](Self::range).
    #[track_caller]
    pub fn set_range(&mut self, range: impl Into<Interval>, step: f32) {
        let Interval(min, max) = range.into();
        self.show(Span::of(self.span.scale(), min, max, step));
    }

    /// Changes what the line shows, and draws it if the line is drawn already.
    fn show(&mut self, span: Span) {
        if span == self.span {
            return;
        }
        self.span = span;
        if let Some(b) = self.built.get_mut() {
            b.draw_range(&self.opts, &self.span);
            // the root may look the same with another range
            #[cfg(feature = "files")]
            crate::file::forget(&mut b.root);
        }
    }

    fn get(&self) -> &Built {
        self.built.get_or_init(|| {
            let mut built = Built::new(&self.opts, &self.span);
            if let Some(kept) = &self.kept {
                kept.put(&mut built.root);
            }
            built
        })
    }
}

impl Item for NumberLine {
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
            "range" => {
                let (min, max, step) = arg(name, args)?;
                b.range(min..=max, step)
            }
            _ => return Err(no_step(name)),
        })
    }
}

impl Visual for NumberLine {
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
        // line into something without marks.
        b.marks = b.marks();
        &mut b.root
    }
}

impl CoordSystem for NumberLine {
    fn coord_map(&self) -> CoordMap {
        let map = CoordMap::new(self.get().marks(), self.span.ends(), (0.0, 1.0));
        let map = map.scaled([self.span.scale(), Scale::Linear, Scale::Linear]);
        map.placed_as(self.root())
    }
}

impl From<NumberLine> for VItem {
    fn from(l: NumberLine) -> VItem {
        #[allow(unused_mut)]
        let mut v = l.root().clone();
        #[cfg(feature = "files")]
        if let Ok(data) = NumberLineData::of(&l) {
            crate::file::remember_before(&mut v, data);
        }
        v
    }
}

impl Interpolate for NumberLine {
    /// Interpolates place and style, and the range as its animation does.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let a = NumberLine().range(0.0..=10.0, 1.0);
    /// let b = NumberLine().range(0.0..=20.0, 1.0);
    /// assert_eq!(a.interpolate(&b, 0.5).coord_map().x_range(), (0.0, 15.0));
    /// ```
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        // With the same range in both, only place and style are left.
        let span = self.span.blend(&other.span, t.into());
        let (mut out, mut to) = (self.clone(), other.clone());
        for l in [&mut out, &mut to] {
            l.get();
            // between two scales there is no range: each one keeps its own
            if l.span.scale() == span.scale() {
                l.show(span.clone());
            }
        }
        let (a, b) = (out.get(), to.get());
        let root = interpolate_drawings(
            &a.root,
            &b.root,
            t,
            |v| axis_marks::<3>(v, LINE_MARKS).is_some(),
            std::slice::from_mut,
        );
        let (from, to_marks) = (a.marks(), b.marks());
        let built = Built {
            root,
            marks: std::array::from_fn(|i| from[i].lerp(to_marks[i], t)),
            numbers: a.numbers.interpolate(&b.numbers, t),
        };
        let mix = |a: f32, b: f32| a + (b - a) * t.clamp(0.0, 1.0);
        out.span = span;
        out.opts.length = mix(self.opts.length, other.opts.length);
        out.opts.style.tick_size = mix(self.opts.style.tick_size, other.opts.style.tick_size);
        out.built = OnceLock::from(built);
        out
    }
}

impl Handle<NumberLine> {
    /// The coordinate `x` of this line, wherever it is when an animation or
    /// the scene uses the result; see [`CoordPoint`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let line = sc.add(NumberLine());
    /// let dot = sc.add(Dot(ORIGIN));
    /// sc.play(dot.anim().move_to(line.at(3.0)));
    /// assert!((sc.get(dot).center() - RIGHT * 3.0).length() < 1e-4);
    /// ```
    pub fn at(self, x: f32) -> CoordPoint {
        CoordPoint::new(self, Vec3::X * x)
    }
}

impl AnimBuilder<NumberLine> {
    /// Animates the range; see [the type](struct@NumberLine#changing-the-range).
    ///
    /// The range changes after the other steps of the builder have acted,
    /// wherever it is written, so `.range(..).scale(2.0)` and
    /// `.scale(2.0).range(..)` are the same. Of two in the same builder, only
    /// the last one counts.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let line = sc.add(NumberLine().range(0.0..=10.0, 1.0));
    /// sc.play(line.anim().range(0.0..=100.0, 10.0).color(BLUE));
    /// assert_eq!(sc.get(line).coord_map().x_range(), (0.0, 100.0));
    /// ```
    ///
    /// # Panics
    ///
    /// Like [`NumberLine::range`].
    #[track_caller]
    pub fn range(self, range: impl Into<Interval>, step: f32) -> Self {
        let Interval(min, max) = range.into();
        check_range(min, max, step);
        step!(self, range(min, max, step), {
            self.final_op("range", move |start, a, out| {
                let to = Span::of(start.span.scale(), min, max, step);
                out.show(start.span.blend(&to, a.into()));
            })
        })
    }
}

crate::short::short! {
    NumberLine () -> NumberLine;
}
