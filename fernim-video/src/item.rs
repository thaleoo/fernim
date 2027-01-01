//! [`VideoItem`], what a video is made from, and [`Video`](struct@Video), the item.

use crate::clip::Clip;
use crate::error::VideoError;
#[cfg(feature = "files")]
use fernim_core::file::{self, FilePath};
use fernim_core::item::{ImageItem, IntoItem, Item, Kind, Pixels, RenderList, VItem, Visual};
use fernim_core::scene::{FrameRect, Runs, Words};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// Where a file is. With the feature `files` it is that of the core, which knows the folder of the
/// scene that is opened.
#[cfg(not(feature = "files"))]
#[derive(Clone, Debug)]
pub(crate) struct FilePath(std::path::PathBuf);

#[cfg(not(feature = "files"))]
impl FilePath {
    fn new(path: &Path) -> Self {
        Self(path.into())
    }
    pub(crate) fn real(&self) -> &Path {
        &self.0
    }
}

/// A video from a file, centered at the origin, before it is an item of a scene.
///
/// As an [`ImageItem`], unless it is told otherwise one of its pixels is one of a frame of 1920 by
/// 1080, and if it does not fit in that frame, it is made smaller until it does.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_video::{VideoHandleExt, VideoItem};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// // from the second 12 to the 20, at half of its speed
/// let clip = VideoItem::open("talk.mp4")?.width(8.0).from(12.0).lasting(8.0).speed(0.5);
/// let clip = clip.volume(0.3).on(&mut sc);
/// sc.play(clip.play());
/// assert_eq!(sc.time(), 16.0);
/// # Ok::<(), fernim_video::VideoError>(())
/// ```
///
/// What is transparent in it, as in some WebM and GIF files, is transparent here. If its frames do
/// not all last the same, it is seen with as many per second as it has in the mean.
#[derive(Clone)]
#[must_use = "it does nothing until it is added to a scene"]
pub struct VideoItem {
    pub(crate) clip: Arc<Clip>,
    pub(crate) path: FilePath,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) opacity: f32,
    pub(crate) from: f64,
    pub(crate) lasting: Option<f64>,
    pub(crate) speed: f64,
    pub(crate) volume: f32,
    pub(crate) looped: bool,
    /// Which second of the part that is seen it shows, or more if it has started over.
    pub(crate) at: f64,
}

impl fmt::Debug for VideoItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoItem")
            .field("path", &self.path.real())
            .field("duration", &self.duration())
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl VideoItem {
    /// Reads the file at `path`, of any kind that `ffmpeg` knows. Both `ffmpeg` and the `ffprobe`
    /// that comes with it have to be on `PATH`.
    ///
    /// Its frames are not read yet.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, VideoError> {
        Self::of_file(FilePath::new(path.as_ref()))
    }

    pub(crate) fn of_file(path: FilePath) -> Result<Self, VideoError> {
        Ok(Self {
            clip: Clip::open(path.real())?,
            path,
            width: None,
            height: None,
            opacity: 1.0,
            from: 0.0,
            lasting: None,
            speed: 1.0,
            volume: 1.0,
            looped: false,
            at: 0.0,
        })
    }

    /// Sets the width, in units of the scene. The height keeps the proportions, unless it
    /// is set too.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets the height, in units of the scene. The width keeps the proportions, unless it
    /// is set too.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Sets the opacity, in `[0, 1]` (default `1.0`).
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Leaves out the first `seconds` of the file (default `0.0`).
    ///
    /// # Panics
    ///
    /// If it is negative or not finite, or there is nothing after it.
    #[track_caller]
    pub fn from(mut self, seconds: f32) -> Self {
        self.from = check_seconds(seconds, "the start");
        let all = self.clip.info.duration;
        assert!(
            self.from < all,
            "fernim: a video that lasts {all} s cannot start at {seconds} s"
        );
        self
    }

    /// Takes only `seconds` of the file, or up to its end if there are fewer (default: all).
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn lasting(mut self, seconds: f32) -> Self {
        let lasting = check_seconds(seconds, "the length");
        assert!(lasting > 0.0, "fernim: a video has to last more than 0 s");
        self.lasting = Some(lasting);
        self
    }

    /// Plays it faster or slower (default `1.0`): at `2.0` it takes half of the time. Its sound is
    /// then higher or lower, as that of a tape.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn speed(mut self, speed: f32) -> Self {
        assert!(
            speed.is_finite() && speed > 0.0,
            "fernim: the speed of a video has to be positive, got {speed}"
        );
        self.speed = f64::from(speed);
        self
    }

    /// Sets how loud it is (default `1.0`). With `0.0` its sound is not even read.
    ///
    /// # Panics
    ///
    /// If it is negative or not finite.
    #[track_caller]
    pub fn volume(mut self, volume: f32) -> Self {
        assert!(
            volume.is_finite() && volume >= 0.0,
            "fernim: the volume of a video has to be 0 or more, got {volume}"
        );
        self.volume = volume;
        self
    }

    /// Makes it start over each time that it gets to its end.
    pub fn looped(mut self) -> Self {
        self.looped = true;
        self
    }

    /// How long it takes to see it once, in seconds of the scene.
    pub fn duration(&self) -> f32 {
        (self.length() / self.speed) as f32
    }

    /// How many seconds of the file are seen.
    pub(crate) fn length(&self) -> f64 {
        let left = self.clip.info.duration - self.from;
        self.lasting.map_or(left, |lasting| lasting.min(left))
    }

    /// `at` as one of the seconds of the part that is seen.
    pub(crate) fn inside(&self, at: f64) -> f64 {
        let length = self.length();
        match self.looped {
            true => at.rem_euclid(length),
            false => at.clamp(0.0, length),
        }
    }

    /// As [`inside`](Self::inside), but the end of one that is looped is just before it, and not
    /// its start.
    pub(crate) fn inside_or_end(&self, at: f64) -> f64 {
        let length = self.length();
        let is_end = self.looped && at > 0.0 && (at / length - (at / length).round()).abs() < 1e-6;
        if is_end {
            length - 1e-6
        } else {
            self.inside(at)
        }
    }

    /// The number of the frame that is seen at the second `at`.
    fn number(&self, at: f64) -> u64 {
        // a time of the scene has some rounding, which must not leave it in the frame before
        const SAME: f64 = 0.05;
        let fps = self.clip.info.fps;
        let of = |seconds: f64| (seconds * fps + SAME) as u64;
        let first = of(self.from);
        let after = ((self.from + self.length()) * fps - SAME).ceil() as u64;
        of(self.from + self.inside(at)).clamp(first, after.saturating_sub(1).max(first))
    }

    pub(crate) fn draw(&self) -> Video {
        let image = ImageItem::from_pixels(self.clip.frame(self.number(self.at)));
        let image = image.opacity(self.opacity);
        let image = self.width.into_iter().fold(image, ImageItem::width);
        let image = self.height.into_iter().fold(image, ImageItem::height);
        Video {
            root: image.build(),
            at: self.at,
            of: Arc::new(self.clone()),
            is_another: false,
        }
    }
}

#[track_caller]
fn check_seconds(seconds: f32, what: &str) -> f64 {
    assert!(
        seconds.is_finite() && seconds >= 0.0,
        "fernim: {what} of a video has to be a number of seconds, 0 or more, got {seconds}"
    );
    f64::from(seconds)
}

impl IntoItem for VideoItem {
    type Item = Video;
    fn into_item(self) -> Video {
        self.draw()
    }
}

/// A video in a scene. [`VideoItem`] makes it, and its handle [plays](crate::VideoHandleExt) it.
///
/// It is an item as an [`ImageItem`] is, whose image changes: its points are its four corners, and
/// its opacity is that of its fill.
#[derive(Clone)]
pub struct Video {
    root: VItem,
    pub(crate) of: Arc<VideoItem>,
    pub(crate) at: f64,
    /// A `Transform` has put something else in its place.
    is_another: bool,
}

impl fmt::Debug for Video {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Video")
            .field("path", &self.of.path.real())
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl Item for Video {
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
}

impl Visual for Video {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<file::Description, file::NotSaved> {
        let now = VideoItem {
            at: self.at,
            ..(*self.of).clone()
        };
        file::describe_as(&now, &self.root)
    }

    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
    fn turned_into_another(&mut self) {
        self.is_another = true;
    }
    fn moving_picture(&self) -> Option<Arc<Pixels>> {
        Some(self.of.clip.frame(self.of.number(self.at)))
    }
}

impl Runs for Video {
    const WORDS: Words = Words {
        run: "play",
        runs: "plays",
        value: "moment",
        stop: "`stop()`",
        all: "`play`, `start` or `stop`",
    };
    fn read(&self) -> f64 {
        self.at
    }
    fn put(&mut self, at: f64) {
        self.at = at;
        let now = self.of.clip.frame(self.of.number(at));
        if self.is_another {
            // what is left of it, while it turns into something
            let clip = &self.of.clip;
            self.root.swap_image(&|image| clip.has(image), &now);
        } else {
            self.root.kind = Kind::Image(now);
        }
    }
    fn from_rest(_: f64) -> f64 {
        1.0
    }
}

/// The video of the file at `path`: [`VideoItem::open`], for a file that has to be there.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_video::{Video, VideoHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let clip = Video("experiment.mp4").height(5.0).on(&mut sc);
/// sc.play(clip.play());
/// ```
///
/// # Panics
///
/// If it cannot be read, with the path and the line that asks for it. To do something else then,
/// use [`VideoItem::open`].
#[allow(non_snake_case)]
#[track_caller]
pub fn Video(path: impl AsRef<Path>) -> VideoItem {
    match VideoItem::open(path) {
        Ok(video) => video,
        Err(VideoError::Io { path, source }) => {
            panic!("fernim: no video from {}: {source}", path.display())
        }
        Err(e) => panic!("fernim: {e}"),
    }
}
