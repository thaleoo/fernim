#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-video`: videos inside the scenes of fernim, with their sound.
//!
//! With the feature `video` of `fernim`, all of this is in its prelude.
//!
//! ```no_run
//! use fernim_core::prelude::*;
//! use fernim_video::{Video, VideoHandleExt};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let clip = Video("experiment.mp4").height(5.0).on(&mut sc);
//! sc.play(FadeIn(clip)); // its first frame
//! sc.play(clip.play().duration(3.0)); // three seconds of it
//! sc.play(clip.anim().shift(LEFT * 3.0)); // it waits where it was
//! sc.play((clip.play(), Create(Circle(1.0).shift(RIGHT * 3.0)))); // the rest
//! ```
//!
//! - [`Video`](fn@Video) and [`VideoItem::open`] read any file that `ffmpeg` can. What is said to a
//!   [`VideoItem`] is its size, which part of it is seen, and how it is heard.
//! - [`play`](VideoHandleExt::play) shows it and waits for its end.
//!   [`start`](VideoHandleExt::start) makes it go on through all that is played next, until its end
//!   or a [`stop`](VideoHandleExt::stop).
//! - Meanwhile it is an item like any other: it moves, turns and fades.
//!
//! Its frames are read while they are drawn, and only a few of them are in memory. The frame that
//! is seen depends only on the moment of the scene, so everything is the same each time.

mod clip;
mod error;
mod item;
mod play;
mod probe;
#[cfg(feature = "files")]
mod saved;

pub use error::VideoError;
pub use item::{Video, VideoItem};
pub use play::{PlayVideo, StartVideo, StopVideo, VideoHandleExt};
#[cfg(feature = "files")]
pub use saved::register;
