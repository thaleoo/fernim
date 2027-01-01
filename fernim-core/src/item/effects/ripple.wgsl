fn effect(uv: vec2<f32>) -> vec4<f32> {
    let away = units(uv) - params.center;
    let far = length(away);
    let turn = 6.2831855 * (far / max(params.length, 0.0001) - frame.time);
    let toward = away / max(far, 0.0001);
    return image(place(params.center + toward * (far + sin(turn) * params.height)));
}
