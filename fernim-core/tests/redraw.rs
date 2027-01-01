//! `Redraw`: an item that is described once and drawn again at every instant.

use fernim_core::prelude::*;
use fernim_core::timeline::{EvalError, Timeline};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// A tracker at 1 and a line as long as it says, hidden.
fn line(sc: &mut Scene) -> (Handle<ValueTracker>, Handle<VItem>) {
    let x = sc.add(ValueTracker::new(1.0));
    let line = Redraw(move |cx| Line::new(ORIGIN, RIGHT * cx.value(x))).on(sc);
    (x, line)
}

fn to(x: Handle<ValueTracker>, v: f32) -> AnimBuilder<ValueTracker> {
    x.anim().value(v).rate(linear)
}

/// The width of `h` at each instant, `None` if it is not seen.
#[track_caller]
fn check_width(tl: &Timeline, h: Handle<VItem>, at: &[(f32, Option<f32>)]) {
    for &(t, want) in at {
        let got = tl.eval_item(h, t).map(|v| v.width());
        let same = match (got, want) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            (a, b) => a == b,
        };
        assert!(same, "at {t}: {got:?} is not {want:?}");
    }
}

#[test]
fn it_is_drawn_again_from_when_it_is_added() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(1.0));
    let line = sc.add(Redraw(move |cx| Line::new(ORIGIN, RIGHT * cx.value(x))));
    assert!((sc.get(line).width() - 1.0).abs() < 1e-5);
    sc.play(to(x, 3.0));
    assert!((sc.get(line).width() - 3.0).abs() < 1e-5);
    check_width(
        &sc.finish(),
        line,
        &[(0.0, Some(1.0)), (0.5, Some(2.0)), (1.0, Some(3.0))],
    );
}

#[test]
fn an_animation_of_its_own_is_seen() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.play(Create(line).rate(linear));
    sc.play(to(x, 3.0));
    sc.play(FadeOut(line).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let want = [
        (0.5, Some(0.5)),
        (1.0, Some(1.0)),
        (1.5, Some(2.0)),
        (2.5, Some(3.0)),
        (3.5, None),
    ];
    check_width(&tl, line, &want);
    let half = tl.eval_item(line, 2.5).unwrap();
    assert_eq!(half.stroke.paint.color().3, 0.5);
}

#[test]
fn it_is_the_same_as_always_redraw_after_create() {
    let frames = |new: bool| {
        let mut sc = scene();
        let x = sc.add(ValueTracker::new(1.0));
        let draw = move |cx: &mut UpdateCx| Line::new(ORIGIN, RIGHT * cx.value(x));
        if new {
            sc.play(Create(Redraw(draw)));
        } else {
            let line = sc.add_hidden(Line::new(ORIGIN, RIGHT));
            sc.play(Create(line));
            sc.always_redraw(line, draw);
        }
        sc.play(to(x, 3.0));
        let tl = sc.finish();
        let items = |k| tl.frame_at(tl.frame_time(k)).unwrap().items;
        (0..tl.frame_count()).map(items).collect::<Vec<_>>()
    };
    assert!(frames(true) == frames(false));
}

#[test]
fn an_animation_starts_from_what_is_seen_then() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.play(to(x, 2.0));
    // shown for the first time after the value has changed
    sc.play(Create(line).rate(linear));
    sc.play(Succession((
        to(x, 4.0),
        FadeOut(line).rate(linear),
        to(x, 1.0),
        FadeIn(line).rate(linear),
    )));
    let tl = sc.finish();
    let want = [
        (1.5, Some(1.0)),
        (2.0, Some(2.0)),
        (2.5, Some(3.0)),
        (3.0, Some(4.0)),
        (3.5, Some(4.0)),
        (4.5, None),
        (5.5, Some(1.0)),
    ];
    check_width(&tl, line, &want);
}

#[test]
fn it_goes_on_as_soon_as_its_animation_ends() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.play((Create(line).rate(linear), to(x, 3.0).duration(2.0)));
    let tl = sc.finish();
    // as it was when `Create` began, until it ends
    check_width(
        &tl,
        line,
        &[
            (0.5, Some(0.5)),
            (0.99, Some(0.99)),
            (1.0, Some(2.0)),
            (1.5, Some(2.5)),
        ],
    );
}

#[test]
fn what_its_animation_changes_does_not_last() {
    let mut sc = scene();
    let (_, line) = line(&mut sc);
    sc.play(Create(line));
    sc.play(line.anim().color(RED).rate(linear));
    let tl = sc.finish();
    let color = |t| tl.eval_item(line, t).unwrap().stroke.paint.color();
    assert_eq!(color(1.5), WHITE.lerp(RED, 0.5));
    assert_eq!(color(2.0), WHITE);
}

#[test]
fn an_animation_of_a_part() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let pair = sc.add(Redraw(move |cx| {
        let at = RIGHT * cx.value(x);
        vgroup![Square::new(1.0).shift(at), Circle::new(1.0).shift(at)]
    }));
    sc.play(to(x, 1.0));
    sc.play((
        pair.part(&[0]).anim().shift(UP).rate(linear),
        pair.part(&[1])
            .anim()
            .shift(DOWN)
            .rate(linear)
            .duration(2.0),
    ));
    let tl = sc.finish();
    let centers = |t: f32| {
        let v = tl.eval_item(pair, t).unwrap();
        [0, 1].map(|i| v.children[i].center())
    };
    let near = |got: [Vec3; 2], want: [Vec3; 2]| {
        let far = |(a, b): (Vec3, Vec3)| (a - b).length() > 1e-4;
        assert!(
            !got.into_iter().zip(want).any(far),
            "{got:?} is not {want:?}"
        );
    };
    near(centers(1.5), [RIGHT + UP * 0.5, RIGHT + DOWN * 0.25]);
    near(centers(2.5), [RIGHT + UP, RIGHT + DOWN * 0.75]);
    near(centers(3.0), [RIGHT, RIGHT]);
}

#[test]
fn it_reads_another_that_is_drawn_again() {
    let mut sc = scene();
    let (x, first) = line(&mut sc);
    let end = Redraw(move |cx| Dot::new(cx.get(first).right())).on(&mut sc);
    sc.play(to(x, 2.0));
    sc.play(FadeIn((first, end)));
    sc.play(to(x, 3.0));
    assert!((sc.get(end).center() - RIGHT * 3.0).length() < 1e-4);
    let tl = sc.finish();
    let at = |t| tl.eval_item(end, t).unwrap().center().x;
    assert!((at(1.5) - 2.0).abs() < 1e-4);
    assert!((at(2.5) - 2.5).abs() < 1e-4);
}

#[test]
fn it_draws_items_of_any_type() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(1.0));
    let axes: Handle<Axes> = sc.add(Redraw(move |cx| Axes::new().shift(UP * cx.value(x))));
    sc.play(to(x, 2.0));
    assert!((sc.get(axes).c2p(0.0, 0.0) - UP * 2.0).length() < 1e-4);
}

#[test]
fn an_updater_added_later_goes_on_top() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.always(line, |v, _| {
        v.shift(UP);
    });
    sc.play(Create(line));
    sc.play(to(x, 3.0));
    let v = sc.get(line);
    assert!((v.center() - Vec3::new(1.5, 1.0, 0.0)).length() < 1e-4);
}

#[test]
fn clear_updaters_leaves_it_as_it_is() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.play(Create(line));
    sc.play(to(x, 3.0));
    sc.clear_updaters(line);
    sc.play((to(x, 1.0), line.anim().shift(UP)));
    let v = sc.get(line);
    assert!((v.width() - 3.0).abs() < 1e-4);
    assert!((v.center().y - 1.0).abs() < 1e-4);
}

#[test]
fn it_turns_into_something_and_something_turns_into_it() {
    let mut sc = scene();
    let (x, line) = line(&mut sc);
    sc.play(to(x, 2.0));
    let square = sc.add(Square::new(1.0));
    sc.play(ReplacementTransform(square, line));
    sc.play(to(x, 3.0));
    let circle = Circle::new(1.0).on(&mut sc);
    sc.play(ReplacementTransform(line, circle));
    sc.wait(1.0);
    let tl = sc.finish();
    check_width(
        &tl,
        line,
        &[(2.0, Some(2.0)), (2.5, Some(2.5)), (4.5, None)],
    );
    let last = tl.eval_item(square, 2.0 - 1.0 / 600.0).unwrap();
    assert!((last.width() - 2.0).abs() < 1e-2);
    assert_eq!(tl.frame_at(4.5).unwrap().items.len(), 1);
}

#[test]
fn a_cycle_is_an_error_of_the_timeline() {
    let mut sc = scene();
    let a = sc.add(Square::new(1.0));
    let b = sc.add(Redraw(move |cx| cx.get(a)));
    sc.always_redraw(a, move |cx| cx.get(b));
    sc.play(b.anim().shift(UP));
    sc.wait(1.0);
    assert!(matches!(
        sc.finish().frame_at(1.5),
        Err(EvalError::Cycle { .. })
    ));
}
