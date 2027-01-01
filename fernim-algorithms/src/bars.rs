//! [`struct@Bars`] and [`struct@Sort`].

use crate::board::Pace;
use crate::sorting::{Sorting, Step};
use fernim_core::anim::Animation;
use fernim_core::item::{IntoPaint, Kept, Paint, Rectangle, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, GREEN, RED, YELLOW};
use fernim_core::math::rate::{Rate, linear, smooth};
use fernim_core::scene::{IntoTarget, Recorder, Scene, Target};
use fernim_macros::Visual;
use glam::Vec3;

/// Some numbers as bars next to each other, on the same line.
///
/// ```
/// use fernim_algorithms::Bars;
/// use fernim_core::prelude::*;
///
/// let bars = Bars([3.0, 1.0, 2.0]).size(6.0, 3.0);
/// assert!((bars.root().height() - 3.0).abs() < 1e-3);
/// assert_eq!(bars.numbers(), [3.0, 1.0, 2.0]);
/// ```
///
/// Each bar is a child, in the order of the numbers at the start: when they are sorted they move, and
/// each one is still the same child.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Bars {
    numbers: Vec<f32>,
    /// Which bar is in each place.
    order: Vec<usize>,
    paint: Paint,
    /// Its marks are its lower left corner, and the places one bar to the right and one unit up.
    root: VItem,
}

impl Bars {
    /// A bar for each number, 12 units wide in all and with the highest one 5 units high.
    ///
    /// # Panics
    ///
    /// If one is negative or not finite, or if none is over 0.
    #[track_caller]
    pub fn new(numbers: impl IntoIterator<Item = f32>) -> Self {
        let numbers: Vec<f32> = numbers.into_iter().collect();
        assert!(
            numbers.iter().all(|x| x.is_finite() && *x >= 0.0),
            "fernim: the numbers of some bars are finite and not negative, got {numbers:?}"
        );
        assert!(
            numbers.iter().any(|x| *x > 0.0),
            "fernim: some bars need a number that is over 0"
        );
        let mut bars = Self {
            order: (0..numbers.len()).collect(),
            numbers,
            paint: BLUE.into_paint(),
            root: VItem::empty(),
        };
        bars.draw(12.0, 5.0);
        bars
    }

    /// Sets how wide all of them are and how high the highest one is (default 12 and 5).
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.draw(width, height);
        self
    }

    /// Sets the paint of the bars (default blue).
    pub fn paint(mut self, paint: impl IntoPaint) -> Self {
        self.paint = paint.into_paint();
        for bar in &mut self.root.children {
            bar.fill(self.paint.clone(), 1.0);
        }
        self
    }

    /// The numbers, as they are now.
    pub fn numbers(&self) -> Vec<f32> {
        self.order.iter().map(|i| self.numbers[*i]).collect()
    }

    /// Whether no number is over the next one.
    pub fn is_sorted(&self) -> bool {
        self.numbers().is_sorted()
    }

    /// Which child is in a place, from 0 on, from the left.
    pub fn bar_at(&self, place: usize) -> Option<usize> {
        self.order.get(place).copied()
    }

    fn draw(&mut self, width: f32, height: f32) {
        let one = width / self.numbers.len() as f32;
        let unit = height / self.numbers.iter().copied().fold(0.0, f32::max);
        let corner = Vec3::new(-width / 2.0, -height / 2.0, 0.0);
        let bar = |(place, i): (usize, &usize)| {
            let high = (self.numbers[*i] * unit).max(1e-4);
            let bar = Rectangle::new(one * 0.84, high).fill(self.paint.clone(), 1.0);
            let mut bar = bar.stroke(self.paint.clone(), 0.0).build();
            bar.shift(corner + Vec3::new((place as f32 + 0.5) * one, high / 2.0, 0.0));
            (*i, bar)
        };
        let mut bars: Vec<(usize, VItem)> = self.order.iter().enumerate().map(bar).collect();
        bars.sort_by_key(|b| b.0);
        let mut root = VItem::group(bars.into_iter().map(|b| b.1).collect());
        root.marks = vec![corner, corner + Vec3::X * one, corner + Vec3::Y * unit];
        self.root = Kept::redrawn(&self.root, root);
    }

    fn apply(&mut self, step: Step) {
        match step {
            Step::Compare(..) => {}
            Step::Swap(a, b) => self.order.swap(a, b),
            Step::Move(from, to) if from > to => self.order[to..=from].rotate_right(1),
            Step::Move(from, to) => self.order[from..=to].rotate_left(1),
        }
    }
}

/// Puts some [`Bars`](struct@Bars) in order, as an algorithm does (8 s).
///
/// All the steps take as long. The bars that it looks at are yellow, those that it moves are red, and
/// at the end all of them are green, one after another. [`Paint`]s of yours go in
/// [`colors`](Self::colors).
///
/// ```
/// use fernim_algorithms::{Bars, Sort, Sorting};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // the same numbers, by two of them at once
/// let mut random = Random(1);
/// let numbers: Vec<f32> = (0..30).map(|_| random.uniform(0.1..=1.0)).collect();
/// let all = [(UP, Sorting::Heap), (DOWN, Sorting::Merge)].map(|(side, how)| {
///     let bars = Bars(numbers.clone()).size(12.0, 2.6).shift(side * 1.8);
///     (bars.on(&mut sc), how)
/// });
/// sc.play(all.map(|(bars, _)| FadeIn(bars)));
/// sc.play(all.map(|(bars, how)| Sort(bars, how).each(0.02)));
/// ```
#[derive(Clone)]
#[must_use = "it does nothing until it is played"]
pub struct Sort {
    target: Target<Bars>,
    how: Sorting,
    steps: Vec<Step>,
    pace: Pace,
    colors: [Color; 3],
}

impl Sort {
    /// Puts `bars` in order as `how` does.
    pub fn new(bars: impl IntoTarget<Item = Bars>, how: Sorting) -> Self {
        Self {
            target: bars.into_target(),
            how,
            steps: Vec::new(),
            pace: Pace::All(8.0),
            colors: [YELLOW, RED, GREEN],
        }
    }

    /// Sets how long it takes, in seconds (default `8.0`), however many steps there are.
    pub fn duration(mut self, seconds: f32) -> Self {
        self.pace = Pace::All(seconds);
        self
    }

    /// Sets how long each step takes, in seconds, so that the faster algorithms end before.
    pub fn each(mut self, seconds: f32) -> Self {
        self.pace = Pace::Each(seconds);
        self
    }

    /// Sets the colors of what it looks at, of what it moves, and of the end.
    pub fn colors(mut self, looks: Color, moves: Color, end: Color) -> Self {
        self.colors = [looks, moves, end];
        self
    }
}

/// How many steps apart are the states that are kept.
const KEPT: usize = 64;

impl Animation for Sort {
    fn duration(&self) -> f32 {
        match self.pace {
            Pace::All(seconds) => seconds,
            // with those of the end
            Pace::Each(seconds) => seconds * self.steps.len() as f32 / PART,
        }
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let h = scene.resolve(&self.target);
        self.steps = self.how.steps(&scene.get(h).numbers());
        self.target = h.into_target();
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.resolve(&self.target);
        let start = rec.state(h).clone();
        let duration = self.duration();
        let steps = if self.steps.is_empty() {
            self.how.steps(&start.numbers())
        } else {
            self.steps
        };
        // the order every so many steps, and the last one
        let mut now = start.clone();
        let mut kept = Vec::with_capacity(steps.len() / KEPT + 1);
        for (i, step) in steps.iter().enumerate() {
            if i % KEPT == 0 {
                kept.push(now.order.clone());
            }
            now.apply(*step);
        }
        let last = now.order;
        let [looks, moves, end] = self.colors.map(IntoPaint::into_paint);
        rec.animate(h, 0.0, duration, Rate::new(linear), move |a: f32| {
            let mut out = start.clone();
            let Some(&[corner, right, _]) = start.root.marks.first_chunk() else {
                return out; // it has turned into something else
            };
            let right = right - corner;
            // where each bar is, in places
            let mut at: Vec<f32> = vec![0.0; start.order.len()];
            let mut paints: Vec<(usize, &Paint)> = Vec::new();
            let time = a / PART * steps.len() as f32;
            let i = time as usize;
            if i < steps.len() {
                out.order.clone_from(&kept[i / KEPT]);
                for step in &steps[i - i % KEPT..i] {
                    out.apply(*step);
                }
                let before = out.order.clone();
                let part = smooth(time - i as f32);
                let (pair, paint) = match steps[i] {
                    Step::Compare(a, b) => ([a, b], &looks),
                    Step::Swap(a, b) => ([a, b], &moves),
                    Step::Move(from, _) => ([from, from], &moves),
                };
                paints.extend(pair.map(|place| (before[place], paint)));
                out.apply(steps[i]);
                for (place, bar) in before.iter().enumerate() {
                    at[*bar] += place as f32 * (1.0 - part);
                }
                for (place, bar) in out.order.iter().enumerate() {
                    at[*bar] += place as f32 * part;
                }
                if part < 0.5 {
                    out.order = before;
                }
            } else {
                out.order.clone_from(&last);
                for (place, bar) in last.iter().enumerate() {
                    at[*bar] = place as f32;
                }
                let done = ((a - PART) / (1.0 - PART) * 1.001).clamp(0.0, 1.0) * last.len() as f32;
                paints.extend(last.iter().take(done as usize).map(|bar| (*bar, &end)));
            }
            for (place, bar) in start.order.iter().enumerate() {
                let by = right * (at[*bar] - place as f32);
                if let Some(v) = out.root.children.get_mut(*bar).filter(|_| by != Vec3::ZERO) {
                    v.shift(by);
                }
            }
            for (bar, paint) in paints {
                if let Some(v) = out.root.children.get_mut(bar) {
                    v.fill_color(paint.clone());
                }
            }
            out
        });
    }
}

/// The part of the animation that the steps take. The rest is for the end.
const PART: f32 = 0.92;

/// [`Bars::new`] without `::new`: a bar for each number.
#[allow(non_snake_case)]
#[track_caller]
pub fn Bars(numbers: impl IntoIterator<Item = f32>) -> Bars {
    Bars::new(numbers)
}

/// [`Sort::new`] without `::new`: puts `bars` in order as `how` does.
#[allow(non_snake_case)]
pub fn Sort(bars: impl IntoTarget<Item = Bars>, how: Sorting) -> Sort {
    Sort::new(bars, how)
}
