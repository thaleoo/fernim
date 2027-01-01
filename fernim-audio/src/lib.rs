#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-audio`: music, voices and short sounds for the scenes of fernim.
//!
//! With the feature `audio` of `fernim`, all of this is in its prelude.
//!
//! ```
//! use fernim_audio::{SceneAudioExt, Sound};
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let dots = Group([LEFT, ORIGIN, RIGHT].map(Dot)).on(&mut sc);
//! for i in 0..3 {
//!     sc.add_sound(Sound::pop().volume(0.5));
//!     sc.play(GrowFromCenter(dots.part(&[i])).duration(0.3));
//! }
//! sc.add_sound(Sound::ding());
//! sc.wait(1.0);
//! ```
//!
//! - [`Sound::open`] reads a file, with `ffmpeg`. [`Sound::from_fn`] makes one from a function, and
//!   [`Sound::pop`] and [others](Sound#short-ones) are ready.
//! - [`add_sound`](SceneAudioExt::add_sound) makes it be heard from the cursor on, and
//!   [`AddSound`](struct@AddSound) inside of a `Succession`.
//! - What [`add_sound`](SceneAudioExt::add_sound) returns tells how loud it is at each moment, all
//!   of it or by bands, to draw with it.
//! - [`narrate`](SceneAudioExt::narrate) fits what is played to a voice, and
//!   [`Sound::says`] gives the subtitles.
//!
//! Sounds are mixed here, at 48 000 samples per second, and go in the video that the scene is
//! rendered to. Everything is the same each time.

mod decode;
mod error;
#[cfg(feature = "files")]
mod saved;
mod scene;
mod short_ones;
mod sound;
mod spectrum;
mod spoken;

pub use error::AudioError;
#[cfg(feature = "files")]
pub use saved::register;
pub use scene::{AddSound, Playing, SceneAudioExt};
pub use sound::{Heard, Sound};
