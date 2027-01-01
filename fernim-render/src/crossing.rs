//! Items that cross each other where one of them is seen through the other.
//!
//! No order is right for them, so it is found for each sample of the image. They are drawn a few
//! times, each time only what is the next one from the back: first how deep that is, and then its
//! colors over what there is already. What is in the same place, as the letters on a plane, goes
//! together and in the order of the list.
//!
//! The same is done with a surface that crosses itself.
//!
//! How many times depends on how many things are seen one over the other, which is counted at
//! some points. If there are more somewhere, those that are left, which are the nearest, go in the
//! order of the list.

use crate::draw_list::{Command, DrawList};
use crate::view::View;
use fernim_core::scene::FRAME_HEIGHT;
use glam::Vec2;

/// More times than this it is not looked for the next one from the back.
const MOST: u32 = 7;
/// At how many points on a side it is counted how many things there are.
const POINTS: usize = 48;

/// Some items that cross each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Crossing {
    /// What draws them, from back to front if they did not cross, and which of `wholes` each one
    /// is of. What is behind it is not seen.
    pub drawn: Vec<(Command, Option<usize>)>,
    /// The depth of solids that fade together, whose near side is the only one that is seen.
    pub wholes: Vec<Vec<Command>>,
    /// How many times to look for the next one from the back, before what is left.
    pub layers: u32,
}

/// What the shaders of what is drawn have, after which those of [`SHADER`] come: whether it is a
/// mesh, more arguments of the entry points, and what gives the color and only its alpha.
pub(crate) struct Colors {
    pub is_mesh: bool,
    pub more: &'static str,
    /// It is known before anything is discarded, so that a texture can be read.
    pub base: &'static str,
    /// From the `base`.
    pub color: &'static str,
}

/// The depth of each sample. That of `clip` is of some place of the pixel, which Direct3D and Metal
/// choose, and there what is on the same plane could be at two depths.
const OF_SAMPLES: &str = "
@vertex
fn vs_main(v: VsIn) -> VsOut {
    var out = plain(v);
    out.deep = out.clip.zw;
    return out;
}

fn place(v: VsOut) -> vec4<f32> {
    return vec4<f32>(v.clip.xy, v.deep.x / v.deep.y, v.clip.w);
}
";

/// The same where a pixel has only one.
const OF_PIXELS: &str = "
const sample = 0u;

fn place(v: VsOut) -> vec4<f32> {
    return v.clip;
}
";

/// In which of the groups the depths are, and of what.
const DEPTHS: &str = "
struct Peel {
    // whether there are: what is opaque, the last one that was drawn, this one, and a whole
    has: vec4<u32>,
    // how far back a surface goes for each unit that its depth changes from a pixel to another
    back: vec4<f32>,
}
@group(GROUP) @binding(0) var<uniform> peel: Peel;
@group(GROUP) @binding(1) var opaque_depth: DEPTH;
@group(GROUP) @binding(2) var last_depth: DEPTH;
@group(GROUP) @binding(3) var this_depth: DEPTH;
@group(GROUP) @binding(4) var whole_depth: DEPTH;

// The depth of what is at `at`, and how much another may differ and be in the same place. More
// is nearer.
fn own_depth(at: vec4<f32>) -> vec2<f32> {
    let change = max(abs(dpdx(at.z)), abs(dpdy(at.z)));
    let back = select(0.0, change * peel.back.x, IS_MESH);
    return vec2<f32>(at.z - back, 1e-6 + 0.02 * change);
}

// Whether it is seen and was not drawn yet.
fn is_left(at: vec4<f32>, own: vec2<f32>, index: u32) -> bool {
    let pixel = vec2<i32>(at.xy);
    let i = i32(index);
    if peel.has.x == 1u && own.x < textureLoad(opaque_depth, pixel, i) {
        return false;
    }
    if peel.has.y == 1u && own.x <= textureLoad(last_depth, pixel, i) + own.y {
        return false;
    }
    // what is on a solid may go a bit into it
    let slack = 1e-6 + 100.0 * (own.y - 1e-6);
    return peel.has.w == 0u || at.z >= textureLoad(whole_depth, pixel, i) - slack;
}

@fragment
fn fs_layer(v: VsOut MORE SAMPLE) -> @builtin(frag_depth) f32 {
    let at = place(v);
    let own = own_depth(at);
    let base = BASE;
    if base.a <= 0.0 || !is_left(at, own, sample) {
        discard;
    }
    return clamp(own.x, 0.0, 1.0);
}

@fragment
fn fs_peel(v: VsOut MORE SAMPLE) -> @location(0) vec4<f32> {
    let at = place(v);
    let own = own_depth(at);
    let base = BASE;
    if !is_left(at, own, sample) {
        discard;
    }
    if peel.has.z == 1u && own.x > textureLoad(this_depth, vec2<i32>(at.xy), i32(sample)) + own.y {
        discard;
    }
    return COLOR;
}
";

/// The shader of the class of things that `source` draws, with the entry points `fs_layer`, which
/// finds how deep the next one is, and `fs_peel`, which draws it. The depths are in `group`.
pub(crate) fn shader(source: &str, colors: &Colors, group: u32, samples: u32) -> String {
    let (depth, sample) = match samples {
        1 => ("texture_depth_2d", ""),
        _ => (
            "texture_depth_multisampled_2d",
            ", @builtin(sample_index) sample: u32",
        ),
    };
    let depths = DEPTHS
        .replace("GROUP", &group.to_string())
        .replace("DEPTH", depth)
        .replace("IS_MESH", &colors.is_mesh.to_string())
        .replace("SAMPLE", sample)
        .replace("MORE", colors.more)
        .replace("BASE", colors.base)
        .replace("COLOR", colors.color);
    if samples == 1 {
        return format!("{source}{OF_PIXELS}{depths}");
    }
    let deep =
        "struct VsOut {\n    @location(8) @interpolate(perspective, sample) deep: vec2<f32>,";
    let source = source
        .replace("struct VsOut {", deep)
        .replace("return VsOut(", "return VsOut(vec2<f32>(), ")
        .replace("@vertex\nfn vs_main(", "fn plain(");
    format!("{source}{OF_SAMPLES}{depths}")
}

/// What the shaders know besides the depths, as they have it.
pub(crate) fn uniform(has: [bool; 4], back: f32) -> Vec<u8> {
    let has = has.map(u32::from);
    let back = [back, 0.0, 0.0, 0.0].map(f32::to_bits);
    has.iter()
        .chain(&back)
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

impl DrawList {
    /// How many times to look for the next one from the back in what these commands draw.
    pub(crate) fn layers<'a>(
        &self,
        commands: impl Iterator<Item = &'a Command>,
        view: &View,
    ) -> u32 {
        let half = Vec2::new(view.frame_width(), FRAME_HEIGHT) / 2.0;
        let mut triangles: Vec<[Vec2; 3]> = Vec::new();
        for command in commands {
            let at = |[x, y, _, w]: [f32; 4]| Vec2::new(x, y) / w;
            let corner = |i: u32| {
                let i = i as usize;
                match command {
                    Command::Flat(_) => {
                        let [x, y, ..] = self.vertices[i].pos;
                        Vec2::new(x, y) / half
                    }
                    Command::Image { .. } => at(self.image_vertices[i].clip),
                    _ => at(self.mesh_vertices[i].clip),
                }
            };
            match command {
                Command::Flat(range)
                | Command::Image { range, .. }
                | Command::Mesh { range, .. } => {
                    let indices = &self.indices[range.start as usize..range.end as usize];
                    let corners = indices.as_chunks::<3>().0.iter();
                    triangles.extend(corners.map(|t| t.map(corner)));
                }
                Command::Dots(range) => {
                    for dot in &self.dots[range.start as usize..range.end as usize] {
                        let (middle, reach) = (at(dot.clip), Vec2::from(dot.reach));
                        let (lo, hi) = (middle - reach, middle + reach);
                        let (a, b) = (Vec2::new(hi.x, lo.y), Vec2::new(lo.x, hi.y));
                        triangles.extend([[lo, a, hi], [lo, hi, b]]);
                    }
                }
                _ => {}
            }
        }
        deepest(&triangles).min(MOST)
    }
}

/// How many of these triangles there are, at most, at one of some points of the image.
fn deepest(triangles: &[[Vec2; 3]]) -> u32 {
    let corners = triangles.as_flattened().iter().filter(|p| p.is_finite());
    let nothing = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    let (lo, hi) = corners.fold(nothing, |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let (lo, hi) = (lo.max(Vec2::NEG_ONE), hi.min(Vec2::ONE));
    if !lo.cmplt(hi).all() {
        return 0;
    }
    let step = (hi - lo) / POINTS as f32;
    let mut counts = vec![0_u32; POINTS * POINTS];
    for triangle in triangles {
        // in steps, with the points in the middle of each one
        let [a, b, c] = triangle.map(|p| (p - lo) / step - 0.5);
        let (first, last) = (a.min(b).min(c).ceil(), a.max(b).max(c).floor());
        let most = (POINTS - 1) as f32;
        let (first, last) = (first.max(Vec2::ZERO), last.min(Vec2::splat(most)));
        if !first.cmple(last).all() {
            continue;
        }
        let side = |p: Vec2, q: Vec2, at: Vec2| (q - p).perp_dot(at - p) > 0.0;
        for y in first.y as usize..=last.y as usize {
            for x in first.x as usize..=last.x as usize {
                let at = Vec2::new(x as f32, y as f32);
                let sides = [side(a, b, at), side(b, c, at), side(c, a, at)];
                if sides == [true; 3] || sides == [false; 3] {
                    counts[y * POINTS + x] += 1;
                }
            }
        }
    }
    counts.into_iter().max().unwrap_or(0)
}
