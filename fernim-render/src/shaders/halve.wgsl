// Draws an image at half its size: each pixel is the mean of four.

@group(0) @binding(1) var whole: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

struct HalveOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> HalveOut {
    let place = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0;
    return HalveOut(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), place);
}

@fragment
fn fs_main(v: HalveOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(whole, smooth_sampler, v.place, 0.0);
}
