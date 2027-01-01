// What casts shadows, as a light sees it. Only the depth is kept.

@group(0) @binding(0) var<uniform> to_image: mat4x4<f32>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) alpha: f32,
}

// Where it is in the scene, and how opaque.
@vertex
fn vs_main(@location(0) v: vec4<f32>) -> VsOut {
    return VsOut(to_image * vec4<f32>(v.xyz, 1.0), v.w);
}

// What is seen through leaves some pixels without it, evenly, which the blur of the shadow
// turns into a lighter one.
@fragment
fn fs_main(v: VsOut) {
    let x = vec2<u32>(v.clip.xy);
    let y = x.x ^ x.y;
    let order = ((y & 1u) << 3u) | ((x.y & 1u) << 2u) | (y & 2u) | ((x.y & 2u) >> 1u);
    if v.alpha <= (f32(order) + 0.5) / 16.0 {
        discard;
    }
}
