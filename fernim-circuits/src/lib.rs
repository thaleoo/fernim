//! Electric circuits for [`fernim`](fernim_core) scenes, which are drawn, solved and seen at work.
//!
//! - [`Circuit`](struct@Circuit) has batteries, sources that alternate, resistors, lamps, capacitors,
//!   inductors, switches, diodes and transistors between the points that it is told.
//! - [`Flow`](struct@Flow) lets the charges move as the currents say, and [`Toggle`](struct@Toggle)
//!   opens or closes a switch.
//! - [`Circuit::solve`] has the currents and the voltages, and [`Circuit::run`] how they change.
//! - [`Gate`] is a logic gate, with its drawing and what it gives. [`Logic`](struct@Logic) joins many of
//!   them, and [`Feed`](struct@Feed) lets a signal go through.
//!
//! ```
//! use fernim_circuits::{Circuit, Flow, Toggle};
//! use fernim_core::prelude::*;
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let circuit = Circuit()
//!     .battery((-3.0, -2.0), (-3.0, 2.0), 9.0) // 0, with its positive end above
//!     .switch((-3.0, 2.0), (0.0, 2.0), false) // 1, which is open
//!     .lamp((0.0, 2.0), (3.0, 2.0), 30.0) // 2
//!     .resistor((3.0, 2.0), (3.0, -2.0), 60.0) // 3
//!     .wire((3.0, -2.0), (-3.0, -2.0)) // 4
//!     .on(&mut sc);
//! sc.play(Create(circuit));
//! sc.play(Toggle(circuit, 1));
//! sc.play(Flow(circuit).duration(4.0));
//! assert!((sc.get(circuit).solve().current(3) - 0.1).abs() < 1e-6);
//! ```
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod circuit;
mod gate;
mod logic;
mod play;
mod solve;
mod symbols;

pub use circuit::{Circuit, CircuitHandleExt};
pub use gate::Gate;
pub use logic::{Feed, Logic, LogicHandleExt};
pub use play::{Flow, Toggle};
pub use solve::{History, Solved};
