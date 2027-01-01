//! Frames on a window.
//!
//! [`Canvas`] draws them on any texture. [`Screen`] is the surface of a window with one.

use crate::error::RenderError;
use crate::gpu::{GpuContext, caught, watch_loss};
use crate::renderer::{RenderOptions, Renderer, geometry_buffer, upload};
use crate::shade::linear_color;
use fernim_core::math::color::Color;
use fernim_core::timeline::Frame;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::sync::{Arc, OnceLock};

/// The shader of the last pass.
pub(crate) const SHADER: &str = include_str!("shaders/screen.wgsl");
/// Size in bytes of a rectangle for the GPU: place 16, color 16.
const RECT_STRIDE: u64 = 32;
/// Initial size of the buffer of the rectangles, in bytes: 32 of them.
const MIN_RECTS: u64 = 32 * RECT_STRIDE;

/// A rectangle over the frame, in pixels of the window from its top left corner.
///
/// It covers the pixels that have their center inside. One without area, or with
/// something that is not finite, draws nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    /// Left side.
    pub x: f32,
    /// Top side.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
    /// Color (sRGB, straight alpha).
    pub color: Color,
    /// Multiplies the alpha of the color.
    pub opacity: f32,
}

impl ScreenRect {
    /// What the GPU gets for a window of `size`, or `None` if there is nothing to draw.
    /// The color is in linear light, unless the target takes it `encoded` in sRGB. Then
    /// what is seen through is mixed in sRGB too.
    fn instance(&self, size: (u32, u32), encoded: bool) -> Option<[f32; 8]> {
        let Self {
            x,
            y,
            width,
            height,
            color,
            opacity,
        } = *self;
        let alpha = color.3 * opacity;
        let all = [x, y, width, height, color.0, color.1, color.2, alpha];
        let is_finite = all.iter().all(|v| v.is_finite());
        if !is_finite || width <= 0.0 || height <= 0.0 || alpha <= 0.0 {
            return None;
        }
        let alpha = alpha.min(1.0);
        let [r, g, b, a] = if encoded {
            let channel = |v: f32| v.clamp(0.0, 1.0) * alpha;
            [channel(color.0), channel(color.1), channel(color.2), alpha]
        } else {
            linear_color(color, alpha)
        };
        let (across, down) = (2.0 / size.0 as f32, 2.0 / size.1 as f32);
        let (left, top) = (x * across - 1.0, 1.0 - y * down);
        Some([left, top, width * across, -height * down, r, g, b, a])
    }
}

/// Shows frames on a window.
///
/// The frame has the proportion of the scene and the largest size that fits in the window,
/// in its real pixels, with black bars at the sides or above and below. It is over black,
/// as in a video, and at the size of the scene it has the pixels of
/// [`Renderer::render`].
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_render::{RenderOptions, Screen, ScreenRect};
/// use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
///
/// fn show<W>(window: W, size: (u32, u32)) -> Result<(), Box<dyn std::error::Error>>
/// where
///     W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
/// {
///     let mut sc = Scene::new(SceneConfig::default());
///     sc.add(Circle(1.0).fill(BLUE, 0.8));
///     let tl = sc.finish();
///
///     let mut screen = Screen::new(window, size, RenderOptions::from(tl.config()))?;
///     let line = ScreenRect {
///         x: 0.0,
///         y: size.1 as f32 - 4.0,
///         width: size.0 as f32,
///         height: 4.0,
///         color: WHITE,
///         opacity: 0.5,
///     };
///     screen.show(&tl.frame_at(0.0)?, &[line], || {})?;
///     Ok(())
/// }
/// ```
pub struct Screen {
    surface: wgpu::Surface<'static>,
    canvas: Canvas,
    /// After all that is made with it, as it keeps the window: see `KeptWindow`.
    gpu: GpuContext,
    /// `None` while the window has no pixels.
    size: Option<(u32, u32)>,
    /// Whether the surface and the canvas have that size.
    is_ready: bool,
    /// Why the GPU was lost, once it is.
    loss: Arc<OnceLock<String>>,
}

impl Screen {
    /// Opens the GPU that draws on `window`, which has `size` pixels, or 0 on a side
    /// while it cannot be seen. The window is kept until the `Screen`, and every [`Renderer`]
    /// made with its [`gpu`](Screen::gpu), are dropped.
    ///
    /// Only the proportion of the size of `scene` counts. On macOS, call it on the main
    /// thread.
    ///
    /// Returns [`RenderError::Surface`] if the window cannot be drawn to, and the errors
    /// of [`GpuContext::new`] and [`Renderer::new`].
    pub fn new(
        window: impl HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
        size: (u32, u32),
        scene: RenderOptions,
    ) -> Result<Screen, RenderError> {
        let (gpu, surface) = GpuContext::for_window(window)?;
        let loss = watch_loss(&gpu.device);
        let formats = surface.get_capabilities(&gpu.adapter).formats;
        let format = surface_format(&formats).ok_or_else(|| {
            RenderError::Surface(format!("none of its formats can be used: {formats:?}"))
        })?;
        let size = drawable(size, max_side(&gpu));
        let canvas = caught(&gpu.device, || {
            Canvas::new(&gpu, format, scene, size.unwrap_or((1, 1)))
        })
        .map_err(RenderError::Gpu)??;
        let mut screen = Screen {
            surface,
            canvas,
            gpu,
            size,
            is_ready: false,
            loss,
        };
        screen.configure()?;
        Ok(screen)
    }

    /// Tells the size of the window, in pixels. With 0 on a side nothing is drawn until
    /// the next call.
    ///
    /// A window with a side longer than the GPU can draw is drawn up to there.
    ///
    /// Returns [`RenderError::Gpu`] if the GPU fails, as when it has not enough memory, and
    /// [`RenderError::Surface`] if the window does not take the size. The size is
    /// remembered, and the next [`show`](Screen::show) tries again.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let size = drawable((width, height), max_side(&self.gpu));
        if size != self.size {
            self.size = size;
            self.is_ready = false;
        }
        self.configure()
    }

    /// Draws `frame` and the rectangles `over` it, in order, and shows them. It waits
    /// while the window has enough frames that were not seen yet.
    ///
    /// `before_present` runs just before the frame is given to the window, and only if it
    /// is: some systems want to be told then.
    ///
    /// `false` if the window cannot be drawn to now, because it has no size, is covered or
    /// is changing: the frame has to be shown again later. A window that cannot be seen may
    /// also make it wait for up to a second.
    ///
    /// Returns [`RenderError::Surface`] if the window was lost, and [`RenderError::Gpu`] if
    /// the GPU fails. The second one is final: what failed may be kept, so make another
    /// `Screen` instead of trying again.
    pub fn show(
        &mut self,
        frame: &Frame,
        over: &[ScreenRect],
        before_present: impl FnOnce(),
    ) -> Result<bool, RenderError> {
        let device = self.gpu.device.clone();
        let shown = caught(&device, || self.try_show(frame, over, before_present))
            .map_err(RenderError::Gpu);
        self.unless_lost(shown.and_then(|shown| shown))
    }

    /// The GPU that draws, which other renderers can use. Each one keeps the window until it
    /// is dropped, so the window may stay open after the `Screen`.
    ///
    /// If another thread sends work to the GPU meanwhile, `resize` or `show` may fail once
    /// with [`RenderError::Surface`], and the next `show` recovers.
    pub fn gpu(&self) -> &GpuContext {
        &self.gpu
    }

    fn try_show(
        &mut self,
        frame: &Frame,
        over: &[ScreenRect],
        before_present: impl FnOnce(),
    ) -> Result<bool, RenderError> {
        self.configure()?;
        if self.size.is_none() {
            return Ok(false);
        }
        // whatever can fail goes before there is a texture, which has to be presented
        self.canvas.prepare(frame, over)?;
        let Some(texture) = self.acquire()? else {
            return Ok(false);
        };
        self.canvas
            .draw(&texture.texture.create_view(&Default::default()));
        before_present();
        texture.present();
        Ok(true)
    }

    /// The next texture of the window, or `None` if it has none now.
    fn acquire(&mut self) -> Result<Option<wgpu::SurfaceTexture>, RenderError> {
        use wgpu::SurfaceError::{Lost, Outdated, Timeout};
        let mut next = self.surface.get_current_texture();
        if let Err(Lost | Outdated) = next {
            self.is_ready = false;
            self.configure()?;
            next = self.surface.get_current_texture();
        }
        match next {
            // one that is suboptimal too: in some systems all are
            Ok(texture) => Ok(Some(texture)),
            Err(Timeout | Outdated) => Ok(None),
            Err(e) => Err(RenderError::Surface(e.to_string())),
        }
    }

    /// Gives its size to the surface and the canvas, unless they have it or it is none.
    fn configure(&mut self) -> Result<(), RenderError> {
        let Some((width, height)) = self.size.filter(|_| !self.is_ready) else {
            return Ok(());
        };
        let applied = self.apply(width, height);
        self.unless_lost(applied)?;
        self.is_ready = true;
        Ok(())
    }

    /// `result`, unless the device was lost: wgpu does not report that, or only as what
    /// fails after it.
    fn unless_lost<T>(&self, result: Result<T, RenderError>) -> Result<T, RenderError> {
        match self.loss.get() {
            Some(why) => Err(RenderError::Gpu(format!("the device was lost: {why}"))),
            None => result,
        }
    }

    fn apply(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let device = &self.gpu.device;
        caught(device, || self.canvas.resize((width, height))).map_err(RenderError::Gpu)??;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.canvas.format(),
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
        };
        caught(device, || self.surface.configure(device, &config)).map_err(RenderError::Surface)
    }
}

/// The longest side of what `gpu` can draw on.
fn max_side(gpu: &GpuContext) -> u32 {
    gpu.device.limits().max_texture_dimension_2d
}

/// The part of a window of this size that is drawn, or `None` if it has no pixels.
pub(crate) fn drawable((width, height): (u32, u32), max: u32) -> Option<(u32, u32)> {
    (width > 0 && height > 0).then(|| (width.min(max), height.min(max)))
}

/// Which of the `formats` of a surface is used: one that encodes to sRGB if there is, or one
/// that takes colors already encoded.
pub(crate) fn surface_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    let mut all = formats.iter().copied();
    let srgb = all.clone().find(|f| f.is_srgb());
    srgb.or_else(|| all.find(|f| *f != wgpu::TextureFormat::Rgba16Float))
}

/// A rectangle of pixels, from the top left corner: where the frame goes in the window, or
/// the part of the image to which the drawing is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The largest area with the proportion of `scene` in the middle of `window`. No side of
/// them is 0, and none of the area is.
pub(crate) fn fit(window: (u32, u32), scene: (u32, u32)) -> Area {
    // `side` by `a / b`; it is only used when that fits in the window
    let scaled = |side: u32, a: u32, b: u32| {
        let scaled = u64::from(side) * u64::from(a) / u64::from(b);
        (scaled as u32).max(1)
    };
    let is_wider =
        u64::from(scene.0) * u64::from(window.1) >= u64::from(window.0) * u64::from(scene.1);
    let (width, height) = if is_wider {
        (window.0, scaled(window.0, scene.1, scene.0))
    } else {
        (scaled(window.1, scene.0, scene.1), window.1)
    };
    Area {
        x: (window.0 - width) / 2,
        y: (window.1 - height) / 2,
        width,
        height,
    }
}

/// Draws frames, and rectangles over them, on textures with the size of a window.
pub(crate) struct Canvas {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// It has the size of the area.
    renderer: Renderer,
    /// Size of the scene, of which only the proportion counts.
    scene: (u32, u32),
    size: (u32, u32),
    area: Area,
    format: wgpu::TextureFormat,
    frame_pipeline: wgpu::RenderPipeline,
    rect_pipeline: wgpu::RenderPipeline,
    /// The output of the renderer.
    frame: wgpu::BindGroup,
    rects: wgpu::Buffer,
    rect_count: u32,
}

impl Canvas {
    /// For textures of this `format` and `size`, whose sides are not 0 nor longer than the
    /// device can draw.
    pub(crate) fn new(
        gpu: &GpuContext,
        format: wgpu::TextureFormat,
        scene: RenderOptions,
        size: (u32, u32),
    ) -> Result<Canvas, RenderError> {
        let (width, height) = (scene.width, scene.height);
        if width == 0 || height == 0 {
            let max = max_side(gpu);
            return Err(RenderError::InvalidSize { width, height, max });
        }
        let area = fit(size, (width, height));
        let opts = RenderOptions {
            width: area.width,
            height: area.height,
            ..scene
        };
        let renderer = Renderer::new(gpu, opts)?;
        let device = gpu.device.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("screen"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let fs_frame = if format.is_srgb() {
            "fs_frame"
        } else {
            "fs_frame_encoded"
        };
        let frame_pipeline = pipeline(&device, &shader, format, ["vs_frame", fs_frame], &[]);
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let rect = wgpu::VertexBufferLayout {
            array_stride: RECT_STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        };
        let rect_pipeline = pipeline(&device, &shader, format, ["vs_rect", "fs_rect"], &[rect]);
        Ok(Canvas {
            queue: gpu.queue.clone(),
            frame: bind(&device, &frame_pipeline, renderer.output()),
            renderer,
            scene: (width, height),
            size,
            area,
            format,
            frame_pipeline,
            rect_pipeline,
            rects: geometry_buffer(&device, MIN_RECTS, wgpu::BufferUsages::VERTEX),
            rect_count: 0,
            device,
        })
    }

    /// That of the textures.
    pub(crate) fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// That of the textures.
    #[cfg(test)]
    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Changes the size of the textures. After an error it is the one it was.
    pub(crate) fn resize(&mut self, size: (u32, u32)) -> Result<(), RenderError> {
        let area = fit(size, self.scene);
        self.renderer.resize(area.width, area.height)?;
        self.frame = bind(&self.device, &self.frame_pipeline, self.renderer.output());
        (self.size, self.area) = (size, area);
        Ok(())
    }

    /// Draws `frame` apart and uploads the rectangles, for [`draw`](Canvas::draw).
    pub(crate) fn prepare(
        &mut self,
        frame: &Frame,
        over: &[ScreenRect],
    ) -> Result<(), RenderError> {
        let encoded = !self.format.is_srgb();
        let rects = over.iter().filter_map(|r| r.instance(self.size, encoded));
        let bytes: Vec<u8> = rects.flatten().flat_map(f32::to_le_bytes).collect();
        self.rect_count = (bytes.len() as u64 / RECT_STRIDE) as u32;
        if !bytes.is_empty() {
            upload(&self.device, &self.queue, &mut self.rects, &bytes)?;
        }
        let encoder = self.renderer.encode_frame(frame)?;
        self.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Draws on `target` what was prepared.
    pub(crate) fn draw(&self, target: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let [x, y, width, height] =
            [self.area.x, self.area.y, self.area.width, self.area.height].map(|v| v as f32);
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
        pass.set_pipeline(&self.frame_pipeline);
        pass.set_bind_group(0, &self.frame, &[]);
        pass.draw(0..4, 0..1);
        if self.rect_count > 0 {
            pass.set_viewport(0.0, 0.0, self.size.0 as f32, self.size.1 as f32, 0.0, 1.0);
            pass.set_pipeline(&self.rect_pipeline);
            pass.set_vertex_buffer(0, self.rects.slice(..));
            pass.draw(0..4, 0..self.rect_count);
        }
        drop(pass);
        self.queue.submit([encoder.finish()]);
    }
}

/// A pipeline that draws strips of two triangles.
fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    [vertex, fragment]: [&str; 2],
    buffers: &[wgpu::VertexBufferLayout],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: None,
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            buffers,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The bind group of the pipeline that draws `frame`.
fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    frame: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("screen"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(frame),
        }],
    })
}
