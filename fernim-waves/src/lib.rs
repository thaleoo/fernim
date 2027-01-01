//! Waves for [`fernim`](fernim_core) scenes: the Fourier series of a function, spectra, and the machine that
//! winds a signal around a circle to find its frequencies.
//!
//! - [`Harmonics`] are the sines that a function is made of, and [`square`], [`sawtooth`] and [`triangle`]
//!   functions that are often taken apart.
//! - [`Phasors`](struct@Phasors) are circles that turn on each other and draw a wave, which
//!   [`Roll`](struct@Roll) moves.
//! - [`Winding`](struct@Winding) is a signal around a circle, and [`Tune`](struct@Tune) changes how fast it is
//!   wound.
//! - [`spectrum`] is how much there is of each frequency in some samples.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_waves::{Harmonics, Phasors, Roll, square};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let wave = Harmonics::of(square, 1.0, 9);
//! let axes = sc.add(Axes().x_range(0.0..=2.0, 1.0).y_range(-1.5..=1.5, 1.0));
//! sc.play(Create(axes.plot(wave.partial(3))));
//! let circles = sc.add(Phasors(&wave, 9));
//! sc.play(Roll(circles).turns(3.0));
//! ```
//!
//! What draws the outline of a figure with vectors that turn is in the plugin `fourier`. None of this is saved
//! in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod harmonics;
mod phasors;
mod winding;

pub use harmonics::{Harmonics, sawtooth, spectrum, square, triangle};
pub use phasors::{Phasors, Roll};
pub use winding::{Tune, Winding};

use fernim_core::item::{Stroke, VItem};
use glam::Vec3;

/// Gives an item the points of a path with straight parts, and leaves its style.
fn set_path(v: &mut VItem, points: impl IntoIterator<Item = Vec3>) {
    let mut new = VItem::empty();
    let mut points = points.into_iter().peekable();
    if let Some(first) = points.next()
        && points.peek().is_some()
    {
        new.start_new_path(first);
        for p in points {
            new.add_line_to(p);
        }
        new.finish_path();
    }
    (v.points, v.subpath_starts) = (new.points, new.subpath_starts);
}

/// An item without points, with this line.
fn stroked(stroke: Stroke) -> VItem {
    let mut v = VItem::empty();
    v.stroke = stroke;
    v
}
