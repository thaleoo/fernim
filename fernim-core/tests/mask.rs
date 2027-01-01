//! `Mask`: what goes in it, and when its shapes are drawn on their own.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::timeline::Frame;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn square(x: f32) -> VItem {
    Square(1.0).fill(BLUE, 1.0).shift(RIGHT * x)
}

/// Where the items of a frame are. A mask is what is seen through it, and its shapes.
#[derive(Debug, PartialEq)]
enum Seen {
    At(f32),
    Mask(Vec<Seen>, Vec<Seen>),
}
use Seen::At;

fn seen(frame: &Frame) -> Vec<Seen> {
    let one = |v: &VItem| match &v.kind {
        Kind::Offscreen(offscreen) => {
            let mask = offscreen.mask.as_ref().map(seen).unwrap_or_default();
            Seen::Mask(seen(&offscreen.frame), mask)
        }
        _ => At(v.center().x),
    };
    frame.items.iter().map(one).collect()
}

#[test]
fn its_shapes_are_only_in_it() {
    let mut sc = scene();
    let [one, _two, shape] = [1.0, 2.0, 3.0].map(|x| sc.add(square(x)));
    sc.wait(1.0);
    let mask = sc.add(Mask(one, shape));
    sc.wait(1.0);
    sc.remove(mask);
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t: f32| seen(&tl.frame_at(t).unwrap());
    // before it, the shape is an item like any other
    assert_eq!(at(0.5), [At(1.0), At(2.0), At(3.0)]);
    let through = || Seen::Mask(vec![At(1.0)], vec![At(3.0)]);
    assert_eq!(at(1.5), [At(2.0), through()]);
    // and after it, it is still a shape
    assert_eq!(at(2.5), [At(1.0), At(2.0)]);
}

#[test]
fn a_hidden_shape_is_shown_in_it() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let shape = square(3.0).on(&mut sc);
    let mask = Mask(one, shape).on(&mut sc);
    sc.wait(1.0);
    sc.play(FadeIn(mask));
    sc.play(shape.anim().shift(RIGHT).rate(linear));
    sc.play(FadeOut(shape));
    sc.wait(1.0);
    let tl = sc.finish();
    let at = |t: f32| seen(&tl.frame_at(t).unwrap());
    // neither is the shape on its own while the mask is hidden
    assert_eq!(at(0.5), [At(1.0)]);
    assert_eq!(at(1.5), [Seen::Mask(vec![At(1.0)], vec![At(3.0)])]);
    assert_eq!(at(2.5), [Seen::Mask(vec![At(1.0)], vec![At(3.5)])]);
    // without a shape there is nothing to see through
    assert_eq!(at(4.5), [Seen::Mask(vec![At(1.0)], vec![])]);
}

#[test]
fn several_shapes_and_one_in_another() {
    let mut sc = scene();
    let [one, two, a, b, c] = [1.0, 2.0, 3.0, 4.0, 5.0].map(|x| sc.add(square(x)));
    let union = sc.add(Mask((one, two), [a, b]));
    sc.add(Mask(union, c));
    sc.wait(1.0);
    let union = Seen::Mask(vec![At(1.0), At(2.0)], vec![At(3.0), At(4.0)]);
    let items = seen(&sc.finish().frame_at(0.5).unwrap());
    assert_eq!(items, [Seen::Mask(vec![union], vec![At(5.0)])]);
}

#[test]
fn a_shape_is_not_in_the_whole_scene() {
    let mut sc = scene();
    let [_one, shape, _two] = [1.0, 2.0, 3.0].map(|x| sc.add(square(x)));
    sc.add(Mask::scene(shape));
    sc.wait(1.0);
    let items = seen(&sc.finish().frame_at(0.5).unwrap());
    assert_eq!(items, [Seen::Mask(vec![At(1.0), At(3.0)], vec![At(2.0)])]);
}

#[test]
fn a_shape_without_fill_is_filled_as_its_outline() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let empty = Circle(1.0)
        .stroke(Color(1.0, 0.0, 0.0, 0.5), 2.0)
        .on(&mut sc);
    let half = Circle(1.0).fill(GREEN, 0.3).on(&mut sc);
    sc.add(Mask(one, (empty, half)));
    sc.wait(1.0);
    let frame = sc.finish().frame_at(0.5).unwrap();
    let Kind::Offscreen(offscreen) = &frame.items[0].kind else {
        panic!("{:?}", frame.items[0].kind);
    };
    let shapes = &offscreen.mask.as_ref().unwrap().items;
    let expected = Fill::new(Color(1.0, 0.0, 0.0, 0.5), 1.0);
    assert_eq!(shapes[0].fill.paint, expected.paint);
    assert_eq!(shapes[0].fill.opacity, 1.0);
    assert_eq!(shapes[1].fill.opacity, 0.3);
}

#[test]
fn its_edge_and_its_side_are_parameters() {
    let mut sc = scene();
    let [one, shape] = [1.0, 2.0].map(|x| sc.add(square(x)));
    let mask = Mask(one, shape).feather(0.4).invert();
    let mask = sc.add(mask);
    let get = |sc: &Scene, name| sc.get(mask).shader().get(name);
    assert_eq!(get(&sc, "feather"), Some(0.4.into()));
    assert_eq!(get(&sc, "invert"), Some(1.0.into()));
    sc.play(mask.anim().param("invert", 0.0));
    assert_eq!(get(&sc, "invert"), Some(0.0.into()));
}

#[test]
#[should_panic(expected = "is a part; an effect takes whole items")]
fn a_part_is_not_a_shape() {
    let mut sc = scene();
    let one = sc.add(square(1.0));
    let group = sc.add(VItem::group(vec![square(1.0), square(2.0)]));
    let part = sc.resolve(group.part(&[0]));
    sc.add(Mask(one, part));
}
