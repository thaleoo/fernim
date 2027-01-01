//! [`struct@Subtitles`]: what is said, written at the foot of the video.

use super::{Own, Room, own_settings, stand};
use fernim_core::prelude::*;
use fernim_core::sound::Spoken;
use fernim_text::Align;

/// What is said in a scene, written at the foot of the frame, each line in its time.
///
/// The lines are those of a sound that `says` something, from the crate `fernim-audio`, or your
/// own. They are added with [`Scene::add`]: they appear and go away by themselves.
///
/// ```
/// use fernim::core::sound::Spoken;
/// use fernim::prelude::*;
/// use fernim::recipes::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // with a voice: let voice = sc.add_sound(voice.says("..")); sc.add(Subtitles(voice.spoken()));
/// let line = |from, to, text: &str| Spoken { from, to, text: text.into() };
/// sc.add(Subtitles([
///     line(0.5, 2.0, "A circle has no corners."),
///     line(2.0, 3.0, "A square has four."),
/// ]));
/// sc.wait(3.0);
/// ```
///
/// They are fixed on the screen, over what is behind, with the font, the color and the margin of
/// the [theme](struct@super::Theme) and the size of its captions, and an edge of the color of the
/// background. In their words `*` and `$` are those signs, and not markup.
#[derive(Clone, Debug)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct Subtitles {
    spoken: Vec<Spoken>,
    own: Own,
}

impl Subtitles {
    /// Those of these lines.
    pub fn new(spoken: impl IntoIterator<Item = Spoken>) -> Self {
        Self {
            spoken: spoken.into_iter().collect(),
            own: Own::default(),
        }
    }
}

own_settings!(Subtitles);

/// `words` so that Typst writes them as they are.
fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        if c.is_ascii_punctuation() && !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"')
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl Addable for Subtitles {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        let (theme, frame) = (scene.theme(), scene.frame());
        let room = Room::whole(frame, theme.margin);
        let foot = frame.corner(DOWN).y + theme.margin;
        let look = (theme.color, theme.caption_size);
        let background = scene.config().background;
        let text = |line: Spoken| {
            let words = plain(&line.text);
            let text = self
                .own
                .set(words, theme, look, Align::Center, room.width, |t| {
                    stand(t, foot, theme.margin / 2.0);
                });
            let text: VItem = text.fixed().backdrop(background, 8.0).into();
            (line.from as f32..line.to as f32, text)
        };
        let lines: Vec<_> = self.spoken.iter().cloned().map(text).collect();
        let now = move |cx: &mut UpdateCx| {
            let line = lines.iter().find(|(time, _)| time.contains(&cx.t()));
            line.map_or_else(|| VItem::empty().fixed(), |(_, text)| text.clone())
        };
        Redraw(now).add_to(scene, visible)
    }
}

/// Short for [`Subtitles::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is added to a scene"]
pub fn Subtitles(spoken: impl IntoIterator<Item = Spoken>) -> Subtitles {
    Subtitles::new(spoken)
}
