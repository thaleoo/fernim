//! Frames as a video encoder takes them: NV12, BT.709, limited range.
//!
//! NV12 is a plane with the luma of each pixel and, after it, one with the two chroma
//! values of each block of 2×2 pixels, side by side.

use crate::error::RenderError;
use crate::renderer::{self, read_back, unpremultiply};
use crate::tess::decode_table;
use crate::view::View;

/// The shader of both planes.
pub(crate) const SHADER: &str = include_str!("shaders/nv12.wgsl");

/// Converts frames on the GPU.
pub(crate) struct Nv12 {
    luma: Plane,
    chroma: Plane,
}

/// A buffer that a converted frame of this size is read from: the rows of the luma and then
/// those of the chroma. Both have `width` bytes, and [`padded_row`] from each to the next one.
pub(crate) fn buffer(device: &wgpu::Device, view: View) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("nv12"),
        size: u64::from(padded_row(view)) * u64::from(view.height + view.height / 2),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

fn padded_row(view: View) -> u32 {
    view.width
        .next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// A frame that was sent to the GPU, which may not have drawn it yet.
pub(crate) struct Submitted {
    pub device: wgpu::Device,
    pub view: View,
    /// Where it will be.
    pub buffer: wgpu::Buffer,
    pub index: wgpu::SubmissionIndex,
    pub pixels: FrameFormat,
}

/// What the bytes of a frame are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameFormat {
    /// NV12, over black. Both sides are even.
    Nv12,
    /// sRGB with straight alpha.
    Rgba,
    /// sRGB over black. The fourth byte of each pixel is 255.
    Rgbx,
}

impl Submitted {
    /// Waits for the frame and leaves it in `out`, without padding: `width * height * 3 / 2`
    /// bytes in NV12 and `width * height * 4` in the others. Returns the buffer, for another
    /// frame.
    pub(crate) fn read(self, out: &mut Vec<u8>) -> Result<wgpu::Buffer, RenderError> {
        let (width, height) = (self.view.width as usize, self.view.height as usize);
        out.clear();
        if self.pixels != FrameFormat::Nv12 {
            out.reserve(width * height * 4);
            let row = renderer::padded_row(self.view.width);
            let decode = decode_table();
            read_back(&self.device, &self.buffer, self.index, row, |padded| {
                for px in padded[..width * 4].chunks_exact(4) {
                    // what was drawn is premultiplied, which is what it looks like over black
                    out.extend_from_slice(&match self.pixels {
                        FrameFormat::Rgba => unpremultiply([px[0], px[1], px[2], px[3]], decode),
                        _ => [px[0], px[1], px[2], 255],
                    });
                }
            })?;
            return Ok(self.buffer);
        }
        out.reserve(width * height * 3 / 2);
        let row = padded_row(self.view);
        read_back(&self.device, &self.buffer, self.index, row, |padded| {
            out.extend_from_slice(&padded[..width]);
        })?;
        Ok(self.buffer)
    }
}

/// A render target with one of the planes.
struct Plane {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    frame: wgpu::BindGroup,
}

impl Nv12 {
    /// For the frames drawn into `frame`, which has the size of `view`, both sides even, and
    /// an sRGB format.
    pub(crate) fn new(device: &wgpu::Device, frame: &wgpu::TextureView, view: View) -> Nv12 {
        let (width, height) = (view.width, view.height);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nv12"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let plane = |entry_point, format, width, height| {
            Plane::new(device, &shader, frame, entry_point, format, (width, height))
        };
        Nv12 {
            luma: plane("fs_luma", wgpu::TextureFormat::R8Unorm, width, height),
            chroma: plane(
                "fs_chroma",
                wgpu::TextureFormat::Rg8Unorm,
                width / 2,
                height / 2,
            ),
        }
    }

    /// Adds to `encoder`, which draws the frame of this size, its conversion and the copy to
    /// `buffer`, made by [`buffer`].
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: View,
        buffer: &wgpu::Buffer,
    ) {
        let row = padded_row(view);
        self.luma.encode(encoder, buffer, 0, row);
        let start = u64::from(row) * u64::from(view.height);
        self.chroma.encode(encoder, buffer, start, row);
    }
}

impl Plane {
    fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        frame: &wgpu::TextureView,
        entry_point: &str,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
    ) -> Plane {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(entry_point),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry_point),
            layout: None,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(entry_point),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let frame = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(entry_point),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(frame),
            }],
        });
        Plane {
            view: texture.create_view(&Default::default()),
            texture,
            pipeline,
            frame,
        }
    }

    /// Fills the plane and copies it to `buffer` from `start` on.
    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        start: u64,
        padded_row: u32,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("nv12"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.frame, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: start,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::draw_list::DrawList;
    use crate::renderer::tests::gpu;
    use crate::renderer::{RenderOptions, Renderer};
    use fernim_core::prelude::*;
    use fernim_text::Text;
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    /// The first frame of a scene as RGBA, with straight alpha, and as NV12.
    fn both(config: SceneConfig, f: impl FnOnce(&mut Scene)) -> Option<(Vec<u8>, Vec<u8>)> {
        let gpu = gpu()?;
        let mut sc = Scene::new(config);
        f(&mut sc);
        let tl = sc.finish();
        let frame = tl.frame_at(0.0).unwrap();
        let mut renderer = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
        let rgba = renderer.render(&frame).unwrap().rgba;
        let list = DrawList::build(&frame, &renderer.view());
        let nv12 = renderer.nv12(&list, frame.background);
        assert_eq!(nv12.len(), rgba.len() / 4 * 3 / 2);
        // the conversion leaves the frame as it was
        assert_eq!(renderer.render(&frame).unwrap().rgba, rgba);
        Some((rgba, nv12))
    }

    fn sized(width: u32, height: u32) -> SceneConfig {
        SceneConfig {
            width,
            height,
            ..SceneConfig::default()
        }
    }

    /// Edges in every direction between strong colors, a gradient and text.
    fn everything(sc: &mut Scene) {
        let across = Paint::gradient(LEFT * 6.0, RIGHT * 6.0, [RED, GREEN, BLUE, WHITE]);
        let band = Rectangle::new(12.0, 2.0).stroke(WHITE, 0.0);
        sc.add(band.fill(across, 1.0).move_to(UP * 2.6));
        let square = Square::new(2.5).stroke(Color(0.0, 0.0, 1.0, 1.0), 3.0);
        let red = Color(1.0, 0.0, 0.0, 1.0);
        sc.add(square.fill(red, 1.0).move_to(LEFT * 4.0 + DOWN * 1.3));
        let circle = Circle::new(1.3).stroke(YELLOW, 6.0).fill(GREEN, 0.5);
        sc.add(circle.move_to(DOWN * 1.3));
        let text = Text::new("Élan numbers 0123").font_size(30.0);
        sc.add(text.move_to(RIGHT * 4.0 + DOWN * 1.3));
    }

    /// The luma and the two chroma values of a color of 0 to 255 per channel.
    fn bt709([r, g, b]: [f64; 3]) -> [f64; 3] {
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        [
            16.0 + luma * 219.0 / 255.0,
            128.0 + (b - luma) / 1.8556 * 224.0 / 255.0,
            128.0 + (r - luma) / 1.5748 * 224.0 / 255.0,
        ]
    }

    /// The NV12 of opaque `rgba`, by the formula, before it is rounded.
    fn converted(rgba: &[u8], width: usize) -> Vec<f64> {
        let height = rgba.len() / 4 / width;
        let at = |x: usize, y: usize| {
            let i = (y * width + x) * 4;
            [0, 1, 2].map(|c| f64::from(rgba[i + c]))
        };
        let mut out: Vec<f64> = (0..width * height)
            .map(|i| bt709(at(i % width, i / width))[0])
            .collect();
        for y in (0..height).step_by(2) {
            for x in (0..width).step_by(2) {
                let block = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                let mean = [0, 1, 2].map(|c| block.iter().map(|px| px[c]).sum::<f64>() / 4.0);
                out.extend(&bt709(mean)[1..]);
            }
        }
        out
    }

    fn assert_close(got: &[u8], want: &[f64], name: &str) {
        assert_eq!(got.len(), want.len(), "{name}");
        for (i, (got, want)) in got.iter().zip(want).enumerate() {
            let off = (f64::from(*got) - want).abs();
            assert!(off <= 1.0, "{name}: byte {i} is {got}, not {want}");
        }
    }

    /// `rgba` as ffmpeg converts it, with chroma of the mean of 2×2 pixels, or `None` (after
    /// printing the skip line) if there is no ffmpeg.
    fn ffmpeg(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
        let filter = "scale=out_color_matrix=bt709:out_range=tv:flags=area";
        let child = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba"])
            .args(["-s", &format!("{width}x{height}"), "-i", "pipe:0"])
            .args(["-vf", filter, "-pix_fmt", "nv12", "-f", "rawvideo", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            println!("skipping: ffmpeg not found");
            return None;
        };
        // it only writes once it has the whole frame
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(rgba).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{:?}", output.status);
        Some(output.stdout)
    }

    #[test]
    fn nv12_matches_ffmpeg() {
        for (width, height) in [(854, 480), (1920, 1080)] {
            let Some((rgba, nv12)) = both(sized(width, height), everything) else {
                return;
            };
            let Some(want) = ffmpeg(&rgba, width, height) else {
                return;
            };
            assert_eq!(nv12.len(), want.len());
            let pixels = (width * height) as usize;
            let worst = |range: std::ops::Range<usize>| {
                let pairs = nv12[range.clone()].iter().zip(&want[range]);
                pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
            };
            let (luma, chroma) = (worst(0..pixels), worst(pixels..want.len()));
            println!("nv12_matches_ffmpeg: {width}x{height}: luma {luma}, chroma {chroma}");
            assert!(luma <= 1 && chroma <= 1, "luma {luma}, chroma {chroma}");
        }
    }

    #[test]
    fn flat_colors_are_exact() {
        let primary = |r, g, b| Color(r, g, b, 1.0);
        for color in [
            primary(1.0, 1.0, 1.0),
            primary(0.0, 0.0, 0.0),
            primary(1.0, 0.0, 0.0),
            primary(0.0, 1.0, 0.0),
            primary(0.0, 0.0, 1.0),
            BLUE,
            YELLOW,
        ] {
            let config = SceneConfig {
                background: color,
                ..sized(16, 16)
            };
            let Some((rgba, nv12)) = both(config, |_| {}) else {
                return;
            };
            let sent = [color.0, color.1, color.2].map(|v| f64::from(v) * 255.0);
            let [y, cb, cr] = bt709(sent);
            let mut want = vec![y; 256];
            want.extend([cb, cr].repeat(64));
            assert_close(&nv12, &want, &format!("{color:?}, {:?}", &rgba[..4]));
        }
    }

    /// Rows of chroma with an odd number of values, and planes of one column or one row.
    #[test]
    fn odd_chroma_width() {
        for (width, height) in [(854, 480), (2, 180), (180, 2), (2, 2), (258, 6)] {
            let Some((rgba, nv12)) = both(sized(width, height), everything) else {
                return;
            };
            let name = format!("{width}x{height}");
            assert_close(&nv12, &converted(&rgba, width as usize), &name);
        }
    }

    /// The planes are converted whole, although the last thing that was drawn is cut.
    #[test]
    fn a_view_is_the_same_in_a_video() {
        let with_views = |sc: &mut Scene| {
            everything(sc);
            sc.add(Sphere::new(1.2).resolution(16, 8));
            for at in [LEFT * 5.5 + UP * 3.0, RIGHT * 3.3 + DOWN] {
                let mut near = Camera::default();
                (near.focus, near.height, near.phi) = (LEFT, 5.0, 0.4);
                let mut view = VItem::view(near, 5.01, 3.33);
                view.root_mut().fill(BLACK, 1.0).shift(at);
                sc.add(view);
            }
        };
        let Some((rgba, nv12)) = both(sized(320, 180), with_views) else {
            return;
        };
        assert_close(&nv12, &converted(&rgba, 320), "with views");
    }

    /// Half of the light over nothing is the same as over black.
    #[test]
    fn transparent_is_over_black() {
        let over = |alpha| {
            let config = SceneConfig {
                background: Color(0.0, 0.0, 0.0, alpha),
                ..sized(320, 180)
            };
            both(config, |sc| {
                let red = Color(1.0, 0.0, 0.0, 1.0);
                sc.add(Square::new(4.0).stroke(WHITE, 0.0).fill(red, 0.5));
            })
        };
        let (Some((_, over_nothing)), Some((_, over_black))) = (over(0.0), over(1.0)) else {
            return;
        };
        let black: Vec<f64> = over_black.iter().copied().map(f64::from).collect();
        assert_close(&over_nothing, &black, "over black");
        // half of the light is 188 of 255
        let red = bt709([188.0, 0.0, 0.0]);
        let (pixel, block) = (90 * 320 + 160, 320 * 180 + 45 * 320 + 160);
        assert_close(&over_nothing[pixel..=pixel], &red[..1], "red");
        assert_close(&over_nothing[block..block + 2], &red[1..], "red");
        assert_eq!(over_nothing[0], 16);
        assert_eq!(over_nothing[320 * 180..][..2], [128, 128]);
    }
}
