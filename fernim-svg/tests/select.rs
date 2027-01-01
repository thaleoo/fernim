//! Selection by id.

use fernim_core::prelude::*;
use fernim_svg::{SvgHandleExt, SvgItem};

const DOC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
  <g id="left"><rect id="l1" x="0" y="0" width="40" height="50" fill="#ff0000"/></g>
  <g id="right"><rect id="r1" x="60" y="0" width="40" height="50" fill="#0000ff"/></g>
</svg>"##;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn select_id_animates_only_that_group() {
    let mut sc = scene();
    let h = sc.add(SvgItem::from_str(DOC).unwrap());
    let left_before = sc.get(h).part("left").unwrap().center();
    let right_before = sc.get(h).part("right").unwrap().center();
    let left = sc.resolve(h.select_id("left"));
    sc.play(left.anim().shift(UP));
    let item = sc.get(h);
    assert!((item.part("left").unwrap().center() - left_before - UP).length() < 1e-4);
    assert!((item.part("right").unwrap().center() - right_before).length() < 1e-4);
    // The handle reads back the selected subtree itself.
    assert_eq!(sc.get(left), sc.get(h).part("left").unwrap());
}

#[test]
fn unknown_id_panics_listing_known_ids() {
    let err = std::panic::catch_unwind(|| {
        let mut sc = scene();
        let h = sc.add(SvgItem::from_str(DOC).unwrap());
        sc.resolve(h.select_id("nope"));
    })
    .unwrap_err();
    let msg = err
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap();
    assert!(msg.contains("\"nope\""), "{msg}");
    for id in ["left", "right", "l1", "r1"] {
        assert!(msg.contains(id), "{msg}");
    }
}

#[test]
fn panic_lists_at_most_ten_ids() {
    let body: String = (0..15)
        .map(|i| format!(r#"<rect id="n{i:02}" x="{i}" width="1" height="1"/>"#))
        .collect();
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 1">{body}</svg>"#);
    let err = std::panic::catch_unwind(|| {
        let mut sc = scene();
        let h = sc.add(SvgItem::from_str(&svg).unwrap());
        sc.resolve(h.select_id("nope"));
    })
    .unwrap_err();
    let msg = err.downcast_ref::<String>().unwrap();
    assert_eq!(
        msg.matches("n0").count() + msg.matches("n1").count(),
        10,
        "{msg}"
    );
}

#[test]
fn unknown_id_does_not_resolve() {
    let mut sc = scene();
    let h = sc.add(SvgItem::from_str(DOC).unwrap());
    assert!(sc.try_resolve(h.select_id("nope")).is_none());
    assert!(sc.try_resolve(h.select_id("right")).is_some());
}

/// `DOC` after a `Transform` into a drawing with one group and one shape.
fn transformed() -> (Scene, Handle<SvgItem>) {
    let one = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9">
      <g id="only"><circle id="c" cx="4" cy="4" r="4"/></g>
    </svg>"#;
    let mut sc = scene();
    let h = sc.add(SvgItem::from_str(DOC).unwrap());
    let target = sc.add_hidden(SvgItem::from_str(one).unwrap());
    sc.play(Transform::new(h, target));
    (sc, h)
}

#[test]
fn part_removed_by_a_transform_does_not_resolve() {
    let (mut sc, h) = transformed();
    assert!(sc.get(h).ids().contains_key("r1"));
    assert!(sc.try_resolve(h.select_id("r1")).is_none());
    assert!(sc.try_resolve(h.select_id("right")).is_none());
    // The ids are still those of the first document: `l1` is now the circle.
    let l1 = sc.try_resolve(h.select_id("l1")).unwrap();
    assert_eq!(sc.get(l1), &sc.get(h).root().children[0].children[0]);
}

#[test]
fn select_id_says_that_the_part_is_gone() {
    let err = std::panic::catch_unwind(|| {
        let (mut sc, h) = transformed();
        sc.resolve(h.select_id("r1"));
    })
    .unwrap_err();
    let msg = err.downcast_ref::<String>().unwrap();
    assert!(msg.contains("\"r1\"") && msg.contains("Transform"), "{msg}");
}

#[test]
fn an_element_shown_only_by_an_updater_does_not_resolve() {
    let svg = |body: &str| {
        let source =
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9">{body}</svg>"#);
        SvgItem::from_str(&source).unwrap()
    };
    let mut sc = scene();
    let h = sc.add(svg(r#"<rect id="a" width="1" height="1"/>"#));
    let two =
        svg(r#"<rect id="a" width="1" height="1"/><rect id="b" x="2" width="1" height="1"/>"#);
    sc.always_redraw(h, move |_| two.clone());
    assert!(sc.try_resolve(h.select_id("b")).is_none());
    let err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sc.resolve(h.select_id("b"));
    }));
    let err = err.unwrap_err();
    let msg = err.downcast_ref::<String>().unwrap();
    assert!(msg.contains("\"b\"") && msg.contains("updater"), "{msg}");
    assert!(!msg.contains("Transform"), "{msg}");
}
