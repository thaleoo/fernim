//! Collisions, light and electric charges for [`fernim`](fernim_core) scenes.
//!
//! - [`Balls`](struct@Balls) go in a straight line, or fall, and bounce on each other and on the
//!   walls of their box: [`Bounce`](struct@Bounce) lets them go.
//! - [`Blocks`](struct@Blocks) are two that slide without friction next to a wall, whose collisions
//!   count the digits of π: [`Collide`](struct@Collide).
//! - [`Bench`](struct@Bench) has glass, mirrors and lenses, and finds the way of the light through
//!   them.
//! - [`Charges`](struct@Charges) have their field, its lines and their potential.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_physics::{Balls, Bounce};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let gas = sc.add(Balls(10.0, 6.0).many(60, 0.15, 3.0, &mut Random(4)));
//! let energy = sc.get(gas).energy();
//! sc.play(Bounce(gas).duration(5.0));
//! assert!((sc.get(gas).energy() / energy - 1.0).abs() < 1e-9);
//! ```
//!
//! None of this is saved in the files of scenes yet. Pendulums, springs and orbits are in
//! `fernim-dynamics`, and circuits in `fernim-circuits`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod balls;
mod blocks;
mod charges;
mod light;

pub use balls::{Balls, Bounce};
pub use blocks::{Blocks, Collide};
pub use charges::Charges;
pub use light::{Bench, Shine, wavelength_color};

use fernim_core::item::{Stroke, VItem};
use glam::Vec3;

/// A path with straight parts.
fn path(points: &[Vec3], stroke: Stroke) -> VItem {
    let mut v = VItem::empty();
    if let [first, rest @ ..] = points
        && !rest.is_empty()
    {
        v.start_new_path(*first);
        v.add_points_as_corners(rest).finish_path();
    }
    v.stroke = stroke;
    v
}
