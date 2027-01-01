// Discs that face the camera: an instance each, with two triangles around it.

struct VsIn {
    @builtin(vertex_index) index: u32,
    // its center
    @location(0) clip: vec4<f32>,
    // in linear light and premultiplied, except those of gradients
    @location(1) color: vec4<f32>,
    // from the center to the sides of the square around it, as parts of half the frame
    @location(2) reach: vec2<f32>,
    // the radius of the disc and half the side of the square, in pixels
    @location(3) size: vec2<f32>,
    @location(4) t: f32,
    @location(5) stops: vec2<u32>,
    // how much of a light is in its middle, or 0 for an even disc
    @location(6) glow: f32,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    // from the center, in pixels
    @location(1) offset: vec2<f32>,
    @location(2) @interpolate(flat) radius: f32,
    @location(3) @interpolate(flat) t: f32,
    @location(4) @interpolate(flat) stops: vec2<u32>,
    @location(5) @interpolate(flat) glow: f32,
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    // a bit for each vertex: whether it is at the right, and whether it is above
    let sides = vec2<u32>(50u >> v.index, 44u >> v.index) & vec2<u32>(1u);
    let corner = vec2<f32>(sides) * 2.0 - 1.0;
    let clip = vec4<f32>(v.clip.xy + corner * v.reach * v.clip.w, v.clip.zw);
    return VsOut(clip, v.color, corner * v.size.y, v.size.x, v.t, v.stops, v.glow);
}

// The coverage falls from 1 to 0 in the pixel around the edge, as that of strokes.
fn colors(v: VsOut) -> vec4<f32> {
    var color = v.color;
    if v.stops.y > 0u {
        color = gradient(v.t, v.stops.x, v.stops.y, v.color.a);
    }
    let away = length(v.offset);
    var coverage = clamp(v.radius + 0.5 - away, 0.0, 1.0);
    if v.glow > 0.0 {
        coverage *= pow(light(away / v.radius), v.glow);
    }
    return color * coverage;
}

// How much light there is at this fraction of the radius: 1 in the middle, where it is even, and 0
// at the edge. It falls as that around a lamp does, with the square of the distance, but that never
// ends, so the rest of it takes it to 0.
fn light(away: f32) -> f32 {
    let square = away * away;
    return max(1.0 - square, 0.0) / (1.0 + 4.0 * square);
}

@fragment
fn fs_main(v: VsOut) -> @location(0) vec4<f32> {
    return colors(v);
}
