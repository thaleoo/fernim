//! `TransformMatchingShapes` and `FadeTransform`.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

fn at<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> VItem {
    tl.eval_item(h, t).expect("it is seen").root().clone()
}

/// Where the middle of the box of a star is.
fn star() -> Vec3 {
    Star(5, 1.0).build().center()
}

/// How much of `v` is seen.
fn alpha(v: &VItem) -> f32 {
    v.stroke.paint.color().3
}

#[test]
fn the_same_shapes_travel() {
    let mut sc = scene();
    let a = sc.add(vgroup![
        Square(1.0).shift(LEFT * 2.0),
        Circle(0.5),
        Triangle(1.0).shift(RIGHT * 2.0)
    ]);
    let b = sc.add_hidden(vgroup![
        Triangle(1.0).scale(2.0).shift(UP * 2.0),
        Star(5, 1.0),
        Square(1.0).color(RED).shift(DOWN * 2.0)
    ]);
    let before = sc.get(a).clone();
    sc.play(TransformMatchingShapes(a, b).rate(linear));
    assert_eq!(sc.get(a), &before);
    sc.wait(1.0);
    let tl = sc.finish();
    let half = at(&tl, a, 0.5);
    let [square, circle, triangle, star] = &half.children[..] else {
        panic!("{}", half.children.len());
    };
    near(square.center(), LEFT + DOWN);
    assert!((square.width() - 1.0).abs() < 1e-4);
    assert_eq!([alpha(square), alpha(triangle)], [1.0, 1.0]);
    assert!((triangle.width() - 1.5 * before.children[2].width()).abs() < 1e-4);
    assert!((alpha(circle) - 0.5).abs() < 1e-4 && (alpha(star) - 0.5).abs() < 1e-4);
    assert!(tl.eval_item(a, 1.5).is_none());
    assert_eq!(at(&tl, b, 1.5), at(&tl, b, 1.0));
    // what is seen does not jump when `b` takes over
    let last = at(&tl, a, 0.99999);
    let end = at(&tl, b, 1.0);
    let off = last.children[0].center() - end.children[2].center();
    assert!(off.length() < 1e-3);
}

/// Each piece goes with one of the other item, in order, and what is left fades.
#[test]
fn repeated_shapes_go_in_order() {
    let mut sc = scene();
    let row = |n: usize, y: f32| {
        let dot = |i: usize| Square(0.5).shift(RIGHT * i as f32 + UP * y);
        VItem::group((0..n).map(dot).collect())
    };
    let (a, b) = (sc.add(row(3, 0.0)), sc.add_hidden(row(2, 1.0)));
    sc.play(TransformMatchingShapes(a, b).rate(linear));
    let tl = sc.finish();
    let half = at(&tl, a, 0.5);
    assert_eq!(half.children.len(), 3);
    near(half.children[0].center(), UP * 0.5);
    near(half.children[1].center(), RIGHT + UP * 0.5);
    assert!((alpha(&half.children[2]) - 0.5).abs() < 1e-4);
}

#[test]
fn groups_in_groups() {
    let mut sc = scene();
    let a = vgroup![vgroup![Square(1.0), Circle(1.0)].shift(LEFT), Star(5, 1.0)];
    let b = vgroup![
        Star(5, 1.0).shift(UP),
        vgroup![vgroup![Square(1.0).shift(RIGHT)]]
    ];
    let (a, b) = (sc.add(a), sc.add_hidden(b));
    // a part keeps its place among the pieces
    let part = sc.resolve(a.part(&[0, 1]));
    sc.play(FadeOut(part));
    sc.play(TransformMatchingShapes(a, b).rate(linear));
    let tl = sc.finish();
    let half = at(&tl, a, 1.5);
    near(half.children[0].children[0].center(), ORIGIN);
    near(half.children[1].center(), star() + UP * 0.5);
    let circles = |t: f32| {
        let items = tl.frame_at(t).unwrap().items;
        let is_circle = |v: &&VItem| (v.width() - 2.0).abs() < 1e-3 && alpha(v) > 0.0;
        items.iter().filter(is_circle).count()
    };
    assert_eq!((circles(0.5), circles(1.5)), (1, 0));
}

/// A shape alone, which has points in its root.
#[test]
fn a_shape_alone() {
    for same in [true, false] {
        let mut sc = scene();
        let a = sc.add(Square(1.0));
        let b = if same {
            sc.add_hidden(Square(2.0).shift(RIGHT * 2.0))
        } else {
            sc.add_hidden(Circle(1.0).shift(RIGHT * 2.0))
        };
        sc.play(TransformMatchingShapes(a, b).rate(linear));
        let tl = sc.finish();
        let half = at(&tl, a, 0.5);
        near(half.center(), RIGHT);
        assert_eq!(half.children.len(), usize::from(!same));
        assert_eq!(alpha(&half), if same { 1.0 } else { 0.5 });
    }
}

#[test]
fn along_an_arc() {
    let mut sc = scene();
    let (a, b) = (sc.add(Square(1.0).shift(LEFT)), Square(1.0).shift(RIGHT));
    sc.play(TransformMatchingShapes(a, b).path_arc(PI));
    near(at(&sc.finish(), a, 0.5).center(), DOWN);
}

/// From the scene to something fixed on the screen, with the camera elsewhere: it starts where it
/// is seen.
#[test]
fn between_placements() {
    let mut sc = scene();
    let camera = sc.camera();
    sc.play(camera.anim().move_to(RIGHT * 2.0));
    let a = sc.add(vgroup![Square(1.0).shift(RIGHT * 2.0), Star(5, 1.0)]);
    let b = sc.add_hidden(vgroup![Star(5, 1.0).shift(UP), Square(1.0).shift(LEFT)].fixed());
    sc.play(TransformMatchingShapes(a, b).rate(linear));
    let tl = sc.finish();
    let half = at(&tl, a, 1.5);
    assert_eq!(half.placement, Some(Placement::Screen));
    near(half.children[0].center(), LEFT * 0.5);
    near(half.children[1].center(), star() + LEFT + UP * 0.5);
}

/// Several parts of an item: the rest of it stays.
#[test]
fn several_parts() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square(1.0), Star(5, 1.0).shift(LEFT), Circle(1.0)]);
    let b = sc.add_hidden(vgroup![Star(5, 1.0).shift(UP), Square(1.0), Triangle(1.0)]);
    sc.play(TransformMatchingShapes(g.parts(&[&[0], &[1]]), b).rate(linear));
    let tl = sc.finish();
    let half = at(&tl, g, 0.5);
    assert_eq!(half.children.len(), 3);
    assert_eq!(half.children[1].children.len(), 2);
    assert_eq!(half.children[2], Circle(1.0).build());
}

// ---- FadeTransform ----

#[test]
fn both_go_together() {
    let mut sc = scene();
    let a = sc.add(Rectangle(1.0, 2.0).shift(LEFT * 2.0));
    let b = sc.add_hidden(Rectangle(3.0, 1.0).shift(RIGHT * 2.0));
    let before = (sc.get(a).clone(), sc.get(b).clone());
    sc.play(FadeTransform(a, b).rate(linear));
    assert_eq!((sc.get(a), sc.get(b)), (&before.0, &before.1));
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [0.0, 0.25, 0.5, 0.75] {
        let (x, y) = (at(&tl, a, t), at(&tl, b, t));
        near(x.center(), y.center());
        near(x.center(), RIGHT * (4.0 * t - 2.0));
        for v in [&x, &y] {
            assert!((v.width() - (1.0 + 2.0 * t)).abs() < 1e-4);
            assert!((v.height() - (2.0 - t)).abs() < 1e-4);
        }
        assert!((alpha(&x) - (1.0 - t)).abs() < 1e-4 && (alpha(&y) - t).abs() < 1e-4);
    }
    assert!(tl.eval_item(a, 1.5).is_none());
    assert_eq!(at(&tl, b, 1.5), before.1);
}

/// What is flat in one direction has no size to stretch.
#[test]
fn a_line_into_a_square() {
    let mut sc = scene();
    let a = sc.add(Line(LEFT, RIGHT));
    let b = Square(1.0).on(&mut sc);
    sc.play(FadeTransform(a, b));
    let tl = sc.finish();
    for t in [0.0, 0.5, 0.9] {
        for v in [at(&tl, a, t), at(&tl, b, t)] {
            assert!(v.points.iter().all(|p| p.is_finite()), "{t}");
        }
    }
}

#[test]
#[should_panic(expected = "whose placements are not the same")]
fn only_with_the_same_placement() {
    let mut sc = scene();
    let a = sc.add(Square(1.0));
    sc.play(FadeTransform(a, Square(1.0).fixed()));
}
