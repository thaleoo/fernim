//! The shaders that are ready: large pixels, waves, a swirl, light and a bad signal.
//!
//! cargo run --release -p fernim --example shaders -- -q preview

use fernim::prelude::*;

/// Each one over a formula and some rings, which are the same all the time.
#[scene]
fn shaders(sc: &mut Scene) {
    let formula = Tex("e^(i pi) + 1 = 0").font_size(150.0).on(sc);
    let rings = Group((0..5).map(|i| {
        let color = [BLUE, TEAL, GREEN, YELLOW, RED][i];
        Circle(1.4 + 0.55 * i as f32).stroke(color, 6.0)
    }));
    let rings = rings.on(sc);
    sc.play((Write(formula), Create(rings)));
    let all = [
        ("Shader::pixelate()", Shader::pixelate()),
        ("Shader::ripple()", Shader::ripple()),
        ("Shader::swirl()", Shader::swirl()),
        ("Shader::glow()", Shader::glow()),
        ("Shader::glitch()", Shader::glitch()),
    ];
    for (name, shader) in all {
        let name = Text(name).font_size(36.0).to_edge(DL, 0.4).on(sc);
        let effect = FrameEffect((formula, rings), shader).on(sc);
        sc.play((FadeIn(effect), FadeIn(name)));
        sc.wait(1.2);
        sc.play((FadeOut(effect), FadeOut(name)));
    }
    sc.wait(0.3);
}

fn main() {
    fernim::run();
}
