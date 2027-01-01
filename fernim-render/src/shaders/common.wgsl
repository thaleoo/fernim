// What the shaders of flat items and of meshes share. The Rgba8UnormSrgb target
// encodes linear light to sRGB. Gradients are converted to linear light here,
// because their colors are blended in sRGB.

struct Uniforms {
    view_proj: mat4x4<f32>,
}

struct Stop {
    // sRGB, not premultiplied
    color: vec4<f32>,
    at: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> stops: array<Stop>;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let curve = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(curve, c / 12.92, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let curve = 1.055 * pow(max(c, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(curve, c * 12.92, c <= vec3<f32>(0.0031308));
}

// The color at `t` of the gradient with `count` stops from `first`, in linear
// light and premultiplied by its alpha times `alpha`.
fn gradient(t: f32, first: u32, count: u32, alpha: f32) -> vec4<f32> {
    let color = gradient_color(t, first, count);
    let a = color.a * alpha;
    return vec4<f32>(srgb_to_linear(color.rgb) * a, a);
}

// The same as its stops have it: in sRGB, and not premultiplied.
fn gradient_color(t: f32, first: u32, count: u32) -> vec4<f32> {
    // how many stops are at `t` or before
    var low = 0u;
    var high = count;
    while low < high {
        let middle = (low + high) / 2u;
        if stops[first + middle].at <= t {
            low = middle + 1u;
        } else {
            high = middle;
        }
    }
    if low == 0u {
        return stops[first].color;
    }
    if low == count {
        return stops[first + count - 1u].color;
    }
    let a = stops[first + low - 1u];
    let b = stops[first + low];
    return mix(a.color, b.color, (t - a.at) / (b.at - a.at));
}

