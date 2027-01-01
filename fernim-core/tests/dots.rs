//! Clouds of points.

use fernim_core::item::{Kind, align_vitems};
use fernim_core::prelude::*;

fn row(n: usize) -> Vec<Vec3> {
    (0..n).map(|i| RIGHT * i as f32).collect()
}

#[test]
fn dots_are_where_they_are_told() {
    let v = Dots::new(row(5)).build();
    assert_eq!(v.points, row(5));
    assert!(matches!(v.kind, Kind::Dots { radius } if radius > 0.0));
    assert!(v.has_fill() && !v.has_stroke());
    assert_eq!(v.fill, Fill::new(WHITE, 1.0));
    assert_eq!(v.width(), 4.0);

    let v = VItem::from(Dots::new([UP]).radius(9.0).fill(RED, 0.5));
    assert_eq!(v.kind, Kind::Dots { radius: 9.0 });
    assert_eq!(v.fill, Fill::new(RED, 0.5));
    assert_eq!(v.center(), UP);

    let none = Dots::new(Vec::<Vec3>::new()).build();
    assert!(!none.has_fill() && none.bounding_box().is_none());
}

#[test]
fn what_is_not_drawn_has_no_box() {
    let mut points = row(3);
    points[2] = Vec3::splat(f32::INFINITY);
    let v = Dots::new(points).build();
    assert_eq!(v.bounding_box(), Some((ORIGIN, RIGHT)));
    for radius in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let v = Dots::new(row(3)).radius(radius).build();
        assert!(v.bounding_box().is_none(), "{radius}");
        // and does not count for that of the rest
        let g = VItem::group(vec![v, Dots::new([UP]).build()]);
        assert_eq!(g.bounding_box(), Some((UP, UP)));
    }
}

#[test]
fn as_many_dots_move_one_by_one() {
    let a = Dots::new(row(3)).radius(2.0).fill(RED, 1.0).build();
    let up: Vec<Vec3> = row(3).iter().map(|p| *p + UP).collect();
    let colors = Paint::per_point([BLUE, RED]);
    let b = Dots::new(up).radius(6.0).fill(colors, 1.0).build();
    let (from, to) = align_vitems(&a, &b);
    let half = from.interpolate(&to, 0.5);
    assert_eq!(half.kind, Kind::Dots { radius: 4.0 });
    assert_eq!(half.points[1], RIGHT + UP / 2.0);
    let mix = RED.lerp(BLUE, 0.5);
    assert_eq!(half.fill.paint, Paint::per_point([mix, RED]));
    // a radius that makes no sense does not spoil the other end
    let bad = Dots::new(row(3))
        .radius(f32::INFINITY)
        .fill(RED, 1.0)
        .build();
    assert_eq!(a.interpolate(&bad, 0.0), a);
    assert_eq!(bad.interpolate(&a, 1.0), a);

    let more = Dots::new(row(4)).build();
    let (from, to) = align_vitems(&a, &more);
    assert_eq!(from.interpolate(&to, 0.5).children.len(), 2);
}

#[test]
fn create_shows_dots_in_order() {
    let mut sc = Scene::new(SceneConfig::default());
    let colors = Paint::per_point([RED, GREEN, BLUE]);
    let v = Dots::new(row(8)).fill(colors, 0.7).build();
    let h = sc.add_hidden(v.clone());
    sc.play(Create::new(h).rate(linear));
    sc.play(Uncreate::new(h).rate(linear));
    let tl = sc.finish();
    for (t, count) in [(0.0, 0), (0.25, 2), (0.5, 4), (0.99, 7), (1.75, 2)] {
        let now = tl.eval_item(h, t).unwrap();
        assert_eq!(now.points, v.points[..count], "at {t}");
        assert_eq!(now.fill, v.fill);
    }
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), v);
}

#[test]
fn dots_are_written_as_a_whole() {
    let v = Dots::new(row(8)).build();
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add_hidden(v.clone());
    sc.play(Write::new(h).rate(linear));
    let now = sc.finish().eval_item(h, 0.25).unwrap();
    assert_eq!((now.points, now.fill.opacity), (v.points, 0.25));
}
