//! Fourier series of an outline, and the turning vectors that draw it.
//!
//! [`FourierDrawing`](struct@FourierDrawing) has all of it in one item: the vectors, the line that
//! they leave, with its glow, and the point at the tip.
//!
//! ```
//! use fernim_fourier::*;
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let star = Polygon([UP * 2.0, DL * 1.5, RIGHT * 2.0, LEFT * 2.0, DR * 1.5]);
//! let drawing = FourierDrawing(star, 50).on(&mut sc);
//! sc.play(FadeIn(drawing));
//! sc.play(drawing.spin_until(1.0).duration(8.0));
//! ```
//!
//! For anything else, [`Epicycles`](struct@Epicycles) is a chain of vectors that turn, each around the end of the
//! one before. The end of the last one goes along the outline of a figure, and
//! [`curve`](EpicyclesHandleExt::curve) is the line that it leaves.
//!
//! ```
//! use fernim_fourier::*;
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let star = Polygon([UP * 2.0, DL * 1.5, RIGHT * 2.0, LEFT * 2.0, DR * 1.5]).build();
//! let arms = sc.add(Epicycles(&star, 50).vectors(1));
//! sc.add(arms.curve());
//! sc.play(arms.anim().vectors(50));
//! sc.play(arms.anim().turn(1.0).rate(linear).duration(8.0));
//! ```
//!
//! [`fourier_series`] gives the numbers alone.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Does `$step` to the builder `$b`: in a file, `$name` with `$arg`.
macro_rules! said {
    ($b:ident, $name:literal, $arg:expr, $step:expr) => {{
        #[cfg(feature = "files")]
        let out = $b.as_step($name, &$arg, $step);
        #[cfg(not(feature = "files"))]
        let out = $step($b);
        out
    }};
}

mod drawing;

pub use drawing::{Drawing, DrawingAnimExt, DrawingHandleExt, Finish, FourierDrawing, Restart};

use fernim_core::anim::AnimBuilder;
#[cfg(feature = "files")]
use fernim_core::anim::Animation;
#[cfg(feature = "files")]
use fernim_core::file;
use fernim_core::item::{
    Interpolate, IntoPaint, Item, Kind, Paint, Placed, RenderList, Stroke, VItem, Visual,
    align_in_place,
};
use fernim_core::math::consts::{BLUE, ORIGIN, RIGHT, UP, WHITE, YELLOW};
use fernim_core::math::{arc_bezier_points, line_bezier};
use fernim_core::scene::{Addable, Follow, FrameRect, Run, RunUntil, Runs, Scene, UpdateCx, Words};
use fernim_core::timeline::Handle;
use glam::{DVec2, Vec3};
use std::f64::consts::TAU;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A vector that turns: one term of a [`Series`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Term {
    /// How many times it turns while the figure is drawn once, counterclockwise if it is
    /// positive.
    pub frequency: i32,
    /// How long it is.
    pub radius: f32,
    /// Its angle at turn `0`, in radians.
    pub angle: f32,
}

impl Term {
    /// The vector at `turn`. The whole turns are taken away before it is an angle, so that a
    /// large one is as exact as any other.
    fn at(&self, turn: f64) -> DVec2 {
        let turned = (f64::from(self.frequency) * turn.fract()).fract();
        DVec2::from_angle(f64::from(self.angle) + TAU * turned) * f64::from(self.radius)
    }
}

/// The Fourier series of an outline: [`fourier_series`] makes it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Series {
    /// The constant term, from which the vectors start. It is the mean of the outline.
    pub center: Vec3,
    /// The vectors, in the order of their frequencies: 1, -1, 2, -2, 3...
    pub terms: Vec<Term>,
}

impl Series {
    /// The end of the last vector at `turn`. From `0` to `1` it goes along all of the figure
    /// once, and then again.
    ///
    /// ```
    /// use fernim_fourier::fourier_series;
    /// use fernim_core::prelude::*;
    ///
    /// let series = fourier_series(&Circle(2.0).build(), 1);
    /// assert!((series.at(0.25) - UP * 2.0).length() < 1e-2);
    /// ```
    pub fn at(&self, turn: f32) -> Vec3 {
        let ends = self.terms.iter().map(|term| term.at(turn.into()));
        let end = self.start() + ends.sum::<DVec2>();
        end.as_vec2().extend(self.center.z)
    }

    fn start(&self) -> DVec2 {
        self.center.truncate().as_dvec2()
    }
}

/// The Fourier series with `n` vectors of the outline of `figure`, which is gone along at the
/// same speed all the way.
///
/// The frequencies are 1, -1, 2, -2 and so on: the constant term is the
/// [`center`](Series::center) and does not count. So a circle is a single vector.
///
/// # Which outline
///
/// Of all the paths of the family of `figure` it is the longest one, and only that one: the
/// others, such as the dot of an "i" or the holes of a letter, are left out. Of two that are as
/// long, it is the first one. It is seen in the plane `z = 0`: the depth is lost.
///
/// It starts where the path does. An open path is gone along in its own direction, and then a
/// straight line closes it. A closed one goes counterclockwise, whatever its direction is, so
/// that the first vector is a large one. One that has no direction of that kind, such as a
/// figure eight with two equal halves, keeps its own.
///
/// ```
/// use fernim_fourier::fourier_series;
/// use fernim_core::prelude::*;
///
/// let series = fourier_series(&Square(2.0).build(), 5);
/// let frequencies: Vec<i32> = series.terms.iter().map(|t| t.frequency).collect();
/// assert_eq!(frequencies, [1, -1, 2, -2, 3]);
/// ```
///
/// # Panics
///
/// If there is nothing to go along: no path that is finite and has some length.
#[track_caller]
pub fn fourier_series(figure: &impl Visual, n: usize) -> Series {
    let Some(outline) = Outline::longest(figure.root()) else {
        panic!("fernim: a Fourier series needs an outline, and the figure has none with a length");
    };
    // many more points than vectors, so that what is left out does not change them
    let count = n.saturating_mul(16).max(4096).next_power_of_two();
    let mut sums = outline.points(count);
    sum_turns(&mut sums, -1.0);
    let term = |i: usize| {
        let frequency = frequency(i);
        let sum = sums[index(frequency, count)] / count as f64;
        Term {
            frequency,
            radius: sum.length() as f32,
            angle: sum.to_angle() as f32,
        }
    };
    Series {
        center: (sums[0] / count as f64).as_vec2().extend(0.0),
        terms: (0..n).map(term).collect(),
    }
}

/// The frequency of the vector number `i`.
fn frequency(i: usize) -> i32 {
    let turns = (i / 2 + 1) as i32;
    if i.is_multiple_of(2) { turns } else { -turns }
}

/// Where the frequency `f` goes in a list of `count` sums.
fn index(f: i32, count: usize) -> usize {
    (f as isize).rem_euclid(count as isize) as usize
}

/// Replaces each `v[k]` by the sum of all the `v[j]`, as complex numbers, turned by
/// `sign * j * k / v.len()` turns: the fast Fourier transform. There must be a power of two of
/// them, and more than one.
fn sum_turns(v: &mut [DVec2], sign: f64) {
    let n = v.len();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - n.trailing_zeros());
        if i < j {
            v.swap(i, j);
        }
    }
    let turn = |k: usize| DVec2::from_angle(sign * TAU * k as f64 / n as f64);
    let turns: Vec<DVec2> = (0..n / 2).map(turn).collect();
    let mut half = 1;
    while half < n {
        for block in v.chunks_exact_mut(2 * half) {
            let (a, b) = block.split_at_mut(half);
            let turns = turns.iter().step_by(n / (2 * half));
            for ((a, b), turn) in a.iter_mut().zip(b).zip(turns) {
                let turned = turn.rotate(*b);
                (*a, *b) = (*a + turned, *a - turned);
            }
        }
        half *= 2;
    }
}

/// How much longer a path is, as a part of its length, not to be as long as another: more than
/// what the rounding of its points can do.
const AS_LONG: f64 = 1e-5;
/// A closed path has a direction if twice its area is more than this part of its length squared.
const NO_AREA: f64 = 1e-6;
/// The ends of a path that is closed are nearer than this part of its length.
const CLOSED: f64 = 1e-5;

/// A path in the plane, closed by a line if it was open, that can be gone along by its length.
struct Outline {
    curves: Vec<[DVec2; 4]>,
    /// How long the line that closes it is.
    gap: f64,
    /// Into how many parts each curve is divided to measure it.
    parts: usize,
    /// The length up to the end of each part, from the start of the path.
    lengths: Vec<f64>,
}

impl Outline {
    /// The longest one of the family of `root`, if any has a length.
    fn longest(root: &VItem) -> Option<Self> {
        let family = root.family();
        let paths = family.iter().flat_map(|v| {
            let ranges = v.subpath_ranges().into_iter();
            ranges.map(|range| Self::new(&v.points[range]))
        });
        let longer = |a: Self, b: Self| {
            if b.length() > a.length() * (1.0 + AS_LONG) {
                b
            } else {
                a
            }
        };
        let mut longest = paths.reduce(longer).filter(|path| path.length() > 0.0)?;
        let length = longest.length();
        let is_closed = longest.gap <= CLOSED * length;
        if is_closed && longest.area() < -NO_AREA * length * length {
            longest.curves.reverse();
            longest.curves.iter_mut().for_each(|c| c.reverse());
            longest.measure();
        }
        Some(longest)
    }

    /// Without curves if something of it is not finite.
    fn new(points: &[Vec3]) -> Self {
        let flat = |p: &Vec3| p.truncate().as_dvec2();
        let curves = points.chunks_exact(4);
        let mut curves: Vec<[DVec2; 4]> = curves
            .map(|c| [flat(&c[0]), flat(&c[1]), flat(&c[2]), flat(&c[3])])
            .collect();
        if curves.iter().flatten().any(|p| !p.is_finite()) {
            curves.clear();
        }
        let mut gap = 0.0;
        if let (Some(first), Some(last)) = (curves.first(), curves.last())
            && first[0] != last[3]
        {
            let (from, to) = (last[3], first[0]);
            gap = from.distance(to);
            curves.push([from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to]);
        }
        let mut path = Self {
            // enough to follow the speed along a few long curves
            parts: (4096 / curves.len().max(1)).clamp(8, 256),
            lengths: Vec::new(),
            curves,
            gap,
        };
        path.measure();
        path
    }

    fn measure(&mut self) {
        let mut length = 0.0;
        self.lengths.clear();
        for c in &self.curves {
            let mut from = c[0];
            for k in 1..=self.parts {
                let to = on_curve(c, k as f64 / self.parts as f64);
                length += from.distance(to);
                self.lengths.push(length);
                from = to;
            }
        }
    }

    fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Twice the area inside, which is negative if it goes clockwise.
    fn area(&self) -> f64 {
        let sides = self.curves.iter().flat_map(|c| {
            let at = |k: usize| on_curve(c, k as f64 / 8.0) - self.curves[0][0];
            (0..8).map(move |k| at(k).perp_dot(at(k + 1)))
        });
        sides.sum()
    }

    /// `count` points at the same distance along it, from its start.
    fn points(&self, count: usize) -> Vec<DVec2> {
        let mut part = 0;
        let point = |i: usize| {
            let at = self.length() * i as f64 / count as f64;
            while self.lengths[part] <= at && part + 1 < self.lengths.len() {
                part += 1;
            }
            let before = part.checked_sub(1).map_or(0.0, |i| self.lengths[i]);
            let long = self.lengths[part] - before;
            let inside = if long > 0.0 {
                (at - before) / long
            } else {
                0.0
            };
            let (curve, k) = (part / self.parts, part % self.parts);
            let t = (k as f64 + inside) / self.parts as f64;
            on_curve(&self.curves[curve], t)
        };
        (0..count).map(point).collect()
    }
}

fn on_curve(c: &[DVec2; 4], t: f64) -> DVec2 {
    let s = 1.0 - t;
    c[0] * (s * s * s) + c[1] * (3.0 * s * s * t) + c[2] * (3.0 * s * t * t) + c[3] * (t * t * t)
}

/// A place along the figure, and how it moves there for each turn.
#[derive(Clone, Copy, Default)]
struct Moving {
    at: DVec2,
    speed: DVec2,
}

/// Places at equal steps of a turn, from `0`, with some number of vectors.
struct Table(Vec<Moving>);

impl fmt::Debug for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Table(..{})", self.0.len())
    }
}

/// How many tables are kept.
const TABLES: usize = 4;

/// A series and the tables that have been made of it.
struct Wave {
    series: Series,
    /// With how many vectors each one is made, the last one that was used at the end.
    tables: Mutex<Vec<(usize, Arc<Table>)>>,
}

impl fmt::Debug for Wave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Wave").field(&self.series).finish()
    }
}

/// How much there is of the vector number `i` if there are `shown`, from `0` to `1`.
fn part_of(i: usize, shown: f64) -> f64 {
    (shown - i as f64).clamp(0.0, 1.0)
}

impl Wave {
    /// The first `shown` vectors, each with how much of it there is.
    fn vectors(&self, shown: f64) -> impl Iterator<Item = (&Term, f64)> {
        let some = &self.series.terms[..shown.ceil() as usize];
        some.iter()
            .enumerate()
            .map(move |(i, t)| (t, part_of(i, shown)))
    }

    /// The end of the vectors at `turn`.
    fn at(&self, turn: f64, shown: f64) -> Moving {
        let start = Moving {
            at: self.series.start(),
            speed: DVec2::ZERO,
        };
        self.vectors(shown).fold(start, |sum, (term, part)| {
            let by = term.at(turn) * part;
            Moving {
                at: sum.at + by,
                speed: sum.speed + by.perp() * (TAU * f64::from(term.frequency)),
            }
        })
    }

    /// The table with `shown` vectors. It is made only if it is not one of the last ones. Those
    /// that have a part of a vector are seen for an instant, and are not kept.
    fn table(&self, shown: f64) -> Arc<Table> {
        if shown.fract() != 0.0 {
            return Arc::new(self.make_table(shown));
        }
        let count = shown as usize;
        let tables = || self.tables.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut tables = tables();
            if let Some(i) = tables.iter().position(|(n, _)| *n == count) {
                tables[i..].rotate_left(1);
                return tables[tables.len() - 1].1.clone();
            }
        }
        let new = Arc::new(self.make_table(shown));
        let mut tables = tables();
        if tables.len() >= TABLES {
            tables.remove(0);
        }
        tables.push((count, new.clone()));
        new
    }

    /// There are at least 8 places for each time that the fastest vector turns, and 256 in all.
    /// A cubic curve between two of them, with their speeds, is off by `(TAU * f / count)^4 / 384`
    /// of the radius of a vector of frequency `f`: by a thousandth for the fastest one,
    /// and by less than a millionth if it is 6 times slower.
    fn make_table(&self, shown: f64) -> Table {
        let turns = self.vectors(shown).map(|(t, _)| t.frequency.unsigned_abs());
        let fastest = turns.max().unwrap_or(0) as usize;
        let count = (8 * fastest).next_power_of_two().max(256);
        let (mut places, mut speeds) = (vec![DVec2::ZERO; count], vec![DVec2::ZERO; count]);
        places[0] = self.series.start();
        for (term, part) in self.vectors(shown) {
            let i = index(term.frequency, count);
            places[i] = term.at(0.0) * part;
            speeds[i] = places[i].perp() * (TAU * f64::from(term.frequency));
        }
        sum_turns(&mut places, 1.0);
        sum_turns(&mut speeds, 1.0);
        let both = places.into_iter().zip(speeds);
        Table(both.map(|(at, speed)| Moving { at, speed }).collect())
    }
}

/// How many marks the root has, so that it is not taken for something else after a
/// `Transform`: where the points `(0, 0)`, `(1, 0)` and `(0, 1)` of the series are, and the
/// first one again.
const ROOT_MARKS: usize = 8;

/// From the plane of the series to the scene.
#[derive(Clone, Copy, Debug)]
struct Place {
    origin: Vec3,
    sides: [Vec3; 2],
}

impl Place {
    fn new([origin, x, y]: [Vec3; 3]) -> Self {
        Self {
            origin,
            sides: [x - origin, y - origin],
        }
    }

    fn of(&self, p: DVec2) -> Vec3 {
        let p = p.as_vec2();
        self.origin + self.sides[0] * p.x + self.sides[1] * p.y
    }

    fn blend(&self, other: &Self, t: f32) -> Self {
        Self {
            origin: self.origin.lerp(other.origin, t),
            sides: [0, 1].map(|i| self.sides[i].lerp(other.sides[i], t)),
        }
    }
}

/// A vector shorter than this part of the longest one is only rounding, and is not drawn.
const NOTHING: f64 = 1e-6;

/// How long the tip of an arrow is, as a part of its vector, and at most.
const TIP: f64 = 0.2;
const LONGEST_TIP: f64 = 0.04;
/// A vector shorter than this has none. It would be a tenth of a pixel long, and still thinner
/// than the line with the camera ten times nearer.
const SHORTEST_WITH_TIP: f64 = 0.005;
/// Half its width, as a part of its length.
const TIP_SIDE: f64 = 0.25;

/// The opacities of the circles of the shortest and of the longest vector, and of the vectors.
const CIRCLES: [f32; 2] = [0.15, 0.5];
const VECTORS: [f32; 2] = [0.35, 1.0];

/// A chain of vectors that turn and draw the outline of a figure, with a circle around each.
///
/// The vectors are those of [`fourier_series`], where it says which outline is drawn. All of
/// them are seen, unless [`vectors`](Self::vectors) says how many.
///
/// - [`arms.anim().turn(1.0)`](EpicyclesAnimExt::turn) turns them until they have drawn the figure
///   once, and [`arms.anim().vectors(20)`](EpicyclesAnimExt::vectors) changes how many are seen.
/// - [`arms.spin(0.3)`](EpicyclesHandleExt::spin) makes them turn by themselves from then on, whatever is
///   played meanwhile.
/// - [`arms.tip()`](EpicyclesHandleExt::tip) is the end of the last vector, which something can follow.
/// - [`arms.curve()`](EpicyclesHandleExt::curve) is what the tip has drawn.
///
/// ```
/// use fernim_fourier::*;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let outline = Triangle(2.0).build();
/// let arms = sc.add(Epicycles(&outline, 20));
/// let curve = sc.add(arms.curve().stroke(YELLOW, 5.0).fading(0.3));
/// sc.play(arms.anim().turn(1.0).rate(linear).duration(4.0));
/// sc.play(FadeOut(arms));
/// ```
///
/// They can be moved, turned and scaled as any other item, and the tip and the curve go with
/// them.
///
/// # Parts
///
/// The root has a child for each vector, with the circle and the vector: `arms.part(&[3, 0])` is
/// the fourth circle. The style that they are given stays as they turn: a color for all of them,
/// as that of `arms.anim().color(RED)`, takes away what makes the small ones fainter. But
/// their points are drawn again each time that the turn or the number of vectors changes. Those
/// that are not seen, or have no length, have no points.
///
/// After a [`Transform`](struct@fernim_core::anim::Transform) into something else there is nothing
/// left to turn: only the tip and the curve do, and moving what they are now does not take those
/// two along. Into others like these, it changes the drawing and not the series: for that there
/// is [`ReplacementTransform`](struct@fernim_core::anim::ReplacementTransform).
#[derive(Clone, Debug)]
pub struct Epicycles {
    wave: Arc<Wave>,
    /// Shared, as there may be thousands of items in it and whatever follows the tip reads them.
    root: Arc<VItem>,
    /// Where they were when the root was changed for the last time, for when it is something else.
    place: Place,
    turn: f64,
    /// How many vectors there are. The last one is growing if it is not a whole number.
    shown: f64,
    /// Whether the root is what a `Transform` has made of it: then turning alone does not draw
    /// them again.
    is_another: bool,
    /// The paint and the width of the circles and of the vectors, as they were given.
    #[cfg(feature = "files")]
    strokes: [(Paint, f32); 2],
}

/// How some [`Epicycles`] are made, for a file: their series, and not the figure that it is of.
#[cfg(feature = "files")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EpicyclesData {
    center: fernim_core::item::Point,
    /// The frequency, the radius and the angle of each vector.
    terms: Vec<(i32, f32, f32)>,
    turn: f64,
    vectors: f64,
    circles: (Paint, f32),
    arrows: (Paint, f32),
}

#[cfg(feature = "files")]
impl file::Object for EpicyclesData {
    const NAME: &'static str = "Epicycles";
    type Item = Epicycles;
    fn draw(&self) -> Epicycles {
        let terms = self.terms.iter().map(|&(frequency, radius, angle)| Term {
            frequency,
            radius,
            angle,
        });
        let series = Series {
            center: self.center.0,
            terms: terms.collect(),
        };
        let mut arms = Epicycles::of(series);
        arms.turn = self.turn;
        arms.shown = self.vectors.clamp(0.0, arms.at_most(usize::MAX));
        arms.draw();
        let ((circles, thin), (arrows, thick)) = (self.circles.clone(), self.arrows.clone());
        arms.circles_stroke(circles, thin)
            .vectors_stroke(arrows, thick)
    }
}

impl Epicycles {
    /// Creates the `n` vectors that draw the outline of `figure`, at turn `0`.
    ///
    /// The circles are blue and thin, and the vectors are white. The smaller they are, the fainter.
    ///
    /// # Panics
    ///
    /// As [`fourier_series`].
    #[track_caller]
    pub fn new(figure: &impl Visual, n: usize) -> Self {
        Self::of(fourier_series(figure, n))
    }

    fn of(series: Series) -> Self {
        let n = series.terms.len();
        let marks = [ORIGIN, RIGHT, UP];
        let pair = |_| VItem::group(vec![VItem::empty(), VItem::empty()]);
        let mut root = VItem::group((0..n).map(pair).collect());
        root.marks = marks.to_vec();
        root.marks.resize(ROOT_MARKS, ORIGIN);
        let mut arms = Self {
            wave: Arc::new(Wave {
                series,
                tables: Mutex::default(),
            }),
            root: Arc::new(root),
            place: Place::new(marks),
            turn: 0.0,
            shown: n as f64,
            is_another: false,
            #[cfg(feature = "files")]
            strokes: [const { (Paint::Solid(WHITE), 0.0) }; 2],
        };
        arms.draw();
        arms.circles_stroke(BLUE, 1.5).vectors_stroke(WHITE, 2.0)
    }

    /// Sets the paint and the width of the circles. The smaller ones are fainter: the opacity of
    /// the paint is multiplied by something between 0.15 and 0.5, which goes with the square
    /// root of the radius.
    #[track_caller]
    pub fn circles_stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        #[cfg(feature = "files")]
        {
            self.strokes[0] = (paint.clone(), width);
        }
        self.each_part(0, CIRCLES, |circle, opacity| {
            circle.stroke = Stroke::new(faint(&paint, opacity), width);
        });
        self
    }

    /// Sets the paint and the width of the vectors. The smaller ones are fainter, as with the
    /// [circles](Self::circles_stroke), but between 0.35 and 1: near the tip there are many of
    /// them, and they would hide the curve.
    #[track_caller]
    pub fn vectors_stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        #[cfg(feature = "files")]
        {
            self.strokes[1] = (paint.clone(), width);
        }
        self.each_part(1, VECTORS, |vector, opacity| {
            let paint = faint(&paint, opacity);
            vector.fill(paint.clone(), 1.0);
            vector.stroke(paint, width);
        });
        self
    }

    /// Changes the child number `part` of each vector, with an opacity between those of the
    /// shortest and of the longest one.
    fn each_part(&mut self, part: usize, [least, most]: [f32; 2], f: impl Fn(&mut VItem, f32)) {
        let wave = self.wave.clone();
        let terms = &wave.series.terms;
        let largest = terms
            .iter()
            .map(|t| t.radius)
            .fold(f32::MIN_POSITIVE, f32::max);
        for (child, term) in self.root_mut().children.iter_mut().zip(terms) {
            if let Some(v) = child.children.get_mut(part) {
                f(v, least + (most - least) * (term.radius / largest).sqrt());
            }
        }
    }

    /// Starts at `turn`: `1` is when the figure has been drawn once. To change it later there is
    /// [`set_turn`](Self::set_turn).
    ///
    /// # Panics
    ///
    /// If it is not finite.
    #[track_caller]
    pub fn turn(mut self, turn: f32) -> Self {
        self.set_turn(turn);
        self
    }

    /// Shows only the first `n` vectors, or all of them if they are fewer. To change it later
    /// there is [`set_vectors`](Self::set_vectors).
    pub fn vectors(mut self, n: usize) -> Self {
        self.set_vectors(n);
        self
    }

    /// Goes to `turn` at once.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let arms = sc.add(Epicycles(&Square(2.0).build(), 20));
    /// sc.play(arms.anim().turn(1.0));
    /// // to draw it again from the start
    /// sc.set(arms, |arms| arms.set_turn(0.0));
    /// ```
    ///
    /// # Panics
    ///
    /// If it is not finite.
    #[track_caller]
    pub fn set_turn(&mut self, turn: f32) {
        self.turn = check_turn(turn);
        self.draw();
    }

    /// Shows the first `n` vectors, or all of them if they are fewer, at once.
    pub fn set_vectors(&mut self, n: usize) {
        self.shown = self.at_most(n);
        self.draw();
    }

    fn at_most(&self, n: usize) -> f64 {
        n.min(self.wave.series.terms.len()) as f64
    }

    /// The end of the last vector that is seen.
    pub fn tip(&self) -> Vec3 {
        self.tip_of(usize::MAX)
    }

    /// The end of the first `n` vectors, or of those that are seen if they are fewer.
    fn tip_of(&self, n: usize) -> Vec3 {
        let shown = self.shown.min(self.at_most(n));
        self.place().of(self.wave.at(self.turn, shown).at)
    }

    /// Where the drawing is, if it is still one.
    fn drawn_place(&self) -> Option<Place> {
        self.place_in(&self.root)
    }

    /// Where these vectors are if `root` is theirs.
    fn place_in(&self, root: &VItem) -> Option<Place> {
        let is_whole = root.is_group()
            && root.children.len() == self.wave.series.terms.len()
            && root.marks.len() == ROOT_MARKS;
        let marks = root.marks.first_chunk().filter(|_| is_whole);
        marks.map(|marks| Place::new(*marks))
    }

    fn place(&self) -> Place {
        self.drawn_place().unwrap_or(self.place)
    }

    /// The shortest vector that is drawn.
    fn shortest(&self) -> f64 {
        let radii = self.wave.series.terms.iter().map(|t| f64::from(t.radius));
        NOTHING * radii.fold(0.0, f64::max)
    }

    /// Draws the circles and the vectors where they are at the turn. What is no longer a circle
    /// or a vector is left as it is.
    fn draw(&mut self) {
        let Some(place) = self.drawn_place() else {
            return;
        };
        self.place = place;
        self.is_another = false;
        let shortest = self.shortest();
        let (turn, shown) = (self.turn, self.shown);
        let mut from = self.wave.series.start();
        let children = &mut Arc::make_mut(&mut self.root).children;
        for (i, (child, term)) in children.iter_mut().zip(&self.wave.series.terms).enumerate() {
            let part = part_of(i, shown);
            let radius = f64::from(term.radius) * part;
            let by = if part > 0.0 {
                term.at(turn) * part
            } else {
                DVec2::ZERO
            };
            if child.is_group()
                && let [circle, vector, ..] = child.children.as_mut_slice()
            {
                for v in [&mut *circle, &mut *vector] {
                    if v.kind.is_curves() {
                        v.points.clear();
                        v.subpath_starts.clear();
                        v.subpath_starts.push(0);
                    }
                }
                if radius > shortest {
                    draw_circle(circle, &place, from, radius);
                    draw_vector(vector, &place, from, by);
                }
            }
            from += by;
        }
    }

    /// What the tip draws between two turns, or in the last one if there are more, with `shown`
    /// vectors that are at `place`.
    fn path(&self, turns: Range<f64>, shown: f64, place: &Place) -> Path {
        let (start, turn) = (turns.start, turns.end);
        let longest = self
            .wave
            .vectors(shown)
            .map(|(t, part)| f64::from(t.radius) * part);
        if turn == start || longest.fold(0.0, f64::max) <= self.shortest() {
            return Path::default();
        }
        let table = &self.wave.table(shown).0;
        let direction = (turn - start).signum();
        let end = self.wave.at(turn, shown);
        // without the whole turns before it: they could be too many to count
        let (from, start, turn) = if (turn - start).abs() > 1.0 {
            (turn.fract(), end, turn.fract() + direction)
        } else {
            let whole = start.trunc();
            let from = start - whole;
            let first = if from == 0.0 {
                table[0]
            } else {
                self.wave.at(from, shown)
            };
            (from, first, turn - whole)
        };
        // counted in steps of the table along the way, and without those that are at its ends
        let count = table.len() as f64;
        let (first, last) = (from * direction * count, turn * direction * count);
        let inside = (first + SAME).floor() as i64 + 1..(last - SAME).ceil() as i64;
        let steps = inside.map(|k| {
            let i = (k * direction as i64).rem_euclid(table.len() as i64);
            (k as f64, table[i as usize])
        });

        let mut path = Path {
            points: Vec::with_capacity(4 * (last - first) as usize + 8),
            inner: [1.0, 0.0],
        };
        let mut before = (first, start, place.of(start.at));
        for (k, now) in steps.chain([(last, end)]) {
            let (k0, last_place, p) = before;
            // from a speed for each turn to the handle of a curve
            let step = (k - k0) / count * direction / 3.0;
            let q = place.of(now.at);
            path.points.extend([
                p,
                place.of(last_place.at + last_place.speed * step),
                place.of(now.at - now.speed * step),
                q,
            ]);
            let done = |k: f64| ((k - first) / (last - first)) as f32;
            if path.points.len() == 4 {
                path.inner[0] = done(k);
            }
            path.inner[1] = done(k0);
            before = (k, now, q);
        }
        path
    }
}

/// `paint` with its opacity multiplied.
fn faint(paint: &Paint, opacity: f32) -> Paint {
    let mut paint = paint.clone();
    paint.scale_alpha(opacity);
    paint
}

#[track_caller]
fn check_turn(turn: f32) -> f64 {
    assert!(
        turn.is_finite(),
        "fernim: the turn of some epicycles must be finite, got {turn}"
    );
    turn.into()
}

#[track_caller]
fn check_oldest(oldest: f32) {
    assert!(
        (0.0..=1.0).contains(&oldest),
        "fernim: the opacity of the oldest point must be between 0 and 1, got {oldest}"
    );
}

/// Two places of the curve nearer than this part of a step are the same one.
const SAME: f64 = 1e-3;

/// Points of the curve of some epicycles, four for each of its curves.
#[derive(Default)]
struct Path {
    points: Vec<Vec3>,
    /// How much of the way is made where its first curve ends and where its last one starts.
    /// The rest are all as long.
    inner: [f32; 2],
}

impl Path {
    /// `paint` along it, with the opacity `oldest` at the start and its own at the end.
    fn faded(&self, paint: &Paint, oldest: f32) -> Paint {
        let count = self.points.len() / 4;
        let along = |i: usize| i as f32 / count as f32;
        let opacity = |s: f32, done: f32| (s, oldest + (1.0 - oldest) * done);
        let [first, last] = self.inner;
        let mut knots = vec![opacity(0.0, 0.0), opacity(along(1), first)];
        if count > 1 {
            knots.extend([opacity(along(count - 1), last), opacity(1.0, 1.0)]);
            knots.dedup_by_key(|k| k.0);
        }
        paint.with_opacity_along(&knots, &self.points)
    }
}

/// The points of a circle of radius `1`, with as many curves as one of radius `radius` needs.
fn unit_circle(radius: f64) -> &'static [Vec3] {
    static UNIT: [OnceLock<Vec<Vec3>>; 2] = [const { OnceLock::new() }; 2];
    let (i, curves) = if radius < 0.25 { (0, 4) } else { (1, 8) };
    UNIT[i].get_or_init(|| arc_bezier_points(1.0, 0.0, TAU as f32, curves))
}

fn draw_circle(v: &mut VItem, place: &Place, center: DVec2, radius: f64) {
    if !v.kind.is_curves() {
        return;
    }
    let on_circle = |p: &Vec3| place.of(center + p.truncate().as_dvec2() * radius);
    v.points.extend(unit_circle(radius).iter().map(on_circle));
}

/// A line, and a triangle at its end unless it is too short.
fn draw_vector(v: &mut VItem, place: &Place, from: DVec2, by: DVec2) {
    if !v.kind.is_curves() {
        return;
    }
    let long = by.length();
    if long < SHORTEST_WITH_TIP {
        v.points
            .extend(line_bezier(place.of(from), place.of(from + by)));
        return;
    }
    let tip = by / long * (TIP * long).min(LONGEST_TIP);
    let base = from + by - tip;
    let side = tip.perp() * TIP_SIDE;
    let [from, to, base, left, right] =
        [from, from + by, base, base + side, base - side].map(|p| place.of(p));
    for (a, b) in [(from, base), (right, to), (to, left), (left, right)] {
        v.points.extend(line_bezier(a, b));
    }
    v.subpath_starts.push(4);
}

impl Item for Epicycles {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "turn" => Some(self.turn),
            _ => None,
        }
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<file::Description, file::NotSaved> {
        self.describe()
    }

    #[cfg(feature = "files")]
    fn drawn(&self) -> Option<&VItem> {
        Some(self.root())
    }

    #[cfg(feature = "files")]
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &file::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        use file::{args as arg, no_step};
        Ok(match name {
            "turn" => b.turn(arg(name, args)?),
            "vectors" => b.vectors(arg(name, args)?),
            _ => return Err(no_step(name)),
        })
    }

    #[cfg(feature = "files")]
    fn tip_in_file(h: Handle<Self>, n: Option<usize>) -> Option<Follow> {
        Some(n.map_or_else(|| h.tip(), |n| h.tip_of(n)))
    }

    #[cfg(feature = "files")]
    fn by_itself(
        h: Handle<Self>,
        name: &str,
        fields: &mut file::Fields,
    ) -> Option<Result<Option<Box<dyn Animation>>, String>> {
        Some(fernim_core::scene::read_run(h, name, fields))
    }
}

impl Visual for Epicycles {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<file::Description, file::NotSaved> {
        let series = &self.wave.series;
        let [circles, arrows] = self.strokes.clone();
        let data = EpicyclesData {
            center: fernim_core::item::Point(series.center),
            terms: (series.terms.iter())
                .map(|t| (t.frequency, t.radius, t.angle))
                .collect(),
            turn: self.turn,
            vectors: self.shown,
            circles,
            arrows,
        };
        file::describe_as(&data, &self.root)
    }

    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        // it may be replaced by something else, and then this is the last time to know it
        self.place = self.place();
        Arc::make_mut(&mut self.root)
    }
    fn turned_into_another(&mut self) {
        self.is_another = true;
    }
}

impl Runs for Epicycles {
    const WORDS: Words = Words {
        run: "spin",
        runs: "spins",
        value: "turn",
        stop: "`spin(0.0)` or `spin_until`",
        all: "`spin` or `spin_until`",
    };
    fn read(&self) -> f64 {
        self.turn
    }
    fn put(&mut self, turn: f64) {
        self.turn = turn;
        if !self.is_another {
            self.draw();
        }
    }
    fn from_rest(far: f64) -> f64 {
        8.0 * far
    }
}

impl Interpolate for Epicycles {
    /// Interpolates the turn, how many vectors there are, the place and the style. Of two that
    /// were made apart only the drawing is interpolated: until the end, the
    /// series is that of `self`.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        let (from, to) = align_in_place(&self.root, &other.root);
        let mut out = Self {
            wave: self.wave.clone(),
            root: Arc::new(from.interpolate(&to, t)),
            place: self.place().blend(&other.place(), t),
            turn: blend(self.turn, other.turn, t),
            shown: blend(self.shown, other.shown, t).clamp(0.0, self.at_most(usize::MAX)),
            is_another: false,
            #[cfg(feature = "files")]
            strokes: self.strokes.clone(),
        };
        if Arc::ptr_eq(&self.wave, &other.wave) {
            out.draw();
        }
        out
    }
}

/// Exact at `0` and at `1`.
fn blend(from: f64, to: f64, t: f32) -> f64 {
    let t = f64::from(t);
    from * (1.0 - t) + to * t
}

/// The steps of `arms.anim()` that some [`Epicycles`](struct@Epicycles) have.
pub trait EpicyclesAnimExt: Sized {
    /// Turns the vectors until `turn`, counted from when they were made: at `1` they have drawn
    /// the figure once, and at `2` twice. They turn backwards if it is less than now.
    ///
    /// It goes together with the other steps, in any order: they turn after the others have
    /// acted. Of two turns in one builder, only the last one counts.
    ///
    /// # Panics
    ///
    /// If it is not finite. When played, if they [turn by themselves](EpicyclesHandleExt::spin).
    #[track_caller]
    fn turn(self, turn: f32) -> Self;

    /// Changes how many vectors are seen to `n`, or to all of them if they are fewer. They come in
    /// one after another, and each grows from nothing, so the figure changes without jumps.
    ///
    /// It goes with the other steps as [`turn`](Self::turn) does.
    fn vectors(self, n: usize) -> Self;
}

impl EpicyclesAnimExt for AnimBuilder<Epicycles> {
    #[track_caller]
    fn turn(self, turn: f32) -> Self {
        let turn = check_turn(turn);
        let step = |b: Self| {
            let b = b.final_op("turn", move |start, a, out| {
                out.turn = blend(start.turn, turn, a);
            });
            draw_last(b.driving("`turn`"))
        };
        said!(self, "turn", turn as f32, step)
    }

    fn vectors(self, n: usize) -> Self {
        let step = |b: Self| {
            draw_last(b.final_op("vectors", move |start, a, out| {
                let shown = blend(start.shown, start.at_most(n), a);
                // a rate may go beyond the ends
                out.shown = shown.clamp(0.0, start.at_most(usize::MAX));
            }))
        };
        said!(self, "vectors", n, step)
    }
}

/// Draws once, after both have changed.
fn draw_last(b: AnimBuilder<Epicycles>) -> AnimBuilder<Epicycles> {
    b.final_op("draw", |_, _, out| out.draw())
}

/// What some [`Epicycles`](struct@Epicycles) in a scene can do.
pub trait EpicyclesHandleExt: Sized {
    /// The end of the last vector that is seen, wherever it goes: for the camera, for an
    /// [`Inset`](struct@fernim_core::scene::Inset) or for anything else that follows a point. If they
    /// turn into another item, as in
    /// [`ReplacementTransform`](struct@fernim_core::anim::ReplacementTransform), it stays where it went.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    /// use fernim_core::scene::Inset;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let arms = sc.add(Epicycles(&Square(2.0).build(), 20));
    /// let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(arms.tip(), 0.6).on(&mut sc);
    /// sc.play(lens.open());
    /// sc.play(arms.anim().turn(1.0));
    /// ```
    fn tip(self) -> Follow;

    /// The end of the first `n` vectors, or of those that are seen if they are fewer. It is
    /// always near the [`tip`](Self::tip), and its way is smoother.
    ///
    /// So it is for a camera or an [`Inset`](struct@fernim_core::scene::Inset) that looks from near: with
    /// many vectors the tip never goes straight for long, and they would shake with it.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let arms = sc.add(Epicycles(&Square(2.0).build(), 300));
    /// let (cam, near) = (sc.camera(), arms.tip_of(50));
    /// sc.always(cam, move |cam, cx| cam.focus = cx.at(&near));
    /// sc.play(arms.spin(0.1));
    /// assert!(sc.get(cam).focus.distance(sc.get(arms).tip()) < 0.1);
    /// ```
    fn tip_of(self, n: usize) -> Follow;

    /// Makes the vectors turn by themselves, at `speed` turns per second, during all the
    /// `play`s and `wait`s that follow. They turn backwards if it is negative, and `spin(0.0)`
    /// stops them.
    ///
    /// The animation is the change of speed, from the one that they have: it lasts 1 s, unless
    /// there is a [`duration`](Run::duration), and is as slow at the start as at the end. With
    /// [`until`](Run::until) they get to a turn with that speed.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let arms = Epicycles(&Square(2.0).build(), 50).vectors(1).on(&mut sc);
    /// sc.add(arms.curve());
    /// sc.play((FadeIn(arms), arms.spin(0.3)));
    /// sc.wait(2.0); // they go on
    /// sc.play(arms.anim().vectors(50)); // also here
    /// sc.play(arms.spin(0.05)); // more slowly
    /// sc.play(arms.spin_until(2.0)); // and they stop when the second turn ends
    /// ```
    ///
    /// # While they turn
    ///
    /// They can be moved, faded, given a style or another number of vectors, and be hidden and
    /// shown again, also in the same `play`. What changes the turn itself panics:
    /// [`turn`](EpicyclesAnimExt::turn), [`to`](AnimBuilder::to), an animation of yours and
    /// [`Scene::set`]. What an animation does to the points of each vector, as
    /// [`Create`](struct@fernim_core::anim::Create) does, is not seen, because they are drawn again. The
    /// updaters of the item act on top of that. Once they have stopped, all of it works as
    /// always.
    ///
    /// In a [`Transform`](struct@fernim_core::anim::Transform) into something else the drawing starts
    /// from where it is and does not turn any more, and only the tip and the curve go on. If the
    /// speed changes in the same `play`, write that before it.
    ///
    /// # Panics
    ///
    /// When played, if `speed` is not finite, if they are [simulated](Scene::simulate), or if
    /// another animation changes the turn or its speed at the same time.
    fn spin(self, speed: f32) -> Run;

    /// Turns the vectors until `turn`, counted as in [`turn`](EpicyclesAnimExt::turn), and leaves
    /// them there.
    ///
    /// If they [turn by themselves](Self::spin), they keep their speed and slow down in the
    /// last second. If not, they start and stop slowly, and take 8 s for each turn. With a
    /// [`duration`](RunUntil::duration) they get there just in that time.
    ///
    /// How long they take is known when the `play` begins. In a
    /// [`Succession`](struct@fernim_core::anim::Succession), after something that changes the turn or
    /// the speed, give it a duration.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let arms = sc.add(Epicycles(&Square(2.0).build(), 50));
    /// sc.add(arms.curve());
    /// sc.play(arms.spin_until(1.0).duration(10.0));
    /// ```
    ///
    /// # Panics
    ///
    /// As [`spin`](Self::spin), and if `turn` is not ahead of vectors that turn by themselves.
    fn spin_until(self, turn: f32) -> RunUntil;

    /// What the tip has drawn: from turn `0` until now or, if there is more than one turn, in the
    /// last one. It is yellow and 4 wide.
    fn curve(self) -> EpicyclesCurve;
}

impl EpicyclesHandleExt for Handle<Epicycles> {
    fn tip(self) -> Follow {
        Follow::tip(self, None, move |cx| {
            let arms = cx.last_seen(self);
            cx.in_scene(arms.tip(), Placed::of(arms.root(), Placed::World))
        })
    }

    fn tip_of(self, n: usize) -> Follow {
        Follow::tip(self, Some(n), move |cx| {
            let arms = cx.last_seen(self);
            cx.in_scene(arms.tip_of(n), Placed::of(arms.root(), Placed::World))
        })
    }

    fn spin(self, speed: f32) -> Run {
        Run::new(self, speed)
    }

    fn spin_until(self, turn: f32) -> RunUntil {
        RunUntil::new(self, turn)
    }

    fn curve(self) -> EpicyclesCurve {
        EpicyclesCurve {
            arms: self,
            stroke: Stroke::new(YELLOW, 4.0),
            oldest: 1.0,
        }
    }
}

/// The curve that some [`Epicycles`](struct@Epicycles) draw: [`curve`](EpicyclesHandleExt::curve) gives it.
///
/// It goes from where the tip was at turn `0` to where it is, and always ends exactly there. After
/// more than one turn it is what was drawn in the last one, which is closed, so that nothing
/// is drawn twice. It is calculated from the series with the vectors that there are at each
/// instant: if more of them come in, all of the curve changes.
///
/// It grows on its own, without [`Create`](struct@fernim_core::anim::Create), which just shows it. It
/// goes with the vectors when they are moved, and stays when they are hidden or have turned into
/// another item. Its style can be animated, but not its shape: moving it alone does nothing, until
/// [`Scene::clear_updaters`] leaves it as it is.
///
/// It is drawn over the vectors if it is added after them, with the
/// [`z_index`](VItem#structfield.z_index) that they had then.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct EpicyclesCurve {
    arms: Handle<Epicycles>,
    stroke: Stroke,
    oldest: f32,
}

impl EpicyclesCurve {
    /// Sets its paint and its width.
    #[track_caller]
    pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.stroke = Stroke::new(paint, width);
        self
    }

    /// Fades it towards its start: `oldest` is the opacity of its oldest point, between `0` and
    /// `1`, and next to the tip it is `1`. In between it goes with the turn.
    ///
    /// After more than one turn its oldest point is where the tip is, and the bright end meets
    /// the faint one there.
    ///
    /// # Panics
    ///
    /// If it is not between `0` and `1`.
    #[track_caller]
    pub fn fading(mut self, oldest: f32) -> Self {
        check_oldest(oldest);
        self.oldest = oldest;
        self
    }
}

/// How it is in a file.
#[cfg(feature = "files")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EpicyclesCurveData {
    of: Handle<Epicycles>,
    stroke: Stroke,
    fading: f32,
}

#[cfg(feature = "files")]
impl file::SceneObject for EpicyclesCurveData {
    const NAME: &'static str = "EpicyclesCurve";
}

#[cfg(feature = "files")]
impl Addable for EpicyclesCurveData {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let mut curve = self.of.curve().fading(self.fading);
        curve.stroke = self.stroke;
        curve.add_to(scene, visible)
    }
}

impl Addable for EpicyclesCurve {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        #[cfg(feature = "files")]
        let saved = EpicyclesCurveData {
            of: self.arms,
            stroke: self.stroke.clone(),
            fading: self.oldest,
        };
        let h = scene.quietly(|scene| {
            let (arms, oldest) = (self.arms, self.oldest);
            let mut line = VItem::empty();
            line.stroke = self.stroke;
            line.z_index = scene.state(arms).root().z_index;
            let h = line.add_to(scene, visible);
            scene.always(h, move |line, cx: &mut UpdateCx| {
                let arms = cx.last_seen(arms);
                let path = arms.path(0.0..arms.turn, arms.shown, &arms.place());
                if oldest < 1.0 && !path.points.is_empty() {
                    line.stroke.paint = path.faded(&line.stroke.paint, oldest);
                }
                line.kind = Kind::Curves;
                line.points = path.points;
                line.subpath_starts = vec![0];
                if arms.root().placement.is_some() {
                    Placed::of(arms.root(), Placed::World).set_on(line);
                }
            });
            h
        });
        #[cfg(feature = "files")]
        {
            let name = <EpicyclesCurveData as file::SceneObject>::NAME;
            scene.said_object(h, visible, name, &saved);
        }
        h
    }
}

/// Short for [`Epicycles::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
#[track_caller]
pub fn Epicycles(figure: &impl Visual, n: usize) -> Epicycles {
    Epicycles::new(figure, n)
}

/// Lets a file have [`Epicycles`](struct@Epicycles), what they draw and a
/// [`FourierDrawing`](struct@FourierDrawing). `fernim::file::registry` has it done.
///
/// A program without it opens the file with a box in their place. There, a `spin_until` that has no
/// `duration` of its own lasts 1 s, since how long it takes depends on the vectors.
#[cfg(feature = "files")]
pub fn register(registry: &mut file::Registry) {
    registry.object::<EpicyclesData>();
    registry.in_scene::<EpicyclesCurveData>();
    registry.in_scene::<FourierDrawing>();
}
