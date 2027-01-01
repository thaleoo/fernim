//! Math building blocks: plane geometry, rate functions, formulas, colors and constants.

pub(crate) mod arc;
pub(crate) mod bezier;
#[doc(hidden)]
pub use bezier::{arc_bezier_points, line_bezier};
pub mod color;
pub mod complex;
pub mod consts;
pub mod expr;
pub(crate) mod names;
pub mod random;
pub mod rate;
pub mod space_ops;

#[doc(hidden)]
pub use arc::check_arc;
