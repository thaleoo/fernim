//! SVG documents as fernim items.
//!
//! [`SvgItem`] parses an SVG with `usvg` and converts it into a tree of
//! [`VItem`](fernim_core::item::VItem)s: every group becomes a subtree and
//! every path a leaf with cubic Bézier points. It is also the base for LaTeX
//! (LaTeX to SVG to `SvgItem`).
//!
//! # Supported
//!
//! - Paths and basic shapes (usvg turns `rect`, `circle`, ... into paths),
//!   `<use>`, `<symbol>` and nested groups. All transforms, including the
//!   `viewBox`, are applied to the points.
//! - Solid colors and linear gradients in fills and strokes, `fill-rule`, `stroke-width`, and
//!   `opacity` / `fill-opacity` / `stroke-opacity` (group opacity multiplies
//!   into its descendants).
//! - `<text>`, converted to outlines with the system fonts (scanned once per
//!   process, on first use). A mistyped `font-family` silently falls back to
//!   another installed font, as usvg does; text is dropped only if the
//!   machine has no fonts.
//! - Element `id`s, kept in [`SvgItem::ids`] as the index path of the node.
//!
//! # Ignored
//!
//! - Radial gradients: the shape is filled (or stroked) with the color of the
//!   first stop. Patterns paint nothing.
//! - `spreadMethod`: beyond the ends of a linear gradient the first and the
//!   last color go on, as with `pad`.
//! - `stroke-linecap` and `stroke-linejoin`: ends and corners are round.
//! - Filters, masks, clip paths and raster images are dropped; the shapes
//!   they apply to are drawn unfiltered, unmasked and unclipped.
//!
//! # Size and orientation
//!
//! The item is centered at the origin, 2 world units tall by default; change
//! it with [`SvgItem::height`] or [`SvgItem::width`]. The SVG y axis points
//! down and the scene's points up, so the y axis is flipped. Stroke widths are
//! converted to pixels at 1080 output height, using the final scale.
//!
//! Size and center come from the bounding box of the drawn content, not from
//! the document's `viewBox`. The cost: several SVGs cut from
//! one document do not keep their relative placement.
//!
//! ```
//! use fernim_core::prelude::*;
//! use fernim_svg::SvgItem;
//!
//! let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
//!     <g id="shapes"><rect id="box" width="100" height="100" fill="#ff0000"/></g>
//! </svg>"##;
//! let item = SvgItem::from_str(svg)?.height(4.0);
//! assert!((item.root().height() - 4.0).abs() < 1e-3);
//! assert_eq!(item.ids()["box"], vec![0, 0]);
//! # Ok::<(), fernim_svg::SvgError>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod convert;
mod error;
#[cfg(feature = "files")]
mod saved;
mod select;

pub use convert::{Svg, SvgItem};
pub use error::SvgError;
#[cfg(feature = "files")]
pub use saved::register;
pub use select::SvgHandleExt;
