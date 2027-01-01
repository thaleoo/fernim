//! [`struct@Steps`]: a numbered list, and [`StepsExt::step`], which shows it one step after
//! another.

use super::{
    NARROWEST, Own, Room, Theme, back, is_camera_at_start, own_settings, sealed, side, signs,
};
use fernim_core::item::{IntoColor, Point, RenderList};
use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_text::{Align, Text};

/// From the last baseline of a step to the first one of the next, in heights of a capital.
const PITCH: f32 = 2.7;

/// The least room between what two steps draw, in heights of a capital.
const GAP: f32 = 0.9;

/// The room between the numbers and the words, in heights of a capital.
const INDENT: f32 = 0.8;

/// How many times a list that does not fit in the frame is typeset, at most.
const MOST_TRIES: u32 = 6;

/// How much larger the letters of such a list could be, for it to be large enough.
const NEAR: f32 = 1.04;

/// What is left of a scale that is just enough, or a line that has just its width could wrap.
const SLACK: f32 = 0.995;

/// A numbered list, such as the steps of a proof, in the middle of the frame or at another
/// [place](Self::move_to).
///
/// Each step is Typst markup, as that of a [`struct@Text`], so it can have formulas between
/// `$`. It does not write its number: they are added, from 1 on. The font, the size and the color
/// of the words, and that of the numbers, are those of the [theme](struct@super::Theme) when
/// the list is added.
///
/// The list is one item. [`step`](StepsExt::step) shows its first steps, and [`Scene::add`] or
/// `FadeIn` show all of them. Each step has its place from the start, so nothing moves when
/// another one appears.
///
/// It stays between the edges of the frame, as far from them as the margin of the theme. Long
/// steps wrap, and the whole list is moved if it has to: one that is too tall for its place goes
/// back up, also over a title. One that does not fit in the frame is made smaller. Next to a
/// title or a figure it may need a smaller [size](Self::font_size), or a `\` where a line has to
/// end. As for a [`struct@Caption`](struct@super::Caption), the edges do not count if the list is
/// placed out of the frame, or if the camera of the scene is not where it starts.
///
/// ```
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let steps = Steps(["Take $x^2$", "Derive it", "Get $2 x$"]).on(&mut sc);
/// for n in 1..=3 {
///     sc.play(steps.step(n));
///     sc.wait(1.0);
/// }
/// ```
///
/// An empty list needs the type of its steps: `Steps([""; 0])`.
///
/// # Panics
///
/// When added, if a step does not compile or the font does not exist.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Steps {
    steps: Vec<String>,
    own: Own,
    accent: Option<Color>,
    /// The edge of the frame where it goes, or the middle if it is zero.
    direction: Vec3,
    /// How far from there it is.
    offset: Vec3,
    /// How far from the edges it has to be, if it is not the margin of the theme.
    buff: Option<f32>,
}

impl Steps {
    /// A list of these steps.
    pub fn new<S: Into<String>>(steps: impl IntoIterator<Item = S>) -> Self {
        Self {
            steps: steps.into_iter().map(Into::into).collect(),
            own: Own::default(),
            accent: None,
            direction: ORIGIN,
            offset: ORIGIN,
            buff: None,
        }
    }

    /// Puts the center of the list at `p`, instead of where it was.
    pub fn move_to(mut self, p: impl Into<Point>) -> Self {
        (self.direction, self.offset) = (ORIGIN, p.into().0);
        self
    }

    /// Moves the list by `v` from where it was.
    pub fn shift(mut self, v: Vec3) -> Self {
        self.offset += v;
        self
    }

    /// Puts the list at the edge or the corner of the frame towards `direction`, such as
    /// `LEFT`, instead of where it was, as far from it as the margin of the theme. Only the signs
    /// of `direction` count.
    pub fn side(mut self, direction: Vec3) -> Self {
        (self.direction, self.offset) = (signs(direction).with_z(0.0), ORIGIN);
        self
    }

    /// Like [`side`](Self::side), but `buff` away from the edges of the frame, instead of the
    /// margin of the theme.
    pub fn to_edge(mut self, direction: Vec3, buff: f32) -> Self {
        self.buff = Some(buff);
        self.side(direction)
    }

    /// Sets the color of the numbers, instead of the
    /// [accent](struct@super::Theme#structfield.accent) of the theme.
    #[track_caller]
    pub fn accent(mut self, color: impl IntoColor) -> Self {
        self.accent = Some(color.into_color());
        self
    }
}

own_settings!(Steps);

impl Steps {
    /// The steps, with lines of `width` at most, but for a word that is wider.
    fn rows(&self, theme: &Theme, numbers: &Numbers, width: f32) -> Vec<Row> {
        let look = (theme.color, theme.step_size);
        let width = (width - numbers.column).max(NARROWEST);
        let words = |src: &String| self.own.text(src, theme, look, Align::Left, width);
        let numbered = numbers.texts.iter().zip(&self.steps);
        let rows = numbered.map(|(n, src)| Row::new(n.clone(), words(src), numbers.indent));
        rows.collect()
    }

    /// The list with its first line on the horizontal axis. If it takes more than `width` and
    /// `height` it is smaller, with the lines that it has at that scale: smaller letters have
    /// longer lines.
    fn fitted(&self, theme: &Theme, numbers: &Numbers, width: f32, height: f32) -> VItem {
        // the largest scale at which it has been seen to fit, and the list
        let mut best = (0.0, VItem::empty());
        // it should fit at `low`, and it does not at more than `high`
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        let mut scale = 1.0;
        for tries in 1..=MOST_TRIES {
            let rows = self.rows(theme, numbers, width / scale);
            let mut list = stacked(&rows, numbers.cap);
            let (across, down) = (width / list.width(), height / list.height());
            // the scale at which it would fit with these lines
            let fit = across.min(down);
            let sticks_out = across < 0.99 * scale;

            // the height of the lines after the first one of each step goes with the square of
            // the scale, because there are fewer of them too, and the rest, with the scale
            let wrapped = -rows.iter().map(|row| row.last).sum::<f32>();
            let rest = list.height() - wrapped;
            let root = (rest * rest + 4.0 * wrapped / scale * height).sqrt();
            let guess = 2.0 * height / (rest + root);
            let guess = SLACK * if sticks_out { guess.min(across) } else { guess };

            if fit > 0.99 * scale || tries == MOST_TRIES && best.0 == 0.0 {
                list.root_mut().scale_about(fit.min(scale), ORIGIN);
                best = (scale, list);
                // with larger letters it has as many lines or more
                high = high.min(down);
            } else {
                high = high.min(scale);
                // with smaller ones it has as many or fewer, and what sticks out is the same
                low = low.max(fit);
                if sticks_out {
                    high = high.min(across);
                }
            }
            if high < NEAR * best.0 || tries == MOST_TRIES {
                break;
            }

            low = low.max(best.0);
            let is_seen = best.0 == low;
            let least = if is_seen { 1.02 * low } else { 0.99 * low };
            scale = if high < NEAR * low || tries + 1 == MOST_TRIES && best.0 == 0.0 {
                SLACK * low
            } else if (least..0.98 * high).contains(&guess) {
                guess
            } else {
                (low * high).sqrt()
            };
        }
        best.1
    }
}

impl Addable for Steps {
    type Item = StepList;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<StepList> {
        let (theme, frame) = (scene.theme(), scene.frame());
        let margin = self.buff.unwrap_or(theme.margin);
        let numbers = Numbers::new(&self, theme, frame.width());

        let at = frame.corner(self.direction) - self.direction * margin + self.offset;
        let room = if is_camera_at_start(scene) {
            let align = side(self.direction.x);
            Room::at(frame, margin, at, align, at.x, numbers.column + NARROWEST)
        } else {
            Room::anywhere(frame, margin)
        };
        let most = (frame.height() / 2.0 - margin).max(NARROWEST / 2.0);
        let mut root = self.fitted(theme, &numbers, room.width, 2.0 * most);
        let to = at - root.edge(self.direction);
        root = root.shift(to);
        let by = room.keep(&root);
        root = root.shift(by);
        if room.most.is_finite() {
            let by = back(root.bottom().y, root.top().y, most);
            root = root.shift(UP * by);
        }

        let shown = vec![1.0; root.children.len()];
        StepList { root, shown }.add_to(scene, visible)
    }
}

/// The numbers of a list, and what goes by their size.
struct Numbers {
    texts: Vec<Text>,
    /// The height of a capital.
    cap: f32,
    /// The room between them and the words.
    indent: f32,
    /// The width of all that is before the words.
    column: f32,
}

impl Numbers {
    fn new(list: &Steps, theme: &Theme, width: f32) -> Self {
        let own = Own {
            color: list.accent,
            ..list.own.clone()
        };
        let look = (theme.accent, theme.step_size);
        let text = |i: usize| {
            // escaped, because `1.` starts a list in Typst
            own.text(&format!("{i}\\."), theme, look, Align::Right, width)
        };
        let texts: Vec<Text> = (1..=list.steps.len()).map(text).collect();
        let cap = texts.first().map_or(0.0, Text::cap_height);
        let widths = texts.iter().map(|t| t.root().width());
        let indent = INDENT * cap;
        Self {
            column: widths.fold(0.0, f32::max) + indent,
            texts,
            cap,
            indent,
        }
    }
}

/// A step on its own, with its number and its first line on the horizontal axis.
struct Row {
    item: VItem,
    /// The height of its last baseline.
    last: f32,
}

impl Row {
    /// The number ends at the vertical axis, and the words start at `indent`.
    fn new(mut number: Text, mut words: Text, indent: f32) -> Self {
        let line = number.baselines()[0].y;
        let right = number.root().right().x;
        number.root_mut().shift(Vec3::new(-right, -line, 0.0));

        let lines = words.baselines();
        let mut last = 0.0;
        // without words there are no lines
        if let (Some(first), Some(end)) = (lines.first(), lines.last()) {
            // the left end of that line: a letter of another one can stick out
            let to = Vec3::new(indent - first.x, -first.y, 0.0);
            words.root_mut().shift(to);
            last = end.y - first.y;
        }
        Self {
            item: VItem::group(vec![number.into(), words.into()]),
            last,
        }
    }
}

/// The steps one under another, as far apart as the heights of a capital `cap` say.
fn stacked(rows: &[Row], cap: f32) -> VItem {
    let mut steps: Vec<VItem> = Vec::new();
    let mut last = 0.0;
    for row in rows {
        let item = &row.item;
        let first = match steps.last() {
            None => 0.0,
            // farther if there is something tall, such as a fraction
            Some(above) => {
                let clear = above.bottom().y - GAP * cap - item.top().y;
                clear.min(last - PITCH * cap)
            }
        };
        steps.push(item.clone().shift(UP * first));
        last = first + row.last;
    }
    VItem::group(steps)
}

/// The item of [`struct@Steps`]: a list of which [some steps](StepsExt::step) are seen.
///
/// It is animated like any other. Its root has a child for each step, seen or not, with two
/// children: the number and the words. So `steps.part(&[1])` is the second step and
/// `steps.part(&[1, 1])`, its words:
///
/// ```
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let steps = Steps(["Take two points", "Bring them closer"]).on(&mut sc);
/// sc.play(steps.step(2));
/// sc.play(steps.part(&[1, 1]).anim().color(YELLOW));
/// sc.play(steps.anim().scale(0.7).shift(LEFT * 3.0));
/// sc.play(steps.step(1));
/// ```
///
/// How much of each step is seen is not in its colors, so painting the list or fading it out
/// does not bring back the ones that are not seen. They do count for its box, and for an item
/// that takes its shape with a `Transform`. If the list turns into a group of groups, what takes
/// the place of a step that is not seen is not seen either: show all of them before. With
/// `ReplacementTransform`, it appears at once at the end. And an item that is replaced by a list
/// loses at the end what went to the steps that are not seen.
///
/// To show a step, use [`step`](StepsExt::step): after `steps.step(1)`,
/// `FadeIn(steps.part(&[1]))` draws nothing.
#[derive(Clone, Debug)]
pub struct StepList {
    root: VItem,
    /// The opacity of each step, on top of those of its colors. A `Transform` changes the root
    /// and not this, so it can have fewer or more than there are: see [`shown`](Self::shown).
    shown: Vec<f32>,
}

impl StepList {
    /// The opacity of each step that there is now. Those that came from another item are seen.
    fn shown(&self) -> Vec<f32> {
        let mut shown = self.shown.clone();
        shown.resize(self.root.children.len(), 1.0);
        shown
    }
}

/// How a [`StepList`] is in a file: as it was set, and not what it was set from.
#[cfg(feature = "files")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepListData {
    drawing: VItem,
    shown: Vec<f32>,
}

#[cfg(feature = "files")]
impl fernim_core::file::Object for StepListData {
    const NAME: &'static str = "StepList";
    type Item = StepList;
    fn draw(&self) -> StepList {
        StepList {
            root: self.drawing.clone(),
            shown: self.shown.clone(),
        }
    }
}

impl Item for StepList {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        if self.shown.iter().all(|k| *k >= 1.0) {
            return out.push(&self.root);
        }
        let mut root = self.root.clone();
        for (step, k) in root.children.iter_mut().zip(&self.shown) {
            // not the step itself: it only draws something if it turns into another item
            for part in &mut step.children {
                part.scale_opacity(*k);
            }
        }
        out.push(&root);
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        self.describe()
    }

    #[cfg(feature = "files")]
    fn drawn(&self) -> Option<&VItem> {
        Some(&self.root)
    }
}

impl Visual for StepList {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        let mut drawing = self.root.clone();
        // as if it was not moved: that is in its children
        fernim_core::file::forget_all(&mut drawing);
        let shown = self.shown.clone();
        let data = StepListData { drawing, shown };
        fernim_core::file::describe_as(&data, &data.drawing)
    }

    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl Interpolate for StepList {
    /// As that of [`VItem`]. The steps that only one of them shows fade.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let (from, to) = (self.shown(), other.shown());
        if from.len() != to.len() {
            return if t < 1.0 { self } else { other }.clone();
        }
        Self {
            root: self.root.interpolate(&other.root, t),
            shown: between(&from, &to, t),
        }
    }
}

/// The opacities at `t` on the way from `from` to `to`.
fn between(from: &[f32], to: &[f32], t: f32) -> Vec<f32> {
    let pairs = from.iter().zip(to);
    pairs.map(|(a, b)| a + (b - a) * t).collect()
}

/// Showing the steps of a list.
pub trait StepsExt: Copy + sealed::Sealed {
    /// Leaves in sight the steps from 1 to `n`: those that are not seen fade in, and any that
    /// comes after `n` fades out. So it can also go back.
    ///
    /// Each step goes from how it is seen then, and the ones that do not change stay as they
    /// are. If the list is hidden, none is seen.
    ///
    /// ```
    /// use fernim::prelude::*;
    /// use fernim::recipes::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let steps = Steps(["Take two points", "Bring them closer", "Look"]).on(&mut sc);
    /// sc.play(steps.step(1));
    /// sc.play(steps.step(3).duration(1.0)); // two more
    /// sc.play(steps.step(1)); // the first one is left
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if there is no step `n`. They are counted from 1, as they are seen.
    fn step(self, n: usize) -> Step;
}

impl sealed::Sealed for Handle<StepList> {}

impl StepsExt for Handle<StepList> {
    fn step(self, n: usize) -> Step {
        Step {
            list: self,
            n,
            duration: 0.5,
            rate: Rate::default(),
        }
    }
}

/// Shows the first steps of a list: see [`StepsExt::step`].
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played"]
pub struct Step {
    #[cfg_attr(feature = "files", serde(rename = "item"))]
    list: Handle<StepList>,
    n: usize,
    duration: f32,
    rate: Rate,
}

impl Step {
    /// Sets the duration in seconds (default `0.5`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets the rate function (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

#[cfg(feature = "files")]
impl fernim_core::file::SavedAnimation for Step {
    const NAME: &'static str = "Step";
}

impl Animation for Step {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let list = rec.state(self.list).clone();
        let mut from = list.shown();
        let (n, count) = (self.n, from.len());
        let there_are = match count {
            1 => "there is 1 step".to_string(),
            _ => format!("there are {count} steps"),
        };
        assert!(
            (1..=count).contains(&n),
            "fernim: {there_are}, counted from 1, and none is the number {n}"
        );
        if !rec.is_shown(self.list) {
            from.fill(0.0);
        }
        let to: Vec<f32> = (0..count).map(|i| if i < n { 1.0 } else { 0.0 }).collect();
        rec.animate(self.list, 0.0, self.duration, self.rate, move |a: f32| {
            StepList {
                shown: between(&from, &to, a),
                ..list.clone()
            }
        });
    }
}

/// Short for [`Steps::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Steps<S: Into<String>>(steps: impl IntoIterator<Item = S>) -> Steps {
    Steps::new(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "The derivative gives the slope that the tangent line has at every point";
    const FORMATS: [(u32, u32); 3] = [(1920, 1080), (1080, 1920), (1000, 1000)];

    fn scene((width, height): (u32, u32)) -> Scene {
        Scene::new(SceneConfig {
            width,
            height,
            ..SceneConfig::default()
        })
    }

    /// A list in the middle of a frame, and what it is made of.
    struct Case {
        steps: Steps,
        theme: Theme,
        numbers: Numbers,
        /// The room between the margins.
        room: Vec3,
        /// What is drawn.
        drawn: VItem,
        /// How large its letters are, from 0 to 1.
        scale: f32,
    }

    impl Case {
        fn new(steps: &[String], format: (u32, u32)) -> Self {
            let steps = Steps::new(steps);
            let mut sc = scene(format);
            let list = sc.add(steps.clone());
            let drawn = sc.get(list).root().clone();
            let theme = sc.theme().clone();
            let (frame, margin) = (sc.frame(), theme.margin);
            let numbers = Numbers::new(&steps, &theme, frame.width());
            let digit = |number: &VItem| number.children[0].height();
            let scale = digit(&drawn.children[0].children[0]) / digit(numbers.texts[0].root());
            let room = Vec3::new(frame.width(), frame.height(), 0.0) - 2.0 * margin;
            Self {
                steps,
                theme,
                numbers,
                room,
                drawn,
                scale,
            }
        }

        /// The size of the list as it is typeset for a scale, at that scale. Equal steps are
        /// typeset once, and only their boxes are stacked: there are many scales to look at.
        fn size_at(&self, scale: f32) -> (f32, f32) {
            let all = &self.steps.steps;
            let mut different = all.clone();
            different.sort();
            different.dedup();
            // with the last numbers, which are the widest
            let numbers = Numbers {
                texts: self.numbers.texts[all.len() - different.len()..].to_vec(),
                ..self.numbers
            };
            let steps = Steps::new(different.clone());
            let rows = steps.rows(&self.theme, &numbers, self.room.x / scale);
            let boxes: Vec<(VItem, f32)> = rows
                .iter()
                .map(|row| {
                    let (lo, hi) = row.item.bounding_box().unwrap();
                    let size = hi - lo;
                    let mut item = VItem::from(Rectangle(size.x, size.y));
                    item.root_mut().move_to((lo + hi) / 2.0);
                    (item, row.last)
                })
                .collect();
            let row = |step: &String| {
                let (item, last) = boxes[different.binary_search(step).unwrap()].clone();
                Row { item, last }
            };
            let rows: Vec<Row> = all.iter().map(row).collect();
            let list = stacked(&rows, numbers.cap);
            (list.width() * scale, list.height() * scale)
        }

        /// The first of `scales` at which the list fits as it is typeset for it.
        fn fits_at(&self, scales: impl IntoIterator<Item = f32>) -> Option<f32> {
            scales.into_iter().find(|scale| {
                let (width, height) = self.size_at(*scale);
                width < 1.001 * self.room.x && height < 1.001 * self.room.y
            })
        }

        /// Checks that what is drawn is inside, set for its scale, and that with letters some
        /// 5 % larger or more it would not fit. All the scales are 1 % apart if `is_full`.
        #[track_caller]
        fn check(&self, case: &str, is_full: bool) {
            let (lo, hi) = self.drawn.bounding_box().unwrap();
            let most = self.room / 2.0 + 1e-3;
            let is_inside = lo.x > -most.x && lo.y > -most.y && hi.x < most.x && hi.y < most.y;
            assert!(is_inside, "{case}: {lo} {hi}");
            let (scale, count) = (self.scale, if is_full { 500 } else { 5 });
            let step = if is_full { 1.01 } else { 1.04 };
            let larger = (0..count).map(|i| scale / 0.95 * f32::powi(step, i));
            let larger = self.fits_at(larger.take_while(|k| *k <= 1.0));
            assert_eq!(larger, None, "{case}: {scale}");
            // the lines are those of its scale, or of one that is a bit larger
            let (width, height) = (hi.x - lo.x, hi.y - lo.y);
            let is_set = [1.0, 1.003, 1.006, 1.01].iter().any(|k| {
                let (w, h) = self.size_at(scale * k);
                (w - width).abs() < 0.02 * width && (h - height).abs() < 0.02 * height
            });
            assert!(is_set, "{case}: {width} {height} at {scale}");
        }
    }

    fn repeated(count: usize, source: &str) -> Vec<String> {
        vec![source.to_string(); count]
    }

    /// Something that does not break decides the size, and the long steps take all the width.
    #[test]
    fn a_wide_step_does_not_leave_the_others_narrow() {
        let wide = "$ lim_(h -> 0) (f(x + h) - f(x)) / h = lim_(h -> 0) (2 x h + h^2) / h \
                    = lim_(h -> 0) (2 x + h) = 2 x $";
        let word = "Electroencefalografistas-Electroencefalografistas".replace('-', "");
        for format in FORMATS {
            for (name, first, last) in [("equation", "One", wide), ("word", &*word, "Two")] {
                let steps = [first, LONG, last].map(String::from);
                let case = Case::new(&steps, format);
                let name = format!("{name} in {format:?}");
                case.check(&name, false);
                let long = case.drawn.children[1].children[1].width();
                let room = case.room.x - case.numbers.column * case.scale;
                // in one line, or in some that take the width
                let free = case.steps.rows(&case.theme, &case.numbers, 40.0);
                let one_line = free[1].item.children[1].width() * case.scale;
                assert!(
                    long > 0.99 * one_line || long > 0.75 * room,
                    "{name}: {long} of {room}"
                );
            }
        }
    }

    /// What goes by the width of the text, and not by its words.
    #[test]
    fn steps_that_go_by_the_width() {
        let equation = "Write the definition $ (f(x + h) - f(x)) / h $";
        let mixed = format!("One $ x + 1 $ {LONG}");
        let mut line = repeated(14, "A rather long phrase");
        line[3] = "One dash #line(length: 100%, stroke: white)".into();
        for format in FORMATS {
            let lists = [
                ("equations", repeated(5, equation)),
                ("equations and words", repeated(9, &mixed)),
                ("a line", line.clone()),
            ];
            for (name, steps) in lists {
                Case::new(&steps, format).check(&format!("{name} in {format:?}"), false);
            }
        }
    }

    fn check_repeated(lists: &[(usize, &str)], is_full: bool) {
        for format in FORMATS {
            for (count, words) in lists {
                let steps = repeated(*count, &format!("{words} 1 of {count}"));
                let case = format!("{count} {words:?} in {format:?}");
                Case::new(&steps, format).check(&case, is_full);
            }
        }
    }

    #[test]
    fn the_letters_are_as_large_as_they_can() {
        check_repeated(&[(5, LONG), (12, LONG), (30, LONG)], false);
    }

    /// Like the one before, but slow.
    #[test]
    #[ignore = "it typesets each list at all the scales"]
    fn the_letters_are_as_large_as_they_can_at_all_the_scales() {
        let lists = [7, 8, 9, 12, 15, 20, 30].map(|count| (count, LONG));
        check_repeated(&lists, true);
        let phrase = "A rather long phrase";
        check_repeated(&[(9, phrase), (14, phrase)], true);
    }

    /// The smaller its letters, the taller this step, so it fits at no scale.
    #[test]
    fn a_step_that_never_fits() {
        let tall = "#layout(s => rect(width: 100%, height: s.width * 3, stroke: white))";
        for format in FORMATS {
            let mut sc = scene(format);
            let list = sc.add(Steps(["One", tall, "Two"]));
            let (lo, hi) = sc.get(list).root().bounding_box().unwrap();
            let most = Vec3::new(sc.frame().width(), sc.frame().height(), 0.0) / 2.0;
            let most = most - sc.theme().margin + 1e-3;
            let is_inside = lo.x > -most.x && lo.y > -most.y && hi.x < most.x && hi.y < most.y;
            assert!(is_inside && hi.y - lo.y > 1.0, "{format:?}: {lo} {hi}");
        }
    }

    /// A list that fits is typeset once, and one that does not, a few times.
    #[test]
    fn how_many_times_it_is_typeset() {
        let tall = [FORMATS[1]];
        for (count, words, formats, most) in [
            (3, "One", &FORMATS[..], 1),
            (4, LONG, &FORMATS[..1], 1),
            (30, "One", &FORMATS, 2),
            (12, "$x/2$", &FORMATS, 2),
            (2, LONG, &tall, 6),
            (9, LONG, &FORMATS, 6),
        ] {
            // each one different, so that nothing is reused from another step
            let steps = (0..count).map(|i| format!("{words} {i} of {count}"));
            let steps: Vec<String> = steps.collect();
            for &format in formats {
                let mut sc = scene(format);
                // the numbers are typeset once
                let _ = sc.add(Steps(vec![""; count]));
                let before = fernim_text::compile_count();
                let _ = sc.add(Steps(steps.clone()));
                // two for each text: what it draws and its lines
                let times = (fernim_text::compile_count() - before).div_ceil(2 * count);
                assert!(times <= most, "{count} {words:?} in {format:?}: {times}");
            }
        }
    }
}
