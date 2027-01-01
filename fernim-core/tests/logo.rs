//! `FernimLogo` and `FernimBanner`.

use fernim_core::item::{BannerItem, LogoItem};
use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn all(v: &VItem) -> Vec<Vec3> {
    let family = v.family();
    family.iter().flat_map(|v| v.points.clone()).collect()
}

#[track_caller]
fn assert_same(a: &VItem, b: &VItem, case: &str) {
    let (a, b) = (all(a), all(b));
    assert_eq!(a.len(), b.len(), "{case}");
    for (a, b) in a.iter().zip(&b) {
        assert!(a.distance(*b) < 1e-3, "{case}: {a} is not {b}");
    }
}

/// The stroke of the f, and its dot.
fn sign(v: &VItem) -> (&VItem, &VItem) {
    (&v.children[0], &v.children[1])
}

#[test]
fn they_are_around_their_place() {
    let logo = FernimLogo().into_item();
    let banner = FernimBanner().into_item();
    let whole = FernimBanner().expanded().into_item();
    let size = |v: &VItem| (v.width(), v.height());
    for (v, (width, height)) in [
        (logo.root(), (1.97, 2.1)),
        (banner.root(), (1.97, 2.1)),
        (whole.root(), (9.08, 2.1)),
    ] {
        assert!(v.center().length() < 1e-3, "{}", v.center());
        assert!((v.width() - width).abs() < 0.03, "{:?}", size(v));
        assert!((v.height() - height).abs() < 0.03, "{:?}", size(v));
    }
    // the f alone is the logo
    assert_same(
        logo.root(),
        banner.root(),
        "the banner before it is expanded",
    );
    assert!(!banner.is_expanded() && whole.is_expanded());
}

#[test]
fn the_dot_goes_at_the_tip_of_the_pen() {
    let mut sc = scene();
    let logo = sc.add(FernimLogo().scale(2.0).rotate(0.4).shift(RIGHT));
    let whole = sc.get(logo).clone();
    sc.play(Create(logo).rate(linear));
    let tl = sc.finish();
    let mut before = 0.0;
    for i in 1..100 {
        let now = tl.eval_item(logo, 0.01 * i as f32).unwrap();
        let (stroke, dot) = sign(now.root());
        assert!(all(now.root()).iter().all(|p| p.is_finite()));
        let curves = stroke.curves().len() as f32;
        assert!(curves >= before, "at {i}");
        before = curves;
        // it touches the stroke
        let near = stroke.points.iter().map(|p| p.distance(dot.center()));
        assert!(near.fold(f32::MAX, f32::min) < 0.5 * 2.0 * 19.6 / 80.0);
        // what is drawn is a part of it
        let (lo, hi) = whole.root().bounding_box().unwrap();
        let (a, b) = stroke.bounding_box().unwrap();
        let margin = Vec3::splat(1e-2);
        assert!(
            a.cmpge(lo - margin).all() && b.cmple(hi + margin).all(),
            "at {i}"
        );
    }
    assert_eq!(tl.eval_item(logo, 1.0).unwrap().root(), whole.root());
    let start = tl.eval_item(logo, 0.0).unwrap();
    assert!(all(start.root()).is_empty());
}

#[test]
fn it_is_undrawn_as_it_is_drawn() {
    for banner in [FernimBanner(), FernimBanner().expanded()] {
        let mut sc = scene();
        let h = sc.add(banner);
        sc.play(Create(h).rate(linear));
        sc.play(Uncreate(h).rate(linear));
        sc.wait(1.0);
        let tl = sc.finish();
        for i in 1..20 {
            let t = 0.05 * i as f32 + 0.013;
            let [a, b] = [t, 2.0 - t].map(|t| tl.eval_item(h, t).unwrap());
            assert_same(a.root(), b.root(), &format!("at {t}"));
        }
        assert!(tl.eval_item(h, 2.5).is_none());
    }
}

#[test]
fn it_expands_where_it_is() {
    let place = |banner: FernimBanner| {
        banner
            .scale(0.5)
            .rotate(0.3)
            .shift(Vec3::new(1.0, 2.0, 0.5))
    };
    let mut sc = scene();
    let banner = sc.add(place(FernimBanner()));
    let whole = place(FernimBanner().expanded()).into_item();
    sc.play(banner.anim().expand());
    assert!(sc.get(banner).is_expanded());
    // around the f, and not around the middle of all its points, which are not the same there
    let moved = |h: &BannerItem| h.root().children[1].children[0].points[0];
    let (now, then) = (moved(sc.get(banner)), moved(&whole));
    assert!(now.distance(then) < 0.05, "{now} {then}");
    assert!((sc.get(banner).root().width() - whole.root().width()).abs() < 1e-2);

    // one that is expanded stays as it is
    let before = sc.get(banner).clone();
    sc.play(banner.anim().expand());
    assert_eq!(sc.get(banner).root(), before.root());
}

#[test]
fn it_expands_while_it_moves() {
    let mut sc = scene();
    let banner = sc.add(FernimBanner());
    sc.play(banner.anim().expand().shift(UP).scale(0.5).duration(2.0));
    let mut whole = FernimBanner().expanded().into_item();
    whole.root_mut().shift(UP).scale(0.5);
    assert_same(sc.get(banner).root(), whole.root(), "at the end");
    let tl = sc.finish();
    for i in 0..=40 {
        let now = tl.eval_item(banner, 0.05 * i as f32).unwrap();
        assert!(all(now.root()).iter().all(|p| p.is_finite()));
    }
}

#[test]
fn the_name_is_written_in_order() {
    let mut sc = scene();
    let banner = sc.add(FernimBanner());
    sc.play(banner.anim().expand().rate(linear));
    let tl = sc.finish();
    let letters = |t: f32| {
        let now = tl.eval_item(banner, t).unwrap();
        let name = &now.root().children[0].children;
        name.iter().filter(|v| !v.points.is_empty()).count()
    };
    let seen: Vec<usize> = (0..=10).map(|i| letters(0.1 * i as f32)).collect();
    assert!(seen.is_sorted(), "{seen:?}");
    assert_eq!((seen[0], seen[10]), (0, 6));
}

#[test]
fn the_name_keeps_the_color_that_it_was_given() {
    let mut sc = scene();
    let banner = sc.add(FernimBanner());
    sc.play(banner.anim().color(RED));
    sc.play(banner.anim().expand());
    let now = sc.get(banner).root();
    assert!(
        now.children[0]
            .children
            .iter()
            .all(|v| v.fill.paint == RED.into())
    );
}

#[test]
fn its_colors_are_for_a_background() {
    let dot = |logo: FernimLogo| sign(logo.into_item().root()).1.fill.paint.clone();
    let color = |hex: &str| Paint::from(Color::from_hex(hex).unwrap());
    assert_eq!(dot(FernimLogo()), color("#4FB8A3"));
    assert_eq!(dot(FernimLogo().light_background()), color("#1D8571"));
    let name = |banner: FernimBanner| {
        let root = VItem::from(banner.expanded());
        root.children[0].children[0].fill.paint.clone()
    };
    assert_eq!(name(FernimBanner()), color("#FBF3EC"));
    assert_eq!(name(FernimBanner().light_background()), color("#2A1A14"));
}

/// What is not an f any more is drawn as any other item.
#[test]
fn one_that_was_changed_can_be_drawn() {
    let mut sc = scene();
    let logo = sc.add(FernimLogo());
    let banner = sc.add(FernimBanner().expanded());
    sc.set(logo, |logo: &mut LogoItem| {
        logo.root_mut().children[0] = Square(1.0).into();
    });
    sc.set(banner, |banner: &mut BannerItem| {
        let root = banner.root_mut();
        root.children[0].children.truncate(3);
        root.children[0].children[1] = Circle(1.0).into();
        root.children[1].children.clear();
    });
    let whole = sc.get(banner).clone();
    sc.play((Create(logo), Create(banner)));
    assert!(sc.get(banner).root() == whole.root());
    let tl = sc.finish();
    let half = tl.eval_item(logo, 0.5).unwrap();
    assert!(half.root().children[0].points.len() < 16);
    assert!(tl.eval_item(banner, 0.5).is_some());
}
