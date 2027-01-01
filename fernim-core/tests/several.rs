//! One animation for several items at once: `FadeOut((a, b, c))`.

use fernim_core::anim::Several;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The opacity of the stroke of `h` at `t`, or `None` if it is not seen.
fn opacity<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> Option<f32> {
    let v = tl.eval_item(h, t)?;
    Some(
        v.root()
            .family()
            .iter()
            .map(|v| v.stroke.paint.color().3)
            .fold(0.0, f32::max),
    )
}

#[test]
fn a_tuple_of_items_of_several_types() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let square = sc.add(Square::new(1.0));
    sc.play(FadeOut((axes, square)).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.duration(), 2.0);
    assert_eq!(opacity(&tl, axes, 0.5), Some(0.5));
    assert_eq!(opacity(&tl, square, 0.5), Some(0.5));
    assert!(tl.frame_at(1.5).unwrap().items.is_empty());
}

#[test]
fn it_is_the_same_as_a_tuple_of_animations() {
    let frames = |together: bool| {
        let mut sc = scene();
        let a = sc.add_hidden(Square::new(1.0));
        let b = sc.add_hidden(Circle::new(1.0));
        if together {
            sc.play(Create((a, b)));
            sc.play(Indicate([a, b]));
            sc.play(Uncreate(vec![a, b]).duration(0.5));
        } else {
            sc.play((Create(a), Create(b)));
            sc.play((Indicate(a), Indicate(b)));
            sc.play((Uncreate(a).duration(0.5), Uncreate(b).duration(0.5)));
        }
        let tl = sc.finish();
        assert_eq!(tl.duration(), 2.5);
        let items = |k| tl.frame_at(tl.frame_time(k)).unwrap().items;
        (0..tl.frame_count()).map(items).collect::<Vec<_>>()
    };
    assert!(frames(true) == frames(false));
}

#[test]
fn everything_that_is_a_target() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0)]);
    let h = sc.add(Square::new(1.0));
    let target = h.into_target();
    // a handle, a part, a reference and a new item
    let circle = sc.resolve(g.part(&[1]));
    sc.play(FadeOut((circle, &target, Circle::new(2.0))));
    sc.play(FadeIn((g.part(&[0]), &circle)));
    let tl = sc.finish();
    assert_eq!(opacity(&tl, circle, 0.5), Some(0.5));
    assert_eq!(opacity(&tl, circle, 2.0), Some(1.0));
    assert_eq!(opacity(&tl, h, 0.5), Some(0.5));
    assert!(tl.eval_item(h, 2.0).is_none());
}

#[test]
fn each_kind_takes_several() {
    let mut sc = scene();
    let new = || [Square::new(1.0), Square::new(2.0)];
    sc.play(FadeIn(new()));
    sc.play(Create(new()));
    sc.play(DrawBorderThenFill(new()));
    sc.play(Write(new()));
    sc.play(GrowFromCenter(new()));
    sc.wait(1.0);
    assert_eq!(sc.finish().frame_at(5.5).unwrap().items.len(), 10);
}

#[test]
fn each_one_keeps_its_own_default_duration() {
    let mut sc = scene();
    let many = VItem::group((0..20).map(|_| Square::new(1.0).build()).collect());
    let long = sc.add_hidden(many);
    let short = sc.add_hidden(Square::new(1.0));
    sc.play(Write((short, long)));
    assert_eq!(sc.time(), 2.0);
    let end = sc.get(short).clone();
    let tl = sc.finish();
    assert_eq!(tl.eval_item(short, 1.0).unwrap(), end);
}

#[test]
fn a_duration_keeps_the_proportion() {
    let mut sc = scene();
    let many = VItem::group((0..20).map(|_| Square::new(1.0).build()).collect());
    let long = sc.add_hidden(many);
    let short = sc.add_hidden(Square::new(1.0));
    sc.play(Write((short, long)).duration(1.0));
    assert_eq!(sc.time(), 1.0);
    let end = sc.get(short).clone();
    let tl = sc.finish();
    assert_ne!(tl.eval_item(short, 0.4).unwrap(), end);
    assert_eq!(tl.eval_item(short, 0.5).unwrap(), end);
}

#[test]
fn inside_of_groups() {
    let mut sc = scene();
    let [a, b, c] = [LEFT, ORIGIN, RIGHT].map(|p| sc.add(Square::new(0.5).shift(p)));
    sc.play(Succession((
        FadeOut((a, b)),
        c.anim().shift(UP),
        FadeIn([a, b]).duration(2.0),
    )));
    assert_eq!(sc.time(), 4.0);
    let tl = sc.finish();
    assert!(tl.eval_item(a, 1.5).is_none());
    assert_eq!(tl.eval_item(a, 4.0).unwrap(), Square::new(0.5).shift(LEFT));
}

#[test]
fn none_takes_no_time() {
    let mut sc = scene();
    sc.play(FadeOut(Vec::<Handle<VItem>>::new()));
    assert_eq!(sc.time(), 0.0);
}

#[test]
fn one_is_still_the_animation_itself() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let one: FadeOut<VItem> = FadeOut(h);
    sc.play(one);
    let many: Several<_> = FadeIn((h, Circle::new(1.0)));
    sc.play(many);
    // and it can be used as a function
    let squares = [LEFT, RIGHT].map(|p| sc.add(Square::new(0.5).shift(p)));
    sc.play(LaggedStart(squares.map(FadeOut), 1.0));
    assert_eq!(sc.time(), 4.0);
}

#[test]
#[should_panic(expected = "fernim: two animations target VItem#0 at the same time")]
fn the_same_item_twice_panics() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    sc.play(FadeOut((h, h)));
}

#[test]
#[should_panic(expected = "fernim: invalid duration -1 in play")]
fn a_negative_duration_panics() {
    let mut sc = scene();
    sc.play(FadeIn([Square::new(1.0), Square::new(1.0)]).duration(-1.0));
}

/// Several fades that move, as each one by itself.
#[test]
fn fades_that_move() {
    let frames = |together: bool| {
        let mut sc = scene();
        let a = sc.add_hidden(Square::new(1.0));
        let b = sc.add_hidden(Circle::new(1.0).shift(RIGHT));
        if together {
            sc.play(FadeIn((a, b)).shift(UP).scale(0.5));
            sc.play(FadeOut([a, b]).duration(0.5).shift(LEFT).scale(2.0));
        } else {
            sc.play((
                FadeIn(a).shift(UP).scale(0.5),
                FadeIn(b).shift(UP).scale(0.5),
            ));
            let out = |h: Handle<VItem>| FadeOut(h).shift(LEFT).scale(2.0).duration(0.5);
            sc.play((out(a), out(b)));
        }
        let tl = sc.finish();
        let items = |k| tl.frame_at(tl.frame_time(k)).unwrap().items;
        (0..tl.frame_count()).map(items).collect::<Vec<_>>()
    };
    assert!(frames(true) == frames(false));
}

#[test]
fn a_fade_comes_from_a_side() {
    let mut sc = scene();
    let a = sc.add_hidden(Square::new(1.0).shift(RIGHT));
    let before = sc.get(a).clone();
    sc.play(FadeIn(a).shift(UP * 2.0).scale(0.5).rate(linear));
    assert_eq!(sc.get(a), &before);
    sc.play(FadeOut(a).shift(UP * 2.0).scale(3.0).rate(linear));
    assert_eq!(sc.get(a), &before);
    let tl = sc.finish();
    let at = |t: f32| {
        let v = tl.eval_item(a, t).unwrap();
        (v.center(), v.width())
    };
    for (t, y, width) in [(0.0, -2.0, 0.5), (0.5, -1.0, 0.75), (1.5, 1.0, 2.0)] {
        let (center, w) = at(t);
        assert!((center - RIGHT - UP * y).length() < 1e-4, "{t}: {center}");
        assert!((w - width).abs() < 1e-4, "{t}: {w}");
        assert!((opacity(&tl, a, t).unwrap() - [t, 2.0 - t][usize::from(t > 1.0)]).abs() < 1e-4);
    }
}
