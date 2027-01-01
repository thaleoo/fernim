//! Sounds in a scene: [`SceneAudioExt`], [`Playing`] and [`AddSound`].

use crate::sound::Sound;
use crate::spectrum::{self, Loudest};
use fernim_core::anim::Animation;
use fernim_core::scene::{Recorder, Scene};
use fernim_core::sound::{Audible, SAMPLE_RATE, Spoken};
use std::sync::{Arc, OnceLock};

/// A sound that is in a scene, to know when it is heard and how loud it is at each moment.
///
/// The times that it takes and gives are those of the scene.
#[derive(Clone, Debug)]
pub struct Playing {
    sound: Sound,
    start: f64,
    loudest: Arc<OnceLock<Loudest>>,
}

impl Playing {
    fn new(sound: Sound, added: f64) -> Self {
        Self {
            start: added + sound.delay_seconds(),
            sound,
            loudest: Arc::default(),
        }
    }

    /// When it starts to be heard.
    pub fn start(&self) -> f32 {
        self.start as f32
    }

    /// When it ends.
    pub fn end(&self) -> f32 {
        (self.start + f64::from(self.sound.duration())) as f32
    }

    fn loudest(&self) -> &Loudest {
        self.loudest.get_or_init(|| Loudest::of(&self.sound))
    }

    fn sample(&self, time: f32) -> i64 {
        ((f64::from(time) - self.start) * f64::from(SAMPLE_RATE)).round() as i64
    }

    /// How loud it is at `time`, from `0.0`, silence, to `1.0`, its loudest moment.
    ///
    /// ```
    /// use fernim_audio::{SceneAudioExt, Sound};
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// let bell = sc.add_sound(Sound::ding());
    /// // a circle that is larger the louder it is
    /// sc.add(Redraw(move |cx| Circle(1.0 + bell.level(cx.t()))));
    /// sc.wait(2.0);
    /// ```
    ///
    /// It is that of the 43 ms around that moment.
    pub fn level(&self, time: f32) -> f32 {
        self.loudest().level(&self.sound, self.sample(time))
    }

    /// How loud each one of `n` bands of frequencies is at `time`, from the lowest one to the highest
    /// one: from `0.0` to `1.0`, for the loudest band of all the sound.
    ///
    /// They go from 50 to 14 000 hertz, each one as many octaves as the others, and what is between
    /// is in decibels, as it is heard.
    pub fn bands(&self, time: f32, n: usize) -> Vec<f32> {
        self.loudest().bands(&self.sound, self.sample(time), n)
    }

    /// When each phrase of a voice starts: after each silence of a quarter of a second or more.
    pub fn phrases(&self) -> Vec<f32> {
        let phrases = spectrum::phrases(&self.sound, 0.25);
        phrases.iter().map(|p| (self.start + p.0) as f32).collect()
    }

    /// The lines of what the sound [`says`](Sound::says), and when.
    pub fn spoken(&self) -> Vec<Spoken> {
        let added = self.start - self.sound.delay_seconds();
        let mut lines = self.sound.spoken();
        for line in &mut lines {
            line.from += added;
            line.to += added;
        }
        lines
    }
}

/// What a scene does with sounds.
pub trait SceneAudioExt {
    /// Makes `sound` be heard from the cursor on. The cursor stays where it is: what is played next
    /// goes along with it.
    ///
    /// ```
    /// use fernim_audio::{SceneAudioExt, Sound};
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.add_sound(Sound::pop());
    /// sc.play(GrowFromCenter(Circle(1.0)));
    /// assert_eq!(sc.time(), 1.0);
    /// ```
    ///
    /// A sound that goes on after the end of the scene is cut there. A GIF has no sound.
    #[track_caller]
    fn add_sound(&mut self, sound: Sound) -> Playing;

    /// Makes a voice be heard while `play` does what it tells, and waits for its end if that takes
    /// less.
    ///
    /// ```
    /// use fernim_audio::{SceneAudioExt, Sound};
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// # let voice = Sound::note(200.0, 3.0);
    /// // let voice = Sound::open("circle.wav")?;
    /// sc.narrate(voice.says("This is a circle, and it moves."), |sc, voice| {
    ///     let circle = Circle(1.0).on(sc);
    ///     sc.play(Create(circle));
    ///     // what is left of the voice
    ///     let left = voice.end() - sc.time();
    ///     sc.play(circle.anim().shift(UP).duration(left));
    /// });
    /// assert_eq!(sc.time(), 3.0);
    /// ```
    #[track_caller]
    fn narrate(&mut self, voice: Sound, play: impl FnOnce(&mut Scene, &Playing)) -> Playing;

    /// Waits until a moment of the scene, such as the [`end`](Playing::end) of a sound or the start
    /// of one of its [`phrases`](Playing::phrases). It does nothing if that has passed.
    #[track_caller]
    fn wait_until(&mut self, time: f32);
}

impl SceneAudioExt for Scene {
    fn add_sound(&mut self, sound: Sound) -> Playing {
        let playing = Playing::new(sound.clone(), f64::from(self.time()));
        self.add_audible(Arc::new(sound));
        playing
    }

    fn narrate(&mut self, voice: Sound, play: impl FnOnce(&mut Scene, &Playing)) -> Playing {
        let voice = self.add_sound(voice);
        play(self, &voice);
        self.wait_until(voice.end());
        voice
    }

    fn wait_until(&mut self, time: f32) {
        let left = time - self.time();
        if left > 0.0 {
            self.wait(left);
        }
    }
}

/// Makes a sound be heard when its turn comes in a
/// [`Succession`](struct@fernim_core::anim::Succession) or a
/// [`LaggedStart`](struct@fernim_core::anim::LaggedStart), or along with others.
///
/// ```
/// use fernim_audio::{AddSound, Sound};
/// use fernim_core::prelude::*;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// let [a, b] = [LEFT, RIGHT].map(|p| Dot(p).on(&mut sc));
/// sc.play(Succession((
///     GrowFromCenter(a),
///     (AddSound(Sound::pop()), GrowFromCenter(b)),
/// )));
/// assert_eq!(sc.time(), 2.0);
/// ```
///
/// It takes no time. Something that stretches the animations moves the sound to its place, but it
/// does not make it last more or less.
#[must_use = "it does nothing until it is played"]
#[derive(Clone, Debug)]
pub struct AddSound {
    pub(crate) sound: Sound,
}

impl AddSound {
    /// Makes `sound` be heard.
    pub fn new(sound: Sound) -> Self {
        Self { sound }
    }
}

/// Short for [`AddSound::new`].
#[allow(non_snake_case)]
#[must_use = "it does nothing until it is played"]
pub fn AddSound(sound: Sound) -> AddSound {
    AddSound::new(sound)
}

impl Animation for AddSound {
    fn duration(&self) -> f32 {
        0.0
    }

    fn record(self: Box<Self>, rec: &mut Recorder) {
        rec.add_audible(Arc::new(self.sound), 0.0);
    }

    #[cfg(feature = "files")]
    fn written(&self) -> fernim_core::file::Written {
        fernim_core::file::written(self)
    }
}
