//! The cube of Rubik, of any size, for [`fernim`](fernim_core) scenes.
//!
//! - [`RubikCube`](struct@RubikCube) is the item, solved or after some moves, and
//!   [`net`](RubikCube::net) draws its six faces flat.
//! - [`Twist`](struct@Twist) does some moves, one after another.
//! - [`Moves`] are read from the usual notation, `"R U R' U'"`. They can be undone, and be at random.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_rubik::{Moves, RubikCube, Twist};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! sc.set_camera(Camera::default().orbit(35.0 * DEGREES, 62.0 * DEGREES));
//! let cube = sc.add(RubikCube(3));
//! let mix = Moves::random(3, 20, &mut Random(4));
//! let back = mix.inverse();
//! sc.play(Twist(cube, mix));
//! sc.play(Twist(cube, back));
//! assert!(sc.get(cube).is_solved());
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cube;
mod moves;

pub use cube::{RubikCube, RubikHandleExt, Twist};
pub use moves::{Face, IntoMoves, Move, Moves, MovesError};
