//! Things that change by a rule, for [`fernim`](fernim_core) scenes: differential equations,
//! pendulums, springs, and maps that are applied again and again.
//!
//! - [`Orbit`](struct@Orbit) solves `x' = f(t, x)`, for any number of coordinates. It gives curves for the axes,
//!   and the instants when something happens.
//! - [`Travel`](struct@Travel) moves an item along what was solved, at its own pace.
//! - [`Pendulum`](struct@Pendulum) is one with as many weights as it is told, and
//!   [`Swing`](struct@Swing) lets it go.
//! - [`Spring`](struct@Spring) is drawn between two points.
//! - [`equilibria`] finds where a field of the plane is zero, and says what is around.
//! - [`Cobweb`](struct@Cobweb) and [`Bifurcation`](struct@Bifurcation) are of maps `x -> f(x)`.
//! - [`systems`] has the equations of Lorenz, Rössler, van der Pol, and others.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_dynamics::{Orbit, Travel, systems};
//!
//! let mut sc = Scene::new(SceneConfig::default());
//! let axes = Axes3D().x_range(-25.0..=25.0, 10.0).y_range(-25.0..=25.0, 10.0);
//! let axes = sc.add(axes.z_range(0.0..=50.0, 10.0));
//!
//! let orbit = Orbit(systems::lorenz, [2.0, 2.0, 20.0], 10.0);
//! let ball = sc.add(Dot3D(ORIGIN));
//! let trail = sc.add(ball.trace());
//! let map = sc.get(axes).coord_map();
//! sc.play(Travel(ball, orbit.on(map, [0, 1, 2])).duration(10.0));
//! # let _ = trail;
//! ```
//!
//! The vector field of an equation, its stream lines, and what it does to a shape are in
//! `fernim_core`: `axes.vector_field(f)`, `axes.stream_lines(f)` and `axes.phase_flow(item, f)`.
//!
//! None of this is saved in the files of scenes yet.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod equilibria;
mod maps;
mod orbit;
mod pendulum;
mod spring;
pub mod systems;
mod travel;

pub use equilibria::{Equilibrium, Kind, equilibria};
pub use maps::{Bifurcation, Cobweb};
pub use orbit::Orbit;
pub use pendulum::{IntoNumbers, Pendulum, PendulumHandleExt, Swing};
pub use spring::Spring;
pub use travel::Travel;
