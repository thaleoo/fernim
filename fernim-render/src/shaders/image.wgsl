// Images. The texture has linear light, premultiplied by its alpha, once it is decoded,
// so it can be blended with what is next to it at an edge or in a smaller level.

@group(1) @binding(0) var pixels: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;

struct VsIn {
    @location(0) clip: vec4<f32>,
    // The place in the image, from 0 to 1, times the third. That one is what a point of
    // the image is divided by when it is not seen as a parallelogram.
    @location(1) place: vec3<f32>,
    @location(2) opacity: f32,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) opacity: f32,
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    return VsOut(v.clip, v.place, v.opacity);
}

fn colors(v: VsOut) -> vec4<f32> {
    return textureSample(pixels, smoothly, v.place.xy / v.place.z) * v.opacity;
}

@fragment
fn fs_main(v: VsOut) -> @location(0) vec4<f32> {
    return colors(v);
}
