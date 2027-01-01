//! `SvgItem` under the core animations. No GPU involved.

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::scene::FRAME_HEIGHT;
use fernim_svg::SvgItem;

const SQUARES: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 10">
  <rect id="a" width="10" height="10" fill="#ff0000"/>
  <rect id="b" x="20" width="10" height="10" fill="#0000ff"/>
</svg>"##;
const TRIANGLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
  <path id="t" d="M0 10 L10 10 L5 0 Z" fill="#00ff00"/>
</svg>"##;

const RED_RECT: Color = Color(1.0, 0.0, 0.0, 1.0);
const BLUE_RECT: Color = Color(0.0, 0.0, 1.0, 1.0);

#[test]
fn write_then_transform() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add_hidden(SvgItem::from_str(SQUARES).unwrap());
    let b = sc.add_hidden(SvgItem::from_str(TRIANGLE).unwrap());
    let (squares, triangle) = (sc.get(a).root().clone(), sc.get(b).root().clone());
    sc.play(Write::new(a).rate(linear));
    assert_eq!(sc.time(), 1.0);
    assert_eq!(sc.get(a).root(), &squares);
    sc.play(Transform::new(a, b).rate(linear));
    assert_eq!(sc.get(a).root(), &triangle);
    let tl = sc.finish();

    // Early in the `Write` only the first square has been started.
    let early = tl.eval_item(a, 0.1).unwrap();
    let curves = |id: &str| early.part(id).unwrap().points.len() / 4;
    assert!((1..4).contains(&curves("a")), "{}", curves("a"));
    assert_eq!(curves("b"), 0);
    assert_eq!(tl.eval_item(a, 1.0).unwrap().root(), &squares);

    // Halfway through the `Transform` the first square is half green and the
    // second one, which has no counterpart, is half gone.
    let mid = tl.eval_item(a, 1.5).unwrap();
    let first = mid.part("a").unwrap();
    assert!(
        (first.fill.paint.color().0 - 0.5).abs() < 1e-3
            && (first.fill.paint.color().1 - 0.5).abs() < 1e-3
    );
    assert!((mid.part("b").unwrap().fill.opacity - 0.5).abs() < 1e-3);
    assert_eq!(tl.eval_item(a, 2.0).unwrap().root(), &triangle);
}

#[test]
fn parts_are_found_while_it_turns_into_a_sphere() {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add(SvgItem::from_str(SQUARES).unwrap());
    let b = sc.add_hidden(Sphere::new(1.0));
    let blue = sc.resolve(a.part(&[1]));
    sc.always(blue, |v, _| v.fill.rule = FillRule::EvenOdd);
    sc.play(Transform::new(a, b).rate(linear));
    let tl = sc.finish();
    let half = tl.eval_item(a, 0.5).unwrap();
    assert_eq!(half.root().children.len(), 4);
    assert!(matches!(half.root().children[1].kind, Kind::Mesh(_)));
    let part = |id: &str| half.part(id).unwrap();
    assert_eq!(part("a").fill.paint.color(), RED_RECT);
    assert_eq!(part("b").fill.paint.color(), BLUE_RECT);
    assert_eq!(part("b").fill.rule, FillRule::EvenOdd);
    assert_ne!(part("a").fill.rule, FillRule::EvenOdd);
}

#[test]
fn an_svg_can_be_placed_and_drawn_by_value() {
    let mut sc = Scene::new(SceneConfig::default());
    let squares = SvgItem::from_str(SQUARES).unwrap();
    sc.play(Write::new(squares.to_edge(DOWN, 0.0)));
    let items = sc.finish().frame_at(1.0).unwrap().items;
    let lowest = |v: &VItem| (v.bottom().y + FRAME_HEIGHT / 2.0).abs() < 1e-4;
    assert_eq!(items.iter().filter(|v| lowest(v)).count(), 2);
}
