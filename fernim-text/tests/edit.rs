//! A text is changed in place as a `VItem`.

use fernim_core::prelude::*;
use fernim_text::{DecimalAnimExt, DecimalNumber, Tex, Text};

#[test]
fn a_text_a_formula_and_a_number_are_changed_as_a_circle() {
    fn change<T: Visual>(sc: &mut Scene, h: Handle<T>) {
        sc.set(h, |v| {
            v.move_to(UR).scale_about(2.0, UR).fill(RED, 1.0);
        });
        let root = sc.get(h).root();
        assert!((root.center() - UR).length() < 1e-4);
        let inks = root.family().into_iter().filter(|v| !v.points.is_empty());
        assert!(inks.into_iter().all(|v| v.fill.paint == RED.into()));
    }
    let mut sc = Scene::new(SceneConfig::default());
    let (text, tex) = (sc.add(Text("abc")), sc.add(Tex("x^2")));
    let (number, circle) = (sc.add(DecimalNumber(3.5)), sc.add(Circle(1.0)));
    change(&mut sc, text);
    change(&mut sc, tex);
    change(&mut sc, number);
    change(&mut sc, circle);
}

#[test]
fn a_text_goes_to_the_edge_of_a_vertical_video() {
    let mut sc = Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..Default::default()
    });
    let text = sc.add(Text("abc").to_edge(UL, 0.5));
    let number = sc.add(DecimalNumber(3.5));
    sc.set(number, |n| {
        n.to_edge(RIGHT, 0.5);
    });
    sc.play(number.anim().value(12.5));
    let left = sc.get(text).root().edge(UL);
    assert!(
        (left - Vec3::new(-1.75, 3.5, 0.0)).length() < 1e-4,
        "{left}"
    );
    let center = sc.get(number).root().center();
    assert!(center.x > 0.5 && center.x < 2.25, "{center}");
}
