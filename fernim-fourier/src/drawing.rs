//! [`FourierDrawing`](struct@FourierDrawing): a figure drawn by vectors that turn, with all that
//! goes with them, in one item.

use super::{Epicycles, Path, Place, Series, blend, faint, fourier_series};
use fernim_core::anim::{AnimBuilder, Animation};
#[cfg(feature = "files")]
use fernim_core::file;
use fernim_core::item::{
    Dots, Fill, Interpolate, IntoColor, IntoItem, IntoPaint, Item, Paint, Placed, Point,
    RenderList, Stroke, VItem, Visual, align_in_place, for_family_mut,
};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{BLUE, ORIGIN};
use fernim_core::math::rate::Rate;
use fernim_core::scene::{Addable, Follow, FrameRect, Recorder, Run, RunUntil, Runs, Scene, Words};
use fernim_core::timeline::Handle;
use glam::Vec3;
use std::sync::Arc;

/// How many children the root of a [`Drawing`] has. In this order: the figure behind, the
/// [`Epicycles`], the lines that go out, the present one, which has a child for each layer of its
/// glow and the line at the end, and the point at the tip.
const CHILDREN: usize = 5;
/// Which of them the [`Epicycles`] are.
const ARMS: usize = 1;

/// How many times wider than the line each layer of its glow is. The wider, the fainter.
const GLOW: [f32; 5] = [3.4, 2.8, 2.3, 1.8, 1.4];
const GLOW_OPACITY: f32 = 0.14;

/// How much is left around the figure if nobody says how high it is, in units of the frame.
const MARGIN: f32 = 1.0;

/// By how much the usual widths are multiplied in a video that is higher than it is wide: they
/// go with the height of the video, and the figure is smaller there.
const IN_TALL: f32 = 0.6;

/// A figure drawn by `n` vectors that turn, each around the end of the one before: the circles
/// and the vectors, the line that they leave, with its glow, and a point at the tip. All of it is
/// one item.
///
/// ```
/// use fernim_fourier::*;
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let star = Polygon([UP * 2.0, DL * 1.5, RIGHT * 2.0, LEFT * 2.0, DR * 1.5]);
/// let drawing = FourierDrawing(star, 50).on(&mut sc);
/// sc.play(FadeIn(drawing));
/// sc.play(drawing.spin_until(1.0).duration(8.0));
/// sc.play(drawing.finish());
/// ```
///
/// The figure is a text, an SVG or any other shape, and what is drawn is its outline:
/// [`fourier_series`] says which one if it has several. It fills the frame, with 1 unit around it,
/// unless it has a [`height`](Self::height).
///
/// - [`spin`](DrawingHandleExt::spin) makes the vectors turn by themselves from then on, and
///   [`spin_until`](DrawingHandleExt::spin_until) stops them at a turn.
/// - [`drawing.anim().vectors(20)`](DrawingAnimExt::vectors) changes how many are seen.
/// - [`restart`](DrawingHandleExt::restart) begins another line, while the one that there is goes out.
/// - [`finish`](DrawingHandleExt::finish) leaves only the line.
/// - [`tip`](DrawingHandleExt::tip) is for the camera, for an [`Inset`](struct@fernim_core::scene::Inset) or for
///   anything else that follows a point.
///
/// They go together in one `play`, also with [`FadeIn`](struct@fernim_core::anim::FadeIn) and the steps
/// of `anim()`.
///
/// For something else than this, [`Epicycles`](struct@Epicycles) are only the vectors, and their
/// [curve](super::EpicyclesHandleExt::curve) is an item apart.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct FourierDrawing {
    figure: VItem,
    n: usize,
    largest_first: bool,
    height: Option<f32>,
    center: Point,
    vectors: Option<usize>,
    outline: f32,
    /// Of the figure behind and of the point. Without it, it is that of the theme.
    main_color: Option<Color>,
    color: Option<Color>,
    line_width: Option<f32>,
    glow: bool,
    fading: f32,
    circles: Option<(Paint, f32)>,
    arrows: Option<(Paint, f32)>,
}

impl FourierDrawing {
    /// Creates the drawing of `figure` with `n` vectors.
    pub fn new(figure: impl IntoItem<Item: Visual>, n: usize) -> Self {
        Self {
            figure: figure.into_item().root().clone(),
            n,
            largest_first: false,
            height: None,
            center: Point(ORIGIN),
            vectors: None,
            outline: 0.0,
            main_color: None,
            color: None,
            line_width: None,
            glow: true,
            fading: 0.35,
            circles: None,
            arrows: None,
        }
    }

    /// Sets how high the figure is. Without it, it is as large as fits in the frame.
    ///
    /// # Panics
    ///
    /// If it is not finite and positive.
    #[track_caller]
    pub fn height(mut self, height: f32) -> Self {
        assert!(
            height.is_finite() && height > 0.0,
            "fernim: the height of a drawing must be finite and positive, got {height}"
        );
        self.height = Some(height);
        self
    }

    /// Puts the center of the figure there. Without it, it is at the origin.
    pub fn move_to(mut self, center: impl Into<Point>) -> Self {
        self.center = center.into();
        self
    }

    /// Starts with only the first `n` vectors, or with all of them if they are fewer.
    pub fn vectors(mut self, n: usize) -> Self {
        self.vectors = Some(n);
        self
    }

    /// Shows the whole figure behind, with this opacity.
    pub fn outline(mut self, opacity: f32) -> Self {
        self.outline = opacity;
        self
    }

    /// Takes the largest vectors, from the largest to the smallest, and not the slowest ones. With
    /// a few of them it is more like the figure.
    pub fn largest_first(mut self) -> Self {
        self.largest_first = true;
        self
    }

    /// Sets the color of the line. Without it, it is the accent of the
    /// [theme](struct@fernim_core::scene::Theme).
    #[track_caller]
    pub fn color(mut self, color: impl IntoColor) -> Self {
        self.color = Some(color.into_color());
        self
    }

    /// Sets the width of the line, and the radius of the point at the tip (default `6.0`).
    ///
    /// The usual widths, of this and of the vectors, are 0.6 times that in a video that is higher
    /// than it is wide.
    pub fn line_width(mut self, width: f32) -> Self {
        self.line_width = Some(width);
        self
    }

    /// Sets whether the line glows (default `true`).
    pub fn glow(mut self, glows: bool) -> Self {
        self.glow = glows;
        self
    }

    /// Sets the opacity of the oldest point of the line (default `0.35`), as in the
    /// [curve](super::EpicyclesCurve::fading) of some epicycles.
    ///
    /// # Panics
    ///
    /// If it is not between `0` and `1`.
    #[track_caller]
    pub fn fading(mut self, oldest: f32) -> Self {
        super::check_oldest(oldest);
        self.fading = oldest;
        self
    }

    /// Sets the paint and the width of the circles, as in
    /// [`Epicycles`](Epicycles::circles_stroke).
    #[track_caller]
    pub fn circles_stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.circles = Some((paint.into_paint(), width));
        self
    }

    /// Sets the paint and the width of the vectors, as in
    /// [`Epicycles`](Epicycles::vectors_stroke).
    #[track_caller]
    pub fn vectors_stroke(mut self, paint: impl IntoPaint, width: f32) -> Self {
        self.arrows = Some((paint.into_paint(), width));
        self
    }

    /// The figure in its place, with the style that it has behind the drawing.
    fn placed(&self, frame: FrameRect, color: Color, thin: f32) -> VItem {
        let mut figure = self.figure.clone();
        let color = faint(&color.into(), self.outline);
        // without width, what changes its opacity does not show it
        let width = if self.outline > 0.0 { 2.0 * thin } else { 0.0 };
        for_family_mut(&mut figure, &mut |v| {
            v.stroke = Stroke::new(color.clone(), width);
            (v.fill, v.backdrop) = (Fill::default(), None);
            v.placement = None;
        });
        let size = [figure.width(), figure.height()];
        let times = self.height.map_or_else(
            || {
                let room = [frame.width(), frame.height()].map(|side| side - 2.0 * MARGIN);
                (room[0] / size[0]).min(room[1] / size[1])
            },
            |height| height / size[1],
        );
        if times.is_finite() && times > 0.0 {
            figure.scale_about(times, ORIGIN);
        }
        figure.move_to(self.center.0);
        figure
    }

    /// The vectors of the outline of `figure`.
    #[track_caller]
    fn series(&self, figure: &VItem) -> Series {
        if !self.largest_first {
            return fourier_series(figure, self.n);
        }
        // those that are left out are turning much faster, and are very short
        let some = self.n.saturating_mul(4).max(512);
        let mut series = fourier_series(figure, some);
        let terms = &mut series.terms;
        terms.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        terms.truncate(self.n);
        series
    }
}

#[cfg(feature = "files")]
impl file::SceneObject for FourierDrawing {
    const NAME: &'static str = "FourierDrawing";
}

impl Addable for FourierDrawing {
    type Item = Drawing;
    #[track_caller]
    fn add_to(mut self, scene: &mut Scene, visible: bool) -> Handle<Drawing> {
        let frame = scene.frame();
        let thin = if frame.height() > frame.width() {
            IN_TALL
        } else {
            1.0
        };
        // what it takes from the theme stays in it, for a file, which does not have the theme
        let theme = scene.theme();
        let main = *self.main_color.get_or_insert(theme.color);
        let color = *self.color.get_or_insert(theme.accent);
        let figure = self.placed(frame, main, thin);

        let usual = |paint: Color, width: f32| (Paint::from(paint), width * thin);
        let (circles, circles_width) = self.circles.clone().unwrap_or(usual(BLUE, 1.5));
        let (vectors, vectors_width) = self.arrows.clone().unwrap_or(usual(main, 2.0));
        let mut arms = Epicycles::of(self.series(&figure))
            .circles_stroke(circles, circles_width)
            .vectors_stroke(vectors, vectors_width);
        if let Some(n) = self.vectors {
            arms.shown = arms.at_most(n);
        }

        let width = self.line_width.unwrap_or(6.0 * thin);
        let mut line = VItem::empty();
        line.stroke = Stroke::new(color, width);
        let layers = if self.glow { GLOW.len() } else { 0 } + 1;
        let pen = Dots::new([ORIGIN]).radius(width).fill(main, 1.0).build();

        let placement = self.figure.placement;
        let mut root = VItem::group(vec![
            figure,
            Arc::unwrap_or_clone(std::mem::take(&mut arms.root)),
            VItem::empty(),
            VItem::group(vec![line; layers]),
            pen,
        ]);
        // only the figure counts for its size and its center, and the rest is drawn afterwards
        for part in &mut root.children[ARMS..] {
            for_family_mut(part, &mut |v| {
                v.points.clear();
                v.subpath_starts = vec![0];
            });
        }
        root.place(placement);

        let h = scene.quietly(|scene| {
            let lines = scene.add_hidden(Lines::default());
            let drawing = Drawing {
                arms,
                root: Arc::new(root),
                oldest: self.fading,
                lines,
            };
            let h = scene.add_item(drawing, visible);
            let name = format!("the line of {}", scene.item_name(h));
            scene.name(lines, &name);
            scene.always(h, move |drawing, cx| drawing.draw(&cx.get(lines)));
            h
        });
        #[cfg(feature = "files")]
        scene.said_object(h, visible, <Self as file::SceneObject>::NAME, &self);
        h
    }
}

/// What [`restart`](DrawingHandleExt::restart) and [`finish`](DrawingHandleExt::finish) change, in a hidden item of
/// its own: so they can be played with the animations of the drawing.
#[derive(Clone, Debug, Default)]
struct Lines {
    /// The turn of the vectors at which the line starts.
    start: f64,
    /// A line that is going out.
    old: Option<OldLine>,
    /// From `0`, a line that is fainter where it is older, to `1`, one that is as bright all along.
    even: f32,
    /// The opacity of the fill of what the line goes around.
    fill: f32,
    /// How much all but the line is gone.
    gone: f32,
}

impl Item for Lines {}

#[derive(Clone, Copy, Debug)]
struct OldLine {
    start: f64,
    end: f64,
    /// How many vectors there were.
    shown: f64,
    even: f32,
    fill: f32,
    opacity: f32,
}

/// A [`FourierDrawing`](struct@FourierDrawing) in a scene.
///
/// A step of `anim()` that moves it or changes its size takes all of it along, and counts only the
/// figure: `move_to` puts its center there, wherever the vectors are. What is seen of it is drawn
/// at each instant from the turn of the vectors, so to show it there is
/// [`FadeIn`](struct@fernim_core::anim::FadeIn): what [`Create`](struct@fernim_core::anim::Create) would draw
/// bit by bit is there from the start.
///
/// Its root has five children: the figure, the [`Epicycles`](struct@Epicycles#parts), the line
/// that goes out, the line, whose last child is the line itself and the others its glow, and the
/// point.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// Without its root, which is a child of that of the drawing.
    arms: Epicycles,
    root: Arc<VItem>,
    oldest: f32,
    lines: Handle<Lines>,
}

impl Drawing {
    /// The end of the last vector that is seen.
    pub fn tip(&self) -> Vec3 {
        self.tip_of(usize::MAX)
    }

    fn tip_of(&self, n: usize) -> Vec3 {
        let shown = self.arms.shown.min(self.arms.at_most(n));
        let at = self.arms.wave.at(self.arms.turn, shown).at;
        self.place().of(at)
    }

    /// How many vectors are seen. While more of them come in it is not a whole number: the last
    /// one is growing.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let drawing = sc.add(FourierDrawing(Square(2.0), 30).vectors(1));
    /// sc.play(drawing.anim().vectors(20));
    /// assert_eq!(sc.get(drawing).shown(), 20.0);
    /// ```
    pub fn shown(&self) -> f32 {
        self.arms.shown as f32
    }

    /// Where the vectors are, if this is still a drawing.
    fn drawn_place(&self) -> Option<Place> {
        let is_whole = !self.arms.is_another && self.root.children.len() == CHILDREN;
        let arms = self.root.children.get(ARMS).filter(|_| is_whole)?;
        self.arms.place_in(arms)
    }

    fn place(&self) -> Place {
        self.drawn_place().unwrap_or(self.arms.place)
    }

    /// Draws all of it where it is at the turn.
    fn draw(&mut self, lines: &Lines) {
        let Some(place) = self.drawn_place() else {
            return;
        };
        self.arms.place = place;
        let (tip, kept) = (self.tip(), 1.0 - lines.gone.clamp(0.0, 1.0));
        let arms = &mut self.arms;
        let [figure, vectors, old, line, pen] = &mut Arc::make_mut(&mut self.root).children[..]
        else {
            return;
        };
        if kept > 0.0 {
            std::mem::swap(Arc::make_mut(&mut arms.root), vectors);
            arms.draw();
            std::mem::swap(Arc::make_mut(&mut arms.root), vectors);
            pen.points = vec![tip];
        }
        for part in [figure, vectors, pen] {
            fade(part, kept);
        }
        let oldest = |even: f32| self.oldest + (1.0 - self.oldest) * even.clamp(0.0, 1.0);
        if let Some(was) = &lines.old {
            let mut gone = line.clone();
            let path = arms.path(was.start..was.end, was.shown, &place);
            trace(&mut gone, path, oldest(was.even), was.fill);
            fade(&mut gone, was.opacity);
            old.children = vec![gone];
        }
        let path = arms.path(lines.start..arms.turn, arms.shown, &place);
        trace(line, path, oldest(lines.even), lines.fill);
    }
}

/// Multiplies the opacity of `v` and all that is in it.
fn fade(v: &mut VItem, by: f32) {
    if by == 1.0 {
        return;
    }
    for_family_mut(v, &mut |v| {
        v.stroke.paint.scale_alpha(by);
        v.fill.opacity *= by;
    });
}

/// Puts `path` in the line, which is the last of `layers`, and in its glow, with the opacity
/// `oldest` at its start.
fn trace(layers: &mut VItem, path: Path, oldest: f32, fill: f32) {
    let Some((line, glow)) = layers.children.split_last_mut() else {
        return;
    };
    if fill > 0.0 {
        line.fill = Fill::new(line.stroke.paint.clone(), fill);
    }
    if oldest < 1.0 && !path.points.is_empty() {
        line.stroke.paint = path.faded(&line.stroke.paint, oldest);
    }
    // its style is always that of the line, whatever has changed it
    for (layer, wider) in glow.iter_mut().zip(GLOW) {
        let paint = faint(&line.stroke.paint, GLOW_OPACITY / (wider * wider));
        layer.stroke = Stroke::new(paint, line.stroke.width * wider);
        layer.points.clone_from(&path.points);
    }
    line.points = path.points;
}

impl Item for Drawing {
    fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
        Some(self.interpolate(other, t))
    }

    #[cfg(feature = "files")]
    fn number(&self, field: &str) -> Option<f64> {
        match field {
            "shown" => Some(self.shown().into()),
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
        match name {
            "vectors" => Ok(b.vectors(file::args(name, args)?)),
            _ => Err(file::no_step(name)),
        }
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
        Some(read_change(h, name, fields))
    }
}

impl Visual for Drawing {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        // it may be replaced by something else, and then this is the last time to know it
        self.arms.place = self.place();
        Arc::make_mut(&mut self.root)
    }
    fn turned_into_another(&mut self) {
        self.arms.is_another = true;
    }
}

impl Runs for Drawing {
    const WORDS: Words = Epicycles::WORDS;
    fn read(&self) -> f64 {
        self.arms.turn
    }
    fn put(&mut self, turn: f64) {
        self.arms.turn = turn;
    }
    fn from_rest(far: f64) -> f64 {
        Epicycles::from_rest(far)
    }
    fn zero(&self, scene: &Scene) -> f64 {
        scene.state(self.lines).start
    }
}

impl Interpolate for Drawing {
    /// Interpolates the turn, how many vectors there are, the place and the style. Of two that
    /// were made apart, the series and the line are those of `self` until the end.
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        if t == 0.0 || t == 1.0 {
            return if t == 0.0 { self } else { other }.clone();
        }
        let (from, to) = align_in_place(&self.root, &other.root);
        let mut out = self.clone();
        out.root = Arc::new(from.interpolate(&to, t));
        out.arms.place = self.place().blend(&other.place(), t);
        out.arms.turn = blend(self.arms.turn, other.arms.turn, t);
        let shown = blend(self.arms.shown, other.arms.shown, t);
        out.arms.shown = shown.clamp(0.0, self.arms.at_most(usize::MAX));
        out
    }
}

/// The steps of `drawing.anim()` that only a [`FourierDrawing`](struct@FourierDrawing) has.
pub trait DrawingAnimExt: Sized {
    /// Changes how many vectors are seen to `n`, or to all of them if they are fewer. They come in
    /// one after another, and each grows from nothing, so the line changes without jumps.
    fn vectors(self, n: usize) -> Self;
}

impl DrawingAnimExt for AnimBuilder<Drawing> {
    fn vectors(self, n: usize) -> Self {
        let step = |b: Self| {
            b.final_op("vectors", move |start: &Drawing, a, out: &mut Drawing| {
                let (from, to) = (&start.arms, start.arms.at_most(n));
                // a rate may go beyond the ends
                let shown = blend(from.shown, to, a);
                out.arms.shown = shown.clamp(0.0, from.at_most(usize::MAX));
            })
        };
        said!(self, "vectors", n, step)
    }
}

/// What a [`FourierDrawing`](struct@FourierDrawing) in a scene can do.
pub trait DrawingHandleExt: Sized {
    /// The end of the last vector that is seen, wherever it goes: for the camera, for an
    /// [`Inset`](struct@fernim_core::scene::Inset) or for anything else that follows a point.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let drawing = sc.add(FourierDrawing(Square(2.0), 30));
    /// sc.play(drawing.spin(0.05));
    /// sc.play(sc.camera().anim().zoom(6.0).follow(drawing.tip()));
    /// ```
    fn tip(self) -> Follow;

    /// The end of the first `n` vectors, or of those that are seen if they are fewer. It is
    /// always near the [`tip`](Self::tip), and its way is smoother: with many vectors, a camera
    /// that follows the tip shakes.
    fn tip_of(self, n: usize) -> Follow;

    /// Makes the vectors turn by themselves, at `speed` turns per second, during all the
    /// `play`s and `wait`s that follow. They turn backwards if it is negative, and `spin(0.0)`
    /// stops them.
    ///
    /// The animation is the change of speed, and lasts 1 s unless there is a
    /// [`duration`](Run::duration). With [`until`](Run::until) they get to a turn with that speed.
    /// Everything else can be played meanwhile: it is as for
    /// [`Epicycles`](struct@Epicycles#method.spin).
    ///
    /// The turns are counted from where the line starts: at `1` it has gone around the figure
    /// once. In the same `play` as [`restart`](Self::restart), write that one first.
    ///
    /// ```
    /// use fernim_fourier::*;
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let drawing = FourierDrawing(Square(2.0), 30).vectors(1).on(&mut sc);
    /// sc.play((FadeIn(drawing), drawing.spin(0.3)));
    /// sc.wait(2.0); // they go on
    /// sc.play(drawing.anim().vectors(30)); // also here
    /// sc.play((drawing.restart(), drawing.spin(0.1)));
    /// sc.play(drawing.spin_until(1.0));
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if `speed` is not finite or if another animation changes it at the same time.
    fn spin(self, speed: f32) -> Run;

    /// Turns the vectors until `turn`, counted from where the line starts, and leaves them there.
    ///
    /// If they [turn by themselves](Self::spin), they keep their speed and slow down in the
    /// last second. If not, they start and stop slowly, and take 8 s for each turn. With a
    /// [`duration`](RunUntil::duration) they get there just in that time.
    ///
    /// # Panics
    ///
    /// As [`spin`](Self::spin), and if `turn` is not ahead of vectors that turn by themselves.
    fn spin_until(self, turn: f32) -> RunUntil;

    /// Begins another line where the tip is now. The one that there is stays as it is and goes
    /// out, in 1 s.
    ///
    /// The vectors do not have to stop, nor to be at a whole turn, and the turns count from `0`
    /// again as soon as it begins. After [`finish`](Self::finish), the vectors come back.
    fn restart(self) -> Restart;

    /// Takes away the vectors, their circles, the point and the figure behind, and leaves the
    /// line, which gets as bright in all of its length (1 s, `smooth`).
    /// [`fill`](Finish::fill) also fills what it goes around.
    fn finish(self) -> Finish;
}

impl DrawingHandleExt for Handle<Drawing> {
    fn tip(self) -> Follow {
        tip_after(self, None)
    }

    fn tip_of(self, n: usize) -> Follow {
        tip_after(self, Some(n))
    }

    fn spin(self, speed: f32) -> Run {
        Run::new(self, speed)
    }

    fn spin_until(self, turn: f32) -> RunUntil {
        RunUntil::new(self, turn)
    }

    fn restart(self) -> Restart {
        Restart {
            drawing: self,
            duration: 1.0,
            rate: Rate::default(),
        }
    }

    fn finish(self) -> Finish {
        Finish {
            drawing: self,
            fill: None,
            duration: 1.0,
            rate: Rate::default(),
        }
    }
}

/// The end of the first `n` vectors of `h`, or of all that are seen.
fn tip_after(h: Handle<Drawing>, n: Option<usize>) -> Follow {
    Follow::tip(h, n, move |cx| {
        let drawing = cx.last_seen(h);
        let placed = Placed::of(drawing.root(), Placed::World);
        cx.in_scene(drawing.tip_of(n.unwrap_or(usize::MAX)), placed)
    })
}

/// Begins another line of a drawing: [`DrawingHandleExt::restart`] gives it.
#[must_use = "it does nothing until it is played"]
pub struct Restart {
    drawing: Handle<Drawing>,
    duration: f32,
    rate: Rate,
}

impl Restart {
    /// Sets the duration in seconds (default `1.0`).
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

impl Animation for Restart {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn prepare(&mut self, scene: &mut Scene) {
        scene.will_start_again(self.drawing);
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let (now, lines) = (rec.seen(self.drawing), rec.state(self.drawing).lines);
        let was = rec.state(lines).clone();
        let old = OldLine {
            start: was.start,
            end: now.arms.turn,
            shown: now.arms.shown,
            even: was.even,
            fill: was.fill,
            opacity: 1.0,
        };
        let restart = move |a: f32| Lines {
            start: old.end,
            old: (a != 1.0).then_some(OldLine {
                opacity: (1.0 - a).clamp(0.0, 1.0),
                ..old
            }),
            gone: was.gone * (1.0 - a),
            ..Lines::default()
        };
        rec.animate(lines, 0.0, self.duration, self.rate, restart);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> file::Written {
        write_change("Restart", self.drawing, None, (self.duration, &self.rate))
    }
}

/// Leaves only the line of a drawing: [`DrawingHandleExt::finish`] gives it.
#[must_use = "it does nothing until it is played"]
pub struct Finish {
    drawing: Handle<Drawing>,
    fill: Option<f32>,
    duration: f32,
    rate: Rate,
}

impl Finish {
    /// Sets the duration in seconds (default `1.0`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets the rate function (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }

    /// Fills what the line goes around with its color, with this opacity.
    pub fn fill(mut self, opacity: f32) -> Self {
        self.fill = Some(opacity);
        self
    }
}

impl Animation for Finish {
    fn set_rate(&mut self, rate: &Rate) {
        self.rate = rate.clone();
    }

    fn duration(&self) -> f32 {
        self.duration
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let lines = rec.state(self.drawing).lines;
        let was = rec.state(lines).clone();
        let fill = self.fill.unwrap_or(was.fill);
        let go = |from: f32, to: f32, a: f32| from + (to - from) * a;
        let finish = move |a: f32| Lines {
            even: go(was.even, 1.0, a),
            fill: go(was.fill, fill, a),
            gone: go(was.gone, 1.0, a),
            ..was.clone()
        };
        rec.animate(lines, 0.0, self.duration, self.rate, finish);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> file::Written {
        write_change(
            "Finish",
            self.drawing,
            self.fill,
            (self.duration, &self.rate),
        )
    }
}

#[cfg(feature = "files")]
fn write_change(
    name: &str,
    drawing: Handle<Drawing>,
    fill: Option<f32>,
    (duration, rate): (f32, &Rate),
) -> file::Written {
    let mut fields = file::Fields::default();
    fields.put("item", &drawing)?;
    fields.put_unless("fill", &fill, &None)?;
    fields.put_unless("duration", &duration, &1.0)?;
    fields.put_unless("rate", rate, &Rate::default())?;
    Ok(fields.named(name))
}

/// The animation `name` that a file has for `drawing`, if it is one that only a drawing has.
#[cfg(feature = "files")]
fn read_change(
    drawing: Handle<Drawing>,
    name: &str,
    from: &mut file::Fields,
) -> Result<Option<Box<dyn Animation>>, String> {
    if !matches!(name, "Restart" | "Finish") {
        return fernim_core::scene::read_run(drawing, name, from);
    }
    from.done_with("item");
    let duration = from.or("duration", 1.0)?;
    let rate = from.or("rate", Rate::default())?;
    Ok(Some(if name == "Restart" {
        let restart = drawing.restart().duration(duration);
        restart.rate(rate).boxed()
    } else {
        let mut finish = drawing.finish();
        finish.fill = from.get("fill")?;
        finish.duration(duration).rate(rate).boxed()
    }))
}

/// Short for [`FourierDrawing::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn FourierDrawing(figure: impl IntoItem<Item: Visual>, n: usize) -> FourierDrawing {
    FourierDrawing::new(figure, n)
}
