//! A view of the scene inside of a rectangle, as an item.

use fernim_core::item::{Kind, RenderList, align_vitems};
use fernim_core::prelude::*;

fn camera(focus: Vec3, height: f32) -> Camera {
    let mut cam = Camera::default();
    (cam.focus, cam.height) = (focus, height);
    cam
}

fn seen_by(v: &VItem) -> Camera {
    let Kind::View { camera: cam, .. } = v.kind else {
        panic!("{:?} is not a view", v.kind);
    };
    cam
}

/// What a scene with `v` draws of it.
fn drawn(v: &VItem) -> Vec<VItem> {
    let mut out = RenderList::default();
    v.render(&mut out);
    let is_there = |v: &&VItem| !v.points.is_empty() && (v.has_fill() || v.has_stroke());
    out.items().iter().filter(is_there).cloned().collect()
}

#[test]
fn it_is_a_rectangle_on_the_screen() {
    let cam = camera(UP, 2.0);
    let v = VItem::view(cam, 4.0, 3.0);
    assert_eq!(seen_by(&v), cam);
    assert_eq!(v.points[0], Vec3::new(-2.0, 1.5, 0.0));
    let box_ = (Vec3::new(-2.0, -1.5, 0.0), Vec3::new(2.0, 1.5, 0.0));
    assert_eq!((v.points.len(), v.bounding_box()), (4, Some(box_)));
    assert_eq!(v.placement, Some(Placement::Screen));
    assert_eq!((v.fill.paint.color(), v.fill.opacity), (BLACK, 1.0));
    assert!(v.has_fill() && !v.has_stroke());
    assert!(v.curves().is_empty());

    let mut v = v;
    v.root_mut()
        .stroke(WHITE, 2.0)
        .shift(RIGHT)
        .scale_about(0.5, RIGHT);
    assert!(v.has_stroke());
    assert_eq!((v.width(), v.center()), (2.0, RIGHT));
    // what is seen through it does not look at the paint
    v.fill.paint = TRANSPARENT.into();
    assert!(v.has_fill());
    v.scale_opacity(0.0);
    assert!(!v.has_fill() && !v.has_stroke());
}

#[test]
fn it_has_no_backdrop() {
    let mut v = VItem::view(Camera::default(), 4.0, 3.0);
    v.root_mut().backdrop(RED, 8.0);
    assert_eq!(drawn(&v).len(), 1);
}

#[test]
fn between_two_the_camera_is_blended() {
    let (near, far) = (camera(LEFT, 2.0), camera(UP, 8.0));
    let a = VItem::view(near, 4.0, 3.0);
    let mut b = VItem::view(far, 2.0, 2.0);
    b.root_mut().shift(UP);
    let (from, to) = align_vitems(&a, &b);
    assert_eq!((&from, &to), (&a, &b));
    for t in [0.0, 0.3, 1.0] {
        let half = from.interpolate(&to, t);
        assert_eq!(seen_by(&half), near.interpolate(&far, t));
        assert_eq!(half.points[0], a.points[0].lerp(b.points[0], t));
    }
    // at the ends it is exactly one of them
    let mut bad = far;
    bad.height = f32::NAN;
    let to = VItem::view(bad, 2.0, 2.0);
    assert_eq!(seen_by(&a.interpolate(&to, 0.0)), near);
    assert_eq!(seen_by(&to.interpolate(&a, 1.0)), near);
}

#[test]
fn one_fades_out_and_something_else_in() {
    let view = VItem::view(Camera::default(), 4.0, 3.0);
    let square = || Square::new(2.0).fill(RED, 0.8).build();
    for other in [square().fixed(), square(), square().facing()] {
        for (a, b) in [(&view, &other), (&other, &view)] {
            let (from, to) = align_vitems(a, b);
            assert_eq!(drawn(&from.interpolate(&to, 0.0)), drawn(a));
            assert_eq!(drawn(&from.interpolate(&to, 1.0)), drawn(b));
            let half = drawn(&from.interpolate(&to, 0.5));
            let [x, y] = half.as_slice() else {
                panic!("{} items", half.len());
            };
            assert_eq!((&x.kind, &y.kind), (&a.kind, &b.kind));
            for v in [x, y] {
                let is_view = v.kind != Kind::Curves;
                assert_eq!(v.fill.opacity, if is_view { 0.5 } else { 0.4 });
                // it is only seen there
                assert!(!is_view || v.placement == Some(Placement::Screen));
            }
        }
    }
}

/// On the way to something in the scene it is where it was, wherever the camera is.
#[test]
fn a_transform_starts_where_it_is() {
    let mut sc = Scene::new(SceneConfig::default());
    let mut view = VItem::view(Camera::default(), 4.0, 3.0);
    view.root_mut().shift(UP);
    let h = sc.add(view.clone());
    let to = sc.add_hidden(Square::new(1.0));
    let cam = sc.camera();
    sc.set(cam, |c| (c.focus, c.height) = (RIGHT * 3.0, 2.0));
    sc.play(Transform::new(h, to).rate(linear));
    let tl = sc.finish();
    let items = tl.frame_at(1e-4).unwrap().items;
    let found = items.iter().find(|v| matches!(v.kind, Kind::View { .. }));
    let found = found.expect("it is still there");
    assert_eq!(found.placement, Some(Placement::Screen));
    assert!((found.center() - UP).length() < 1e-2);
    assert!((found.width() - 4.0).abs() < 1e-3);
}

#[test]
fn it_appears_and_is_written_as_an_image() {
    let mut view = VItem::view(Camera::default(), 4.0, 3.0);
    view.root_mut().stroke(WHITE, 2.0);
    let played = |play: &dyn Fn(&mut Scene, Handle<VItem>)| {
        let mut sc = Scene::new(SceneConfig::default());
        let h = sc.add_hidden(view.clone());
        play(&mut sc, h);
        let tl = sc.finish();
        let half = tl.eval_item(h, 0.5).unwrap();
        assert_eq!((&half.points, &half.kind), (&view.points, &view.kind));
        assert_eq!(tl.eval_item(h, 1.0).unwrap(), view);
        (half.fill.opacity, half.stroke.paint.color().3)
    };
    let half = (0.5, 0.5);
    assert_eq!(played(&|sc, h| sc.play(FadeIn::new(h).rate(linear))), half);
    assert_eq!(played(&|sc, h| sc.play(Create::new(h).rate(linear))), half);
    assert_eq!(played(&|sc, h| sc.play(Write::new(h).rate(linear))), half);
}

/// `Indicate` paints its border, and not what is behind the scene in it.
#[test]
fn a_highlight_leaves_its_background() {
    let mut sc = Scene::new(SceneConfig::default());
    let mut view = VItem::view(Camera::default(), 4.0, 3.0);
    view.root_mut().fill(BLUE, 1.0).stroke(WHITE, 2.0);
    let h = sc.add(vgroup![view, Square::new(1.0).fill(BLUE, 1.0)]);
    sc.play(Indicate::new(h).rate(linear));
    let done = sc.get(h);
    let [view, square] = done.children.as_slice() else {
        panic!("{} children", done.children.len());
    };
    assert_eq!(view.stroke.paint, YELLOW.into());
    assert_eq!(view.fill.paint, BLUE.into());
    assert_eq!(square.fill.paint, YELLOW.into());
    assert!((view.width() - 4.8).abs() < 1e-5);
}
