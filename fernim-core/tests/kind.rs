use fernim_core::item::Kind;
use fernim_core::prelude::*;

#[test]
fn shapes_are_made_of_curves() {
    let mut path = VItem::empty();
    path.start_new_path(ORIGIN).add_line_to(UP).finish_path();
    let axes = Axes::new();
    for v in [
        VItem::empty(),
        path,
        Arrow::new(LEFT, RIGHT).into(),
        axes.area(f32::sin, 0.0..=1.0).into(),
        axes.into(),
    ] {
        for v in v.family() {
            assert_eq!(v.kind, Kind::Curves);
            assert_eq!(v.curves(), v.points);
        }
    }
}

#[test]
fn frames_say_what_the_points_are() {
    let mut sc = Scene::new(SceneConfig::default());
    sc.add(Square::new(1.0).backdrop(BLACK, 8.0));
    sc.wait(1.0);
    let frame = sc.finish().frame_at(0.5).unwrap();
    assert_eq!(frame.items.len(), 2);
    assert!(frame.items.iter().all(|v| v.kind == Kind::Curves));
}
