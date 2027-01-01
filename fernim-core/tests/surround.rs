//! `SurroundingRectangle` and `Brace`: what they go around, where they are and what goes
//! next to them.

use fernim_core::item::align_vitems;
use fernim_core::prelude::*;
use fernim_core::scene::Follow;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-3, "{a} is not {b}");
}

/// The lower left and the upper right corners.
#[track_caller]
fn assert_box(v: &VItem, lo: (f32, f32), hi: (f32, f32)) {
    let (a, b) = v.bounding_box().expect("it has points");
    assert_close(a, Vec3::new(lo.0, lo.1, 0.0));
    assert_close(b, Vec3::new(hi.0, hi.1, 0.0));
}

// SurroundingRectangle

#[test]
fn a_rectangle_goes_around_an_item_with_a_gap() {
    let square = Square(2.0).shift(RIGHT);
    let around = SurroundingRectangle(&square).build();
    assert_box(&around, (-0.1, -1.1), (2.1, 1.1));
    assert_eq!(around.stroke.paint, YELLOW.into());
    assert!(!around.has_fill());
    let around = SurroundingRectangle(&square).buff(0.5).build();
    assert_box(&around, (-0.5, -1.5), (2.5, 1.5));
}

#[test]
fn a_rectangle_can_have_round_corners_and_a_style() {
    let around = SurroundingRectangle(&Square(2.0))
        .corner_radius(0.3)
        .color(RED)
        .fill_opacity(0.2)
        .stroke_width(2.0)
        .build();
    assert_box(&around, (-1.1, -1.1), (1.1, 1.1));
    assert_eq!(around.curves().len() / 4, 8);
    assert_eq!(around.stroke, Stroke::new(RED, 2.0));
    assert_eq!(around.fill, Fill::new(RED, 0.2));
}

#[test]
fn a_rectangle_around_a_curve_is_as_large_as_what_is_seen() {
    // the points that control this arc are farther than the arc
    let arc = ArcBetweenPoints(LEFT, RIGHT, -PI / 2.0).build();
    let top = 2f32.sqrt() - 1.0;
    let around = SurroundingRectangle(&arc).buff(0.0).build();
    assert_box(&around, (-1.0, 0.0), (1.0, top));
}

#[test]
fn around_a_handle_it_is_placed_when_it_is_added() {
    let mut sc = scene();
    let square = sc.add(Square(2.0));
    let around = SurroundingRectangle(square);
    sc.play(square.anim().shift(RIGHT * 2.0));
    let around = around.on(&mut sc);
    sc.play(Create(around));
    assert_box(sc.get(around), (0.9, -1.1), (3.1, 1.1));
    // once: it does not follow it
    sc.play(square.anim().shift(UP));
    assert_box(sc.get(around), (0.9, -1.1), (3.1, 1.1));
}

#[test]
fn it_goes_around_parts_points_and_coordinates() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square(1.0), Square(1.0).shift(RIGHT * 3.0)]);
    let axes = sc.add(Axes().size(6.0, 3.0));
    let part = sc.add(SurroundingRectangle(g.part(&[1])));
    let part_again = sc.add(SurroundingRectangle(&g.part(&[1])));
    let coords = sc.add(SurroundingRectangle(axes.at(2.0, 2.0)));
    let follow = sc.add(SurroundingRectangle(Follow::from((1.0, 1.0))));
    let point = sc.add(SurroundingRectangle((1.0, 1.0)));
    for part in [part, part_again] {
        assert_box(sc.get(part), (2.4, -0.6), (3.6, 0.6));
    }
    assert_box(sc.get(coords), (0.9, 0.9), (1.1, 1.1));
    assert_eq!(sc.get(coords).points, sc.get(follow).points);
    assert_eq!(sc.get(follow).points, sc.get(point).points);
}

#[test]
fn it_goes_around_several_at_once() {
    let mut sc = scene();
    let a = sc.add(Square(1.0).shift(LEFT * 2.0));
    let b = sc.add(Circle(1.0).shift(RIGHT * 2.0));
    let axes = sc.add(Axes());
    let (lo, hi) = ((-2.6, -1.1), (3.1, 1.1));
    for around in [
        sc.add(SurroundingRectangle((a, b))),
        sc.add(SurroundingRectangle([a, b])),
        sc.add(SurroundingRectangle(vec![a, b])),
        // of different kinds
        sc.add(SurroundingRectangle((a, b, axes.at(0.0, 1.0), ORIGIN))),
        sc.add(SurroundingRectangle((a, &Circle(1.0).shift(RIGHT * 2.0)))),
    ] {
        assert_box(sc.get(around), lo, hi);
    }
    // without a scene
    let around = SurroundingRectangle([(-1.0, 0.0), (1.0, 2.0)]).build();
    assert_box(&around, (-1.1, -0.1), (1.1, 2.1));
}

#[test]
fn it_goes_to_another_item_with_a_transform() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square(1.0), Square(1.0).shift(RIGHT * 3.0)]);
    let around = SurroundingRectangle(g.part(&[0])).on(&mut sc);
    sc.play(Create(around));
    sc.play(Transform(around, SurroundingRectangle(g.part(&[1]))));
    assert_box(sc.get(around), (2.4, -0.6), (3.6, 0.6));
}

#[test]
fn it_follows_an_item_when_it_is_drawn_again() {
    let mut sc = scene();
    let square = sc.add(Square(2.0));
    let around = Redraw(move |cx| SurroundingRectangle(&cx.get(square))).on(&mut sc);
    let brace = Redraw(move |cx| Brace(&cx.get(square), DOWN)).on(&mut sc);
    sc.play((Create(around), GrowFromCenter(brace)));
    sc.play(square.anim().scale(2.0));
    assert_box(sc.get(around), (-2.1, -2.1), (2.1, 2.1));
    assert!((sc.get(brace).root().width() - 4.0).abs() < 1e-3);
}

#[test]
fn it_is_fixed_on_the_screen_if_the_item_is() {
    let mut sc = scene();
    let title = sc.add(Rectangle(4.0, 1.0).fixed());
    let around = sc.add(SurroundingRectangle(title));
    let brace = sc.add(Brace(title, DOWN));
    assert_eq!(sc.get(around).placement, Some(Placement::Screen));
    assert_eq!(sc.get(brace).root().placement, Some(Placement::Screen));
    let label = sc.add(brace.label(Square(0.4)));
    assert_eq!(sc.get(label).placement, Some(Placement::Screen));
    // and in the scene it takes that of what it is in
    let square = Square(1.0);
    let both = vgroup![SurroundingRectangle(&square), square].fixed();
    assert_eq!(both.children[0].placement, None);
}

#[test]
fn it_is_on_the_plane_of_a_tilted_item() {
    let mut wall = Square(2.0).build();
    wall.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
    let around = SurroundingRectangle(&wall).build();
    let (lo, hi) = around.bounding_box().unwrap();
    assert_close(lo, Vec3::new(-1.1, 0.0, -1.1));
    assert_close(hi, Vec3::new(1.1, 0.0, 1.1));
}

#[test]
fn it_has_the_z_index_of_what_it_surrounds() {
    let mut square = Square(1.0).build();
    square.z_index = 5;
    assert_eq!(SurroundingRectangle(&square).build().z_index, 5);
    assert_eq!(Brace(&square, UP).build().root().z_index, 5);
}

#[test]
fn around_nothing_there_is_nothing() {
    assert!(
        SurroundingRectangle(&VItem::empty())
            .build()
            .bounding_box()
            .is_none()
    );
    assert!(
        Brace(&VItem::empty(), DOWN)
            .build()
            .root()
            .bounding_box()
            .is_none()
    );
    let none: [Vec3; 0] = [];
    assert!(SurroundingRectangle(none).build().bounding_box().is_none());
}

#[test]
#[should_panic(expected = "fernim: the buff of a surrounding rectangle must be finite")]
fn a_buff_that_makes_no_sense() {
    let _ = SurroundingRectangle(ORIGIN).buff(f32::NAN);
}

// Brace

#[test]
fn a_brace_is_as_wide_as_the_item_and_points_away_from_it() {
    let rect = Rectangle(4.0, 1.0);
    for (direction, width) in [(DOWN, 4.0), (UP, 4.0), (LEFT, 1.0), (RIGHT, 1.0)] {
        let brace = Brace(&rect, direction).build();
        let half = if direction.x == 0.0 { 0.5 } else { 2.0 };
        let v = brace.root();
        let across = if direction.x == 0.0 {
            v.width()
        } else {
            v.height()
        };
        assert!((across - width).abs() < 1e-3, "{direction}: {across}");
        // from 0.2 away, up to the tip
        let near = v.edge(-direction).dot(direction);
        assert!((near - half - 0.2).abs() < 1e-3, "{direction}: {near}");
        let far = v.edge(direction);
        assert_close(brace.tip(), far);
        assert_close(brace.direction(), direction);
        assert!(v.has_fill() && !v.has_stroke());
    }
}

#[test]
fn a_brace_can_go_along_a_slanted_side() {
    // the hypotenuse, from (3, 0) to (0, 4)
    let side = Line((3.0, 0.0), (0.0, 4.0));
    let out = Vec3::new(4.0, 3.0, 0.0) / 5.0;
    let brace = Brace(&side, out).buff(0.0).build();
    assert_close(brace.direction(), out);
    let middle = Vec3::new(1.5, 2.0, 0.0);
    let height = (brace.tip() - middle).length();
    assert_close(brace.tip(), middle + out * height);
    let along = Vec3::new(-3.0, 4.0, 0.0) / 5.0;
    let ends = brace.root().points.iter().map(|p| (*p - middle).dot(along));
    let (lo, hi) = ends.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
    assert!(
        (lo + 2.5).abs() < 1e-3 && (hi - 2.5).abs() < 1e-3,
        "{lo}..{hi}"
    );
}

#[test]
fn a_brace_goes_between_two_coordinates() {
    let mut sc = scene();
    let axes = sc.add(Axes().size(6.0, 3.0));
    let brace = sc.add(Brace([axes.at(0.0, 0.0), axes.at(4.0, 0.0)], DOWN));
    let v = sc.get(brace).root();
    assert!((v.width() - 2.0).abs() < 1e-3);
    assert_close(v.center().with_y(0.0), RIGHT);
}

#[test]
fn a_brace_has_the_same_shape_whatever_its_width() {
    let points = |w: f32| {
        Brace(&Rectangle(w, 1.0), DOWN)
            .build()
            .root()
            .points
            .clone()
    };
    let n = points(4.0).len();
    for w in [0.05, 0.4, 1.0, 20.0] {
        let points = points(w);
        assert_eq!(points.len(), n, "{w}");
        assert!(points.iter().all(|p| p.is_finite()));
    }
    // the curls do not stretch with the width
    let height = |w: f32| Brace(&Rectangle(w, 1.0), DOWN).build().root().height();
    assert!((height(2.0) - height(20.0)).abs() < 1e-4);
}

#[test]
fn sharpness_makes_the_curls_shorter() {
    // how much of the brace is as thick as its middle parts
    let straight = |sharpness: f32| {
        let brace = Brace(&Rectangle(6.0, 1.0), DOWN)
            .sharpness(sharpness)
            .build();
        let points = brace.root().points.clone();
        let flat = points
            .chunks_exact(4)
            .filter(|c| (c[0].y - c[3].y).abs() < 1e-5);
        flat.map(|c| (c[0].x - c[3].x).abs()).fold(0.0, f32::max)
    };
    assert!(straight(1.0) < straight(2.0) && straight(2.0) < straight(4.0));
}

#[test]
fn a_label_goes_past_the_tip() {
    let brace = Brace(&Rectangle(4.0, 1.0), DOWN).build();
    let label = brace.label(Square(0.5));
    assert!((label.center().x).abs() < 1e-3);
    let gap = brace.tip().y - label.top().y;
    assert!(gap > 0.05 && gap < 0.3, "{gap}");
    // a wide one next to a slanted brace does not touch it
    let brace = Brace(&Line(ORIGIN, UR), UL).build();
    let label = brace.label(Rectangle(2.0, 0.4));
    let corner = label.edge(DR);
    let past = (corner - brace.tip()).dot(UL.normalize());
    assert!((past - gap).abs() < 1e-3, "{past}");
}

#[test]
fn a_label_of_a_handle_is_placed_when_it_is_added() {
    let mut sc = scene();
    let square = sc.add(Square(2.0));
    let brace = Brace(square, RIGHT).on(&mut sc);
    let label = brace.label(Square(0.5));
    sc.play(GrowFromCenter(brace));
    sc.play(brace.anim().shift(UP).rotate(PI / 2.0));
    sc.play(FadeIn(label.clone()));
    let label = sc.add(label);
    let (brace, label) = (sc.get(brace), sc.get(label));
    assert_close(brace.direction(), UP);
    assert_close(label.center().with_y(0.0), brace.tip().with_y(0.0));
    assert!(label.bottom().y > brace.tip().y);
}

#[test]
fn something_can_follow_the_tip() {
    let mut sc = scene();
    let square = sc.add(Square(2.0));
    let brace = Redraw(move |cx| Brace(&cx.get(square), DOWN)).on(&mut sc);
    let tip = brace.tip();
    let dot = sc.add(Dot(ORIGIN));
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&tip));
    });
    sc.play(GrowFromCenter(brace));
    sc.play(square.anim().scale(2.0));
    let tip = sc.get(brace).tip();
    assert_close(sc.get(dot).center(), tip);
    assert!(tip.y < -2.2);
}

#[test]
fn a_brace_turns_into_another_one() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square(1.0), Square(2.0).shift(RIGHT * 3.0)]);
    let brace = Brace(g.part(&[0]), DOWN).on(&mut sc);
    sc.play(GrowFromCenter(brace));
    sc.play(Transform(brace, Brace(g.part(&[1]), UP)));
    let brace = sc.get(brace);
    assert_close(brace.direction(), UP);
    assert!((brace.root().width() - 2.0).abs() < 1e-3);
    assert_close(brace.tip().with_y(0.0), RIGHT * 3.0);
}

#[test]
fn a_brace_can_be_in_a_group() {
    let square = Square(1.0);
    let brace = Brace(&square, DOWN).color(BLUE);
    let label = brace.label(Square(0.2));
    let g = vgroup![square, brace, label].shift(UP);
    assert_eq!(g.children[1].fill.paint, BLUE.into());
    assert!(g.children[2].top().y < g.children[1].bottom().y);
}

#[test]
fn steps_that_change_a_brace_by_hand() {
    let mut sc = scene();
    let brace = sc.add(Brace(&Square(2.0), DOWN));
    sc.play(brace.anim().color(RED).to(|b| {
        b.root_mut().shift(DOWN);
    }));
    assert_eq!(sc.get(brace).root().fill.paint, RED.into());
    assert!(sc.get(brace).tip().y < -2.2);
}

#[test]
#[should_panic(expected = "fernim: the direction of a brace must be finite and not zero")]
fn a_brace_without_a_direction() {
    let _ = Brace(&Square(1.0), ORIGIN);
}

#[test]
#[should_panic(expected = "fernim: the sharpness of a brace must be positive and finite")]
fn a_brace_that_is_not_sharp() {
    let _ = Brace(&Square(1.0), DOWN).sharpness(0.0);
}

/// Whether halfway from `a` to `b` each point is halfway between those that were the same one.
#[track_caller]
fn assert_keeps_its_shape(a: &VItem, b: &VItem) {
    let (from, to) = align_vitems(a, b);
    let half = from.interpolate(&to, 0.5);
    assert_eq!(half.points.len(), a.points.len());
    for (i, p) in half.points.iter().enumerate() {
        assert_close(*p, (a.points[i] + b.points[i]) / 2.0);
    }
}

#[test]
fn what_goes_around_something_keeps_its_shape_on_the_way_to_another() {
    let items = [(0.6, 0.62), (1.05, 0.53), (0.2, 2.0), (5.0, 0.3)].map(|(w, h)| Rectangle(w, h));
    for a in &items {
        for b in &items {
            for r in [0.0, 0.1] {
                let around = |x| SurroundingRectangle(x).corner_radius(r).build();
                assert_keeps_its_shape(&around(a), &around(b).shift(RIGHT));
            }
            let brace = |x| VItem::from(Brace(x, DOWN));
            assert_keeps_its_shape(&brace(a), &brace(b).shift(UP));
        }
    }
}

#[test]
fn the_outline_of_a_brace_has_no_gaps() {
    let brace = Brace(&Rectangle(4.0, 1.0), DOWN).build();
    let curves: Vec<&[Vec3]> = brace.root().points.chunks_exact(4).collect();
    for (i, c) in curves.iter().enumerate() {
        let next = curves[(i + 1) % curves.len()];
        assert!(
            (c[3] - next[0]).length() < 1e-5,
            "after curve {i}: {} and {}",
            c[3],
            next[0]
        );
    }
}

#[test]
fn a_direction_of_any_length_is_the_same_one() {
    let near = Rectangle(4.0, 1.0);
    let want = Brace(&near, RIGHT).build();
    for length in [f32::MAX, 1e25, 1e-25, f32::MIN_POSITIVE] {
        let brace = Brace(&near, RIGHT * length).build();
        assert_eq!(brace.direction(), want.direction(), "{length}");
        assert_eq!(brace.root().points, want.root().points, "{length}");
    }
}

#[test]
fn a_point_does_not_count_for_the_z_index() {
    let mut square = Square(1.0).build();
    square.z_index = -5;
    let mut sc = scene();
    let square = sc.add(square);
    for around in [
        sc.add(SurroundingRectangle((square, ORIGIN))),
        sc.add(SurroundingRectangle((ORIGIN, square))),
    ] {
        assert_eq!(sc.get(around).z_index, -5);
    }
    assert_eq!(SurroundingRectangle(ORIGIN).build().z_index, 0);
}

#[test]
fn in_a_tuple_the_camera_is_that_of_the_scene_in_any_order() {
    let mut sc = scene();
    // not on a plane, so it is surrounded as the camera sees it
    let ball = sc.add(Sphere(1.0));
    let square = Square(1.0).shift(RIGHT * 3.0);
    sc.play(sc.camera().anim().orbit(0.5, 1.0).zoom(2.0));
    let first = sc.add(SurroundingRectangle((ball, &square)));
    let last = sc.add(SurroundingRectangle((&square, ball)));
    let (first, last) = (sc.get(first), sc.get(last));
    assert_close(first.center(), last.center());
    assert!((first.width() - last.width()).abs() < 1e-3);
    assert!((first.height() - last.height()).abs() < 1e-3);
}
