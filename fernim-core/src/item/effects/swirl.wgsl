fn effect(uv: vec2<f32>) -> vec4<f32> {
    let away = units(uv) - params.center;
    let near = clamp(1.0 - length(away) / max(params.radius, 0.0001), 0.0, 1.0);
    let angle = params.angle * near * near;
    let turned = vec2<f32>(
        away.x * cos(angle) + away.y * sin(angle),
        away.y * cos(angle) - away.x * sin(angle),
    );
    return image(place(params.center + turned));
}
