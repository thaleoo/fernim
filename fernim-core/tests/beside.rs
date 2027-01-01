//! `ItemExt::beside`: at once next to a point or an item, and when it is added next to
//! what is in a scene.

use fernim_core::item::Point;
use fernim_core::prelude::*;
use fernim_core::scene::{Edge, Near};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

/// `h` is `buff` above the point `p`.
#[track_caller]
fn assert_above(sc: &Scene, h: Handle<VItem>, p: Vec3, buff: f32) {
    assert_close(sc.get(h).bottom(), p + UP * buff);
}

#[test]
fn beside_a_point_or_an_item_is_immediate() {
    let square = Square::new(2.0).shift(RIGHT);
    let wanted = Circle::new(0.5).shift(RIGHT + UP * 1.7);
    let circle: VItem = Circle::new(0.5).next_to(&square, UP, 0.2);
    assert_close(circle.center(), wanted.center());
    let circle: VItem = Circle::new(0.5).next_to(square.top(), UP, 0.2);
    assert_close(circle.center(), wanted.center());
    let circle: VItem = Circle::new(0.5).next_to((1.0, 1.0), UP, 0.2).fixed();
    assert_close(circle.center(), wanted.center());
    assert_eq!(circle.placement, wanted.fixed().placement);

    // an item keeps its type
    let axes: Axes = Axes::new().next_to((0.0, 0.0), UP, 0.0);
    assert_close(axes.root().bottom(), ORIGIN);
}

#[test]
fn beside_a_builder_or_a_point() {
    let square = Square::new(2.0).fill(RED, 1.0);
    let wanted = Circle::new(0.5).next_to(&square.clone().build(), UP, 0.2);
    assert_eq!(Circle::new(0.5).next_to(&square, UP, 0.2), wanted);
    // the builder is still there
    assert_eq!(square.build().width(), 2.0);

    let wanted = Circle::new(0.5).next_to((1.0, 2.0), UP, 0.2);
    let point = Point::from((1.0, 2.0));
    assert_eq!(Circle::new(0.5).next_to(point, UP, 0.2), wanted);
}

#[test]
fn beside_a_handle() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let circle = Circle::new(0.5).next_to(square, UP, 0.2);
    sc.play(square.anim().shift(RIGHT * 2.0));
    let shown = sc.add(circle.clone());
    let hidden = sc.add_hidden(circle.clone());
    let wanted = Circle::new(0.5).next_to(sc.get(square), UP, 0.2);
    assert_eq!(*sc.get(shown), wanted);
    assert_eq!(*sc.get(hidden), wanted);
    assert_above(&sc, shown, RIGHT * 2.0 + UP, 0.2);

    // it does not follow it, and another one goes to where it is by then
    sc.play(square.anim().shift(DOWN));
    assert_eq!(*sc.get(shown), wanted);
    let late = sc.add(circle);
    assert_above(&sc, late, RIGHT * 2.0, 0.2);

    let tl = sc.finish();
    assert!(tl.eval_item(shown, 1.5).is_some());
    assert!(tl.eval_item(hidden, 1.5).is_none());
}

#[test]
fn beside_a_handle_with_a_link_or_an_updater() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let pinned = sc.add(Dot::new(ORIGIN).pin(axes.at(2.0, 1.0)));
    let updated = sc.add(Square::new(1.0));
    sc.always(updated, move |v, cx| {
        v.move_to(cx.get(axes).c2p(-1.0, 0.0));
    });
    sc.play(axes.anim().x_range(0.0..=4.0, 1.0));
    for h in [pinned, updated] {
        let x = sc.add(Circle::new(0.5).next_to(h, UP, 0.2));
        assert_above(&sc, x, sc.get(h).top(), 0.2);
    }
    assert_close(sc.get(pinned).center(), sc.get(axes).c2p(2.0, 1.0));
}

#[test]
fn beside_a_part() {
    let mut sc = scene();
    let g = sc.add(vgroup![
        Square::new(1.0),
        Circle::new(1.0),
        Square::new(1.0)
    ]);
    let part = Dot::new(ORIGIN).next_to(g.part(&[1]), UP, 0.1);
    let parts = Dot::new(ORIGIN).next_to(g.parts(&[&[1], &[2]]), UP, 0.1);
    let known = sc.resolve(g.part(&[1]));
    sc.play(known.anim().shift(RIGHT * 3.0 + UP));
    let part = sc.add(part);
    assert_above(&sc, part, RIGHT * 3.0 + UP * 2.0, 0.1);
    let known = sc.add(Dot::new(ORIGIN).next_to(known, UP, 0.1));
    assert_eq!(sc.get(known), sc.get(part));
    // the middle of a box from (-0.5, -0.5) to (4, 2)
    let parts = sc.add(parts);
    assert_above(&sc, parts, Vec3::new(1.75, 2.0, 0.0), 0.1);
}

#[test]
fn beside_a_reference_to_a_handle_or_a_target() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0)]);
    let part = g.part(&[1]);
    let by_handle = Dot::new(ORIGIN).next_to(&g, UP, 0.1);
    let by_part = Dot::new(ORIGIN).next_to(&part, UP, 0.1);
    sc.play(part.anim().shift(UP));
    for dot in [by_handle, by_part] {
        let dot = sc.add(dot);
        assert_above(&sc, dot, UP * 2.0, 0.1);
    }
}

#[test]
fn a_fixed_item_goes_to_the_same_coordinates_of_the_frame() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0).shift(RIGHT));
    sc.play(sc.camera().anim().zoom(2.0).move_to(UP));
    let dot = sc.add(Dot::new(ORIGIN).next_to(square, UP, 0.2));
    let fixed = sc.add(Dot::new(ORIGIN).fixed().next_to(square, UP, 0.2));
    assert_above(&sc, fixed, RIGHT + UP, 0.2);
    assert_eq!(sc.get(fixed).points, sc.get(dot).points);
    assert_eq!(sc.get(fixed).placement, Some(Placement::Screen));
}

#[test]
fn a_target_of_a_beside_is_one_item() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let circle = Circle::new(0.5).next_to(square, UP, 0.2).into_target();
    sc.play(square.anim().shift(RIGHT * 2.0));
    sc.play(FadeIn::new(&circle));
    let h = sc.resolve(&circle);
    assert_above(&sc, h, RIGHT * 2.0 + UP, 0.2);
    let placed = sc.get(h).clone();

    sc.play(square.anim().shift(DOWN * 3.0));
    sc.play(Indicate::new(&circle));
    assert_eq!(sc.resolve(&circle), h);
    assert_eq!(*sc.get(h), placed);
    // the square and one circle
    assert_eq!(sc.finish().frame_at(4.0).unwrap().items.len(), 2);
}

#[test]
fn a_beside_can_be_printed() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let text = format!("{:?}", Circle::new(0.5).next_to(square, UP, 0.2));
    assert!(text.starts_with("Beside { item: Circle"), "{text}");
    assert!(text.contains("buff: 0.2"), "{text}");
}

#[test]
fn beside_a_new_item_that_is_a_target() {
    let mut sc = scene();
    let square = Square::new(2.0).shift(RIGHT).into_target();
    let circle = sc.add(Circle::new(0.5).next_to(square.clone(), UP, 0.2));
    assert_above(&sc, circle, RIGHT + UP, 0.2);
    sc.play(FadeIn::new(square));
    assert_eq!(sc.finish().frame_at(1.0).unwrap().items.len(), 2);
}

#[test]
#[should_panic(expected = "fernim: VItem#0 has no part [3]")]
fn beside_a_part_that_is_missing_panics() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square::new(1.0)]);
    sc.add(Dot::new(ORIGIN).next_to(g.part(&[3]), UP, 0.1));
}

#[test]
fn beside_coordinates_after_a_change_of_range() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let line = sc.add(NumberLine::new());
    let by_axes = Dot::new(ORIGIN).next_to(axes.at(2.0, 1.0), UP, 0.1);
    let by_line = Dot::new(ORIGIN).next_to(line.at(2.0), UP, 0.1);
    let before = sc.get(axes).c2p(2.0, 1.0);
    let first = sc.add(by_axes.clone());
    assert_above(&sc, first, before, 0.1);

    sc.play((
        axes.anim().x_range(0.0..=4.0, 1.0),
        line.anim().range(0.0..=8.0, 1.0),
    ));
    sc.play((axes.anim().shift(UP), line.anim().shift(DOWN * 2.0)));
    let now = sc.get(axes).c2p(2.0, 1.0);
    assert!((now - before).length() > 0.5);
    let h = sc.add(by_axes);
    assert_above(&sc, h, now, 0.1);
    let h = sc.add(by_line);
    assert_above(&sc, h, sc.get(line).n2p(2.0), 0.1);

    // it is not linked
    sc.play(axes.anim().shift(LEFT));
    assert_above(&sc, first, before, 0.1);
}

#[test]
fn beside_coordinates_of_squashed_axes() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.play(axes.anim().move_to((3.0, 1.0)));
    sc.play(axes.anim().scale(0.0));
    let dot = sc.add(Dot::new(ORIGIN).next_to(axes.at(2.0, 1.0), UP, 0.1));
    assert_above(&sc, dot, Vec3::new(3.0, 1.0, 0.0), 0.1);
    let dot = sc.add(Dot::new(ORIGIN).next_to(axes, UP, 0.1));
    assert_above(&sc, dot, Vec3::new(3.0, 1.0, 0.0), 0.1);
}

#[test]
fn beside_in_an_animation() {
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let a = sc.add(Square::new(1.0));
    let (b, circle) = (Circle::new(0.3), Circle::new(0.5));
    let turn = Transform::new(a, b.next_to(square, UP, 0.2));
    sc.play(square.anim().shift(RIGHT * 2.0));

    sc.play(FadeIn::new(circle.clone().next_to(square, UP, 0.2)));
    sc.play(turn);
    assert_above(&sc, a, RIGHT * 2.0 + UP, 0.2);

    // it is placed when the `play` begins, wherever it is in it
    sc.play(Succession::new((
        square.anim().shift(RIGHT),
        FadeIn::new(circle.next_to(square, UP, 0.2)),
    )));
    let frame = sc.finish().frame_at(5.0).unwrap();
    let above = |v: &&VItem| (v.width() - 1.0).abs() < 1e-4;
    let circles: Vec<_> = frame.items.iter().filter(above).collect();
    assert_eq!(circles.len(), 2);
    for c in circles {
        assert_close(c.bottom(), RIGHT * 2.0 + UP * 1.2);
    }
}

#[test]
fn edge_of_each_kind_of_neighbour() {
    /// `edge` gives the point that `beside` goes next to.
    #[track_caller]
    fn check<N: Near<Out<Dot>: Addable<Item = VItem>> + Clone>(sc: &mut Scene, near: N) {
        for direction in [UP, DOWN, RIGHT, UL] {
            let dot = sc.add(Dot::new(ORIGIN).next_to(near.clone(), direction, 0.3));
            let found = near.clone().edges().toward(sc, direction);
            let wanted = sc.get(dot).edge(-direction) - direction * 0.3;
            assert_close(found, wanted);
        }
    }
    let mut sc = scene();
    check(&mut sc, Point::from((1.0, 2.0)));
    check(&mut sc, UP * 2.0 + OUT);
    check(&mut sc, (1.0, 2.0));
    check(&mut sc, &Square::new(2.0));
    let circle = Circle::new(0.5).shift(LEFT);
    check(&mut sc, &circle);
    assert_close((&circle).edges().toward(&mut sc, UP), LEFT + UP * 0.5);

    let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0)]);
    let part = g.part(&[1]);
    let axes = sc.add(Axes::new());
    sc.play((
        part.anim().shift(RIGHT * 3.0 + UP),
        axes.anim().x_range(0.0..=4.0, 1.0),
    ));
    check(&mut sc, g);
    check(&mut sc, &g);
    check(&mut sc, part.clone());
    check(&mut sc, &part);
    assert_close(part.edges().toward(&mut sc, UL), RIGHT * 2.0 + UP * 2.0);
    check(&mut sc, axes.at(2.0, 1.0));
}

#[test]
fn an_edge_is_found_when_it_is_asked_for() {
    fn is_static<T: Clone + Send + Sync + 'static>(_: &T) {}
    let mut sc = scene();
    let square = sc.add(Square::new(2.0));
    let axes = sc.add(Axes::new());
    let loose = Square::new(2.0).build();
    let edges: [Edge; 3] = [square.edges(), axes.at(2.0, 1.0).edges(), (&loose).edges()];
    is_static(&edges);
    drop(loose);
    sc.play((
        square.anim().shift(RIGHT * 2.0),
        axes.anim().x_range(0.0..=4.0, 1.0),
    ));
    let wanted = [RIGHT * 2.0 + UP, sc.get(axes).c2p(2.0, 1.0), UP];
    for (edge, wanted) in edges.iter().zip(wanted) {
        assert_close(edge.toward(&mut sc, UP), wanted);
    }
    // the loose one is not added
    let mut sc = scene();
    assert_close(edges[2].toward(&mut sc, UP), UP);
    assert!(sc.finish().frame_at(0.0).unwrap().items.is_empty());
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn beside_another_scene_panics() {
    let square = scene().add(Square::new(1.0));
    scene().add(Dot::new(ORIGIN).next_to(square, UP, 0.1));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn beside_coordinates_of_another_scene_panics() {
    let axes = scene().add(Axes::new());
    scene().add(Dot::new(ORIGIN).next_to(axes.at(1.0, 1.0), UP, 0.1));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn beside_a_part_of_another_scene_panics() {
    let g = scene().add(vgroup![Square::new(1.0)]);
    scene().add(Dot::new(ORIGIN).next_to(g.part(&[0]), UP, 0.1));
}
