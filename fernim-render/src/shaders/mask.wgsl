
// What an effect with a mask has too: how much of the mask there is at each place, from 0 to 1.
// Beyond the image it goes on as at the edge.

@group(0) @binding(4) var mask_items: texture_2d<f32>;

fn mask_level(uv: vec2<f32>, level: f32) -> f32 {
    let at = vec2<f32>(uv.x, 1.0 - uv.y);
    return textureSampleLevel(mask_items, effect_sampler, at, level).a;
}

fn mask(uv: vec2<f32>) -> f32 {
    return mask_level(uv, 0.0);
}

// The mean of a square around a place, with a side of `size` units of the frame.
fn soft_mask(uv: vec2<f32>, size: f32) -> f32 {
    return mask_level(uv, log2(max(size * frame.size.y / 8.0, 1.0)));
}
