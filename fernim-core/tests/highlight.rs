//! `Flash`, `FocusOn`, `Circumscribe` and `ShowPassingFlash`, and `Recorder::add_hidden`,
//! with which they are made.

mod curve;

use curve::bezier;
use fernim_core::item::{Kind, RenderList};
use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::{EvalError, Timeline};

type Boxed = Box<dyn Animation>;
type Make = fn(Target<VItem>) -> Boxed;

/// Each highlight, with its duration.
const ALL: [(&str, f32, Make); 6] = [
    ("flash", 1.0, |h| Flash::new(h).rate(linear).boxed()),
    ("focus", 2.0, |h| FocusOn::new(h).rate(linear).boxed()),
    ("rectangle", 1.0, |h| {
        Circumscribe::new(h).rate(linear).boxed()
    }),
    ("circle", 1.0, |h| {
        Circumscribe::new(h).circle().rate(linear).boxed()
    }),
    ("passing", 1.0, |h| {
        ShowPassingFlash::new(h).rate(linear).boxed()
    }),
    ("broadcast", 1.0, |h| {
        let one = Broadcast::new(h).waves(1).duration(1.0);
        one.rate(linear).boxed()
    }),
];

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(got: Vec2, want: Vec2) {
    assert!((got - want).length() < 1e-3, "{got} is not {want}");
}

/// What is drawn at `t`, in order.
fn drawn(tl: &Timeline, t: f32) -> Vec<VItem> {
    let items = tl.frame_at(t).unwrap().items.into_iter();
    let has_points = |v: &VItem| v.points.iter().any(|p| p.is_finite());
    let is_drawn = |v: &VItem| has_points(v) && (v.has_fill() || v.has_stroke());
    items.filter(is_drawn).collect()
}

/// What `tl` draws at `t` and `without` does not. All that `without` draws has to be there,
/// in the same order.
#[track_caller]
fn added(tl: &Timeline, without: &Timeline, t: f32, case: &str) -> Vec<VItem> {
    let mut rest = drawn(without, t).into_iter().peekable();
    let mut added = drawn(tl, t);
    added.retain(|v| rest.next_if_eq(v).is_none());
    assert_eq!(rest.count(), 0, "{case} at {t}: something has changed");
    added
}

/// The scene that `f` makes with a highlight and with a pause instead.
fn both(
    f: impl Fn(&mut Scene, &dyn Fn(Target<VItem>) -> Boxed),
    make: Make,
    d: f32,
) -> [Timeline; 2] {
    let run = |make: &dyn Fn(Target<VItem>) -> Boxed| {
        let mut sc = scene();
        f(&mut sc, make);
        sc.wait(1.0);
        sc.finish()
    };
    [run(&make), run(&|_| Wait(d).boxed())]
}

/// Where a point of an item of a frame is seen.
fn seen(v: &VItem, p: Vec3, cam: &Camera) -> Vec2 {
    let at = |p| cam.project(p).expect("it is seen").truncate();
    match v.placement {
        Some(Placement::Screen) => p.truncate(),
        Some(Placement::Facing) => {
            let c = v.pivot.expect("it has a pivot");
            at(c) + (p - c).truncate()
        }
        _ => at(p),
    }
}

/// Points along the outlines of `items`, where they are seen.
fn outline<'a>(items: impl IntoIterator<Item = &'a VItem>, cam: &Camera) -> Vec<Vec2> {
    let of = |v: &VItem| -> Vec<Vec2> {
        if v.kind != Kind::Curves {
            return v.points.iter().map(|p| seen(v, *p, cam)).collect();
        }
        let along = |c: &[Vec3]| {
            (0..=16)
                .map(|i| bezier(c, i as f32 / 16.0))
                .collect::<Vec<_>>()
        };
        let points = v.points.chunks_exact(4).flat_map(along);
        points.map(|p| seen(v, p, cam)).collect()
    };
    items.into_iter().flat_map(of).collect()
}

fn bounds(points: &[Vec2]) -> (Vec2, Vec2) {
    let nothing = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    let grow = |(lo, hi): (Vec2, Vec2), p: &Vec2| (lo.min(*p), hi.max(*p));
    points.iter().fold(nothing, grow)
}

fn middle(points: &[Vec2]) -> Vec2 {
    let (lo, hi) = bounds(points);
    (lo + hi) / 2.0
}

/// The fraction of a highlight at which its ornament is whole.
const HALF: f32 = 0.5;

/// Something with several members, off the origin.
fn thing() -> VItem {
    let mut v = vgroup![
        Square::new(1.0).fill(BLUE, 1.0),
        Circle::new(0.4).shift(RIGHT * 2.0),
    ];
    v.root_mut().shift(UP + LEFT);
    v
}

/// Tilted, turned, magnified and with perspective.
fn aim(cam: &mut Camera) {
    cam.focus = Vec3::new(0.5, -0.3, 0.2);
    (cam.theta, cam.phi, cam.roll) = (0.6, 0.9, 0.2);
    (cam.height, cam.fov) = (5.0, 40.0 * DEGREES);
}

// ---- All of them ----

#[test]
fn item_is_untouched() {
    for (name, d, make) in ALL {
        let mut sc = scene();
        let h = sc.add(thing());
        sc.play(make(h.into_target()));
        assert_eq!(sc.time(), d, "{name}");
        assert_eq!(sc.get(h), &thing(), "{name}");
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(thing());
                sc.play(make(h.into_target()));
                // the items that come later are the same too
                sc.play(Create::new(Square::new(3.0)));
            },
            make,
            d,
        );
        for i in 0..=40 {
            let t = i as f32 * tl.duration() / 40.0;
            let more = added(&tl, &without, t, name);
            assert_eq!(!more.is_empty(), t > 0.0 && t < d, "{name} at {t}");
            if t >= d {
                // not even something empty
                let [a, b] = [&tl, &without].map(|tl| tl.frame_at(t).unwrap());
                assert_eq!(a.items, b.items, "{name} at {t}");
            }
        }
    }
}

#[test]
fn a_hidden_item_stays_hidden() {
    for (name, d, make) in ALL {
        let mut sc = scene();
        let h = sc.add_hidden(thing());
        sc.play(make(h.into_target()));
        sc.play(make(thing().into_target()));
        let tl = sc.finish();
        for i in 0..=20 {
            let t = i as f32 * d / 10.0;
            assert!(tl.eval_item(h, t).is_none());
            let items = drawn(&tl, t);
            assert!(items.iter().all(|v| v.fill.paint != BLUE.into()), "{name}");
            assert_eq!(items.is_empty(), i % 10 == 0, "{name} at {t}");
        }
    }
}

#[test]
fn nothing_is_left_after() {
    fn with<R: Fn(f32) -> f32 + Copy + Send + Sync + 'static>(r: R, d: f32) -> Vec<Boxed> {
        let h = || thing().into_target();
        vec![
            Flash::new(h()).rate(r).duration(d).boxed(),
            FocusOn::new(h()).rate(r).duration(d).boxed(),
            Circumscribe::new(h()).rate(r).duration(d).boxed(),
            ShowPassingFlash::new(h()).rate(r).duration(d).boxed(),
            Flash::at(UP).rate(r).duration(d).boxed(),
            FocusOn::at(UP).rate(r).duration(d).boxed(),
            Broadcast::new(h()).rate(r).duration(d).boxed(),
            Broadcast::at(UP).rate(r).duration(d).boxed(),
        ]
    }
    let rates: [fn(f32) -> Vec<Boxed>; 7] = [
        |d| with(linear, d),
        |d| with(there_and_back, d),
        |d| with(ease_out_elastic, d),
        |d| with(ease_in_out_back, d),
        |d| with(|t| t * 0.5, d),
        |d| with(|t| 1.0 - t, d),
        |d| with(|_| 0.5, d),
    ];
    for (r, all) in rates.iter().enumerate() {
        for d in [0.0, 0.1, 0.7, 1.0] {
            for i in 0..8 {
                let mut sc = scene();
                sc.wait(0.3);
                sc.play(all(d).remove(i));
                let end = sc.time();
                sc.wait(1.0);
                let tl = sc.finish();
                for t in [0.0, 0.29, end, end.next_up(), end + 0.5, end + 1.0] {
                    assert!(drawn(&tl, t).is_empty(), "{r} {i}, {d} s, at {t}");
                }
                let during = (1..40).map(|k| drawn(&tl, 0.3 + d * k as f32 / 40.0));
                let shown = during.filter(|v| !v.is_empty()).count();
                assert!(d == 0.0 || shown > 0, "{r} {i}, {d} s");
                for k in 0..=40 {
                    for v in drawn(&tl, 0.3 + d * k as f32 / 40.0) {
                        assert!(v.points.iter().all(|p| p.is_finite()));
                    }
                }
            }
        }
    }
}

/// A step before moves the item, and it is highlighted where it is then.
#[test]
fn nothing_is_seen_before_its_turn() {
    for (name, d, make) in ALL {
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(thing());
                let shift = || h.anim().shift(RIGHT * 2.0).rate(linear);
                sc.play(Succession::new(vec![
                    Wait(0.3).boxed(),
                    shift().duration(0.7).boxed(),
                    make(h.into_target()),
                    shift().boxed(),
                ]));
            },
            make,
            d,
        );
        for i in 0..=60 {
            let t = i as f32 / 20.0;
            let more = added(&tl, &without, t, name);
            assert_eq!(
                !more.is_empty(),
                t > 1.001 && t < 0.999 + d,
                "{name} at {t}"
            );
        }
        let more = added(&tl, &without, 1.0 + d * HALF, name);
        let want = thing().center() + RIGHT * 2.0;
        let got = middle(&outline(&more, &Camera::default()));
        if name != "passing" {
            near(got, want.truncate());
        }

        // it starts when the item is halfway
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(thing());
                let shift = h.anim().shift(RIGHT * 2.0).rate(linear);
                sc.play(LaggedStart::new(
                    vec![shift.boxed(), make(h.into_target())],
                    0.5,
                ));
            },
            make,
            d,
        );
        assert!(added(&tl, &without, 0.49, name).is_empty(), "{name}");
        let more = added(&tl, &without, 0.5 + d * HALF, name);
        assert!(!more.is_empty(), "{name}");
        if name != "passing" {
            let got = middle(&outline(&more, &Camera::default()));
            near(got, (thing().center() + RIGHT).truncate());
        }
    }
}

#[test]
fn two_at_once_on_the_same_item() {
    for (a, _, one) in ALL {
        for (b, _, other) in ALL {
            let mut sc = scene();
            let h = sc.add(thing());
            let part = h.part(&[0]);
            let anims = vec![
                one(h.into_target()),
                other(h.into_target()),
                other(part),
                h.anim().shift(UP).boxed(),
            ];
            sc.play(anims);
            sc.wait(1.0);
            let tl = sc.finish();
            // the item is two things
            assert!(drawn(&tl, 0.5).len() >= 2 + 3, "{a} and {b}");
            assert_eq!(drawn(&tl, 2.5).len(), 2, "{a} and {b}");
        }
    }
}

/// The end of a composition may be rounded to be before the start of its last step.
#[test]
fn nothing_is_left_after_nested_steps() {
    let waits = |ns: &[u32]| -> Vec<Boxed> {
        let wait = |n: &u32| Wait(*n as f32 * 0.1).boxed();
        ns.iter().map(wait).collect()
    };
    for n in 0..300u32 {
        let k = |m: u32| 1 + (n * 7 + m * 13 + n * n * m) % 29;
        let mut inner = waits(&[k(1), k(2), k(3)]);
        let h = || thing().into_target();
        inner.push(match n % 6 {
            0 => Flash::new(h()).duration(0.0).boxed(),
            1 => FocusOn::new(h()).duration(0.0).boxed(),
            2 => Circumscribe::new(h()).duration(0.0).boxed(),
            3 => ShowPassingFlash::new(h()).duration(0.0).boxed(),
            4 => Broadcast::new(h()).duration(0.0).boxed(),
            _ => Flash::at(UP).duration(0.0).boxed(),
        });
        let mut outer = waits(&[k(4), k(5)]);
        outer.push(Succession::new(inner).boxed());
        let mut sc = scene();
        sc.wait(k(6) as f32 * 0.1);
        sc.play(Succession::new(outer));
        let end = sc.time();
        sc.wait(1.0);
        let tl = sc.finish();
        for t in [end - 0.05, end.next_down(), end, end.next_up(), end + 0.5] {
            assert!(drawn(&tl, t).is_empty(), "{n} at {t}");
        }
    }
}

// ---- When they are measured ----

/// The middle of what `tl` draws at `t` and `without` does not.
#[track_caller]
fn middle_of_added(tl: &Timeline, without: &Timeline, t: f32, case: &str) -> Vec2 {
    let more = added(tl, without, t, case);
    assert!(!more.is_empty(), "{case}: nothing is drawn at {t}");
    middle(&outline(&more, &tl.frame_at(t).unwrap().camera))
}

/// Highlights of something that moves in the same `play`, written before it or after.
#[test]
fn the_order_in_a_play_does_not_matter() {
    type Move = fn(&mut Scene, Handle<VItem>) -> Boxed;
    let moves: [(&str, Move, Vec3); 3] = [
        (
            "item",
            |_, h| {
                h.anim()
                    .shift(RIGHT * 4.0)
                    .rate(linear)
                    .duration(2.0)
                    .boxed()
            },
            RIGHT * 2.0,
        ),
        (
            "camera",
            |sc, _| {
                let zoom = sc.camera().anim().zoom(3.0).rate(linear);
                zoom.duration(2.0).boxed()
            },
            ORIGIN,
        ),
        (
            "both",
            |sc, h| {
                let look = sc.camera().anim().orbit(1.0, 0.5).rate(linear);
                let shift = h.anim().shift(RIGHT * 4.0).rate(linear);
                vec![look.duration(2.0).boxed(), shift.duration(2.0).boxed()].boxed()
            },
            RIGHT * 2.0,
        ),
    ];
    for (name, d, make) in ALL {
        for (what, change, want) in moves {
            for lag in [false, true] {
                let run = |first: bool| {
                    let f = |sc: &mut Scene, make: &dyn Fn(Target<VItem>) -> Boxed| {
                        let h = sc.add(thing());
                        let highlight = make(h.into_target());
                        let highlight = match lag {
                            false => Succession::new(vec![Wait(1.0).boxed(), highlight]).boxed(),
                            // 1 s of lag
                            true => {
                                let steps = vec![Wait(2.0).boxed(), highlight];
                                LaggedStart::new(steps, 0.5).boxed()
                            }
                        };
                        let change = change(sc, h);
                        let mut all = vec![highlight, change];
                        if first {
                            all.reverse();
                        }
                        sc.play(all);
                    };
                    both(f, make, d)
                };
                let case = format!("{name}, {what}, {lag}");
                let ([a, without], [b, _]) = (run(true), run(false));
                for t in [1.01, 1.0 + d * 0.3, 1.0 + d * HALF] {
                    let (a, b) = (added(&a, &without, t, &case), added(&b, &without, t, &case));
                    assert!(!a.is_empty(), "{case}");
                    assert_eq!(a, b, "{case} at {t}");
                }
                if name != "passing" && what != "camera" {
                    // where it was seen at the start, for the camera of the start
                    let cam = a.frame_at(1.0).unwrap().camera;
                    let more = added(&a, &without, 1.0 + d * HALF, &case);
                    let got = middle(&outline(&more, &cam));
                    let own: Vec<_> = drawn(&without, 1.0);
                    let seen = middle(&outline(&own, &cam));
                    if name != "rectangle" && name != "circle" {
                        near(got, seen);
                    } else if what == "item" {
                        near(got, (thing().center() + want).truncate());
                    }
                }
            }
        }
    }
}

/// A zoom that is written after the flash counts.
#[test]
fn flash_during_a_zoom_that_is_recorded_later() {
    let width = |later: bool| {
        let mut sc = scene();
        let h = sc.add(Square::new(2.0));
        let flash = Flash::new(h).rate(linear);
        let flash = Succession::new(vec![Wait(1.0).boxed(), flash.boxed()]).boxed();
        let zoom = sc.camera().anim().zoom(3.0).duration(1.0).boxed();
        sc.play(match later {
            true => vec![flash, zoom],
            false => vec![zoom, flash],
        });
        let tl = sc.finish();
        let rays = drawn(&tl, 1.5).pop().unwrap();
        let (lo, hi) = bounds(&outline([&rays], &tl.frame_at(1.5).unwrap().camera));
        hi.x - lo.x
    };
    assert_eq!(width(true), width(false));
    assert!(width(true) > 6.0, "{}", width(true));
}

/// A place of axes that change in the same `play`, or that are simulated.
#[test]
fn a_place_is_measured_when_its_turn_comes() {
    type At = fn(CoordPoint) -> Boxed;
    let make: [(f32, At); 3] = [
        (1.0, |p| Flash::at(p).rate(linear).boxed()),
        (3.0, |p| Broadcast::at(p).rate(linear).boxed()),
        (2.0, |p| FocusOn::at(p).rate(linear).boxed()),
    ];
    for (d, at) in make {
        for order in 0..3 {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let highlight = Succession::new(vec![Wait(1.0).boxed(), at(axes.at(2.0, 1.0))]);
            let highlight = highlight.boxed();
            let shift = axes.anim().shift(UP * 2.0).rate(linear).duration(2.0);
            match order {
                0 => sc.play((shift, highlight)),
                1 => sc.play((highlight, shift)),
                _ => {
                    sc.simulate(axes, |a, _, dt| {
                        a.root_mut().shift(UP * dt);
                    });
                    sc.play(highlight);
                }
            }
            let tl = sc.finish();
            let want = tl.eval_item(axes, 1.0).unwrap().c2p(2.0, 1.0);
            assert!((want - Vec3::new(2.0, 2.0, 0.0)).length() < 1e-3, "{want}");
            let frame = tl.frame_at(1.0 + d * HALF).unwrap();
            let top = frame.items.last().unwrap();
            assert!(!top.points.is_empty(), "{order}");
            near(middle(&outline([top], &frame.camera)), want.truncate());
        }
    }
}

/// Before a simulation, while it runs and once it has stopped; also for what an updater takes
/// from what is simulated.
#[test]
fn on_a_simulated_item() {
    for (name, d, make) in ALL {
        for follows in [false, true] {
            for lagged in [false, true] {
                let f = |sc: &mut Scene, make: &dyn Fn(Target<VItem>) -> Boxed| {
                    let ball = sc.add(thing());
                    let h = if follows {
                        let h = sc.add(Square::new(0.5).build());
                        sc.always(h, move |v, cx| {
                            v.move_to(cx.get(ball).center() + UP * 2.0);
                        });
                        h
                    } else {
                        ball
                    };
                    let highlight = || make(h.into_target());
                    let later = || match lagged {
                        false => {
                            let steps = vec![Wait(0.51).boxed(), highlight()];
                            Succession::new(steps).boxed()
                        }
                        true => {
                            let steps = vec![Wait(1.02).boxed(), highlight()];
                            LaggedStart::new(steps, 0.5).boxed()
                        }
                    };
                    sc.play(later()); // from 0.51
                    let start = sc.time();
                    let sim = sc.simulate(ball, |v, _, dt| {
                        v.shift(RIGHT * dt);
                    });
                    sc.play(later());
                    sc.wait(3.0 - (sc.time() - start));
                    sc.stop_simulation(sim);
                    sc.play(later());
                };
                let [tl, without] = both(f, make, d);
                let case = format!("{name}, {follows}, {lagged}");
                let up = if follows { UP * 2.0 } else { ORIGIN };
                let at = |x: f32| (thing().center() + up + RIGHT * x).truncate();
                let sim = 0.51 + d;
                for (start, x) in [(0.51, 0.0), (sim + 0.51, 0.51), (sim + 3.51, 3.0)] {
                    let got = middle_of_added(&tl, &without, start + d * HALF, &case);
                    if name != "passing" {
                        let off = got - at(x);
                        assert!(off.length() < 2e-3, "{case} at {start}: {got}, {}", at(x));
                    }
                }
            }
        }
    }
}

/// One that is hidden is highlighted where it would be seen.
#[test]
fn on_an_item_that_is_gone() {
    for (name, d, make) in ALL {
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(thing());
                let to = Square::new(0.5).shift(DOWN * 3.0);
                sc.play((
                    ReplacementTransform::new(h, to),
                    Succession::new(vec![Wait(1.2).boxed(), make(h.into_target())]),
                ));
                sc.play(make(h.into_target()));
            },
            make,
            d,
        );
        for start in [1.2, 1.2 + d] {
            let got = middle_of_added(&tl, &without, start + d * HALF, name);
            if name != "passing" {
                near(got, thing().center().truncate());
            }
        }
    }
}

/// An error in what is highlighted is that of the frames where the ornament is, as with a
/// trace.
#[test]
fn a_cycle_is_an_error() {
    let run = |f: &dyn Fn(&mut Scene, Handle<VItem>)| {
        let mut sc = scene();
        // hidden, so that only what reads them finds the cycle
        let [a, b] = [0, 1].map(|_| sc.add_hidden(Square::new(1.0).build()));
        sc.always(a, move |_, cx| drop(cx.get(b)));
        sc.always(b, move |_, cx| drop(cx.get(a)));
        sc.wait(1.0);
        f(&mut sc, a);
        sc.wait(1.0);
        sc.finish()
    };
    let trace = run(&|sc, h| {
        sc.add(h.trace());
    });
    let Err(want @ EvalError::Cycle { .. }) = trace.frame_at(1.5) else {
        panic!("a trace of a cycle has no error");
    };
    for (name, d, make) in ALL {
        let tl = run(&|sc, h| sc.play(make(h.into_target())));
        assert_eq!(tl.frame_at(1.0 + d * HALF), Err(want.clone()), "{name}");
        assert!(tl.frame_at(0.5).is_ok() && tl.frame_at(1.5 + d).is_ok());
    }
}

/// What a highlight reads does not change a trace.
#[test]
fn traces_are_the_same_with_highlights() {
    let run = |highlights: bool| {
        let mut sc = scene();
        let h = sc.add(Dot::new(ORIGIN));
        sc.simulate(h, |v, cx, dt| {
            v.shift(Vec3::new(1.0, cx.t().cos(), 0.0) * dt);
        });
        sc.wait(0.5);
        let trail = sc.add(h.trace());
        let turn = || -> Boxed {
            match highlights {
                true => Circumscribe::new(h).boxed(),
                false => Wait(1.0).boxed(),
            }
        };
        sc.play(Succession::new(vec![Wait(0.703).boxed(), turn()]));
        let tl = sc.finish();
        let points = tl.eval_item(trail, tl.duration()).unwrap().points;
        points.chunks(4).map(|c| c[0]).collect::<Vec<_>>()
    };
    let (with, without) = (run(true), run(false));
    assert!(without.len() > 60);
    for p in &without {
        assert!(with.iter().any(|q| q.distance(*p) < 1e-5), "{p}");
    }
}

/// The ornament surrounds the part and not the rest.
#[test]
fn on_a_part() {
    for (name, d, make) in ALL {
        type Pick = fn(Handle<VItem>) -> Target<VItem>;
        let cases: [(Pick, Vec3); 2] = [
            (|h| h.part(&[1]), UP + RIGHT),
            (|h| h.parts(&[&[1], &[2]]), UP + RIGHT * 2.0),
        ];
        for (i, (pick, want)) in cases.into_iter().enumerate() {
            let [tl, without] = both(
                |sc, make| {
                    let mut v = thing();
                    v.add(Circle::new(0.4).shift(UP + RIGHT * 3.0));
                    let h = sc.add(v);
                    sc.play(make(pick(h)));
                },
                make,
                d,
            );
            let more = added(&tl, &without, d * HALF, name);
            let points = outline(&more, &Camera::default());
            if name == "passing" {
                assert_eq!(more.len(), i + 1);
                assert!(points.iter().all(|p| p.x > 0.5));
            } else {
                near(middle(&points), want.truncate());
            }
        }
    }
}

/// With the camera anywhere they are where the item is seen, with the size it is seen with.
#[test]
fn on_fixed_and_facing_items() {
    let place: [fn(VItem) -> VItem; 2] = [VItem::fixed, VItem::facing];
    for (i, place) in place.into_iter().enumerate() {
        for (name, d, make) in ALL {
            let frame = |view: fn(&mut Camera), moves: bool| {
                let [tl, without] = both(
                    |sc, make| {
                        let h = sc.add(place(thing()));
                        sc.set(sc.camera(), view);
                        if moves {
                            let cam = sc.camera().anim().orbit(1.0, 0.3).zoom(1.5);
                            sc.play((make(h.into_target()), cam.duration(d)));
                        } else {
                            sc.play(make(h.into_target()));
                        }
                    },
                    make,
                    d,
                );
                let cam = tl.frame_at(d * HALF).unwrap().camera;
                let more = added(&tl, &without, d * HALF, name);
                let own = outline(&drawn(&without, d * HALF), &cam);
                assert!(more.iter().all(|v| v.placement == thing_placement(place)));
                let more = outline(&more, &cam);
                (more, middle(&own))
            };
            let (front, at) = frame(|_| {}, false);
            for (view, moves) in [(aim as fn(&mut Camera), false), (aim, true), (|_| {}, true)] {
                let (now, now_at) = frame(view, moves);
                // the size of the disc depends on where the item is in the frame
                if name == "focus" {
                    near(middle(&now), now_at);
                    continue;
                }
                assert_eq!(now.len(), front.len(), "{name}, {i}");
                for (p, q) in now.iter().zip(&front) {
                    near(*p - now_at, *q - at);
                }
            }
        }
    }
}

fn thing_placement(place: fn(VItem) -> VItem) -> Option<Placement> {
    place(thing()).placement
}

/// Children that are placed on their own, inside of something in the scene.
#[test]
fn on_a_part_with_the_placement_of_its_group() {
    for (name, d, make) in ALL {
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(vgroup![Square::new(1.0), vgroup![thing()].fixed()]);
                sc.set(sc.camera(), aim);
                sc.play(make(h.part(&[1, 0, 0])));
            },
            make,
            d,
        );
        let cam = tl.frame_at(0.0).unwrap().camera;
        let more = added(&tl, &without, d * HALF, name);
        assert!(!more.is_empty());
        assert!(more.iter().all(|v| v.placement == Some(Placement::Screen)));
        if name != "passing" {
            near(middle(&outline(&more, &cam)), (UP + LEFT).truncate());
        }
    }
}

#[test]
fn on_an_item_with_updaters_and_links() {
    for (name, d, make) in ALL {
        for first in [true, false] {
            // pinned to axes that change, before or at the same time, and moved by an updater
            let [tl, without] = both(
                |sc, make| {
                    let axes = sc.add(Axes::new());
                    let h = sc.add(Square::new(0.6).build().pin(axes.at(2.0, 1.0)));
                    sc.always(h, |v, _| {
                        v.shift(UP * 0.5);
                    });
                    let grow = || axes.anim().x_range(0.0..=4.0, 1.0).rate(linear);
                    if first {
                        let steps = vec![grow().boxed(), make(h.into_target())];
                        sc.play(Succession::new(steps));
                    } else {
                        sc.play((grow(), make(h.into_target())));
                    }
                },
                make,
                d,
            );
            let start = if first { 1.0 } else { 0.0 };
            let t = start + d * HALF;
            let more = outline(&added(&tl, &without, t, name), &Camera::default());
            assert!(!more.is_empty());
            let is_square = |v: &&VItem| (v.width() - 0.6).abs() < 1e-4;
            let own = drawn(&without, start);
            let own = own.iter().rfind(is_square).unwrap().center();
            near(
                own.truncate(),
                Vec2::new(if first { 0.0 } else { 2.0 }, 1.5),
            );
            if name == "passing" {
                let off = more
                    .iter()
                    .map(|p| (*p - own.truncate()).abs().max_element());
                assert!(
                    off.into_iter().all(|off| (off - 0.3).abs() < 1e-3),
                    "{name}"
                );
            } else {
                near(middle(&more), own.truncate());
            }
        }
    }
}

#[test]
fn on_an_empty_item() {
    let mut broken = Square::new(1.0).build();
    broken.points[2].x = f32::NAN;
    let nothing = [
        VItem::empty(),
        vgroup![VItem::empty(), vgroup![]],
        Dots::new(Vec::<Vec3>::new()).build(),
        Dots::new([Vec3::NAN]).build(),
        VItem::empty().fixed(),
        VItem::empty().facing(),
    ];
    for (name, d, make) in ALL {
        for v in &nothing {
            let [tl, without] = both(
                |sc, make| {
                    let h = sc.add(v.clone());
                    sc.play(make(h.into_target()));
                },
                make,
                d,
            );
            for i in 0..=10 {
                assert!(added(&tl, &without, d * i as f32 / 10.0, name).is_empty());
            }
        }
        // only the point that is finite counts
        let [tl, without] = both(
            |sc, make| {
                let h = sc.add(vgroup![Dots::new([Vec3::INFINITY, UP])]);
                sc.play(make(h.into_target()));
            },
            make,
            d,
        );
        let more = drawn(&tl, d * HALF).len() - drawn(&without, d * HALF).len();
        assert_eq!(more, usize::from(name != "passing"), "{name}");
        // and nothing else is drawn that is not
        for v in [broken.clone(), vgroup![broken.clone(), Square::new(1.0)]] {
            let mut sc = scene();
            let h = sc.add(v);
            sc.play(make(h.into_target()));
            let tl = sc.finish();
            for i in 0..=10 {
                let items = drawn(&tl, d * i as f32 / 10.0).into_iter();
                for v in items.filter(|v| v.stroke.paint != WHITE.into()) {
                    assert!(v.points.iter().all(|p| p.is_finite()), "{name}");
                }
            }
        }
    }
}

/// One point, a line, and an item that is behind the camera.
#[test]
fn on_degenerate_items() {
    let line = |a: Vec3, b: Vec3| Line::new(a, b).build();
    let items = [
        line(UP, UP),
        line(LEFT, RIGHT),
        line(DOWN, UP),
        line(IN, OUT),
        line(ORIGIN, Vec3::new(1.0, 2.0, 3.0)),
        Dots::new([UP]).build(),
        line(OUT * 1e3, OUT * 1e3 + RIGHT),
        Square::new(1e4).build(),
        Square::new(1e-5).build(),
    ];
    for (name, d, make) in ALL {
        for (i, v) in items.iter().enumerate() {
            for view in [|_: &mut Camera| {}, aim] {
                let mut sc = scene();
                let h = sc.add(v.clone());
                sc.set(sc.camera(), view);
                sc.play(make(h.into_target()).boxed());
                let tl = sc.finish();
                for k in 0..=10 {
                    for v in drawn(&tl, d * k as f32 / 10.0) {
                        assert!(v.points.iter().all(|p| p.is_finite()), "{name}, {i}");
                    }
                }
            }
        }
    }
}

/// The layer of an ornament is over all those of the item, also when it is nested.
#[test]
fn ornaments_are_over_the_item() {
    for (name, d, make) in ALL {
        for (own, inner) in [(0, 0), (3, 0), (0, 7), (-5, -2), (i32::MAX, 0)] {
            let mut sc = scene();
            let mut v = thing();
            v.z_index = own;
            for c in &mut v.children {
                c.z_index = inner;
            }
            let h = sc.add(v);
            let mut near = Square::new(3.0).build();
            near.root_mut().shift(OUT * 3.0);
            sc.add(near);
            sc.play(make(h.into_target()));
            let tl = sc.finish();
            let items = drawn(&tl, d * HALF);
            let last = items.iter().rposition(|v| v.z_index == inner).unwrap();
            let top = items.last().unwrap();
            assert!(last < items.len() - 1, "{name}: {own}, {inner}");
            assert!(top.z_index > inner && top.z_index >= own, "{name}");
            if name == "focus" {
                assert_eq!(top.z_index, i32::MAX);
            }
        }
    }
}

// ---- Flash and FocusOn ----

/// The rays go around what is seen of the item, near it, and have the same length.
fn assert_rays(tl: &Timeline, t: f32, case: &str) {
    let cam = tl.frame_at(t).unwrap().camera;
    let items = drawn(tl, t);
    let (rays, own): (Vec<_>, Vec<_>) = items.iter().partition(|v| v.stroke.paint == YELLOW.into());
    assert_eq!(rays.len(), 1, "{case}");
    let own = outline(own, &cam);
    let (lo, hi) = bounds(&own);
    let (center, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
    let rays = rays[0];
    assert_eq!(rays.points.len(), 4 * 12);
    let starts: Vec<Vec2> = rays
        .points
        .chunks_exact(4)
        .map(|c| seen(rays, c[0], &cam))
        .collect();
    let ends: Vec<Vec2> = rays
        .points
        .chunks_exact(4)
        .map(|c| seen(rays, c[3], &cam))
        .collect();
    near(middle(&starts), center);
    // the circle or the ellipse of the starts contains the item, without being far
    let radii = (bounds(&starts).1 - bounds(&starts).0) / 2.0;
    assert!(
        (radii - half).min_element() > 0.05,
        "{case}: {radii}, {half}"
    );
    let room = half * 0.5 + 0.25;
    assert!(
        (radii - half - room).max_element() < 0.0,
        "{case}: {radii}, {half}"
    );
    for p in &own {
        assert!(((*p - center) / radii).length() < 1.0, "{case}: {p}");
    }
    for (a, b) in starts.iter().zip(&ends) {
        assert!((a.distance(*b) - 0.25).abs() < 1e-3, "{case}");
        assert!(b.distance(center) > a.distance(center));
    }
}

type View = fn(&mut Camera);

const VIEWS: [(&str, View); 6] = [
    ("front", |_| {}),
    ("near", |c| (c.focus, c.height) = (UP + LEFT * 0.5, 0.8)),
    ("far", |c| c.height = 80.0),
    ("tilted", |c| (c.theta, c.phi) = (0.5, 1.2)),
    ("perspective", aim),
    ("near and tilted", |c| {
        aim(c);
        (c.focus, c.height) = (UP + LEFT * 0.5, 2.0);
    }),
];

#[test]
fn flash_surrounds_a_zoomed_item() {
    let items = [
        thing(),
        Dot::new(UP + LEFT * 0.4).build(),
        Rectangle::new(6.0, 0.4).build(),
        Sphere::new(0.7).build(),
        Line::new(LEFT, RIGHT).build(),
    ];
    for (case, view) in VIEWS {
        for (i, v) in items.iter().enumerate() {
            let mut sc = scene();
            let h = sc.add(v.clone());
            sc.set(sc.camera(), view);
            sc.play(Flash::new(h).rate(linear));
            assert_rays(&sc.finish(), 0.5, &format!("{case}, {i}"));
        }
    }
}

/// They are drawn outwards and then erased from their start.
#[test]
fn flash_comes_out_and_goes_away() {
    let mut sc = scene();
    let dot = sc.add_hidden(Dot::new(ORIGIN));
    sc.play(Flash::new(dot).rate(linear).lines(4).length(1.0).color(RED));
    let tl = sc.finish();
    let first = |t: f32| {
        let rays = drawn(&tl, t).remove(0);
        assert_eq!(rays.stroke.paint, RED.into());
        assert_eq!(rays.points.len(), 16);
        (rays.points[0].x, rays.points[3].x)
    };
    let (start, _) = first(0.1);
    for (t, from, to) in [(0.25, 0.0, 0.5), (0.5, 0.0, 1.0), (0.75, 0.5, 1.0)] {
        let (a, b) = first(t);
        assert!((a - start - from).abs() < 1e-4 && (b - start - to).abs() < 1e-4);
    }
}

/// Where the discs of a focus are seen: the center and the radius of each instant.
fn discs(tl: &Timeline, ts: &[f32]) -> Vec<(Vec2, f32)> {
    let disc = |t: &f32| {
        let frame = tl.frame_at(*t).unwrap();
        let disc = frame.items.last().unwrap();
        assert_eq!(disc.z_index, i32::MAX);
        let points = outline([disc], &frame.camera);
        let (lo, hi) = bounds(&points);
        let (center, radius) = ((lo + hi) / 2.0, (hi.x - lo.x) / 2.0);
        for p in points {
            assert!((p.distance(center) - radius).abs() < 1e-2 * radius + 1e-4);
        }
        (center, radius)
    };
    ts.iter().map(disc).collect()
}

/// It is a circle on the screen that covers it at the start and surrounds the item at the end.
#[test]
fn focus_on_with_a_tilted_camera() {
    let away = Square::new(0.2).shift(RIGHT * 30.0 + UP * 9.0);
    let items = [
        thing(),
        Dot::new(LEFT).build(),
        Sphere::new(0.7).build(),
        away,
    ];
    for (width, height) in [(1920, 1080), (400, 1600), (2000, 300)] {
        for (case, view) in VIEWS {
            for (i, v) in items.iter().enumerate() {
                let mut sc = Scene::new(SceneConfig {
                    width,
                    height,
                    ..SceneConfig::default()
                });
                let h = sc.add(v.clone());
                sc.set(sc.camera(), view);
                let cam = *sc.get(sc.camera());
                if cam.project(v.center()).is_none() {
                    continue; // behind the camera
                }
                sc.play(FocusOn::new(h));
                let tl = sc.finish();
                let case = format!("{case}, {i}, {width}x{height}");
                let discs = discs(&tl, &[0.01, 0.4, 1.0, 1.999]);
                let corner = Vec2::new(4.0 * width as f32 / height as f32, 4.0);
                for (center, radius) in &discs[..2] {
                    let farthest = (center.abs() + corner).length();
                    assert!(*radius > farthest, "{case}: {radius}, {farthest}");
                }
                // one that is larger than the screen is surrounded from the start
                let closes = discs[3].1 < corner.length();
                let is_less = |d: &[(Vec2, f32)]| d[1].1 < d[0].1 || !closes && d[1].1 == d[0].1;
                assert!(discs.windows(2).all(is_less), "{case}");
                let (center, radius) = discs[3];
                let own = outline(&drawn(&tl, 0.0), &cam);
                let far = own.iter().map(|p| p.distance(center)).fold(0.0, f32::max);
                assert!(
                    far < radius && radius < far * 1.01 + 0.11,
                    "{case}: {far}, {radius}"
                );
            }
        }
    }
}

#[test]
fn focus_appears_and_goes_away() {
    let mut sc = scene();
    let h = sc.add_hidden(thing());
    sc.play(FocusOn::new(h).rate(linear).color(RED).opacity(0.5));
    let tl = sc.finish();
    let opacity = |t: f32| {
        let disc = drawn(&tl, t).pop().unwrap();
        assert_eq!(disc.fill.paint, RED.into());
        assert!(!disc.has_stroke());
        disc.fill.opacity
    };
    for (t, want) in [(0.2, 0.25), (0.4, 0.5), (1.0, 0.5), (1.6, 0.5), (1.8, 0.25)] {
        assert!((opacity(t) - want).abs() < 1e-3, "{t}");
    }
}

/// A place is where it is when the animation starts, wherever it is written in the `play`.
#[test]
fn at_a_place() {
    type At = fn(CoordPoint) -> Boxed;
    let make: [(f32, At); 3] = [
        (1.0, |p| Flash::at(p).rate(linear).boxed()),
        (3.0, |p| Broadcast::at(p).rate(linear).boxed()),
        (2.0, |p| FocusOn::at(p).rate(linear).boxed()),
    ];
    let middle_of = |tl: &Timeline, t: f32| {
        let frame = tl.frame_at(t).unwrap();
        let top = frame.items.last().unwrap();
        assert_eq!(top.z_index, i32::MAX);
        (middle(&outline([top], &frame.camera)), top.placement)
    };
    for (d, at) in make {
        for order in 0..3 {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let grow = axes.anim().x_range(0.0..=6.0, 1.0).boxed();
            let at = at(axes.at(2.0, 1.0));
            let (steps, start) = match order {
                0 => (vec![grow, at], 0.0),
                1 => (vec![at, grow], 0.0),
                _ => (vec![Succession::new(vec![grow, at]).boxed()], 1.0),
            };
            let before = sc.get(axes).c2p(2.0, 1.0);
            sc.play(steps);
            let after = sc.get(axes).c2p(2.0, 1.0);
            assert!((after - before).length() > 0.5);
            let (got, placement) = middle_of(&sc.finish(), start + d / 2.0);
            near(got, if start == 0.0 { before } else { after }.truncate());
            assert_eq!(placement, Some(Placement::Facing));
        }
        // of axes that are fixed on the screen
        let mut sc = scene();
        let axes = sc.add(Axes::new().fixed());
        sc.set(sc.camera(), aim);
        sc.play(at(axes.at(2.0, 1.0)));
        let (got, placement) = middle_of(&sc.finish(), d / 2.0);
        near(got, Vec2::new(2.0, 1.0));
        assert_eq!(placement, Some(Placement::Screen));
    }
    // of the scene, and of nowhere
    let mut sc = scene();
    sc.set(sc.camera(), aim);
    let want = sc.get(sc.camera()).project(RIGHT).unwrap().truncate();
    sc.play((Flash::at(RIGHT), FocusOn::at(RIGHT)));
    sc.play((Flash::at(Vec3::NAN), FocusOn::at(Vec3::INFINITY)));
    let tl = sc.finish();
    near(middle_of(&tl, 0.4).0, want);
    let (center, radius) = discs(&tl, &[1.999])[0];
    near(center, want);
    assert!(radius < 0.01);
    assert!(drawn(&tl, 2.5).is_empty());
}

// ---- Circumscribe ----

/// The rectangle, or the circle, at the instant when it is whole.
fn ring(
    v: &VItem,
    view: View,
    f: fn(Circumscribe<VItem>) -> Circumscribe<VItem>,
) -> (VItem, Camera) {
    let mut sc = scene();
    let h = sc.add_hidden(v.clone());
    sc.set(sc.camera(), view);
    sc.play(f(Circumscribe::new(h).rate(linear)));
    let cam = *sc.get(sc.camera());
    let mut items = drawn(&sc.finish(), 0.5);
    assert_eq!(items.len(), 1);
    (items.remove(0), cam)
}

/// Whether `p` is inside of the convex outline `ring`.
fn is_inside(p: Vec2, ring: &[Vec2]) -> bool {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1));
    let turns = sides.map(|(a, b)| (*b - *a).perp_dot(p - *a));
    let (lo, hi) = turns.fold((0.0f32, 0.0f32), |(lo, hi), t| (lo.min(t), hi.max(t)));
    lo > -1e-4 || hi < 1e-4
}

#[test]
fn circumscribe_contains_the_item() {
    let turned = |angle: f32, axis: Vec3| {
        let mut v = thing();
        v.root_mut().rotate_axis(angle, axis, UP);
        v
    };
    let items = [
        thing(),
        turned(0.7, OUT),
        turned(PI / 2.0, RIGHT),
        turned(-PI / 2.0, UP),
        turned(1.0, Vec3::new(1.0, 2.0, 0.5).normalize()),
        Sphere::new(0.7).build(),
        Axes::new().root().clone(),
        vgroup![Square::new(1.0), Circle::new(0.2).shift(RIGHT).facing()],
        vgroup![
            Circle::new(0.3).facing(),
            Circle::new(0.2).shift(RIGHT).facing()
        ],
        Line::new(ORIGIN, OUT + RIGHT).build(),
        Line::new(LEFT, RIGHT).build(),
        thing().fixed(),
        thing().facing(),
    ];
    let shapes: [fn(Circumscribe<VItem>) -> Circumscribe<VItem>; 2] = [|c| c, |c| c.circle()];
    for (case, view) in VIEWS {
        for (i, v) in items.iter().enumerate() {
            for (k, shape) in shapes.into_iter().enumerate() {
                let case = format!("{case}, {i}, {k}");
                // a line that is only seen in part has no whole outline to look at
                if case.contains("near") && (i == 6 || i == 9) {
                    continue;
                }
                let (line, cam) = ring(v, view, shape);
                let line = outline([&line], &cam);
                let mut out = RenderList::default();
                out.push(v);
                for p in outline(out.items(), &cam) {
                    assert!(is_inside(p, &line), "{case}: {p}");
                }
            }
        }
    }
}

/// On the plane of what is flat, whatever the camera, with the same gap on each side.
#[test]
fn circumscribe_lies_on_the_plane_of_the_item() {
    let flat = Rectangle::new(3.0, 1.0).shift(UP + OUT * 2.0);
    for (case, view) in VIEWS {
        let (line, _) = ring(&flat, view, |c| c.buff(0.5));
        assert_eq!(line.placement, Some(Placement::World), "{case}");
        let (lo, hi) = line.bounding_box().unwrap();
        assert!(
            (lo - Vec3::new(-2.0, 0.0, 2.0)).length() < 1e-4,
            "{case}: {lo}"
        );
        assert!(
            (hi - Vec3::new(2.0, 2.0, 2.0)).length() < 1e-4,
            "{case}: {hi}"
        );
    }
    // turned with it
    for (angle, axis) in [
        (PI / 2.0, RIGHT),
        (PI / 2.0, UP),
        (-PI / 2.0, UP),
        (0.8, UR.normalize()),
        (-1.4, RIGHT),
    ] {
        let (mut v, mut want) = (flat.clone(), Rectangle::new(3.2, 1.2).build());
        want.root_mut().shift(UP + OUT * 2.0);
        v.root_mut().rotate_axis(angle, axis, RIGHT * 3.0);
        want.root_mut().rotate_axis(angle, axis, RIGHT * 3.0);
        let (line, _) = ring(&v, aim, |c| c);
        let corners = |v: &VItem| v.points.iter().step_by(4).copied().collect::<Vec<_>>();
        for p in corners(&want) {
            let off = corners(&line).into_iter().map(|q| p.distance(q));
            let off = off.fold(f32::INFINITY, f32::min);
            assert!(off < 1e-3, "{angle} around {axis}: {off}");
        }
    }
    // what is not flat is seen from the front
    let (line, _) = ring(&Sphere::new(1.0).build(), aim, |c| c);
    assert_eq!(line.placement, Some(Placement::Facing));
}

/// The corners of a rectangle, from where it is drawn and in that direction.
fn corners(v: &VItem) -> Vec<Vec3> {
    v.points.iter().step_by(4).copied().collect()
}

/// `v` stood up and then turned about the vertical.
fn on_wall(v: impl IntoItem<Item = VItem>, degrees: f32) -> VItem {
    let mut v = v.into_item();
    v.root_mut().rotate_axis(PI / 2.0, RIGHT, ORIGIN);
    v.root_mut().rotate_about(degrees * DEGREES, ORIGIN);
    v
}

#[test]
fn circumscribe_on_a_wall() {
    let rect = || Rectangle::new(4.0, 1.0).build();
    for degrees in [0.0, 30.0, 45.0, 90.0, 200.0, 135.0, -45.0, 300.0] {
        let v = on_wall(rect(), degrees);
        let (line, _) = ring(&v, aim, |c| c);
        assert_eq!(line.placement, Some(Placement::World));
        let want = on_wall(Rectangle::new(4.2, 1.2).build(), degrees);
        for p in corners(&line) {
            let off = corners(&want).into_iter().map(|q| p.distance(q));
            let off = off.fold(f32::INFINITY, f32::min);
            assert!(off < 1e-3, "{degrees}: {p}, {off}");
        }
    }
    // on a ramp that is turned too, and tilted about a diagonal
    let mut ramp = rect();
    ramp.root_mut().rotate_axis(0.5, RIGHT, ORIGIN);
    ramp.root_mut().rotate_about(0.7, ORIGIN);
    let mut tilted = rect();
    tilted.root_mut().rotate_axis(1.1, UR.normalize(), ORIGIN);
    for (i, v) in [ramp, tilted].iter().enumerate() {
        let (line, _) = ring(v, aim, |c| c);
        let c = corners(&line);
        let sides = [c[0].distance(c[1]), c[1].distance(c[2])];
        let (long, short) = (sides[0].max(sides[1]), sides[0].min(sides[1]));
        assert!(
            (long - 4.2).abs() < 1e-3 && (short - 1.2).abs() < 1e-3,
            "{i}: {sides:?}"
        );
    }
    // on what is almost flat it is as on XY, although a level one would be smaller
    let mut almost = rect();
    almost.root_mut().rotate_about(0.5, ORIGIN);
    let (flat, _) = ring(&almost, aim, |c| c);
    // about its long side
    almost
        .root_mut()
        .rotate_axis(0.02, Vec3::new(0.5f32.cos(), 0.5f32.sin(), 0.0), ORIGIN);
    let (line, _) = ring(&almost, aim, |c| c);
    for (p, q) in corners(&flat).into_iter().zip(corners(&line)) {
        assert!(p.distance(q) < 0.1, "{p}, {q}");
    }
    // a circle has a side along the floor on a wall
    for degrees in [0.0, 30.0, 45.0, 90.0, 200.0] {
        let (line, _) = ring(&on_wall(Circle::new(1.0).build(), degrees), aim, |c| c);
        let c = corners(&line);
        for (a, b) in c.iter().zip(&c[1..]) {
            let way = (*b - *a).abs();
            assert!((way.length() - 2.2).abs() < 1e-3, "{degrees}");
            assert!(
                way.z < 1e-3 || (way.z - 2.2).abs() < 1e-3,
                "{degrees}: {way}"
            );
        }
    }
}

/// Neither the first corner nor the direction depend on how something is rounded.
#[test]
fn circumscribe_starts_in_the_same_corner() {
    let shapes = [Rectangle::new(4.0, 1.0).build(), Circle::new(1.0).build()];
    for (i, shape) in shapes.iter().enumerate() {
        for degrees in [
            0.0, 30.0, 45.0, 60.0, 90.0, 135.0, 180.0, 200.0, 270.0, 315.0,
        ] {
            let ring_at = |turn: f32, lean: f32| {
                let mut v = shape.clone();
                v.root_mut().rotate_axis(PI / 2.0 + lean, RIGHT, ORIGIN);
                v.root_mut()
                    .rotate_about((degrees + turn) * DEGREES, ORIGIN);
                corners(&ring(&v, aim, |c| c).0)
            };
            let want = ring_at(0.0, 0.0);
            for (turn, lean) in [
                (0.01, 0.0),
                (-0.01, 0.0),
                (0.0, 1e-4),
                (0.0, -1e-4),
                (0.02, 1e-6),
                (-0.02, -1e-6),
            ] {
                for (p, q) in ring_at(turn, lean).iter().zip(&want) {
                    assert!(
                        p.distance(*q) < 1e-2,
                        "{i}, {degrees}, {turn}, {lean}: {p}, {q}"
                    );
                }
            }
        }
    }
    // something written on a wall that is seen from the front is as on XY
    let (flat, _) = ring(&shapes[0], |_| {}, |c| c);
    let (wall, _) = ring(&on_wall(shapes[0].clone(), 0.0), aim, |c| c);
    for (p, q) in corners(&flat).into_iter().zip(corners(&wall)) {
        assert!((Vec3::new(p.x, 0.0, p.y) - q).length() < 1e-3, "{p}, {q}");
    }
}

#[test]
fn circumscribe_is_drawn_and_then_erased() {
    let mut sc = scene();
    let h = sc.add_hidden(Square::new(1.8));
    sc.play(Circumscribe::new(h).rate(linear).color(RED));
    sc.play(Circumscribe::new(h).rate(linear).circle().buff(0.0));
    let tl = sc.finish();
    let at = |t: f32| drawn(&tl, t).remove(0);
    let whole = at(0.5);
    assert_eq!(whole.stroke.paint, RED.into());
    assert!((whole.width() - 2.0).abs() < 1e-4);
    assert_eq!(whole.points.len(), 16);
    assert_eq!(at(0.25).points, whole.points[..8]);
    assert_eq!(at(0.75).points, whole.points[8..]);
    assert!((at(1.5).width() - 1.8 * 2f32.sqrt()).abs() < 1e-3);
}

// ---- ShowPassingFlash ----

#[test]
fn passing_flash_goes_along_the_outline() {
    // only filled, with only a stroke, and with nothing
    let line = |v: VItem| {
        let mut v = v;
        v.root_mut().stroke(TRANSPARENT, 0.0);
        v
    };
    for v in [
        line(Square::new(2.0).fill(BLUE, 1.0).build()),
        Square::new(2.0).stroke(RED, 1.0).build(),
        line(Square::new(2.0).build()),
    ] {
        let mut sc = scene();
        let h = sc.add_hidden(v.clone());
        let flash = ShowPassingFlash::new(h).rate(linear);
        sc.play(flash.time_width(0.5).stroke_width(9.0).color(GREEN));
        let tl = sc.finish();
        let at = |t: f32| drawn(&tl, t).remove(0);
        // it is at 1.5 t, and half of the outline long
        assert_eq!(at(0.5).stroke, Stroke::new(GREEN, 9.0));
        assert!(!at(0.5).has_fill());
        assert_eq!(at(1.0 / 6.0).points.len(), 4);
        let (a, b) = (at(0.5).points, v.point_from_proportion(0.25));
        assert!((a[0] - b).length() < 1e-4);
        assert!((*a.last().unwrap() - v.point_from_proportion(0.75)).length() < 1e-4);
        let last = at(5.0 / 6.0).points;
        assert!((last[0] - v.point_from_proportion(0.75)).length() < 1e-4);
        assert!((*last.last().unwrap() - v.point_from_proportion(1.0)).length() < 1e-4);
    }
}

/// Each member has its own, all at the same time.
#[test]
fn passing_flash_of_a_group() {
    let v = vgroup![
        Line::new(ORIGIN, RIGHT),
        Line::new(UP, UP + RIGHT * 5.0),
        vgroup![Annulus::new(1.0, 2.0)],
        Dots::new([UP]),
        Sphere::new(1.0),
    ];
    let mut sc = scene();
    let h = sc.add_hidden(v.clone());
    sc.play(ShowPassingFlash::new(h).rate(linear).time_width(1.0));
    let items = drawn(&sc.finish(), 0.25);
    assert_eq!(items.len(), 3);
    for (item, length) in items.iter().zip([0.5, 2.5]) {
        assert!((item.width() - length).abs() < 1e-4);
    }
    assert_eq!(
        items[2].points.len() * 2,
        v.children[2].children[0].points.len()
    );
}

// ---- Values that make no sense ----

#[test]
fn senseless_values_panic() {
    fn check(make: impl FnOnce() + std::panic::UnwindSafe, what: &str) {
        let error = std::panic::catch_unwind(make).expect_err(what);
        let text = match error.downcast_ref::<String>() {
            Some(text) => text.as_str(),
            None => error.downcast_ref::<&str>().unwrap(),
        };
        assert!(
            text.starts_with("fernim: ") && text.contains(what),
            "{text}"
        );
    }
    check(|| drop(Flash::at(UP).lines(0)), "lines");
    for x in [-0.1, f32::NAN, f32::INFINITY] {
        check(move || drop(Flash::at(UP).length(x)), "length");
        check(move || drop(FocusOn::at(UP).opacity(x)), "opacity");
        check(move || drop(Circumscribe::new(thing()).buff(x)), "buff");
        check(
            move || drop(ShowPassingFlash::new(thing()).stroke_width(x)),
            "stroke_width",
        );
        check(
            move || drop(ShowPassingFlash::new(thing()).time_width(x)),
            "time_width",
        );
    }
    check(|| drop(FocusOn::at(UP).opacity(1.1)), "opacity");
    for x in [0.0, 1.1] {
        check(
            move || drop(ShowPassingFlash::new(thing()).time_width(x)),
            "time_width",
        );
    }
    // these do, and draw nothing
    let mut sc = scene();
    sc.play((
        Flash::at(UP).length(0.0),
        FocusOn::at(UP).opacity(0.0),
        ShowPassingFlash::new(thing()).stroke_width(0.0),
    ));
    assert!(drawn(&sc.finish(), 0.5).is_empty());
}

// ---- Recorder::add_hidden ----

/// Adds an item when its turn comes, and shows it from `show` to `hide`.
struct Pop<A: Addable<Item = VItem> + 'static> {
    item: A,
    show: Option<f32>,
    hide: Option<f32>,
}

impl<A: Addable<Item = VItem> + 'static> Animation for Pop<A> {
    fn duration(&self) -> f32 {
        1.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.add_hidden(self.item);
        if let Some(t) = self.show {
            rec.show(h, t);
        }
        if let Some(t) = self.hide {
            rec.hide(h, t);
        }
    }
}

fn pop<A: Addable<Item = VItem> + 'static>(item: A, show: Option<f32>, hide: Option<f32>) -> Boxed {
    Pop { item, show, hide }.boxed()
}

#[test]
fn recorder_add_hidden() {
    let own = |v: &VItem| v.stroke.paint == RED.into();
    let item = || Square::new(1.0).stroke(RED, 4.0).build();
    let count = |tl: &Timeline, t: f32| drawn(tl, t).iter().filter(|v| own(v)).count();
    for (show, hide, seen) in [
        (None, None, [0, 0, 0, 0]),
        (Some(0.0), Some(0.5), [0, 1, 0, 0]),
        (Some(0.5), Some(1.0), [0, 0, 1, 0]),
        (Some(0.5), None, [0, 0, 1, 1]),
    ] {
        let mut sc = scene();
        let a = sc.add(Square::new(2.0));
        let b = sc.add(Circle::new(1.0));
        let before = (sc.get(a).clone(), sc.get(b).clone());
        sc.play(Succession::new(vec![
            a.anim().shift(UP).boxed(),
            pop(item(), show, hide),
            b.anim().shift(UP).boxed(),
        ]));
        let c = sc.add(Square::new(3.0));
        sc.wait(1.0);
        // the handles are still those of the same items, and new ones work
        let moved = |v: &VItem| v.center() - UP;
        assert!((moved(sc.get(a)) - before.0.center()).length() < 1e-4);
        assert!((moved(sc.get(b)) - before.1.center()).length() < 1e-4);
        assert!((sc.get(c).width() - 3.0).abs() < 1e-4);
        let tl = sc.finish();
        let got = [0.9, 1.25, 1.75, 2.5].map(|t| count(&tl, t));
        assert_eq!(got, seen, "{show:?}, {hide:?}");
        let widths = drawn(&tl, 3.5).into_iter().filter(|v| !own(v));
        let widths: Vec<f32> = widths.map(|v| v.width().round()).collect();
        assert_eq!(widths, [2.0, 2.0, 3.0]);
    }
}

/// An item linked to axes that change in the same `play`, before it or meanwhile, is always
/// at its coordinates, and nothing happens to the other items that are linked to them.
#[test]
fn an_animation_can_add_a_linked_item() {
    let run = |adds: bool| {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(2.0, 0.0)));
        let mark = || Square::new(0.3).stroke(RED, 4.0).pin(axes.at(1.0, 0.0));
        let child = |adds: bool| match adds {
            true => pop(mark(), Some(0.0), None),
            false => Wait(1.0).boxed(),
        };
        let grow = |to: f32| axes.anim().x_range(0.0..=to, 1.0).rate(linear).boxed();
        sc.play(Succession::new(vec![
            grow(3.0),
            vec![grow(9.0), child(adds)].boxed(),
            axes.anim().shift(UP).boxed(),
        ]));
        sc.play(axes.anim().shift(UP));
        (sc.finish(), axes, dot)
    };
    let ((tl, axes, dot), (without, _, same)) = (run(true), run(false));
    for i in 0..=80 {
        let t = i as f32 / 20.0;
        assert_eq!(tl.eval_item(dot, t), without.eval_item(same, t), "{t}");
        let items = drawn(&tl, t);
        let mark = items.iter().find(|v| v.stroke.paint == RED.into());
        assert_eq!(mark.is_some(), t >= 1.0, "{t}");
        if let Some(mark) = mark {
            let want = tl.eval_item(axes, t).unwrap().c2p(1.0, 0.0);
            let off = mark.center() - want;
            assert!(off.length() < 1e-3, "{t}: {off}");
        }
    }
}

/// While a `play` is recorded some items are already at its end and others are not. No
/// updater sees them so.
#[test]
fn adding_an_item_runs_no_updaters() {
    let mut sc = scene();
    let [x, y] = [0, 1].map(|_| sc.add(ValueTracker::new(0.0)));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |_, cx| {
        assert_eq!(cx.value(x), cx.value(y));
    });
    sc.play(vec![
        x.anim().value(1.0).boxed(),
        pop(Square::new(1.0).build(), None, None),
        Flash::new(dot).boxed(),
        y.anim().value(1.0).boxed(),
    ]);
    assert!(sc.finish().frame_at(0.5).is_ok());
}

/// An item that plays when it is added cannot be added in the middle of a `play`.
#[test]
#[should_panic(expected = "fernim: an item that an animation adds must not play or wait")]
fn an_item_that_waits_cannot_be_added() {
    struct Slow;
    impl Addable for Slow {
        type Item = VItem;
        fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
            scene.wait(1.0);
            Dot::new(ORIGIN).add_to(scene, visible)
        }
    }
    scene().play(pop(Slow, None, None));
}

/// An item whose `add_to` first does something else to the scene.
struct After<F>(F);

impl<F: FnOnce(&mut Scene)> Addable for After<F> {
    type Item = VItem;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
        (self.0)(scene);
        Dot::new(ORIGIN).add_to(scene, visible)
    }
}

/// The scene can still be used after an item could not be added.
#[test]
fn a_panic_while_adding_an_item_leaves_the_scene_usable() {
    let cases: [fn(&mut Scene); 2] = [|_| panic!("no item"), |sc| sc.wait(1.0)];
    for fails in cases {
        let mut sc = scene();
        let x = sc.add(ValueTracker::new(0.0));
        sc.always(x, |x, _| *x = ValueTracker::new(3.0));
        sc.wait(0.5);
        let play = || {
            sc.play(Succession::new(vec![
                x.anim().value(1.0).boxed(),
                pop(After(fails), None, None),
            ]));
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(play)).expect_err("no panic");
        sc.add(Square::new(1.0));
        assert_eq!(sc.value(x), 3.0);
        assert_eq!(sc.time(), 0.5);
    }
}

/// Neither does it if the item plays something, of no duration, that adds another one.
#[test]
fn adding_an_item_inside_of_another_runs_no_updaters() {
    let mut sc = scene();
    let [x, y] = [0, 1].map(|_| sc.add(ValueTracker::new(0.0)));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.always(dot, move |_, cx| {
        assert_eq!(cx.value(x), cx.value(y));
    });
    struct Now;
    impl Animation for Now {
        fn duration(&self) -> f32 {
            0.0
        }
        fn record(self: Box<Self>, rec: &mut Recorder) {
            rec.add_hidden(Square::new(1.0));
        }
    }
    sc.play(vec![
        x.anim().value(1.0).boxed(),
        pop(After(|sc: &mut Scene| sc.play(Now)), None, None),
        y.anim().value(1.0).boxed(),
    ]);
    assert!(sc.finish().frame_at(0.5).is_ok());
}

// ---- Broadcast ----

#[test]
fn waves_come_out_one_after_another() {
    let mut sc = scene();
    let dot = sc.add_hidden(Dot::new(UP));
    let waves = Broadcast::new(dot).waves(3).radius(1.0).lag_ratio(0.5);
    sc.play(waves.rate(linear).duration(2.0).color(RED));
    let tl = sc.finish();
    // each one lasts 1 s, half a second after the one before
    let radii = |t: f32| -> Vec<f32> {
        let all = drawn(&tl, t);
        for v in &all {
            near(v.center().truncate(), Vec2::new(0.0, 1.0));
            let gone = v.width() / 2.0;
            assert!((v.stroke.paint.color().3 - (1.0 - gone)).abs() < 1e-3);
        }
        all.iter().map(|v| v.width() / 2.0).collect()
    };
    for (t, want) in [
        (0.25, vec![0.25]),
        (0.75, vec![0.75, 0.25]),
        (1.25, vec![0.75, 0.25]),
        (1.75, vec![0.75]),
    ] {
        let got = radii(t);
        assert_eq!(got.len(), want.len(), "{t}: {got:?}");
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() < 1e-3, "{t}: {got:?}");
        }
    }
}
