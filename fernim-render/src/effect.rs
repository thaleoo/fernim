//! Items that are drawn apart and go through a shader of the scene.
//!
//! Each [`Offscreen`] has a list of its own, which is drawn into a texture of the size of the
//! image before the list where it is. Then it is one more step of that one: a triangle that
//! covers the image, whose colors are what the shader makes of the texture.

use crate::draw_list::{Command, DrawList};
use crate::error::RenderError;
use crate::gpu::caught;
use crate::lamps::Stage;
use crate::view::View;
use fernim_core::item::{Offscreen, Param, Shader, VItem};
use fernim_core::math::color::Color;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// What goes after the code of every effect.
const AROUND: &str = include_str!("shaders/effect.wgsl");
/// What goes after that in one with a mask.
const MASK: &str = include_str!("shaders/mask.wgsl");
/// What makes the smaller sizes of the image that an effect gets.
const HALVE: &str = include_str!("shaders/halve.wgsl");
/// The size of the first uniform, in bytes.
const FRAME_SIZE: usize = 16;

/// An [`Offscreen`] ready for the GPU.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Effect {
    /// What is drawn apart.
    pub list: DrawList,
    pub background: Color,
    /// What its mask is made of, if it has one.
    pub mask: Option<DrawList>,
    /// The whole code of the shader.
    pub source: Source,
    /// The time and how much of the effect there is.
    pub time: f32,
    pub amount: f32,
    /// The parameters, as the uniform has them. Empty without parameters.
    pub params: Vec<u8>,
}

/// The code of an effect, and that of the parameters that it reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Source {
    effect: Arc<str>,
    params: String,
    has_mask: bool,
}

impl Source {
    fn of(shader: &Shader, has_mask: bool) -> Self {
        let mut params = String::new();
        if !shader.params().is_empty() {
            params.push_str("\nstruct EffectParams {\n");
            for (name, value) in shader.params() {
                let _ = writeln!(params, "    {name}: {},", kind(value));
            }
            params.push_str("}\n@group(0) @binding(3) var<uniform> params: EffectParams;\n");
        }
        Self {
            effect: shader.source().clone(),
            params,
            has_mask,
        }
    }

    /// Whether it needs the mask at smaller sizes.
    fn has_soft_masks(&self) -> bool {
        self.effect.contains("soft_mask")
    }

    /// Whether it needs the image at smaller sizes.
    fn has_soft_images(&self) -> bool {
        self.effect.contains("soft_image")
    }

    fn whole(&self) -> String {
        let mask = if self.has_mask { MASK } else { "" };
        format!("{}\n{AROUND}{mask}{}", self.effect, self.params)
    }
}

/// The type of a parameter in the shader.
fn kind(value: &Param) -> &'static str {
    match value {
        Param::Point(_) => "vec2<f32>",
        Param::Color(_) => "vec4<f32>",
        _ => "f32",
    }
}

/// The parameters as they are in a uniform, where each one starts at a multiple of its size and
/// all of them take a multiple of 16 bytes.
fn param_bytes(shader: &Shader) -> Vec<u8> {
    let mut out = Vec::new();
    for (_, value) in shader.params() {
        let numbers = value.numbers();
        out.resize(out.len().next_multiple_of(4 * numbers.len()), 0);
        out.extend(numbers.iter().flat_map(|v| v.to_le_bytes()));
    }
    out.resize(out.len().next_multiple_of(16), 0);
    out
}

impl Effect {
    /// Whether the GPU gets the same for both.
    pub fn is_same(&self, other: &Self) -> bool {
        let Self {
            list,
            background,
            mask,
            source,
            time,
            amount,
            params,
        } = self;
        let bits = |c: &Color| c.to_array().map(f32::to_bits);
        *source == other.source
            && bits(background) == bits(&other.background)
            && [*time, *amount].map(f32::to_bits) == [other.time, other.amount].map(f32::to_bits)
            && *params == other.params
            && match (mask, &other.mask) {
                (Some(a), Some(b)) => a.is_same(b),
                (None, None) => true,
                _ => false,
            }
            && list.is_same(&other.list)
    }

    /// The first uniform.
    fn frame_bytes(&self, view: &View) -> [u8; FRAME_SIZE] {
        let mut out = [0; FRAME_SIZE];
        let numbers = [
            view.width as f32,
            view.height as f32,
            self.time,
            self.amount,
        ];
        for (out, v) in out.chunks_exact_mut(4).zip(numbers) {
            out.copy_from_slice(&v.to_le_bytes());
        }
        out
    }
}

impl DrawList {
    /// Appends what is made of the items of `offscreen`, which `item` has.
    /// `stage` has the lights of the frame, that light them too.
    pub(crate) fn append_effect(
        &mut self,
        item: &VItem,
        offscreen: &Offscreen,
        stage: &Stage,
        view: &View,
    ) {
        let amount = item.fill.opacity.clamp(0.0, 1.0);
        // NaN is not greater
        if !(amount > 0.0 && offscreen.time.is_finite()) {
            return;
        }
        let mut list = Self::default();
        list.append_staged(&offscreen.frame, stage, view);
        self.effects.push(Effect {
            list,
            background: offscreen.frame.background,
            mask: offscreen.mask.as_ref().map(|mask| Self::build(mask, view)),
            source: Source::of(&offscreen.shader, offscreen.mask.is_some()),
            time: offscreen.time,
            amount,
            params: param_bytes(&offscreen.shader),
        });
        self.commands.push(Command::Effect(self.effects.len() - 1));
    }
}

/// Where what is drawn apart goes: a texture, with the image at its size and at a half, a
/// quarter... of it.
#[derive(Clone)]
pub(crate) struct Output {
    /// Each size on its own. The first one is the whole.
    sizes: Vec<wgpu::TextureView>,
    all: wgpu::TextureView,
}

impl Output {
    pub fn new(device: &wgpu::Device, view: &View, format: wgpu::TextureFormat) -> Self {
        let count = view.width.max(view.height).ilog2() + 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("effect"),
            size: wgpu::Extent3d {
                width: view.width,
                height: view.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let size = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        Self {
            sizes: (0..count).map(size).collect(),
            all: texture.create_view(&Default::default()),
        }
    }

    /// The image at its size, to draw it.
    pub fn whole(&self) -> &wgpu::TextureView {
        &self.sizes[0]
    }
}

/// The pipelines of the effects that there have been, and what all of them share.
pub(crate) struct Effects {
    sampler: wgpu::Sampler,
    /// The first one without parameters and the second one with them, and the same with a mask.
    layouts: [wgpu::BindGroupLayout; 4],
    /// Each one for a pass with depth, or for one without it.
    made: HashMap<(Source, bool), wgpu::RenderPipeline>,
    /// Made for the first effect that needs it.
    halve: Option<wgpu::RenderPipeline>,
    samples: u32,
    target: wgpu::TextureFormat,
    depth: wgpu::TextureFormat,
}

impl Effects {
    pub fn new(
        device: &wgpu::Device,
        samples: u32,
        target: wgpu::TextureFormat,
        depth: wgpu::TextureFormat,
    ) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = |has_params: bool, has_mask: bool| {
            let mut entries = vec![entry(0, uniform), entry(1, texture), entry(2, sampler)];
            entries.extend(has_params.then(|| entry(3, uniform)));
            entries.extend(has_mask.then(|| entry(4, texture)));
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("effect"),
                entries: &entries,
            })
        };
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("effect"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            layouts: [
                layout(false, false),
                layout(true, false),
                layout(false, true),
                layout(true, true),
            ],
            made: HashMap::new(),
            halve: None,
            samples,
            target,
            depth,
        }
    }

    fn layout(&self, effect: &Effect) -> &wgpu::BindGroupLayout {
        let has_params = usize::from(!effect.params.is_empty());
        &self.layouts[has_params + 2 * usize::from(effect.source.has_mask)]
    }

    /// Makes the pipeline of `effect`, if it was not made before.
    ///
    /// Returns [`RenderError::Shader`] if its code is not right.
    pub fn make(
        &mut self,
        device: &wgpu::Device,
        effect: &Effect,
        with_depth: bool,
    ) -> Result<(), RenderError> {
        let key = (effect.source.clone(), with_depth);
        if self.made.contains_key(&key) {
            return Ok(());
        }
        let layout = self.layout(effect);
        let made = caught(device, || {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("effect"),
                source: wgpu::ShaderSource::Wgsl(effect.source.whole().into()),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("effect"),
                bind_group_layouts: &[layout],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("effect"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("effect_vertex"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("effect_fragment"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.target,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                // it goes over all that there is, whatever its depth
                depth_stencil: with_depth.then(|| wgpu::DepthStencilState {
                    format: self.depth,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::Always,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: self.samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        });
        self.made.insert(key, made.map_err(RenderError::Shader)?);
        Ok(())
    }

    /// The pipeline of one that was [made](Self::make).
    pub fn get(&self, effect: &Effect, with_depth: bool) -> Option<&wgpu::RenderPipeline> {
        self.made.get(&(effect.source.clone(), with_depth))
    }

    /// Makes the smaller sizes of `items` and of `mask` from the whole, if `effect` needs them.
    pub fn halve(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        effect: &Effect,
        items: &Output,
        mask: Option<&Output>,
    ) {
        let items = effect.source.has_soft_images().then_some(items);
        let mask = mask.filter(|_| effect.source.has_soft_masks());
        if items.is_none() && mask.is_none() {
            return;
        }
        let pipeline = self.halve.get_or_insert_with(|| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("halve"),
                source: wgpu::ShaderSource::Wgsl(HALVE.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("halve"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(self.target.into())],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        let all = items.into_iter().chain(mask);
        for sizes in all.flat_map(|output| output.sizes.windows(2)) {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("halve"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&sizes[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("halve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &sizes[1],
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// What `effect` reads: `items`, where its list is drawn, `mask`, where its mask is, and its
    /// numbers.
    pub fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        effect: &Effect,
        items: &Output,
        mask: Option<&Output>,
        view: &View,
    ) -> wgpu::BindGroup {
        let uniform = |bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("effect"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let frame = uniform(&effect.frame_bytes(view));
        let has_params = !effect.params.is_empty();
        let params = has_params.then(|| uniform(&effect.params));
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: frame.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&items.all),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ];
        entries.extend(params.as_ref().map(|params| wgpu::BindGroupEntry {
            binding: 3,
            resource: params.as_entire_binding(),
        }));
        entries.extend(mask.map(|mask| wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(&mask.all),
        }));
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effect"),
            layout: self.layout(effect),
            entries: &entries,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use fernim_core::prelude::*;

    /// One with parameters and nothing in it.
    pub(crate) fn plain() -> Effect {
        let shader = Shader::pixelate();
        Effect {
            list: DrawList::default(),
            background: Color(0.0, 0.0, 0.0, 0.0),
            mask: None,
            source: Source::of(&shader, false),
            time: 0.0,
            amount: 1.0,
            params: param_bytes(&shader),
        }
    }

    pub(crate) fn another() -> Source {
        Source::of(&Shader::glow(), false)
    }

    /// The whole code of those that are ready, and that of [`HALVE`].
    #[cfg(not(target_vendor = "apple"))] // where nothing asks for them
    pub(crate) fn all_shaders() -> Vec<String> {
        let ready = [
            Shader::glitch(),
            Shader::pixelate(),
            Shader::ripple(),
            Shader::swirl(),
            Shader::glow(),
        ];
        let ready = ready.iter().map(|shader| Source::of(shader, false).whole());
        let mut all: Vec<_> = ready.chain([HALVE.to_owned()]).collect();
        // that of a mask
        let mut sc = Scene::new(SceneConfig::default());
        let [one, shape] = [1.0, 2.0].map(|side| sc.add(Square(side)));
        let mask = sc.add(Mask(one, shape));
        all.push(Source::of(sc.get(mask).shader(), true).whole());
        all
    }

    /// WGSL has each field of a uniform at a multiple of its alignment.
    #[test]
    fn the_parameters_are_where_the_shader_reads_them() {
        let shader = Shader::new("")
            .param("a", 1.0)
            .param("b", (2.0, 3.0))
            .param("c", 4.0)
            .param("d", Color(5.0, 6.0, 7.0, 8.0))
            .param("e", 9.0);
        let bytes = param_bytes(&shader);
        let numbers = bytes.chunks_exact(4);
        let numbers: Vec<f32> = numbers
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let expected = [
            [1.0, 0.0, 2.0, 3.0],
            [4.0, 0.0, 0.0, 0.0],
            [5.0, 6.0, 7.0, 8.0],
            [9.0, 0.0, 0.0, 0.0],
        ];
        assert_eq!(numbers, expected.concat());
        assert!(param_bytes(&Shader::new("")).is_empty());
    }
}
