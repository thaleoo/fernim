// A number from 0 to 1 that looks random.
fn noise(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2<f32>(12.9898, 78.233))) * 43758.547);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    // it changes twelve times a second, and some bands jump farther than the rest
    let step = floor(frame.time * 12.0);
    let band = floor(uv.y * params.bands);
    let jump = noise(vec2<f32>(band, step));
    let far = select(0.0, (noise(vec2<f32>(step, band + 7.0)) - 0.5) * 8.0, jump > 0.8);
    let at = uv + vec2<f32>(far * params.strength, 0.0);
    let apart = vec2<f32>(params.strength * (0.4 + jump * 0.6), 0.0);
    let red = image(at + apart);
    let green = image(at);
    let blue = image(at - apart);
    let alpha = max(max(red.a, green.a), blue.a);
    // each color is as strong as what it comes from
    let light = vec3<f32>(red.r * red.a, green.g * green.a, blue.b * blue.a);
    return vec4<f32>(light / max(alpha, 0.0001), alpha);
}
