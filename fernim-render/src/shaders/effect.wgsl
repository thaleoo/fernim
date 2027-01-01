// What goes around the code of an effect, which has the function `effect`. It goes after it,
// so that the lines in an error are those of the effect.

struct EffectFrame {
    // in pixels
    size: vec2<f32>,
    // in seconds
    time: f32,
    // how much of the effect there is
    amount: f32,
}

@group(0) @binding(0) var<uniform> frame: EffectFrame;
@group(0) @binding(1) var effect_items: texture_2d<f32>;
@group(0) @binding(2) var effect_sampler: sampler;

// The color at a place, premultiplied and in linear light, of the image at its size or of one
// of those at half, a quarter... of it. Nothing is out of the image.
fn effect_light(uv: vec2<f32>, level: f32) -> vec4<f32> {
    let at = vec2<f32>(uv.x, 1.0 - uv.y);
    let color = textureSampleLevel(effect_items, effect_sampler, at, level);
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
    return select(vec4<f32>(0.0), color, inside);
}

fn effect_color(light: vec4<f32>) -> vec4<f32> {
    if light.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    let c = clamp(light.rgb / light.a, vec3<f32>(0.0), vec3<f32>(1.0));
    let curve = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return vec4<f32>(select(curve, c * 12.92, c <= vec3<f32>(0.0031308)), light.a);
}

fn image(uv: vec2<f32>) -> vec4<f32> {
    return effect_color(effect_light(uv, 0.0));
}

// The mean of a square around a place, with a side of `size` units of the frame.
fn soft_image(uv: vec2<f32>, size: f32) -> vec4<f32> {
    let pixels = max(size * frame.size.y / 8.0, 1.0);
    return effect_color(effect_light(uv, log2(pixels)));
}

// The point of the frame at a place, 8 units high and with the origin in the middle.
fn units(uv: vec2<f32>) -> vec2<f32> {
    return (uv - 0.5) * vec2<f32>(8.0 * frame.size.x / frame.size.y, 8.0);
}

fn place(p: vec2<f32>) -> vec2<f32> {
    return p / vec2<f32>(8.0 * frame.size.x / frame.size.y, 8.0) + 0.5;
}

struct EffectOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// A triangle that covers the image.
@vertex
fn effect_vertex(@builtin(vertex_index) i: u32) -> EffectOut {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0;
    return EffectOut(vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

@fragment
fn effect_fragment(v: EffectOut) -> @location(0) vec4<f32> {
    let made = clamp(effect(v.uv), vec4<f32>(0.0), vec4<f32>(1.0));
    let curve = pow((made.rgb + 0.055) / 1.055, vec3<f32>(2.4));
    let light = select(curve, made.rgb / 12.92, made.rgb <= vec3<f32>(0.04045));
    return mix(effect_light(v.uv, 0.0), vec4<f32>(light * made.a, made.a), frame.amount);
}
