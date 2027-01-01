fn effect(uv: vec2<f32>) -> vec4<f32> {
    let color = image(uv);
    let inside = clamp(soft_mask_edge(uv), 0.0, 1.0);
    return vec4<f32>(color.rgb, color.a * mix(inside, 1.0 - inside, clamp(params.invert, 0.0, 1.0)));
}

// How much of the mask there is: at its edge it goes from 0 to 1 in `feather` units.
fn soft_mask_edge(uv: vec2<f32>) -> f32 {
    let feather = params.feather;
    if feather <= 0.0 {
        return mask(uv);
    }
    let at = units(uv);
    // each place stands for all those as near to it as the next one
    let size = feather / sqrt(PLACES);
    var sum = 0.0;
    var all = 0.0;
    for (var i = 0.5; i < PLACES; i += 1.0) {
        let part = sqrt(i / PLACES);
        let angle = i * 2.3999632;
        let there = at + vec2<f32>(cos(angle), sin(angle)) * part * feather * 0.75;
        let weight = 1.0 - part * part * 0.9;
        sum += soft_mask(place(there), size) * weight;
        all += weight;
    }
    return sum / all;
}

const PLACES: f32 = 48.0;
