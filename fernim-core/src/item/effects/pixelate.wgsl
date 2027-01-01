fn effect(uv: vec2<f32>) -> vec4<f32> {
    let size = max(params.size, 0.0001);
    let corner = floor(units(uv) / size) * size;
    // the mean of some places in the pixel
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 16; i++) {
        let part = (vec2<f32>(f32(i % 4), f32(i / 4)) + 0.5) / 4.0;
        let color = image(place(corner + part * size));
        sum += vec4<f32>(color.rgb * color.a, color.a);
    }
    return vec4<f32>(sum.rgb / max(sum.a, 0.0001), sum.a / 16.0);
}
