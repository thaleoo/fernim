//! One drawn axis: line, ticks, numbers, tip and label. A [`NumberLine`](super::NumberLine)
//! is one, [`Axes`](super::Axes) have two and [`Axes3D`](super::Axes3D), three.

use super::map::CoordMap;
use super::pieces::{
    NUMBER_GAP, NumberFn, NumberRow, Numbers, TIP_SIZE, copy_style, draw_strokes, group_marks,
    line_and_tip, marks_of, numbers_marks, repeated, signed, solid_tip, strokes_marks,
};
use super::scale::Scale;
use super::ticks::{Span, Tick};
use crate::item::{Interpolate, Placement, Stroke, VItem, align_in_place, same_structure};
use crate::math::consts::WHITE;
use glam::{Vec3, Vec3Swizzles};

// Children of an axis: the line, these two groups and the tip. The groups have
// marks of their own, equal to those of the axis when it is built.
pub(crate) const TICKS: usize = 1;
pub(crate) const NUMBERS: usize = 2;
const TIP: usize = 3;

/// How long the ticks between two powers are, as a part of the others.
const SMALL_TICK: f32 = 0.55;
/// Gap between the end of an axis and its label.
const LABEL_GAP: f32 = 0.15;
/// The least gap between a label and the numbers, or the ticks of the other
/// axis.
const LABEL_CLEARANCE: f32 = 0.05;

#[derive(Clone, Debug)]
pub(crate) struct AxisStyle {
    pub(crate) stroke: Stroke,
    pub(crate) ticks: bool,
    pub(crate) tick_size: f32,
    pub(crate) tip: bool,
    pub(crate) numbers: Option<NumberFn>,
    /// Whether the numbers go before the line of the grid that they are of, and not in the
    /// middle of it.
    pub(crate) beside_lines: bool,
}

impl AxisStyle {
    pub(crate) fn new(tip: bool) -> Self {
        Self {
            stroke: Stroke::new(WHITE, 2.0),
            ticks: true,
            tick_size: 0.1,
            tip,
            numbers: None,
            beside_lines: false,
        }
    }
}

#[track_caller]
pub(crate) fn check_tick_size(size: f32) {
    assert!(
        size.is_finite() && size >= 0.0,
        "fernim: the tick size must be finite and not negative, got {size}"
    );
}

/// What an axis shows, and where in the layout.
pub(crate) struct Axis<'a> {
    pub(crate) style: &'a AxisStyle,
    pub(crate) numbers: Option<&'a NumberFn>,
    pub(crate) span: &'a Span,
    /// The points of the two ends of the range.
    pub(crate) ends: [Vec3; 2],
    /// Unit vector from the axis towards its numbers.
    pub(crate) side: Vec3,
    pub(crate) exclude: &'a [f32],
    /// Opacity of the number 0.
    pub(crate) zero: f64,
    pub(crate) label: Option<&'a VItem>,
    /// Whether it is seen from anywhere, and not only from the front. Its ticks are crosses, its
    /// tip is a cone, and its numbers and its label face the camera: then `side` is on the screen.
    pub(crate) in_space: bool,
}

impl Axis<'_> {
    /// The point for a place of the axis.
    fn at(&self, x: f64) -> Vec3 {
        let [start, end] = self.ends;
        start.lerp(end, self.span.fraction(x) as f32)
    }

    /// The axis without ticks or numbers, which [`draw`](Self::draw) adds.
    pub(crate) fn build<const N: usize>(&self, marks: [Vec3; N], map: &CoordMap) -> VItem {
        let stroke = &self.style.stroke;
        let flat_tip = self.style.tip && !self.in_space;
        let [line, mut tip] = line_and_tip(map, self.ends, -self.side, stroke, flat_tip);
        if self.style.tip && self.in_space {
            tip = solid_tip(map, self.ends, stroke);
        }
        let mut ticks = VItem::empty();
        ticks.stroke = self.style.stroke.clone();
        ticks.marks = repeated(marks, strokes_marks(N));
        let mut numbers = VItem::empty();
        numbers.marks = signed(marks, Scale::Linear, &[]);
        let mut axis = VItem::group(vec![line, ticks, numbers, tip]);
        axis.marks = marks.to_vec();
        axis
    }

    /// Adds the label, if there is one, to an `axis` that has its numbers and
    /// is still where the layout puts it.
    ///
    /// It goes past the end and the tip, centered on the line. After this it
    /// only moves with the line, so it has to be clear of the numbers of any
    /// range. Halfway through a change, one that fades in far outside the box
    /// may still cross it.
    pub(crate) fn add_label(&self, axis: &mut VItem) {
        let Some(mut label) = self.label.cloned() else {
            return;
        };
        let [start, end] = self.ends;
        let along = (end - start).normalize_or_zero();
        if self.in_space {
            // Its size on the screen does not change, but where the axis goes there does, so
            // it is as far as it needs from any side. Only an axis that is never seen lying
            // down has nothing to its sides.
            let tall = label.height();
            let size = if along.z == 0.0 {
                tall.max(label.width())
            } else {
                tall
            };
            let tip = if self.style.tip { TIP_SIZE } else { 0.0 };
            label.move_to(end + along * (tip + LABEL_GAP + size / 2.0));
            label.place(Some(Placement::Facing));
            axis.add(label);
            return;
        }
        let ticks = if self.style.ticks {
            self.style.tick_size
        } else {
            0.0
        };
        // If the axes cross at this end, the ticks of the other one stick out.
        let past_ticks = ticks + LABEL_CLEARANCE - LABEL_GAP;
        let mut reach = if self.style.tip { TIP_SIZE } else { 0.0 }.max(past_ticks);
        let numbers = &axis.children[NUMBERS].children;
        let numbers_below = self.side.y != 0.0;
        if !numbers_below {
            // One at the end sticks out half its height, whatever its value.
            let heights = numbers.iter().map(|n| n.height() / 2.0);
            reach = heights.fold(reach, f32::max);
        }
        label.next_to(end + along * reach, along, LABEL_GAP);
        if numbers_below && self.numbers.is_some() {
            // Their width changes with the values, and another range may have
            // more of them, so a tall label stays above them instead.
            let lowest = end.y - ticks - NUMBER_GAP + LABEL_CLEARANCE;
            let bottom = label.bottom().y;
            label.shift(Vec3::Y * (lowest - bottom).max(0.0));
        }
        axis.add(label);
    }

    /// Draws ticks and numbers again where `axis` is now. The line and the
    /// tip stay as they are. `marks` are those that [`axis_marks`] gives for
    /// `axis`, and `map` takes the layout to some marks.
    pub(crate) fn draw<const N: usize>(
        &self,
        axis: &mut VItem,
        marks: [Vec3; N],
        numbers: &mut Numbers<N>,
        map: impl Fn([Vec3; N]) -> CoordMap,
    ) {
        let half = self.side * self.style.tick_size;
        if self.style.ticks {
            let group = &mut axis.children[TICKS];
            let map = map(group_marks(group, strokes_marks(N), marks));
            let mut ticks = self.span.ticks();
            ticks.extend(
                self.span
                    .small_ticks(self.ends[0].distance(self.ends[1]).into()),
            );
            let size = |t: &Tick| if t.small { SMALL_TICK } else { 1.0 };
            if self.in_space {
                let along = (self.ends[1] - self.ends[0]).normalize_or_zero();
                // the other two axes
                let across = [Vec3::new(along.z, along.x, along.y), along.yzx()];
                let across = across.map(|a| a * self.style.tick_size);
                draw_strokes(group, &ticks, &map, |t| {
                    let p = self.at(t.value);
                    across.map(|half| [p + half * size(t), p - half * size(t)])
                });
            } else {
                draw_strokes(group, &ticks, &map, |t| {
                    let (p, half) = (self.at(t.value), half * size(t));
                    [[p + half, p - half]]
                });
            }
        }
        if let Some(f) = self.numbers {
            let gap = if self.style.ticks { half } else { Vec3::ZERO };
            let row = NumberRow {
                span: self.span,
                draw: f,
                exclude: self.exclude,
                side: self.side,
                by_width: if self.in_space {
                    self.ends[0].z == self.ends[1].z
                } else {
                    self.side.x == 0.0
                },
                facing: self.in_space.then_some(gap),
                // before each line, going up or to the right
                aside: if self.style.beside_lines {
                    (self.ends[0] - self.ends[1]).normalize_or_zero()
                } else {
                    Vec3::ZERO
                },
                length: self.ends[0].distance(self.ends[1]),
                at: &|x| self.at(x) + gap,
                zero: self.zero,
            };
            let group = &mut axis.children[NUMBERS];
            let marks = group_marks(group, numbers_marks(N), marks);
            numbers.draw(group, &row, marks, &map(marks));
        }
    }
}

/// The marks of `v` if it is a group, with no points of its own, that has as
/// many as its kind, `count`, and they are finite.
pub(crate) fn placed_group<const N: usize>(v: &VItem, count: usize) -> Option<[Vec3; N]> {
    let marks = marks_of(v, count).filter(|m: &[Vec3; N]| m.iter().all(|p| p.is_finite()));
    marks.filter(|_| v.is_group())
}

/// The marks of `v` if it is still an axis of the kind that has `count`, and
/// its ticks and numbers can be replaced. It may have more children after its
/// own.
pub(crate) fn axis_marks<const N: usize>(v: &VItem, count: usize) -> Option<[Vec3; N]> {
    let group = |i: usize| v.children.get(i).is_some_and(VItem::is_group);
    let whole = v.children.len() >= 4 && group(TICKS) && group(NUMBERS);
    placed_group(v, count).filter(|_| whole)
}

/// Takes the line of `axis`, its tip and whatever was added after them to
/// `start`, from its mark number `mark`. They keep their shape: the line may be half drawn.
pub(crate) fn move_line(axis: &mut VItem, mark: usize, start: Vec3) {
    let by = start - axis.marks[mark];
    if by == Vec3::ZERO || !by.is_finite() {
        return;
    }
    axis.marks[mark] = start;
    for (i, c) in axis.children.iter_mut().enumerate() {
        if i != TICKS && i != NUMBERS {
            c.shift(by);
        }
    }
}

/// Interpolates two drawings of the same range. `intact` tells whether one is
/// still what was drawn, and not the result of a `Transform`, and `axes` gives
/// the axes in it.
pub(crate) fn interpolate_drawings(
    a: &VItem,
    b: &VItem,
    t: f32,
    intact: impl Fn(&VItem) -> bool,
    axes: impl Fn(&mut VItem) -> &mut [VItem],
) -> VItem {
    if intact(a) && intact(b) && !same_structure(a, b) {
        // One of them has a tip, say, and the other does not.
        let (mut a, mut b) = (a.clone(), b.clone());
        for (x, y) in axes(&mut a).iter_mut().zip(axes(&mut b)) {
            add_missing_tip(x, y);
            add_missing_tip(y, x);
        }
        let (x, y) = align_in_place(&a, &b);
        return x.interpolate(&y, t);
    }
    a.interpolate(b, t)
}

/// If only `other` has a tip, gives `axis` one that is a point at the end of
/// its line.
fn add_missing_tip(axis: &mut VItem, other: &VItem) {
    let end = axis.children.first().and_then(|line| line.curves().last());
    let (Some(end), Some(like)) = (end.copied(), other.children.get(TIP)) else {
        return;
    };
    if let Some(tip) = axis.children.get_mut(TIP)
        && tip.is_group()
        && !like.curves().is_empty()
    {
        tip.points = vec![end; like.curves().len()];
        copy_style(like, tip);
    }
}
