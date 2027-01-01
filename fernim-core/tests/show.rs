//! `Add`, `Blink` and `TransformFromCopy`.

use fernim_core::item::Placement;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-4
}

// ---- Add ----

#[test]
fn add_shows_in_its_turn_and_takes_no_time() {
    let mut sc = scene();
    let [a, b, c] = [LEFT, ORIGIN, RIGHT].map(|p| Dot(p).on(&mut sc));
    sc.play(Succession((Create(a), Add((b, c)), Indicate(a))));
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    for h in [b, c] {
        assert!(tl.eval_item(h, 0.99).is_none());
        assert_eq!(tl.eval_item(h, 1.0).unwrap(), tl.eval_item(h, 2.0).unwrap());
    }
}

#[test]
fn add_with_a_duration_in_a_lagged_start() {
    let mut sc = scene();
    let dots = [LEFT, ORIGIN, RIGHT].map(|p| Dot(p).on(&mut sc));
    sc.play(LaggedStart(dots.map(|d| Add(d).duration(1.0)), 0.5));
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    for (i, dot) in dots.into_iter().enumerate() {
        let from = 0.5 * i as f32;
        assert!(tl.eval_item(dot, from).is_some());
        assert!(from == 0.0 || tl.eval_item(dot, from - 0.01).is_none());
    }
}

/// Alone it is a `play` without a duration, and what is seen already stays.
#[test]
fn add_alone() {
    let mut sc = scene();
    let a = sc.add(Dot(LEFT));
    sc.play(Add((a, Square(1.0))));
    assert_eq!(sc.time(), 0.0);
    sc.wait(1.0);
    assert_eq!(sc.finish().frame_at(0.5).unwrap().items.len(), 2);
}

/// Those of a group that is not on the scene yet.
#[test]
fn add_parts_one_by_one() {
    let mut sc = scene();
    let group = vgroup![Dot(LEFT), Dot(ORIGIN), Dot(RIGHT)].on(&mut sc);
    let one = |dot: Target<VItem>| Add(dot).duration(0.5);
    sc.play(LaggedStartMap(one, group, 1.0));
    let other = vgroup![Dot(LEFT), Dot(RIGHT)].on(&mut sc);
    sc.play(Add(other.part(&[0])));
    let tl = sc.finish();
    for t in [0.0, 0.4, 0.6, 1.1, 1.5] {
        let seen = tl.eval_item(group, t).unwrap();
        let seen: Vec<_> = seen.children.iter().map(VItem::has_fill).collect();
        let want = [0.0, 0.5, 1.0].map(|from| t >= from);
        assert_eq!(seen, want, "{t}");
    }
    let other = tl.eval_item(other, 1.5).unwrap();
    assert!(other.children.iter().all(VItem::has_fill));
}

// ---- Blink ----

fn is_seen(tl: &Timeline, h: Handle<VItem>, t: f32) -> bool {
    let v = tl.eval_item(h, t).unwrap();
    v.has_fill() || v.has_stroke()
}

#[test]
fn blink_goes_and_comes_back() {
    let mut sc = scene();
    let a = sc.add(Square(1.0).fill(RED, 0.5));
    let before = sc.get(a).clone();
    sc.wait(3.0); // so that the times are not exact
    sc.play(Blink(a).times(3).duration(0.9));
    assert_eq!(sc.get(a), &before);
    let tl = sc.finish();
    // at 30 and at 60 frames per second
    for fps in [30, 60] {
        let n = fps * 9 / 10;
        let half = fps * 15 / 100;
        if fps * 15 % 100 != 0 {
            continue;
        }
        for i in 0..n {
            let t = 3.0 + i as f32 / fps as f32;
            assert_eq!(is_seen(&tl, a, t), (i / half) % 2 == 1, "{fps} {i}");
        }
    }
    assert_eq!(tl.eval_item(a, 3.9).unwrap(), before);
}

#[test]
fn blink_no_times_does_nothing() {
    let mut sc = scene();
    let a = sc.add(Square(1.0));
    sc.play(Blink(a).times(0));
    let tl = sc.finish();
    assert!([0.0, 0.3, 0.9, 1.0].iter().all(|t| is_seen(&tl, a, *t)));
}

// ---- TransformFromCopy ----

#[test]
fn a_copy_turns_and_the_first_one_stays() {
    let mut sc = scene();
    let a = sc.add(Square(1.0).fill(RED, 1.0).shift(LEFT * 2.0));
    let b = Circle(1.0).fill(BLUE, 1.0).shift(RIGHT * 2.0).on(&mut sc);
    let (was_a, was_b) = (sc.get(a).clone(), sc.get(b).clone());
    sc.play(TransformFromCopy(a, b).rate(linear));
    assert_eq!((sc.get(a), sc.get(b)), (&was_a, &was_b));
    assert_eq!(sc.time(), 1.0);
    let tl = sc.finish();
    for t in [0.0, 0.3, 1.0] {
        assert_eq!(tl.eval_item(a, t).unwrap(), was_a);
        assert_eq!(tl.frame_at(t).unwrap().items.len(), 2);
    }
    let start = tl.eval_item(b, 0.0).unwrap();
    assert!(close(start.center(), was_a.center()) && (start.width() - 1.0).abs() < 1e-4);
    assert_eq!(start.fill.paint.color(), RED);
    let half = tl.eval_item(b, 0.5).unwrap();
    assert!(close(half.center(), ORIGIN) && (half.width() - 1.5).abs() < 1e-3);
    assert_eq!(tl.eval_item(b, 1.0).unwrap(), was_b);
}

#[test]
fn from_a_part_and_along_an_arc() {
    let mut sc = scene();
    let group = sc.add(vgroup![Dot(LEFT), Dot(LEFT * 3.0)]);
    let b = Dot(RIGHT).on(&mut sc);
    sc.play(TransformFromCopy(group.part(&[0]), b).path_arc(PI));
    let tl = sc.finish();
    assert!(close(tl.eval_item(b, 0.0).unwrap().center(), LEFT));
    assert!(close(tl.eval_item(b, 0.5).unwrap().center(), DOWN));
}

/// `a` where it is when the turn comes, also if it is linked to something that has moved.
#[test]
fn from_where_it_is_seen() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let a = sc.add(Dot(ORIGIN).pin(axes.at(1.0, 0.0)));
    let b = Dot(RIGHT * 3.0).pin(axes.at(2.0, 1.0)).on(&mut sc);
    sc.play(axes.anim().shift(UP));
    let (from, to) = [(1.0, 0.0), (2.0, 1.0)]
        .map(|(x, y)| sc.get(axes).c2p(x, y))
        .into();
    sc.play(TransformFromCopy(a, b));
    sc.wait(1.0);
    let tl = sc.finish();
    assert!(close(tl.eval_item(b, 1.0).unwrap().center(), from));
    assert!(close(
        tl.eval_item(b, 1.5).unwrap().center(),
        (from + to) * 0.5
    ));
    assert!(close(tl.eval_item(b, 2.5).unwrap().center(), to));
}

/// From the scene to what is fixed on the screen, also with the camera on its way.
#[test]
fn from_the_scene_to_the_screen() {
    let mut sc = scene();
    let a = sc.add(Square(1.0).shift(RIGHT * 2.0));
    let b = Square(1.0).shift(UP * 2.0).fixed().on(&mut sc);
    sc.set(sc.camera(), |c| c.focus = RIGHT * 2.0);
    let camera = sc.camera();
    sc.play((TransformFromCopy(a, b), camera.anim().shift(DOWN * 3.0)));
    let end = sc.get(b).clone();
    let tl = sc.finish();
    let start = tl.eval_item(b, 0.0).unwrap();
    assert!(close(start.center(), ORIGIN), "{}", start.center());
    assert_eq!(start.placement, Some(Placement::Screen));
    let half = tl.eval_item(b, 0.5).unwrap();
    assert!(close(half.center(), UP) && half.placement == end.placement);
    assert_eq!(tl.eval_item(b, 1.0).unwrap(), end);
}

/// And from the screen to the scene.
#[test]
fn from_the_screen_to_the_scene() {
    let mut sc = scene();
    let a = sc.add(Square(1.0).fixed());
    let b = Square(1.0).shift(RIGHT * 4.0).on(&mut sc);
    sc.set(sc.camera(), |c| c.focus = RIGHT * 2.0);
    sc.play(TransformFromCopy(a, b));
    let tl = sc.finish();
    let centers = [0.0, 0.5, 1.0].map(|t| tl.eval_item(b, t).unwrap().center());
    for (center, x) in centers.into_iter().zip([2.0, 3.0, 4.0]) {
        assert!(close(center, RIGHT * x), "{center}");
    }
}

#[test]
fn into_the_graph_of_a_function() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let (sin, cos) = (sc.add(axes.plot(f32::sin)), axes.plot(f32::cos).on(&mut sc));
    let end = sc.get(cos).root().clone();
    sc.play(TransformFromCopy(sin, cos));
    assert_eq!(sc.get(cos).root(), &end);
}
