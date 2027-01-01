#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-player`: shows fernim scenes in a window.
//!
//! [`preview`] plays a scene with the frames and the colors of its video, without writing
//! one.
//!
//! | Key | |
//! |---|---|
//! | Space | Pauses and resumes. At the end, starts again |
//! | ← → | One frame back or forward, and pauses. It can be held |
//! | Shift + ← → | The previous or next `play` or `wait` |
//! | Home, `R` | The first frame |
//! | End | The last frame |
//! | `L` | Repeats without end, or stops doing it |
//! | `S` | Saves the frame as a PNG, at the size of the scene |
//! | `F` | Full screen |
//! | `M` | Mutes the sound, or lets it be heard |
//! | Esc, `Q` | Closes the window |
//!
//! Moving the mouse shows a bar with a mark at each `play` and `wait`, for two seconds, and a
//! taller one where each slide starts. A click or a drag on it goes to any frame.

mod aside;
mod bar;
#[doc(hidden)]
pub mod link;
mod playback;
mod preview;
mod sound;
#[doc(hidden)]
pub mod stage;
mod window;

use fernim_core::scene::SceneConfig;
use fernim_core::timeline::Timeline;
use fernim_render::{RenderError, RenderOptions};
use link::State;
use playback::{Command, Playback};
use preview::Preview;
use stage::Look;
use std::fmt;
use std::path::{Path, PathBuf};

/// What a preview needs besides the scene. The fields can be changed after
/// [`new`](PreviewOptions::new).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PreviewOptions {
    /// Name of the scene, for the title of the window.
    pub title: String,
    /// Where it starts, in seconds. After the end, it is the last frame.
    pub start: f32,
    /// Samples per pixel, as in [`RenderOptions::msaa`](fernim_render::RenderOptions::msaa).
    pub msaa: u32,
    /// The file for the frames that are saved. Each one adds its number to the name:
    /// `outputs/intro.png` gives `outputs/intro-312.png`.
    pub image: PathBuf,
}

impl PreviewOptions {
    /// From the start, with 4 samples per pixel, and `outputs/<title>.png` for the frames
    /// that are saved.
    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        Self {
            start: 0.0,
            msaa: RenderOptions::from(&SceneConfig::default()).msaa,
            image: Path::new("outputs").join(format!("{title}.png")),
            title,
        }
    }
}

/// Why a preview could not start or go on.
///
/// As in [`RenderError`], the cause comes from [`source`](std::error::Error::source) and is
/// not in the message.
#[derive(Debug)]
#[non_exhaustive]
pub enum PlayerError {
    /// Drawing failed.
    Render(RenderError),
    /// There is no display for the window, or it failed; the reason.
    Window(String),
    /// The timeline has no frames: its duration is 0, so there is nothing to show.
    EmptyTimeline,
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayerError::Render(e) => e.fmt(f),
            PlayerError::Window(e) => write!(f, "cannot use the display: {e}"),
            PlayerError::EmptyTimeline => RenderError::EmptyTimeline.fmt(f),
        }
    }
}

impl std::error::Error for PlayerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            // its message is already in this one
            PlayerError::Render(e) => e.source(),
            _ => None,
        }
    }
}

/// Plays `timeline` in a window, and returns when it is closed.
///
/// If something is heard in it, `ffplay` plays it, which comes with ffmpeg. Without it there is no
/// sound, and stderr says so. It can be up to a tenth of a second off; in the video it is not.
///
/// If a frame takes too long, those that were due meanwhile are skipped, so the scene
/// lasts what it should. One that cannot be evaluated pauses the scene in the one before,
/// and the reason goes to stderr.
///
/// Returns [`PlayerError::EmptyTimeline`] if there are no frames,
/// [`PlayerError::Window`] without a display or if it fails, and
/// [`PlayerError::Render`] if there is no GPU, it fails, or the first frame cannot be
/// evaluated.
///
/// It works once in each process, even if the first time ends well: after that it returns
/// [`PlayerError::Window`].
///
/// # Panics
///
/// If it is not called on the main thread, where some systems need their windows.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_player::{PreviewOptions, preview};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let c = sc.add(Circle(1.0).fill(BLUE, 0.8));
/// sc.play(c.anim().shift(RIGHT * 2.0));
/// let mut options = PreviewOptions::new("circle");
/// options.start = 0.5;
/// preview(&sc.finish(), options)?;
/// # Ok::<(), fernim_player::PlayerError>(())
/// ```
#[track_caller]
pub fn preview(timeline: &Timeline, options: PreviewOptions) -> Result<(), PlayerError> {
    let start = State {
        time: options.start,
        is_paused: false,
        repeats: false,
        slide: None,
        has_aside: false,
    };
    show(timeline, options, start, None)
}

/// Opens the window of a preview, from `start`.
fn show(
    timeline: &Timeline,
    options: PreviewOptions,
    start: State,
    link: Option<link::Link>,
) -> Result<(), PlayerError> {
    let playback = playback_from(timeline, start)?;
    let look = Look {
        msaa: options.msaa,
        image: options.image,
        screen: None,
    };
    let preview = Preview::new(options.title, timeline, playback);
    window::run(timeline, look, preview, None, link)
}

/// Plays `timeline` from the frame nearest to the time of `start`, or the last one if it is
/// after the end.
fn playback_from(timeline: &Timeline, start: State) -> Result<Playback, PlayerError> {
    let (frames, fps) = (timeline.frame_count(), timeline.fps());
    if frames == 0 {
        return Err(PlayerError::EmptyTimeline);
    }
    let mut playback = Playback::new(frames, fps, timeline.cuts().to_vec());
    // the conversion takes what is not a frame, like -1 or NaN, to the first one
    let frame = (f64::from(start.time) * f64::from(fps)).round() as usize;
    playback.apply(Command::Seek(frame));
    if start.is_paused {
        playback.apply(Command::Toggle);
    }
    if start.repeats {
        playback.apply(Command::ToggleLoop);
    }
    Ok(playback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::*;

    /// One of 0.5 s and another of 1 s.
    fn two_waits() -> Timeline {
        let mut sc = Scene::new(SceneConfig::default());
        sc.wait(0.5);
        sc.wait(1.0);
        sc.finish()
    }

    fn playing_at(time: f32) -> State {
        State {
            time,
            is_paused: false,
            repeats: false,
            slide: None,
            has_aside: false,
        }
    }

    #[test]
    fn options_are_those_of_the_command_line() {
        let options = PreviewOptions::new("intro");
        assert_eq!(options.title, "intro");
        assert_eq!(options.start, 0.0);
        assert_eq!(
            options.msaa,
            RenderOptions::from(&SceneConfig::default()).msaa
        );
        assert_eq!(options.image, Path::new("outputs/intro.png"));
    }

    #[test]
    fn it_starts_where_it_is_asked() {
        let tl = two_waits();
        for (start, frame) in [(0.0, 0), (0.7, 42), (1.0, 60), (1.5, 89), (1e30, 89)] {
            let p = playback_from(&tl, playing_at(start)).unwrap();
            assert_eq!((p.frame(), p.is_playing()), (frame, true), "{start}");
            assert_eq!(p.cuts(), [0, 30]);
        }
    }

    #[test]
    fn a_wrong_start_is_the_first_frame() {
        for start in [-1.0, f32::NAN, f32::NEG_INFINITY] {
            let p = playback_from(&two_waits(), playing_at(start)).unwrap();
            assert_eq!(p.frame(), 0);
        }
    }

    #[test]
    fn it_starts_as_the_window_before() {
        let tl = two_waits();
        // the last one is after the end: the scene is shorter now
        for (time, frame) in [(0.0, 0), (0.7, 42), (9.0, 89)] {
            for (is_paused, repeats) in [(false, true), (true, false), (true, true)] {
                let state = State {
                    time,
                    is_paused,
                    repeats,
                    slide: None,
                    has_aside: false,
                };
                let p = playback_from(&tl, state).unwrap();
                assert_eq!(p.frame(), frame);
                assert_eq!((!p.is_playing(), p.repeats()), (is_paused, repeats));
            }
        }
    }

    #[test]
    fn a_scene_without_frames_is_an_error() {
        let empty = Scene::new(SceneConfig::default()).finish();
        let error = playback_from(&empty, playing_at(0.0))
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(error, PlayerError::EmptyTimeline), "{error:?}");
    }
}
