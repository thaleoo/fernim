//! [`struct@BarChart`]: some values as bars.

use crate::decimal::DecimalNumber;
use crate::item::Text;
use fernim_core::anim::AnimBuilder;
use fernim_core::item::{
    Fill, Interpolate, IntoItem, IntoPaint, Item, Paint, RenderList, Stroke, VItem, Visual,
};
use fernim_core::math::consts::{BLUE, GREEN, RED, TEAL, WHITE, YELLOW};
use fernim_core::math::line_bezier;
use fernim_core::scene::{FrameRect, Target};
use fernim_core::timeline::Handle;
use glam::Vec3;

/// The children of the root.
const BARS: usize = 0;
const NAMES: usize = 3;
const VALUES: usize = 4;

/// Between a line and the text next to it.
const GAP: f32 = 0.2;

/// Some values as bars, over an axis with numbers.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_text::{BarChart, BarChartAnimExt, BarChartHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let chart = BarChart([3.0, 5.0, 2.0]).names(["one", "two", "three"]).on(&mut sc);
/// sc.play(Create(chart));
/// sc.play(chart.anim().values([4.0, 1.0, 5.0]));
/// sc.play(chart.bar(2).anim().color(RED));
/// ```
///
/// A value less than 0 goes down. The axis goes from 0, or from the least value if it is less, to
/// a round number that is not less than any of them; [`range`](Self::range) sets another one, as is
/// needed if the values are going to be larger later.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct BarChart {
    values: Vec<f64>,
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    names: Vec<String>,
    /// The ends of the axis, and what is between two numbers.
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    range: Option<(f64, f64, f64)>,
    size: (f32, f32),
    colors: Vec<Paint>,
    bar_width: f32,
    /// The decimals of the values over the bars, if they are written.
    #[cfg_attr(
        feature = "files",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    decimals: Option<usize>,
    font_size: f32,
}

impl BarChart {
    /// A bar for each value, from the left.
    ///
    /// # Panics
    ///
    /// If there are none, or one is infinite or NaN.
    #[track_caller]
    pub fn new(values: impl IntoIterator<Item: Into<f64>>) -> Self {
        let chart = Self {
            values: values.into_iter().map(Into::into).collect(),
            names: Vec::new(),
            range: None,
            size: (8.0, 4.5),
            colors: [BLUE, TEAL, GREEN, YELLOW, RED].map(Paint::from).to_vec(),
            bar_width: 0.6,
            decimals: None,
            font_size: 28.0,
        };
        chart.check();
        chart
    }

    /// Writes a name under each bar, as a [`Text`](struct@Text).
    ///
    /// # Panics
    ///
    /// If there are not as many as bars.
    #[track_caller]
    pub fn names(mut self, names: impl IntoIterator<Item: Into<String>>) -> Self {
        self.names = names.into_iter().map(Into::into).collect();
        self.check();
        self
    }

    /// Writes each value past the end of its bar, with this many decimals.
    pub fn show_values(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Sets where the axis starts and ends, and how much there is between two of its numbers.
    ///
    /// # Panics
    ///
    /// If they are not finite, the end is not after the start, the step is not positive, or there
    /// would be more than 100 numbers.
    #[track_caller]
    pub fn range(mut self, range: std::ops::RangeInclusive<f64>, step: f64) -> Self {
        self.range = Some((*range.start(), *range.end(), step));
        self.check();
        self
    }

    /// Sets the width and the height of the chart, without what is written (default `8.0` and
    /// `4.5`).
    ///
    /// # Panics
    ///
    /// If one is not positive and finite.
    #[track_caller]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self.check();
        self
    }

    /// Sets the colors of the bars, which start again if there are more bars.
    ///
    /// # Panics
    ///
    /// If there are none.
    #[track_caller]
    pub fn colors(mut self, colors: impl IntoIterator<Item: IntoPaint>) -> Self {
        self.colors = colors.into_iter().map(IntoPaint::into_paint).collect();
        self.check();
        self
    }

    /// Sets how much of its place each bar takes, up to `1.0`, where they touch (default `0.6`).
    ///
    /// # Panics
    ///
    /// If it is not more than 0 and up to 1.
    #[track_caller]
    pub fn bar_width(mut self, width: f32) -> Self {
        self.bar_width = width;
        self.check();
        self
    }

    /// Sets the size of what is written, in points (default `28.0`).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn font_size(mut self, pt: f32) -> Self {
        self.font_size = pt;
        self.check();
        self
    }

    #[track_caller]
    fn check(&self) {
        let n = self.values.len();
        assert!(n > 0, "fernim: a bar chart needs at least one value");
        check_values(&self.values);
        let names = self.names.len();
        assert!(
            names == 0 || names == n,
            "fernim: a bar chart needs a name for each of its {n} bars, got {names}"
        );
        if let Some((lo, hi, step)) = self.range {
            let fine = lo.is_finite() && hi.is_finite() && step.is_finite();
            assert!(
                fine && lo < hi && step > 0.0 && (hi - lo) / step <= 100.0,
                "fernim: the axis of a bar chart cannot go from {lo} to {hi} by {step}"
            );
        }
        let (w, h) = self.size;
        assert!(
            w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0,
            "fernim: the size of a bar chart must be positive and finite, got {w} and {h}"
        );
        assert!(
            !self.colors.is_empty(),
            "fernim: a bar chart needs at least one color"
        );
        let width = self.bar_width;
        assert!(
            width > 0.0 && width <= 1.0,
            "fernim: the width of a bar goes from 0 to 1, got {width}"
        );
        let pt = self.font_size;
        assert!(
            pt.is_finite() && pt > 0.0,
            "fernim: the font size of a bar chart must be positive and finite, got {pt}"
        );
    }

    /// The ends of the axis and its step.
    fn axis(&self) -> (f64, f64, f64) {
        if let Some(range) = self.range {
            return range;
        }
        let lo = self.values.iter().copied().fold(0.0, f64::min);
        let hi = self.values.iter().copied().fold(0.0, f64::max);
        let length = if hi > lo { hi - lo } else { 1.0 };
        // about five numbers
        let rough = length / 5.0;
        let power = 10f64.powf(rough.log10().floor());
        let steps = [1.0, 2.0, 5.0, 10.0].map(|k| k * power);
        let step = steps.into_iter().find(|s| *s >= rough * 0.999);
        let step = step.unwrap_or(10.0 * power);
        let hi = if hi > lo {
            (hi / step - 1e-9).ceil()
        } else {
            5.0
        };
        ((lo / step + 1e-9).floor() * step, hi * step, step)
    }

    fn drawing(&self) -> BarChartItem {
        self.check();
        let (w, h) = self.size;
        let (lo, hi, step) = self.axis();
        let y = |v: f64| ((v - lo) / (hi - lo) - 0.5) as f32 * h;
        let left = -w / 2.0;
        let line = |from: (f32, f32), to: (f32, f32)| {
            let mut v = VItem::empty();
            let at = |(x, y)| Vec3::new(x, y, 0.0);
            v.points = line_bezier(at(from), at(to)).to_vec();
            v.stroke = Stroke::new(WHITE, 2.0);
            v
        };
        let base = y(0f64.clamp(lo, hi));
        let mut lines = vec![
            line((left, base), (-left, base)),
            line((left, y(lo)), (left, y(hi))),
        ];
        let mut numbers = Vec::new();
        let decimals = (0..6).find(|d| {
            let all = step * 10f64.powi(*d);
            (all - all.round()).abs() < 1e-6
        });
        let count = ((hi - lo) / step + 1e-6).floor() as usize;
        for i in 0..=count {
            let value = lo + step * i as f64;
            // not 0.30000000000000004 or -0
            let value = if value.abs() < step * 1e-6 {
                0.0
            } else {
                value
            };
            lines.push(line((left - 0.08, y(value)), (left, y(value))));
            let number = DecimalNumber::new(value).decimals(decimals.unwrap_or(6) as usize);
            let mut number: VItem = number.font_size(self.font_size).into();
            let half = number.width() / 2.0;
            number.move_to(Vec3::new(left - GAP - half, y(value), 0.0));
            numbers.push(number);
        }
        let place = w / self.values.len() as f32;
        let middle = |i: usize| left + place * (i as f32 + 0.5);
        // all of them on a line, whatever hangs from their letters
        let name = |(i, name): (usize, &String)| {
            let text = Text::new(name).font_size(self.font_size);
            let text = match text.try_build() {
                Ok(text) => text,
                Err(e) => panic!("fernim: cannot typeset the name {name:?} of a bar: {e}"),
            };
            let line = text.baselines().first().map_or(0.0, |p| p.y);
            let top = line + text.cap_height();
            let mut v: VItem = text.into();
            let x = middle(i) - v.center().x;
            v.shift(Vec3::new(x, y(lo) - GAP - top, 0.0));
            v
        };
        let names = self.names.iter().enumerate().map(name).collect();
        let bar = |i: usize| {
            let paint = self.colors[i % self.colors.len()].clone();
            let mut v = VItem::empty();
            v.stroke = Stroke::new(paint.clone(), 2.0);
            v.fill = Fill::new(paint, 0.8);
            v
        };
        let bars = (0..self.values.len()).map(bar).collect();
        let values = match self.decimals {
            Some(_) => vec![VItem::group(Vec::new()); self.values.len()],
            None => Vec::new(),
        };
        let mut root = VItem::group(vec![
            VItem::group(bars),
            VItem::group(lines),
            VItem::group(numbers),
            VItem::group(names),
            VItem::group(values),
        ]);
        root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mut item = BarChartItem {
            root,
            made: self.clone(),
        };
        item.draw_values();
        item
    }
}

#[track_caller]
fn check_values(values: &[f64]) {
    for v in values {
        assert!(
            v.is_finite(),
            "fernim: the values of a bar chart must be finite, got {v}"
        );
    }
}

/// A drawn [`BarChart`](struct@BarChart), which knows its values.
#[derive(Clone, Debug)]
pub struct BarChartItem {
    root: VItem,
    made: BarChart,
}

impl BarChartItem {
    /// The value of each bar.
    pub fn values(&self) -> &[f64] {
        &self.made.values
    }

    /// Changes the values. The axis stays, so a bar may go past its end.
    ///
    /// # Panics
    ///
    /// If there are not as many as bars, or one is infinite or NaN.
    #[track_caller]
    pub fn set_values(&mut self, values: impl IntoIterator<Item: Into<f64>>) {
        let values: Vec<f64> = values.into_iter().map(Into::into).collect();
        self.check_count(values.len());
        check_values(&values);
        // that of before stays, whatever the new ones are
        self.made.range = Some(self.made.axis());
        self.made.values = values;
        self.draw_values();
        #[cfg(feature = "files")]
        fernim_core::file::forget(&mut self.root);
    }

    #[track_caller]
    fn check_count(&self, count: usize) {
        let bars = self.made.values.len();
        assert!(
            count == bars,
            "fernim: a bar chart of {bars} bars needs as many values, got {count}"
        );
    }

    /// Draws the bars, and what is written past them, for the values that there are now.
    fn draw_values(&mut self) {
        let made = &self.made;
        let ([o, x, y], [bars, _, _, _, labels]) =
            (&self.root.marks[..], &mut self.root.children[..])
        else {
            return; // it is something else by now
        };
        let (o, x, y) = (*o, *x - *o, *y - *o);
        let at = |px: f32, py: f32| o + x * px + y * py;
        let (lo, hi, _) = made.axis();
        let height = |v: f64| ((v - lo) / (hi - lo) - 0.5) as f32 * made.size.1;
        let base = height(0f64.clamp(lo, hi));
        let place = made.size.0 / made.values.len() as f32;
        let half = place * made.bar_width / 2.0;
        for (i, (bar, value)) in bars.children.iter_mut().zip(&made.values).enumerate() {
            let middle = -made.size.0 / 2.0 + place * (i as f32 + 0.5);
            let end = height(*value);
            let corners = [
                at(middle - half, base),
                at(middle - half, end),
                at(middle + half, end),
                at(middle + half, base),
                at(middle - half, base),
            ];
            let sides = corners.windows(2).flat_map(|s| line_bezier(s[0], s[1]));
            bar.points = sides.collect();
            let (Some(label), Some(decimals)) = (labels.children.get_mut(i), made.decimals) else {
                continue;
            };
            let number = DecimalNumber::new(*value).decimals(decimals);
            let mut number: VItem = number.font_size(made.font_size).into();
            let away = GAP * 0.75 + number.height() / 2.0;
            let away = if *value < 0.0 { -away } else { away };
            number.move_to(Vec3::new(middle, end + away, 0.0));
            number.map_points(&|p| at(p.x, p.y));
            // it may have been painted, or be on its way in or out
            if let Some(old) = first_drawn(label) {
                let (stroke, fill) = (old.stroke.clone(), old.fill.clone());
                paint(&mut number, &stroke, &fill);
            }
            *label = VItem::group(vec![number]);
        }
    }
}

/// The first of the family with something to draw.
fn first_drawn(v: &VItem) -> Option<&VItem> {
    if !v.points.is_empty() {
        return Some(v);
    }
    v.children.iter().find_map(first_drawn)
}

fn paint(v: &mut VItem, stroke: &Stroke, fill: &Fill) {
    if !v.points.is_empty() {
        (v.stroke, v.fill) = (stroke.clone(), fill.clone());
    }
    for child in &mut v.children {
        paint(child, stroke, fill);
    }
}

impl Item for BarChartItem {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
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
    fn step(
        b: AnimBuilder<Self>,
        name: &str,
        args: &fernim_core::file::Value,
    ) -> Result<AnimBuilder<Self>, String> {
        match name {
            "values" => Ok(b.values(fernim_core::file::args::<Vec<f64>>(name, args)?)),
            _ => Err(fernim_core::file::no_step(name)),
        }
    }
}

impl Visual for BarChartItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        crate::saved::describe(&self.made, self)
    }

    fn root(&self) -> &VItem {
        &self.root
    }

    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl Interpolate for BarChartItem {
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let near = if t < 1.0 { self } else { other };
        Self {
            root: self.root.interpolate(&other.root, t),
            made: near.made.clone(),
        }
    }
}

impl From<BarChartItem> for VItem {
    fn from(chart: BarChartItem) -> VItem {
        chart.root
    }
}

impl From<BarChart> for VItem {
    fn from(chart: BarChart) -> VItem {
        chart.into_item().root
    }
}

impl IntoItem for BarChart {
    type Item = BarChartItem;
    fn into_item(self) -> BarChartItem {
        #[cfg(feature = "files")]
        {
            fernim_core::file::made(self)
        }
        #[cfg(not(feature = "files"))]
        {
            self.drawing()
        }
    }
}

#[cfg(feature = "files")]
impl fernim_core::file::Object for BarChart {
    const NAME: &'static str = "BarChart";
    type Item = BarChartItem;
    fn draw(&self) -> BarChartItem {
        self.drawing()
    }
}

/// Animates the values of a [`BarChart`](struct@BarChart).
pub trait BarChartAnimExt {
    /// Takes each bar to another value, with the number past its end if it has one.
    ///
    /// ```
    /// use fernim_core::prelude::*;
    /// use fernim_text::{BarChart, BarChartAnimExt};
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let chart = sc.add(BarChart([1.0, 2.0]).range(0.0..=10.0, 2.0).show_values(1));
    /// sc.play(chart.anim().values([9.0, 4.0]));
    /// assert_eq!(sc.get(chart).values(), [9.0, 4.0]);
    /// ```
    ///
    /// # Panics
    ///
    /// If one is infinite or NaN, and when it is played if there are not as many as bars.
    fn values(self, values: impl IntoIterator<Item: Into<f64>>) -> Self;
}

impl BarChartAnimExt for AnimBuilder<BarChartItem> {
    #[track_caller]
    fn values(self, values: impl IntoIterator<Item: Into<f64>>) -> Self {
        let values: Vec<f64> = values.into_iter().map(Into::into).collect();
        check_values(&values);
        #[cfg(feature = "files")]
        let said = values.clone();
        let step = |b: Self| {
            b.op(move |start, a, out| {
                start.check_count(values.len());
                let mix = |(from, to): (&f64, &f64)| {
                    if a >= 1.0 {
                        *to
                    } else {
                        from + (to - from) * f64::from(a)
                    }
                };
                let now: Vec<f64> = start.values().iter().zip(&values).map(mix).collect();
                out.set_values(now);
            })
        };
        #[cfg(feature = "files")]
        return self.as_step("values", &said, step);
        #[cfg(not(feature = "files"))]
        step(self)
    }
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Handle<super::BarChartItem> {}
}

/// The parts of a [`BarChart`](struct@BarChart) that is in the scene, from its handle.
///
/// It cannot be implemented outside this crate.
pub trait BarChartHandleExt: Copy + sealed::Sealed {
    /// The bar `i`, from 0, without its name or its value. Using it panics if there is no such
    /// bar.
    fn bar(self, i: usize) -> Target<VItem>;

    /// All the bars.
    fn bars(self) -> Target<VItem>;

    /// The name under the bar `i`, if they have names.
    fn name(self, i: usize) -> Target<VItem>;

    /// The number past the end of the bar `i`, if [they are shown](BarChart::show_values).
    fn value(self, i: usize) -> Target<VItem>;
}

impl BarChartHandleExt for Handle<BarChartItem> {
    fn bar(self, i: usize) -> Target<VItem> {
        self.part(&[BARS, i])
    }

    fn bars(self) -> Target<VItem> {
        self.part(&[BARS])
    }

    fn name(self, i: usize) -> Target<VItem> {
        self.part(&[NAMES, i])
    }

    fn value(self, i: usize) -> Target<VItem> {
        self.part(&[VALUES, i])
    }
}

/// Short for [`BarChart::new`].
#[allow(non_snake_case)]
#[track_caller]
pub fn BarChart(values: impl IntoIterator<Item: Into<f64>>) -> BarChart {
    BarChart::new(values)
}
