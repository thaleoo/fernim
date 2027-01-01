//! Highlights over texts and over a part of a formula.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_text::{Tex, Text, TextHandleExt};

type Make = fn(Target<VItem>) -> Box<dyn Animation>;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The ornaments, which are what is yellow or red.
fn ornaments(tl: &Timeline, t: f32) -> Vec<VItem> {
    let is_own = |v: &VItem| {
        let is_drawn = !v.points.is_empty() && (v.has_fill() || v.has_stroke());
        is_drawn
            && [&v.stroke.paint, &v.fill.paint]
                .iter()
                .any(|p| [YELLOW.into(), RED.into()].contains(*p))
    };
    let items = tl.frame_at(t).unwrap().items.into_iter();
    items.filter(is_own).collect()
}

/// A fraction of a formula, which has a line and characters above and below it.
#[test]
fn on_a_part_of_a_formula() {
    let all: [(&str, f32, Make); 4] = [
        ("flash", 1.0, |h| Flash::new(h).rate(linear).boxed()),
        ("focus", 2.0, |h| {
            FocusOn::new(h).rate(linear).color(RED).boxed()
        }),
        ("rectangle", 1.0, |h| {
            Circumscribe::new(h).rate(linear).boxed()
        }),
        ("passing", 1.0, |h| {
            ShowPassingFlash::new(h).rate(linear).boxed()
        }),
    ];
    let formula = || Tex::new("a = frac(b + c, d) + e").shift(UP + RIGHT);
    let pieces = formula().pieces_for("frac(b + c, d)");
    assert!(pieces.len() >= 5, "{}", pieces.len());
    let parts = |v: &VItem| VItem::group(pieces.iter().map(|i| v.children[*i].clone()).collect());
    for (name, d, make) in all {
        let mut sc = scene();
        let f = sc.add(formula());
        sc.play(make(f.select("frac(b + c, d)")));
        assert_eq!(sc.get(f).root(), formula().root(), "{name}");
        let want = parts(formula().root());
        let tl = sc.finish();
        assert!(ornaments(&tl, 0.0).is_empty() && ornaments(&tl, d).is_empty());
        let own = ornaments(&tl, d / 2.0);
        if name == "passing" {
            // each character has its own
            assert_eq!(own.len(), pieces.len());
            continue;
        }
        assert_eq!(own.len(), 1, "{name}");
        let off = own[0].center() - want.center();
        assert!(off.length() < 0.05, "{name}: {off}");
        if name == "rectangle" {
            let (lo, hi) = own[0].bounding_box().unwrap();
            let (from, to) = want.bounding_box().unwrap();
            assert!((from - lo).truncate().min_element() > 0.09);
            assert!((hi - to).truncate().min_element() > 0.09);
            // the rest of the formula is out of it
            let rest = (0..formula().root().children.len()).filter(|i| !pieces.contains(i));
            for i in rest {
                let x = formula().root().children[i].center().x;
                assert!(x < lo.x || x > hi.x, "{i}");
            }
        }
    }
}

/// The characters are only filled.
#[test]
fn passing_flash_over_a_text() {
    let mut sc = scene();
    let title = sc.add(Text::new("ab c").fixed());
    sc.play(ShowPassingFlash::new(title).rate(linear));
    let own = ornaments(&sc.finish(), 0.5);
    assert_eq!(own.len(), 3);
    for v in own {
        assert_eq!(v.placement, Some(Placement::Screen));
        assert!(!v.has_fill() && !v.points.is_empty());
    }
}
