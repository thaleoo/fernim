//! Golden renders of typeset text.

// The plan-2 harness is included by path rather than copied: it resolves its
// golden directory from `CARGO_MANIFEST_DIR`, so goldens land in this crate.
#[path = "../../fernim-render/tests/common/mod.rs"]
mod common;

use common::{check_golden, gpu, scene};
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{RenderOptions, Renderer};
use fernim_text::{DecimalAnimExt, DecimalNumber, Tex, Text, TransformMatchingStrings};

/// Pixel counts of a render: not background, yellow-ish and blue-ish.
struct Ink {
    total: usize,
    yellow: usize,
    blue: usize,
}

fn ink(img: &fernim_render::Image) -> Ink {
    let bg = [img.rgba[0], img.rgba[1], img.rgba[2]];
    let mut ink = Ink {
        total: 0,
        yellow: 0,
        blue: 0,
    };
    for p in img.rgba.chunks_exact(4) {
        let (r, g, b) = (p[0], p[1], p[2]);
        if [r, g, b].iter().zip(bg).any(|(x, y)| x.abs_diff(y) > 40) {
            ink.total += 1;
        }
        if r > 180 && g > 150 && b < 120 {
            ink.yellow += 1;
        }
        if b > 200 && r < 150 {
            ink.blue += 1;
        }
    }
    ink
}

fn golden(name: &str, item: impl Visual + 'static) -> Option<Ink> {
    let tl = scene(|sc| {
        sc.add(item);
    });
    golden_at(name, &tl, 0.0)
}

fn render_at(tl: &Timeline, t: f32) -> Option<fernim_render::Image> {
    let gpu = gpu()?;
    let frame = tl.frame_at(t).unwrap();
    let mut renderer = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
    Some(renderer.render(&frame).unwrap())
}

fn golden_at(name: &str, tl: &Timeline, t: f32) -> Option<Ink> {
    let img = render_at(tl, t)?;
    let counts = ink(&img);
    println!(
        "{name}: ink {} yellow {} blue {}",
        counts.total, counts.yellow, counts.blue
    );
    check_golden(name, &img);
    Some(counts)
}

// The comparison tolerates 288 differing pixels (0.5 %), so every golden must
// carry far more ink than that, or a blank frame would pass.
#[test]
fn tex_t2c() {
    let f = Tex::new("e^(i pi) + 1 = 0")
        .font_size(220.0)
        .t2c([("pi", BLUE), ("e", YELLOW)]);
    if let Some(c) = golden("tex_t2c", f) {
        assert!(c.total > 1000, "total ink {}", c.total);
        assert!(c.yellow > 180, "yellow ink {}", c.yellow);
        assert!(c.blue > 110, "blue ink {}", c.blue);
        let colored = c.yellow + c.blue;
        assert!(colored > 320, "colored ink {colored}");
    }
}

#[test]
fn text_two_lines() {
    let t = Text::new("Halo\nworld").font_size(120.0).wrap(4.5);
    if let Some(c) = golden("text_two_lines", t) {
        assert!(c.total > 1000, "total ink {}", c.total);
    }
}

#[test]
fn tms_mid_frame() {
    let tex = |src: &str| {
        Tex::new(src)
            .font_size(200.0)
            .t2c([("a", YELLOW), ("b", BLUE)])
    };
    let tl = scene(|sc| {
        let a = sc.add(tex("a^2 + b^2 = c^2"));
        let b = sc.add_hidden(tex("c^2 = a^2 + b^2"));
        for h in [a, b] {
            assert!(sc.get(h).root().width() < 14.0, "fits in the frame");
        }
        sc.play(TransformMatchingStrings::new(a, b));
    });
    // Not at half time: `c`, `=` and `+` cross in the center there. At this
    // time nothing overlaps, but everything has moved: the frame differs from
    // the first one by far more than the golden tolerance.
    let t = 0.22;
    if let (Some(start), Some(mid)) = (render_at(&tl, 0.0), render_at(&tl, t)) {
        let pixels = start.rgba.chunks_exact(4).zip(mid.rgba.chunks_exact(4));
        let moved = pixels
            .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > 8))
            .count();
        println!("tms_mid_frame: {moved} pixels moved");
        assert!(moved > 1000, "{moved} pixels differ from the start");
    }
    if let Some(c) = golden_at("tms_mid_frame", &tl, t) {
        assert!(c.total > 1000, "total ink {}", c.total);
        assert!(c.yellow > 200, "yellow ink {}", c.yellow);
        assert!(c.blue > 200, "blue ink {}", c.blue);
    }
}

#[test]
fn decimal() {
    // Rendered after counting, so the picture shows rebuilt pieces: grouped
    // digits, the true minus and the unit, all in the color set before.
    let tl = scene(|sc| {
        let n = DecimalNumber::new(9.99)
            .unit(" km")
            .font_size(165.0)
            .anchor(ORIGIN);
        let n = sc.add(n);
        sc.play(n.anim().color(YELLOW));
        sc.play(n.anim().value(-1234.5));
        assert_eq!(sc.get(n).text(), "-1,234.50");
        assert!(sc.get(n).root().width() < 14.0, "fits in the frame");
    });
    if let Some(c) = golden_at("decimal", &tl, 2.0) {
        assert!(c.total > 1500, "total ink {}", c.total);
        assert!(c.yellow > 1000, "yellow ink {}", c.yellow);
    }
}

#[test]
fn a_backdrop_keeps_lines_away_from_letters() {
    let grid = |sc: &mut Scene| {
        for i in -30..=30 {
            let (x, y) = (RIGHT * i as f32 * 0.25, UP * i as f32 * 0.25);
            sc.add(Line::new(x + DOWN * 4.0, x + UP * 4.0).stroke(BLUE, 6.0));
            sc.add(Line::new(y + LEFT * 8.0, y + RIGHT * 8.0).stroke(BLUE, 6.0));
        }
    };
    let text = || Text::new("Willow fjord").font_size(110.0);
    let draw = |f: &dyn Fn(&mut Scene)| {
        let mut sc = Scene::new(SceneConfig {
            width: 960,
            height: 540,
            background: BLACK,
            ..SceneConfig::default()
        });
        f(&mut sc);
        render_at(&sc.finish(), 0.0)
    };
    let Some(alone) = draw(&|sc| {
        sc.add(text());
    }) else {
        return;
    };
    let over = |halo: bool| {
        draw(&|sc| {
            grid(sc);
            sc.add(if halo {
                text().backdrop(BLACK, 24.0)
            } else {
                text()
            });
        })
        .unwrap()
    };
    // 24 wide is 12 pixels here, so 6 around the letters
    let (width, height) = (alone.width as i32, alone.height as i32);
    let red = |img: &fernim_render::Image, x: i32, y: i32| img.rgba[((y * width + x) * 4) as usize];
    let near = |x: i32, y: i32| {
        (-4..=4).any(|dx: i32| {
            (-4..=4).any(|dy: i32| {
                let (x, y) = (x + dx, y + dy);
                let inside = (0..width).contains(&x) && (0..height).contains(&y);
                inside && dx * dx + dy * dy <= 16 && red(&alone, x, y) > 0
            })
        })
    };
    let (with, without) = (over(true), over(false));
    let (mut checked, mut crossed) = (0, 0);
    for y in 0..height {
        for x in 0..width {
            if !near(x, y) {
                continue;
            }
            // around the letters it is as if there were no grid
            let i = ((y * width + x) * 4) as usize;
            let pixel =
                |img: &fernim_render::Image| -> [u8; 3] { img.rgba[i..i + 3].try_into().unwrap() };
            let (got, want) = (pixel(&with), pixel(&alone));
            let far = got.iter().zip(want).map(|(a, b)| a.abs_diff(b)).max();
            assert!(far.unwrap() <= 2, "{got:?} is not {want:?} at ({x}, {y})");
            checked += 1;
            crossed += usize::from(pixel(&without) != want);
        }
    }
    assert!(checked > 10_000 && crossed > 1000, "{checked} {crossed}");
}
