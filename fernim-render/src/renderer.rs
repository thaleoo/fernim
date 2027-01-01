use crate::crossing::{self, Colors, Crossing};
use crate::dots::DotInstance;
use crate::draw_list::{Command, DrawList};
use crate::effect::{Effects, Output};
use crate::error::RenderError;
use crate::gpu::{GpuContext, KeptWindow, caught};
use crate::image::Image;
use crate::images::{ImageVertex, Textures};
use crate::mesh::{LYING, MeshVertex};
use crate::nv12::{self, FrameFormat, Nv12, Submitted};
use crate::screen::Area;
use crate::shade::GradientStop;
use crate::shadow::ShadowMaps;
use crate::tess::{Vertex, linear_to_srgb, srgb_to_linear, stroke_px};
use crate::view::View;
use fernim_core::item::Pixels;
use fernim_core::math::color::Color;
use fernim_core::scene::SceneConfig;
use fernim_core::timeline::{Frame, Timeline};
use std::borrow::Cow;
use std::collections::HashMap;
use std::f32::consts::SQRT_2;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::{Arc, mpsc};

/// Sample counts [`RenderOptions::msaa`] may take.
const MSAA_LEVELS: [u32; 4] = [1, 2, 4, 8];
/// Sample count of [`RenderOptions::from`].
const DEFAULT_MSAA: u32 = 4;
/// Color format of the render target: blending happens in linear light and
/// the hardware encodes to sRGB on store.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Format of the depth: `1` next to the camera and `0` far away, where a float has
/// the most precision and perspective needs it.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Size of the uniforms: `view_proj`, a column-major 4×4 `f32` matrix.
const UNIFORM_SIZE: u64 = 64;
/// The shaders of each class of thing.
const FLAT_SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/vitem.wgsl")
);
const MESH_SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/mesh.wgsl")
);
const IMAGE_SHADER: &str = include_str!("shaders/image.wgsl");
const DOTS_SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/dots.wgsl")
);
/// Initial size of the vertex, index, stop and light buffers, in bytes.
const MIN_BUFFER: u64 = 4096;

/// Output size and background of a [`Renderer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Background color (sRGB, straight alpha), or `None` for that of each
    /// frame. A transparent background gives an image with transparent pixels.
    /// Inside an [`Inset`](struct@fernim_core::scene::Inset) there is still the one of the
    /// scene, or that of [its own](fernim_core::scene::Inset::background).
    pub background: Option<Color>,
    /// Samples per pixel for fill edges: 1 (no anti-aliasing), 2, 4 or 8.
    /// [`From<&SceneConfig>`](RenderOptions) uses 4. Higher values smooth
    /// edges more at the cost of memory and time; the adapter must support
    /// the count for its targets or [`Renderer::new`] returns
    /// [`RenderError::UnsupportedMsaa`].
    pub msaa: u32,
}

impl From<&SceneConfig> for RenderOptions {
    /// The scene's size, the background of its frames and 4 samples per pixel.
    fn from(c: &SceneConfig) -> Self {
        RenderOptions {
            width: c.width,
            height: c.height,
            background: None,
            msaa: DEFAULT_MSAA,
        }
    }
}

/// Renders frames offscreen into [`Image`]s.
///
/// Holds the GPU targets for one output size; reuse it for every frame of a
/// scene. [`resize`](Renderer::resize) changes that size.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_render::{GpuContext, RenderOptions, Renderer};
///
/// let mut sc = Scene::new(SceneConfig { width: 320, height: 180, ..Default::default() });
/// sc.add(Circle(1.0).fill(BLUE, 0.8));
/// let tl = sc.finish();
///
/// let gpu = GpuContext::new()?;
/// let mut r = Renderer::new(&gpu, RenderOptions::from(tl.config()))?;
/// let img = r.render(&tl.frame_at(0.0).unwrap())?;
/// assert_eq!(img.rgba.len(), 320 * 180 * 4);
/// # Ok::<(), fernim_render::RenderError>(())
/// ```
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    view: View,
    background: Option<Color>,
    samples: u32,
    /// Whether the shaders can tell the samples of a pixel apart, which what crosses needs.
    can_cross: bool,
    /// That of the flat items without depth, and any other since the first frame that
    /// needs it.
    pipelines: Pipelines,
    targets: Targets,
    textures: Textures,
    shadows: ShadowMaps,
    effects: Effects,
    bind_group_layout: wgpu::BindGroupLayout,
    /// The first one is for what is in the image, and the rest for what is drawn apart. All
    /// of a frame are sent together, so no two lists have the same.
    slots: Vec<Slot>,
    list: DrawList,
    bytes: Vec<u8>,
    /// The last field, to be dropped after the GPU.
    _window: Option<KeptWindow>,
}

impl Renderer {
    /// Creates the pipeline and targets for `opts`.
    ///
    /// Returns [`RenderError::InvalidSize`] unless both sides are between 1
    /// and the device's `max_texture_dimension_2d`. Returns
    /// [`RenderError::Gpu`] when the row-padded readback buffer for that size
    /// would exceed the device's `max_buffer_size`, or there is not enough
    /// memory for the targets. Returns [`RenderError::UnsupportedMsaa`] unless
    /// `opts.msaa` is 1, 2, 4 or 8 and the adapter supports it for
    /// `Rgba8UnormSrgb` and `Depth32Float`.
    pub fn new(gpu: &GpuContext, opts: RenderOptions) -> Result<Renderer, RenderError> {
        let device = gpu.device.clone();
        let view = checked_view(&device.limits(), opts.width, opts.height)?;
        let samples = opts.msaa;
        // wgpu only guarantees 1 and 4 samples unless the device was created
        // with adapter-specific format features (see `GpuContext`)
        let flags =
            [FORMAT, DEPTH_FORMAT].map(|f| gpu.adapter.get_texture_format_features(f).flags);
        let adapter_specific = device
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        let supports = |n: u32| match n {
            1 | 4 => true,
            _ => adapter_specific && flags.iter().all(|f| f.sample_count_supported(n)),
        };
        if !MSAA_LEVELS.contains(&samples) || !supports(samples) {
            return Err(RenderError::UnsupportedMsaa {
                requested: samples,
                supported: MSAA_LEVELS.into_iter().filter(|&n| supports(n)).collect(),
            });
        }

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vitem"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(UNIFORM_SIZE),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(GradientStop::STRIDE as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(16),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let textures = Textures::new(&device);
        let shadows = ShadowMaps::new(&device);
        let mut pipelines = Pipelines::new(&device, &bgl, &textures.layout, view, samples);
        pipelines.make(&device, Class::Flat, Depth::None);

        Ok(Renderer {
            slots: vec![Slot::new(&device, &gpu.queue, &bgl, &shadows, view)],
            effects: Effects::new(&device, samples, FORMAT, DEPTH_FORMAT),
            queue: gpu.queue.clone(),
            view,
            background: opts.background,
            samples,
            can_cross: samples == 1
                || (gpu.adapter.get_downlevel_capabilities().flags)
                    .contains(wgpu::DownlevelFlags::MULTISAMPLED_SHADING),
            pipelines,
            targets: Targets::new(&device, view, samples)?,
            textures,
            shadows,
            bind_group_layout: bgl,
            list: DrawList::default(),
            bytes: Vec::new(),
            device,
            _window: gpu.window.clone(),
        })
    }

    /// The output size and that of the frame.
    pub fn view(&self) -> View {
        self.view
    }

    /// Changes the output size. Keeps what does not depend on the size, such as images
    /// already on the GPU, so it is faster than making another renderer.
    ///
    /// Returns the errors of [`new`](Renderer::new) for the size. After one, the renderer
    /// still has the size it had.
    ///
    /// ```no_run
    /// use fernim_core::scene::SceneConfig;
    /// use fernim_render::{GpuContext, RenderOptions, Renderer};
    ///
    /// let gpu = GpuContext::new()?;
    /// let mut r = Renderer::new(&gpu, RenderOptions::from(&SceneConfig::default()))?;
    /// r.resize(1280, 720)?;
    /// assert_eq!(r.view().width, 1280);
    /// # Ok::<(), fernim_render::RenderError>(())
    /// ```
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let view = checked_view(&self.device.limits(), width, height)?;
        if view == self.view {
            return Ok(());
        }
        self.targets = Targets::new(&self.device, view, self.samples)?;
        self.view = view;
        self.pipelines.resize(view);
        for slot in &mut self.slots {
            write_projection(&self.queue, &slot.buffers.uniform, view);
            slot.output = None;
        }
        Ok(())
    }

    /// Tessellates and renders every item of `frame`, as its camera sees them.
    /// Items with invalid geometry draw nothing; the rest of the frame still
    /// renders. With a camera that makes no sense there is only the background
    /// (see [`Camera`](fernim_core::scene::Camera)).
    pub fn render(&mut self, frame: &Frame) -> Result<Image, RenderError> {
        let encoder = self.encode_frame(frame)?;
        Ok(Image {
            width: self.view.width,
            height: self.view.height,
            rgba: self.read(encoder)?,
        })
    }

    /// The commands that draw `frame` as [`render`](Renderer::render) does, but leave it in
    /// [`output`](Renderer::output). They must be submitted before the next frame or
    /// [`resize`](Renderer::resize).
    pub(crate) fn encode_frame(
        &mut self,
        frame: &Frame,
    ) -> Result<wgpu::CommandEncoder, RenderError> {
        let mut list = std::mem::take(&mut self.list);
        list.clear();
        list.append_frame(frame, &self.view);
        let result = self.encode(&list, frame.background);
        self.list = list;
        result
    }

    /// Where frames are drawn: a texture of the size of the [`view`](Renderer::view), with
    /// premultiplied alpha and an sRGB format. It is another one after a
    /// [`resize`](Renderer::resize).
    pub(crate) fn output(&self) -> &wgpu::TextureView {
        &self.targets.resolve_view
    }

    /// A buffer for [`submit_nv12`](Renderer::submit_nv12).
    pub(crate) fn nv12_buffer(&self) -> wgpu::Buffer {
        nv12::buffer(&self.device, self.view)
    }

    /// Sends to the GPU a list built with this renderer's [`view`](Renderer::view), of a frame
    /// with this `background`. It is drawn over black, and converted to NV12 with the BT.709
    /// matrix and limited range. Both sides must be even.
    ///
    /// It does not wait for the frame, which will be in `buffer`, so more can be sent
    /// meanwhile, each one with its own.
    pub(crate) fn submit_nv12(
        &mut self,
        list: &DrawList,
        background: Color,
        buffer: wgpu::Buffer,
    ) -> Result<Submitted, RenderError> {
        let mut encoder = self.encode(list, background)?;
        let output = self.output().clone();
        let nv12 = self
            .targets
            .nv12
            .get_or_insert_with(|| Nv12::new(&self.device, &output, self.view));
        nv12.encode(&mut encoder, self.view, &buffer);
        Ok(Submitted {
            index: self.queue.submit([encoder.finish()]),
            device: self.device.clone(),
            view: self.view,
            buffer,
            pixels: FrameFormat::Nv12,
        })
    }

    /// A buffer for [`submit_rgba`](Renderer::submit_rgba).
    pub(crate) fn rgba_buffer(&self) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rgba"),
            size: u64::from(padded_row(self.view.width)) * u64::from(self.view.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    }

    /// [`submit_nv12`](Renderer::submit_nv12), for a frame that is read as RGBA: with straight
    /// alpha, or over black if `opaque`. The sides can be odd.
    pub(crate) fn submit_rgba(
        &mut self,
        list: &DrawList,
        background: Color,
        buffer: wgpu::Buffer,
        opaque: bool,
    ) -> Result<Submitted, RenderError> {
        let mut encoder = self.encode(list, background)?;
        self.copy_output(&mut encoder, &buffer);
        Ok(Submitted {
            index: self.queue.submit([encoder.finish()]),
            device: self.device.clone(),
            view: self.view,
            buffer,
            pixels: if opaque {
                FrameFormat::Rgbx
            } else {
                FrameFormat::Rgba
            },
        })
    }

    /// Adds to `encoder`, which draws a frame, its copy to `buffer`, in rows of
    /// [`padded_row`] bytes.
    fn copy_output(&self, encoder: &mut wgpu::CommandEncoder, buffer: &wgpu::Buffer) {
        let resolve = &self.targets.resolve;
        encoder.copy_texture_to_buffer(
            resolve.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row(self.view.width)),
                    rows_per_image: None,
                },
            },
            resolve.size(),
        );
    }

    /// Submits `encoder`, which draws a frame, and reads it back as RGBA rows with straight
    /// alpha, top to bottom.
    fn read(&mut self, mut encoder: wgpu::CommandEncoder) -> Result<Vec<u8>, RenderError> {
        let buffer = match self.targets.readback.take() {
            Some(buffer) => buffer,
            None => self.rgba_buffer(),
        };
        self.copy_output(&mut encoder, &buffer);
        let submitted = Submitted {
            index: self.queue.submit([encoder.finish()]),
            device: self.device.clone(),
            view: self.view,
            buffer,
            pixels: FrameFormat::Rgba,
        };
        let mut rgba = Vec::new();
        self.targets.readback = Some(submitted.read(&mut rgba)?);
        Ok(rgba)
    }

    /// The commands that draw `list` into the [`output`](Renderer::output) over the
    /// background: `background`, unless the options have another.
    ///
    /// The list is uploaded here, so they must be submitted before the next call.
    fn encode(
        &mut self,
        list: &DrawList,
        background: Color,
    ) -> Result<wgpu::CommandEncoder, RenderError> {
        let mut images = Vec::new();
        all_images(list, &mut images);
        self.textures.start(&self.device, &self.queue, &images);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let (device, layout) = (&self.device, &self.bind_group_layout);
        if self.shadows.fit(device, &list.shadows)? {
            for slot in &mut self.slots {
                slot.bind_group = slot.buffers.bind(device, layout, &self.shadows);
            }
        }
        (self.shadows).draw(device, &self.queue, &mut encoder, &list.shadows)?;
        let clear = clear_color(self.background.unwrap_or(background));
        let output = self.targets.resolve_view.clone();
        self.encode_list(&mut encoder, list, clear, &output, &mut 0)?;
        Ok(encoder)
    }

    /// Draws `list` into `target`, and before it what it has to be drawn apart. It takes the
    /// first slot that is not `used`, and those after it.
    fn encode_list(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        list: &DrawList,
        clear: wgpu::Color,
        target: &wgpu::TextureView,
        used: &mut usize,
    ) -> Result<(), RenderError> {
        u32::try_from(list.indices.len())
            .map_err(|_| RenderError::Gpu("a frame has more than u32::MAX indices".into()))?;
        let slot = *used;
        *used += 1;
        self.make_slots(slot);
        self.upload_geometry(list, slot)?;
        let mut effects = Vec::with_capacity(list.effects.len());
        for effect in &list.effects {
            let items = self.output_of(*used)?;
            let clear = clear_color(effect.background);
            self.encode_list(encoder, &effect.list, clear, items.whole(), used)?;
            let mut mask = None;
            if let Some(shapes) = &effect.mask {
                let output = self.output_of(*used)?;
                let nothing = wgpu::Color::TRANSPARENT;
                self.encode_list(encoder, shapes, nothing, output.whole(), used)?;
                mask = Some(output);
            }
            let (device, queue, mask) = (&self.device, &self.queue, mask.as_ref());
            self.effects.make(device, effect, list.writes_depth)?;
            self.effects.halve(device, encoder, effect, &items, mask);
            let effects_of = &self.effects;
            let group = effects_of.bind(device, queue, effect, &items, mask, &self.view);
            effects.push(group);
        }
        if list.writes_depth && self.targets.depth.is_none() {
            let usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            let (device, samples) = (&self.device, self.samples);
            let depth = texture(device, self.view, "depth", DEPTH_FORMAT, samples, usage);
            self.targets.depth = Some(depth.create_view(&Default::default()));
        }
        for command in &list.commands {
            if let Some((class, depth)) = which(command, list.writes_depth) {
                self.pipelines.make(&self.device, class, depth);
            }
        }

        let crossings = self.make_crossings(list)?;

        let msaa = self.targets.msaa_view.as_ref();
        let depth = self.targets.depth.as_ref().filter(|_| list.writes_depth);
        let slot = &self.slots[slot];
        let parts = parts(&list.commands);
        let all = Area {
            x: 0,
            y: 0,
            width: self.view.width,
            height: self.view.height,
        };
        let mut clip = None;
        let is_crossing = |c: &Command| matches!(c, Command::Crossing(_)) && self.can_cross;
        for (i, part) in parts.iter().enumerate() {
            // what crosses reads the depth of the part, and needs passes of its own
            let stretches = part.split_inclusive(is_crossing).collect::<Vec<_>>();
            let ends_crossing = part.last().is_some_and(is_crossing);
            let count = stretches.len().max(1) + usize::from(ends_crossing);
            for n in 0..count {
                let mut commands = stretches.get(n).copied().unwrap_or_default();
                let mut then = None;
                if let Some((Command::Crossing(crossing), rest)) = commands.split_last()
                    && self.can_cross
                {
                    (then, commands) = (Some(*crossing), rest);
                }
                let is_first = i == 0 && n == 0;
                let is_last = i + 1 == parts.len() && n + 1 == count;
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("frame"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        // without MSAA, draw straight into the target
                        view: msaa.unwrap_or(target),
                        resolve_target: msaa.filter(|_| is_last).map(|_| target),
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: if is_first {
                                wgpu::LoadOp::Clear(clear)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: depth.map(|view| {
                        wgpu::RenderPassDepthStencilAttachment {
                            view,
                            depth_ops: Some(wgpu::Operations {
                                load: if n == 0 {
                                    wgpu::LoadOp::Clear(0.0)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: if n + 1 == count {
                                    wgpu::StoreOp::Discard
                                } else {
                                    wgpu::StoreOp::Store
                                },
                            }),
                            stencil_ops: None,
                        }
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &slot.bind_group, &[]);
                pass.set_index_buffer(slot.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                // a pass starts with all of the image
                if let Some(area) = clip {
                    set_scissor(&mut pass, area);
                }
                for command in commands {
                    match command {
                        Command::Clip(area) => {
                            clip = *area;
                            set_scissor(&mut pass, area.unwrap_or(all));
                        }
                        Command::Effect(i) => {
                            let effect = &list.effects[*i];
                            if let Some(pipeline) = self.effects.get(effect, list.writes_depth) {
                                pass.set_pipeline(pipeline);
                                pass.set_bind_group(0, &effects[*i], &[]);
                                pass.draw(0..3, 0..1);
                                pass.set_bind_group(0, &slot.bind_group, &[]);
                            }
                        }
                        // as if they did not cross
                        Command::Crossing(i) => {
                            for (command, _) in &list.crossings[*i].drawn {
                                let state = which(command, list.writes_depth);
                                self.draw_command(&mut pass, slot, list, command, state);
                            }
                        }
                        // if there is depth to clear in a new layer, that is another pass
                        _ => {
                            let state = which(command, list.writes_depth);
                            self.draw_command(&mut pass, slot, list, command, state);
                        }
                    }
                }
                drop(pass);
                if let Some(crossing) = then {
                    let target = msaa.unwrap_or(target);
                    let (all, own) = (&list.crossings[crossing], &crossings[crossing]);
                    self.encode_crossing(encoder, slot, list, (all, own), target, clip);
                }
            }
        }
        Ok(())
    }

    /// Draws what a command says with one of the pipelines, if it was made.
    fn draw_command(
        &self,
        pass: &mut wgpu::RenderPass,
        slot: &Slot,
        list: &DrawList,
        command: &Command,
        state: Option<(Class, Depth)>,
    ) {
        let pipeline = state.and_then(|(class, depth)| self.pipelines.get(class, depth));
        let Some(pipeline) = pipeline else { return };
        pass.set_pipeline(pipeline);
        let (vertices, range) = match command {
            Command::NewLayer | Command::Clip(_) | Command::Effect(_) | Command::Crossing(_) => {
                return;
            }
            Command::Flat(range) => (&slot.vertex_buf, range),
            Command::Depth { range, .. } => (&slot.mesh_buf, range),
            Command::Mesh { range, images, .. } => {
                for (group, image) in (1..).zip(images.iter().flatten()) {
                    let image = self.textures.group(&list.images[*image]);
                    pass.set_bind_group(group, image, &[]);
                }
                (&slot.mesh_buf, range)
            }
            Command::Image { range, image } => {
                let group = self.textures.group(&list.images[*image]);
                pass.set_bind_group(1, group, &[]);
                (&slot.image_buf, range)
            }
            Command::Dots(range) => {
                // not every GPU can start at any instance
                let start = u64::from(range.start) * DotInstance::STRIDE as u64;
                pass.set_vertex_buffer(0, slot.dot_buf.slice(start..));
                pass.draw(0..6, 0..range.end - range.start);
                return;
            }
        };
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw_indexed(range.clone(), 0, 0..1);
    }

    /// Makes what the crossings of `list` need: the pipelines, the textures and, for each one,
    /// the bind groups with the depths that each of its passes reads.
    fn make_crossings(&mut self, list: &DrawList) -> Result<Vec<Depths>, RenderError> {
        if list.crossings.is_empty() {
            return Ok(Vec::new());
        }
        for (command, _) in list.crossings.iter().flat_map(|c| &c.drawn) {
            let states: &[Depth] = if self.can_cross {
                &[Depth::Layer, Depth::Peel]
            } else {
                &[Depth::Tested]
            };
            let Some((class, own)) = which(command, list.writes_depth) else {
                continue;
            };
            for depth in states {
                let depth = if self.can_cross { *depth } else { own };
                self.pipelines.make(&self.device, class, depth);
            }
        }
        if !self.can_cross {
            return Ok(Vec::new());
        }
        let wholes = list.crossings.iter().map(|c| c.wholes.len()).max();
        let wholes = wholes.unwrap_or(0);
        if wholes > 0 {
            self.pipelines.make(&self.device, Class::Mesh, Depth::Whole);
        }
        let (view, samples) = (self.view, self.samples);
        let make = |size: View| {
            let usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            let made = texture(&self.device, size, "layer", DEPTH_FORMAT, samples, usage);
            made.create_view(&Default::default())
        };
        let layers = &mut self.targets.layers;
        let made = caught(&self.device, || {
            while layers.len() < 3 + wholes {
                // the first one is only there to be bound
                let nothing = View {
                    width: 1,
                    height: 1,
                };
                layers.push(make(if layers.is_empty() { nothing } else { view }));
            }
        });
        made.map_err(RenderError::Gpu)?;
        Ok(list
            .crossings
            .iter()
            .map(|c| self.depths_of(c, list))
            .collect())
    }

    /// The bind groups of the passes of `crossing`.
    fn depths_of(&self, crossing: &Crossing, list: &DrawList) -> Depths {
        let views = &self.targets.layers;
        let opaque = self.targets.depth.as_ref().filter(|_| list.writes_depth);
        let back = mesh_reach(&self.view);
        let bind = |last: Option<usize>, this: Option<usize>, whole: Option<usize>| {
            let [last, this] = [last, this].map(|layer| layer.map(|i| &views[1 + i]));
            let whole = whole.map(|i| &views[3 + i]);
            let depths = [opaque, last, this, whole];
            let bytes = crossing::uniform(depths.map(|d| d.is_some()), back);
            let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("crossing"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&uniform, 0, &bytes);
            let mut entries = vec![wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }];
            entries.extend((1..).zip(depths).map(|(binding, depth)| {
                let view = depth.unwrap_or(&views[0]);
                wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                }
            }));
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("crossing"),
                layout: &self.pipelines.depths,
                entries: &entries,
            })
        };
        let of_each = |last, this| {
            let wholes = (0..crossing.wholes.len()).map(Some);
            let all = std::iter::once(None).chain(wholes);
            all.map(|whole| bind(last, this, whole)).collect::<Vec<_>>()
        };
        let layers = crossing.layers as usize;
        let last = |layer: usize| layer.checked_sub(1).map(|l| l % 2);
        (0..=layers)
            .map(|layer| {
                let find = (layer < layers).then(|| of_each(last(layer), None));
                let this = (layer < layers).then_some(layer % 2);
                (find, of_each(last(layer), this))
            })
            .collect()
    }

    /// Draws items that cross each other over what is in `target`: see
    /// [`crossing`](crate::crossing).
    fn encode_crossing(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        slot: &Slot,
        list: &DrawList,
        (crossing, depths): (&Crossing, &Depths),
        target: &wgpu::TextureView,
        clip: Option<Area>,
    ) {
        let start = |pass: &mut wgpu::RenderPass| {
            pass.set_bind_group(0, &slot.bind_group, &[]);
            pass.set_index_buffer(slot.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            if let Some(area) = clip {
                set_scissor(pass, area);
            }
        };
        let views = &self.targets.layers;
        for (whole, view) in crossing.wholes.iter().zip(&views[3..]) {
            let mut pass = depth_pass(encoder, view, 0.0);
            start(&mut pass);
            for command in whole {
                let state = Some((Class::Mesh, Depth::Whole));
                self.draw_command(&mut pass, slot, list, command, state);
            }
        }
        let draw = |pass: &mut wgpu::RenderPass, groups: &[wgpu::BindGroup], depth: Depth| {
            start(pass);
            for (command, whole) in &crossing.drawn {
                let Some((class, _)) = which(command, true) else {
                    continue;
                };
                let group = &groups[whole.map_or(0, |w| w + 1)];
                pass.set_bind_group(class.images(), group, &[]);
                self.draw_command(pass, slot, list, command, Some((class, depth)));
            }
        };
        for (layer, (find, peel)) in depths.iter().enumerate() {
            if let Some(groups) = find {
                let mut pass = depth_pass(encoder, &views[1 + layer % 2], 1.0);
                draw(&mut pass, groups, Depth::Layer);
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("crossing"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw(&mut pass, peel, Depth::Peel);
        }
    }

    /// Makes the slots up to `last`.
    fn make_slots(&mut self, last: usize) {
        while self.slots.len() <= last {
            let layout = &self.bind_group_layout;
            let slot = Slot::new(&self.device, &self.queue, layout, &self.shadows, self.view);
            self.slots.push(slot);
        }
    }

    /// Where what is drawn apart with this slot goes.
    fn output_of(&mut self, slot: usize) -> Result<Output, RenderError> {
        self.make_slots(slot);
        if let Some(output) = &self.slots[slot].output {
            return Ok(output.clone());
        }
        let make = || Output::new(&self.device, &self.view, FORMAT);
        let output = caught(&self.device, make).map_err(RenderError::Gpu)?;
        self.slots[slot].output = Some(output.clone());
        Ok(output)
    }

    /// Uploads what `list` has, except the images and what is drawn apart.
    fn upload_geometry(&mut self, list: &DrawList, slot: usize) -> Result<(), RenderError> {
        let (device, queue) = (&self.device, &self.queue);
        let slot = &mut self.slots[slot];
        let bytes = &mut self.bytes;
        let mut send = |buffer: &mut wgpu::Buffer, write: &dyn Fn(&mut Vec<u8>)| {
            bytes.clear();
            write(bytes);
            if bytes.is_empty() {
                return Ok(false);
            }
            upload(device, queue, buffer, bytes)
        };
        send(&mut slot.vertex_buf, &|out| list.write_vertex_bytes(out))?;
        send(&mut slot.mesh_buf, &|out| list.write_mesh_bytes(out))?;
        send(&mut slot.image_buf, &|out| list.write_image_bytes(out))?;
        send(&mut slot.dot_buf, &|out| list.write_dot_bytes(out))?;
        send(&mut slot.index_buf, &|out| list.write_index_bytes(out))?;
        let buffers = &mut slot.buffers;
        let has_grown = [
            send(&mut buffers.stops, &|out| list.write_stop_bytes(out))?,
            send(&mut buffers.lights, &|out| list.write_light_bytes(out))?,
        ];
        if has_grown.contains(&true) {
            let layout = &self.bind_group_layout;
            slot.bind_group = slot.buffers.bind(device, layout, &self.shadows);
        }
        Ok(())
    }
}

/// The bind groups for each time that a crossing is drawn, those to find the next one from the back
/// and those to draw it: one for what is of no whole, and one for each whole.
type Depths = Vec<(Option<Vec<wgpu::BindGroup>>, Vec<wgpu::BindGroup>)>;

/// A pass that only writes depth, which starts with this one everywhere.
fn depth_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: f32,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("crossing"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// The size of the frames of `width` by `height`, if a device with these `limits` can draw
/// them and read them back.
fn checked_view(limits: &wgpu::Limits, width: u32, height: u32) -> Result<View, RenderError> {
    let max = limits.max_texture_dimension_2d;
    if width == 0 || height == 0 || width > max || height > max {
        return Err(RenderError::InvalidSize { width, height, max });
    }
    let readback_size = u64::from(padded_row(width)) * u64::from(height);
    if readback_size > limits.max_buffer_size {
        return Err(RenderError::Gpu(format!(
            "a {width}x{height} frame needs a {readback_size}-byte readback buffer, the device allows {}",
            limits.max_buffer_size
        )));
    }
    Ok(View { width, height })
}

/// Bytes from a row of an RGBA frame to the next one, in the buffer it is read from.
pub(crate) fn padded_row(width: u32) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// Writes the part of the uniforms that depends on the output size.
fn write_projection(queue: &wgpu::Queue, uniform: &wgpu::Buffer, view: View) {
    let matrix = view.view_proj().to_cols_array();
    let bytes: Vec<u8> = matrix.iter().flat_map(|f| f.to_le_bytes()).collect();
    queue.write_buffer(uniform, 0, &bytes);
}

/// The buffers of a list of a frame.
struct Slot {
    buffers: Bound,
    vertex_buf: wgpu::Buffer,
    mesh_buf: wgpu::Buffer,
    image_buf: wgpu::Buffer,
    dot_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// Where it is drawn, if it is drawn apart.
    output: Option<Output>,
}

/// The buffers that all the shaders of the pipeline can read. They are never empty, although most
/// frames have no gradient.
struct Bound {
    uniform: wgpu::Buffer,
    stops: wgpu::Buffer,
    lights: wgpu::Buffer,
}

impl Slot {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        shadows: &ShadowMaps,
        view: View,
    ) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        write_projection(queue, &uniform, view);
        let buffer = |usage| geometry_buffer(device, MIN_BUFFER, usage);
        let buffers = Bound {
            uniform,
            stops: buffer(wgpu::BufferUsages::STORAGE),
            lights: buffer(wgpu::BufferUsages::STORAGE),
        };
        Self {
            vertex_buf: buffer(wgpu::BufferUsages::VERTEX),
            mesh_buf: buffer(wgpu::BufferUsages::VERTEX),
            image_buf: buffer(wgpu::BufferUsages::VERTEX),
            dot_buf: buffer(wgpu::BufferUsages::VERTEX),
            index_buf: buffer(wgpu::BufferUsages::INDEX),
            bind_group: buffers.bind(device, layout, shadows),
            buffers,
            output: None,
        }
    }
}

/// Adds to `out` the images of `list` and of what it has to be drawn apart, each one once.
fn all_images(list: &DrawList, out: &mut Vec<Arc<Pixels>>) {
    for image in &list.images {
        if !out.iter().any(|known| Arc::ptr_eq(known, image)) {
            out.push(image.clone());
        }
    }
    for effect in &list.effects {
        all_images(&effect.list, out);
        if let Some(mask) = &effect.mask {
            all_images(mask, out);
        }
    }
}

/// What has the size of the output.
struct Targets {
    /// Only with more than one sample per pixel.
    msaa_view: Option<wgpu::TextureView>,
    resolve: wgpu::Texture,
    resolve_view: wgpu::TextureView,
    /// Made for the first frame that needs it. At 1080p with 4 samples it takes 32 MB and
    /// close to 1 ms per frame.
    depth: Option<wgpu::TextureView>,
    /// Depths of what crosses, made for the first frame that needs them: one of a pixel for those
    /// that there are not, the two last layers and those of the wholes.
    layers: Vec<wgpu::TextureView>,
    /// Made for the first image. Videos do not use it.
    readback: Option<wgpu::Buffer>,
    /// Made for the first frame of a video.
    nv12: Option<Nv12>,
}

impl Targets {
    fn new(device: &wgpu::Device, view: View, samples: u32) -> Result<Self, RenderError> {
        caught(device, || Self::make(device, view, samples)).map_err(RenderError::Gpu)
    }

    fn make(device: &wgpu::Device, view: View, samples: u32) -> Self {
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let msaa = (samples > 1).then(|| {
            texture(device, view, "msaa", FORMAT, samples, attachment)
                .create_view(&Default::default())
        });
        let read = wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING;
        let resolve = texture(device, view, "resolve", FORMAT, 1, attachment | read);
        Self {
            msaa_view: msaa,
            resolve_view: resolve.create_view(&Default::default()),
            resolve,
            depth: None,
            layers: Vec::new(),
            readback: None,
            nv12: None,
        }
    }
}

/// Waits for the submission `index`, which copies a frame to `buffer`, and calls `each` with
/// every one of its rows of `padded_row` bytes.
///
/// While it waits, wgpu holds a lock that `Queue::submit` needs: another thread can prepare
/// the next frame, but not send it until this one is done.
pub(crate) fn read_back(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    index: wgpu::SubmissionIndex,
    padded_row: u32,
    each: impl FnMut(&[u8]),
) -> Result<(), RenderError> {
    let slice = buffer.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        // the receiver outlives the poll below; a send error cannot happen
        let _ = tx.send(r);
    });
    let polled = device.poll(wgpu::PollType::Wait {
        submission_index: Some(index),
        timeout: None,
    });
    if let Err(e) = polled {
        // unmap only if the map is done or still pending (unmapping
        // cancels it); a callback that already failed leaves the buffer
        // idle, and unmapping an idle buffer is a validation error
        if matches!(rx.try_recv(), Ok(Ok(())) | Err(mpsc::TryRecvError::Empty)) {
            buffer.unmap();
        }
        return Err(RenderError::Gpu(format!("waiting for the frame: {e}")));
    }
    // The wait resolved the map, but the callback runs on whichever
    // thread collected it. When the context is shared, another thread's
    // poll or submit may have taken it and not called it yet, so block
    // for it instead of expecting it to be here already.
    match rx.recv() {
        Ok(Ok(())) => {}
        // a failed map leaves the buffer unmapped, nothing to release
        Ok(Err(e)) => return Err(RenderError::Gpu(format!("mapping the frame: {e}"))),
        // wgpu dropped the callback without calling it
        Err(_) => return Err(RenderError::Gpu("the frame was never mapped".into())),
    }
    slice
        .get_mapped_range()
        .chunks(padded_row as usize)
        .for_each(each);
    buffer.unmap();
    Ok(())
}

/// `c` in linear light and premultiplied, as the target takes it.
fn clear_color(c: Color) -> wgpu::Color {
    let a = c.3.clamp(0.0, 1.0);
    let channel = |v: f32| f64::from(srgb_to_linear(v) * a);
    wgpu::Color {
        r: channel(c.0),
        g: channel(c.1),
        b: channel(c.2),
        a: f64::from(a),
    }
}

/// Turns one resolved texel into straight-alpha sRGB. The target stores the
/// premultiplied linear color sRGB-encoded and the alpha linear, so each
/// color channel is decoded, divided by alpha and encoded again. Opaque
/// texels are returned as they are.
pub(crate) fn unpremultiply(px: [u8; 4], decode: &[f32; 256]) -> [u8; 4] {
    let alpha = px[3];
    if alpha == 255 {
        return px;
    }
    if alpha == 0 {
        return [0; 4];
    }
    let a = f32::from(alpha) / 255.0;
    let channel = |c: u8| {
        let straight = (decode[usize::from(c)] / a).clamp(0.0, 1.0);
        (linear_to_srgb(straight) * 255.0).round() as u8
    };
    [channel(px[0]), channel(px[1]), channel(px[2]), alpha]
}

fn set_scissor(pass: &mut wgpu::RenderPass, area: Area) {
    pass.set_scissor_rect(area.x, area.y, area.width, area.height);
}

/// `commands`, divided where depth has to be cleared: before a layer with something in it,
/// if there is a mesh that writes it before. There is at least one part. What cuts the
/// drawing may be in the part before the one that is cut.
fn parts(commands: &[Command]) -> Vec<&[Command]> {
    let mut parts = Vec::new();
    let (mut start, mut layer) = (0, None);
    let mut is_written = false;
    for (i, command) in commands.iter().enumerate() {
        if *command == Command::NewLayer {
            layer = layer.or(is_written.then_some(i));
            continue;
        }
        if matches!(command, Command::Clip(_)) {
            continue;
        }
        if let Some(end) = layer.take() {
            parts.push(&commands[start..end]);
            (start, is_written) = (end, false);
        }
        is_written |= matches!(
            command,
            Command::Mesh { opaque: true, .. } | Command::Depth { .. }
        );
    }
    parts.push(&commands[start..]);
    parts
}

/// For what is hidden by the depth that there is but writes none: two things on the same
/// plane would hide parts of each other.
fn tested() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: false,
        depth_compare: wgpu::CompareFunction::GreaterEqual,
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// How far back a mesh goes for each unit that its depth changes in a pixel.
fn mesh_reach(view: &View) -> f32 {
    let reach = (stroke_px(view, LYING).0 + 1.0) / 2.0;
    // the GPU takes the largest of the changes along `x` and `y`, which may be this times less
    // than that along the slope
    reach * SQRT_2
}

/// For what hides the rest. It is moved back as much as its depth changes from the
/// middle of a stroke on it to its sides.
fn written(view: &View) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        depth_write_enabled: true,
        bias: wgpu::DepthBiasState {
            constant: 0,
            slope_scale: -mesh_reach(view),
            clamp: 0.0,
        },
        ..tested()
    }
}

/// What each pipeline draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Class {
    Flat,
    Mesh,
    MeshWithImages,
    Image,
    Dots,
}

impl Class {
    /// Which bind group is free after those of its images.
    fn images(self) -> u32 {
        match self {
            Class::Flat | Class::Mesh | Class::Dots => 1,
            Class::Image => 2,
            Class::MeshWithImages => 3,
        }
    }

    /// What its shader has for one of those that cross.
    fn colors(self) -> Colors {
        let base = match self {
            Class::Flat | Class::Image | Class::Dots => {
                return Colors {
                    is_mesh: false,
                    more: "",
                    base: "colors(v)",
                    color: "base",
                };
            }
            Class::Mesh => "painted(v)",
            Class::MeshWithImages => "painted_with_images(v)",
        };
        Colors {
            is_mesh: true,
            more: ", @builtin(front_facing) front: bool",
            base,
            color: "lighted(base, v, front)",
        }
    }
}

/// What a pipeline does with depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Depth {
    /// There is none in the frame.
    None,
    Tested,
    Written,
    /// Without going back.
    WrittenInPlace,
    /// As [`Written`](Self::Written), but nothing else is.
    Only,
    /// As [`WrittenInPlace`](Self::WrittenInPlace), but nothing else is.
    OnlyInPlace,
    /// Of what crosses, the depth of the next one from the back.
    Layer,
    /// And its colors, over what is there.
    Peel,
    /// The depth of solids that fade together, for what crosses them.
    Whole,
}

/// What draws `command` in a frame with depth or without it.
fn which(command: &Command, with_depth: bool) -> Option<(Class, Depth)> {
    let class = match command {
        Command::NewLayer | Command::Clip(_) | Command::Effect(_) | Command::Crossing(_) => {
            return None;
        }
        Command::Flat(_) => Class::Flat,
        Command::Mesh { images: None, .. } | Command::Depth { .. } => Class::Mesh,
        Command::Mesh { .. } => Class::MeshWithImages,
        Command::Image { .. } => Class::Image,
        Command::Dots(_) => Class::Dots,
    };
    let depth = match command {
        _ if !with_depth => Depth::None,
        Command::Mesh {
            opaque: true, thin, ..
        } => match thin {
            true => Depth::WrittenInPlace,
            false => Depth::Written,
        },
        Command::Depth { thin: true, .. } => Depth::OnlyInPlace,
        Command::Depth { thin: false, .. } => Depth::Only,
        _ => Depth::Tested,
    };
    Some((class, depth))
}

/// The pipelines that were needed until now.
struct Pipelines {
    view: View,
    samples: u32,
    layout: wgpu::PipelineLayout,
    image_layout: wgpu::PipelineLayout,
    /// With two images.
    images_layout: wgpu::PipelineLayout,
    /// Those of what crosses, with 0, 1 or 2 images.
    crossing_layouts: [wgpu::PipelineLayout; 3],
    /// The depths that what crosses reads.
    depths: wgpu::BindGroupLayout,
    shaders: HashMap<(Class, bool), wgpu::ShaderModule>,
    made: HashMap<(Class, Depth), wgpu::RenderPipeline>,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        uniforms: &wgpu::BindGroupLayout,
        image: &wgpu::BindGroupLayout,
        view: View,
        samples: u32,
    ) -> Self {
        let layout = |groups: &[&wgpu::BindGroupLayout]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vitem"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let depth = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: samples > 1,
            },
            count: None,
        };
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let depths = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("crossing"),
            entries: &[uniform, depth(1), depth(2), depth(3), depth(4)],
        });
        Self {
            view,
            samples,
            layout: layout(&[uniforms]),
            image_layout: layout(&[uniforms, image]),
            images_layout: layout(&[uniforms, image, image]),
            crossing_layouts: [
                layout(&[uniforms, &depths]),
                layout(&[uniforms, image, &depths]),
                layout(&[uniforms, image, image, &depths]),
            ],
            depths,
            shaders: HashMap::new(),
            made: HashMap::new(),
        }
    }

    /// Forgets those that depend on the size: see [`written`].
    fn resize(&mut self, view: View) {
        self.view = view;
        let depends = [Depth::Written, Depth::Only];
        self.made.retain(|(_, depth), _| !depends.contains(depth));
    }

    fn get(&self, class: Class, depth: Depth) -> Option<&wgpu::RenderPipeline> {
        self.made.get(&(class, depth))
    }

    /// Makes one, if it was not made before.
    fn make(&mut self, device: &wgpu::Device, class: Class, depth: Depth) {
        if self.made.contains_key(&(class, depth)) {
            return;
        }
        let crosses = matches!(depth, Depth::Layer | Depth::Peel);
        let samples = self.samples;
        let shader = self.shaders.entry((class, crosses)).or_insert_with(|| {
            let source = match class {
                Class::Flat => FLAT_SHADER,
                Class::Mesh | Class::MeshWithImages => MESH_SHADER,
                Class::Image => IMAGE_SHADER,
                Class::Dots => DOTS_SHADER,
            };
            let source: Cow<str> = match crosses {
                true => crossing::shader(source, &class.colors(), class.images(), samples).into(),
                false => source.into(),
            };
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("vitem"),
                source: wgpu::ShaderSource::Wgsl(source),
            })
        });
        let (stride, attributes): (_, &[_]) = match class {
            Class::Flat => (
                Vertex::STRIDE,
                &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x2,
                    3 => Float32,
                    4 => Uint32x2,
                ],
            ),
            Class::Mesh | Class::MeshWithImages => (
                MeshVertex::STRIDE,
                &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x3,
                    3 => Float32,
                    4 => Uint32x2,
                    5 => Float32x3,
                    6 => Float32,
                    7 => Uint32,
                    8 => Float32x2,
                ],
            ),
            Class::Image => (
                ImageVertex::STRIDE,
                &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x3,
                    2 => Float32,
                ],
            ),
            Class::Dots => (
                DotInstance::STRIDE,
                &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x2,
                    3 => Float32x2,
                    4 => Float32,
                    5 => Uint32x2,
                    6 => Float32,
                ],
            ),
        };
        let vertices = wgpu::VertexBufferLayout {
            array_stride: stride as u64,
            step_mode: match class {
                Class::Dots => wgpu::VertexStepMode::Instance,
                _ => wgpu::VertexStepMode::Vertex,
            },
            attributes,
        };
        let layout = match class {
            _ if crosses => &self.crossing_layouts[class.images() as usize - 1],
            Class::Image => &self.image_layout,
            Class::MeshWithImages => &self.images_layout,
            _ => &self.layout,
        };
        let state = match depth {
            Depth::None | Depth::Peel => None,
            Depth::Layer => Some(wgpu::DepthStencilState {
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                ..tested()
            }),
            Depth::Tested => Some(tested()),
            Depth::Written | Depth::Only => Some(written(&self.view)),
            Depth::WrittenInPlace | Depth::OnlyInPlace | Depth::Whole => {
                Some(wgpu::DepthStencilState {
                    depth_write_enabled: true,
                    ..tested()
                })
            }
        };
        let colors = match depth {
            Depth::Only | Depth::OnlyInPlace => Some(wgpu::ColorWrites::empty()),
            Depth::Layer | Depth::Whole => None,
            _ => Some(wgpu::ColorWrites::ALL),
        };
        let entry = match (depth, class) {
            (Depth::Whole, _) => None,
            (Depth::Layer, _) => Some("fs_layer"),
            (Depth::Peel, _) => Some("fs_peel"),
            (_, Class::MeshWithImages) => Some("fs_images"),
            _ => Some("fs_main"),
        };
        let made = pipeline(
            device,
            (shader, entry),
            layout,
            vertices,
            self.samples,
            (state, colors),
        );
        self.made.insert((class, depth), made);
    }
}

fn pipeline(
    device: &wgpu::Device,
    (shader, entry): (&wgpu::ShaderModule, Option<&str>),
    layout: &wgpu::PipelineLayout,
    vertices: wgpu::VertexBufferLayout,
    samples: u32,
    (depth, colors): (Option<wgpu::DepthStencilState>, Option<wgpu::ColorWrites>),
) -> wgpu::RenderPipeline {
    // without colors there is no target for them
    let target = colors.map(|write_mask| {
        Some(wgpu::ColorTargetState {
            format: FORMAT,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask,
        })
    });
    let targets: Vec<_> = target.into_iter().collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("triangles"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[vertices],
            compilation_options: Default::default(),
        },
        fragment: entry.map(|_| wgpu::FragmentState {
            module: shader,
            entry_point: entry,
            targets: targets.as_slice(),
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: depth,
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

/// A texture of the size of `view`.
fn texture(
    device: &wgpu::Device,
    view: View,
    label: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: view.width,
            height: view.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Bound {
    /// The bind group of the pipeline.
    fn bind(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        shadows: &ShadowMaps,
    ) -> wgpu::BindGroup {
        let resources = [
            self.uniform.as_entire_binding(),
            self.stops.as_entire_binding(),
            self.lights.as_entire_binding(),
            wgpu::BindingResource::TextureView(&shadows.view),
            wgpu::BindingResource::Sampler(&shadows.sampler),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vitem"),
            layout,
            entries: &entries,
        })
    }
}

pub(crate) fn geometry_buffer(
    device: &wgpu::Device,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("geometry"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Writes `bytes` at the start of `buf`, first replacing `buf` by one of the
/// next power-of-two size when it is too small. Returns whether it did.
pub(crate) fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buf: &mut wgpu::Buffer,
    bytes: &[u8],
) -> Result<bool, RenderError> {
    let need = bytes.len() as u64;
    let grows = need > buf.size();
    if grows {
        let limits = device.limits();
        let mut max = limits.max_buffer_size;
        if buf.usage().contains(wgpu::BufferUsages::STORAGE) {
            max = max.min(limits.max_storage_buffer_binding_size.into());
        }
        let size = need.next_power_of_two().min(max);
        if need > size {
            return Err(RenderError::Gpu(format!(
                "a frame needs a {need}-byte buffer, the device allows {max}"
            )));
        }
        *buf = geometry_buffer(device, size, buf.usage() - wgpu::BufferUsages::COPY_DST);
    }
    queue.write_buffer(buf, 0, bytes);
    Ok(grows)
}

/// Evaluates `timeline` at `t`, renders it with a new [`Renderer`] and saves
/// it as a PNG at `path`.
///
/// Returns [`RenderError::Gpu`] if the GPU fails, as when it has not enough memory.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_render::{GpuContext, RenderOptions, render_png};
/// use std::path::Path;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.add(Square(2.0).fill(RED, 1.0));
/// let tl = sc.finish();
/// let gpu = GpuContext::new()?;
/// render_png(&tl, 0.0, &gpu, RenderOptions::from(tl.config()), Path::new("square.png"))?;
/// # Ok::<(), fernim_render::RenderError>(())
/// ```
pub fn render_png(
    timeline: &Timeline,
    t: f32,
    gpu: &GpuContext,
    opts: RenderOptions,
    path: &Path,
) -> Result<(), RenderError> {
    let frame = timeline
        .frame_at(t)
        .map_err(|source| RenderError::Eval { time: t, source })?;
    save_frame(&frame, gpu, opts, path)
}

/// Like [`render_png`], with a frame that is already evaluated.
pub fn save_frame(
    frame: &Frame,
    gpu: &GpuContext,
    opts: RenderOptions,
    path: &Path,
) -> Result<(), RenderError> {
    let image = caught(&gpu.device, || Renderer::new(gpu, opts)?.render(frame));
    image.map_err(RenderError::Gpu)??.save_png(path)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::screen::Area;
    use fernim_core::prelude::*;
    use std::sync::Arc as Shared;

    /// Every backend takes the shaders. OpenGL ES is the one with the least. On Apple wgpu comes
    /// without it.
    #[cfg(not(target_vendor = "apple"))]
    #[test]
    fn the_shaders_work_in_opengl_es() {
        works_in_opengl_es(FLAT_SHADER);
        works_in_opengl_es(MESH_SHADER);
        works_in_opengl_es(IMAGE_SHADER);
        works_in_opengl_es(DOTS_SHADER);
        works_in_opengl_es(crate::shadow::SHADER);
        works_in_opengl_es(crate::nv12::SHADER);
        works_in_opengl_es(crate::screen::SHADER);
        for shader in crate::effect::tests::all_shaders() {
            works_in_opengl_es(&shader);
        }
    }

    /// What crosses needs that a shader can tell the samples apart, which came later.
    #[test]
    fn the_shaders_of_what_crosses_are_right() {
        use wgpu::naga::{front::wgsl, valid};
        let all = [
            (Class::Flat, FLAT_SHADER),
            (Class::Mesh, MESH_SHADER),
            (Class::MeshWithImages, MESH_SHADER),
            (Class::Image, IMAGE_SHADER),
            (Class::Dots, DOTS_SHADER),
        ];
        for (class, source) in all {
            for samples in [1, 4] {
                let shader = crossing::shader(source, &class.colors(), class.images(), samples);
                let module = wgsl::parse_str(&shader).unwrap_or_else(|e| panic!("{class:?}: {e}"));
                let all = valid::Capabilities::all();
                valid::Validator::new(valid::ValidationFlags::all(), all)
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("{class:?}: {e:?}"));
            }
        }
    }

    #[cfg(not(target_vendor = "apple"))]
    fn works_in_opengl_es(shader: &str) {
        use wgpu::naga::{back::glsl, front::wgsl, proc, valid};
        let module = wgsl::parse_str(shader).expect("it is right");
        let all = valid::Capabilities::all();
        let info = valid::Validator::new(valid::ValidationFlags::all(), all)
            .validate(&module)
            .expect("it is valid");
        let options = glsl::Options {
            version: glsl::Version::new_gles(310),
            ..Default::default()
        };
        assert!(module.entry_points.len() >= 2);
        for entry_point in &module.entry_points {
            let stage = glsl::PipelineOptions {
                shader_stage: entry_point.stage,
                entry_point: entry_point.name.clone(),
                multiview: None,
            };
            let policies = proc::BoundsCheckPolicies::default();
            let mut out = String::new();
            glsl::Writer::new(&mut out, &module, &info, &options, &stage, policies)
                .and_then(|mut writer| writer.write())
                .unwrap_or_else(|e| panic!("{}: {e}", entry_point.name));
        }
    }

    #[test]
    fn depth_is_only_cleared_if_it_was_written() {
        let (new, flat) = (Command::NewLayer, Command::Flat(0..3));
        let mesh = |opaque| Command::Mesh {
            range: 3..6,
            opaque,
            thin: false,
            images: None,
        };
        let sizes = |commands: &[Command]| -> Vec<usize> {
            let parts = parts(commands);
            assert_eq!(parts.concat(), commands);
            parts.iter().map(|p| p.len()).collect()
        };
        assert_eq!(sizes(&[]), [0]);
        assert_eq!(
            sizes(&[
                flat.clone(),
                new.clone(),
                mesh(false),
                new.clone(),
                flat.clone()
            ]),
            [5]
        );
        // an empty layer is not one more part, nor is one at the end
        let two = [
            mesh(true),
            flat.clone(),
            new.clone(),
            new.clone(),
            flat.clone(),
        ];
        assert_eq!(sizes(&two), [2, 3]);
        assert_eq!(sizes(&[mesh(true), new.clone()]), [2]);
        let all = [
            mesh(true),
            new.clone(),
            mesh(true),
            new.clone(),
            flat.clone(),
            new,
            flat,
        ];
        assert_eq!(sizes(&all), [1, 2, 4]);

        // where the drawing is cut nothing is drawn
        let clip = |width| {
            Command::Clip(Some(Area {
                x: 0,
                y: 0,
                width,
                height: 1,
            }))
        };
        let (new, flat, back) = (Command::NewLayer, Command::Flat(0..3), Command::Clip(None));
        let cut = [
            mesh(true),
            clip(1),
            new.clone(),
            clip(2),
            mesh(true),
            back.clone(),
            new.clone(),
            flat,
        ];
        assert_eq!(sizes(&cut), [2, 4, 2]);
        assert_eq!(sizes(&[mesh(true), new.clone(), clip(1), back, new]), [5]);
    }

    /// The same for all the tests, or `None` without an adapter.
    pub(crate) fn gpu() -> Option<&'static GpuContext> {
        static GPU: std::sync::OnceLock<Option<GpuContext>> = std::sync::OnceLock::new();
        let made = GPU.get_or_init(|| match GpuContext::new() {
            Ok(gpu) => Some(gpu),
            Err(RenderError::NoAdapter) => None,
            Err(e) => panic!("GPU setup failed: {e}"),
        });
        if made.is_none() {
            println!("skipping: no GPU adapter");
        }
        made.as_ref()
    }

    impl Renderer {
        /// Draws a list as [`render`](Renderer::render) does a frame.
        fn draw(&mut self, list: &DrawList, background: Color) -> Result<Vec<u8>, RenderError> {
            let encoder = self.encode(list, background)?;
            self.read(encoder)
        }

        /// Draws a list as [`submit_nv12`](Renderer::submit_nv12) and waits for it.
        pub(crate) fn nv12(&mut self, list: &DrawList, background: Color) -> Vec<u8> {
            let buffer = self.nv12_buffer();
            let sent = self.submit_nv12(list, background, buffer).unwrap();
            let mut out = Vec::new();
            sent.read(&mut out).unwrap();
            out
        }

        /// How many frames it has drawn.
        pub(crate) fn drawn(&self) -> u64 {
            self.textures.frames()
        }
    }

    fn scene(f: &dyn Fn(&mut Scene)) -> (RenderOptions, Frame) {
        let mut sc = Scene::new(SceneConfig {
            width: 320,
            height: 180,
            background: BLACK,
            ..SceneConfig::default()
        });
        f(&mut sc);
        let tl = sc.finish();
        (RenderOptions::from(tl.config()), tl.frame_at(0.0).unwrap())
    }

    /// An image of one color that covers the frame.
    fn cover(width: u32, height: u32, color: [u8; 3]) -> Shared<Pixels> {
        let [r, g, b] = color;
        let bytes = [r, g, b, 255].repeat((width * height) as usize);
        Shared::new(Pixels::from_rgba(width, height, bytes).unwrap())
    }

    fn center(img: &Image) -> [u8; 3] {
        let i = (90 * 320 + 160) * 4;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    #[test]
    fn textures_are_released() {
        let Some(gpu) = gpu() else { return };
        let (opts, _) = scene(&|_| {});
        let mut renderer = Renderer::new(gpu, opts).unwrap();
        let mut kept = Vec::new();
        for i in 0..200_u8 {
            let color = [i, 255 - i, i / 2];
            let pixels = cover(8, 8, color);
            kept.push(pixels.clone());
            let (_, frame) = scene(&|sc| {
                sc.add(ImageItem::from_pixels(pixels.clone()).width(20.0));
            });
            assert_eq!(center(&renderer.render(&frame).unwrap()), color);
            let alive = renderer.textures.len();
            assert_eq!(alive, usize::from(i + 1).min(60), "after {i}");
        }
        kept.clear();
        for i in 0..200_u8 {
            // its memory is free after the frame, and the next one may get it
            let color = [i, i / 2, 255 - i];
            let (_, frame) = scene(&|sc| {
                sc.add(ImageItem::from_pixels(cover(8, 8, color)).width(20.0));
            });
            assert_eq!(center(&renderer.render(&frame).unwrap()), color);
            // nothing can draw the others any more
            assert_eq!(renderer.textures.len(), 1, "after {i}");
        }
        let (_, empty) = scene(&|_| {});
        for _ in 0..60 {
            renderer.render(&empty).unwrap();
        }
        assert_eq!(renderer.textures.len(), 0);
    }

    #[test]
    fn an_image_is_uploaded_once() {
        let Some(gpu) = gpu() else { return };
        let pixels = cover(8, 8, [9, 90, 200]);
        let show = |count: usize| {
            scene(&|sc| {
                for _ in 0..count {
                    sc.add(ImageItem::from_pixels(pixels.clone()).width(20.0));
                }
            })
        };
        let (opts, twice) = show(2);
        let mut renderer = Renderer::new(gpu, opts).unwrap();
        renderer.render(&twice).unwrap();
        assert_eq!(renderer.textures.len(), 1);
        let first = renderer.textures.group(&pixels).unwrap().clone();
        for _ in 0..100 {
            renderer.render(&show(1).1).unwrap();
        }
        assert_eq!(renderer.textures.group(&pixels), Some(&first));
        // the same if it is not there for a while, but not a long one
        for (frames, is_same) in [(59, true), (60, false)] {
            for _ in 0..frames {
                renderer.render(&show(0).1).unwrap();
            }
            renderer.render(&twice).unwrap();
            let again = renderer.textures.group(&pixels);
            assert_eq!(again == Some(&first), is_same, "{frames}");
        }
    }

    /// 16 by 16 with its smaller levels: 4 bytes for each of 256 + 64 + 16 + 4 + 1.
    const SMALL: u64 = 1364;

    #[test]
    fn textures_have_a_budget() {
        let Some(gpu) = gpu() else { return };
        let (opts, _) = scene(&|_| {});
        let mut renderer = Renderer::new(gpu, opts).unwrap();
        renderer.textures.budget(3 * SMALL);
        let all: Vec<_> = (0..6).map(|i| cover(16, 16, [i * 40, 0, 9])).collect();
        let mut show = |which: &[usize]| {
            let (_, frame) = scene(&|sc| {
                for i in which {
                    sc.add(ImageItem::from_pixels(all[*i].clone()).width(20.0));
                }
            });
            let last = which[which.len() - 1] as u8;
            let color = center(&renderer.render(&frame).unwrap());
            assert_eq!(color, [last * 40, 0, 9], "{which:?}");
            let is_alive = |i: &usize| renderer.textures.group(&all[*i]).is_some();
            (0..6).filter(is_alive).collect::<Vec<_>>()
        };
        assert_eq!(show(&[0]), [0]);
        assert_eq!(show(&[1]), [0, 1]);
        assert_eq!(show(&[2]), [0, 1, 2]);
        // it is used again, so another one is the oldest
        assert_eq!(show(&[0]), [0, 1, 2]);
        assert_eq!(show(&[3]), [0, 2, 3]);
        // what the frame has stays, the rest goes
        assert_eq!(show(&[2, 4]), [2, 3, 4]);
        assert_eq!(show(&[0, 1, 2, 3, 5]), [0, 1, 2, 3, 5]);
        assert_eq!(show(&[4]).len(), 3);
    }

    #[test]
    fn an_image_larger_than_a_texture_is_shrunk() {
        let Some(gpu) = gpu() else { return };
        for (width, height) in [(500, 40), (3, 200), (64, 65)] {
            let (opts, frame) = scene(&|sc| {
                let pixels = cover(width, height, [250, 100, 7]);
                sc.add(ImageItem::from_pixels(pixels).width(20.0).height(20.0));
            });
            let mut renderer = Renderer::new(gpu, opts).unwrap();
            renderer.textures.limit(64);
            assert_eq!(center(&renderer.render(&frame).unwrap()), [250, 100, 7]);
        }
    }

    #[test]
    fn a_list_carries_its_gradients() {
        let Some(gpu) = gpu() else { return };
        // more colors than fit in the first buffer
        let many = (0..5000).map(|i| RED.lerp(BLUE, i as f32 / 4999.0));
        let many = Paint::per_point(many);
        let (opts, frame) = scene(&|sc| {
            let across = Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, BLUE]);
            sc.add(Square::new(4.0).stroke(WHITE, 0.0).fill(across, 1.0));
            sc.add(Line::new(LEFT * 5.0, RIGHT * 5.0).stroke(many.clone(), 60.0));
        });
        let (_, plain) = scene(&|sc| {
            sc.add(Square::new(4.0).fill(RED, 1.0));
        });
        let mut r = Renderer::new(gpu, opts).unwrap();
        let before = r.render(&plain).unwrap();
        // tessellated apart, as for a video
        let list = DrawList::build(&frame, &r.view());
        let rgba = r.draw(&list, frame.background).expect("it is drawn");
        // the pixel of the point (3, 0)
        let (column, px) = (227, 8.0 / 180.0);
        let i = (90 * 320 + column) * 4;
        let x = (column as f32 + 0.5 - 160.0) * px;
        let want = RED.lerp(BLUE, (x + 5.0) / 10.0).to_array();
        for (got, want) in rgba[i..i + 4].iter().zip(want) {
            assert!((f32::from(*got) - want * 255.0).abs() <= 2.0);
        }
        assert_eq!(r.render(&frame).unwrap().rgba, rgba);
        // the depth of what is flat is never less than that of nothing
        let mut deep = list.clone();
        deep.writes_depth = true;
        for list in [&deep, &list, &deep] {
            let again = r.draw(list, frame.background).unwrap();
            assert_eq!(again, rgba);
        }
        assert_eq!(r.render(&plain).unwrap(), before);
    }

    #[test]
    fn targets_that_cannot_be_made_are_an_error() {
        let Some(gpu) = gpu() else { return };
        let view = View {
            width: 16,
            height: 16,
        };
        assert!(Targets::new(&gpu.device, view, 4).is_ok());
        // no GPU has 3 samples per pixel
        let made = Targets::new(&gpu.device, view, 3).map(|_| ());
        assert!(matches!(made, Err(RenderError::Gpu(_))), "{made:?}");
    }

    /// As the window draws it: nothing is copied to memory.
    #[test]
    fn a_frame_stays_on_the_gpu() {
        let Some(gpu) = gpu() else { return };
        let (opts, frame) = scene(&|sc| {
            sc.add(Square::new(4.0).fill(RED, 1.0));
        });
        let mut r = Renderer::new(gpu, opts).unwrap();
        let encoder = r.encode_frame(&frame).unwrap();
        gpu.queue.submit([encoder.finish()]);
        assert!(r.targets.readback.is_none());
        let size = r.output().texture().size();
        assert_eq!((size.width, size.height), (320, 180));
        // it is all in the output, and it only has to be copied from there
        let nothing = gpu.device.create_command_encoder(&Default::default());
        let kept = r.read(nothing).unwrap();
        assert_eq!(kept, r.render(&frame).unwrap().rgba);
        assert_eq!(center(&r.render(&frame).unwrap()), [240, 68, 68]);
    }
}
