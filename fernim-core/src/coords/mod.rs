//! Coordinate systems: [`CoordMap`], the [`CoordSystem`] trait, [`NumberLine`](struct@NumberLine),
//! [`Axes`](struct@Axes), [`Axes3D`](struct@Axes3D), [`PolarPlane`](struct@PolarPlane),
//! [`ComplexPlane`](struct@ComplexPlane), the [`Curve`]s drawn on them, the shapes that explain a curve, such
//! as [`Area`], and references to coordinates such as [`CoordPoint`].

mod axes;
mod axis;
mod field;
mod graph;
mod implicit;
mod interval;
mod map;
mod number_line;
#[cfg(feature = "files")]
pub(crate) mod on_axes;
mod pieces;
mod place;
mod polar;
pub(crate) mod redraw;
mod scale;
mod shapes;
mod space;
mod surface;
mod ticks;

pub use axes::{Axes, ComplexPlane, NumberPlane};
#[cfg(feature = "files")]
pub(crate) use axes::{AxesData, ComplexPlaneData};
pub(crate) use field::{FieldFn, frame_map};
pub use field::{StreamLines, Streams, VectorField};
pub(crate) use graph::check_domain;
pub use graph::{Curve, Graph};
pub use implicit::ImplicitCurve;
pub use interval::Interval;
pub use map::{CoordChange, CoordMap};
pub use number_line::NumberLine;
#[cfg(feature = "files")]
pub(crate) use number_line::NumberLineData;
#[cfg(feature = "files")]
pub(crate) use pieces::{NumberFn, NumberStyle};
pub(crate) use place::PlaceKind;
pub(crate) use place::SystemRef;
pub use place::{Anchor, CoordPoint, Place};
pub use polar::PolarPlane;
#[cfg(feature = "files")]
pub(crate) use polar::PolarPlaneData;
pub use shapes::{Area, AxisLine, Riemann, RiemannSide, SlopeLine};
pub use space::Axes3D;
#[cfg(feature = "files")]
pub(crate) use space::Axes3DData;
pub use surface::SurfacePlot;

use crate::item::Visual;

/// An item that has coordinates, such as [`Axes`](struct@Axes) or a [`NumberLine`](struct@NumberLine).
///
/// ```
/// use fernim_core::prelude::*;
///
/// /// Where the coordinate `x` of any system is.
/// fn place(system: &impl CoordSystem, x: f32) -> Vec3 {
///     system.coord_map().c2p(RIGHT * x)
/// }
///
/// let mut line = NumberLine();
/// line.root_mut().shift(UP);
/// assert!((place(&line, 2.0) - (RIGHT * 2.0 + UP)).length() < 1e-4);
/// ```
pub trait CoordSystem: Visual {
    /// Where the coordinates are now. The map is a copy: it does not follow
    /// later changes of the item.
    fn coord_map(&self) -> CoordMap;
}
