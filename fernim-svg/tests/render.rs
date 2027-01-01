//! Golden render of an SVG with two colored groups.

// The plan-2 harness is included by path rather than copied: it resolves its
// golden directory from `CARGO_MANIFEST_DIR`, so goldens land in this crate.
#[path = "../../fernim-render/tests/common/mod.rs"]
mod common;

use common::{check_golden, gpu, scene};
use fernim_render::{RenderOptions, Renderer};
use fernim_svg::SvgItem;

const GROUPS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
  <g id="ring">
    <path fill="#e04040" fill-rule="evenodd"
          d="M0 0H90V100H0Z M25 25H65V75H25Z"/>
  </g>
  <g id="shapes">
    <path fill="#40c0e0" d="M110 100L155 0L200 100Z"/>
    <circle cx="155" cy="70" r="12" fill="#ffe040"/>
  </g>
</svg>"##;

#[test]
fn svg_groups() {
    let Some(gpu) = gpu() else { return };
    let tl = scene(|sc| {
        sc.add(SvgItem::from_str(GROUPS).unwrap().height(4.0));
    });
    let frame = tl.frame_at(0.0).unwrap();
    let img = Renderer::new(gpu, RenderOptions::from(tl.config()))
        .unwrap()
        .render(&frame)
        .unwrap();
    check_golden("svg_groups", &img);
}
