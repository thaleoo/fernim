#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-slides`: presents a scene, slide by slide.
//!
//! [`Scene::next_slide`](fernim_core::scene::Scene::next_slide) says where each slide starts, and
//! [`present`] shows them in a window, with the frames and the colors of the video. It waits
//! before each one:
//!
//! | Key | |
//! |---|---|
//! | →, Page Down | The next slide. If this one still moves, its end |
//! | ←, Page Up | As it was before this slide |
//! | Space | Pauses, and goes on |
//! | `R` | This slide again |
//! | `V` | This slide backwards, without sound. Again, forward |
//! | A number and Enter | That slide. Esc forgets the number, and the 0 is the start |
//! | `B` | A black screen, and back. The scene waits |
//! | `N` | Opens the window of the notes, or closes it |
//! | `F` | Full screen, and back |
//! | Esc | Back from full screen |
//! | `M` | Mutes the sound, or lets it be heard |
//! | `S` | Saves the picture as a PNG, at the size of the scene, also while the screen is black |
//! | `Q` | Closes the window |
//!
//! A slide that is [`looped`](fernim_core::scene::NextSlide::looped) goes on until →: then it ends
//! its lap, and the next one starts without a jump. Another → does not wait for it.
//!
//! The window of the notes has those of the slide that is seen, the time since the first one started
//! and how the next one ends. If there is another screen it opens by itself. The keys are the same
//! in both windows. Without the feature `text` there is none, and the notes of each slide go to the
//! standard output when it starts.

#[cfg(feature = "text")]
mod notes;
mod presenter;

use fernim_core::scene::SceneConfig;
use fernim_core::timeline::Timeline;
pub use fernim_player::PlayerError;
use fernim_player::link::Link;
use fernim_player::stage::{self, Look};
use fernim_render::RenderOptions;
use presenter::Presenter;
use std::path::{Path, PathBuf};

/// What a presentation needs besides the scene. The fields can be changed after
/// [`new`](PresentOptions::new).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PresentOptions {
    /// Name of the scene, for the title of the window.
    pub title: String,
    /// The slide before which it waits at first. The first one is the 1, and a number that is too
    /// high is the last one.
    pub slide: usize,
    /// Samples per pixel, as in [`RenderOptions::msaa`](fernim_render::RenderOptions::msaa).
    pub msaa: u32,
    /// The screen that the window fills at first. The first one is the 1, and if there is none
    /// with that number, the error says which ones there are. Without it, it is a window where the
    /// system puts it.
    pub screen: Option<usize>,
    /// The file for the pictures that are saved. Each one adds the number of its frame to the
    /// name: `outputs/orbit.png` gives `outputs/orbit-312.png`.
    pub image: PathBuf,
}

impl PresentOptions {
    /// From the first slide, with 4 samples per pixel, and `outputs/<title>.png` for the pictures
    /// that are saved.
    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        Self {
            slide: 1,
            screen: None,
            msaa: RenderOptions::from(&SceneConfig::default()).msaa,
            image: Path::new("outputs").join(format!("{title}.png")),
            title,
        }
    }
}

/// Presents the slides of `timeline` in a window, and returns when it is closed.
///
/// The sound stops with the scene, and starts again in each lap of a slide that is looped. One
/// that goes past the end of its slide is cut there.
///
/// The errors and the panic are those of [`preview`](fernim_player::preview()), and like it, it
/// works once in each process.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_slides::{PresentOptions, present};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let circle = Circle(1.0).on(&mut sc);
/// sc.play(Create(circle));
/// sc.next_slide().notes("Where will it stop?");
/// sc.play(circle.anim().shift(RIGHT * 2.0));
/// present(&sc.finish(), PresentOptions::new("circle"))?;
/// # Ok::<(), fernim_slides::PlayerError>(())
/// ```
#[track_caller]
pub fn present(timeline: &Timeline, options: PresentOptions) -> Result<(), PlayerError> {
    present_with(timeline, options, None)
}

/// [`present`], but from where the window before this one was, if there was one. Only the command
/// line of fernim uses it: it is not part of the API.
#[doc(hidden)]
#[track_caller]
pub fn present_with(
    timeline: &Timeline,
    options: PresentOptions,
    link: Option<Link>,
) -> Result<(), PlayerError> {
    if timeline.slides().is_empty() {
        return Err(PlayerError::EmptyTimeline);
    }
    let first = options.slide.saturating_sub(1);
    #[cfg(feature = "text")]
    let aside = Some(stage::Aside {
        title: format!("Notes · {}", options.title),
        painter: Box::new(notes::Notes::new(timeline)),
    });
    #[cfg(not(feature = "text"))]
    let aside = None;
    let mut presenter = Presenter::new(options.title, timeline, first, aside.is_some());
    if let Some(state) = link.as_ref().and_then(Link::start) {
        presenter.restore(timeline, state);
    }
    let look = Look {
        msaa: options.msaa,
        image: options.image,
        screen: options.screen,
    };
    stage::run(timeline, look, presenter, aside, link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::Scene;

    #[test]
    fn a_scene_without_frames_is_an_error() {
        let empty = Scene::new(SceneConfig::default()).finish();
        let error = present(&empty, PresentOptions::new("a")).unwrap_err();
        assert!(matches!(error, PlayerError::EmptyTimeline), "{error:?}");
    }
}
