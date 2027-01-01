//! Lists of animations, and what takes one item or several.

use fernim_core::prelude::*;
use fernim_core::timeline::Frame;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn squares<const N: usize>(sc: &mut Scene) -> [Handle<VItem>; N] {
    std::array::from_fn(|i| sc.add(Square(1.0).shift(RIGHT * i as f32)))
}

/// What is drawn along the video that `build` makes with two squares.
fn drawn(build: impl FnOnce(&mut Scene, Handle<VItem>, Handle<VItem>)) -> Vec<Frame> {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    build(&mut sc, a, b);
    let tl = sc.finish();
    (0..=20)
        .map(|i| tl.frame_at(tl.duration() * i as f32 / 20.0).unwrap())
        .collect()
}

#[track_caller]
fn same(
    one: impl FnOnce(&mut Scene, Handle<VItem>, Handle<VItem>),
    other: impl FnOnce(&mut Scene, Handle<VItem>, Handle<VItem>),
) {
    let (one, other) = (drawn(one), drawn(other));
    for (i, (one, other)) in one.iter().zip(&other).enumerate() {
        assert!(one.items == other.items, "they differ in the frame {i}");
    }
}

// ---- Lists of animations ----

#[test]
fn a_list_is_played_as_a_tuple() {
    let up = |h: Handle<VItem>, s: f32| h.anim().shift(UP).duration(s);
    let tuple = |sc: &mut Scene, a, b| sc.play((up(a, 1.0), up(b, 2.0)));
    same(tuple, |sc, a, b| sc.play([up(a, 1.0), up(b, 2.0)]));
    same(tuple, |sc, a, b| sc.play(vec![up(a, 1.0), up(b, 2.0)]));
    let boxed = |sc: &mut Scene, a, b| sc.play(vec![up(a, 1.0).boxed(), up(b, 2.0).boxed()]);
    same(tuple, boxed);

    let told = |sc: &mut Scene, a, b| sc.play((up(a, 1.0), up(b, 2.0)).duration(3.0));
    same(told, |sc, a, b| {
        sc.play([up(a, 1.0), up(b, 2.0)].duration(3.0));
        assert_eq!(sc.time(), 3.0);
    });
}

#[test]
fn a_list_goes_inside_of_other_groups() {
    let mut sc = scene();
    let all: [_; 4] = squares(&mut sc);
    let up = all.map(|h| h.anim().shift(UP));
    let down = all
        .map(|h| h.anim().shift(DOWN).boxed())
        .into_iter()
        .collect::<Vec<_>>();
    sc.play(Succession((up, down)));
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    for (i, h) in all.into_iter().enumerate() {
        let y = |t| tl.eval_item(h, t).unwrap().center().y;
        assert!((y(1.0) - 1.0).abs() < 1e-5, "{i}");
        assert!(y(2.0).abs() < 1e-5, "{i}");
    }
}

#[test]
fn a_list_without_animations_takes_no_time() {
    let mut sc = scene();
    sc.play(Vec::<AnimBuilder<VItem>>::new());
    sc.play(Vec::<AnimBuilder<VItem>>::new().duration(0.0));
    assert_eq!(sc.time(), 0.0);
}

// ---- The rate of a group ----

#[test]
fn the_rate_of_a_group_is_that_of_each_animation() {
    let up = |h: Handle<VItem>| h.anim().shift(UP);
    let each = |sc: &mut Scene, a, b| sc.play((up(a).rate(linear), up(b).rate(linear)));
    same(each, |sc, a, b| sc.play((up(a), up(b)).rate(linear)));
    same(each, |sc, a, b| sc.play([up(a), up(b)].rate(linear)));
    // whatever it had
    same(each, |sc, a, b| {
        sc.play((up(a).rate(rush_from), up(b)).rate(linear))
    });
    // in any order with the duration
    same(
        |sc, a, b| sc.play((up(a), up(b)).rate(linear).duration(3.0)),
        |sc, a, b| sc.play((up(a), up(b)).duration(3.0).rate(linear)),
    );
}

#[test]
fn the_rate_of_other_groups() {
    let up = |h: Handle<VItem>| h.anim().shift(UP);
    let slow = |h: Handle<VItem>| up(h).rate(linear);
    same(
        |sc, a, b| sc.play(Succession((slow(a), slow(b)))),
        |sc, a, b| sc.play(Succession((up(a), up(b))).rate(linear)),
    );
    same(
        |sc, a, b| sc.play(LaggedStart((slow(a), slow(b)), 0.5)),
        |sc, a, b| sc.play(LaggedStart((up(a), up(b)), 0.5).rate(linear)),
    );
    // also what is deeper, and what has no rate stays as it is
    same(
        |sc, a, b| sc.play((Succession((Wait(0.5), slow(a))), FadeOut(b).rate(linear))),
        |sc, a, b| sc.play((Succession((Wait(0.5), up(a))), FadeOut(b)).rate(linear)),
    );
    same(
        |sc, _, _| {
            let group = sc.add(Group((Dot(LEFT), Dot(RIGHT))));
            let each = |dot: Target<VItem>| dot.anim().shift(UP).rate(linear);
            sc.play(LaggedStartMap(each, group, 0.5));
        },
        |sc, _, _| {
            let group = sc.add(Group((Dot(LEFT), Dot(RIGHT))));
            let each = |dot: Target<VItem>| dot.anim().shift(UP);
            sc.play(LaggedStartMap(each, group, 0.5).rate(linear));
        },
    );
}

#[test]
fn every_animation_takes_the_rate_of_its_group() {
    // each one with a rate that only its own `rate` would give
    macro_rules! check {
        ($($name:literal => $make:expr;)+) => {$(
            let make: fn(Handle<VItem>, Handle<VItem>) -> _ = $make;
            let own = drawn(|sc, a, b| sc.play(make(a, b).rate(rush_into)));
            let group = drawn(|sc, a, b| sc.play([make(a, b)].rate(rush_into)));
            let usual = drawn(|sc, a, b| sc.play(make(a, b)));
            let is = |one: &[Frame], other: &[Frame]| {
                one.iter().zip(other).all(|(a, b)| a.items == b.items)
            };
            assert!(is(&own, &group), "{}", $name);
            assert!(!is(&usual, &group), "{} is the same with any rate", $name);
        )+};
    }
    check! {
        "anim" => |a, _| a.anim().shift(UP);
        "ApplyWave" => |a, _| ApplyWave(a);
        "Circumscribe" => |a, _| Circumscribe(a);
        "Clear" => |_, _| fernim_core::anim::Clear();
        "Create" => |a, _| Create(a);
        "DrawBorderThenFill" => |a, _| DrawBorderThenFill(a);
        "FadeIn" => |a, _| FadeIn(a);
        "FadeOut" => |a, _| FadeOut(a);
        "Flash" => |a, _| Flash(a);
        "FocusOn" => |a, _| FocusOn(a);
        "GrowFromCenter" => |a, _| GrowFromCenter(a);
        "GrowFromEdge" => |a, _| GrowFromEdge(a, DOWN);
        "GrowFromPoint" => |a, _| GrowFromPoint(a, UP);
        "Homotopy" => |a, _| Homotopy(a, |p, t| p + UP * t);
        "Indicate" => |a, _| Indicate(a);
        "MoveAlongPath" => |a, b| MoveAlongPath(a, b);
        "ReplacementTransform" => |a, b| ReplacementTransform(a, b);
        "ShowPassingFlash" => |a, _| ShowPassingFlash(a);
        "Swap" => |a, b| Swap(a, b);
        "Transform" => |a, b| Transform(a, b);
        "Uncreate" => |a, _| Uncreate(a);
        "Write" => |a, _| Write(a);
    }
}

// ---- One item or several ----

#[test]
fn what_highlights_takes_several() {
    same(
        |sc, a, b| sc.play((Flash(a), Flash(b))),
        |sc, a, b| sc.play(Flash((a, b))),
    );
    same(
        |sc, a, b| sc.play((FocusOn(a), FocusOn(b)).duration(1.0)),
        |sc, a, b| sc.play(FocusOn([a, b]).duration(1.0)),
    );
    same(
        |sc, a, b| sc.play((Circumscribe(a), Circumscribe(b))),
        |sc, a, b| sc.play(Circumscribe(vec![a, b])),
    );
    same(
        |sc, a, b| sc.play((ShowPassingFlash(a), ShowPassingFlash(b))),
        |sc, a, b| sc.play(ShowPassingFlash((a, b))),
    );
    same(
        |sc, a, b| sc.play((ApplyWave(a), ApplyWave(b)).rate(smooth)),
        |sc, a, b| sc.play(ApplyWave((a, b)).rate(smooth)),
    );
    // with one, it still has what is its own
    let _ = Circumscribe(Circle(1.0)).circle().color(RED);
    let _ = [Circle(1.0), Circle(2.0)].map(|c| Flash(c).color(RED));
}

#[test]
fn several_grow_from_an_edge_or_a_point() {
    same(
        |sc, a, b| sc.play((GrowFromEdge(a, DOWN), GrowFromEdge(b, DOWN))),
        |sc, a, b| sc.play(GrowFromEdge((a, b), DOWN)),
    );
    same(
        |sc, a, b| sc.play((GrowFromPoint(a, UP), GrowFromPoint(b, UP))),
        |sc, a, b| sc.play(GrowFromPoint([a, b], UP)),
    );
    let mut sc = scene();
    let axes = sc.add(Axes());
    sc.play(GrowFromPoint((Circle(1.0), Dot(UP)), axes.at(1.0, 0.0)));
}

#[test]
fn several_are_removed_and_shown() {
    let mut sc = scene();
    let axes = sc.add(Axes());
    let [a, b, c] = squares(&mut sc);
    sc.remove((axes, a));
    sc.remove(vec![b, c]);
    sc.wait(1.0);
    sc.show([b, c]);
    sc.show(axes);
    let tl = sc.finish();
    let seen = |t: f32| tl.frame_at(t).unwrap().items;
    assert_eq!(seen(0.5), []);
    let mut same = scene();
    same.add(Axes());
    let [a, _, _] = squares(&mut same);
    same.remove(a);
    same.wait(1.0);
    assert_eq!(seen(1.0), same.finish().frame_at(1.0).unwrap().items);
}

#[test]
fn several_go_back_with_the_camera_and_a_tracker() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(0.0..=4.0, 1.0));
    let [a, b] = squares(&mut sc);
    let (cam, x) = (sc.camera(), sc.add(ValueTracker(1.0)));
    let was = (sc.get(a).clone(), *sc.get(cam));
    sc.save((axes, a, b, cam, x));
    sc.play((
        axes.anim().x_range(0.0..=9.0, 1.0),
        [a, b].map(|h| h.anim().shift(UP)),
        cam.anim().zoom(2.0),
        x.anim().value(5.0),
    ));
    sc.play(Restore((axes, a, b, cam, x)).duration(2.0).rate(linear));
    assert_eq!(sc.time(), 3.0);
    assert_eq!((sc.get(a).clone(), *sc.get(cam)), was);
    assert_eq!(sc.value(x), 1.0);
    let half = sc.finish().eval_item(x, 2.0).unwrap().value();
    assert!((half - 3.0).abs() < 1e-4, "{half}");
}

#[test]
fn several_trackers_go_back() {
    let mut sc = scene();
    let all = [1.0, 2.0].map(|x| sc.add(ValueTracker(x)));
    sc.save(all);
    sc.play(all.map(|x| x.anim().value(7.0)));
    sc.play(Restore(all.to_vec()));
    assert_eq!(all.map(|x| sc.value(x)), [1.0, 2.0]);
}

// ---- Groups of items ----

#[test]
fn a_group_is_made_of_anything_that_gives_items() {
    let want = vgroup![Circle(1.0), Circle(2.0)];
    assert_eq!(Group((Circle(1.0), Circle(2.0))), want);
    assert_eq!(Group([Circle(1.0), Circle(2.0)]), want);
    assert_eq!(Group(vec![Circle(1.0), Circle(2.0)]), want);
    assert_eq!(Group((1..=2).map(|r| Circle(r as f32))), want);
    assert_eq!(Group([1.0, 2.0].map(|r| Circle(r).build())), want);
    assert_eq!(Group(Vec::<VItem>::new()), VItem::empty());
    // of several types, and of other groups
    let mixed = Group((Axes(), Square(1.0), Group([Dot(ORIGIN), Dot(UP)])));
    assert_eq!(mixed.children.len(), 3);
    assert_eq!(mixed.children[2].children.len(), 2);
}
