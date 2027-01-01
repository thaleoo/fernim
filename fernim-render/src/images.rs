//! Images as a camera sees them, and their textures.

use crate::draw_list::{Command, DrawList};
use crate::mesh::out_of_view;
use crate::project::Lens;
use crate::tess::{decode_table, encode};
use crate::view::View;
use fernim_core::item::{Pixels, VItem};
use glam::DVec3;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// A texture that has not been used in this many frames is released.
const KEPT: u64 = 60;
/// How many bytes the textures can have before those that are not used are released sooner.
const BUDGET: u64 = 512 << 20;
/// How many samples an image seen from a side takes along its longest direction. With one,
/// what is far on an image that lies on the floor is a blur.
const ANISOTROPY: u16 = 16;
/// How far from the middle of a diagonal the other one may cross it, as a part of it, and
/// still be the middle: some rounding.
const MIDDLE: f64 = 1e-6;
/// And how near to its end while the corners are those of an image in perspective.
const END: f64 = 1e-4;

/// A corner of an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImageVertex {
    /// Where it is for the GPU, not divided by `w`.
    pub clip: [f32; 4],
    /// Which place of the image it is, from 0 to 1 and from the upper left corner, times
    /// the third number: see [`weights`].
    pub place: [f32; 3],
    pub opacity: f32,
}

impl ImageVertex {
    /// Size in bytes of one as written by `DrawList::write_image_bytes`: position 16,
    /// place 12, opacity 4.
    pub const STRIDE: usize = 32;

    /// What the GPU gets, in the order of its fields.
    pub fn words(&self) -> [u32; Self::STRIDE / 4] {
        let f = f32::to_bits;
        let Self {
            clip: [x, y, z, w],
            place: [u, v, weight],
            opacity,
        } = *self;
        [f(x), f(y), f(z), f(w), f(u), f(v), f(weight), f(opacity)]
    }
}

/// Whether `item`, an image, can be drawn.
pub(crate) fn draws(item: &VItem) -> bool {
    item.points.len() == 4
        && item.points.iter().all(|p| p.is_finite())
        && item.has_fill()
        && item.fill.opacity.is_finite()
}

/// What the place of each corner in the image is multiplied by, so that inside of any
/// convex quadrilateral the image is seen as a rectangle in perspective is, without a
/// crease along the diagonal. All are 1 in a parallelogram.
///
/// They are 1 too if the corners make no such figure.
fn weights([a, b, c, d]: [DVec3; 4]) -> [f64; 4] {
    // where each diagonal is nearest to the other, as a part of it
    let (u, v, gap) = (c - a, d - b, a - b);
    let (uu, vv, uv) = (u.length_squared(), v.length_squared(), u.dot(v));
    let det = uu * vv - uv * uv;
    let s = (uv * v.dot(gap) - vv * u.dot(gap)) / det;
    let t = (uu * v.dot(gap) - uv * u.dot(gap)) / det;
    let is_middle = |s: f64| (s - 0.5).abs() <= MIDDLE;
    let is_inside = |s: f64| (END..=1.0 - END).contains(&s);
    if is_middle(s) && is_middle(t) || !is_inside(s) || !is_inside(t) {
        return [1.0; 4];
    }
    [1.0 - s, 1.0 - t, s, t].map(|part| 0.5 / part)
}

impl DrawList {
    /// Appends `item`, an image of these `pixels` that can be drawn, as seen through
    /// `lens`.
    pub(crate) fn append_image(
        &mut self,
        item: &VItem,
        pixels: &Arc<Pixels>,
        lens: &Lens,
        view: &View,
    ) {
        let corners = [0, 1, 2, 3].map(|i| lens.place(item.points[i]));
        let weights = weights(corners);
        let opacity = item.fill.opacity.clamp(0.0, 1.0);
        let vertices = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let vertices = std::array::from_fn::<_, 4, _>(|i| {
            let ((x, y), weight) = (vertices[i], weights[i]);
            ImageVertex {
                clip: lens.clip(corners[i], 0.0, view),
                place: [x * weight, y * weight, weight].map(|v| v as f32),
                opacity,
            }
        });
        let clips = vertices.map(|v| v.clip);
        let is_finite = clips.as_flattened().iter().all(|v| v.is_finite());
        if !is_finite || out_of_view(clips.iter(), lens, view) {
            return;
        }
        let image = self.image_of(pixels);
        let first = self.image_vertices.len() as u32;
        self.image_vertices.extend(vertices);
        let start = self.indices.len();
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        self.draw_from(start, |range| Command::Image { range, image });
    }

    /// Which one of the images of the list has these pixels.
    pub(crate) fn image_of(&mut self, pixels: &Arc<Pixels>) -> usize {
        let known = self.images.iter().position(|p| Arc::ptr_eq(p, pixels));
        known.unwrap_or_else(|| {
            self.images.push(pixels.clone());
            self.images.len() - 1
        })
    }
}

/// The size of the next level of a texture.
fn half((width, height): (u32, u32)) -> (u32, u32) {
    ((width / 2).max(1), (height / 2).max(1))
}

/// The sizes of all the levels of a texture, from that of the whole one.
fn levels(size: (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    let next = |size: &(u32, u32)| (*size != (1, 1)).then(|| half(*size));
    std::iter::successors(Some(size), next)
}

/// How many bytes a texture of this size has, with all its levels.
fn weight(size: (u32, u32)) -> u64 {
    let texels = |(width, height)| u64::from(width) * u64::from(height);
    levels(size).map(|level| texels(level) * 4).sum()
}

/// The size of an image in a device whose textures have at most `max` texels on a side.
fn fitted((width, height): (u32, u32), max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let side = |side: u32| (u64::from(side) * u64::from(max) / u64::from(longest)).max(1) as u32;
    (side(width), side(height))
}

/// The bytes of `pixels` as a texture has them: premultiplied in linear light, and then
/// encoded in sRGB. Those of an opaque image are the same.
fn premultiplied(pixels: &Pixels) -> Cow<'_, [u8]> {
    let bytes = pixels.rgba();
    let is_opaque = |some: &[u8]| some.chunks_exact(4).fold(255, |all, p| all & p[3]) == 255;
    if bytes.par_chunks(1 << 16).all(is_opaque) {
        return bytes.into();
    }
    let decode = decode_table();
    let mut out = bytes.to_vec();
    out.par_chunks_exact_mut(4).for_each(|p| {
        let alpha = f32::from(p[3]) / 255.0;
        if alpha < 1.0 {
            for c in &mut p[..3] {
                *c = encode(decode[usize::from(*c)] * alpha);
            }
        }
    });
    out.into()
}

/// Which of `count` texels each of `smaller` covers: the first one, and how much of it and
/// of those after it, as parts of the whole.
fn covered(count: u32, smaller: u32) -> Vec<(usize, Vec<f32>)> {
    let size = f64::from(count) / f64::from(smaller);
    let span = |i: u32| {
        let (from, to) = (f64::from(i) * size, f64::from(i + 1) * size);
        let first = from as usize;
        let last = (to.ceil() as usize).min(count as usize);
        let part = |k: usize| (to.min((k + 1) as f64) - from.max(k as f64)).max(0.0) / size;
        (first, (first..last).map(|k| part(k) as f32).collect())
    };
    (0..smaller).map(span).collect()
}

/// The texels of a smaller level: the mean, in linear light, of what each covers.
fn shrink(texels: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    if from == (to.0 * 2, to.1 * 2) {
        return halved(texels, to);
    }
    let decode = decode_table();
    let (columns, rows) = (covered(from.0, to.0), covered(from.1, to.1));
    let (row, new_row) = (from.0 as usize * 4, to.0 as usize * 4);
    let mut out = vec![0; new_row * to.1 as usize];
    let lines = out.par_chunks_exact_mut(new_row).zip(&rows);
    lines.for_each(|(line, (first_row, parts))| {
        let sources = texels[first_row * row..].chunks_exact(row).zip(parts);
        for (texel, (first, across)) in line.chunks_exact_mut(4).zip(&columns) {
            let mut sum = [0.0_f32; 4];
            for (source, down) in sources.clone() {
                for (p, part) in source[first * 4..].chunks_exact(4).zip(across) {
                    let part = part * down;
                    for c in 0..3 {
                        sum[c] += decode[usize::from(p[c])] * part;
                    }
                    sum[3] += f32::from(p[3]) * part;
                }
            }
            for c in 0..3 {
                texel[c] = encode(sum[c]);
            }
            texel[3] = sum[3].round() as u8;
        }
    });
    out
}

/// What [`shrink`] gives, to the last bit, from an image that is twice as large as `to` on both
/// sides. For each frame of a video there are several of them.
fn halved(texels: &[u8], to: (u32, u32)) -> Vec<u8> {
    let decode = decode_table();
    let new_row = to.0 as usize * 4;
    let mut out = vec![0; new_row * to.1 as usize];
    let pairs = texels.par_chunks_exact(new_row * 4);
    let lines = out.par_chunks_exact_mut(new_row).zip(pairs);
    lines.with_min_len(16).for_each(|(line, pair)| {
        let (up, down) = pair.split_at(new_row * 2);
        let four = up.chunks_exact(8).zip(down.chunks_exact(8));
        for (texel, (up, down)) in line.chunks_exact_mut(4).zip(four) {
            for c in 0..3 {
                let light = |byte: u8| decode[usize::from(byte)] * 0.25;
                let sum = light(up[c]) + light(up[c + 4]) + light(down[c]) + light(down[c + 4]);
                texel[c] = encode(sum);
            }
            let sum = [up[3], up[7], down[3], down[7]].map(u32::from);
            texel[3] = ((sum.iter().sum::<u32>() + 2) / 4) as u8;
        }
    });
    out
}

/// A texture on the GPU.
struct Texture {
    /// It does not keep the pixels, only their address, that no others can have while this
    /// is here.
    pixels: Weak<Pixels>,
    group: wgpu::BindGroup,
    /// How many bytes it has.
    weight: u64,
    /// The last frame that had it.
    used: u64,
}

/// The textures of the images that were drawn not long ago.
pub(crate) struct Textures {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// By the address of their pixels.
    alive: HashMap<usize, Texture>,
    /// How many frames there have been.
    frame: u64,
    /// How many texels a side can have.
    max_side: u32,
    /// How many bytes all of them can have, if the images of the frame need no more.
    budget: u64,
}

fn address(pixels: &Arc<Pixels>) -> usize {
    Arc::as_ptr(pixels) as usize
}

impl Textures {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("image"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        // at the edges there is nothing of the other side
        let edge = wgpu::AddressMode::ClampToEdge;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("image"),
            address_mode_u: edge,
            address_mode_v: edge,
            address_mode_w: edge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        Self {
            layout,
            sampler,
            alive: HashMap::new(),
            frame: 0,
            max_side: device.limits().max_texture_dimension_2d,
            budget: BUDGET,
        }
    }

    /// Starts a frame with these images: releases what has not been used for a while, or
    /// takes the place that others need, and uploads those that are new.
    pub fn start(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, images: &[Arc<Pixels>]) {
        self.frame += 1;
        let mut new = Vec::new();
        for pixels in images {
            match self.alive.get_mut(&address(pixels)) {
                Some(texture) => texture.used = self.frame,
                None => new.push(pixels),
            }
        }
        self.release(new.iter().map(|p| weight(self.fitted(p))).sum());
        for pixels in new {
            let texture = Texture {
                pixels: Arc::downgrade(pixels),
                group: self.upload(device, queue, pixels),
                weight: weight(self.fitted(pixels)),
                used: self.frame,
            };
            self.alive.insert(address(pixels), texture);
        }
    }

    /// Releases those whose pixels are nowhere any more, as the last frames of a video, and what
    /// has not been used for a while, and then the oldest ones until there is
    /// place for `more` bytes. Those of this frame stay, whatever they need.
    fn release(&mut self, more: u64) {
        let frame = self.frame;
        (self.alive).retain(|_, t| frame - t.used < KEPT && t.pixels.strong_count() > 0);
        let mut total = more + self.alive.values().map(|t| t.weight).sum::<u64>();
        let unused = self.alive.iter().filter(|(_, t)| t.used < frame);
        let mut unused: Vec<_> = unused.map(|(key, t)| (t.used, *key)).collect();
        unused.sort_unstable();
        for (_, key) in unused {
            if total <= self.budget {
                break;
            }
            total -= self.alive.remove(&key).map_or(0, |t| t.weight);
        }
    }

    /// The size of the texture of these pixels.
    fn fitted(&self, pixels: &Pixels) -> (u32, u32) {
        fitted((pixels.width(), pixels.height()), self.max_side)
    }

    /// The bind group of an image of this frame.
    pub fn group(&self, pixels: &Arc<Pixels>) -> Option<&wgpu::BindGroup> {
        self.alive.get(&address(pixels)).map(|t| &t.group)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.alive.len()
    }

    /// How many frames there have been.
    #[cfg(test)]
    pub fn frames(&self) -> u64 {
        self.frame
    }

    /// As if a texture could not have more on a side.
    #[cfg(test)]
    pub fn limit(&mut self, max_side: u32) {
        self.max_side = max_side;
    }

    /// As if this were the most bytes that textures can have.
    #[cfg(test)]
    pub fn budget(&mut self, budget: u64) {
        self.budget = budget;
    }

    fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pixels: &Pixels,
    ) -> wgpu::BindGroup {
        let whole = (pixels.width(), pixels.height());
        let mut size = self.fitted(pixels);
        let mut texels = premultiplied(pixels);
        if size != whole {
            texels = shrink(&texels, whole, size).into();
        }
        let extent = |(width, height)| wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image"),
            size: extent(size),
            mip_level_count: levels(size).count() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, next) in (0..).zip(levels(size)) {
            if level > 0 {
                texels = shrink(&texels, size, next).into();
                size = next;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.0 * 4),
                    rows_per_image: Some(size.1),
                },
                extent(size),
            );
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tess::linear_to_srgb;
    use fernim_core::item::Pixels;

    fn pixels(width: u32, height: u32, rgba: Vec<u8>) -> Pixels {
        Pixels::from_rgba(width, height, rgba).unwrap()
    }

    #[test]
    fn bytes_go_back_to_themselves() {
        for (i, linear) in decode_table().iter().enumerate() {
            assert_eq!(usize::from(encode(*linear)), i);
        }
        assert_eq!([-1.0, 2.0, f32::NAN].map(encode), [0, 255, 0]);
    }

    #[test]
    fn colors_are_premultiplied_in_linear_light() {
        let opaque = pixels(2, 1, vec![1, 2, 3, 255, 250, 0, 9, 255]);
        assert!(matches!(premultiplied(&opaque), Cow::Borrowed(b) if b == opaque.rgba()));
        let clear = pixels(3, 1, vec![9, 8, 7, 255, 255, 0, 99, 0, 255, 255, 0, 51]);
        let fifth = (linear_to_srgb(0.2) * 255.0).round() as u8;
        let want = [9, 8, 7, 255, 0, 0, 0, 0, fifth, fifth, 0, 51];
        assert_eq!(premultiplied(&clear)[..], want);
    }

    /// Each texel has the same part in all, also when the sides are odd.
    #[test]
    fn a_smaller_level_has_the_light_of_all() {
        for (count, smaller) in [(2, 1), (3, 1), (7, 3), (8, 4), (1, 1), (5, 5), (8000, 4099)] {
            let mut parts = vec![0.0; count as usize];
            for (first, own) in covered(count, smaller) {
                assert!((own.iter().sum::<f32>() - 1.0).abs() < 1e-5);
                for (i, part) in own.iter().enumerate() {
                    parts[first + i] += part;
                }
            }
            let each = smaller as f32 / count as f32;
            let is_fair = parts.iter().all(|p| (p - each).abs() < 1e-4);
            assert!(is_fair, "{count}, {smaller}");
        }
        // half of the light, not half of the bytes
        let half = (linear_to_srgb(0.5) * 255.0).round() as u8;
        let texels = [[255; 4], [0; 4]].concat();
        assert_eq!(shrink(&texels, (2, 1), (1, 1)), [half, half, half, 128]);
        let plain = [7, 70, 200, 255];
        let many = plain.repeat(35);
        assert_eq!(shrink(&many, (7, 5), (3, 2)), plain.repeat(6));
    }

    #[test]
    fn a_half_is_the_same_as_any_other_size() {
        // each byte follows from the last one, without an order
        let next = |x: &u32| Some(x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
        let bytes = std::iter::successors(Some(7), next).map(|x| (x >> 24) as u8);
        let texels: Vec<u8> = bytes.take(64 * 48 * 4).collect();
        let whole = |x: u32, y: u32| (y * 64 + x) as usize * 4;
        let half = shrink(&texels, (64, 48), (32, 24));
        for (i, texel) in half.chunks_exact(4).enumerate() {
            let (x, y) = (i as u32 % 32 * 2, i as u32 / 32 * 2);
            let four = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            let four = four.map(|(x, y)| whole(x, y));
            for c in 0..3 {
                let light = four.map(|p| decode_table()[usize::from(texels[p + c])] * 0.25);
                assert_eq!(texel[c], encode(light.iter().fold(0.0, |sum, l| sum + l)));
            }
            let alpha = four.map(|p| f32::from(texels[p + 3]) * 0.25);
            assert_eq!(texel[3], alpha.iter().sum::<f32>().round() as u8);
        }
    }

    #[test]
    fn what_does_not_fit_keeps_its_shape() {
        assert_eq!(fitted((8192, 4096), 8192), (8192, 4096));
        assert_eq!(fitted((8192, 4096), 2048), (2048, 1024));
        assert_eq!(fitted((8000, 1), 2048), (2048, 1));
        let sizes: Vec<_> = levels((5, 2)).collect();
        assert_eq!(sizes, [(5, 2), (2, 1), (1, 1)]);
        assert_eq!(weight((5, 2)), 4 * (10 + 2 + 1));
    }

    #[test]
    fn the_weights_are_those_of_perspective() {
        let at = |x: f64, y: f64| DVec3::new(x, y, 0.3);
        // a parallelogram needs none
        let slanted = [at(0.0, 1.0), at(2.0, 1.5), at(3.0, 0.5), at(1.0, 0.0)];
        assert_eq!(weights(slanted), [1.0; 4]);
        // a rectangle seen from a side: what is farther is divided by more
        let w = [1.0, 2.0, 2.0, 1.0];
        let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let seen = std::array::from_fn(|i| at(corners[i].0 / w[i], corners[i].1 / w[i]));
        let got = weights(seen);
        // only what is between them matters
        for i in 0..4 {
            let ratio = got[i] / got[0] * w[i] / w[0];
            assert!((ratio - 1.0).abs() < 1e-9, "{got:?}");
        }
        // crossed, with a corner inside the others, or without area
        for wrong in [
            [at(0.0, 0.0), at(1.0, 1.0), at(1.0, 0.0), at(0.0, 1.0)],
            [at(0.0, 0.0), at(4.0, 0.0), at(1.0, 1.0), at(0.0, 4.0)],
            [at(0.0, 0.0), at(1.0, 0.0), at(2.0, 0.0), at(3.0, 0.0)],
            [at(1.0, 1.0); 4],
        ] {
            assert_eq!(weights(wrong), [1.0; 4], "{wrong:?}");
        }
    }
}
