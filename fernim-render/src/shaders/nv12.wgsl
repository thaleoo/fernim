// The two planes of NV12, with the BT.709 matrix and limited range. The frame has
// premultiplied colors, so without their alpha they are those over black.

@group(0) @binding(0) var frame: texture_2d<f32>;

// How much of the luma is red, green and blue.
const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);

// A triangle that covers the target.
@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    return vec4<f32>(corner * 4.0 - 1.0, 0.0, 1.0);
}

// The bytes of a pixel, 0 to 255. Reading the texture gives linear light, and the matrix
// is for the values encoded in sRGB: they are encoded again, and rounded to be the same.
fn stored(at: vec2<u32>) -> vec3<f32> {
    let c = textureLoad(frame, at, 0).rgb;
    let curve = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return round(select(curve, c * 12.92, c <= vec3<f32>(0.0031308)) * 255.0);
}

// The nearest byte to `v`, as a target of 8 bits takes it.
fn byte(v: vec2<f32>) -> vec2<f32> {
    return floor(v + 0.5) / 255.0;
}

@fragment
fn fs_luma(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let y = 16.0 + dot(stored(vec2<u32>(at.xy)), LUMA) * 219.0 / 255.0;
    return vec4<f32>(byte(vec2<f32>(y)), 0.0, 1.0);
}

// The mean of 2×2 pixels.
@fragment
fn fs_chroma(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let first = vec2<u32>(at.xy) * 2u;
    let sum = stored(first)
        + stored(first + vec2<u32>(1u, 0u))
        + stored(first + vec2<u32>(0u, 1u))
        + stored(first + vec2<u32>(1u, 1u));
    let mean = sum / 4.0;
    // blue and red without the luma, from -1 to 1 times 127.5
    let difference = (mean.br - dot(mean, LUMA)) / (2.0 * (1.0 - LUMA.br));
    return vec4<f32>(byte(128.0 + difference * 224.0 / 255.0), 0.0, 1.0);
}
