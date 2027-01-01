//! The images of the shadows, on the GPU: see [`Shadows`].

use crate::error::RenderError;
use crate::gpu::caught;
use crate::lamps::{SHADOW_SIZE, Shadows};
use crate::renderer::{geometry_buffer, upload};
use std::num::NonZeroU64;

pub(crate) const SHADER: &str = include_str!("shaders/shadow.wgsl");
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The size of a matrix.
const MATRIX: u64 = 64;

/// An image for each layer of the [`Shadows`] of a frame, with how near the nearest thing is.
pub(crate) struct ShadowMaps {
    /// Until something has a shadow there is one, of a single pixel.
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    /// Made for the first shadow.
    pipeline: Option<wgpu::RenderPipeline>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    matrices: wgpu::Buffer,
}

fn texture(device: &wgpu::Device, size: u32, layers: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadows"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// All of `texture`, for the shaders.
fn whole(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

impl ShadowMaps {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadows"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(MATRIX),
                },
                count: None,
            }],
        });
        let texture = texture(device, 1, 1);
        let buffer = |usage| geometry_buffer(device, 4096, usage);
        Self {
            view: whole(&texture),
            texture,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadows"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                // more is nearer
                compare: Some(wgpu::CompareFunction::GreaterEqual),
                ..Default::default()
            }),
            layout,
            pipeline: None,
            vertices: buffer(wgpu::BufferUsages::VERTEX),
            indices: buffer(wgpu::BufferUsages::INDEX),
            matrices: buffer(wgpu::BufferUsages::UNIFORM),
        }
    }

    /// Makes room for the images of `shadows`. Returns whether the [view](Self::view) is another.
    pub fn fit(&mut self, device: &wgpu::Device, shadows: &Shadows) -> Result<bool, RenderError> {
        let count = shadows.layers.len() as u32;
        let has =
            self.texture.width() == SHADOW_SIZE && self.texture.depth_or_array_layers() >= count;
        if count == 0 || has {
            return Ok(false);
        }
        let made = caught(device, || {
            let texture = texture(device, SHADOW_SIZE, count);
            (whole(&texture), texture)
        });
        (self.view, self.texture) = made.map_err(RenderError::Gpu)?;
        Ok(true)
    }

    /// Draws the images of `shadows`, for which there is room.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        shadows: &Shadows,
    ) -> Result<(), RenderError> {
        if shadows.layers.is_empty() {
            return Ok(());
        }
        let bytes = |all: &mut dyn Iterator<Item = f32>| -> Vec<u8> {
            all.flat_map(f32::to_le_bytes).collect()
        };
        let vertices = bytes(&mut shadows.vertices.iter().flatten().copied());
        upload(device, queue, &mut self.vertices, &vertices)?;
        let indices: Vec<u8> = (shadows.indices.iter())
            .flat_map(|i| i.to_le_bytes())
            .collect();
        upload(device, queue, &mut self.indices, &indices)?;
        let step = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(MATRIX);
        let mut matrices = Vec::new();
        for layer in &shadows.layers {
            matrices.extend(bytes(&mut layer.iter().flatten().copied()));
            matrices.resize(matrices.len().next_multiple_of(step as usize), 0);
        }
        upload(device, queue, &mut self.matrices, &matrices)?;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadows"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &self.matrices,
                    offset: 0,
                    size: NonZeroU64::new(MATRIX),
                }),
            }],
        });
        let pipeline = &*(self.pipeline).get_or_insert_with(|| pipeline(device, &self.layout));
        for i in 0..shadows.layers.len() as u32 {
            let view = self.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[i * step as u32]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..shadows.indices.len() as u32, 0, 0..1);
        }
        Ok(())
    }
}

fn pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadows"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadows"),
        bind_group_layouts: &[layout],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadows"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: 16,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        // both sides
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::GreaterEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
