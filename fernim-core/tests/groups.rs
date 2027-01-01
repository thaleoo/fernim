//! Groups of animations: how long they last and what they are made of.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn squares<const N: usize>(sc: &mut Scene) -> [Handle<VItem>; N] {
    std::array::from_fn(|_| sc.add(Square::new(1.0)))
}

/// One unit to the right in `seconds`, at a constant speed.
fn step(h: Handle<VItem>, seconds: f32) -> AnimBuilder<VItem> {
    h.anim().shift(RIGHT).duration(seconds).rate(linear)
}

/// Checks where `h` is at each instant.
#[track_caller]
fn check_x(tl: &Timeline, h: Handle<VItem>, at: &[(f32, f32)]) {
    for &(t, want) in at {
        let x = tl.eval_item(h, t).unwrap().center().x;
        assert!((x - want).abs() < 1e-4, "at {t}: {x} is not {want}");
    }
}

fn panic_message(f: impl FnOnce()) -> String {
    let err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_err();
    *err.downcast::<String>().expect("a message")
}

// ---- The duration of a group ----

#[test]
fn a_tuple_lasts_what_it_is_told() {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    sc.play(
        (
            a.anim().shift(UP).rate(linear),
            b.anim().shift(UP).rate(linear),
        )
            .duration(3.0),
    );
    assert_eq!(sc.time(), 3.0);
    let tl = sc.finish();
    for h in [a, b] {
        let y = |t: f32| tl.eval_item(h, t).unwrap().center().y;
        assert!((y(1.5) - 0.5).abs() < 1e-5);
        assert!((y(3.0) - 1.0).abs() < 1e-5);
    }
}

#[test]
fn what_is_inside_is_stretched_in_proportion() {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    sc.play((step(a, 1.0), step(b, 2.0)).duration(4.0));
    assert_eq!(sc.time(), 4.0);
    let tl = sc.finish();
    check_x(&tl, a, &[(1.0, 0.5), (1.9, 0.95), (2.0, 1.0), (4.0, 1.0)]);
    check_x(&tl, b, &[(1.0, 0.25), (2.0, 0.5), (4.0, 1.0)]);
}

#[test]
fn a_group_may_be_shortened() {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    sc.play(Succession::new((step(a, 1.0), step(b, 3.0))).duration(1.0));
    assert_eq!(sc.time(), 1.0);
    let tl = sc.finish();
    check_x(&tl, a, &[(0.125, 0.5), (0.25, 1.0)]);
    check_x(&tl, b, &[(0.25, 0.0), (0.625, 0.5), (1.0, 1.0)]);
}

#[test]
fn stretched_groups_nest() {
    let mut sc = scene();
    let [a, b, c] = squares(&mut sc);
    let inner = Succession::new((step(a, 1.0), step(b, 1.0))).duration(4.0);
    sc.play((inner, step(c, 1.0)).duration(2.0));
    assert_eq!(sc.time(), 2.0);
    let tl = sc.finish();
    check_x(&tl, a, &[(0.5, 0.5), (1.0, 1.0)]);
    check_x(&tl, b, &[(1.0, 0.0), (1.5, 0.5), (1.9, 0.9), (2.0, 1.0)]);
    // the inner group lasts 4 s, so the outer one goes twice as fast
    check_x(&tl, c, &[(0.25, 0.5), (0.5, 1.0)]);
}

/// What comes after a stretched group is not stretched.
#[test]
fn only_the_group_is_stretched() {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    sc.play(Succession::new((
        Succession::new((step(a, 1.0), Wait(1.0))).duration(4.0),
        step(b, 1.0),
    )));
    assert_eq!(sc.time(), 5.0);
    let tl = sc.finish();
    check_x(&tl, a, &[(1.0, 0.5), (2.0, 1.0)]);
    check_x(&tl, b, &[(4.0, 0.0), (4.5, 0.5), (5.0, 1.0)]);
}

#[test]
fn a_stretched_succession_of_the_same_item() {
    // starts that are not exact either
    for start in [0.0, 0.7, 100.1] {
        for d in [0.3, 1.0, 3.3, 10.0] {
            let mut sc = scene();
            let [h] = squares(&mut sc);
            sc.wait(start);
            sc.play(Succession::new([(); 7].map(|()| step(h, 0.1))).duration(d));
            assert!((sc.time() - start - d).abs() < 1e-4);
            check_x(&sc.finish(), h, &[(start + d / 2.0, 3.5), (start + d, 7.0)]);
        }
    }
}

/// Two groups with durations that are not exact, one after the other inside of a third.
#[test]
fn nested_steps_of_the_same_item_do_not_overlap() {
    // and some that last for many minutes
    let durations = (1..200).map(|i| i as f32 * 0.037);
    for d in durations.chain((1..50).map(|i| i as f32 * 17.3)) {
        let mut sc = scene();
        let [h] = squares(&mut sc);
        let steps =
            |seconds: f32| Succession::new([0.1, 0.3, 0.7].map(|s| step(h, s))).duration(seconds);
        sc.play((Succession::new((steps(d), steps(d / 3.0))), Wait(0.1)).duration(d * 1.7));
        check_x(&sc.finish(), h, &[(0.0, 0.0), (d * 1.7, 6.0)]);
    }
}

#[test]
fn a_group_without_time_takes_what_it_is_told() {
    let mut sc = scene();
    let [a, b] = squares(&mut sc);
    sc.play((Wait(0.0), Wait(0.0)).duration(2.0));
    assert_eq!(sc.time(), 2.0);
    // what is inside happens at the start
    sc.play((step(a, 0.0), Wait(0.0)).duration(2.0));
    assert_eq!(sc.time(), 4.0);
    // without time, all of it is done
    sc.play(Succession::new((step(b, 0.5), step(b, 0.5))).duration(0.0));
    assert_eq!(sc.time(), 4.0);
    assert!((sc.get(b).center() - RIGHT * 2.0).length() < 1e-5);
    sc.wait(1.0);
    let tl = sc.finish();
    check_x(&tl, a, &[(1.9, 0.0), (2.0, 1.0), (4.0, 1.0)]);
    check_x(&tl, b, &[(3.9, 0.0), (4.0, 2.0), (5.0, 2.0)]);
}

#[test]
fn lagged_and_together() {
    let mut sc = scene();
    let all: [_; 3] = squares(&mut sc);
    sc.play(LaggedStart::new(all.map(|h| step(h, 1.0)), 0.5).duration(4.0));
    assert_eq!(sc.time(), 4.0);
    let [c, d] = squares(&mut sc);
    sc.play((step(c, 1.0), step(d, 0.5)).duration(2.0));
    assert_eq!(sc.time(), 6.0);
    let tl = sc.finish();
    for (h, from) in all.into_iter().zip([0.0, 1.0, 2.0]) {
        check_x(&tl, h, &[(from, 0.0), (from + 1.0, 0.5), (from + 2.0, 1.0)]);
    }
    check_x(&tl, c, &[(4.0, 0.0), (5.0, 0.5), (6.0, 1.0)]);
    check_x(&tl, d, &[(4.5, 0.5), (5.0, 1.0)]);
}

#[test]
fn a_bad_duration_panics() {
    let ab = || (Wait(1.0), Wait(1.0));
    for bad in [-1.0, f32::NAN, f32::INFINITY] {
        for (i, message) in [
            panic_message(|| scene().play(ab().duration(bad))),
            panic_message(|| scene().play(Succession::new(ab()).duration(bad))),
            panic_message(|| scene().play(LaggedStart::new(ab(), 0.5).duration(bad))),
            panic_message(|| scene().play(ab().duration(bad))),
            // inside of others, that have a good one
            panic_message(|| scene().play((ab().duration(bad), Wait(1.0)).duration(2.0))),
            panic_message(|| scene().play(Succession::new((ab().duration(bad), Wait(1.0))))),
        ]
        .into_iter()
        .enumerate()
        {
            let want = format!("fernim: invalid duration {bad} in ");
            assert!(message.starts_with(&want), "{i}: {message}");
        }
    }
}

#[test]
fn write_keeps_its_own_default() {
    let mut sc = scene();
    // with so many parts it lasts 2 s, not 1
    let long = VItem::group((0..20).map(|_| Square::new(1.0).into()).collect());
    let (a, b) = (sc.add_hidden(long.clone()), sc.add_hidden(long));
    let [c] = squares(&mut sc);
    sc.play((Write::new(a), step(c, 1.0)).duration(1.2));
    assert!((sc.time() - 1.2).abs() < 1e-6);
    sc.play(Write::new(b).duration(1.2));
    let tl = sc.finish();
    // `Write` takes it all, and the step half of it
    check_x(&tl, c, &[(0.3, 0.5), (0.6, 1.0)]);
    for t in [0.2, 0.6, 1.1] {
        let (a, b) = (tl.eval_item(a, t), tl.eval_item(b, 1.2 + t));
        for (a, b) in a.unwrap().children.iter().zip(&b.unwrap().children) {
            assert!((a.fill.opacity - b.fill.opacity).abs() < 1e-4);
            assert!((a.stroke.width - b.stroke.width).abs() < 1e-3);
            assert_eq!(a.points.len(), b.points.len());
        }
    }
}

/// Animations that look at the scene at some instant, such as the end of a morph, look at
/// the stretched one: a group is seen the same, only slower or faster.
#[test]
fn a_stretched_group_is_the_same_at_another_speed() {
    type Make = fn(&mut Scene) -> Box<dyn Animation>;
    fn axes_that_move(sc: &mut Scene) -> (Handle<Axes>, Box<dyn Animation>) {
        let axes = sc.add(Axes::new());
        let moving = axes.anim().x_range(-2.0..=4.0, 1.0).shift(UP).duration(2.0);
        (axes, moving.boxed())
    }
    let cases: [(&str, Make); 8] = [
        ("morph", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let a = sc.add(Square::new(1.0));
            let b = sc.add_hidden(Dot::new(ORIGIN).pin(axes.at(2.0, 1.0)));
            (moving, Transform::new(a, b)).boxed()
        }),
        ("replacement", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let a = sc.add(Square::new(1.0).pin(axes));
            let b = sc.add_hidden(Circle::new(1.0));
            (moving, ReplacementTransform::new(a, b)).boxed()
        }),
        ("along a path", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let path = sc.add(Line::new(LEFT, UR).attach(axes));
            let [h] = squares(sc);
            let turned = path.anim().rotate(1.0).boxed();
            let go = Succession::new((turned, MoveAlongPath::new(h, path)));
            (moving, go).boxed()
        }),
        ("swap", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let a = sc.add(Dot::new(ORIGIN).pin(axes));
            let [b] = squares(sc);
            let swap = Succession::new((step(b, 1.0), Swap::new(a, b)));
            (moving, swap).boxed()
        }),
        ("from an edge", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let a = sc.add_hidden(Square::new(1.0).attach(axes));
            let grow = Succession::new((Wait(1.0), GrowFromEdge::new(a, DOWN)));
            (moving, grow).boxed()
        }),
        ("to coordinates", |sc| {
            let (axes, moving) = axes_that_move(sc);
            let [a] = squares(sc);
            let go = Succession::new((Wait(0.5), a.anim().move_to(axes.at(1.0, 1.0))));
            (moving, go).boxed()
        }),
        ("highlights", |sc| {
            let [a] = squares(sc);
            let ways = (Circumscribe::new(a), Flash::new(a), FocusOn::new(a));
            Succession::new((step(a, 1.0), ways, ShowPassingFlash::new(a))).boxed()
        }),
        ("the camera", |sc| {
            let [a] = squares(sc);
            let cam = sc.camera();
            let shift = a.anim().shift(RIGHT).duration(2.0);
            (shift, cam.anim().frame(a, 0.5)).boxed()
        }),
    ];
    for (name, make) in cases {
        let play = |by: f32| {
            let mut sc = scene();
            let anim = make(&mut sc);
            let seconds = by * Animation::duration(&anim);
            sc.play((anim, Wait(0.0)).duration(seconds));
            assert_eq!(sc.time(), seconds);
            sc.finish()
        };
        let usual = {
            let mut sc = scene();
            let anim = make(&mut sc);
            sc.play(anim);
            sc.finish()
        };
        // powers of two, so that the instants are exact
        for by in [0.25, 0.5, 2.0, 8.0] {
            let tl = play(by);
            for k in 0..=32 {
                let t = usual.duration() * k as f32 / 32.0;
                let (got, want) = (tl.frame_at(by * t).unwrap(), usual.frame_at(t).unwrap());
                assert!(got.items == want.items, "{name}, by {by}: at {t}");
                assert!(got.camera == want.camera, "{name}, by {by}: at {t}");
            }
        }
    }
}

/// The trace of something that is undrawn stops when the last of it is seen.
#[test]
fn an_item_undrawn_in_a_stretched_group_leaves_its_trace() {
    for d in [1.0, 2.0, 6.0] {
        let mut sc = scene();
        let line = sc.add(Line::new(ORIGIN, RIGHT * 4.0));
        let trail = sc.add(line.trace());
        sc.play(Succession::new((Uncreate::new(line), Wait(1.0))).duration(d));
        let tl = sc.finish();
        for t in [0.51 * d, 0.75 * d, d] {
            let trail = tl.eval_item(trail, t).unwrap();
            // its center goes from the middle to the start
            assert!((trail.root().right() - RIGHT * 2.0).length() < 1e-4);
            assert!(trail.root().left().length() < 0.03, "{d}, at {t}");
        }
    }
}

// ---- What a group is made of ----

#[test]
fn takes_tuples_arrays_and_vecs() {
    let mut sc = scene();
    let all: [_; 3] = squares(&mut sc);
    let [a, b, c] = all;
    sc.play(Succession::new((FadeIn::new(a), Wait(0.5), step(b, 1.0))));
    assert_eq!(sc.time(), 2.5);
    sc.play(Succession::new(all.map(FadeOut::new)));
    assert_eq!(sc.time(), 5.5);
    let fades: Vec<FadeIn<VItem>> = all.iter().map(FadeIn::new).collect();
    sc.play(LaggedStart::new(fades, 0.5));
    assert_eq!(sc.time(), 7.5);
    let boxed: Vec<Box<dyn Animation>> = vec![step(a, 1.0).boxed(), Box::new(Wait(2.0))];
    sc.play(boxed);
    assert_eq!(sc.time(), 9.5);
    sc.play(Succession::new(vec![Box::new(step(c, 1.0))]));
    assert_eq!(sc.time(), 10.5);
    assert!((sc.get(a).center() - RIGHT).length() < 1e-5);
    assert!((sc.get(c).center() - RIGHT).length() < 1e-5);
}

#[test]
fn tuples_have_up_to_twelve() {
    let mut sc = scene();
    let all: [_; 12] = squares(&mut sc);
    let [a, b, c, d, e, f, g, h, i, j, k, l] = all.map(|h| step(h, 1.0));
    let twelve = (a, b, c, d, e, f, g, h, i, j, k, l);
    sc.play(LaggedStart::new(twelve, 1.0).duration(6.0));
    assert_eq!(sc.time(), 6.0);
    let [a, b, c, d, e, f, g, h, i, j, k, l] = all.map(|h| step(h, 1.0));
    sc.play((a, b, c, d, e, f, g, h, i, j, k, l).duration(2.0));
    assert_eq!(sc.time(), 8.0);
    let tl = sc.finish();
    for (i, h) in all.into_iter().enumerate() {
        let end = (i + 1) as f32 * 0.5;
        check_x(
            &tl,
            h,
            &[(end - 0.25, 0.5), (end, 1.0), (7.0, 1.5), (8.0, 2.0)],
        );
    }
}
