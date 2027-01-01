//! The window of a scene, without what it is for: a [`Show`] says which picture is due and what
//! each key does. The preview is one, and the presenter of `fernim-slides` is another. It is not
//! part of the API.

use crate::PlayerError;
use crate::link::{Link, State};
pub use crate::playback::{Command, Playback};
use crate::window;
use fernim_core::timeline::{EvalError, Frame, Timeline};
use fernim_render::{GpuContext, RenderOptions};
use std::path::PathBuf;
use std::time::Duration;
pub use winit::keyboard::{Key, NamedKey};

/// A picture of a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// That of a frame of the video.
    Frame(usize),
    /// That of just before an instant, in seconds: see [`Timeline::frame_before`].
    Before(f32),
}

impl Shot {
    /// When it is, in seconds.
    pub fn time(self, timeline: &Timeline) -> f32 {
        match self {
            Shot::Frame(number) => timeline.frame_time(number),
            Shot::Before(time) => time,
        }
    }

    /// The number of its frame, or of the one that comes after it.
    pub fn number(self, timeline: &Timeline) -> usize {
        match self {
            Shot::Frame(number) => number,
            Shot::Before(time) => (f64::from(time) * f64::from(timeline.fps())).round() as usize,
        }
    }

    pub(crate) fn evaluate(self, timeline: &Timeline) -> Result<Frame, EvalError> {
        match self {
            Shot::Frame(number) => timeline.frame_at(timeline.frame_time(number)),
            Shot::Before(time) => timeline.frame_before(time),
        }
    }
}

/// What a key asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Nothing: the key was for the [`Show`].
    Done,
    /// Saves the picture as a PNG.
    Save,
    /// Goes to full screen, or back.
    Fullscreen,
    /// Goes back from full screen, if it is there.
    Shrink,
    /// Stops the sound, or lets it be heard.
    Mute,
    /// Opens the second window, or closes it.
    Aside,
    /// Closes the window.
    Close,
}

/// What is in a window.
pub trait Show {
    /// What the second window shows now. Without one, `()`.
    type Page: Clone + PartialEq + Send;

    /// It is drawn again when this changes.
    fn page(&self) -> Self::Page;

    /// The picture that is due.
    fn shot(&self) -> Shot;

    /// Whether the time passes.
    fn is_playing(&self) -> bool;

    /// Whether the sound goes with it.
    fn is_heard(&self) -> bool {
        self.is_playing()
    }

    /// Whether the window is black, whatever the picture is.
    fn is_dark(&self) -> bool {
        false
    }

    /// Lets time pass, if it does. Returns whether the picture changes.
    fn tick(&mut self, elapsed: Duration) -> bool;

    /// How many frames were never due when it was asked, because their time had passed.
    fn skipped(&self) -> u64;

    /// Does what a key is for. `repeats` if it is being held. `None` if it is for nothing.
    fn press(&mut self, key: &Key, shift: bool, repeats: bool) -> Option<Act>;

    /// Pauses in `shot`, the last one that could be drawn: that which is due cannot.
    fn fall_back(&mut self, shot: Shot);

    /// The title of the window, with that picture in it.
    fn title(&self, timeline: &Timeline, shot: Shot) -> String;

    /// What the bar shows when the mouse moves. Without it there is no bar.
    fn progress(&self) -> Option<Progress<'_>> {
        None
    }

    /// Goes to a frame that was picked in the bar.
    fn seek(&mut self, _frame: usize) {}

    /// What the window that replaces this one needs to go on from here. It does not know of the
    /// second one.
    fn state(&self, timeline: &Timeline) -> State;
}

/// What draws the second window, in a thread of its own: however long it takes, the first one
/// does not wait for it.
pub trait Painter<Page>: Send {
    /// How big its picture is, and its background.
    fn options(&self) -> RenderOptions;

    /// The picture of `page`, which is asked for once a second too. The GPU is that of the window,
    /// and nothing made with it can be kept.
    fn paint(&mut self, page: &Page, gpu: &GpuContext) -> Frame;
}

/// The second window.
pub struct Aside<'a, Page> {
    /// The title of the window.
    pub title: String,
    /// What draws it.
    pub painter: Box<dyn Painter<Page> + 'a>,
}

/// What the bar shows.
#[derive(Clone, Copy)]
pub struct Progress<'a> {
    /// Where it is.
    pub playback: &'a Playback,
    /// The frames where a slide starts.
    pub slides: &'a [usize],
}

/// How the pictures are drawn and saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// Samples per pixel.
    pub msaa: u32,
    /// The file for those that are saved, without the number that each one adds.
    pub image: PathBuf,
    /// The screen that the window fills at first. The first one is the 1. Without it, it is a
    /// window where the system puts it.
    pub screen: Option<usize>,
}

/// Opens a window with `show`, a [`Show`] of `timeline`, until it is closed. If there is another
/// screen, it opens the second window too, or if the window that this one replaces had it.
/// [`Act::Aside`] opens it and closes it.
pub fn run<S: Show>(
    timeline: &Timeline,
    look: Look,
    show: S,
    aside: Option<Aside<'_, S::Page>>,
    link: Option<Link>,
) -> Result<(), PlayerError> {
    window::run(timeline, look, show, aside, link)
}
