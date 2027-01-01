// Vertex colors arrive already in linear light (converted once on the CPU), except
// those of gradients.

struct VsIn {
    // x and y in the frame, depth and w
    @location(0) pos: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) aa: vec2<f32>,
    @location(3) t: f32,
    @location(4) stops: vec2<u32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    // (d * w, hw, w). All is interpolated with perspective, and the first over the
    // last is d as if it were not, which OpenGL ES cannot be asked for.
    @location(1) aa: vec3<f32>,
    @location(2) t: f32,
    @location(3) @interpolate(flat) stops: vec2<u32>,
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var out: VsOut;
    let p = u.view_proj * vec4<f32>(v.pos.xy, 0.0, 1.0);
    let w = v.pos.w;
    out.clip = vec4<f32>(p.xy * w, v.pos.z * w, w);
    out.color = v.color;
    out.aa = vec3<f32>(v.aa.x * w, v.aa.y, w);
    out.t = v.t;
    out.stops = v.stops;
    return out;
}

// `aa = (d * w, hw, w)`. Fills have hw < 0 and full coverage. Strokes carry the
// signed distance d from the centerline in pixels and the true half width hw;
// their geometry reaches hw + 0.5, so coverage falls from 1 at hw - 0.5 to 0
// at hw + 0.5, passing 0.5 at the true edge. The color is premultiplied, so
// all four components scale.
fn colors(v: VsOut) -> vec4<f32> {
    var color = v.color;
    if v.stops.y > 0u {
        color = gradient(v.t, v.stops.x, v.stops.y, v.color.a);
    }
    if v.aa.y < 0.0 {
        return color;
    }
    let d = v.aa.x / v.aa.z;
    let coverage = clamp(v.aa.y + 0.5 - abs(d), 0.0, 1.0);
    return color * coverage;
}

@fragment
fn fs_main(v: VsOut) -> @location(0) vec4<f32> {
    return colors(v);
}
