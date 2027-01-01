//! [`Slide`]: a stretch of a scene that is presented at once.

use super::frame_count;
#[cfg(feature = "files")]
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// A part of a scene that a presentation shows, and at the end of which it waits. They are those
/// that [`Scene::next_slide`](crate::scene::Scene::next_slide) separates, and
/// [`Timeline::slides`](super::Timeline::slides) gives them.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Slide {
    /// Its name, if it has one. Two may have the same.
    pub name: Option<String>,
    /// What the one who speaks wants to remember. Nobody else sees it.
    pub notes: String,
    /// Its frames in the video.
    pub frames: Range<usize>,
    /// When it starts and ends, in seconds. It may be between two frames, so to draw how it ends
    /// use [`Timeline::frame_before`](super::Timeline::frame_before) with this.
    pub times: Range<f32>,
    /// What is done when it ends.
    pub end: SlideEnd,
}

/// What a presentation does at the end of a [`Slide`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "files", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "files", serde(rename_all = "snake_case"))]
pub enum SlideEnd {
    /// It waits.
    #[default]
    Stop,
    /// It starts the slide again, until one goes on.
    Loop,
    /// It goes on to the next one by itself.
    GoOn,
}

/// What a scene says of a slide where it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "files", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "files", serde(default, deny_unknown_fields))]
pub struct SlideMark {
    /// Its name.
    #[cfg_attr(feature = "files", serde(skip_serializing_if = "Option::is_none"))]
    pub name: Option<String>,
    /// Its notes.
    #[cfg_attr(feature = "files", serde(skip_serializing_if = "String::is_empty"))]
    pub notes: String,
    /// What is done when it ends.
    #[cfg_attr(feature = "files", serde(skip_serializing_if = "is_stop"))]
    pub end: SlideEnd,
}

#[cfg(feature = "files")]
fn is_stop(end: &SlideEnd) -> bool {
    *end == SlideEnd::Stop
}

impl SlideMark {
    /// Adds what another one at the same place says.
    fn and(&mut self, other: Self) {
        self.name = other.name.or(self.name.take());
        if !self.notes.is_empty() && !other.notes.is_empty() {
            self.notes.push('\n');
        }
        self.notes += &other.notes;
        if other.end != SlideEnd::Stop {
            self.end = other.end;
        }
    }
}

/// The slides of a scene that lasts `duration`, from where they start, in order.
pub(super) fn slides(marks: Vec<(f64, SlideMark)>, duration: f64, fps: u32) -> Vec<Slide> {
    // the first one starts with the scene, with a mark or without it
    let mut starts = vec![(0.0, 0, SlideMark::default())];
    for (t, mark) in marks {
        let frame = frame_count(t, fps);
        match starts.last_mut() {
            Some((_, last, same)) if *last == frame => same.and(mark),
            _ => starts.push((t, frame, mark)),
        }
    }
    let end = frame_count(duration, fps);
    starts.retain(|(_, frame, _)| *frame < end);
    let ends: Vec<(f64, usize)> = starts.iter().skip(1).map(|s| (s.0, s.1)).collect();
    let ends = ends.into_iter().chain([(duration, end)]);
    let slide =
        |((from, first, mark), (to, last)): ((f64, usize, SlideMark), (f64, usize))| Slide {
            name: mark.name,
            notes: mark.notes,
            frames: first..last,
            times: from as f32..to as f32,
            end: mark.end,
        };
    starts.into_iter().zip(ends).map(slide).collect()
}
