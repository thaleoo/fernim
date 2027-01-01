//! A user-defined `Visual` wrapper (no `Interpolate`) goes through the whole API.

use fernim_core::item::RenderList;
use fernim_core::prelude::*;

/// External wrapper: a root `VItem` plus data the engine knows nothing about.
#[derive(Clone, Debug, PartialEq)]
struct Labeled {
    root: VItem,
    label: String,
}

impl Item for Labeled {
    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }
}

impl Visual for Labeled {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

fn labeled() -> Labeled {
    let mut root = vgroup![Square::new(1.0), Circle::new(0.5)];
    root.root_mut().arrange(RIGHT, 0.5);
    Labeled {
        root,
        label: "x".into(),
    }
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn add_and_render() {
    let mut sc = scene();
    let h: Handle<Labeled> = sc.add(labeled());
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_at(0.5).unwrap().items.len(), 3);
    assert_eq!(tl.eval_item(h, 0.5).unwrap().label, "x");
}

#[test]
fn anim_builder_shift() {
    let mut sc = scene();
    let h = sc.add(labeled());
    let c0 = sc.get(h).root.center();
    sc.play(h.anim().shift(UP).scale(2.0).color(RED).rate(linear));
    let end = sc.get(h);
    assert!((end.root.center() - (c0 + UP)).length() < 1e-4);
    assert_eq!(end.root.stroke.paint.color(), RED);
    assert_eq!(end.label, "x");
    let tl = sc.finish();
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!((mid.root.center() - (c0 + UP * 0.5)).length() < 1e-4);
    assert_eq!(mid.label, "x");
}

#[test]
fn create_fade_in_fade_out() {
    let mut sc = scene();
    let h = sc.add_hidden(labeled());
    let start = sc.get(h).clone();
    sc.play(Create::new(h));
    assert_eq!(sc.get(h), &start);
    sc.play(FadeOut::new(h));
    sc.play(FadeIn::new(h));
    assert_eq!(sc.get(h), &start);
    let tl = sc.finish();
    assert!(tl.eval_item(h, 0.0).is_some(), "Create shows the item");
    let fading = tl.eval_item(h, 1.5).unwrap();
    assert!(fading.root.children[0].stroke.paint.color().3 < 1.0);
    assert_eq!(fading.label, "x");
    let end = tl.eval_item(h, 3.0).unwrap();
    assert_eq!(end, start);
}

#[test]
fn transform_to_and_from_vitem() {
    let mut sc = scene();
    let h = sc.add(labeled());
    let target = sc.add_hidden(Circle::new(2.0));
    sc.play(Transform::new(h, target));
    assert_eq!(&sc.get(h).root, sc.get(target));
    assert_eq!(sc.get(h).label, "x");

    let v = sc.add(Square::new(3.0));
    let other = sc.add_hidden(labeled());
    sc.play(Transform::new(v, other));
    assert_eq!(sc.get(v), &sc.get(other).root);

    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.5).unwrap().label, "x");
}

#[test]
fn part_animation() {
    let mut sc = scene();
    let h = sc.add(labeled());
    let before = sc.get(h).clone();
    let circle = sc.resolve(h.part(&[1]));
    sc.play(circle.anim().shift(UP));
    let after = sc.get(h);
    assert_eq!(after.root.children[0], before.root.children[0]);
    assert!(
        (after.root.children[1].center() - before.root.children[1].center() - UP).length() < 1e-4
    );
    assert_eq!(after.label, "x");
    let after = after.clone();
    let tl = sc.finish();
    let end = tl.eval_item(h, 1.0).unwrap();
    assert_eq!(end, after);
    let mid = tl.eval_item(circle, 0.5).unwrap();
    assert!(mid.center().y > before.root.children[1].center().y);
}
