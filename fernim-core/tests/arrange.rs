//! `ItemExt`: placing an item by value is the same as with the methods of `VItem`.

use fernim_core::item::Point;
use fernim_core::prelude::*;

/// Two pieces, off center.
fn group() -> VItem {
    let mut g = vgroup![Square::new(1.0), Circle::new(0.5)];
    g.children[1].root_mut().shift(Vec3::new(1.5, 0.5, 0.2));
    g.root_mut().shift(Vec3::new(0.7, -0.3, 0.1));
    g
}

/// `group()` after `f`.
fn edited(f: impl FnOnce(&mut VItem)) -> VItem {
    let mut g = group();
    f(&mut g);
    assert_ne!(g, group(), "the edit does something");
    g
}

#[test]
fn move_to_by_value() {
    let p = Vec3::new(1.0, 2.0, 3.0);
    let wanted = edited(|g| {
        g.move_to(p);
    });
    assert_eq!(group().move_to(p), wanted);
}

#[test]
fn shift_by_value() {
    let v = Vec3::new(1.0, 2.0, 3.0);
    let wanted = edited(|g| {
        g.shift(v);
    });
    assert_eq!(group().shift(v), wanted);
}

#[test]
fn scale_is_around_the_center() {
    let wanted = edited(|g| {
        g.scale_about(2.5, g.center());
    });
    assert_eq!(group().scale(2.5), wanted);
}

#[test]
fn rotate_is_around_the_center() {
    let wanted = edited(|g| {
        g.rotate_about(0.6, g.center());
    });
    assert_eq!(group().rotate(0.6), wanted);
}

#[test]
fn to_edge_by_value() {
    let wanted = edited(|g| {
        g.to_edge(UL, 0.4);
    });
    assert_eq!(group().to_edge(UL, 0.4), wanted);
}

#[test]
fn next_to_by_value() {
    let other = Square::new(2.0).build();
    let wanted = edited(|g| {
        g.next_to(&other, RIGHT, 0.3);
    });
    assert_eq!(group().next_to(&other, RIGHT, 0.3), wanted);
}

#[test]
fn next_to_a_point_is_next_to_point() {
    let p = Vec3::new(1.0, 2.0, 0.0);
    let wanted = edited(|g| {
        g.next_to(p, DOWN, 0.3);
    });
    assert_eq!(group().next_to(p, DOWN, 0.3), wanted);
    assert_eq!(group().next_to((1.0, 2.0), DOWN, 0.3), wanted);
}

/// The methods of `VItem` change it through a `&mut`, and those that take it give it back.
#[test]
fn in_place_or_by_value() {
    let mut g = group();
    g.children[0].root_mut().shift(UP);
    let first = &mut g.children[1];
    first.shift(UP);
    g = g.scale(2.0);
    let mut want = group();
    for child in &mut want.children {
        child.shift(UP);
    }
    let center = want.center();
    want.root_mut().scale_about(2.0, center);
    assert_eq!(g, want);
}

#[test]
fn points_can_be_pairs() {
    let (a, b, c) = (Vec3::new(1.0, 2.0, 0.0), Vec3::new(-1.5, 0.5, 0.0), ORIGIN);
    let (p, q, r) = ((1.0, 2.0), (-1.5, 0.5), (0.0, 0.0));

    assert_eq!(Dot::new((1.0, 2.0)).point, a);
    assert_eq!(Dot(p).build(), Dot::new(a).build());
    assert_eq!(Line::new(p, q).build(), Line::new(a, b).build());
    assert_eq!(Line(p, b).build(), Line::new(a, b).build());
    assert_eq!(DashedLine::new(p, q).build(), DashedLine::new(a, b).build());
    assert_eq!(DashedLine(a, q).build(), DashedLine::new(a, b).build());
    assert_eq!(Arrow::new(p, q).build(), Arrow::new(a, b).build());
    assert_eq!(Arrow(p, q).build(), Arrow::new(a, b).build());
    assert_eq!(Vector::new(p).build(), Vector::new(a).build());
    assert_eq!(Vector(p).build(), Vector::new(a).build());
    let arc = ArcBetweenPoints::new(a, b, 1.0).build();
    assert_eq!(ArcBetweenPoints::new(p, q, 1.0).build(), arc);
    assert_eq!(ArcBetweenPoints(p, q, 1.0).build(), arc);
    assert_eq!(ABP(p, q, 1.0).build(), arc);

    let polygon = Polygon::new(vec![a, b, c]);
    assert_eq!(polygon.vertices, [a, b, c]);
    let polygon = polygon.build();
    assert_eq!(Polygon::new([p, q, r]).build(), polygon);
    assert_eq!(Polygon([a, b, c]).build(), polygon);
    let polyline = Polyline::new(vec![a, b, c]).build();
    assert_eq!(Polyline::new([p, q, r]).build(), polyline);
    assert_eq!(Polyline(vec![p, q, r]).build(), polyline);
    let dots = Dots::new([a, b, c]).build();
    assert_eq!(Dots::new([p, q, r]).build(), dots);
    assert_eq!(Dots([p, q, r]).build(), dots);

    assert_eq!(group().move_to(p), group().move_to(a));
    assert_eq!(*group().root_mut().move_to(p), group().move_to(a));
    assert_eq!(group().next_to(p, UP, 0.1), group().next_to(a, UP, 0.1));
    assert_eq!(group().align_to(p, UR), group().align_to(a, UR));
    assert_eq!(
        group().root_mut().scale_about(2.0, p),
        group().root_mut().scale_about(2.0, a)
    );
    assert_eq!(
        group().root_mut().rotate_about(0.6, p),
        group().root_mut().rotate_about(0.6, a)
    );
    assert_eq!(
        Line(LEFT, RIGHT).build().put_start_and_end_on(p, q),
        Line(LEFT, RIGHT).build().put_start_and_end_on(a, b)
    );

    let mut sc = Scene::new(SceneConfig::default());
    let [x, y, z] = [(); 3].map(|_| sc.add(group()));
    sc.play((
        x.anim().move_to((1.0, 2.0)),
        y.anim().move_to(a),
        z.anim().move_to(Point::from(p)),
    ));
    assert_eq!(sc.get(x), sc.get(y));
    assert_eq!(sc.get(x), sc.get(z));
    assert!((sc.get(x).center() - a).length() < 1e-5);
}

#[test]
fn arrange_by_value() {
    let wanted = edited(|g| {
        g.arrange(DOWN, 0.3);
    });
    assert_eq!(group().arrange(DOWN, 0.3), wanted);
}

#[test]
fn builders_can_be_placed_and_chained() {
    let square = Square::new(1.0).fill(RED, 1.0).shift(UP).rotate(PI / 4.0);
    assert!((square.center() - UP).length() < 1e-5);
    assert!((square.width() - 2f32.sqrt()).abs() < 1e-5);
    assert_eq!(square.fill.paint, RED.into());

    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes::new().size(4.0, 4.0).to_edge(LEFT, 0.0));
    sc.play(FadeIn::new(Dot::new(ORIGIN).shift(UP).pin(axes)));
    assert!(sc.get(axes).c2p(0.0, 0.0).x < 0.0); // still some axes
}
