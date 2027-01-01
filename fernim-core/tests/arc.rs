//! Interpolation and transforms along an arc.

use fernim_core::item::{align_vitems, align_vitems_arc};
use fernim_core::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

const ANGLES: [f32; 6] = [PI / 2.0, -PI / 2.0, PI, 0.3, 4.0, -6.0];

/// The point that is `t` of the way from `a` to `b` on an arc of `angle`: turned around
/// the center of the circle. The depth is not looked at.
fn on_circle(a: Vec3, b: Vec3, angle: f32, t: f32) -> Vec3 {
    let center = center_of(a, b, angle);
    let (sin, cos) = (angle * t).sin_cos();
    let r = a - center;
    center + Vec3::new(r.x * cos - r.y * sin, r.x * sin + r.y * cos, 0.0)
}

fn center_of(a: Vec3, b: Vec3, angle: f32) -> Vec3 {
    let left = Vec3::new(a.y - b.y, b.x - a.x, 0.0);
    (a + b) * 0.5 + left * (0.5 / (angle / 2.0).tan())
}

type Pair = (Vec3, Vec3);

/// 20 pairs of points of the plane that are somewhere in the frame.
fn pairs() -> Vec<Pair> {
    let at = |i: usize| {
        let i = i as f32;
        Vec3::new((i * 12.9898).sin() * 7.0, (i * 78.233).cos() * 4.0, 0.0)
    };
    (0..20).map(|i| (at(2 * i), at(2 * i + 1))).collect()
}

/// The points at `t` of those that go from the first to the second of each pair.
fn go(pairs: &[Pair], t: f32, angle: f32) -> Vec<Vec3> {
    let (a, b): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    let (a, b) = (Dots::new(a).build(), Dots::new(b).build());
    a.interpolate_arc(&b, t, angle).points
}

fn go_one(a: Vec3, b: Vec3, t: f32, angle: f32) -> Vec3 {
    go(&[(a, b)], t, angle)[0]
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

fn bits(points: &[Vec3]) -> Vec<[u32; 3]> {
    let bits = |p: &Vec3| p.to_array().map(f32::to_bits);
    points.iter().map(bits).collect()
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn arc_ends_are_exact() {
    let pairs = pairs();
    let (from, to): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    for angle in ANGLES {
        assert_eq!(go(&pairs, 0.0, angle), from, "{angle}");
        assert_eq!(go(&pairs, 1.0, angle), to, "{angle}");
    }
    // the marks too
    let mut a = VItem::from(Square::new(1.0));
    let mut b = a.clone();
    (a.marks, b.marks) = (from, to);
    for angle in ANGLES {
        assert_eq!(a.interpolate_arc(&b, 0.0, angle), a);
        assert_eq!(a.interpolate_arc(&b, 1.0, angle), b);
    }
}

#[test]
fn arc_points_are_on_one_circle() {
    let pairs = pairs();
    for angle in ANGLES {
        for t in [0.25, 0.5, 0.75] {
            for (p, (a, b)) in go(&pairs, t, angle).into_iter().zip(&pairs) {
                let center = center_of(*a, *b, angle);
                assert!((p.distance(center) - a.distance(center)).abs() < 1e-4);
                near(p, on_circle(*a, *b, angle, t)); // and at a constant speed
            }
        }
    }
}

#[test]
fn positive_arc_goes_below_to_the_right() {
    near(go_one(LEFT, RIGHT, 0.5, PI), DOWN);
    near(go_one(RIGHT, LEFT, 0.5, PI), UP);
    near(go_one(LEFT, RIGHT, 0.5, -PI), UP);
}

/// `a` at 10 instants of the way to `b`, and at its end.
fn transformed(a: &VItem, b: &VItem, angle: f32) -> Vec<(f32, VItem)> {
    let mut sc = scene();
    let (h, to) = (sc.add(a.clone()), sc.add_hidden(b.clone()));
    sc.play(Transform::new(h, to).path_arc(angle).rate(linear));
    let tl = sc.finish();
    let at = |i| i as f32 / 10.0;
    (0..=10)
        .map(|i| (at(i), tl.eval_item(h, at(i)).unwrap()))
        .collect()
}

#[test]
fn turned_square_keeps_its_size() {
    let a = Square::new(2.0).build();
    for angle in [PI / 2.0, PI / 3.0, -PI / 2.0] {
        let mut b = a.clone();
        b.root_mut().rotate_about(angle, ORIGIN);
        for (t, v) in transformed(&a, &b, angle) {
            for side in v.points.chunks_exact(4) {
                assert!((side[0].distance(side[3]) - 2.0).abs() < 1e-4, "{t}");
            }
            let mut turned = a.clone();
            turned.root_mut().rotate_about(angle * t, ORIGIN);
            for (p, q) in v.points.iter().zip(&turned.points) {
                near(*p, *q);
            }
        }
    }
}

#[test]
fn translated_square_does_not_turn() {
    let a = Square::new(2.0).build();
    let by = Vec3::new(4.0, 1.0, 0.0);
    let mut b = a.clone();
    b.root_mut().shift(by);
    for (t, v) in transformed(&a, &b, PI / 2.0) {
        let shift = on_circle(ORIGIN, by, PI / 2.0, t);
        for (p, q) in v.points.iter().zip(&a.points) {
            near(*p, *q + shift);
        }
    }
}

#[test]
fn circle_to_square_ends_exact() {
    let circle = Circle::new(1.0).build();
    let mut square = Square::new(2.0).build();
    square.root_mut().shift(RIGHT * 3.0);
    for (a, b) in [(&circle, &square), (&square, &circle)] {
        let all = transformed(a, b, PI / 2.0);
        assert_eq!(all[0].1.points, a.points);
        assert_eq!(all[10].1, *b);
        // what the animation gives at its end, before the target takes its place
        let (x, y) = align_vitems_arc(a, b, PI / 2.0);
        assert_eq!(x.interpolate_arc(&y, 1.0, PI / 2.0).points, b.points);
    }
}

/// With an arc, outlines of as many curves are paired in order, in all the family. The
/// others, and all of them without an arc, start at the nearest corner.
#[test]
fn only_an_arc_keeps_the_order_of_the_curves() {
    let a = Square::new(2.0).build();
    let mut turned = a.clone();
    turned.root_mut().rotate_about(PI / 2.0, ORIGIN);
    let (group, turned_group) = (vgroup![a.clone()], vgroup![turned.clone()]);
    let (_, kept) = align_vitems_arc(&group, &turned_group, 1.0);
    assert_eq!(kept.children[0].points, turned.points);
    let nearest = align_vitems(&group, &turned_group);
    assert_ne!(nearest.1.children[0].points, turned.points);
    assert_eq!(align_vitems_arc(&group, &turned_group, 0.0), nearest);

    let mut hexagon = RegularPolygon::new(6, 1.0).build();
    hexagon.root_mut().rotate_about(2.0, ORIGIN);
    let nearest = align_vitems(&a, &hexagon);
    assert_ne!(nearest.1.points, hexagon.points);
    assert_eq!(align_vitems_arc(&a, &hexagon, 1.0), nearest);
}

#[test]
fn letters_stay_upright() {
    let word = vgroup![
        Triangle::new(0.8),
        Annulus::new(0.2, 0.5),
        vgroup![Square::new(0.7)]
    ];
    let by = Vec3::new(3.0, -2.0, 0.0);
    let mut moved = word.clone();
    moved.root_mut().shift(by);
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let v = word.interpolate_arc(&moved, t, 2.0);
        let shift = on_circle(ORIGIN, by, 2.0, t);
        for (v, from) in v.family().into_iter().zip(word.family()) {
            for (p, q) in v.points.iter().zip(&from.points) {
                near(*p, *q + shift);
            }
        }
    }
}

#[test]
fn zero_angle_is_the_straight_line() {
    let gradient = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let mut a = Square::new(2.0).fill(gradient, 1.0).build();
    a.marks = vec![UP];
    let mut b = a.clone();
    b.root_mut()
        .rotate_about(1.0, UP)
        .shift(Vec3::new(0.3, 0.7, 1.1));
    let (a, b) = (vgroup![a].facing(), vgroup![b].facing());
    for t in [-0.1, 0.0, 0.1, 1.0 / 3.0, 0.5, 0.9, 1.0, 1.1] {
        let v = a.interpolate_arc(&b, t, 0.0);
        assert_eq!(v, a.interpolate(&b, t));
        let (from, to) = (&a.children[0].points, &b.children[0].points);
        let line: Vec<_> = from.iter().zip(to).map(|(p, q)| p.lerp(*q, t)).collect();
        assert_eq!(bits(&v.children[0].points), bits(&line));
    }
    // the smallest angle there is does not divide by zero
    near(
        go_one(LEFT, UP, 0.25, f32::from_bits(1)),
        LEFT.lerp(UP, 0.25),
    );
}

/// The gradients and the marks go with the points of the figure.
#[test]
fn gradient_follows_the_arc() {
    let ends = [Vec3::new(-1.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0)];
    let paint = |colors: &[Color]| Paint::gradient(ends[0], ends[1], colors);
    let mut a = Square::new(2.0)
        .stroke(paint(&[RED, BLUE]), 4.0)
        .fill(paint(&[RED, BLUE]), 1.0)
        .backdrop(paint(&[RED, BLUE]), 8.0)
        .build();
    a.marks = ends.to_vec();
    let mut b = a.clone();
    b.root_mut().stroke(paint(&[GREEN, WHITE]), 2.0);
    b.root_mut().rotate_about(1.0, ORIGIN).shift(RIGHT * 4.0);
    let marks = b.marks.clone();
    let v = vgroup![a].interpolate_arc(&vgroup![b], 0.4, 2.0);
    let v = &v.children[0];
    let want = [0, 1].map(|i| on_circle(ends[i], marks[i], 2.0, 0.4));
    let backdrop = &v.backdrop.as_ref().unwrap().paint;
    for paint in [&v.stroke.paint, &v.fill.paint, backdrop] {
        let Paint::Linear { from, to, .. } = paint else {
            panic!("{paint:?} is not linear");
        };
        near(*from, want[0]);
        near(*to, want[1]);
    }
    near(v.marks[0], want[0]);
    near(v.marks[1], want[1]);
}

#[test]
fn facing_pivot_follows_the_arc() {
    let a = Square::new(1.0).facing();
    let mut b = a.clone();
    b.root_mut().shift(Vec3::new(4.0, 1.0, 0.0));
    let mut by_hand = a.clone();
    by_hand.pivot = None; // it faces the camera from its center
    for t in [0.2, 0.5, 0.9] {
        let want = on_circle(ORIGIN, Vec3::new(4.0, 1.0, 0.0), PI / 2.0, t);
        for a in [&a, &by_hand] {
            let v = a.interpolate_arc(&b, t, PI / 2.0);
            near(v.pivot.unwrap(), want);
            near(v.center(), want);
            let mut placed = VItem::empty();
            placed.place_between_arc(a, &b, t, PI / 2.0);
            assert_eq!((placed.placement, placed.pivot), (v.placement, v.pivot));
            placed.place_between_arc(a, &b, t, 0.0);
            let line = a.interpolate(&b, t);
            assert_eq!(placed.pivot, line.pivot);
        }
    }
}

#[test]
fn overshoot_stays_on_the_circle() {
    for (a, b) in pairs() {
        for t in [-0.1, 1.1] {
            near(go_one(a, b, t, 1.5), on_circle(a, b, 1.5, t));
        }
    }
}

#[test]
fn depth_goes_straight() {
    let (a, b) = (Vec3::new(-1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 4.0));
    for t in [-0.1, 0.25, 0.5, 0.75, 1.1] {
        let p = go_one(a, b, t, PI);
        assert!((p.z - (1.0 + 3.0 * t)).abs() < 1e-5);
        near(p.with_z(0.0), on_circle(LEFT, RIGHT, PI, t));
        near(go_one(UP, UP + OUT, t, PI), UP + OUT * t);
    }
}

#[test]
fn hole_in_a_surface_with_arc() {
    let sheet = |hole: Option<f32>| {
        let f = move |u: f32, v: f32| match hole {
            Some(x) if u == 0.5 && v == 0.5 => Vec3::splat(x),
            _ => Vec3::new(u, v, 0.0),
        };
        Surface::new(f).resolution(4, 4).build()
    };
    let finite = |v: &VItem| v.points.iter().filter(|p| p.is_finite()).count();
    for x in [f32::NAN, f32::INFINITY] {
        let (mut whole, hole) = (sheet(None), sheet(Some(x)));
        whole.root_mut().shift(RIGHT * 2.0);
        for (from, to, ends) in [(&whole, &hole, [25, 24]), (&hole, &whole, [24, 25])] {
            let at = |t| finite(&from.interpolate_arc(to, t, PI));
            assert_eq!([at(0.0), at(1.0)], ends);
            assert_eq!([at(0.01), at(0.5), at(0.99)], [24; 3]);
        }
    }
}

/// What fades out and what fades in go together.
#[test]
fn arc_between_kinds() {
    let pixels = Pixels::from_rgba(2, 1, vec![255; 8]).unwrap();
    let mut image = ImageItem::from_pixels(pixels).width(2.0).build();
    image.root_mut().shift(RIGHT * 4.0);
    let (a, b) = align_vitems_arc(&Circle::new(1.0).into(), &image, PI / 2.0);
    for t in [0.25, 0.5, 0.75] {
        let v = a.interpolate_arc(&b, t, PI / 2.0);
        assert_eq!(v.children.len(), 2);
        for child in &v.children {
            near(child.center(), on_circle(ORIGIN, RIGHT * 4.0, PI / 2.0, t));
        }
    }
}

#[test]
fn different_structures_change_at_the_end() {
    let (a, b) = (Square::new(1.0).build(), Line::new(LEFT, RIGHT).build());
    assert_eq!(a.interpolate_arc(&b, 0.9, 1.0), a);
    assert_eq!(a.interpolate_arc(&b, 1.0, 1.0), b);
}

/// Plays something with two items.
type Play = dyn Fn(&mut Scene, Handle<VItem>, Handle<VItem>);

#[test]
fn transforms_go_in_an_arc() {
    let mut there = Square::new(2.0).build();
    there.root_mut().shift(Vec3::new(4.0, 2.0, 0.0));
    // the center at each instant, of the first one while it is seen
    let centers = |play: &Play| {
        let mut sc = scene();
        let a = sc.add(Square::new(1.0).build());
        let b = sc.add_hidden(there.clone());
        play(&mut sc, a, b);
        assert_eq!(sc.time(), 2.0);
        let tl = sc.finish();
        let center = |t| {
            let v = tl.eval_item(a, t).or_else(|| tl.eval_item(b, t));
            v.unwrap().center()
        };
        [0.0, 0.5, 1.0, 1.5, 2.0].map(center)
    };
    let to = Vec3::new(4.0, 2.0, 0.0);
    let arc = |angle| [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| on_circle(ORIGIN, to, angle, t));
    let line = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| to * t);
    let transform = centers(&|sc, a, b| {
        let anim = Transform::new(a, b).path_arc(PI / 2.0);
        sc.play(anim.duration(2.0).rate(linear));
    });
    let replacement = centers(&|sc, a, b| {
        let anim = ReplacementTransform::new(a, b).path_arc(-1.0);
        sc.play(anim.duration(2.0).rate(linear));
    });
    let straight = centers(&|sc, a, b| {
        sc.play(Transform::new(a, b).duration(2.0).rate(linear));
    });
    for (got, want) in [
        (transform, arc(PI / 2.0)),
        (replacement, arc(-1.0)),
        (straight, line),
    ] {
        for (got, want) in got.into_iter().zip(want) {
            near(got, want);
        }
    }
}

#[test]
fn full_turn_panics() {
    let sq = || Square::new(1.0).build();
    let panics = |f: &dyn Fn()| {
        let error = catch_unwind(AssertUnwindSafe(f)).expect_err("it does not panic");
        let message = error.downcast_ref::<String>().expect("it has a message");
        assert!(message.starts_with("fernim: "), "{message}");
    };
    let mut sc = scene();
    let (a, b) = (sc.add(sq()), sc.add(sq()));
    for angle in [TAU, -TAU, 7.0, f32::NAN, f32::INFINITY] {
        panics(&|| drop(Transform::new(a, b).path_arc(angle)));
        panics(&|| drop(ReplacementTransform::new(a, b).path_arc(angle)));
        panics(&|| drop(sq().interpolate_arc(&sq(), 0.5, angle)));
        panics(&|| drop(align_vitems_arc(&sq(), &sq(), angle)));
        panics(&|| sq().place_between_arc(&sq(), &sq(), 0.5, angle));
    }
    // the most that it can be
    let most = TAU.next_down();
    let _ = Transform::new(a, b).path_arc(most).path_arc(-most);
    assert!(go_one(LEFT, RIGHT, 0.5, most).is_finite());
}
