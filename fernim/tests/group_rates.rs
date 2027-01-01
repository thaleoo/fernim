//! The animations of the texts and of the recipes take the rate of their group.
#![cfg(feature = "text")]

use fernim::prelude::*;
use fernim::recipes::*;

/// Where everything is in the middle of a video.
fn middle(build: impl FnOnce(&mut Scene)) -> Vec<VItem> {
    let mut sc = Scene::new(SceneConfig::default());
    build(&mut sc);
    let end = sc.time();
    let tl = sc.finish();
    tl.frame_at(end * 0.4).unwrap().items
}

macro_rules! check {
    ($sc:ident, let $x:ident = $item:expr => $anim:expr) => {{
        let own = middle(|$sc| {
            let $x = $sc.add($item);
            $sc.play($anim.rate(rush_into));
        });
        let group = middle(|$sc| {
            let $x = $sc.add($item);
            $sc.play(($anim, Wait(0.0)).rate(rush_into));
        });
        let usual = middle(|$sc| {
            let $x = $sc.add($item);
            $sc.play($anim);
        });
        assert!(own == group, "{}", stringify!($anim));
        assert!(
            usual != group,
            "{} is the same with any rate",
            stringify!($anim)
        );
    }};
}

#[test]
fn those_of_texts() {
    check!(sc, let a = Tex("a + b") => TransformMatchingStrings(a, Tex("b + a")));
    check!(sc, let c = Code("let a = 1;\nlet b = 2;") => c.focus(1..=1));
}

#[test]
fn those_of_the_recipes() {
    check!(sc, let t = Title("One") => t.retitle("Two"));
    check!(sc, let s = Steps(["a", "b"]) => s.step(1));
}
