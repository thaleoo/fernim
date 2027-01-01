// The last pass of a frame that goes to a window: the frame and, over it, rectangles
// of one color. The frame has premultiplied colors, so without their alpha they are
// those over black.

@group(0) @binding(0) var frame: texture_2d<f32>;

// The corners of a rectangle as a strip of two triangles, from 0 to 1 and from the
// upper left one.
fn corner(i: u32) -> vec2<f32> {
    return vec2<f32>(f32(i & 1u), f32(i >> 1u));
}

struct FrameOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
}

// It covers the viewport, which has the size of the frame.
@vertex
fn vs_frame(@builtin(vertex_index) i: u32) -> FrameOut {
    let place = corner(i);
    return FrameOut(vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), place);
}

// The pixel in linear light.
fn linear(place: vec2<f32>) -> vec3<f32> {
    let at = place * vec2<f32>(textureDimensions(frame));
    return textureLoad(frame, vec2<u32>(at), 0).rgb;
}

// For a target that encodes to sRGB.
@fragment
fn fs_frame(v: FrameOut) -> @location(0) vec4<f32> {
    return vec4<f32>(linear(v.place), 1.0);
}

// For one that does not.
@fragment
fn fs_frame_encoded(v: FrameOut) -> @location(0) vec4<f32> {
    let c = linear(v.place);
    let curve = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return vec4<f32>(select(curve, c * 12.92, c <= vec3<f32>(0.0031308)), 1.0);
}

struct RectOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

// `place` is the upper left corner and the size, in clip space. The color is
// premultiplied, and as the target takes it.
@vertex
fn vs_rect(
    @builtin(vertex_index) i: u32,
    @location(0) place: vec4<f32>,
    @location(1) color: vec4<f32>,
) -> RectOut {
    return RectOut(vec4<f32>(place.xy + corner(i) * place.zw, 0.0, 1.0), color);
}

@fragment
fn fs_rect(v: RectOut) -> @location(0) vec4<f32> {
    return v.color;
}
