//! What a scene sounds like: [`Cue`]s with something [`Audible`], and what is [`Spoken`]. The sounds themselves are in the crate `fernim-audio`.

use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;

/// Samples per second of every sound.
pub const SAMPLE_RATE: u32 = 48_000;

/// Something that can be heard in a scene.
///
/// Implement it for a sound of your own that is not in samples, and give it to
/// [`Scene::add_audible`](crate::scene::Scene::add_audible).
pub trait Audible: Send + Sync {
    /// How long it is, in seconds.
    fn duration(&self) -> f64;

    /// Adds to `out` what sounds from the sample `first` of this sound on, at [`SAMPLE_RATE`]:
    /// pairs with the left and the right, from -1 to 1. After its end it adds nothing.
    ///
    /// It is called for any piece and in any order, and more than once for the same one.
    fn add_to(&self, first: u64, out: &mut [[f32; 2]]);

    /// What is said in it, in seconds from its start. A scene that has it notes this for its
    /// subtitles. By default there is nothing.
    fn spoken(&self) -> Vec<Spoken> {
        Vec::new()
    }

    /// How it is written in a [file](crate::file): its name and its parameters.
    ///
    /// By default it is not known, and the file does not have it.
    #[cfg(feature = "files")]
    #[doc(hidden)]
    fn saved(&self) -> crate::file::Written {
        Err(crate::file::NotSaved::new(
            "it is of a type that does not say how it is made",
        ))
    }
}

/// Something that sounds from a moment of the scene on.
#[derive(Clone)]
pub struct Cue {
    /// When it starts, in seconds.
    pub start: f64,
    /// What sounds.
    pub sound: Arc<dyn Audible>,
}

impl fmt::Debug for Cue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cue")
            .field("start", &self.start)
            .field("duration", &self.sound.duration())
            .finish()
    }
}

/// What is said during a part of the scene.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "files", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "files", serde(deny_unknown_fields))]
pub struct Spoken {
    /// When it appears, in seconds.
    pub from: f64,
    /// When it goes away, in seconds.
    pub to: f64,
    /// The words.
    pub text: String,
}

/// All that is heard in a scene, and what is said in it: that of
/// [`Timeline::soundtrack`](crate::timeline::Timeline::soundtrack).
#[derive(Clone, Debug, Default)]
pub struct Soundtrack {
    cues: Vec<Cue>,
    spoken: Vec<Spoken>,
    /// The number of samples of the scene.
    length: u64,
}

impl Soundtrack {
    pub(crate) fn new(cues: Vec<Cue>, mut spoken: Vec<Spoken>, duration: f64) -> Self {
        spoken.retain(|c| c.from < duration);
        for line in &mut spoken {
            line.to = line.to.min(duration);
        }
        spoken.sort_by(|a, b| a.from.total_cmp(&b.from));
        Self {
            cues,
            spoken,
            length: sample_at(duration),
        }
    }

    /// The sounds, in the order in which they were added.
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    /// What is said, in order.
    pub fn spoken(&self) -> &[Spoken] {
        &self.spoken
    }

    /// How many samples it has, at [`SAMPLE_RATE`]: those of the whole scene, also if nothing is
    /// heard.
    pub fn length(&self) -> u64 {
        self.length
    }

    /// Leaves in `out` what is heard from the sample `first` on: pairs with the left and the right,
    /// from -1 to 1. After the end of the scene there is silence.
    ///
    /// The sounds are added up. If that is too loud, the wave is bent to fit, and not cut.
    pub fn mix(&self, first: u64, out: &mut [[f32; 2]]) {
        let left = self.length.saturating_sub(first).min(out.len() as u64);
        let (out, after) = out.split_at_mut(left as usize);
        mix(&self.cues, first, out);
        after.fill([0.0; 2]);
    }

    /// Writes a `.wav` with what is heard from the sample `first` to the sample `end`, which may be
    /// after the end of the scene.
    ///
    /// ```no_run
    /// use fernim_core::prelude::*;
    ///
    /// let mut sc = Scene::new(SceneConfig::default());
    /// sc.wait(3.0);
    /// let timeline = sc.finish();
    /// let track = timeline.soundtrack();
    /// track.write_wav(0, track.length(), std::fs::File::create("sound.wav")?)?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn write_wav(&self, first: u64, end: u64, out: impl Write) -> io::Result<()> {
        const BLOCK: usize = 2048;
        const PAIR: u32 = 8; // two numbers of 4 bytes
        let mut out = io::BufWriter::new(out);
        let bytes = end.saturating_sub(first).saturating_mul(u64::from(PAIR));
        // what does not fit is over 3 hours, and then it is read up to the end of the file
        let size = |extra: u64| {
            u32::try_from(bytes + extra)
                .unwrap_or(u32::MAX)
                .to_le_bytes()
        };
        out.write_all(b"RIFF")?;
        out.write_all(&size(50))?;
        out.write_all(b"WAVEfmt \x12\0\0\0\x03\0\x02\0")?; // numbers with decimals, 2 sides
        out.write_all(&SAMPLE_RATE.to_le_bytes())?;
        out.write_all(&(SAMPLE_RATE * PAIR).to_le_bytes())?;
        out.write_all(b"\x08\0\x20\0\0\0fact\x04\0\0\0")?;
        out.write_all(&u32::try_from(bytes / 8).unwrap_or(u32::MAX).to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&size(0))?;
        let mut samples = [[0.0; 2]; BLOCK];
        for first in (first..end).step_by(BLOCK) {
            let block = &mut samples[..(end - first).min(BLOCK as u64) as usize];
            self.mix(first, block);
            for sample in block.iter().flatten() {
                out.write_all(&sample.to_le_bytes())?;
            }
        }
        out.flush()
    }

    /// What is said as an `.srt` file, which players and web pages read.
    pub fn srt(&self) -> String {
        let time = |seconds: f64| {
            let ms = (seconds * 1000.0).round() as u64;
            let (s, ms) = (ms / 1000, ms % 1000);
            format!("{:02}:{:02}:{:02},{ms:03}", s / 3600, s / 60 % 60, s % 60)
        };
        let mut out = String::new();
        for (i, c) in self.spoken.iter().enumerate() {
            let (from, to) = (time(c.from), time(c.to));
            out += &format!("{}\n{from} --> {to}\n{}\n\n", i + 1, c.text);
        }
        out
    }
}

/// A sound that ends before its time, in the last thousandths little by little: a wave that is cut
/// clicks.
pub(crate) struct CutShort {
    sound: Arc<dyn Audible>,
    /// How many samples are left of it.
    length: u64,
}

impl CutShort {
    /// The first `seconds` of `sound`.
    pub(crate) fn new(sound: Arc<dyn Audible>, seconds: f64) -> Self {
        let length = sample_at(seconds);
        Self { sound, length }
    }

    /// How many samples the fade has.
    const FADE: u64 = SAMPLE_RATE as u64 / 200;
}

impl Audible for CutShort {
    fn duration(&self) -> f64 {
        let own = self.length as f64 / f64::from(SAMPLE_RATE);
        self.sound.duration().min(own)
    }

    fn add_to(&self, first: u64, out: &mut [[f32; 2]]) {
        let samples = |until: u64| until.saturating_sub(first).min(out.len() as u64) as usize;
        let whole = samples(self.length.saturating_sub(Self::FADE));
        let left = samples(self.length);
        let (whole, fading) = out[..left].split_at_mut(whole);
        self.sound.add_to(first, whole);
        let first = first + whole.len() as u64;
        let mut own = vec![[0.0; 2]; fading.len()];
        self.sound.add_to(first, &mut own);
        for ((n, out), own) in (first..).zip(fading).zip(own) {
            let gain = (self.length - n) as f32 / Self::FADE as f32;
            out[0] += own[0] * gain;
            out[1] += own[1] * gain;
        }
    }

    fn spoken(&self) -> Vec<Spoken> {
        self.sound.spoken()
    }
}

/// The sample that is `seconds` after the start.
pub(crate) fn sample_at(seconds: f64) -> u64 {
    (seconds.max(0.0) * f64::from(SAMPLE_RATE)).round() as u64
}

/// Leaves in `out` what sounds of `cues` from the sample `first` of the scene on.
pub(crate) fn mix(cues: &[Cue], first: u64, out: &mut [[f32; 2]]) {
    out.fill([0.0; 2]);
    for cue in cues {
        let start = sample_at(cue.start);
        let skipped = start.saturating_sub(first);
        if skipped < out.len() as u64 {
            let out = &mut out[skipped as usize..];
            cue.sound.add_to(first.saturating_sub(start), out);
        }
    }
    for sample in out.iter_mut().flatten() {
        *sample = soften(*sample);
    }
}

/// Above this, [`soften`] bends the wave.
const LOUD: f32 = 0.8;

/// Several sounds at once can be louder than what fits in a file. What is up to [`LOUD`] is left as it
/// is, and the rest is bent so that it never gets to 1, instead of being cut.
fn soften(x: f32) -> f32 {
    let over = x.abs() - LOUD;
    if over > 0.0 {
        let room = 1.0 - LOUD;
        (LOUD + room * (over / room).tanh()).copysign(x)
    } else if x.is_nan() {
        0.0
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its own number of sample, in thousandths, for 100 samples.
    struct Ramp;

    impl Audible for Ramp {
        fn duration(&self) -> f64 {
            100.0 / f64::from(SAMPLE_RATE)
        }

        fn add_to(&self, first: u64, out: &mut [[f32; 2]]) {
            for (i, pair) in (first..100).zip(out) {
                pair[0] += i as f32 * 1e-3;
                pair[1] -= i as f32 * 1e-3;
            }
        }
    }

    fn at_sample(n: u64) -> Cue {
        Cue {
            start: n as f64 / f64::from(SAMPLE_RATE),
            sound: Arc::new(Ramp),
        }
    }

    #[test]
    fn pieces_are_the_same_as_the_whole() {
        let cues = [at_sample(10), at_sample(50)];
        let mut whole = [[0.0; 2]; 200];
        mix(&cues, 0, &mut whole);
        assert_eq!(whole[9], [0.0; 2]);
        assert_eq!(whole[60], [0.050 + 0.010, -0.050 - 0.010]);
        assert_eq!(whole[150], [0.0; 2]);
        for size in [1, 7, 64] {
            let mut pieces = Vec::new();
            for first in (0..200).step_by(size) {
                let mut piece = vec![[9.0; 2]; size];
                mix(&cues, first as u64, &mut piece);
                pieces.extend(piece);
            }
            assert_eq!(pieces[..200], whole);
        }
    }

    #[test]
    fn a_sound_cut_short_fades() {
        struct Flat;
        impl Audible for Flat {
            fn duration(&self) -> f64 {
                1.0
            }
            fn add_to(&self, _: u64, out: &mut [[f32; 2]]) {
                out.iter_mut().for_each(|x| *x = [x[0] + 0.5; 2]);
            }
        }
        let cut = CutShort::new(Arc::new(Flat), 1000.0 / f64::from(SAMPLE_RATE));
        let mut whole = [[0.0; 2]; 1200];
        cut.add_to(0, &mut whole);
        assert!(whole[..760].iter().all(|x| x[0] == 0.5));
        assert!(whole[761..1000].is_sorted_by(|a, b| a[0] > b[0]));
        assert!(whole[1000..].iter().all(|x| x[0] == 0.0));
        let mut pieces = Vec::new();
        for first in (0..1200).step_by(100) {
            let mut piece = [[0.0; 2]; 100];
            cut.add_to(first, &mut piece);
            pieces.extend(piece);
        }
        assert_eq!(pieces, whole);
        assert!((cut.duration() - 1000.0 / 48_000.0).abs() < 1e-9);
    }

    #[test]
    fn a_track_ends_with_its_scene() {
        let second = f64::from(SAMPLE_RATE);
        let track = Soundtrack::new(vec![at_sample(0)], Vec::new(), 40.0 / second);
        let mut out = [[9.0; 2]; 60];
        track.mix(10, &mut out);
        assert!((out[0][0] - 0.010).abs() < 1e-6 && (out[29][0] - 0.039).abs() < 1e-6);
        assert!(out[30..].iter().all(|x| *x == [0.0; 2]));
        track.mix(100, &mut out);
        assert!(out.iter().all(|x| *x == [0.0; 2]));
    }

    #[test]
    fn a_wav_has_its_header_and_its_samples() {
        let track = Soundtrack::new(vec![at_sample(0)], Vec::new(), 1.0);
        let mut file = Vec::new();
        track.write_wav(10, 5010, &mut file).unwrap();
        assert_eq!(file.len(), 58 + 5000 * 8);
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!(number(4) as usize, file.len() - 8);
        assert_eq!((number(24), number(28)), (48_000, 384_000));
        assert_eq!((number(46), number(54)), (5000, 40_000));
        let first = [58, 62].map(|at| f32::from_bits(number(at)));
        assert!((first[0] - 0.010).abs() < 1e-6 && first[1] == -first[0]);
    }

    #[test]
    fn captions_as_a_file() {
        let line = |from, to, text: &str| Spoken {
            from,
            to,
            text: text.into(),
        };
        let spoken = vec![
            line(3661.5, 3700.0, "and the end"),
            line(0.25, 2.0, "the start"),
            line(4000.0, 4001.0, "too late"),
        ];
        let track = Soundtrack::new(Vec::new(), spoken, 3662.0);
        assert_eq!(
            track.srt(),
            "1\n00:00:00,250 --> 00:00:02,000\nthe start\n\n\
             2\n01:01:01,500 --> 01:01:02,000\nand the end\n\n"
        );
    }

    #[test]
    fn what_is_too_loud_is_bent() {
        assert_eq!([0.0, 0.5, -0.8].map(soften), [0.0, 0.5, -0.8]);
        let mut last = 0.8;
        for i in 1..=10 {
            let x = soften(0.8 + 0.05 * i as f32);
            assert!(x > last && x < 1.0);
            assert_eq!(soften(-0.8 - 0.05 * i as f32), -x);
            last = x;
        }
        assert!(soften(50.0) <= 1.0 && soften(f32::NAN) == 0.0);
    }
}
