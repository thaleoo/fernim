//! Each constructor without `::new` gives the same as its `new`.

use fernim_core::prelude::*;
use fernim_core::timeline::Frame;
use fernim_text::{
    AddTextLetterByLetter, DecimalNumber, RemoveTextLetterByLetter, Tex, Text,
    TransformMatchingStrings,
};
use std::fmt::Debug;

fn same<T: Debug>(short: T, long: T) {
    assert_eq!(format!("{short:?}"), format!("{long:?}"));
}

/// A frame in the middle of the animation that `make` builds on two formulas.
fn played<A: Animation + 'static>(make: impl FnOnce(Handle<Tex>, Handle<Tex>) -> A) -> Frame {
    let mut sc = Scene::new(SceneConfig::default());
    let a = sc.add(Tex::new("x + 1"));
    let b = sc.add_hidden(Tex::new("1 + x"));
    let anim = make(a, b);
    sc.play(anim);
    let frame = sc.finish().frame_at(0.5).unwrap();
    assert!(!frame.items.is_empty(), "nothing to compare");
    frame
}

#[test]
fn items() {
    same(Tex("x^2"), Tex::new("x^2"));
    same(Text("*hi*"), Text::new("*hi*"));
    same(DecimalNumber(2.5), DecimalNumber::new(2.5));
}

#[test]
fn animations() {
    assert_eq!(
        played(|a, _| AddTextLetterByLetter(a)),
        played(|a, _| AddTextLetterByLetter::new(a))
    );
    assert_eq!(
        played(|a, _| RemoveTextLetterByLetter(a).time_per_char(0.3)),
        played(|a, _| RemoveTextLetterByLetter::new(a).time_per_char(0.3))
    );
    assert_eq!(
        played(TransformMatchingStrings),
        played(TransformMatchingStrings::new)
    );
}
