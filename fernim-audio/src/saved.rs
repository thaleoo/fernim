//! Sounds in the file of a scene: where each one comes from, and not its samples.

use crate::scene::AddSound;
use crate::sound::{Sound, Source};
use fernim_core::anim::Animation;
use fernim_core::file::{self, FilePath, NotSaved, Registry, SavedAnimation, Value, Written};
use fernim_core::sound::Audible;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};
use std::sync::Arc;

/// The name of a [`Sound`] in the files.
const NAME: &str = "Sound";

/// A [`Sound`] as it is in a file: one of the first three, and what is not as they have it.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct SoundData {
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<FilePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    short: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<(f32, f32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lasting: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fade_in: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fade_out: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delay: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    says: Option<String>,
}

impl SoundData {
    fn of(sound: &Sound) -> Result<Self, NotSaved> {
        let mut data = Self::default();
        match &sound.source {
            Source::Code => {
                return Err(NotSaved::new(
                    "its wave was made by code; one that is opened from a file is saved",
                ));
            }
            Source::File(path) => data.file = Some(path.clone()),
            Source::Short(name) => data.short = Some((*name).to_owned()),
            Source::Note(frequency, seconds) => data.note = Some((*frequency, *seconds)),
        }
        let unless = |value: f64, usual: f32| {
            let value = value as f32;
            (value != usual).then_some(value)
        };
        let [fade_in, fade_out] = sound.source.fades();
        Ok(Self {
            volume: unless(sound.volume.into(), 1.0),
            from: unless(sound.from, 0.0),
            lasting: sound.lasting.map(|s| s as f32),
            speed: unless(sound.speed, 1.0),
            fade_in: unless(sound.fade_in, fade_in),
            fade_out: unless(sound.fade_out, fade_out),
            delay: unless(sound.delay, 0.0),
            says: sound.words().map(str::to_owned),
            ..data
        })
    }

    fn make(self) -> Result<Sound, String> {
        let mut sound = match (self.file, self.short, self.note) {
            (Some(path), None, None) => Sound::of_file(path).map_err(|e| match &e {
                crate::AudioError::Io { source, .. } => format!("{e}: {source}"),
                _ => e.to_string(),
            })?,
            (None, Some(name), None) => {
                Sound::named(&name).ok_or_else(|| format!("there is no short one `{name}`"))?
            }
            (None, None, Some((frequency, seconds))) => Sound::note(frequency, seconds),
            _ => return Err("it needs one of `file`, `short` and `note`".into()),
        };
        // each one checks its number
        let mut then = |value: Option<f32>, step: fn(Sound, f32) -> Sound| {
            if let Some(value) = value {
                sound = step(sound.clone(), value);
            }
        };
        then(self.volume, Sound::volume);
        then(self.from, Sound::from);
        then(self.lasting, Sound::lasting);
        then(self.speed, Sound::speed);
        then(self.fade_in, Sound::fade_in);
        then(self.fade_out, Sound::fade_out);
        then(self.delay, Sound::delay);
        Ok(match self.says {
            Some(words) => sound.says(words),
            None => sound,
        })
    }
}

pub(crate) fn write(sound: &Sound) -> Written {
    Ok(file::json!({ NAME: file::value(&SoundData::of(sound)?)? }))
}

fn read(params: &Value) -> Result<Sound, String> {
    let data = SoundData::deserialize(params).map_err(|e| e.to_string())?;
    data.make()
}

impl Serialize for AddSound {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let data = SoundData::of(&self.sound);
        data.map_err(ser::Error::custom)?.serialize(s)
    }
}

impl<'de> Deserialize<'de> for AddSound {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let sound = SoundData::deserialize(d)?.make();
        sound.map(Self::new).map_err(de::Error::custom)
    }
}

impl SavedAnimation for AddSound {
    const NAME: &'static str = "AddSound";
}

/// Lets a file have sounds. `fernim::file::registry` has it done.
pub fn register(registry: &mut Registry) {
    registry.sound(NAME, |params| {
        read(params).map(|sound| Arc::new(sound) as Arc<dyn Audible>)
    });
    registry.library_animation::<AddSound>(|params| {
        read(params).map(|sound| AddSound::new(sound).boxed())
    });
}
