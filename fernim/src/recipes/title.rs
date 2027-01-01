//! [`struct@Title`], [`struct@Subtitle`], and [`RetitleExt::retitle`].

use super::{NARROWEST, Own, Room, hang, own_settings, sealed, shift, side};
use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_text::{Align, Text};

/// The width of the outline behind the texts that may be over a drawing.
const OUTLINE: f32 = 12.0;

/// The sine of the angle around a quarter turn, some 5 degrees, at which the lines of a text
/// go up or down and not to a side.
const UPRIGHT: f32 = 0.09;

/// A title at the top of the frame, in the middle, or at another [side](Self::side).
///
/// It is [fixed](ItemExt::fixed) on the screen, and has an outline of the color of the
/// background behind it, to be read over a drawing. Its color, font and size, and how far it
/// is from the edges, are those of the [theme](struct@super::Theme) when it is added. So is that
/// background: set a theme that has one before the title.
///
/// At the top, that distance is to the capital letters, so all the titles have their first
/// line at the same height.
///
/// ```
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let title = Title("The derivative").side(UL).on(&mut sc);
/// sc.play(Write(title));
/// sc.play(title.retitle("The tangent line"));
/// ```
///
/// # Panics
///
/// When added, if the source does not compile or the font does not exist.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Title {
    src: String,
    own: Own,
    direction: Vec3,
    /// How far from the edge it is, if it is not the margin of the theme.
    buff: Option<f32>,
}

impl Title {
    /// A title from Typst markup, as that of [`struct@Text`].
    pub fn new(src: impl Into<String>) -> Self {
        Self {
            src: src.into(),
            own: Own::default(),
            direction: UP,
            buff: None,
        }
    }

    /// Puts it at the edge or the corner of the frame towards `direction`, such as `UL`
    /// (`UP` by default), as far from it as the margin of the theme. Only the signs of
    /// `direction` count.
    ///
    /// On the left its lines start at the same place, on the right they end there, and
    /// [`retitle`](RetitleExt::retitle) keeps that side where it is.
    pub fn side(mut self, direction: Vec3) -> Self {
        self.direction = direction;
        self
    }

    /// Like [`side`](Self::side), but `buff` away from the edge.
    pub fn to_edge(mut self, direction: Vec3, buff: f32) -> Self {
        self.buff = Some(buff);
        self.side(direction)
    }
}

own_settings!(Title);

impl Addable for Title {
    type Item = Text;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Text> {
        let (theme, frame) = (scene.theme(), scene.frame());
        let (margin, at) = (
            self.buff.unwrap_or(theme.margin),
            frame.corner(self.direction),
        );
        let width = Room::whole(frame, margin).width;
        let look = (theme.color, theme.title_size);
        let text = self.own.set(self.src, theme, look, side(at.x), width, |t| {
            *t = t.clone().to_edge_of(frame, self.direction, margin);
            if at.y > 0.0 {
                hang(t, at.y - margin, margin / 2.0);
            }
        });
        on_screen(text, scene).add_to(scene, visible)
    }
}

/// A smaller text under a title, on its same side.
///
/// It is [fixed](ItemExt::fixed) on the screen and has an outline behind it, as the
/// [`struct@Title`]. Its color is the [muted](struct@super::Theme#structfield.muted) one of
/// the theme.
///
/// It is placed once, where the title is when it is added, and does not follow it. The title
/// can be any [`struct@Text`]. Under one at the bottom of the frame there is no room.
///
/// ```
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let title = sc.add(Title("The derivative"));
/// sc.play(FadeIn(Subtitle("How fast a function changes", title)));
/// ```
///
/// # Panics
///
/// When added, if the source does not compile or the font does not exist.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Subtitle {
    src: String,
    own: Own,
    title: Handle<Text>,
}

impl Subtitle {
    /// A subtitle of `title`, from Typst markup.
    pub fn new(src: impl Into<String>, title: Handle<Text>) -> Self {
        Self {
            src: src.into(),
            own: Own::default(),
            title,
        }
    }
}

own_settings!(Subtitle);

impl Addable for Subtitle {
    type Item = Text;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Text> {
        let (theme, title) = (scene.theme(), scene.get(self.title));
        let Under { align, x, y, over } = Under::new(title);
        let near = Vec3::new(x, y, 0.0);
        let room = Room::at(scene.frame(), theme.margin, near, align, x, NARROWEST);
        let look = (theme.muted, theme.subtitle_size);
        let text = self.own.set(self.src, theme, look, align, room.width, |t| {
            let at = x - t.root().edge(toward(align)).x;
            shift(t, RIGHT * at);
            shift(t, room.keep(t.root()));
            hang(t, y, over);
        });
        on_screen(text, scene).add_to(scene, visible)
    }
}

/// Where a subtitle goes.
struct Under {
    align: Align,
    /// Where the side of `align` is.
    x: f32,
    /// Where the top of its capitals is.
    y: f32,
    /// How much something can stick out of them.
    over: f32,
}

impl Under {
    fn new(title: &Text) -> Self {
        // a text does not tell its side, but more letters go away from it
        let [one, three] = ["x", "xxx"].map(|src| title.reworded(src));
        let cap = title.cap_height();
        let away = three.root().center() - one.root().center();
        let is_centered = away.length() < 0.25 * cap || away.x.abs() < UPRIGHT * away.length();

        // one that draws nothing has no lines, but it has a place
        let line = title
            .baselines()
            .last()
            .copied()
            .unwrap_or(one.baselines()[0]);
        let bottom = title.root().bounding_box().map_or(line.y, |(lo, _)| lo.y);
        // the letters that hang do not count, but a formula does
        let y = (line.y - 0.8 * cap).min(bottom - 0.25 * cap);
        Self {
            align: side(if is_centered { 0.0 } else { -away.x }),
            x: line.x,
            y,
            over: bottom - 0.1 * cap - y,
        }
    }
}

/// The direction of the side of `align`.
fn toward(align: Align) -> Vec3 {
    match align {
        Align::Left => LEFT,
        Align::Right => RIGHT,
        _ => ORIGIN,
    }
}

/// `text` fixed on the screen, with the background of `scene` around its letters.
fn on_screen(text: Text, scene: &Scene) -> Text {
    text.backdrop(scene.config().background, OUTLINE).fixed()
}

/// Changing the words of a text of the scene.
pub trait RetitleExt: Copy + sealed::Sealed {
    /// Changes the words for those of `src`: the text fades out, and then the new one fades
    /// in. The handle is the same, and at the end [`Scene::get`] gives the new text, so
    /// `select` finds its words.
    ///
    /// It works with any [`struct@Text`], such as a [`Caption`](struct@super::Caption). The new
    /// words have the size, the turn, the color and the place that the text has then, on the
    /// same baseline: see [`Text::reworded`]. They stay by the side of its
    /// [`align`](Text::align), which for a [`struct@Title`] is that of its edge.
    ///
    /// A text that is [pinned](Scene::pin) to some axes moves with its new words if the same
    /// [`Scene::play`] has stretched them before: the more its width changes, the more it moves.
    /// A centered one stays.
    ///
    /// If they take more lines, those go below. If a text that is
    /// [fixed](ItemExt::fixed) on the screen, such as a title at the bottom, would then go
    /// into the margin of the [theme](struct@super::Theme) at the bottom of the frame, the new
    /// words are higher, just enough to be out of it. One with more lines than the frame has
    /// room for shows the first ones. Later words with fewer lines start where those did, and do
    /// not go back down.
    ///
    /// Nothing else places the text again or changes its size. In longer lines, a caption near
    /// a side of the frame can go past the margin, and in a narrow video a word that is too long
    /// goes out of the frame.
    ///
    /// ```
    /// use fernim::prelude::*;
    /// use fernim::recipes::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let title = sc.add(Title("The derivative"));
    /// sc.play(title.anim().scale(0.6).color(GRAY));
    /// sc.play(title.retitle("The tangent line")); // as small, and gray
    /// sc.play(title.select("tangent").anim().color(YELLOW));
    /// ```
    ///
    /// # Panics
    ///
    /// When played, if `src` does not compile.
    fn retitle(self, src: impl Into<String>) -> Retitle;
}

impl sealed::Sealed for Handle<Text> {}

impl RetitleExt for Handle<Text> {
    fn retitle(self, src: impl Into<String>) -> Retitle {
        Retitle {
            text: self,
            src: src.into(),
            duration: 0.6,
            rate: Rate::default(),
            margin: None,
            frame: None,
        }
    }
}

/// Changes the words of a text: see [`RetitleExt::retitle`].
///
/// The first half of its time is for the old words and the second for the new ones. If the
/// text is hidden, nothing is seen in the first half.
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "files",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[must_use = "it does nothing until it is played"]
pub struct Retitle {
    #[cfg_attr(feature = "files", serde(rename = "item"))]
    text: Handle<Text>,
    src: String,
    duration: f32,
    rate: Rate,
    /// How far from the edge, that of the theme of the scene if none is given: see `prepare`.
    #[cfg_attr(feature = "files", serde(default))]
    margin: Option<f32>,
    /// Known when it is prepared.
    #[cfg_attr(feature = "files", serde(skip))]
    frame: Option<FrameRect>,
}

impl Retitle {
    /// Sets the duration in seconds (default `0.6`).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets the rate function of each of the two fades (default `smooth`).
    pub fn rate(mut self, rate: impl Into<Rate>) -> Self {
        self.rate = rate.into();
        self
    }
}

#[cfg(feature = "files")]
impl fernim_core::file::SavedAnimation for Retitle {
    const NAME: &'static str = "Retitle";
}

impl Animation for Retitle {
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

    fn prepare(&mut self, scene: &mut Scene) {
        self.margin.get_or_insert(scene.theme().margin);
        self.frame = Some(scene.frame());
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let old = rec.state(self.text).clone();
        let mut new = old.reworded(self.src);
        if let (Some(frame), Some(margin)) = (self.frame, self.margin)
            && old.root().placement == Some(Placement::Screen)
        {
            let by = lift(&old, &new, frame, margin);
            new.root_mut().shift(UP * by);
        }
        let half = self.duration / 2.0;
        if rec.is_shown(self.text) {
            rec.animate(self.text, 0.0, half, self.rate.clone(), move |a: f32| {
                faded(&old, 1.0 - a)
            });
        }
        rec.animate(self.text, half, half, self.rate, move |a: f32| {
            faded(&new, a)
        });
    }
}

/// How much to raise the text `new`, which takes the place of `old`, for it to be `margin` away
/// from the bottom of `frame`. Nothing if it does not go lower than `old` did, or if `old` was
/// out of the frame.
fn lift(old: &Text, new: &Text, frame: FrameRect, margin: f32) -> f32 {
    let edge = frame.corner(UR);
    let Some((new_lo, new_hi)) = new.root().bounding_box() else {
        return 0.0;
    };
    let missing = margin - edge.y - new_lo.y;
    if missing <= 0.0 {
        return 0.0;
    }

    // one that draws nothing has no box, but it has a place
    let letter = old.reworded("x");
    let old = match old.root().bounding_box() {
        Some(_) => old,
        None => &letter,
    };
    let is_out = old
        .root()
        .bounding_box()
        .is_none_or(|(lo, hi)| lo.x > edge.x || hi.x < -edge.x || lo.y > edge.y || hi.y < -edge.y);
    // from a line towards the next one, also if the text is turned
    let lines = old.reworded("x \\ x").baselines();
    let down = (lines[1] - lines[0]).normalize_or_zero() * old.cap_height();
    if is_out || foot(new, down) > foot(old, down) - 1e-3 {
        return 0.0;
    }

    // up to where a title at the top is
    let caps = new.baselines().into_iter().map(|p| p.y.max(p.y - down.y));
    let top = caps.fold(f32::MIN, f32::max);
    let room = edge.y - margin - top.max(new_hi.y - margin / 2.0);
    missing.min(room).max(0.0)
}

/// How low `text` goes, whatever the letters of its lines are. `down` is the height of a
/// capital, towards the next line.
fn foot(text: &Text, down: Vec3) -> f32 {
    // the letters are between the lowest parentheses and the highest accents
    let ends = |p: Vec3| [p + 0.4 * down, p - 1.4 * down].map(|p| p.y);
    let lines = text.baselines().into_iter().flat_map(ends);
    lines.fold(text.root().bottom().y, f32::min)
}

/// `text` with its opacity multiplied by `k`.
fn faded(text: &Text, k: f32) -> Text {
    let mut text = text.clone();
    text.root_mut().scale_opacity(k);
    text
}

/// Short for [`Title::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Title(src: impl Into<String>) -> Title {
    Title::new(src)
}

/// Short for [`Subtitle::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Subtitle(src: impl Into<String>, title: Handle<Text>) -> Subtitle {
    Subtitle::new(src, title)
}
