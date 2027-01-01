//! Forty-nine squares, half of them seen through a shader and the rest through another one.
//!
//! cargo run --release -p fernim --example frame_effects -- -q preview

use fernim::prelude::*;

/// Every color as strong as its place says: more green to the right and more blue upwards.
/// `effect` gets a place of the image, from (0, 0) in the lower left corner to (1, 1), and gives
/// the color that is seen there. `image` is that of the items.
const TINT: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let color = image(uv);
    let tint = vec3<f32>(1.0, uv.x * 1.6, uv.y * 1.6);
    return vec4<f32>(mix(color.rgb, tint, params.strength), color.a);
}";

/// Forty-nine squares that turn. Half of them go through one effect, and the rest through
/// another one.
#[scene]
fn frame_effects(sc: &mut Scene) {
    let square = Square(0.58).stroke(BLUE, 5.0).fill(BLUE, 0.35).build();
    // the place of each one in a grid of 7 by 7
    let at = |i: usize| Vec3::new((i % 7) as f32 - 3.0, 3.0 - (i / 7) as f32, 0.0) * 0.8;
    // an effect takes whole items, so those that go through each one are a group
    let [even, odd] = [0, 1].map(|first| {
        let own = (first..49).step_by(2);
        let own = own.map(|i| square.clone().shift(at(i)));
        Group(own).on(sc)
    });
    sc.play((Create(even), Create(odd)).duration(1.5));

    // the same turn for both, all the time that the rest lasts
    let turn = sc.add(ValueTracker(0.0));
    for group in [even, odd] {
        sc.always(group, move |v: &mut VItem, cx| {
            v.rotate_about(cx.value(turn), ORIGIN);
        });
    }
    let tint = FrameEffect(even, Shader::new(TINT).param("strength", 0.9)).on(sc);
    let glitch = FrameEffect(odd, Shader::glitch()).on(sc);
    let effects = Succession((
        Wait(1.0),
        // the opacity of an effect is how much of it there is, so it can fade in
        FadeIn(tint),
        Wait(0.7),
        FadeIn(glitch).duration(0.4),
        Wait(1.4),
        // its numbers are animated as those of any item
        glitch.anim().param("strength", 0.06).duration(1.5),
        glitch.anim().param("strength", 0.02).duration(0.8),
        (FadeOut(tint), FadeOut(glitch)),
    ));
    sc.play((turn.anim().value(TAU).duration(8.0), effects));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
