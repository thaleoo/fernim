//! Videos in the file of a scene: where each one is, and not its frames.

use crate::item::{Video, VideoItem};
use crate::play::{PlayVideo, StartVideo, StopVideo, VideoHandleExt};
use fernim_core::file::{FilePath, Object, Registry, SavedAnimation};
use fernim_core::timeline::Handle;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A [`VideoItem`] as it is in a file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VideoData {
    path: FilePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<f32>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    opacity: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    from: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lasting: Option<f32>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    speed: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    volume: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    looped: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    at: f32,
}

fn one() -> f32 {
    1.0
}

fn is_one(x: &f32) -> bool {
    *x == 1.0
}

fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

impl Serialize for VideoItem {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        VideoData {
            path: self.path.clone(),
            width: self.width,
            height: self.height,
            opacity: self.opacity,
            from: self.from as f32,
            lasting: self.lasting.map(|s| s as f32),
            speed: self.speed as f32,
            volume: self.volume,
            looped: self.looped,
            at: self.at as f32,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for VideoItem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let d = VideoData::deserialize(d)?;
        let video = Self::of_file(d.path).map_err(|e| match std::error::Error::source(&e) {
            Some(source) => de::Error::custom(format!("{e}: {source}")),
            None => de::Error::custom(e),
        })?;
        // each one checks its number
        let mut video = video.from(d.from).speed(d.speed).volume(d.volume);
        if let Some(lasting) = d.lasting {
            video = video.lasting(lasting);
        }
        (video.width, video.height, video.opacity) = (d.width, d.height, d.opacity);
        (video.looped, video.at) = (d.looped, d.at.into());
        Ok(video)
    }
}

impl Object for VideoItem {
    const NAME: &'static str = "VideoItem";
    type Item = Video;
    fn draw(&self) -> Video {
        VideoItem::draw(self)
    }
}

/// A [`PlayVideo`] as it is in a file, or with less any of the others.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayData {
    item: Handle<Video>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration: Option<f32>,
}

macro_rules! saved {
    ($($name:ident: |$own:ident| $data:expr, |$read:ident| $made:expr;)*) => {$(
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let $own = self;
                $data.serialize(s)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let $read = PlayData::deserialize(d)?;
                Ok($made)
            }
        }

        impl SavedAnimation for $name {
            const NAME: &'static str = stringify!($name);
        }
    )*};
}

impl PlayData {
    fn new(item: Handle<Video>, from: Option<f32>, duration: Option<f32>) -> Self {
        Self {
            item,
            from,
            duration,
        }
    }
}

saved! {
    PlayVideo: |own| PlayData::new(own.item, own.from, own.duration), |read| {
        let mut play = read.item.play();
        if let Some(from) = read.from {
            play = play.from(from);
        }
        if let Some(duration) = read.duration {
            play = play.duration(duration);
        }
        play
    };
    StartVideo: |own| PlayData::new(own.item, own.from, None), |read| {
        let start = read.item.start();
        match read.from {
            Some(from) => start.from(from),
            None => start,
        }
    };
    StopVideo: |own| PlayData::new(own.item, None, None), |read| read.item.stop();
}

/// Lets a file have videos. `fernim::file::registry` has it done.
pub fn register(registry: &mut Registry) {
    fn add<A: SavedAnimation>(registry: &mut Registry) {
        registry.library_animation::<A>(|v| {
            let read = A::deserialize(v).map_err(|e| e.to_string())?;
            Ok(Box::new(read))
        });
    }
    registry.object::<VideoItem>();
    add::<PlayVideo>(registry);
    add::<StartVideo>(registry);
    add::<StopVideo>(registry);
}
