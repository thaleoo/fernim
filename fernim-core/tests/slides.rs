//! The slides that a scene marks, and the picture on which each one stops.

use fernim_core::prelude::*;
use fernim_core::timeline::{Frame, Timeline};
use std::ops::Range;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn slides(tl: &Timeline) -> Vec<(Option<&str>, Range<usize>)> {
    let slides = tl.slides().iter();
    slides
        .map(|s| (s.name.as_deref(), s.frames.clone()))
        .collect()
}

#[test]
fn each_one_starts_where_the_cursor_is_and_ends_with_the_next() {
    let mut sc = scene();
    sc.wait(0.5);
    sc.next_slide().name("one");
    sc.play(Create(Square::new(1.0)));
    sc.wait(1.0);
    sc.next_slide().name(format!("two {}", 2));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(
        slides(&tl),
        [
            (None, 0..30),
            (Some("one"), 30..150),
            (Some("two 2"), 150..210)
        ]
    );
    let times: Vec<_> = tl.slides().iter().map(|s| s.times.clone()).collect();
    assert_eq!(times, [0.0..0.5, 0.5..2.5, 2.5..3.5]);
}

#[test]
fn it_changes_nothing_else() {
    let timeline = |marked: bool| {
        let mut sc = scene();
        sc.wait(1.0);
        if marked {
            sc.next_slide().looped();
        }
        assert_eq!(sc.time(), 1.0);
        sc.play(Create(Square::new(1.0)));
        sc.finish()
    };
    let (with, without) = (timeline(true), timeline(false));
    assert_eq!(with.cuts(), without.cuts());
    assert_eq!(with.frame_count(), without.frame_count());
    assert!(with.frame_at(1.5).unwrap().items == without.frame_at(1.5).unwrap().items);
    assert_eq!(slides(&without), [(None, 0..120)]);
}

#[test]
fn what_is_said_is_of_the_slide_that_starts() {
    let mut sc = scene();
    sc.next_slide().notes("Hello");
    sc.wait(1.0);
    sc.next_slide().looped();
    sc.wait(1.0);
    sc.next_slide().auto_next().name("c");
    sc.wait(1.0);
    sc.next_slide();
    sc.wait(1.0);
    let tl = sc.finish();
    let ends: Vec<_> = tl.slides().iter().map(|s| s.end).collect();
    use SlideEnd::{GoOn, Loop, Stop};
    assert_eq!(ends, [Stop, Loop, GoOn, Stop]);
    let notes: Vec<_> = tl.slides().iter().map(|s| s.notes.as_str()).collect();
    assert_eq!(notes, ["Hello", "", "", ""]);
}

#[test]
fn two_at_the_same_place_are_one() {
    let mut sc = scene();
    sc.next_slide().name("a").notes("first");
    sc.next_slide().notes("second");
    sc.wait(1.0);
    sc.next_slide().looped();
    sc.add(Square(1.0));
    sc.next_slide().name("b");
    sc.wait(1.0);
    sc.next_slide().name("a");
    sc.wait(1.0);
    let tl = sc.finish();
    let names = [
        (Some("a"), 0..60),
        (Some("b"), 60..120),
        (Some("a"), 120..180),
    ];
    assert_eq!(slides(&tl), names);
    assert_eq!(tl.slides()[0].notes, "first\nsecond");
    assert_eq!(tl.slides()[1].end, SlideEnd::Loop);
}

#[test]
fn one_at_the_end_has_nothing() {
    let mut sc = scene();
    sc.wait(1.0);
    sc.next_slide().name("nothing");
    assert_eq!(slides(&sc.finish()), [(None, 0..60)]);

    let mut sc = scene();
    sc.next_slide();
    assert!(sc.finish().slides().is_empty());
}

#[test]
fn just_before_an_instant_what_ends_there_has_ended() {
    let mut sc = scene();
    let dots = (0..4).map(|i| Dot(RIGHT * i as f32));
    let dots = Group(dots).on(&mut sc);
    let square = Square(1.0).on(&mut sc);
    sc.play((
        Create(dots).rate(linear),
        square.anim().shift(UP).rate(linear),
    ));
    sc.next_slide();
    sc.add(Circle(1.0));
    sc.play(square.anim().shift(UP).rate(linear));
    let tl = sc.finish();

    let whole = tl.frame_at(1.0).unwrap();
    let before = tl.frame_before(1.0).unwrap();
    let before_the_circle = whole.items.split_last().unwrap().1;
    assert_eq!(before.items, before_the_circle);
    assert_eq!(before.time, 1.0);
    // no frame of the video is this one
    let last = tl.frame_at(59.0 / 60.0).unwrap();
    assert!(last.items != before.items);
}

#[test]
fn just_before_an_instant_what_goes_away_there_is_seen() {
    let mut sc = scene();
    let square = sc.add(Square(1.0));
    sc.wait(1.0);
    sc.remove(square);
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(tl.frame_at(1.0).unwrap().items.len(), 0);
    assert_eq!(tl.frame_before(1.0).unwrap().items.len(), 1);
    assert_eq!(tl.frame_before(1.5).unwrap().items.len(), 0);
}

#[test]
fn just_before_an_instant_the_updaters_of_before_work() {
    let mut sc = scene();
    let square = sc.add(Square(1.0));
    sc.always(square, |v, cx| {
        v.shift(RIGHT * cx.t());
    });
    sc.wait(1.0);
    sc.clear_updaters(square);
    sc.set(square, |v| {
        v.move_to(LEFT * 3.0);
    });
    sc.always(square, |v, cx| {
        v.shift(UP * cx.t());
    });
    sc.wait(1.0);
    let tl = sc.finish();
    let center = |frame: Frame| frame.items[0].center();
    assert_eq!(center(tl.frame_before(1.0).unwrap()), RIGHT);
    assert_eq!(center(tl.frame_at(1.0).unwrap()), LEFT * 3.0 + UP);
}

#[test]
fn just_before_the_start_there_is_nothing_and_at_the_end_all() {
    let mut sc = scene();
    let square = sc.add(Square(1.0));
    sc.play(square.anim().shift(UP));
    let tl = sc.finish();
    assert!(tl.frame_before(0.0).unwrap().items.is_empty());
    assert_eq!(tl.frame_before(1.0).unwrap(), tl.frame_at(1.0).unwrap());
    assert_eq!(tl.frame_before(9.0).unwrap(), tl.frame_at(9.0).unwrap());
    assert!(tl.frame_before(f32::NAN).is_err());
}

#[test]
fn where_nothing_starts_or_ends_it_is_the_same() {
    let mut sc = scene();
    let square = sc.add(Square(1.0));
    let trace = Trace(move |cx: &mut UpdateCx| cx.get(square).center()).on(&mut sc);
    sc.play((square.anim().shift(UP * 2.0), FadeIn(Circle(1.0))));
    sc.play(FadeOut(trace));
    let tl = sc.finish();
    for t in [0.25, 0.5, 1.3, 1.9] {
        assert_eq!(tl.frame_before(t).unwrap(), tl.frame_at(t).unwrap());
    }
}
