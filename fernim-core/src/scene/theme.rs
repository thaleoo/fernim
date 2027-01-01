//! [`struct@Theme`]: how the texts of a scene look, in one place.

use super::Scene;
use crate::item::IntoColor;
use crate::math::color::Color;
use crate::math::consts::{BLUE, WHITE};

/// The look that the texts of a scene share: their font, colors and sizes, and the background
/// behind them. [`Scene::set_theme`] sets it.
///
/// It is only data, and an item that is described without the scene does not look at it. A
/// function of yours that adds texts can read it with [`Scene::theme`].
///
/// To use one in several scenes, write a function that returns it:
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_core::scene::Theme;
///
/// fn paper() -> Theme {
///     Theme().color(BLACK).accent(RED).background(WHITE)
/// }
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.set_theme(paper().margin(0.5));
/// assert_eq!(sc.theme().accent, RED);
/// assert_eq!(sc.finish().frame_at(0.0).unwrap().background, WHITE);
/// ```
///
/// The sizes are in the units of the font sizes of texts, where 80 points are one unit of
/// the scene.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[must_use = "it does nothing until it is given to a scene"]
pub struct Theme {
    /// The font family of all the texts. `None`, the default, is the usual one.
    pub font: Option<String>,
    /// The color of the main texts, such as titles and steps (`WHITE` by default).
    pub color: Color,
    /// The color of what is secondary, such as subtitles and captions (light gray by
    /// default).
    pub muted: Color,
    /// The color of what stands out, such as the numbers of the steps (`BLUE` by default).
    pub accent: Color,
    /// The font size of titles (`52` by default).
    pub title_size: f32,
    /// The font size of subtitles (`36` by default).
    pub subtitle_size: f32,
    /// The font size of steps (`40` by default).
    pub step_size: f32,
    /// The font size of captions (`32` by default).
    pub caption_size: f32,
    /// How far the texts stay from the edges of the frame, in units of the scene (`0.4` by
    /// default): titles and steps from all of them, subtitles and captions from the sides.
    pub margin: f32,
    /// The background of the video. `None`, the default, leaves the one that the scene has.
    pub background: Option<Color>,
}

impl Theme {
    /// The default theme.
    pub fn new() -> Self {
        Self {
            font: None,
            color: WHITE,
            muted: Color::rgb(0.75, 0.75, 0.75),
            accent: BLUE,
            title_size: 52.0,
            subtitle_size: 36.0,
            step_size: 40.0,
            caption_size: 32.0,
            margin: 0.4,
            background: None,
        }
    }

    /// Sets the [font family](struct@Theme#structfield.font) of all the texts.
    pub fn font(mut self, family: &str) -> Self {
        self.font = Some(family.to_owned());
        self
    }

    /// Sets the [background](struct@Theme#structfield.background) of the video, from its first
    /// frame to its last.
    #[track_caller]
    pub fn background(mut self, color: impl IntoColor) -> Self {
        self.background = Some(color.into_color());
        self
    }
}

/// The settings that are stored as they are given.
macro_rules! settings {
    ($($name:ident: $ty:ty, $what:literal;)*) => {
        impl Theme {$(
            #[doc = concat!("Sets [", $what, "](struct@Theme#structfield.", stringify!($name), ").")]
            pub fn $name(mut self, $name: $ty) -> Self {
                self.$name = $name;
                self
            }
        )*}
    };
}
settings! {
    color: Color, "the color of the main texts";
    muted: Color, "the color of what is secondary";
    accent: Color, "the color of what stands out";
    title_size: f32, "the font size of titles";
    subtitle_size: f32, "the font size of subtitles";
    step_size: f32, "the font size of steps";
    caption_size: f32, "the font size of captions";
    margin: f32, "how far the texts stay from the edges of the frame";
}

impl Default for Theme {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// Sets the theme for what is added from now on. What is already in the scene stays as
    /// it is.
    ///
    /// Only its [background](struct@Theme#structfield.background), if it has one, does not depend on
    /// when this is called: it is that of the whole video, and replaces the one in
    /// [`Scene::config`]. A later theme without a background leaves it.
    pub fn set_theme(&mut self, theme: Theme) {
        if let Some(background) = theme.background {
            self.config.background = background;
            self.timeline.set_config(self.config.clone());
        }
        self.theme = theme;
    }

    /// The theme of the scene: the last one that was [set](Self::set_theme), or the default
    /// one.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }
}

crate::short::short! {
    #[must_use = "it does nothing until it is given to a scene"]
    Theme () -> Theme;
}
