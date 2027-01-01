//! [`Axes3D`]: three number lines that cross in space.

use super::Interval;
use super::axis::{
    Axis, AxisStyle, axis_marks, check_tick_size, interpolate_drawings, move_line, placed_group,
};
use super::interval::pair;
use super::pieces::{NumberFn, Numbers, marks_of, repeated};
use super::scale::Scale;
use super::ticks::{Span, check_range};
use super::{CoordMap, CoordPoint, CoordSystem, Curve};
use crate::anim::{AnimBuilder, step};
use crate::item::{Interpolate, IntoPaint, Item, Kept, RenderList, VItem, Visual};
use crate::math::consts::{DOWN, LEFT};
use crate::scene::{FrameRect, Target};
use crate::timeline::Handle;
use glam::Vec3;
use std::sync::OnceLock;

#[cfg(feature = "files")]
mod saved;
#[cfg(feature = "files")]
pub(crate) use saved::Axes3DData;

// All of them, and their groups, start with the marks of the root: the corner of the box where
// the three ranges start, and the ends of x, y and z from there. The fifth one of an axis is where
// its line starts. How many there are tells them apart, as in `Axes`.
const ROOT_MARKS: usize = 10;
const AXES_MARKS: [usize; 3] = [11, 12, 13];
const LINE_START: usize = 4;

/// Where the numbers of each axis go on the screen. From most sides x and y are seen lying down
/// and z is upright.
const SIDES: [Vec3; 3] = [DOWN, DOWN, LEFT];

type Marks = [Vec3; 4];

#[derive(Clone, Debug)]
struct Options {
    /// Of the box, along each axis.
    size: Vec3,
    style: AxisStyle,
    /// Numbers left out of each axis.
    exclude: [Vec<f32>; 3],
    labels: [Option<VItem>; 3],
}

impl Options {
    /// The layout: the box is centered at the origin. `to` goes from 0 to 1 along each side.
    fn at(&self, to: Vec3) -> Vec3 {
        self.size * (to - 0.5)
    }

    /// The marks of a new drawing, before it is taken anywhere.
    fn marks(&self) -> Marks {
        [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(|to| self.at(to))
    }

    /// From the layout to the scene.
    fn map(&self, marks: Marks) -> CoordMap {
        let [x, y, z] = self.size.to_array().map(|s| f64::from(s) / 2.0);
        CoordMap::in_space(marks, (-x, x), (-y, y), (-z, z))
    }

    fn axes<'a>(&'a self, ranges: &'a [Span; 3]) -> [Axis<'a>; 3] {
        let crossing = Vec3::from_array(std::array::from_fn(|i| ranges[i].crossing() as f32));
        let at_zero = [0, 1, 2].map(|i| ranges[i].crosses_at_zero());
        std::array::from_fn(|i| {
            let ends = [0.0, 1.0].map(|to| {
                let mut end = crossing;
                end[i] = to;
                self.at(end)
            });
            Axis {
                style: &self.style,
                numbers: self.style.numbers.as_ref(),
                span: &ranges[i],
                ends,
                side: SIDES[i],
                exclude: &self.exclude[i],
                zero: 1.0 - at_zero[(i + 1) % 3] * at_zero[(i + 2) % 3],
                label: self.labels[i].as_ref(),
                in_space: true,
            }
        })
    }
}

/// The drawn axes.
#[derive(Clone, Debug)]
struct Built {
    root: VItem,
    /// The last marks the root had, for when it is no longer three axes.
    marks: Marks,
    numbers: [Numbers<4>; 3],
    /// The ranges that are drawn.
    drawn: [Span; 3],
}

/// The marks of `root` if it is still three axes. Each of them may be something else by now.
fn root_marks(root: &VItem) -> Option<Marks> {
    placed_group(root, ROOT_MARKS).filter(|_| root.children.len() >= 3)
}

impl Built {
    fn new(opts: &Options, ranges: &[Span; 3]) -> Self {
        let marks = opts.marks();
        let map = opts.map(marks);
        let axes = opts.axes(ranges);
        let children = axes.iter().zip(AXES_MARKS).map(|(a, count)| {
            let mut axis = a.build(marks, &map);
            axis.marks = repeated(marks, count);
            axis.marks[LINE_START] = a.ends[0];
            axis
        });
        let mut root = VItem::group(children.collect());
        root.marks = repeated(marks, ROOT_MARKS);
        let mut built = Self {
            root,
            marks,
            numbers: [Numbers::new(), Numbers::new(), Numbers::new()],
            drawn: ranges.clone(),
        };
        built.draw(opts);
        for (axis, v) in axes.iter().zip(&mut built.root.children) {
            axis.add_label(v);
        }
        built
    }

    fn marks(&self) -> Marks {
        marks_of(&self.root, ROOT_MARKS).unwrap_or(self.marks)
    }

    /// Draws `ranges` where the box is now, unless they are drawn already.
    fn show(&mut self, opts: &Options, ranges: &[Span; 3]) {
        if self.drawn != *ranges {
            self.drawn = ranges.clone();
            self.draw(opts);
        }
    }

    /// Draws the ranges in `drawn`. What is no longer an axis is left as it is.
    fn draw(&mut self, opts: &Options) {
        if root_marks(&self.root).is_none() {
            return;
        }
        for (i, axis) in opts.axes(&self.drawn).iter().enumerate() {
            let v = &mut self.root.children[i];
            if let Some(marks) = axis_marks(v, AXES_MARKS[i]) {
                move_line(v, LINE_START, opts.map(marks).c2p(axis.ends[0]));
                axis.draw(v, marks, &mut self.numbers[i], |m| opts.map(m));
            }
        }
    }
}

/// Three axes in space with ticks and tips and, optionally, numbers and labels.
///
/// By default x and y go from -5 to 5 and z from -3 to 3, with step 1, in a box of
/// 10 × 10 × 6 centered at the origin, so the coordinates are those of the scene. The axes cross
/// at 0 or, if a range does not contain it, at the end nearest to 0. The z axis goes towards
/// [`OUT`](crate::math::consts::OUT), so it is not seen until the
/// [camera](crate::scene::Scene::camera) is tilted.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_camera(Camera::default().orbit(-0.6, 1.2));
/// let axes = Axes3D().z_range(0.0..=50.0, 10.0).on(&mut sc);
/// let bowl = axes.plot_surface(|x, y| x * x + y * y).on(&mut sc);
/// let ball = Sphere(0.1).fill(RED, 1.0).pin(axes.at(1.0, 2.0, 5.0)).on(&mut sc);
/// sc.play((Create(axes), Create(bowl), FadeIn(ball)));
/// sc.play(axes.anim().z_range(0.0..=100.0, 20.0));
/// // 5 is now a twentieth of the height, and the ball is there
/// assert!((sc.get(ball).center() - Vec3::new(1.0, 2.0, -2.7)).length() < 1e-4);
/// ```
///
/// # From any side
///
/// Each tick is a small cross and each tip a cone, so they are seen from wherever the camera is.
/// Numbers and labels [face it](crate::item::Placement::Facing): they are always upright and of the same size,
/// those of x and y below their tick, and those of z to its left. What is in front of a tick
/// hides its number. If the camera looks along an axis, its numbers are one over another: with
/// the default camera, those of z. Tilt it before they are drawn. On the screen
/// ([`fixed`](crate::item::ItemExt::fixed)) there is no camera to turn: use
/// [`Axes`](struct@super::Axes) there.
///
/// # Parts
///
/// The root has three children, the x, y and z axes. Each of them has the children of a
/// [`NumberLine`](struct@super::NumberLine#parts): line, ticks, numbers and tip, and after them the
/// label, if there is one. So the numbers of the z axis are `axes.part(&[2, 2])`.
/// [`x_axis`](Handle::x_axis), [`y_axis`](Handle::y_axis) and [`z_axis`](Handle::z_axis) give a
/// whole axis.
///
/// # Changing the ranges
///
/// `axes.anim().x_range(..).z_range(..)` animates them, and [`set_x_range`](Self::set_x_range)
/// and the like change them at once. The box stays where it is, and all goes as in
/// [`Axes`](struct@super::Axes#changing-the-ranges), also [after a
/// `Transform`](struct@super::Axes#after-a-transform).
///
/// If the axes themselves are turned, their numbers turn with them. To look at them from another
/// side move the camera.
#[derive(Clone, Debug)]
pub struct Axes3D {
    opts: Options,
    ranges: [Span; 3],
    /// Where the drawing was, if an option has dropped it.
    kept: Option<Kept>,
    built: OnceLock<Built>,
}

impl Default for Axes3D {
    fn default() -> Self {
        Self::new()
    }
}

/// The methods that each axis has.
macro_rules! each_axis {
    ($($axis:literal, $i:literal: $range:ident $set_range:ident $log:ident $log_base:ident $exclude:ident $label:ident;)+) => {
        impl Axes3D {$(
            #[doc = concat!("Sets the first and last ", $axis, " and the distance between ticks,")]
            /// which are at the multiples of `step`.
            ///
            /// Like the other builder methods, it goes before or after the axes are moved and
            /// painted: they are drawn anew, and all of that is done to them again. What was
            /// changed by hand, with `root_mut`, only keeps its place: for that there is
            #[doc = concat!("[`", stringify!($set_range), "`](Self::", stringify!($set_range), ").")]
            ///
            /// # Panics
            ///
            /// If the range is empty, `step <= 0`, any of them is not finite or there would be more
            /// than 100 000 ticks.
            #[track_caller]
            pub fn $range(mut self, range: impl Into<Interval>, step: f32) -> Self {
                let Interval(min, max) = range.into();
                self.ranges[$i] = Span::of(self.ranges[$i].scale(), min, max, step);
                self.with(|_| ())
            }

            #[doc = concat!("Changes the ", $axis, " range at once; see")]
            /// [the type](struct@Axes3D#changing-the-ranges).
            ///
            /// # Panics
            ///
            #[doc = concat!("Like [`", stringify!($range), "`](Self::", stringify!($range), ").")]
            #[track_caller]
            pub fn $set_range(&mut self, range: impl Into<Interval>, step: f32) {
                let Interval(min, max) = range.into();
                self.ranges[$i] = Span::of(self.ranges[$i].scale(), min, max, step);
                self.draw_ranges();
            }

            #[doc = concat!("Makes the ", $axis, " axis logarithmic with base 10, as")]
            /// [`Axes::x_log`](super::Axes::x_log) does with that of `Axes`.
            ///
            /// # Panics
            ///
            /// If it has a range with 0 or negative numbers, or whose step is not a whole number of
            /// powers.
            #[track_caller]
            pub fn $log(self) -> Self {
                self.$log_base(10.0)
            }

            #[doc = concat!("Makes the ", $axis, " axis logarithmic, with ticks at the powers of")]
            #[doc = concat!("`base`, like [`", stringify!($log), "`](Self::", stringify!($log), ").")]
            ///
            /// # Panics
            ///
            #[doc = concat!("Like [`", stringify!($log), "`](Self::", stringify!($log), "), and if")]
            /// `base` is not finite or not greater than 1.
            #[track_caller]
            pub fn $log_base(mut self, base: f32) -> Self {
                let usual = Self::new().ranges;
                self.ranges[$i] = self.ranges[$i].on_log(Scale::log(base), &usual[$i..=$i]);
                self.with(|_| ())
            }

            #[doc = concat!("Leaves out these numbers of the ", $axis, " axis. Their ticks stay.")]
            pub fn $exclude(self, numbers: impl IntoIterator<Item = f32>) -> Self {
                self.with(|o| o.exclude[$i] = numbers.into_iter().collect())
            }

            #[doc = concat!("Puts `label` past the tip of the ", $axis, " axis, facing the camera.")]
            /// It keeps its size and style, and stays at the end when the ranges change. For
            /// labels from text, `fernim-text` has `labels("x", "y", "z")`.
            pub fn $label(self, label: impl Into<VItem>) -> Self {
                self.with(|o| o.labels[$i] = Some(label.into()))
            }
        )+}

        impl AnimBuilder<Axes3D> {$(
            #[doc = concat!("Animates the ", $axis, " range; see")]
            /// [the type](struct@Axes3D#changing-the-ranges). It goes together with the other
            /// ranges and steps in any order: the ranges change after the others have acted.
            ///
            /// # Panics
            ///
            #[doc = concat!("Like [`Axes3D::", stringify!($range), "`].")]
            #[track_caller]
            pub fn $range(self, range: impl Into<Interval>, step: f32) -> Self {
                let Interval(min, max) = range.into();
                check_range(min, max, step);
                step!(self, $range(min, max, step), {
                    self.final_op(stringify!($range), move |start, a, out| {
                        let to = Span::of(start.ranges[$i].scale(), min, max, step);
                        out.ranges[$i] = start.ranges[$i].blend(&to, a.into());
                    })
                    // once, after all of them have changed
                    .final_op("draw_ranges", |_, _, out| out.draw_ranges())
                })
            }
        )+}

        /// The step of a file with this name.
        #[cfg(feature = "files")]
        fn range_step(
            b: AnimBuilder<Axes3D>,
            name: &str,
            args: &serde_json::Value,
        ) -> Result<AnimBuilder<Axes3D>, String> {
            Ok(match name {
                $(stringify!($range) => {
                    let (min, max, step) = crate::file::args(name, args)?;
                    b.$range(min..=max, step)
                })+
                _ => return Err(crate::file::no_step(name)),
            })
        }
    };
}

each_axis! {
    "x", 0: x_range set_x_range x_log x_log_base exclude_x x_label_with;
    "y", 1: y_range set_y_range y_log y_log_base exclude_y y_label_with;
    "z", 2: z_range set_z_range z_log z_log_base exclude_z z_label_with;
}

impl Axes3D {
    /// White axes with ticks and tips and without numbers: x and y from -5 to 5 and z from -3 to
    /// 3, with step 1, in a box of 10 × 10 × 6.
    pub fn new() -> Self {
        let range = |end: f32| Span::of(Scale::Linear, -end, end, 1.0);
        Self {
            opts: Options {
                size: Vec3::new(10.0, 10.0, 6.0),
                style: AxisStyle::new(true),
                exclude: [Vec::new(), Vec::new(), Vec::new()],
                labels: [None, None, None],
            },
            ranges: [range(5.0), range(5.0), range(3.0)],
            kept: None,
            built: OnceLock::new(),
        }
    }

    /// Changes an option, which drops the drawing. What was done to that is done to the next one.
    fn with(mut self, f: impl FnOnce(&mut Options)) -> Self {
        if let Some(b) = self.built.take() {
            self.kept = Some(Kept::between(&b.root, self.opts.marks(), b.marks()));
        }
        f(&mut self.opts);
        self
    }

    /// Sets how long the box that the ranges fill is along x, y and z (default 10 × 10 × 6).
    /// Tips, numbers and labels stick out of it.
    ///
    /// # Panics
    ///
    /// If any of them is not positive and finite.
    #[track_caller]
    pub fn size(self, x: f32, y: f32, z: f32) -> Self {
        let ok = |s: f32| s.is_finite() && s > 0.0;
        assert!(
            ok(x) && ok(y) && ok(z),
            "fernim: the size of Axes3D must be positive and finite, got {x} x {y} x {z}"
        );
        self.with(|o| o.size = Vec3::new(x, y, z))
    }

    /// Sets the paint of lines, ticks and tips, and the width of lines and ticks (default white,
    /// 2). Numbers have their own style.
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

    /// Whether there is a tip, a cone, after the end of each range (default `true`).
    pub fn tips(self, show: bool) -> Self {
        self.with(|o| o.style.tip = show)
    }

    /// Draws a number at each tick with `f`, facing the camera. `f` gets the value and the
    /// decimals that the step needs; see
    /// [`NumberLine::numbers_with`](super::NumberLine::numbers_with).
    ///
    /// The three axes leave out the 0 if they cross there.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes3D().numbers_with(|_, _| Dot(ORIGIN).into());
    /// let count = |axis: usize| axes.root().children[axis].children[2].children.len();
    /// assert_eq!([0, 1, 2].map(count), [10, 10, 6]);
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

    /// The point of the scene at the coordinates `(x, y, z)`, also outside the ranges. For many
    /// points, [`coord_map`](CoordSystem::coord_map) once is faster.
    pub fn c2p(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.coord_map().c2p(Vec3::new(x, y, z))
    }

    /// The coordinates `(x, y, z)` of the point `p` of the scene, or `None` if the axes are
    /// squashed.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let axes = Axes3D().z_range(0.0..=60.0, 10.0);
    /// let (x, y, z) = axes.p2c(RIGHT + OUT * 2.0).unwrap();
    /// assert!((x - 1.0).abs() < 1e-4 && y.abs() < 1e-4 && (z - 50.0).abs() < 1e-4);
    /// ```
    pub fn p2c(&self, p: Vec3) -> Option<(f32, f32, f32)> {
        self.coord_map().p2c(p).map(Into::into)
    }

    /// The curve `y = f(x)` on the plane `z = 0`, over the x range, as the axes are now. It does
    /// not follow them: for that, call it on the handle
    /// ([`Handle::plot`](crate::timeline::Handle::plot)).
    pub fn plot(&self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<CoordMap> {
        Curve::y_of_x(self.coord_map(), f)
    }

    /// The curve of the points `(x, y, z) = f(t)`, with `t` over the range given, as the axes are
    /// now. See [`plot`](Self::plot).
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        &self,
        f: impl Fn(f32) -> (f32, f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<CoordMap> {
        Curve::in_space(self.coord_map(), f, pair(t))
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

impl Item for Axes3D {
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
        range_step(b, name, args)
    }
}

impl Visual for Axes3D {
    fn coordinate_marks(&self) -> usize {
        4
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
        // Every edit comes through here, including the one that turns the axes into something
        // without marks.
        b.marks = b.marks();
        &mut b.root
    }
}

impl CoordSystem for Axes3D {
    fn coord_map(&self) -> CoordMap {
        let [x, y, z] = [0, 1, 2].map(|i| self.ranges[i].ends());
        let map = CoordMap::in_space(self.get().marks(), x, y, z);
        let map = map.scaled([0, 1, 2].map(|i| self.ranges[i].scale()));
        map.placed_as(self.root())
    }
}

impl From<Axes3D> for VItem {
    fn from(a: Axes3D) -> VItem {
        #[allow(unused_mut)]
        let mut v = a.root().clone();
        #[cfg(feature = "files")]
        if let Ok(data) = Axes3DData::of(&a) {
            crate::file::remember_before(&mut v, data);
        }
        v
    }
}

impl Interpolate for Axes3D {
    /// Interpolates place and style, and the ranges as their animation does.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        // With the same ranges in both, only place and style are left.
        let ranges: [Span; 3] =
            std::array::from_fn(|i| self.ranges[i].blend(&other.ranges[i], t.into()));
        let (mut out, mut to) = (self.clone(), other.clone());
        for a in [&mut out, &mut to] {
            a.get();
            // between two scales there are no ranges: each one keeps its own
            for (own, both) in a.ranges.iter_mut().zip(&ranges) {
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
                |v| &mut v.children[..3],
            ),
            marks: std::array::from_fn(|i| from[i].lerp(to_marks[i], t)),
            numbers: std::array::from_fn(|i| a.numbers[i].interpolate(&b.numbers[i], t)),
            drawn: ranges.clone(),
        };
        let k = t.clamp(0.0, 1.0);
        let (from, to) = (&self.opts, &other.opts);
        out.opts.size = from.size.lerp(to.size, k);
        let ticks = [from.style.tick_size, to.style.tick_size];
        out.opts.style.tick_size = ticks[0] + (ticks[1] - ticks[0]) * k;
        out.ranges = ranges;
        out.built = OnceLock::from(built);
        out
    }
}

impl Handle<Axes3D> {
    /// The coordinates `(x, y, z)` of these axes, wherever they are when an animation or the scene
    /// uses the result; see [`CoordPoint`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes3D().z_range(0.0..=6.0, 1.0));
    /// let ball = sc.add(Sphere(0.1).pin(axes.at(1.0, 2.0, 3.0)));
    /// sc.play((
    ///     axes.anim().z_range(0.0..=12.0, 2.0),
    ///     ball.anim().move_to(axes.at(1.0, 2.0, 12.0)),
    /// ));
    /// assert!((sc.get(ball).center() - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-4);
    /// ```
    pub fn at(self, x: f32, y: f32, z: f32) -> CoordPoint {
        CoordPoint::new(self, Vec3::new(x, y, z))
    }

    /// The curve `y = f(x)` on the plane `z = 0`, over the x range of these axes, attached to them
    /// when it is added. See [`Curve`].
    pub fn plot(self, f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Curve<Self> {
        Curve::y_of_x(self, f)
    }

    /// The curve of the points `(x, y, z) = f(t)`, with `t` over the range given, attached to these
    /// axes when it is added. See [`Curve`].
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes3D());
    /// let helix = axes.parametric(|t| (t.cos(), t.sin(), t / TAU), 0.0..=2.0 * TAU);
    /// let helix = sc.add(helix.stroke(YELLOW, 4.0));
    /// let end = *sc.get(helix).root().points.last().unwrap();
    /// assert!((end - Vec3::new(1.0, 0.0, 2.0)).length() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If the range is empty or not finite.
    #[track_caller]
    pub fn parametric(
        self,
        f: impl Fn(f32) -> (f32, f32, f32) + Send + Sync + 'static,
        t: impl Into<Interval>,
    ) -> Curve<Self> {
        Curve::in_space(self, f, pair(t))
    }

    /// The x axis, with its ticks, numbers, tip and label, to animate it on its own.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let axes = sc.add(Axes3D());
    /// sc.play((
    ///     axes.x_axis().anim().color(RED),
    ///     axes.y_axis().anim().color(GREEN),
    ///     axes.z_axis().anim().color(BLUE),
    /// ));
    /// assert_eq!(sc.get(axes).root().children[2].children[0].stroke.paint, BLUE.into());
    /// ```
    pub fn x_axis(self) -> Target<VItem> {
        self.part(&[0])
    }

    /// The y axis, like [`x_axis`](Self::x_axis).
    pub fn y_axis(self) -> Target<VItem> {
        self.part(&[1])
    }

    /// The z axis, like [`x_axis`](Self::x_axis).
    pub fn z_axis(self) -> Target<VItem> {
        self.part(&[2])
    }
}

crate::short::short! {
    Axes3D () -> Axes3D;
}
