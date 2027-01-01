// A number from 0 to 1 that changes from a pixel to the next one without a pattern.
fn scatter(pixel: vec2<f32>) -> f32 {
    return fract(52.982918 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let at = units(uv);
    let own = image(uv);
    // Places around it, evenly spread over a disc, those near counting more. Each pixel turns
    // them by another angle, so that they are not seen one by one.
    let turn = 6.2831855 * scatter(uv * frame.size);
    // each place stands for all those as near to it as the next one
    let size = params.radius * 1.4 / sqrt(PLACES);
    var sum = vec4<f32>(0.0);
    var all = 0.0;
    for (var i = 0.5; i < PLACES; i += 1.0) {
        let part = sqrt(i / PLACES);
        let angle = i * 2.3999632 + turn;
        let there = at + vec2<f32>(cos(angle), sin(angle)) * part * params.radius;
        let color = soft_image(place(there), size);
        let weight = exp(-4.0 * part * part) - 0.018;
        sum += vec4<f32>(color.rgb * color.a, color.a) * weight;
        all += weight;
    }
    let halo = sum / all * params.strength;
    // the light goes over the item too
    let light = own.rgb * own.a + halo.rgb * (1.0 - 0.6 * own.a);
    let alpha = clamp(own.a + halo.a * (1.0 - own.a), 0.0, 1.0);
    return vec4<f32>(light / max(alpha, 0.0001), alpha);
}

const PLACES: f32 = 64.0;
