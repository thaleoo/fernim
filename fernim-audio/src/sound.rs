//! [`Sound`]: samples, and how they are heard.

use crate::error::AudioError;
use crate::{spectrum, spoken};
#[cfg(feature = "files")]
use fernim_core::file::FilePath;
use fernim_core::sound::{Audible, SAMPLE_RATE, Spoken};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// Something to hear: a file, a function or one of the [short ones](Self#short-ones).
///
/// ```no_run
/// use fernim_audio::{Sound, SceneAudioExt};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let music = Sound::open("music.mp3")?.volume(0.4).fade_in(1.0).lasting(20.0).fade_out(2.0);
/// sc.add_sound(music); // from this moment on, without waiting for it
/// sc.play(Create(Circle(1.0)));
/// # Ok::<(), fernim_audio::AudioError>(())
/// ```
///
/// Copies share the samples, so a sound can be used many times.
///
/// What it does goes in this order, whatever the order in which it is said: the part from
/// [`from`](Self::from) that is [`lasting`](Self::lasting) some seconds, its
/// [`speed`](Self::speed), the fades at its ends, the [`volume`](Self::volume), and the
/// [`delay`](Self::delay). The seconds of the part are those of the sound at its own speed, and the
/// rest those of the scene.
#[derive(Clone)]
pub struct Sound {
    samples: Arc<Vec<[f32; 2]>>,
    pub(crate) volume: f32,
    pub(crate) from: f64,
    pub(crate) lasting: Option<f64>,
    pub(crate) speed: f64,
    pub(crate) fade_in: f64,
    pub(crate) fade_out: f64,
    pub(crate) delay: f64,
    says: Option<Arc<str>>,
    /// Where the samples come from, for what is saved.
    pub(crate) source: Source,
}

/// What made some samples.
#[cfg_attr(not(feature = "files"), allow(dead_code))] // only a file asks for it
#[derive(Clone)]
pub(crate) enum Source {
    /// A function, or whoever had them.
    Code,
    /// The file that was opened.
    File(FilePath),
    /// One of the short ones, by its name.
    Short(&'static str),
    /// A note of this frequency that lasts this long.
    Note(f32, f32),
}

impl fmt::Debug for Sound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sound")
            .field("duration", &self.duration())
            .field("volume", &self.volume)
            .field("delay", &self.delay)
            .field("says", &self.says)
            .finish_non_exhaustive()
    }
}

/// What a function for [`Sound::from_fn`] can give for each moment: a number, or two for the left
/// and the right.
pub trait Heard {
    /// The left and the right.
    fn sides(self) -> [f32; 2];
}

impl Heard for f32 {
    fn sides(self) -> [f32; 2] {
        [self; 2]
    }
}

impl Heard for [f32; 2] {
    fn sides(self) -> [f32; 2] {
        self
    }
}

impl Heard for (f32, f32) {
    fn sides(self) -> [f32; 2] {
        self.into()
    }
}

#[track_caller]
fn seconds(value: f32, what: &str) -> f64 {
    assert!(
        value.is_finite() && value >= 0.0,
        "fernim: {what} of a sound has to be a number of seconds, 0 or more, got {value}"
    );
    f64::from(value)
}

impl Sound {
    /// Reads a file with sound, of any kind that `ffmpeg` knows: MP3, WAV, OGG, or a video, of which
    /// it takes the sound.
    ///
    /// All of it goes to memory: 23 MB for each minute.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AudioError> {
        Self::of_file(FilePath::new(path.as_ref()))
    }

    pub(crate) fn of_file(path: FilePath) -> Result<Self, AudioError> {
        let mut sound = Self::of(crate::decode::samples(path.real(), None)?);
        sound.source = Source::File(path);
        Ok(sound)
    }

    /// `lasting` seconds of a file from the second `from` on, and nothing of the rest: for the
    /// sound of a video, which starts with its picture.
    #[doc(hidden)]
    pub fn open_part(path: impl AsRef<Path>, from: f64, lasting: f64) -> Result<Self, AudioError> {
        crate::decode::samples(path.as_ref(), Some((from, lasting))).map(Self::of)
    }

    /// `seconds` of the wave that `f` gives for each moment, from -1 to 1: the same for both ears,
    /// or `(left, right)`.
    ///
    /// ```
    /// use fernim_audio::Sound;
    /// use std::f32::consts::TAU;
    ///
    /// let note = Sound::from_fn(1.0, |t| 0.3 * (TAU * 440.0 * t).sin() * (-4.0 * t).exp());
    /// assert_eq!(note.duration(), 1.0);
    /// ```
    ///
    /// `f` is called at once, 48 000 times for each second.
    ///
    /// # Panics
    ///
    /// If `seconds` is negative or not finite.
    #[track_caller]
    pub fn from_fn<H: Heard>(seconds: f32, mut f: impl FnMut(f32) -> H) -> Self {
        let n = (self::seconds(seconds, "the length") * f64::from(SAMPLE_RATE)).round() as usize;
        let at = |i: usize| (i as f64 / f64::from(SAMPLE_RATE)) as f32;
        let samples: Vec<[f32; 2]> = (0..n).map(|i| f(at(i)).sides()).collect();
        Self::from_samples(samples)
    }

    /// The left and the right of each moment, from -1 to 1, 48 000 for each second.
    pub fn from_samples(samples: Vec<[f32; 2]>) -> Self {
        Self::of(Arc::new(samples))
    }

    fn of(samples: Arc<Vec<[f32; 2]>>) -> Self {
        Self {
            samples,
            volume: 1.0,
            from: 0.0,
            lasting: None,
            speed: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            delay: 0.0,
            says: None,
            source: Source::Code,
        }
    }

    /// Sets how loud it is (default `1.0`): `0.5` is half of the wave, 6 dB less.
    ///
    /// # Panics
    ///
    /// If it is negative or not finite.
    #[track_caller]
    pub fn volume(mut self, volume: f32) -> Self {
        assert!(
            volume.is_finite() && volume >= 0.0,
            "fernim: the volume of a sound has to be 0 or more, got {volume}"
        );
        self.volume = volume;
        self
    }

    /// Leaves out the first `seconds` (default `0.0`).
    ///
    /// # Panics
    ///
    /// If it is negative or not finite, as the other times.
    #[track_caller]
    pub fn from(mut self, seconds: f32) -> Self {
        self.from = self::seconds(seconds, "the start");
        self
    }

    /// Takes only `seconds` of it, or up to its end if there are fewer (default: all).
    #[track_caller]
    pub fn lasting(mut self, seconds: f32) -> Self {
        self.lasting = Some(self::seconds(seconds, "the length"));
        self
    }

    /// Plays it faster and higher, or slower and lower, as a tape (default `1.0`): at `2.0` it takes
    /// half of the time and sounds an octave higher.
    ///
    /// # Panics
    ///
    /// If it is not positive and finite.
    #[track_caller]
    pub fn speed(mut self, speed: f32) -> Self {
        assert!(
            speed.is_finite() && speed > 0.0,
            "fernim: the speed of a sound has to be positive, got {speed}"
        );
        self.speed = f64::from(speed);
        self
    }

    /// Makes it start from silence, in `seconds` (default `0.0`).
    #[track_caller]
    pub fn fade_in(mut self, seconds: f32) -> Self {
        self.fade_in = self::seconds(seconds, "the fade");
        self
    }

    /// Makes it end in silence, in the last `seconds` (default `0.0`).
    #[track_caller]
    pub fn fade_out(mut self, seconds: f32) -> Self {
        self.fade_out = self::seconds(seconds, "the fade");
        self
    }

    /// Makes it wait `seconds` before it starts (default `0.0`).
    #[track_caller]
    pub fn delay(mut self, seconds: f32) -> Self {
        self.delay = self::seconds(seconds, "the delay");
        self
    }

    /// Says what is heard in a voice, for the subtitles. A long text is divided in lines, and a line
    /// of it is one of the subtitles unless it is too long. If there are as many as
    /// [`phrases`](crate::Playing::phrases), each one goes with its phrase, and if not each one takes
    /// a part of the voice by its number of letters.
    ///
    /// The command line writes them in an `.srt` file next to the video.
    pub fn says(mut self, words: impl Into<String>) -> Self {
        self.says = Some(words.into().into());
        self
    }

    /// How long it sounds, in seconds, without the delay.
    pub fn duration(&self) -> f32 {
        (self.length() as f64 / f64::from(SAMPLE_RATE)) as f32
    }

    pub(crate) fn words(&self) -> Option<&str> {
        self.says.as_deref()
    }

    pub(crate) fn delay_seconds(&self) -> f64 {
        self.delay
    }

    /// The samples of the file that sound, by their numbers.
    fn part(&self) -> (f64, f64) {
        let rate = f64::from(SAMPLE_RATE);
        let all = self.samples.len() as f64;
        let first = (self.from * rate).round().min(all);
        let last = self
            .lasting
            .map_or(all, |s| (first + (s * rate).round()).min(all));
        (first, last)
    }

    /// How many samples it has as it is heard.
    pub(crate) fn length(&self) -> u64 {
        let (first, last) = self.part();
        ((last - first) / self.speed).round() as u64
    }

    /// Calls `f` with each sample that is heard from number `first` on, without the delay, and its
    /// place, until `count` of them.
    pub(crate) fn each(&self, first: u64, count: usize, mut f: impl FnMut(usize, [f32; 2])) {
        let (start, _) = self.part();
        let length = self.length();
        let rate = f64::from(SAMPLE_RATE);
        let fades = [self.fade_in, self.fade_out].map(|s| s * rate);
        let (all, last) = (&self.samples, self.samples.len().saturating_sub(1));
        for (i, n) in (first..length).take(count).enumerate() {
            let sample = if self.speed == 1.0 {
                all[(start as usize + n as usize).min(last)]
            } else {
                let at = start + n as f64 * self.speed;
                let (a, part) = (at as usize, at.fract() as f32);
                let (a, b) = (all[a.min(last)], all[(a + 1).min(last)]);
                [0, 1].map(|side| a[side] + (b[side] - a[side]) * part)
            };
            // half a sample, so that a fade has no sample that is whole or nothing twice
            let sides = [n as f64 + 0.5, (length - n) as f64 - 0.5];
            let mut gain = self.volume;
            for (far, fade) in sides.into_iter().zip(fades) {
                if far < fade {
                    gain *= (far / fade) as f32;
                }
            }
            f(i, sample.map(|x| x * gain));
        }
    }
}

/// Where a file is. With the feature `files` it is that of the core, which knows the folder of the
/// scene that is opened.
#[cfg(not(feature = "files"))]
#[derive(Clone)]
pub(crate) struct FilePath(std::path::PathBuf);

#[cfg(not(feature = "files"))]
impl FilePath {
    fn new(path: &Path) -> Self {
        Self(path.into())
    }
    fn real(&self) -> &Path {
        &self.0
    }
}

impl Audible for Sound {
    fn spoken(&self) -> Vec<Spoken> {
        let Some(words) = self.words() else {
            return Vec::new();
        };
        let mut lines = spoken::lines(words, &spectrum::phrases(self, 0.25));
        for line in &mut lines {
            line.from += self.delay;
            line.to += self.delay;
        }
        lines
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> fernim_core::file::Written {
        crate::saved::write(self)
    }

    fn duration(&self) -> f64 {
        self.delay + self.length() as f64 / f64::from(SAMPLE_RATE)
    }

    fn add_to(&self, first: u64, out: &mut [[f32; 2]]) {
        let delay = (self.delay * f64::from(SAMPLE_RATE)).round() as u64;
        let skipped = delay.saturating_sub(first);
        if skipped >= out.len() as u64 {
            return;
        }
        let out = &mut out[skipped as usize..];
        self.each(
            first.saturating_sub(delay),
            out.len(),
            |i, [left, right]| {
                out[i][0] += left;
                out[i][1] += right;
            },
        );
    }
}
