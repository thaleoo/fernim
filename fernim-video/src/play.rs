//! What a video in a scene does: [`VideoHandleExt`].

use crate::item::Video;
use fernim_audio::Sound;
use fernim_core::anim::Animation;
use fernim_core::scene::{Recorder, Scene};
use fernim_core::sound::{Audible, SAMPLE_RATE};
use fernim_core::timeline::Handle;
use std::sync::Arc;

/// What a [`Video`](struct@Video) in a scene can do.
///
/// Its frames and its sound go on by themselves, so it can move, turn or fade meanwhile:
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_video::{Video, VideoHandleExt};
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let clip = Video("experiment.mp4").height(6.0).on(&mut sc);
/// sc.play((clip.start(), FadeIn(clip)));
/// sc.play(clip.anim().scale(0.5).to_edge(UL, 0.4));
/// sc.play(Create(Circle(1.0)));
/// sc.play((clip.stop(), FadeOut(clip)));
/// ```
pub trait VideoHandleExt: Sized {
    /// Shows it from where it is to its end, or from its start if it is at its end. One that is
    /// hidden appears.
    ///
    /// One that is [looped](crate::VideoItem::looped) stops when it gets to its end, unless there is
    /// a [`duration`](PlayVideo::duration).
    fn play(self) -> PlayVideo;

    /// Makes it go on by itself, from where it is, through all that is played and waited for next.
    /// It takes no time.
    ///
    /// It goes on until its end, or without one if it is [looped](crate::VideoItem::looped). An
    /// item that is hidden or [removed](Scene::remove) is still heard: use [`stop`](Self::stop).
    fn start(self) -> StartVideo;

    /// Leaves it at the frame that is seen, without sound. It takes no time.
    fn stop(self) -> StopVideo;
}

impl VideoHandleExt for Handle<Video> {
    fn play(self) -> PlayVideo {
        PlayVideo {
            item: self,
            from: None,
            duration: None,
            natural: 0.0,
        }
    }

    fn start(self) -> StartVideo {
        StartVideo {
            item: self,
            from: None,
        }
    }

    fn stop(self) -> StopVideo {
        StopVideo { item: self }
    }
}

/// Shows a video and waits for it: [`VideoHandleExt::play`].
#[must_use = "it does nothing until it is played"]
#[derive(Clone, Debug)]
pub struct PlayVideo {
    pub(crate) item: Handle<Video>,
    pub(crate) from: Option<f32>,
    pub(crate) duration: Option<f32>,
    /// What it lasts if it is not told.
    natural: f32,
}

/// Makes a video go on by itself: [`VideoHandleExt::start`].
#[must_use = "it does nothing until it is played"]
#[derive(Clone, Debug)]
pub struct StartVideo {
    pub(crate) item: Handle<Video>,
    pub(crate) from: Option<f32>,
}

/// Stops a video that goes on by itself: [`VideoHandleExt::stop`].
#[must_use = "it does nothing until it is played"]
#[derive(Clone, Debug)]
pub struct StopVideo {
    pub(crate) item: Handle<Video>,
}

#[track_caller]
fn check_from(seconds: f32) {
    assert!(
        seconds.is_finite() && seconds >= 0.0,
        "fernim: a video is played from a number of seconds, 0 or more, got {seconds}"
    );
}

impl PlayVideo {
    /// Goes first to the second `from` of the part that is seen, at its own speed.
    ///
    /// # Panics
    ///
    /// If it is negative or not finite.
    #[track_caller]
    pub fn from(mut self, from: f32) -> Self {
        check_from(from);
        self.from = Some(from);
        self
    }

    /// Sets how long it is played, in seconds of the scene (default: up to its end). It does not go
    /// faster or slower: after its end it stays at its last frame, unless it is
    /// [looped](crate::VideoItem::looped).
    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = Some(seconds);
        self
    }
}

impl StartVideo {
    /// Goes first to the second `from` of the part that is seen, at its own speed.
    ///
    /// # Panics
    ///
    /// If it is negative or not finite.
    #[track_caller]
    pub fn from(mut self, from: f32) -> Self {
        check_from(from);
        self.from = Some(from);
        self
    }
}

/// Where a video is played from, if it is at `now` and it is told to go to `from`.
fn first(video: &Video, now: f64, from: Option<f32>) -> f64 {
    let now = from.map_or(now, f64::from);
    let at = video.of.inside(now);
    let is_over = from.is_none() && at >= video.of.length() - 1e-4;
    if is_over { 0.0 } else { at }
}

/// Makes it go on from the start of the animation, for these seconds or without an end.
fn start(rec: &mut Recorder, item: Handle<Video>, from: Option<f32>, lasts: Option<f32>) {
    let from = first(rec.state(item), rec.going_at(item, 0.0), from);
    let of = rec.state(item).of.clone();
    rec.reveal(item);
    let stop = |at| of.inside_or_end(at);
    rec.set_going(
        item,
        from,
        of.speed,
        lasts.map(|seconds| (seconds, &stop as _)),
    );
    if of.volume == 0.0 || !of.clip.info.has_sound {
        rec.silence(item, 0.0);
        return;
    }
    let sound = Sound::open_part(of.path.real(), of.from, of.length());
    let sound = sound.unwrap_or_else(|e| panic!("fernim: {e}"));
    let rate = f64::from(SAMPLE_RATE);
    let own = Own {
        sound: sound.speed(of.speed as f32).volume(of.volume),
        first: (from / of.speed * rate).round() as u64,
        round: (of.length() / of.speed * rate).round() as u64,
        looped: of.looped,
    };
    rec.add_audible_of(item, Arc::new(own), 0.0);
    if let Some(seconds) = lasts {
        rec.silence(item, seconds);
    }
}

/// The sound of a video, from some moment of it on.
struct Own {
    sound: Sound,
    /// The first sample of it that is heard.
    first: u64,
    /// How many samples it takes to go from its start to its end. The sound may have fewer.
    round: u64,
    looped: bool,
}

impl Audible for Own {
    fn duration(&self) -> f64 {
        match self.looped {
            true => f64::INFINITY,
            false => self.round.saturating_sub(self.first) as f64 / f64::from(SAMPLE_RATE),
        }
    }

    fn add_to(&self, first: u64, mut out: &mut [[f32; 2]]) {
        let mut at = self.first.saturating_add(first);
        while !out.is_empty() && self.round > 0 && (self.looped || at < self.round) {
            let place = at % self.round;
            let count = (self.round - place).min(out.len() as u64);
            let (now, after) = out.split_at_mut(count as usize);
            self.sound.add_to(place, now);
            (at, out) = (at + count, after);
        }
    }
}

impl Animation for PlayVideo {
    fn duration(&self) -> f32 {
        self.duration.unwrap_or(self.natural)
    }

    fn prepare(&mut self, scene: &mut Scene) {
        let now = scene.going_at(self.item, scene.time());
        let video = scene.get(self.item);
        let left = video.of.length() - first(video, now, self.from);
        self.natural = (left / video.of.speed) as f32;
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        let lasts = self.duration();
        start(rec, self.item, self.from, Some(lasts));
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }
}

impl Animation for StartVideo {
    fn duration(&self) -> f32 {
        0.0
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        start(rec, self.item, self.from, None);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }
}

impl Animation for StopVideo {
    fn duration(&self) -> f32 {
        0.0
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        // where it is, and not after its end
        let now = rec.going_at(self.item, 0.0);
        let now = rec.state(self.item).of.inside_or_end(now);
        rec.set_going(self.item, now, 0.0, None);
        rec.silence(self.item, 0.0);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }
}
