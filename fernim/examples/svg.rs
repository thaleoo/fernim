//! An SVG written inline, drawn and then animated by the `id` of its groups.
//!
//! cargo run -p fernim --example svg -- -q preview

use fernim::prelude::*;

const BOAT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1422 800">
  <circle id="sun" cx="1110" cy="210" r="95" fill="#ffd34d"/>
  <path id="sea" fill="#1f4e79"
        d="M0 520 Q59 495 118 520 T237 520 T355 520 T474 520 T592 520 T711 520
           T829 520 T948 520 T1066 520 T1185 520 T1303 520 T1422 520 V800 H0 Z"/>
  <g id="boat">
    <rect id="mast" x="394" y="190" width="12" height="350" fill="#c9a27a"/>
    <g id="sails" fill="#f2ede1">
      <path d="M418 200 Q560 340 590 480 H418 Z"/>
      <path d="M382 235 Q300 360 275 480 H382 Z"/>
    </g>
    <path id="hull" fill="#a5502f" d="M235 500 H620 Q590 600 530 610 H310 Q255 590 235 500 Z"/>
  </g>
  <path id="waves" fill="#2f6ea5"
        d="M0 585 Q44 560 89 585 T178 585 T267 585 T356 585 T444 585 T533 585
           T622 585 T711 585 T800 585 T889 585 T978 585 T1067 585 T1156 585
           T1244 585 T1333 585 T1422 585 V800 H0 Z"/>
</svg>"##;

/// A boat is drawn, changes its sails, and leaves while the sun sets.
#[scene]
fn boat(sc: &mut Scene) {
    let width = sc.frame().width();
    let picture = SvgItem::from_str(BOAT)
        .expect("the SVG above is valid")
        .width(width + 0.1)
        .to_edge(DOWN, 0.0)
        .on(sc);
    sc.play(Write(picture).duration(2.5));
    sc.wait(0.3);

    sc.play(picture.select_id("sails").anim().fill_color(RED));

    // The sea comes after the sun in the document, so it hides it.
    let sun = picture.select_id("sun");
    let boat = picture.select_id("boat");
    let sunset = sun.anim().shift(DOWN * 3.2).fill_color(ORANGE);
    sc.play((boat.anim().shift(RIGHT * 3.9), sunset).duration(3.0));
    sc.wait(0.7);
}

fn main() {
    fernim::run();
}
