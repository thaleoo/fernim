//! Pieces that axes are drawn from: strokes, tips and numbers.
//!
//! They are laid out in the plane of the axes, or in the box of axes in space,
//! with any place and direction, and a [`CoordMap`] takes them to the scene. A
//! group's root has no points. It keeps the style of the group, which is safe
//! there when every piece is half faded or there is none, and the marks of the
//! axes, which tell where the group is if it was moved on its own.

use super::map::{CoordChange, CoordMap};
use super::scale::Scale;
use super::ticks::{MIN_OPACITY, Room, Span, Tick, exact};
use crate::item::{Cone, Interpolate, Paint, Placement, Stroke, VItem, for_family_mut};
use crate::math::bezier::line_bezier;
use crate::math::color::Color;
use crate::math::consts::TRANSPARENT;
use glam::Vec3;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// Gap between the ticks and the numbers.
pub(crate) const NUMBER_GAP: f32 = 0.15;
/// Gap between a line of the grid and a number that is before it.
const ASIDE_GAP: f32 = 0.08;
/// Length and width of the tip.
pub(crate) const TIP_SIZE: f32 = 0.25;

/// The function given to `numbers_with`.
#[derive(Clone)]
pub(crate) struct NumberFn {
    draw: Arc<dyn Fn(f64, usize) -> VItem + Send + Sync>,
    #[cfg_attr(not(feature = "files"), allow(dead_code))]
    style: Option<NumberStyle>,
}

/// What a file says of the numbers of some axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NumberStyle {
    /// Of what draws them.
    pub(crate) name: &'static str,
    pub(crate) font_size: f32,
}

impl NumberFn {
    pub(crate) fn new(f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static) -> Self {
        Self {
            draw: Arc::new(f),
            style: None,
        }
    }

    /// One that a file can have, by its name and size.
    pub(crate) fn styled(
        name: &'static str,
        font_size: f32,
        f: impl Fn(f64, usize) -> VItem + Send + Sync + 'static,
    ) -> Self {
        Self {
            style: Some(NumberStyle { name, font_size }),
            ..Self::new(f)
        }
    }

    /// What it draws for these arguments.
    pub(crate) fn draw(&self, value: f64, n: usize) -> VItem {
        (self.draw)(value, n)
    }

    #[cfg(feature = "files")]
    pub(crate) fn style(&self) -> Option<NumberStyle> {
        self.style
    }
}

impl fmt::Debug for NumberFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NumberFn(..)")
    }
}

// How many marks a group has. What the first `N` mean depends on what they are
// the marks of: `N` is 3 in a plane and 4 in space. After a `Transform` a `VItem`
// may have those of something else: the number tells. `NumberLine`, `Axes` and
// `Axes3D` have their own.
/// Of a group of ticks or grid lines.
pub(crate) const fn strokes_marks(n: usize) -> usize {
    if n == 3 { 3 } else { 8 }
}
/// Of a group of numbers: see [`signed`].
pub(crate) const fn numbers_marks(n: usize) -> usize {
    if n == 3 { 4 } else { 9 }
}

/// `marks`, and the first one again until there are `count`.
pub(crate) fn repeated<const N: usize>(marks: [Vec3; N], count: usize) -> Vec<Vec3> {
    let mut all = marks.to_vec();
    all.resize(count, marks[0]);
    all
}

/// The `N` marks that tell where `v` is, if it has as many as its kind,
/// `count`.
pub(crate) fn marks_of<const N: usize>(v: &VItem, count: usize) -> Option<[Vec3; N]> {
    let marks = v.marks.first_chunk().copied();
    marks.filter(|_| v.marks.len() == count)
}

/// The marks of `group`, or `root` if they are lost, of another kind or not
/// finite.
pub(crate) fn group_marks<const N: usize>(
    group: &VItem,
    count: usize,
    root: [Vec3; N],
) -> [Vec3; N] {
    let own = marks_of(group, count).filter(|m: &[Vec3; N]| m.iter().all(|p| p.is_finite()));
    own.unwrap_or(root)
}

/// Points of the straight path through `corners`.
fn path(map: &CoordMap, corners: &[Vec3]) -> Vec<Vec3> {
    let side = |w: &[Vec3]| line_bezier(map.c2p(w[0]), map.c2p(w[1]));
    corners.windows(2).flat_map(side).collect()
}

/// A line from `start` to `end` and its tip, which sticks out of `end` and is
/// empty unless `tip`. `side` is the unit vector across the line.
pub(crate) fn line_and_tip(
    map: &CoordMap,
    [start, end]: [Vec3; 2],
    side: Vec3,
    stroke: &Stroke,
    tip: bool,
) -> [VItem; 2] {
    let mut line = VItem::empty();
    line.points = path(map, &[start, end]);
    line.stroke = stroke.clone();
    let mut head = VItem::empty();
    if tip {
        let apex = end + (end - start).normalize_or_zero() * TIP_SIZE;
        let half = side * (TIP_SIZE / 2.0);
        head.points = path(map, &[apex, end + half, end - half, apex]);
        let paint = tip_paint(stroke);
        head.stroke(paint.clone(), 0.0).fill(paint, 1.0);
    }
    [line, head]
}

/// That of the end of a line with this stroke.
fn tip_paint(stroke: &Stroke) -> Paint {
    match &stroke.paint {
        paint @ (Paint::PerPoint(_) | Paint::Along(_)) => {
            paint.colors().last().unwrap_or(TRANSPARENT).into()
        }
        paint => paint.clone(),
    }
}

/// The tip of an axis in space, a cone, for a line that goes from `start` to `end`.
pub(crate) fn solid_tip(map: &CoordMap, [start, end]: [Vec3; 2], stroke: &Stroke) -> VItem {
    let cone = Cone::new(TIP_SIZE * 0.36, TIP_SIZE).resolution(24, 6);
    let mut cone = cone.fill(tip_paint(stroke), 1.0).build();
    let along = (end - start).normalize_or_zero();
    let (across, up) = along.any_orthonormal_pair();
    let middle = end + along * (TIP_SIZE / 2.0);
    cone.map_points(&|p| map.c2p(middle + across * p.x + up * p.y + along * p.z));
    cone
}

pub(crate) fn copy_style(from: &VItem, to: &mut VItem) {
    to.match_style(from);
    to.z_index = from.z_index;
}

/// Replaces the children of `group` by one item per tick, in the group's own
/// style, with straight strokes between each two points that `ends` gives for it.
pub(crate) fn draw_strokes<const K: usize>(
    group: &mut VItem,
    ticks: &[Tick],
    map: &CoordMap,
    ends: impl Fn(&Tick) -> [[Vec3; 2]; K],
) {
    draw_paths(group, ticks, |t| {
        let points = ends(t).iter().flat_map(|e| path(map, e)).collect();
        (points, (0..K).map(|i| 4 * i).collect())
    });
}

/// The same with the points of any path in the scene, and where each piece of it starts.
pub(crate) fn draw_paths(
    group: &mut VItem,
    ticks: &[Tick],
    path: impl Fn(&Tick) -> (Vec<Vec3>, Vec<usize>),
) {
    let stroke = |t: &Tick| {
        let mut v = VItem::empty();
        (v.points, v.subpath_starts) = path(t);
        copy_style(group, &mut v);
        fade(&mut v, t.opacity);
        v
    };
    group.children = ticks.iter().map(stroke).collect();
}

fn fade(v: &mut VItem, opacity: f32) {
    if opacity < 1.0 {
        v.scale_opacity(opacity);
    }
}

/// What a row of numbers shows, and where in the layout.
pub(crate) struct NumberRow<'a> {
    pub(crate) span: &'a Span,
    pub(crate) draw: &'a NumberFn,
    pub(crate) exclude: &'a [f32],
    /// Where a number goes from its point: `DOWN` for below.
    pub(crate) side: Vec3,
    /// And then along the axis, until it is not over its point: `LEFT`, or zero if it is.
    pub(crate) aside: Vec3,
    /// Whether what matters for them to fit is their width, and not their height.
    pub(crate) by_width: bool,
    /// If they face the camera, how far their point is from the one that they do it from.
    pub(crate) facing: Option<Vec3>,
    /// From one end of the range to the other.
    pub(crate) length: f32,
    /// The point for a place of the axis.
    pub(crate) at: &'a dyn Fn(f64) -> Vec3,
    /// Opacity of the number 0.
    pub(crate) zero: f64,
}

/// What has to be remembered of a group of numbers to draw it again.
#[derive(Clone, Debug)]
pub(crate) struct Numbers<const N: usize = 3> {
    /// Style that the group's root got from the first number. What has
    /// changed in the root since then applies to numbers that appear.
    base: VItem,
    /// Where the group was at the last drawing.
    marks: [Vec3; N],
    /// Style of the group's root at the last drawing.
    last: VItem,
    /// One per child of the group.
    drawn: Vec<Tick>,
    /// Of the axis at the last drawing.
    scale: Scale,
}

impl<const N: usize> Numbers<N> {
    /// For a group that is still `VItem::empty()`, apart from its marks.
    pub(crate) fn new() -> Self {
        Self {
            base: VItem::empty(),
            marks: [Vec3::ZERO; N],
            last: VItem::empty(),
            drawn: Vec::new(),
            scale: Scale::Linear,
        }
    }

    /// Replaces the children of `group` by the numbers of `row`, where `marks`
    /// are. `map` takes the layout there.
    ///
    /// The ones that were there keep their style, even if their text changes.
    /// The others have that of the function that draws them, with the changes
    /// made to the group (a new color, a fade).
    pub(crate) fn draw(
        &mut self,
        group: &mut VItem,
        row: &NumberRow,
        marks: [Vec3; N],
        map: &CoordMap,
    ) {
        let scale = row.span.scale();
        let exclude = row.exclude.iter().map(|x| scale.place(exact(*x)));
        let exclude: Vec<f64> = exclude.collect();
        let excluded = |v: f64| exclude.iter().any(|x| row.span.same(v, *x));
        // from the place of a number to what is written there
        let draw = |v: f64, decimals: usize| match scale {
            Scale::Linear => row.draw.draw(v, decimals),
            Scale::Log(_) => row.draw.draw(scale.number(v), scale.decimals(v)),
        };
        // Those that were drawn to see how large they are.
        let mut measured: HashMap<(u64, usize), VItem> = HashMap::new();
        let mut size = |v: f64, decimals: usize| {
            if excluded(v) {
                return 0.0;
            }
            let key = (v.to_bits(), decimals);
            let n = measured.entry(key).or_insert_with(|| draw(v, decimals));
            f64::from(if row.by_width { n.width() } else { n.height() })
        };
        let mut ticks = row.span.numbers(Room {
            length: row.length.into(),
            size: &mut size,
        });
        ticks.retain(|t| !excluded(t.value));
        if row.zero < 1.0 && !scale.is_log() {
            for t in ticks.iter_mut().filter(|t| t.value == 0.0) {
                t.opacity *= row.zero as f32;
            }
            ticks.retain(|t| t.opacity > MIN_OPACITY);
        }
        let mut draw = |t: &Tick| {
            let known = measured.remove(&(t.value.to_bits(), t.decimals));
            known.unwrap_or_else(|| draw(t.value, t.decimals))
        };
        let mut numbers: Vec<VItem> = ticks.iter().map(&mut draw).collect();
        self.follow(group);
        if !restyled(&self.base, group) {
            let mut family = numbers.iter().flat_map(|n| n.family());
            if let Some(first) = family.find(|v| !v.points.is_empty()) {
                copy_style(first, &mut self.base);
                copy_style(first, group);
            }
        }
        let kept = self.are_in(group);
        let old = std::mem::take(&mut group.children);
        for (n, t) in numbers.iter_mut().zip(&ticks) {
            let at = (row.at)(t.value);
            n.next_to(at, row.side, NUMBER_GAP);
            if row.aside != Vec3::ZERO {
                let half = n.edge(row.aside) - n.center();
                n.shift(half + row.aside * ASIDE_GAP);
            }
            n.map_points(&|p| map.c2p(p));
            let pivot = row.facing.map(|gap| map.c2p(at - gap));
            if pivot.is_some() {
                (n.placement, n.pivot) = (Some(Placement::Facing), pivot);
            }
            match kept.then(|| self.find(t.value, row.span)).flatten() {
                Some(i) => {
                    let by = n.center() - old[i].center();
                    self.keep_style(n, &old[i], self.drawn[i].opacity, group);
                    for_family_mut(n, &mut |v| carry_gradients(v, group, by));
                    // it is always from its tick, however wide the number is
                    if pivot.is_some() && n.placement == Some(Placement::Facing) {
                        n.pivot = pivot;
                    }
                }
                None => restyle(n, &self.base, group),
            }
            fade(n, t.opacity);
        }
        group.children = numbers;
        self.drawn = ticks;
        self.scale = scale;
        group.marks = signed(marks, scale, &self.drawn);
        self.marks = marks;
        copy_style(group, &mut self.last);
    }

    /// Moves the gradients of `base` as `group` has been since the last drawing.
    /// Those of `group` are then in the same place, unless they are new.
    fn follow(&mut self, group: &VItem) {
        let was = CoordMap::of_marks(self.marks);
        let now = marks_of::<N>(group, numbers_marks(N)).filter(|_| !was.is_squashed());
        if let Some(now) = now {
            let change = CoordChange::new(was, CoordMap::of_marks(now));
            self.base.move_references(&|p| change.apply(p));
        }
    }

    /// Whether the children of `group` are still the numbers in `drawn`, and
    /// not those of another axis after a `Transform`.
    fn are_in(&self, group: &VItem) -> bool {
        let Some(marks) = marks_of::<N>(group, numbers_marks(N)) else {
            return false;
        };
        let signature = group.marks[N];
        let expected = signed(marks, self.scale, &self.drawn)[N];
        let size = marks[1].distance(marks[0]) + marks[2].distance(marks[0]);
        let rounding = 4.0 * f32::EPSILON * marks[0].abs().max_element();
        group.children.len() == self.drawn.len()
            && signature.distance(expected) <= 3e-5 * size + rounding
    }

    /// Index of the number with this value in the last drawing.
    fn find(&self, value: f64, span: &Span) -> Option<usize> {
        let i = self.drawn.partition_point(|d| d.value < value);
        let same = |i: &usize| {
            let d = self.drawn.get(*i);
            d.is_some_and(|d| span.same(value, d.value))
        };
        [i, i.wrapping_sub(1)].into_iter().find(same)
    }

    /// Gives `v` the placement of `old` and its style, without the fade to `opacity`
    /// with which it was drawn. A `v` with more pieces than `old` repeats the first.
    fn keep_style(&self, v: &mut VItem, old: &VItem, opacity: f32, group: &VItem) {
        copy_style(old, v);
        (v.placement, v.pivot) = (old.placement, old.pivot);
        if opacity < 1.0 {
            // An opacity set on the whole group since then replaced the fade.
            let unfade = |own: f32, now: f32, last: f32| {
                if near(own, now) && !near(now, last) {
                    own
                } else {
                    (own / opacity).min(1.0)
                }
            };
            let unfade_paint = |own: &mut Paint, now: &Paint, last: &Paint| {
                if !(same_alphas(own, now) && !same_alphas(now, last)) {
                    let unfaded = |c: Color| Color(c.0, c.1, c.2, (c.3 / opacity).min(1.0));
                    *own = own.map_colors(unfaded);
                }
            };
            let last = &self.last;
            unfade_paint(&mut v.stroke.paint, &group.stroke.paint, &last.stroke.paint);
            if let Some(own) = &mut v.backdrop {
                // without one, the others count as transparent
                let clear = Paint::Solid(TRANSPARENT);
                let paint = |v: &VItem| {
                    v.backdrop
                        .as_ref()
                        .map_or(clear.clone(), |b| b.paint.clone())
                };
                unfade_paint(&mut own.paint, &paint(group), &paint(last));
            }
            v.fill.opacity = unfade(v.fill.opacity, group.fill.opacity, last.fill.opacity);
        }
        let pieces = old.own_children();
        for (i, c) in v.children.iter_mut().enumerate() {
            let o = pieces.get(i).or(pieces.first());
            self.keep_style(c, o.unwrap_or(old), opacity, group);
        }
    }

    /// For the group interpolated between two that show the same values.
    pub(crate) fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            base: self.base.interpolate(&other.base, t),
            marks: std::array::from_fn(|i| self.marks[i].lerp(other.marks[i], t)),
            last: self.last.interpolate(&other.last, t),
            drawn: self.drawn.clone(),
            scale: self.scale,
        }
    }
}

/// Moves `by` the gradients that `v` took from the number that was in its place, and
/// the point from which it faces the camera. It does not move the gradients that go
/// over the whole group, which are where its own are.
fn carry_gradients(v: &mut VItem, group: &VItem, by: Vec3) {
    let carry = |own: &mut Paint, all: Option<&Paint>| {
        if !all.is_some_and(|all| own.has_ends_of(all)) {
            own.move_ends(&|p| p + by);
        }
    };
    carry(&mut v.stroke.paint, Some(&group.stroke.paint));
    carry(&mut v.fill.paint, Some(&group.fill.paint));
    if let Some(own) = &mut v.backdrop {
        carry(&mut own.paint, group.backdrop.as_ref().map(|b| &b.paint));
    }
    v.pivot = v.pivot.map(|p| p + by);
}

/// The marks of a group of numbers: `marks` and another one that depends on
/// the values. In space there are more after it, which say nothing.
///
/// Nothing else in the tree tells one row of numbers from another: they may
/// be in the same places, and even look the same. That mark is somewhere
/// between the first three, at two fractions taken from a hash of the values, and
/// it stays there when the group is moved, turned or stretched.
pub(crate) fn signed<const N: usize>(
    marks: [Vec3; N],
    scale: Scale,
    numbers: &[Tick],
) -> Vec<Vec3> {
    // the same places are other numbers with another scale
    let start = match scale {
        Scale::Linear => 0,
        Scale::Log(base) => base.to_bits(),
    };
    // FNV-1a, by words
    let mut hash = numbers
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64 ^ start, |h, t| {
            let h = (h ^ t.value.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
            h ^ (h >> 32)
        });
    // The end of MurmurHash3: without it the low bits miss the last value.
    for k in [0xff51_afd7_ed55_8ccd, 0xc4ce_b9fe_1a85_ec53] {
        hash = (hash ^ (hash >> 33)).wrapping_mul(k);
    }
    hash ^= hash >> 33;
    let fraction = |bits: u64| (bits & 0xff) as f32 / 256.0;
    let (corner, x, y) = (marks[0], marks[1], marks[2]);
    let signature = corner + (x - corner) * fraction(hash) + (y - corner) * fraction(hash >> 8);
    let mut all = repeated(marks, numbers_marks(N));
    all[N] = signature;
    all
}

/// Whether they are the same up to rounding. Values that are not finite are all
/// the same: what draws nothing has not changed.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5 || !a.is_finite() && !b.is_finite()
}

/// Whether both have as many colors and `same` holds for each pair.
fn same_colors(a: &Paint, b: &Paint, same: impl Fn(Color, Color) -> bool) -> bool {
    a.colors().count() == b.colors().count() && a.colors().zip(b.colors()).all(|(a, b)| same(a, b))
}

fn same_alphas(a: &Paint, b: &Paint) -> bool {
    same_colors(a, b, |a, b| near(a.3, b.3))
}

/// Whether both are the same but for the alpha.
fn same_rgb(a: &Paint, b: &Paint) -> bool {
    let kind = std::mem::discriminant;
    let near = |a: Color, b: Color| near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2);
    kind(a) == kind(b) && same_ends(a, b) && same_colors(a, b, near)
}

/// Whether they do not go between different points, up to the rounding of
/// having moved both. An end that is not finite is only like another such end.
fn same_ends(a: &Paint, b: &Paint) -> bool {
    let (Paint::Linear { from, to, .. }, Paint::Linear { from: f, to: t, .. }) = (a, b) else {
        return true;
    };
    // by its largest coordinate: the length of a finite vector may overflow
    let size = |v: Vec3| v.is_finite().then(|| v.abs().max_element());
    let ends = size(*from).unwrap_or(0.0).max(size(*to).unwrap_or(0.0));
    let rounding = 1e-3 * size(*from - *to).unwrap_or(0.0) + 1e-5 * (1.0 + ends);
    let same = |p: &Vec3, q: &Vec3| match (p.is_finite(), q.is_finite()) {
        (true, true) => size(*p - *q).is_some_and(|d| d <= rounding),
        (p, q) => p == q,
    };
    same(from, f) && same(to, t)
}

fn same_stroke(a: &Stroke, b: &Stroke) -> bool {
    same_rgb(&a.paint, &b.paint)
        && same_alphas(&a.paint, &b.paint)
        && near(a.width, b.width)
        && (a.cap, a.join) == (b.cap, b.join)
}

/// Whether the style of `now` is not that of `base`.
fn restyled(base: &VItem, now: &VItem) -> bool {
    !(same_stroke(&base.stroke, &now.stroke)
        && same_rgb(&base.fill.paint, &now.fill.paint)
        && same_alphas(&base.fill.paint, &now.fill.paint)
        && near(base.fill.opacity, now.fill.opacity)
        && match (&base.backdrop, &now.backdrop) {
            (Some(a), Some(b)) => same_stroke(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
        && base.z_index == now.z_index)
}

/// `own` with the change of opacity from `base` to `now`.
fn scaled(own: f32, base: f32, now: f32) -> f32 {
    if near(base, now) {
        own
    } else if base > 0.0 {
        own * (now / base)
    } else {
        now
    }
}

/// Applies to `own` what changed from `base` to `now`.
fn restyle_paint(own: &mut Paint, base: &Paint, now: &Paint) {
    *own = if same_rgb(base, now) {
        let (from, to) = (base.color().3, now.color().3);
        own.map_colors(|c| Color(c.0, c.1, c.2, scaled(c.3, from, to)))
    } else {
        now.clone()
    };
}

/// Applies to `own` what changed from `base` to `now`.
fn restyle_stroke(own: &mut Stroke, base: &Stroke, now: &Stroke) {
    restyle_paint(&mut own.paint, &base.paint, &now.paint);
    if !near(base.width, now.width) {
        own.width = now.width;
    }
    if base.cap != now.cap {
        own.cap = now.cap;
    }
    if base.join != now.join {
        own.join = now.join;
    }
}

/// Applies to the family of `v` what changed in the style from `base` to `now`.
fn restyle(v: &mut VItem, base: &VItem, now: &VItem) {
    if !restyled(base, now) {
        return;
    }
    restyle_stroke(&mut v.stroke, &base.stroke, &now.stroke);
    restyle_paint(&mut v.fill.paint, &base.fill.paint, &now.fill.paint);
    v.fill.opacity = scaled(v.fill.opacity, base.fill.opacity, now.fill.opacity);
    match (&mut v.backdrop, &base.backdrop, &now.backdrop) {
        (_, None, None) => {}
        (Some(own), Some(base), Some(now)) => restyle_stroke(own, base, now),
        (own, _, now) => own.clone_from(now),
    }
    if base.z_index != now.z_index {
        v.z_index = now.z_index;
    }
    for c in &mut v.children {
        restyle(c, base, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Kind, align_vitems};
    use crate::prelude::*;

    #[test]
    fn the_last_number_changes_the_signature() {
        let signature = |values: &[f64]| {
            let tick = |v: &f64| Tick {
                value: *v,
                decimals: 0,
                opacity: 1.0,
                small: false,
            };
            let numbers: Vec<Tick> = values.iter().map(tick).collect();
            signed([Vec3::ZERO, Vec3::X, Vec3::Y], Scale::Linear, &numbers)[3]
        };
        for (a, b) in [(5.0, 10.0), (1.0, 2.0), (1.0, 31.0), (-4.0, 4.0)] {
            assert_ne!(signature(&[0.0, a]), signature(&[0.0, b]), "{a} and {b}");
            assert_ne!(signature(&[a]), signature(&[b]), "{a} and {b} alone");
        }
    }

    #[test]
    fn pieces_keep_their_style_while_the_number_changes_kind() {
        let piece = |color: Color| VItem::from(Square::new(1.0).fill(color, 1.0));
        let row = |mut v: VItem| {
            v.add(piece(RED)).add(piece(GREEN));
            v
        };
        let mut other = piece(BLUE);
        other.kind = Kind::Dots { radius: 5.0 };
        let (from, to) = align_vitems(&row(piece(BLUE)), &row(other));
        let old = from.interpolate(&to, 0.5);
        let mut new = VItem::group(vec![piece(WHITE); 3]);
        Numbers::<3>::new().keep_style(&mut new, &old, 1.0, &VItem::empty());
        let colors: Vec<Color> = new.children.iter().map(|c| c.fill.paint.color()).collect();
        assert_eq!(colors, [RED, GREEN, RED]);
    }

    #[test]
    fn ends_very_far_away_are_told_apart() {
        let to = |x: f32| Paint::gradient(ORIGIN, RIGHT * x, [RED, BLUE]);
        for x in [1.0, 1e19, 1e20, 1e38] {
            assert!(same_ends(&to(x), &to(x * (1.0 + 1e-6))), "{x}");
            assert!(!same_ends(&to(x), &to(2.0 * x)), "{x}");
        }
    }
}
