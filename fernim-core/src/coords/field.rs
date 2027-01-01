//! Vector fields on coordinates: [`VectorField`](struct@VectorField), with an arrow at each place,
//! and [`StreamLines`](struct@StreamLines), the ways of what the field takes with it.

use super::redraw::Drawing;
use super::{Axes, Axes3D, ComplexPlane, CoordChange, CoordMap, CoordSystem, Graph, PolarPlane};
use crate::item::{
    Arrow3D, Cap, Fill, Interpolate, IntoColor, IntoItem, Item, ItemExt, Join, Paint, Placed,
    RenderList, Stroke, VItem, Visual, into_colors,
};
use crate::math::bezier::line_bezier;
use crate::math::color::Color;
use crate::math::complex::Complex;
use crate::math::consts::{BLUE, GREEN, RED, TAU, TRANSPARENT, YELLOW};
use crate::math::rate::smoothstep;
use crate::scene::{
    Addable, FRAME_HEIGHT, FRAME_WIDTH, FrameRect, Run, RunUntil, Runs, Scene, Words,
};
use crate::timeline::Handle;
use glam::{DVec3, Vec3};
use std::fmt;
use std::sync::Arc;

/// From coordinates to a vector, in coordinates too. It may not be finite. In a polar plane both are
/// in its places, `x` and `y`: see [`CoordMap::of_places`].
#[derive(Clone)]
pub(crate) struct FieldFn(Arc<dyn Fn(Vec3) -> Vec3 + Send + Sync>);

impl FieldFn {
    pub(crate) fn flat(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> Self {
        Self(Arc::new(move |c| {
            let (x, y) = f(c.x, c.y);
            Vec3::new(x, y, 0.0)
        }))
    }

    pub(crate) fn in_space(
        f: impl Fn(f32, f32, f32) -> (f32, f32, f32) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(move |c| f(c.x, c.y, c.z).into()))
    }

    pub(crate) fn complex(f: impl Fn(Complex) -> Complex + Send + Sync + 'static) -> Self {
        Self::flat(move |x, y| {
            let w = f(Complex::new(x, y));
            (w.re, w.im)
        })
    }

    /// The one of `(out, along) = f(r, angle)`: how long the vector is away from the center, and
    /// to where the angle grows.
    pub(crate) fn polar(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> Self {
        let at = move |r: f32, angle: f32| {
            let (out, along) = f(r, angle);
            let (sin, cos) = angle.sin_cos();
            Vec3::new(out * cos - along * sin, out * sin + along * cos, 0.0)
        };
        Self(Arc::new(move |p| {
            let r = p.x.hypot(p.y);
            let angle = p.y.atan2(p.x);
            let v = at(r, if angle < 0.0 { angle + TAU } else { angle });
            // the center has all the angles, and a vector only if it is the same for all of them
            let is_one = || (v - at(0.0, 2.0)).length() <= 1e-3 * v.length();
            if r > 0.0 || is_one() { v } else { Vec3::NAN }
        }))
    }

    /// The field and the map to draw it with. In a polar plane it goes no further than its edge.
    fn drawn_on(&self, map: &CoordMap) -> (Self, CoordMap) {
        if !map.is_polar() {
            return (self.clone(), map.clone());
        }
        let (field, edge) = (self.0.clone(), map.x_range().1 * 1.0001);
        let within = move |p: Vec3| {
            if p.length() <= edge {
                field(p)
            } else {
                Vec3::NAN
            }
        };
        (Self(Arc::new(within)), map.of_places())
    }

    fn at(&self, c: DVec3) -> DVec3 {
        (self.0)(c.as_vec3()).as_dvec3()
    }

    /// Where something at `c` is after a time `dt`, by the method of Runge and Kutta.
    pub(crate) fn step(&self, c: DVec3, dt: f64) -> DVec3 {
        let k1 = self.at(c);
        let k2 = self.at(c + k1 * (dt / 2.0));
        let k3 = self.at(c + k2 * (dt / 2.0));
        let k4 = self.at(c + k3 * dt);
        c + (k1 + 2.0 * k2 + 2.0 * k3 + k4) * (dt / 6.0)
    }

    pub(crate) fn velocity(&self, c: DVec3) -> DVec3 {
        self.at(c)
    }
}

/// The coordinates of the scene, as far as the default frame goes.
pub(crate) fn frame_map() -> CoordMap {
    let (w, h) = (FRAME_WIDTH / 2.0, FRAME_HEIGHT / 2.0);
    let corners = [(-w, -h), (w, -h), (-w, h)].map(|(x, y)| Vec3::new(x, y, 0.0));
    let range = |half: f32| (f64::from(-half), f64::from(half));
    CoordMap::new(corners, range(w), range(h))
}

/// The range of each axis, in places. In a flat system, that of z is only `0.0`.
fn ranges(map: &CoordMap) -> [(f64, f64); 3] {
    let short = |x: f64| f64::from(x as f32);
    map.place_ranges().map(|(a, b)| (short(a), short(b)))
}

/// How long the sides of the box of the ranges are, in the scene.
fn sides(map: &CoordMap) -> [f64; 3] {
    let [x, y, z] = ranges(map);
    let first = DVec3::new(x.0, y.0, z.0);
    [(x, DVec3::X), (y, DVec3::Y), (z, DVec3::Z)].map(|((a, b), axis)| {
        let far = map.at_places(first + axis * (b - a));
        far.distance(map.at_places(first))
    })
}

/// From the slowest to the fastest.
const COLORS: [Color; 4] = [BLUE, GREEN, YELLOW, RED];

/// The color at `t` from 0 to 1.
fn color_at(colors: &[Color], t: f32) -> Color {
    let last = colors.len() - 1;
    let at = t.clamp(0.0, 1.0) * last as f32;
    let i = (at as usize).min(last.saturating_sub(1));
    match colors {
        [color] => *color,
        _ => colors[i].lerp(colors[i + 1], at - i as f32),
    }
}

/// Panics if there are no colors.
#[track_caller]
fn scale_of(colors: impl IntoIterator<Item: IntoColor>) -> Vec<Color> {
    let colors = into_colors(colors);
    assert!(
        !colors.is_empty(),
        "fernim: a colorscale needs at least one color"
    );
    colors
}

// ---- Arrows ----

/// How far apart the arrows are in the scene, if nobody says how many there are: in a plane and
/// in space.
const APART: (f64, f64) = (0.6, 1.0);
/// The longest arrow, as a part of the space between them.
const LONGEST: f64 = 0.9;
/// The most arrows of a field.
const MOST_ARROWS: usize = 100_000;

#[derive(Clone)]
struct Arrows {
    field: FieldFn,
    /// How many there are along each axis.
    count: Option<[usize; 3]>,
    colors: Vec<Color>,
    opacity: f32,
    /// The magnitude of the longest ones.
    full: Option<f32>,
    /// The width of their shafts, as a part of their length.
    thick: f32,
}

impl Arrows {
    fn new(field: FieldFn) -> Self {
        Self {
            field,
            count: None,
            colors: COLORS.to_vec(),
            opacity: 1.0,
            full: None,
            thick: 0.075,
        }
    }

    /// Decides how many there are, so that there are as many when the axes change.
    fn settle(&mut self, map: &CoordMap) {
        let apart = if map.is_flat() { APART.0 } else { APART.1 };
        let fits = |side: f64| ((side / apart).round() as usize).clamp(1, 60) + 1;
        let mut count = sides(map).map(fits);
        if map.is_flat() {
            count[2] = 1;
        }
        self.count.get_or_insert(count);
    }

    /// The places of each arrow, the lowest row first.
    fn places(&self, map: &CoordMap) -> Vec<DVec3> {
        let [nx, ny, nz] = self.count.unwrap_or([1; 3]);
        let [x, y, z] = ranges(map);
        let at = |i: usize, n: usize, (a, b): (f64, f64)| match n {
            1 => (a + b) / 2.0,
            _ => a + (b - a) * i as f64 / (n - 1) as f64,
        };
        let rows = (0..nz).flat_map(|k| (0..ny).map(move |j| (j, k)));
        let all = rows.flat_map(|(j, k)| (0..nx).map(move |i| (i, j, k)));
        all.map(|(i, j, k)| DVec3::new(at(i, nx, x), at(j, ny, y), at(k, nz, z)))
            .collect()
    }
}

/// An arrow of the plane as one shape: `from` and `to`, how thick it is, and which way is out of
/// the plane.
fn flat_arrow([from, to]: [Vec3; 2], thick: f32, out: Vec3) -> Vec<Vec3> {
    let way = to - from;
    let long = way.length();
    let along = way / long;
    let side = out.cross(along).normalize_or_zero();
    let tip = long * 0.42;
    let (half, wing) = (long * thick / 2.0, tip * 0.42);
    let neck = to - along * tip * 0.86;
    let back = to - along * tip;
    let corners = [
        from + side * half,
        from - side * half,
        neck - side * half,
        back - side * wing,
        to,
        back + side * wing,
        neck + side * half,
    ];
    let next = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(next);
    sides.flat_map(|(a, b)| line_bezier(*a, *b)).collect()
}

impl Drawing for Arrows {
    fn draw(&self, map: &CoordMap) -> Option<VItem> {
        let (field, map) = &self.field.drawn_on(map);
        let places = self.places(map).into_iter().map(|p| map.numbers_at(p));
        let places: Vec<DVec3> = places.collect();
        let vectors: Vec<DVec3> = places.iter().map(|&c| field.at(c)).collect();
        let sizes = vectors.iter().map(|v| v.length()).filter(|n| n.is_finite());
        let full = self.full.map(f64::from);
        let full = full.unwrap_or_else(|| sizes.fold(0.0, f64::max));
        let count = self.count.unwrap_or([1; 3]);
        // the space between two of them, where it is the least
        let spaces = sides(map).into_iter().zip(count).filter(|(_, n)| *n > 1);
        let spaces = spaces.map(|(side, n)| side / (n - 1) as f64);
        let longest = LONGEST * spaces.fold(f64::INFINITY, f64::min);
        let longest = if longest.is_finite() { longest } else { 1.0 };
        let is_flat = map.is_flat();
        let origin = map.at_places(DVec3::ZERO);
        let toward = |axis: DVec3| map.at_places(axis) - origin;
        let out = toward(DVec3::X).cross(toward(DVec3::Y)).as_vec3();

        let arrows = places.iter().zip(vectors).map(|(&c, v)| {
            let size = v.length();
            let way = map.velocity(c, v).normalize_or_zero();
            let part = if full > 0.0 { size / full } else { 0.0 };
            let long = longest * part.min(1.0).sqrt();
            let is_seen = size.is_finite() && way != DVec3::ZERO && long > longest * 0.02;
            let half = if is_seen {
                way * long / 2.0
            } else {
                DVec3::ZERO
            };
            let part = if part.is_finite() { part as f32 } else { 0.0 };
            let color = color_at(&self.colors, part);
            let middle = map.c2p64(c);
            let ends = [middle - half, middle + half].map(|p| p.as_vec3());
            if !is_flat {
                let long = 2.0 * half.length() as f32;
                let arrow = Arrow3D::new(ends[0], ends[1]);
                let arrow = arrow.radius(long * self.thick / 2.0);
                let arrow = arrow.tip_size(long * 0.36, long * 0.24).resolution(10, 1);
                let opacity = if is_seen { self.opacity } else { 0.0 };
                // and not `build`, so that a file knows what it is
                return arrow.fill(color, opacity).into();
            }
            let mut arrow = VItem::empty();
            arrow.stroke = Stroke::new(TRANSPARENT, 0.0);
            arrow.fill = Fill::new(color, self.opacity);
            if is_seen {
                arrow.points = flat_arrow(ends, self.thick, out);
            }
            arrow
        });
        Some(VItem::group(arrows.collect()))
    }

    /// Stretched arrows would not be arrows.
    fn needs_redraw(&self, _: &CoordChange) -> bool {
        true
    }

    fn repaints(&self) -> bool {
        true
    }
}

/// A vector at each place of a grid, drawn as an arrow whose color says its magnitude. To be added
/// to a scene.
///
/// On some axes it comes from `axes.vector_field(f)`, where `f` goes from the coordinates to the
/// vector: `(x, y)` in [`Axes`](struct@super::Axes), `(x, y, z)` in
/// [`Axes3D`](struct@super::Axes3D), `(r, angle)` in a [`PolarPlane`](struct@super::PolarPlane)
/// and a [`Complex`] in a [`ComplexPlane`](struct@super::ComplexPlane). Called on their handle, the field is attached to them:
/// it is drawn again when their ranges change, and always covers them. `VectorField(f)` is on the
/// whole frame, with the coordinates of the scene.
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().on(&mut sc);
/// let field = axes.vector_field(|x, y| (y, -x)).on(&mut sc);
/// sc.play((Create(axes), LaggedStartMap(GrowFromCenter, field, 0.01)));
/// sc.play(axes.anim().x_range(-3.0..=3.0, 1.0));
/// ```
///
/// Each arrow has its middle at its place, and says the direction in the scene. The longest one
/// is almost as long as the space between them, and the length of the others goes as the square
/// root of their magnitude, so that the small ones are seen too. Where the field is zero, or not
/// finite, there is none.
///
/// It is a [`Graph`], with a child for each arrow, the lowest row first. For a field that changes,
/// draw it again with a [`Redraw`](struct@crate::scene::Redraw) and give it
/// [`full`](Self::full), or all the arrows change with the largest one:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = sc.add(Axes());
/// let t = sc.add(ValueTracker(0.0));
/// sc.add(Redraw(move |cx| {
///     let t = cx.value(t);
///     cx.get(axes).vector_field(move |x, y| (t * y, -x)).full(8.0)
/// }));
/// sc.play(t.anim().value(1.0));
/// ```
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct VectorField<S = CoordMap> {
    on: S,
    arrows: Arrows,
}

impl VectorField {
    /// The field `(vx, vy) = f(x, y)` on the frame, in the coordinates of the scene.
    pub fn new(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> Self {
        Self::of(frame_map(), FieldFn::flat(f))
    }
}

impl<S> VectorField<S> {
    fn of(on: S, field: FieldFn) -> Self {
        let arrows = Arrows::new(field);
        Self { on, arrows }
    }

    /// Sets how many arrows there are along each axis: `[nx, ny]`, or `[nx, ny, nz]` in space. By
    /// default there is one each 0.6 units, or each one in space.
    ///
    /// # Panics
    ///
    /// If there is none along some axis, or more than 100 000 in all.
    #[track_caller]
    pub fn count<const N: usize>(mut self, count: [usize; N]) -> Self {
        const { assert!(N == 2 || N == 3, "there are two or three axes") };
        let n: [usize; 3] = std::array::from_fn(|i| count.get(i).copied().unwrap_or(1));
        let all = n.iter().try_fold(1_usize, |all, n| all.checked_mul(*n));
        assert!(
            all.is_some_and(|all| (1..=MOST_ARROWS).contains(&all)),
            "fernim: a field has from 1 to {MOST_ARROWS} arrows, not {count:?}"
        );
        self.arrows.count = Some(n);
        self
    }

    /// Sets the colors, from a magnitude of `0` to the largest one, or to [`full`](Self::full)
    /// (default blue, green, yellow and red).
    ///
    /// # Panics
    ///
    /// If there are none.
    #[track_caller]
    pub fn colorscale(mut self, colors: impl IntoIterator<Item: IntoColor>) -> Self {
        self.arrows.colors = scale_of(colors);
        self
    }

    /// Paints all the arrows with one color.
    #[track_caller]
    pub fn color(mut self, color: impl IntoColor) -> Self {
        self.arrows.colors = vec![color.into_color()];
        self
    }

    /// Sets how opaque it is (default `1.0`).
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.arrows.opacity = opacity;
        self
    }

    /// Sets the magnitude that has the last color and the longest arrow, and any larger one too. By
    /// default it is the largest of those that are drawn.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn full(mut self, magnitude: f32) -> Self {
        assert!(
            magnitude.is_finite() && magnitude > 0.0,
            "fernim: a magnitude must be positive and finite, got {magnitude}"
        );
        self.arrows.full = Some(magnitude);
        self
    }

    /// Sets how thick the shafts are, as a part of the length of each arrow (default `0.075`).
    pub fn thickness(mut self, part: f32) -> Self {
        self.arrows.thick = part;
        self
    }
}

impl<S: fmt::Debug> fmt::Debug for VectorField<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("VectorField");
        f.field("on", &self.on).finish_non_exhaustive()
    }
}

impl IntoItem for VectorField {
    type Item = Graph;
    fn into_item(mut self) -> Graph {
        self.arrows.settle(&self.on);
        Graph::new(Arc::new(self.arrows), &self.on)
    }
}

impl From<VectorField> for VItem {
    fn from(field: VectorField) -> VItem {
        field.into_item().into()
    }
}

// ---- Lines ----

/// How far apart the lines are in the scene, unless it is told: in a plane and in space.
const BETWEEN: (f64, f64) = (0.42, 0.8);
/// The most time that a line lasts to each side of where it starts.
const LASTS: f64 = 12.0;
/// The most points of a line to each side.
const MOST_POINTS: usize = 600;

/// What says how the lines are.
#[derive(Clone)]
struct Threads {
    field: FieldFn,
    between: Option<f64>,
    colors: Vec<Color>,
    opacity: f32,
    width: f32,
    full: Option<f32>,
}

/// A line of the field: where it goes, how fast, and when it is there.
struct Thread {
    points: Vec<(DVec3, DVec3, f64)>,
}

/// The points of the lines that there are already, by where they are in the ranges.
struct Taken {
    count: [usize; 3],
    /// In each cell, the points in the scene, the line of each one and its number in it.
    cells: Vec<Vec<(DVec3, usize, i32)>>,
}

/// How many points of a line are near one of them only because they come one after another.
const NEXT: i32 = 14;

impl Taken {
    /// Its cells are as wide as the space between lines at least.
    fn new(map: &CoordMap, between: f64) -> Self {
        let cells = |side: f64| ((side / between).floor() as usize).clamp(1, 200);
        let mut count = sides(map).map(cells);
        if map.is_flat() {
            count[2] = 1;
        }
        Self {
            count,
            cells: vec![Vec::new(); count.iter().product()],
        }
    }

    /// The place of some coordinates among `count` cells, if they are in the ranges.
    fn of(&self, c: DVec3, ranges: &[(f64, f64); 3]) -> Option<[usize; 3]> {
        let mut at = [0; 3];
        for (i, (value, (a, b))) in c.to_array().into_iter().zip(ranges).enumerate() {
            if b == a {
                continue;
            }
            let part = (value - a) / (b - a);
            if !(0.0..=1.0).contains(&part) {
                return None;
            }
            at[i] = ((part * self.count[i] as f64) as usize).min(self.count[i] - 1);
        }
        Some(at)
    }

    fn cell(&self, at: [usize; 3]) -> usize {
        let [nx, ny, _] = self.count;
        (at[2] * ny + at[1]) * nx + at[0]
    }

    fn add(&mut self, at: [usize; 3], p: DVec3, line: usize, k: i32) {
        let cell = self.cell(at);
        self.cells[cell].push((p, line, k));
    }

    /// The distance from `p` to the nearest point of another line, or of another part of its own.
    fn nearest(&self, at: [usize; 3], p: DVec3, line: usize, k: i32) -> f64 {
        let around = |i: usize| at[i].saturating_sub(1)..=(at[i] + 1).min(self.count[i] - 1);
        let mut best = f64::INFINITY;
        for z in around(2) {
            for y in around(1) {
                for x in around(0) {
                    for (q, other, n) in &self.cells[self.cell([x, y, z])] {
                        if *other != line || (n - k).abs() > NEXT {
                            best = best.min(p.distance_squared(*q));
                        }
                    }
                }
            }
        }
        best.sqrt()
    }

    /// Takes out all the points of a line.
    fn forget(&mut self, line: usize) {
        for cell in &mut self.cells {
            cell.retain(|(_, other, _)| *other != line);
        }
    }

    /// Places where a line may start, from the edge to the middle, so that the lines come in from
    /// outside: two in each cell along each axis, as parts of the ranges.
    fn starts(&self) -> Vec<[f64; 3]> {
        let [nx, ny, nz] = self.count.map(|n| if n > 1 { 2 * n } else { 1 });
        let rows = (0..nz).flat_map(|k| (0..ny).map(move |j| (j, k)));
        let all = rows.flat_map(|(j, k)| (0..nx).map(move |i| [i, j, k]));
        let mut all: Vec<_> = all.collect();
        let depth = |at: &[usize; 3]| {
            let sides = at.iter().zip([nx, ny, nz]).filter(|(_, n)| *n > 1);
            sides.map(|(i, n)| (*i).min(n - 1 - i)).min().unwrap_or(0)
        };
        all.sort_by_key(depth);
        let part = |i: usize, n: usize| (i as f64 + 0.5) / n as f64;
        all.into_iter()
            .map(|[i, j, k]| [part(i, nx), part(j, ny), part(k, nz)])
            .collect()
    }
}

impl Threads {
    fn new(field: FieldFn) -> Self {
        Self {
            field,
            between: None,
            colors: COLORS.to_vec(),
            opacity: 1.0,
            width: 2.5,
            full: None,
        }
    }

    /// The lines that cover the ranges, each as long as it can be without getting near another.
    fn trace(&self, map: &CoordMap) -> Vec<Thread> {
        let usual = if map.is_flat() { BETWEEN.0 } else { BETWEEN.1 };
        let between = self.between.unwrap_or(usual);
        let ranges = ranges(map);
        let mut taken = Taken::new(map, between);
        let mut threads = Vec::new();
        for part in taken.starts() {
            let start: [f64; 3] = std::array::from_fn(|i| {
                let (a, b) = ranges[i];
                a + (b - a) * part[i]
            });
            let start = DVec3::from_array(start);
            let id = threads.len();
            let at = taken.of(start, &ranges).unwrap_or_default();
            let start = map.numbers_at(start);
            if taken.nearest(at, map.c2p64(start), id, 0) < 0.9 * between {
                continue;
            }
            let mut follow = |way| self.follow(start, way, id, map, &ranges, &mut taken, between);
            let (after, is_closed) = follow(1.0);
            let mut before = if is_closed {
                Vec::new()
            } else {
                follow(-1.0).0
            };
            before.reverse();
            before.pop(); // the start, which both have
            before.extend(after);
            let long: f64 = before
                .windows(2)
                .map(|w| map.c2p64(w[0].0).distance(map.c2p64(w[1].0)))
                .sum();
            if long < 1.2 * between {
                // too short to say anything
                taken.forget(id);
                continue;
            }
            let first = before[0].2;
            before.iter_mut().for_each(|p| p.2 -= first);
            threads.push(Thread { points: before });
        }
        threads
    }

    /// Goes with the field from `start`, or against it if `way` is negative, until it leaves the
    /// ranges, stops or gets to where there is another line. Tells whether it has come back to the
    /// start.
    #[allow(clippy::too_many_arguments)]
    fn follow(
        &self,
        start: DVec3,
        way: f64,
        id: usize,
        map: &CoordMap,
        ranges: &[(f64, f64); 3],
        taken: &mut Taken,
        between: f64,
    ) -> (Vec<(DVec3, DVec3, f64)>, bool) {
        let (mut c, mut t) = (start, 0.0_f64);
        let first = map.c2p64(start);
        let mut points: Vec<(DVec3, DVec3, f64)> = Vec::new();
        for k in 0..MOST_POINTS as i32 {
            let v = self.field.velocity(c);
            let Some(at) = taken.of(map.to_places(c), ranges).filter(|_| v.is_finite()) else {
                break;
            };
            let p = map.c2p64(c);
            let k = if way < 0.0 { -k } else { k };
            if k > NEXT && p.distance(first) < 0.75 * between {
                // it goes on until it is as near the start as it can be
                if let Some(dt) = self.closes(c, start, way, map, between) {
                    points.push((c, v, t));
                    points.push((start, self.field.velocity(start), t + way * dt));
                    return (points, true);
                }
            }
            if taken.nearest(at, p, id, k) < 0.5 * between {
                break;
            }
            points.push((c, v, t));
            taken.add(at, p, id, k);
            let fast = map.velocity(c, v).length();
            if fast < 1e-6 || t.abs() >= LASTS {
                break;
            }
            let dt = (0.2 * between / fast).min(0.1);
            c = self.field.step(c, way * dt);
            t += way * dt;
        }
        (points, false)
    }

    /// In how long something at `c`, near `start`, gets to it, if it does.
    fn closes(&self, c: DVec3, start: DVec3, way: f64, map: &CoordMap, near: f64) -> Option<f64> {
        let far = |c: DVec3| map.c2p64(c).distance(map.c2p64(start));
        let speed = map.velocity(c, self.field.velocity(c)).length();
        let dt = 0.01 * near / speed;
        let (mut c, mut best) = (c, (far(c), 0.0));
        for i in 1..=100 {
            c = self.field.step(c, way * dt);
            if far(c) < best.0 {
                best = (far(c), f64::from(i) * dt);
            }
        }
        (best.0 < 0.03 * near).then_some(best.1)
    }

    fn draw(&self, map: &CoordMap) -> (VItem, Vec<Vec<f32>>) {
        let (field, map) = &self.field.drawn_on(map);
        let on_it = Self {
            field: field.clone(),
            ..self.clone()
        };
        let threads = on_it.trace(map);
        let sizes = threads.iter().flat_map(|t| &t.points).map(|p| p.1.length());
        let full = self.full.map(f64::from);
        let full = full.unwrap_or_else(|| sizes.fold(0.0, f64::max));
        let mut times = Vec::new();
        let lines = threads.into_iter().map(|thread| {
            let at = |i: usize| {
                let (c, v, t) = thread.points[i];
                (map.c2p64(c), map.velocity(c, v), t)
            };
            let mut line = VItem::empty();
            for i in 1..thread.points.len() {
                let ((a, va, ta), (b, vb, tb)) = (at(i - 1), at(i));
                let third = (tb - ta) / 3.0;
                let curve = [a, a + va * third, b - vb * third, b];
                line.points.extend(curve.map(|p| p.as_vec3()));
            }
            let part = |v: DVec3| if full > 0.0 { v.length() / full } else { 0.0 };
            let colors = thread.points.iter().map(|(_, v, _)| {
                let color = color_at(&self.colors, part(*v) as f32);
                Color(color.0, color.1, color.2, color.3 * self.opacity)
            });
            line.stroke = Stroke::new(Paint::per_point(colors), self.width);
            line.stroke.cap = Cap::Round;
            line.stroke.join = Join::Round;
            line.fill = Fill::new(TRANSPARENT, 0.0);
            times.push(thread.points.iter().map(|p| p.2 as f32).collect());
            line
        });
        (VItem::group(lines.collect()), times)
    }
}

/// The lines of a vector field: the ways of what it takes with it. To be added to a scene.
///
/// They come from `axes.stream_lines(f)`, with the same `f` as those of a
/// [`VectorField`](struct@VectorField), in the plane or in space. `StreamLines(f)` is on the whole
/// frame, with the coordinates of the scene.
///
/// They cover the ranges of the axes, about as far from each other everywhere: each one ends where
/// it would get near another. With [`flow`](Handle::flow) they run by themselves, each part as
/// fast as the field is there:
///
/// ```
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().on(&mut sc);
/// let lines = axes.stream_lines(|x, y| (y, -x.sin())).on(&mut sc);
/// sc.play(Create(lines).duration(2.0));
/// sc.play(lines.flow(1.0));
/// sc.wait(4.0); // here they go on
/// ```
///
/// Those of a handle are attached to the axes. If the ranges change they are stretched with them,
/// so they are still those of the field, but do not go further than they did.
///
/// Its item is a [`Streams`], with a child for each line.
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct StreamLines<S = CoordMap> {
    on: S,
    threads: Threads,
}

impl StreamLines {
    /// The lines of the field `(vx, vy) = f(x, y)` on the frame, in the coordinates of the scene.
    pub fn new(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> Self {
        Self::of(frame_map(), FieldFn::flat(f))
    }
}

impl<S> StreamLines<S> {
    fn of(on: S, field: FieldFn) -> Self {
        let threads = Threads::new(field);
        Self { on, threads }
    }

    /// Sets about how far apart the lines are, in the scene (default 0.42, and 0.8 in space).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn spacing(mut self, spacing: f32) -> Self {
        assert!(
            spacing.is_finite() && spacing > 0.0,
            "fernim: the space between lines must be positive and finite, got {spacing}"
        );
        self.threads.between = Some(spacing.into());
        self
    }

    /// Sets the colors, from a magnitude of `0` to the largest one, or to [`full`](Self::full)
    /// (default blue, green, yellow and red).
    ///
    /// # Panics
    ///
    /// If there are none.
    #[track_caller]
    pub fn colorscale(mut self, colors: impl IntoIterator<Item: IntoColor>) -> Self {
        self.threads.colors = scale_of(colors);
        self
    }

    /// Paints all the lines with one color.
    #[track_caller]
    pub fn color(mut self, color: impl IntoColor) -> Self {
        self.threads.colors = vec![color.into_color()];
        self
    }

    /// Sets how opaque they are (default `1.0`).
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.threads.opacity = opacity;
        self
    }

    /// Sets the width of the lines (default `2.5`).
    pub fn stroke_width(mut self, width: f32) -> Self {
        self.threads.width = width;
        self
    }

    /// Sets the magnitude that has the last color, and any larger one too. By default it is the
    /// largest that a line goes through.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn full(mut self, magnitude: f32) -> Self {
        assert!(
            magnitude.is_finite() && magnitude > 0.0,
            "fernim: a magnitude must be positive and finite, got {magnitude}"
        );
        self.threads.full = Some(magnitude);
        self
    }
}

impl<S: fmt::Debug> fmt::Debug for StreamLines<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("StreamLines");
        f.field("on", &self.on).finish_non_exhaustive()
    }
}

/// The item of some [`StreamLines`](struct@StreamLines): a line in each child.
///
/// Its style is that of any other item, also while it [flows](Handle::flow).
#[derive(Clone)]
pub struct Streams {
    root: VItem,
    /// When each point of each line is there, since its start.
    times: Arc<Vec<Vec<f32>>>,
    /// For how long they have flowed, in the time of the field.
    flowed: f64,
}

/// How long the lit part of a line is, in the time of the field, and how much is seen of the rest.
const LIT: f64 = 1.6;
const REST: f64 = 0.28;

/// How much is seen of a point that is at `at` of a line that lasts `lasts`.
fn lit(flowed: f64, line: usize, at: f64, lasts: f64) -> f32 {
    // each one starts at another moment: the golden ratio spreads them
    let period = lasts + LIT;
    let start = (line as f64 * 0.618_033_988_75).fract() * period;
    let since = (flowed + start - at).rem_euclid(period);
    let tail = if since < LIT { 1.0 - since / LIT } else { 0.0 };
    // the head comes in quickly, and not from one point to the next
    let head = ((period - since) / (0.08 * LIT)).min(1.0);
    let head = if since > LIT { 1.0 - head } else { 0.0 };
    let seen = REST + (1.0 - REST) * tail.max(head).powf(1.4);
    // at the start they are whole
    let begun = f64::from(smoothstep(flowed.abs().min(1.0) as f32));
    (1.0 + (seen - 1.0) * begun) as f32
}

impl Streams {
    fn new((root, times): (VItem, Vec<Vec<f32>>)) -> Self {
        Self {
            root,
            times: Arc::new(times),
            flowed: 0.0,
        }
    }

    /// As it is seen now.
    fn seen(&self) -> VItem {
        let mut root = self.root.clone();
        if self.flowed == 0.0 || root.children.len() != self.times.len() {
            return root; // it is something else since a `Transform`
        }
        let lines = root.children.iter_mut().zip(self.times.iter()).enumerate();
        for (i, (line, times)) in lines {
            let lasts = f64::from(times.last().copied().unwrap_or(0.0));
            let count = times.len();
            let opacity = |k: usize| lit(self.flowed, i, times[k].into(), lasts);
            let part = |k: usize| k as f32 / (count - 1).max(1) as f32;
            let opacities: Vec<(f32, f32)> = (0..count).map(|k| (part(k), opacity(k))).collect();
            line.stroke.paint = line
                .stroke
                .paint
                .with_opacity_along(&opacities, &line.points);
        }
        root
    }
}

impl fmt::Debug for Streams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("Streams");
        f.field("root", &self.root).finish_non_exhaustive()
    }
}

impl Item for Streams {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        let last = if t < 1.0 { self } else { other };
        Some(Self {
            root: self.root.interpolate(&other.root, t),
            times: last.times.clone(),
            flowed: self.flowed + (other.flowed - self.flowed) * f64::from(t),
        })
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.seen());
    }

    crate::anim::fields::saved_visual!();
}

impl Visual for Streams {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<crate::file::Description, crate::file::NotSaved> {
        self.root.describe()
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl From<Streams> for VItem {
    fn from(streams: Streams) -> VItem {
        streams.seen()
    }
}

impl Runs for Streams {
    const WORDS: Words = Words {
        run: "flow",
        runs: "flow",
        value: "time",
        stop: "`flow(0.0)` or `flow_until`",
        all: "`flow` or `flow_until`",
    };
    #[cfg(feature = "files")]
    const IN_FILES: bool = false;
    fn read(&self) -> f64 {
        self.flowed
    }
    fn put(&mut self, flowed: f64) {
        self.flowed = flowed;
    }
    fn from_rest(far: f64) -> f64 {
        far
    }
}

impl Handle<Streams> {
    /// Makes the lines run by themselves, during all the `play`s and `wait`s that follow: a part
    /// of each one is lit, and goes along it as fast as the field takes things, times `speed`.
    /// They run backwards if it is negative, and `flow(0.0)` stops them.
    ///
    /// The animation is the change of speed, and lasts 1 s unless there is a
    /// [`duration`](Run::duration). Anything else can be played meanwhile, also with the lines.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let lines = sc.add(StreamLines(|x, y| (1.0, (x + y).sin())));
    /// sc.play(lines.flow(1.5));
    /// sc.wait(3.0);
    /// sc.play((lines.flow(0.0), FadeOut(lines)));
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if `speed` is not finite or if another animation changes it at the same time.
    pub fn flow(self, speed: f32) -> Run {
        Run::new(self, speed)
    }

    /// Lets the lines run until a time of the field, counted from when they began, and leaves them
    /// there. See [`flow`](Self::flow).
    ///
    /// # Panics
    ///
    /// As [`flow`](Self::flow), and if `time` is not ahead.
    #[track_caller]
    pub fn flow_until(self, time: f32) -> RunUntil {
        RunUntil::new(self, time)
    }
}

impl IntoItem for StreamLines {
    type Item = Streams;
    fn into_item(self) -> Streams {
        Streams::new(self.threads.draw(&self.on))
    }
}

impl From<StreamLines> for VItem {
    fn from(lines: StreamLines) -> VItem {
        lines.into_item().into()
    }
}

// ---- On the axes ----

fn add_field<S: CoordSystem>(
    mut field: VectorField<Handle<S>>,
    scene: &mut Scene,
    visible: bool,
) -> Handle<Graph> {
    field.arrows.settle(&scene.get(field.on).coord_map());
    Graph::add_on(Arc::new(field.arrows), field.on, scene, visible)
}

fn add_lines<S: CoordSystem>(
    lines: StreamLines<Handle<S>>,
    scene: &mut Scene,
    visible: bool,
) -> Handle<Streams> {
    let on = scene.get(lines.on);
    let placed = Placed::of(on.root(), Placed::World);
    let mut streams = Streams::new(lines.threads.draw(&on.coord_map()));
    if placed != Placed::World {
        placed.set_on(&mut streams.root);
    }
    let h = streams.attach(lines.on).add_to(scene, visible);
    scene.said_note(
        "the lines of a field",
        "its function is a closure, so the file has them as they are drawn now",
    );
    h
}

macro_rules! on_axes {
    ($axes:ident, ($($arg:ty),+) => $out:ty, $kind:ident, $vectors:literal, $flow:literal) => {
        impl $axes {
            /// An arrow at each place of a grid over the ranges, as the axes are now, for the
            #[doc = $vectors]
            /// See [`VectorField`](struct@VectorField).
            ///
            /// It does not follow them: for that, call it on the handle.
            pub fn vector_field(
                &self,
                f: impl Fn($($arg),+) -> $out + Send + Sync + 'static,
            ) -> VectorField {
                VectorField::of(self.coord_map(), FieldFn::$kind(f))
            }

            /// The lines of the field `f`, over the ranges, as the axes are now. It is that of
            /// [`vector_field`](Self::vector_field). See [`StreamLines`](struct@StreamLines).
            pub fn stream_lines(
                &self,
                f: impl Fn($($arg),+) -> $out + Send + Sync + 'static,
            ) -> StreamLines {
                StreamLines::of(self.coord_map(), FieldFn::$kind(f))
            }
        }

        impl Handle<$axes> {
            /// An arrow at each place of a grid over the ranges, for the
            #[doc = $vectors]
            /// It follows the axes: see [`VectorField`](struct@VectorField).
            pub fn vector_field(
                self,
                f: impl Fn($($arg),+) -> $out + Send + Sync + 'static,
            ) -> VectorField<Self> {
                VectorField::of(self, FieldFn::$kind(f))
            }

            /// The lines of the field `f`, over the ranges of these axes. It is that of
            /// [`vector_field`](Self::vector_field). They follow the axes: see
            /// [`StreamLines`](struct@StreamLines).
            pub fn stream_lines(
                self,
                f: impl Fn($($arg),+) -> $out + Send + Sync + 'static,
            ) -> StreamLines<Self> {
                StreamLines::of(self, FieldFn::$kind(f))
            }

            #[doc = $flow]
            /// take `item` with it: see [`PhaseFlow`](struct@crate::anim::PhaseFlow).
            pub fn phase_flow<T: Visual>(
                self,
                item: impl crate::scene::IntoTarget<Item = T>,
                f: impl Fn($($arg),+) -> $out + Send + Sync + 'static,
            ) -> crate::anim::PhaseFlow<T> {
                let on = super::SystemRef::new(self);
                crate::anim::PhaseFlow::on(item.into_target(), FieldFn::$kind(f), Some(on))
            }
        }

        impl Addable for VectorField<Handle<$axes>> {
            type Item = Graph;
            fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Graph> {
                add_field(self, scene, visible)
            }
        }

        impl Addable for StreamLines<Handle<$axes>> {
            type Item = Streams;
            fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Streams> {
                add_lines(self, scene, visible)
            }
        }
    };
}

on_axes!(
    Axes, (f32, f32) => (f32, f32), flat,
    "vectors `(vx, vy) = f(x, y)`, in the coordinates of the axes.",
    "Lets the field `(vx, vy) = f(x, y)`, in the coordinates of these axes,"
);
on_axes!(
    Axes3D, (f32, f32, f32) => (f32, f32, f32), in_space,
    "vectors `(vx, vy, vz) = f(x, y, z)`, in the coordinates of the axes.",
    "Lets the field `(vx, vy, vz) = f(x, y, z)`, in the coordinates of these axes,"
);
on_axes!(
    PolarPlane, (f32, f32) => (f32, f32), polar,
    "vectors `(out, along) = f(r, angle)`: how long each one is away from the center, and across \
     that, to where the angle grows. So `(0.0, 1.0)` goes around with speed 1 everywhere, and \
     something that turns as a wheel is `(0.0, r)`. For the equations `r' = a` and `angle' = b` \
     it is `(a, r * b)`.",
    "Lets the field `(out, along) = f(r, angle)` of \
     [`vector_field`](Self::vector_field), in the coordinates of this plane,"
);
on_axes!(
    ComplexPlane, (Complex) => Complex, complex,
    "vectors `w = f(z)`, each one a number too.",
    "Lets the field `w = f(z)`, in the numbers of this plane,"
);

/// [`VectorField::new`] without `::new`: an arrow at each place of the frame.
#[allow(non_snake_case)]
pub fn VectorField(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> VectorField {
    VectorField::new(f)
}

/// [`StreamLines::new`] without `::new`: the lines of a field on the frame.
#[allow(non_snake_case)]
pub fn StreamLines(f: impl Fn(f32, f32) -> (f32, f32) + Send + Sync + 'static) -> StreamLines {
    StreamLines::new(f)
}
