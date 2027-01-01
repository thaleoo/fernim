//! Bars on some axes: [`struct@Histogram`] and [`struct@Columns`].

use crate::summary::sorted;
use fernim_core::coords::{CoordMap, CoordSystem, Interval};
use fernim_core::item::{Fill, IntoItem, IntoPaint, Stroke, VItem};
use fernim_core::math::consts::{BLUE, WHITE};
use fernim_core::math::line_bezier;
use glam::Vec3;
use std::fmt;

/// The rectangle of some axes from `left` to `right`, and from 0 to `height`.
fn bar(map: &CoordMap, (left, right): (f64, f64), height: f64) -> VItem {
    let at = |x: f64, y: f64| map.c2p(Vec3::new(x as f32, y as f32, 0.0));
    let corners = [
        at(left, 0.0),
        at(left, height),
        at(right, height),
        at(right, 0.0),
        at(left, 0.0),
    ];
    let mut v = VItem::empty();
    for ends in corners.windows(2) {
        v.points.extend(line_bezier(ends[0], ends[1]));
    }
    v
}

/// How the bars are painted.
#[derive(Clone)]
struct Look {
    fill: Fill,
    stroke: Stroke,
}

impl Look {
    fn new(opacity: f32) -> Self {
        Self {
            fill: Fill::new(BLUE, opacity),
            stroke: Stroke::new(WHITE, 1.0),
        }
    }

    fn paint(&self, mut bar: VItem) -> VItem {
        (bar.fill, bar.stroke) = (self.fill.clone(), self.stroke.clone());
        bar
    }
}

macro_rules! look_setters {
    ($opacity:literal) => {
        /// Sets the paint and the opacity of the bars.
        #[doc = concat!("By default they are blue, with ", stringify!($opacity), ".")]
        pub fn fill(mut self, paint: impl IntoPaint, opacity: f32) -> Self {
            self.look.fill = Fill::new(paint, opacity);
            self
        }

        /// Sets the stroke around each bar, whose width is in pixels of a height of 1080 (default
        /// white, `1.0`).
        pub fn stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
            self.look.stroke = Stroke::new(paint, width);
            self
        }
    };
}

/// How many of some numbers there are in each part of the horizontal axis.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{Histogram, Uniform};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().x_range(0.0..=1.0, 0.5).y_range(0.0..=30.0, 10.0);
/// let axes = sc.add(axes);
/// let mut random = Random(1);
/// let mut some = || Uniform(0.0, 1.0).samples(100, &mut random);
///
/// let bars = Histogram(sc.get(axes), some(), 10).on(&mut sc);
/// sc.play(FadeIn(bars));
/// // the same bars, with other numbers
/// let others = Histogram(sc.get(axes), some(), 10);
/// sc.play(Transform(bars, others));
/// ```
///
/// The parts are of the whole range of the axis, or of [another one](Self::range), and what is out
/// of it is not drawn. It is a group with a bar for each part from the left, also for those that
/// have none, so it can change into another with as many.
///
/// It is drawn on the axes as they are now. In a [`Redraw`](struct@fernim_core::scene::Redraw), with
/// `cx.get(axes)`, it follows them.
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Histogram {
    map: CoordMap,
    data: Vec<f64>,
    bins: usize,
    range: (f64, f64),
    density: bool,
    look: Look,
}

impl fmt::Debug for Histogram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Histogram")
            .field("bars", &self.heights())
            .finish_non_exhaustive()
    }
}

impl Histogram {
    /// That of `data` on `axes`, with this many `bars`.
    ///
    /// # Panics
    ///
    /// If there are no data, one is not finite, or there are no bars.
    #[track_caller]
    pub fn new(
        axes: &impl CoordSystem,
        data: impl IntoIterator<Item: Into<f64>>,
        bars: usize,
    ) -> Self {
        assert!(bars > 0, "fernim: a histogram needs some bar");
        let map = axes.coord_map();
        let (from, to) = map.x_range();
        Self {
            map,
            data: sorted(data),
            bins: bars,
            range: (from.into(), to.into()),
            density: false,
            look: Look::new(0.6),
        }
    }

    /// Divides this range into bars, and not the whole axis.
    ///
    /// # Panics
    ///
    /// If its ends are not finite, or are the same.
    #[track_caller]
    pub fn range(mut self, range: impl Into<Interval>) -> Self {
        let Interval(a, b) = range.into();
        assert!(
            a.is_finite() && b.is_finite() && a != b,
            "fernim: a histogram goes from a number to another one, got {a} and {b}"
        );
        self.range = (a.min(b).into(), a.max(b).into());
        self
    }

    /// Makes the area of all the bars 1, and not each height how many there are, so that it is as
    /// high as the density of a [`Distribution`](crate::Distribution). What is out of the range
    /// counts too.
    pub fn density(mut self) -> Self {
        self.density = true;
        self
    }

    look_setters!(0.6);

    /// The height of each bar, from the left.
    pub fn heights(&self) -> Vec<f64> {
        let (from, to) = self.range;
        let width = (to - from) / self.bins as f64;
        let mut heights = vec![0.0; self.bins];
        for x in self.data.iter().filter(|x| (from..=to).contains(*x)) {
            // what is just at the end goes in the last one
            let i = ((x - from) / width) as usize;
            heights[i.min(self.bins - 1)] += 1.0;
        }
        if self.density {
            let all = self.data.len() as f64 * width;
            heights.iter_mut().for_each(|h| *h /= all);
        }
        heights
    }

    /// The bars, in a group.
    pub fn build(self) -> VItem {
        let (from, to) = self.range;
        let width = (to - from) / self.bins as f64;
        let one = |(i, height): (usize, f64)| {
            let left = from + width * i as f64;
            self.look
                .paint(bar(&self.map, (left, left + width), height))
        };
        VItem::group(self.heights().into_iter().enumerate().map(one).collect())
    }
}

impl IntoItem for Histogram {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// A bar at each of some places of the horizontal axis, such as how likely each number is.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_stats::{Binomial, Columns};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let axes = Axes().x_range(-1.0..=11.0, 1.0).y_range(0.0..=0.4, 0.1);
/// let axes = sc.add(axes);
/// let fair = Columns(sc.get(axes), Binomial(10, 0.5).chances(0..=10)).on(&mut sc);
/// sc.play(FadeIn(fair));
/// let loaded = Columns(sc.get(axes), Binomial(10, 0.8).chances(0..=10));
/// sc.play(Transform(fair, loaded));
/// ```
///
/// It is a group with the bars in the order that they are given. It is drawn on the axes as they
/// are now, as a [`Histogram`](struct@Histogram).
#[derive(Clone)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Columns {
    map: CoordMap,
    all: Vec<(f64, f64)>,
    width: f64,
    look: Look,
}

impl fmt::Debug for Columns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Columns")
            .field("bars", &self.all)
            .finish_non_exhaustive()
    }
}

impl Columns {
    /// A bar for each `(place, height)`, on `axes`.
    pub fn new(axes: &impl CoordSystem, all: impl IntoIterator<Item = (f64, f64)>) -> Self {
        Self {
            map: axes.coord_map(),
            all: all.into_iter().collect(),
            width: 0.8,
            look: Look::new(0.8),
        }
    }

    /// Sets how wide each bar is, in the coordinates of the axis (default `0.8`).
    pub fn width(mut self, width: f64) -> Self {
        self.width = width;
        self
    }

    look_setters!(0.8);

    /// The bars, in a group.
    pub fn build(self) -> VItem {
        let one = |&(x, height): &(f64, f64)| {
            let half = self.width / 2.0;
            self.look
                .paint(bar(&self.map, (x - half, x + half), height))
        };
        VItem::group(self.all.iter().map(one).collect())
    }
}

impl IntoItem for Columns {
    type Item = VItem;
    fn into_item(self) -> VItem {
        self.build()
    }
}

/// [`Histogram::new`] without `::new`: that of `data` on `axes`, with this many `bars`.
#[allow(non_snake_case)]
#[track_caller]
pub fn Histogram(
    axes: &impl CoordSystem,
    data: impl IntoIterator<Item: Into<f64>>,
    bars: usize,
) -> Histogram {
    Histogram::new(axes, data, bars)
}

/// [`Columns::new`] without `::new`: a bar for each `(place, height)`, on `axes`.
#[allow(non_snake_case)]
pub fn Columns(axes: &impl CoordSystem, all: impl IntoIterator<Item = (f64, f64)>) -> Columns {
    Columns::new(axes, all)
}
