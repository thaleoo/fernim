#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-render`: turns fernim frames into pixels.
//!
//! Items are taken to the frame as the camera of the scene sees them, without
//! what is behind it, and tessellated on the CPU into triangles. Those with the
//! same `z_index` go from the farthest to the nearest, after the opaque meshes, whose
//! depth hides what is behind them. They are drawn with wgpu
//! into an offscreen `Rgba8UnormSrgb` target, multisampled with
//! [`RenderOptions::msaa`] samples per pixel (4 by default). Colors are
//! converted from sRGB to linear light once, on the CPU, except those of
//! gradients, which the shader mixes in sRGB for each pixel and then converts, and
//! those of images, that the GPU converts;
//! blending happens in linear light and the target encodes back to sRGB. The
//! sides of a stroke are antialiased analytically from each fragment's distance
//! to the centerline, whatever the MSAA level, and so are dots; the straight ends of
//! strokes and the edges of fills and images rely on MSAA.
//!
//! A [view](fernim_core::item::Kind::View) is the scene drawn again among the rest, as its
//! camera sees it, and cut to the pixels of its rectangle.

mod crossing;
mod dots;
mod draw_list;
mod effect;
mod error;
mod gpu;
mod hull;
mod image;
mod images;
mod inset;
mod lamps;
mod mesh;
mod nv12;
mod order;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod perspective_tests;
mod plane;
mod project;
mod renderer;
mod screen;
#[cfg(test)]
mod screen_tests;
mod shade;
mod shadow;
mod stream;
#[cfg(test)]
mod stream_tests;
mod stroke_aa;
mod tess;
#[cfg(test)]
mod tess_tests;
mod video;
mod view;

pub use error::RenderError;
pub use gpu::GpuContext;
pub use image::Image;
pub use renderer::{RenderOptions, Renderer, render_png, save_frame};
pub use screen::{Screen, ScreenRect};
pub use tess::{linear_to_srgb, srgb_to_linear};
pub use video::{Progress, VideoOptions, render_video};
pub use view::View;
