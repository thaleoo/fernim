#![cfg(feature = "auto-register")]
//! `#[scene]` registration. This crate lists neither `inventory` nor any
//! dependency of it: the expansion must resolve through `fernim`.

use fernim::prelude::*;

#[scene]
fn auto_one(sc: &mut Scene) {
    sc.wait(0.5);
}

#[scene]
fn auto_two(sc: &mut Scene) {
    sc.wait(0.5);
}

#[test]
fn scene_attribute_registers() {
    let names: Vec<&str> = fernim::registered_scenes().iter().map(|d| d.name).collect();
    assert!(names.contains(&"auto_one"), "{names:?}");
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn registered_scene_builds() {
    let defs = fernim::registered_scenes();
    let def = defs.iter().find(|d| d.name == "auto_two").unwrap();
    let tl = fernim::registry::build_timeline(def, SceneConfig::default());
    assert_eq!(tl.frame_count(), 30);
}
