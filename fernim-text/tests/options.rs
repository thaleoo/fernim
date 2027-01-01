//! An option of a text, a formula or a number that is given after what was done to it.

use fernim_core::prelude::*;
use fernim_text::{Align, DecimalNumber, Tex, Text};
use std::fmt::Debug;

type Edit = fn(&mut VItem);
type Change<T> = fn(T) -> T;

/// What takes an item somewhere, from the origin.
const PLACES: [(&str, Edit); 5] = [
    ("moved", |v| _ = v.move_to((2.0, 1.0))),
    ("turned", |v| {
        v.rotate_about(0.7, ORIGIN).shift(LEFT + UP);
    }),
    ("scaled", |v| _ = v.scale(0.3).move_to(DR)),
    ("stretched", |v| {
        v.stretch(2.0, 0).rotate_about(-2.0, ORIGIN).shift(DOWN);
    }),
    ("in space", |v| {
        v.rotate_axis(1.0, UR, ORIGIN).shift(OUT + UP);
    }),
];

#[track_caller]
fn assert_near(a: &VItem, b: &VItem, case: &str) {
    let (a, b) = (a.family(), b.family());
    assert_eq!(a.len(), b.len(), "{case}");
    for (a, b) in a.into_iter().zip(b) {
        assert_eq!(a.points.len(), b.points.len(), "{case}");
        let far = a.points.iter().zip(&b.points).map(|(p, q)| p.distance(*q));
        let far = far.fold(0.0, f32::max);
        assert!(far < 1e-3, "{case}: {far}");
        assert_eq!(a.stroke.width, b.stroke.width, "{case}");
        assert!((a.fill.opacity - b.fill.opacity).abs() < 1e-5, "{case}");
        let (p, q) = (a.fill.paint.color(), b.fill.paint.color());
        let far = (p.0 - q.0).abs() + (p.1 - q.1).abs() + (p.2 - q.2).abs();
        assert!(far < 1e-2, "{case}: {p:?} and {q:?}");
        assert_eq!((a.placement, a.z_index), (b.placement, b.z_index), "{case}");
    }
}

/// `item` is the same if each option goes after what places it as if it goes before.
fn any_order<T: Visual + Clone + Debug>(item: T, options: &[(&str, Change<T>)]) {
    for (name, change) in options {
        for (place, edit) in PLACES {
            let case = format!("{name}, {place}");
            let mut before = change(item.clone());
            edit(before.root_mut());
            let mut after = item.clone();
            edit(after.root_mut());
            let after = change(after);
            assert_near(after.root(), before.root(), &case);
            // and one more option
            let again = change(change(after));
            assert_near(again.root(), change(before).root(), &case);
        }
        // one that was only looked at is just as if it was not
        let seen = item.clone();
        seen.root();
        assert_eq!(change(seen).root(), change(item.clone()).root(), "{name}");
    }
}

#[test]
fn the_options_of_a_text_go_in_any_order() {
    any_order(
        Text("some *words* \\ here"),
        &[
            ("font_size", |t| t.font_size(90.0)),
            ("color", |t| t.color(RED)),
            ("font", |t| t.font("DejaVu Sans Mono")),
            ("wrap", |t| t.wrap(1.0)),
            ("align", |t| t.align(Align::Right)),
            ("t2c", |t| t.t2c([("some", BLUE)])),
            ("backdrop", |t| t.backdrop(BLACK, 5.0)),
            ("try_build", |t| t.try_build().unwrap()),
        ],
    );
}

#[test]
fn the_options_of_a_formula_go_in_any_order() {
    any_order(
        Tex("x^2 / 2 = sqrt(y)"),
        &[
            ("font_size", |t| t.font_size(20.0)),
            ("color", |t| t.color(RED)),
            ("t2c", |t| t.t2c([("y", BLUE)])),
            ("backdrop", |t| t.backdrop(BLACK, 5.0)),
        ],
    );
}

#[test]
fn the_options_of_a_number_go_in_any_order() {
    any_order(
        DecimalNumber(1234.5).unit("\" cm\""),
        &[
            ("font_size", |n| n.font_size(90.0)),
            ("color", |n| n.color(RED)),
            ("font", |n| n.font("DejaVu Sans Mono")),
            ("decimals", |n| n.decimals(4)),
            ("include_sign", |n| n.include_sign()),
            ("group_with_commas", |n| n.group_with_commas(false)),
            ("unit", |n| n.unit("%")),
            ("anchor", |n| n.anchor(RIGHT)),
            ("backdrop", |n| n.backdrop(BLACK, 5.0)),
        ],
    );
}

#[test]
fn a_number_still_counts_after_an_option() {
    let mut a = DecimalNumber(5.0).font_size(80.0).color(RED);
    a.root_mut().rotate_about(0.5, ORIGIN).shift(UP);
    let mut b = DecimalNumber(5.0);
    b.root_mut().rotate_about(0.5, ORIGIN).shift(UP);
    let mut b = b.font_size(80.0).color(RED);
    for value in [12345.0, 7.0] {
        a.set_value(value);
        b.set_value(value);
        assert_near(a.root(), b.root(), "counting");
        b = b.decimals(2);
        assert_near(a.root(), b.root(), "an option in between");
    }
}

#[test]
fn an_option_keeps_how_all_of_it_was_painted() {
    let t = Text("words").stroke(RED, 3.0).opacity(0.4).z_index(7);
    let t = t.font_size(80.0).t2c([("wo", BLUE)]);
    for (i, letter) in t.root().children.iter().enumerate() {
        assert_eq!((letter.stroke.width, letter.z_index), (3.0, 7));
        assert!((letter.fill.opacity - 0.4).abs() < 1e-5);
        let color = if i < 2 { BLUE } else { WHITE };
        assert_eq!(letter.fill.paint, color.into());
    }
    let n = DecimalNumber(1.0).fill(YELLOW, 0.5).decimals(4);
    let all = |f: &dyn Fn(&VItem) -> bool| n.root().children.iter().all(f);
    assert_eq!(n.root().children.len(), 6);
    assert!(all(
        &|v| v.fill.paint == YELLOW.into() && v.fill.opacity == 0.5
    ));
    // a gradient too, as large as the text
    let across = |x: f32, y: f32| {
        let at = |x: f32| Vec3::new(x, y, 0.0);
        Paint::linear(at(-x), at(x), [(0.0, RED), (1.0, BLUE)])
    };
    let t = Text("words").fill(across(1.0, 0.0), 1.0);
    let t = t.shift(UP).font_size(96.0);
    let [now, want] =
        [&t.root().children[0].fill.paint, &across(2.0, 1.0)].map(|p| format!("{p:?}"));
    assert_eq!(now, want);
}

#[test]
fn the_last_color_wins() {
    let is = |v: &VItem, c: Color| v.children.iter().all(|v| v.fill.paint == c.into());
    let t = Text("words").fill(BLUE, 1.0).shift(UP);
    assert!(is(t.clone().font_size(20.0).root(), BLUE));
    assert!(is(t.color(RED).root(), RED));
    let n = DecimalNumber(3.0).fill(BLUE, 1.0).shift(UP);
    assert!(is(n.clone().font_size(20.0).root(), BLUE));
    assert!(is(n.color(RED).root(), RED));
    let n = DecimalNumber(3.0).fill(BLUE, 1.0).font_size(20.0);
    assert!(is(n.fill(WHITE, 1.0).font_size(30.0).root(), WHITE));
    let t = Text("words").fill(BLUE, 1.0).font_size(20.0);
    assert!(is(t.fill(WHITE, 1.0).font_size(30.0).root(), WHITE));
    // also over the words that had their own
    let t = Text("words").t2c([("wo", GREEN)]).fill(BLUE, 1.0);
    assert!(is(t.font_size(20.0).root(), BLUE));
    let behind = |v: &VItem| v.children[0].backdrop.clone().unwrap().paint;
    let t = Text("a").backdrop(RED, 3.0).shift(UP).font_size(20.0);
    assert_eq!(behind(t.clone().root()), RED.into());
    assert_eq!(behind(t.backdrop(BLUE, 3.0).root()), BLUE.into());
    let n = DecimalNumber(3.0).fill(BLUE, 1.0).backdrop(RED, 3.0);
    assert_eq!(behind(n.backdrop(BLACK, 2.0).root()), BLACK.into());
}

/// In a vertical video, the edge is not where the text was put before it was in the scene.
#[test]
fn an_option_after_an_edge_still_knows_the_frame() {
    let mut sc = Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    });
    let place = |sc: &mut Scene, t: Text| {
        let h = sc.add(t);
        sc.get(h).root().center()
    };
    let a = place(&mut sc, Text("a").to_edge(RIGHT, 0.5).color(RED));
    let b = place(&mut sc, Text("a").color(RED).to_edge(RIGHT, 0.5));
    assert!(a.distance(b) < 1e-4, "{a} and {b}");
    let edge = sc.frame().right().x;
    assert!(a.x < edge && a.x > edge - 1.5, "{a}");
    let n = sc.add(DecimalNumber(1.0).to_edge(RIGHT, 0.5).color(RED));
    let x = sc.get(n).root().right().x;
    assert!((x - edge + 0.5).abs() < 1e-3, "{x} and {edge}");
}

#[test]
fn a_wrong_option_is_told_when_it_is_built() {
    let t = Text("a").shift(UP).font("No Such Font");
    assert!(t.try_build().is_err());
    let n = DecimalNumber(1.0).shift(UP).font("No Such Font");
    assert!(n.try_build().is_err());
}
