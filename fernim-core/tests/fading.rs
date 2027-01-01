//! What says that an item is coming in or going away, and not that it is translucent.

use fernim_core::anim::{Clear, Uncreate};
use fernim_core::item::Fading;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

/// The item number `n` that is drawn at `t`: how much there is of it and its opacity.
fn drawn(tl: &Timeline, n: usize, t: f32) -> (Option<Fading>, f32) {
    let v = &tl.frame_at(t).unwrap().items[n];
    (v.fading, v.fill.opacity)
}

/// Plays what `f` gives for a ball, from second 1 to second 2.
fn with_ball<A: Animation + 'static>(f: impl FnOnce(Handle<VItem>) -> A) -> Timeline {
    let mut sc = Scene::new(SceneConfig::default());
    let ball = sc.add(Sphere(1.0).fill(RED, 1.0));
    sc.wait(1.0);
    sc.play(f(ball));
    assert_eq!(sc.time(), 2.0);
    sc.wait(1.0);
    sc.finish()
}

#[test]
fn what_comes_in_says_how_much_there_is() {
    let all = [
        with_ball(|b| FadeIn(b).rate(linear)),
        with_ball(|b| GrowFromCenter(b).rate(linear)),
        with_ball(|b| Write(b).rate(linear)),
        with_ball(|b| DrawBorderThenFill(b).rate(linear)),
    ];
    for tl in all {
        for k in [0.25, 0.5, 0.75] {
            assert_eq!(drawn(&tl, 0, 1.0 + k), (Some(Fading::In(k)), k));
        }
        assert_eq!(drawn(&tl, 0, 0.5), (None, 1.0));
        assert_eq!(drawn(&tl, 0, 2.0), (None, 1.0));
    }
}

#[test]
fn what_goes_away_says_how_much_is_left() {
    let fade = with_ball(|b| FadeOut(b).rate(linear));
    let clear = with_ball(|_| Clear().duration(1.0).rate(linear));
    let step = with_ball(|b| b.anim().opacity(0.0).rate(linear));
    let fill = with_ball(|b| b.anim().fill_opacity(0.0).rate(linear));
    let edit = with_ball(|b| {
        let clear = |v: &mut VItem| {
            v.fill(RED, 0.0);
        };
        b.anim().to(clear).rate(linear)
    });
    for (n, tl) in [fade, clear, step, fill, edit].iter().enumerate() {
        for k in [0.25, 0.5, 0.75] {
            let left = 1.0 - k;
            assert_eq!(
                drawn(tl, 0, 1.0 + k),
                (Some(Fading::Out(left)), left),
                "{n}"
            );
        }
        assert_eq!(drawn(tl, 0, 1.0), (None, 1.0), "{n}");
    }
}

#[test]
fn a_change_of_opacity_is_not_a_fade() {
    let uncreate = with_ball(|b| Uncreate(b).rate(linear));
    assert_eq!(drawn(&uncreate, 0, 1.5), (None, 1.0));
    let half = with_ball(|b| b.anim().opacity(0.5).rate(linear));
    assert_eq!(drawn(&half, 0, 1.5), (None, 0.75));
    let other = with_ball(|b| {
        let glass = |v: &mut VItem| {
            v.fill(BLUE, 0.5);
        };
        b.anim().to(glass).rate(linear)
    });
    assert_eq!(drawn(&other, 0, 1.5), (None, 0.75));
    let mut ball = Sphere(1.0).build();
    ball.scale_opacity(0.5);
    assert_eq!(ball.fading, None);
    // of what is translucent, how much there is and how opaque it is are not the same
    let mut sc = Scene::new(SceneConfig::default());
    let glass = Sphere(1.0).fill(RED, 0.5).on(&mut sc);
    sc.play(FadeIn(glass).rate(linear));
    let tl = sc.finish();
    assert_eq!(drawn(&tl, 0, 0.5), (Some(Fading::In(0.5)), 0.25));
}

#[test]
fn a_transform_into_something_else_tells_one_from_the_other() {
    let tl = with_ball(|b| Transform(b, Cube(1.0).fill(BLUE, 1.0)).rate(linear));
    let items = tl.frame_at(1.5).unwrap().items;
    let solids = items.iter().filter(|v| !v.points.is_empty());
    let fading: Vec<_> = solids.map(|v| v.fading).collect();
    assert_eq!(fading, [Some(Fading::Out(0.5)), Some(Fading::In(0.5))]);
}

#[test]
fn the_whole_family_fades_and_twice_is_less() {
    let mut group = vgroup![Sphere(1.0).fill(RED, 1.0), Circle(1.0)];
    group.fade(Fading::Out(0.5));
    assert!(
        group
            .family()
            .iter()
            .all(|v| v.fading == Some(Fading::Out(0.5)))
    );
    assert_eq!(group.children[1].stroke.paint.color().3, 0.5);
    group.fade(Fading::In(0.5));
    assert_eq!(group.children[0].fading, Some(Fading::Out(0.25)));
    assert_eq!(group.children[0].fill.opacity, 0.25);
    // all of it, or nothing, is not on the way
    let ball = Sphere(1.0).build();
    let mut same = ball.clone();
    assert_eq!(same.fade(Fading::In(1.0)), &ball);
    assert_eq!(same.fade(Fading::In(0.0)).fading, None);
}
