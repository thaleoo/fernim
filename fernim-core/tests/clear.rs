//! `Clear`: what is in sight fades as it is drawn, and is hidden afterwards.

use fernim_core::anim::Clear;
use fernim_core::item::{Fading, RenderList};
use fernim_core::prelude::*;
use fernim_core::scene::Recorder;
use fernim_core::timeline::Timeline;
use std::sync::Arc as Shared;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// What is drawn at `t`.
#[track_caller]
fn drawn(tl: &Timeline, t: f32) -> Vec<VItem> {
    tl.frame_at(t).unwrap().items
}

/// `items` when `k` of them is left.
fn faded(items: &[VItem], k: f32) -> Vec<VItem> {
    let mut items = items.to_vec();
    items.iter_mut().for_each(|v| {
        v.fade(Fading::Out(k));
    });
    items
}

/// A square that is told apart by its size.
fn square(side: f32) -> VItem {
    Square::new(side).fill(RED, 0.8).build()
}

/// The widths of what is drawn at `t`, in order.
#[track_caller]
fn widths(tl: &Timeline, t: f32) -> Vec<f32> {
    let round = |v: &VItem| (v.width() * 1e3).round() / 1e3;
    drawn(tl, t).iter().map(round).collect()
}

/// How long a trace is, which is made of straight pieces.
fn length(line: &VItem) -> f32 {
    let pieces = line.points.chunks(4);
    pieces.map(|c| c[0].distance(c[3])).sum()
}

/// Something that draws and is not a `Visual`.
#[derive(Clone, Debug, PartialEq)]
struct Pair([VItem; 2]);

impl Item for Pair {
    fn render(&self, out: &mut RenderList) {
        self.0.iter().for_each(|v| out.push(v));
    }
}

/// Shows an item, or hides it, in no time.
struct Put<T: Item>(Handle<T>, bool);

impl<T: Item> Animation for Put<T> {
    fn duration(&self) -> f32 {
        0.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        if self.1 {
            rec.show(self.0, 0.0);
        } else {
            rec.hide(self.0, 0.0);
        }
    }
}

#[test]
fn everything_in_sight_goes() {
    let mut sc = scene();
    let circle = sc.add(Circle::new(1.0).fill(RED, 0.8).backdrop(BLACK, 6.0));
    sc.play(FadeIn::new(Dot::new(ORIGIN)));
    sc.add(Dots::new([UP, DOWN]));
    let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    sc.add(ImageItem::from_pixels(Shared::new(pixels)));
    sc.add(Sphere::new(1.0));
    sc.add(Pair([square(1.0), square(2.0)]));
    sc.add(vgroup![vgroup![square(3.0)]]);
    sc.play(Clear::new().rate(linear));
    assert_eq!(sc.time(), 1.5);
    sc.wait(1.0);
    let tl = sc.finish();
    let before = drawn(&tl, 1.0);
    // the circle has its backdrop apart, and the group has two more
    assert_eq!(before.len(), 2 + 1 + 1 + 1 + 1 + 2 + 3);
    assert_eq!(drawn(&tl, 1.25), faded(&before, 0.5));
    let half = &drawn(&tl, 1.25)[1];
    assert_eq!((half.fill.opacity, half.stroke.paint.color().3), (0.4, 0.5));
    for t in [1.5, 2.0, 2.5] {
        assert!(drawn(&tl, t).is_empty(), "{t}");
    }
    // the state is not dimmed
    let state = tl.eval_item(circle, 1.25).unwrap();
    assert_eq!(state.fill.opacity, 0.8);
    assert!(tl.eval_item(circle, 1.5).is_none());
}

#[test]
fn how_long_and_how() {
    let check = |clear: Clear, duration: f32, rate: fn(f32) -> f32| {
        let mut sc = scene();
        sc.add(square(1.0));
        sc.play(clear);
        assert_eq!(sc.time(), duration);
        let tl = sc.finish();
        let opacity = drawn(&tl, duration / 4.0)[0].fill.opacity;
        assert!((opacity - 0.8 * (1.0 - rate(0.25))).abs() < 1e-5);
    };
    check(Clear::new(), 0.5, smooth);
    check(Clear(), 0.5, smooth);
    check(Clear::default(), 0.5, smooth);
    check(Clear().duration(2.0).rate(linear), 2.0, linear);
}

#[test]
fn what_is_kept_does_not_change() {
    let mut sc = scene();
    let [a, b, _] = [1.0, 2.0, 3.0].map(|side| sc.add(square(side)));
    let g = sc.add(vgroup![square(4.0), square(5.0)]);
    let part = sc.resolve(g.part(&[0]));
    let other = sc.add(vgroup![square(6.0), square(7.0)]);
    sc.add(vgroup![square(8.0)]);
    let clear = Clear::new().keep(a).keep(b).keep(part);
    sc.play(clear.keep(other.part(&[1])));
    sc.wait(0.5);
    let tl = sc.finish();
    let before = drawn(&tl, 0.0);
    assert_eq!(before.len(), 3 + 3 + 3 + 2);
    // a part keeps its whole item
    let kept = [&before[..2], &before[3..9]].concat();
    assert_eq!(drawn(&tl, 0.5), kept);
    assert_eq!(drawn(&tl, 0.25)[..2], kept[..2]);
    assert_eq!(drawn(&tl, 0.25)[3..9], kept[2..]);
}

#[test]
fn what_was_hidden_stays_hidden() {
    let mut sc = scene();
    let hidden = sc.add_hidden(square(1.0));
    let removed = sc.add(square(2.0));
    let redrawn = sc.add_hidden(square(3.0));
    sc.always_redraw(redrawn, |_| square(3.0));
    sc.remove(removed);
    sc.wait(1.0);
    sc.play(Clear::new());
    for h in [hidden, removed, redrawn] {
        sc.set(h, |v| v.stroke.width = 9.0);
    }
    sc.wait(1.0);
    assert_eq!(sc.get(hidden).points, square(1.0).points);
    let tl = sc.finish();
    for t in [0.0, 1.0, 1.25, 1.5, 2.0] {
        assert!(drawn(&tl, t).is_empty(), "{t}");
    }
}

#[test]
fn it_comes_back_as_it_was() {
    let mut sc = scene();
    let c = sc.add(Circle::new(1.0).fill(RED, 0.8));
    let g = sc.add(vgroup![square(1.0), square(2.0)]);
    sc.remove(g.part(&[1]));
    sc.play(c.anim().shift(UP).color(BLUE));
    let (seen, group) = (sc.get(c).clone(), sc.get(g).clone());
    sc.play(Clear::new());
    assert_eq!((sc.get(c), sc.get(g)), (&seen, &group));
    sc.show(c);
    sc.show(g);
    sc.wait(0.5);
    // it goes and comes again
    sc.play(Clear::new());
    sc.play((FadeIn::new(c), FadeIn::new(g)));
    let tl = sc.finish();
    assert_eq!(drawn(&tl, 0.0).len(), 4);
    let before = drawn(&tl, 1.0);
    for t in [1.5, 2.0, 3.5] {
        assert_eq!(drawn(&tl, t), before, "{t}");
    }
    assert_eq!(drawn(&tl, 2.25), faded(&before, 0.5));
    assert!(drawn(&tl, 2.5).iter().all(|v| v.fill.opacity == 0.0));
    // the removed part is still so
    assert_eq!(before[3].fill.opacity, 0.0);
}

#[test]
fn a_simulated_item_fades_where_it_is() {
    let mut sc = scene();
    let planet = sc.add(square(1.0));
    sc.simulate(planet, |v, _, dt| {
        v.shift(RIGHT * dt);
    });
    sc.wait(1.0);
    sc.play(Clear::new().rate(linear));
    sc.wait(0.5);
    // it is not simulated any more, and is as when that began
    sc.play(planet.anim().shift(UP));
    sc.wait(0.5);
    let tl = sc.finish();
    let half = &drawn(&tl, 1.25)[0];
    assert!((half.center() - RIGHT * 1.25).length() < 1e-3);
    assert_eq!(half.fill.opacity, 0.4);
    assert!(drawn(&tl, 1.5).is_empty() && drawn(&tl, 1.9).is_empty());
    let end = &drawn(&tl, 3.5)[0];
    assert!((end.center() - UP).length() < 1e-5);
    assert_eq!(end.fill.opacity, 0.8);
}

#[test]
#[should_panic(expected = "already stopped")]
fn its_simulation_has_stopped() {
    let mut sc = scene();
    let planet = sc.add(square(1.0));
    let sim = sc.simulate(planet, |_, _, _| {});
    sc.play(Clear::new());
    sc.stop_simulation(sim);
}

#[test]
fn a_simulation_that_has_just_begun() {
    let mut sc = scene();
    let planet = sc.add(square(1.0));
    sc.simulate(planet, |v, _, dt| {
        v.shift(RIGHT * dt);
    });
    sc.play(Clear::new().duration(0.0));
    sc.wait(0.5);
    sc.show(planet);
    let sim = sc.simulate(planet, |v, _, dt| {
        v.shift(UP * dt);
    });
    sc.wait(0.5);
    sc.stop_simulation(sim);
    let tl = sc.finish();
    assert!(drawn(&tl, 0.0).is_empty() && drawn(&tl, 0.4).is_empty());
    let end = drawn(&tl, 1.0)[0].center();
    assert!((end - UP * 0.5).length() < 1e-3);
}

#[test]
fn what_is_redrawn_fades_too() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let turned = sc.add(square(1.0));
    sc.always(turned, |v, cx| {
        v.fill.opacity = 1.0;
        v.shift(UP * cx.t());
    });
    let redrawn = sc.add(square(2.0));
    sc.always_redraw(redrawn, move |cx| square(2.0).shift(RIGHT * cx.value(x)));
    let pair = sc.add(Pair([square(1.0), square(2.0)]));
    sc.always_redraw(pair, |_| Pair([square(3.0), square(4.0)]));
    sc.wait(1.0);
    sc.play((Clear::new().rate(linear), x.anim().value(2.0).rate(linear)));
    sc.wait(1.0);
    let tl = sc.finish();
    let half = drawn(&tl, 1.25);
    let opacities: Vec<f32> = half.iter().map(|v| v.fill.opacity).collect();
    assert_eq!(opacities, [0.5, 0.4, 0.4, 0.4]);
    assert!((half[0].center() - UP * 1.25).length() < 1e-5);
    assert!((half[1].center() - RIGHT * 0.5).length() < 1e-5);
    assert_eq!(widths(&tl, 1.25), [1.0, 2.0, 3.0, 4.0]);
    for t in [1.5, 1.75, 2.0, 3.0] {
        assert!(drawn(&tl, t).is_empty(), "{t}");
    }
}

#[test]
fn a_trace_goes_with_its_dot() {
    let mut sc = scene();
    let dot = sc.add(square(1.0));
    // while it is recorded, and in the first frame, it is empty
    let trail = sc.add(dot.trace());
    sc.simulate(dot, |v, _, dt| {
        v.shift(RIGHT * dt);
    });
    sc.wait(1.0);
    sc.play(Clear::new().rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let half = drawn(&tl, 1.25);
    assert_eq!(half.len(), 2);
    assert_eq!(half[1].stroke.paint.color().3, 0.5);
    assert!((half[1].width() - 1.25).abs() < 1e-3);
    assert!(drawn(&tl, 1.5).is_empty() && drawn(&tl, 2.5).is_empty());
    assert!(tl.eval_item(trail, 1.5).is_none());
}

/// What follows something simulated that has gone finds it where it was last seen.
#[test]
fn a_trace_that_is_kept_does_not_go_back() {
    let mut sc = scene();
    let dot = sc.add(square(1.0));
    let trail = sc.add(dot.trace());
    let follower = sc.add(square(2.0));
    sc.simulate(dot, |v, _, dt| {
        v.shift(RIGHT * dt);
    });
    sc.simulate(follower, move |v, cx, _| {
        let at = cx.get(dot).center();
        v.move_to(at);
    });
    sc.wait(1.0);
    sc.play(Clear::new().keep(trail).keep(follower));
    sc.wait(1.0);
    let tl = sc.finish();
    let ends = |t: f32| {
        let v = tl.eval_item(trail, t).unwrap();
        (v.points[0], *v.points.last().unwrap(), v.width())
    };
    let (from, to, width) = ends(1.5);
    assert!((to - RIGHT * 1.5).length() < 1e-3 && (width - 1.5).abs() < 1e-3);
    assert_eq!(ends(2.5), (from, to, width));
    let length = length(&tl.eval_item(trail, 2.5).unwrap());
    assert!((length - 1.5).abs() < 1e-3, "{length}");
    let at = tl.eval_item(follower, 2.5).unwrap().center();
    assert!((at - RIGHT * 1.5).length() < 1e-3, "{at}");
}

/// The same without a `Clear`.
#[test]
fn the_trace_of_what_was_stopped_and_removed_stays() {
    let mut sc = scene();
    let dot = sc.add(square(1.0));
    let trail = sc.add(dot.trace());
    let sim = sc.simulate(dot, |v, _, dt| {
        v.shift(RIGHT * dt);
    });
    sc.wait(1.0);
    sc.stop_simulation(sim);
    sc.remove(dot);
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [1.0, 1.5, 2.0] {
        let line = tl.eval_item(trail, t).unwrap();
        // it does not go back and forth either
        let length = length(&line);
        assert!((length - 1.0).abs() < 1e-3, "{t}: {length}");
        assert!((line.points.last().unwrap().x - 1.0).abs() < 1e-3, "{t}");
    }
}

#[test]
fn a_tracker_and_the_camera_go_on() {
    let mut sc = scene();
    let x = sc.add(ValueTracker::new(0.0));
    let sim = sc.simulate(x, |x, _, dt| x.value += dt);
    sc.add(square(1.0));
    let camera = sc.camera();
    sc.play((Clear::new(), camera.anim().zoom(2.0).duration(0.5)));
    sc.wait(0.5);
    sc.stop_simulation(sim);
    let tl = sc.finish();
    assert!((tl.eval_item(x, 1.0).unwrap().value() - 1.0).abs() < 1e-3);
    let end = tl.frame_at(1.0).unwrap();
    assert!(end.items.is_empty());
    assert_eq!(end.camera.height, 4.0);
}

#[test]
fn items_linked_to_axes() {
    let build = || {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let curve = sc.add(axes.plot(f32::sin));
        let dot = sc.add(square(0.5).pin(axes.at(1.0, 1.0)));
        (sc, axes, curve, dot)
    };
    let (mut sc, axes, curve, dot) = build();
    sc.play((
        Clear::new().keep(axes).rate(linear),
        axes.anim().shift(UP).duration(0.5).rate(linear),
    ));
    sc.wait(0.5);
    let tl = sc.finish();
    let half = drawn(&tl, 0.25);
    let last = half.last().unwrap();
    let wanted = tl.eval_item(axes, 0.25).unwrap().c2p(1.0, 1.0);
    assert!((last.center() - wanted).length() < 1e-4);
    assert_eq!(last.fill.opacity, 0.4);
    assert!(tl.eval_item(curve, 0.5).is_none() && tl.eval_item(dot, 0.5).is_none());
    let mut alone = RenderList::default();
    tl.eval_item(axes, 1.0).unwrap().render(&mut alone);
    assert_eq!(drawn(&tl, 1.0).len(), alone.items().len());

    // without them, what is linked stays where it is
    let (mut sc, axes, curve, dot) = build();
    sc.play(Clear::new().keep(curve).keep(dot));
    sc.wait(0.5);
    let tl = sc.finish();
    assert!(tl.eval_item(axes, 0.5).is_none());
    let points = |t| tl.eval_item(curve, t).unwrap().root().points.clone();
    assert_eq!(points(1.0), points(0.0));
    assert_eq!(tl.eval_item(dot, 1.0), tl.eval_item(dot, 0.0));
}

#[test]
fn in_a_succession_and_in_a_stretched_group() {
    let mut sc = scene();
    let [a, b, c, d] = [1.0, 2.0, 3.0, 4.0].map(|side| sc.add_hidden(square(side)));
    sc.show(d);
    // what the steps before have shown counts, and what they have hidden does not
    sc.play(
        Succession::new((
            FadeIn::new(a),
            FadeOut::new(d),
            (Clear::new().rate(linear), FadeIn::new(d).duration(0.5)),
            FadeIn::new(b),
            Clear::new().duration(1.0),
            FadeIn::new(c),
        ))
        .duration(11.0),
    );
    let tl = sc.finish();
    assert_eq!(tl.duration(), 11.0);
    assert_eq!(widths(&tl, 3.9), [1.0, 4.0]);
    assert_eq!(drawn(&tl, 4.5)[0].fill.opacity, 0.4);
    // `b` starts to come in when `a` has gone
    assert_eq!(widths(&tl, 5.0), [2.0, 4.0]);
    assert_eq!(widths(&tl, 8.9), [2.0, 4.0]);
    assert_eq!(widths(&tl, 9.1), [3.0]);
}

#[test]
fn steps_that_take_no_time_count_too() {
    let check = |clear_first: bool, stretch: Option<f32>| {
        let mut sc = scene();
        let [a, b] = [1.0, 2.0].map(|side| sc.add_hidden(square(side)));
        let c = sc.add(square(3.0));
        let clear = || Clear::new().duration(0.0);
        let last = if clear_first {
            (clear(), Put(b, true), Put(c, true)).boxed()
        } else {
            (Put(b, true), Put(c, true), clear()).boxed()
        };
        let steps = Succession::new(vec![Put(a, true).boxed(), Put(c, false).boxed(), last]);
        match stretch {
            Some(seconds) => sc.play(steps.duration(seconds)),
            None => sc.play(steps),
        }
        sc.wait(1.0);
        assert_eq!(widths(&sc.finish(), 0.5), [2.0, 3.0]);
    };
    for clear_first in [true, false] {
        check(clear_first, None);
        check(clear_first, Some(0.0));
    }
}

/// Late in a scene the instants are rounded more, and in thirds and sevenths they never
/// are exact.
#[test]
fn late_and_in_an_uneven_group() {
    let mut sc = scene();
    let [a, b, kept] = [1.0, 2.0, 3.0].map(|side| sc.add(square(side)));
    sc.wait(3600.1);
    let from = sc.time();
    let clear = (Clear::new().keep(kept), Wait(0.7)).duration(1.1);
    let steps = Succession::new((
        a.anim().shift(UP).duration(0.3),
        clear,
        FadeIn::new(b).duration(0.7),
    ));
    sc.play((steps, Wait(1.3)).duration(7.0 / 3.0));
    let to = sc.time();
    sc.wait(1.0);
    let tl = sc.finish();
    let mut last = [1.0f32; 2];
    let mut has_gone = [false; 2];
    let steps = 700;
    for i in 0..=steps {
        let t = from + (to - from) * i as f32 / steps as f32;
        let seen = drawn(&tl, t);
        let opacity = |side: f32| {
            let is_it = |v: &&VItem| (v.width() - side).abs() < 1e-3;
            seen.iter().find(is_it).map(|v| v.fill.opacity)
        };
        assert_eq!(opacity(3.0), Some(0.8), "{t}");
        // `b` comes back later, in its own step
        for (k, side) in [1.0, 2.0].into_iter().enumerate() {
            match opacity(side) {
                Some(o) if !has_gone[k] => {
                    assert!(o <= last[k], "{side} at {t}: {o} after {}", last[k]);
                    last[k] = o;
                }
                Some(_) => assert_eq!(side, 2.0, "it is back at {t}"),
                None => has_gone[k] = true,
            }
        }
    }
    assert!(has_gone[0] && last[0] < 0.01 && last[1] < 0.01, "{last:?}");
    assert_eq!(widths(&tl, to), [2.0, 3.0]);
    assert_eq!(widths(&tl, to + 1.0), [2.0, 3.0]);
}

/// The usual way to change screens.
#[test]
fn what_comes_in_at_the_same_time_stays() {
    /// A square on a larger one, which the animation does not know about.
    #[derive(Clone)]
    struct Framed(f32);

    impl Addable for Framed {
        type Item = VItem;
        fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<VItem> {
            scene.add(square(self.0 + 1.0));
            square(self.0).add_to(scene, visible)
        }
    }

    let check = |anim: Box<dyn Animation>| {
        let mut sc = scene();
        sc.add(square(1.0));
        sc.wait(1.0);
        sc.play(anim);
        sc.wait(1.0);
        let tl = sc.finish();
        assert_eq!(widths(&tl, 1.25), [1.0, 3.0, 2.0]);
        assert_eq!(widths(&tl, 1.5), [3.0, 2.0]);
        let end = drawn(&tl, tl.duration());
        assert_eq!(end, [square(3.0), square(2.0)].map(|v| drawn_alone(&v)));
    };
    check((Clear::new(), FadeIn::new(Framed(2.0))).boxed());
    check((FadeIn::new(Framed(2.0)), Clear::new()).boxed());
    check((FadeIn::new(Framed(2.0)), (Wait(1.0), Clear::new())).boxed());
}

/// `v` as it is in a frame.
fn drawn_alone(v: &VItem) -> VItem {
    let mut out = RenderList::default();
    v.render(&mut out);
    out.items()[0].clone()
}

#[test]
fn what_has_not_finished_coming_in_stays() {
    let mut sc = scene();
    sc.add(square(1.0));
    let [b, c] = [2.0, 3.0].map(|side| sc.add_hidden(square(side)));
    // `c` is there before it starts, and `b` is still coming
    sc.play((
        FadeIn::new(b),
        FadeIn::new(c).duration(0.25),
        Succession::new((Wait(0.5), Clear::new())),
    ));
    let tl = sc.finish();
    assert_eq!(widths(&tl, 0.75), [1.0, 2.0, 3.0]);
    assert_eq!(widths(&tl, 1.0), [2.0]);
}

/// The ornaments of the highlights have no variable to keep them, and go by themselves.
#[test]
fn an_ornament_ends_by_itself() {
    let ornament = |clear: bool| {
        let mut sc = scene();
        let a = sc.add(square(1.0));
        let kept = sc.add(square(2.0));
        let mut anims = vec![Circumscribe::new(kept).boxed()];
        if clear {
            anims.push(Clear::new().keep(kept).duration(0.25).boxed());
        }
        sc.play(LaggedStart::new(anims, 0.5));
        sc.wait(1.0);
        assert_eq!(sc.time(), 2.0);
        let tl = sc.finish();
        assert_eq!(tl.eval_item(a, 0.75).is_none(), clear);
        assert_eq!(drawn(&tl, 1.5).len(), 1 + usize::from(!clear));
        [0.6, 0.75, 0.9].map(|t| drawn(&tl, t).pop())
    };
    assert_eq!(ornament(true), ornament(false));
}

/// An ornament that is recorded in several pieces: the one that is over when the `Clear`
/// starts does not leave it in sight.
struct Badge {
    /// Whether it also changes its size, in two halves.
    grows: bool,
}

impl Animation for Badge {
    fn duration(&self) -> f32 {
        2.0
    }
    fn record(self: Box<Self>, rec: &mut Recorder) {
        let h = rec.add_hidden(square(1.0));
        if self.grows {
            for i in 0..2 {
                rec.animate(h, i as f32, 1.0, linear.into(), move |a: f32| {
                    square(1.0 + i as f32 + a)
                });
            }
        } else {
            // it blinks
            rec.show(h, 0.0);
            rec.hide(h, 0.5);
            rec.show(h, 0.75);
        }
        rec.hide(h, 2.0);
    }
}

#[test]
fn an_ornament_in_several_pieces_ends_by_itself() {
    let play = |grows: bool, wait: Option<f32>| {
        let mut sc = scene();
        sc.add(square(5.0));
        match wait {
            Some(wait) => sc.play((
                Badge { grows },
                Succession::new((Wait(wait), Clear::new().duration(0.25))),
            )),
            None => sc.play(Badge { grows }),
        }
        sc.wait(1.0);
        sc.finish()
    };
    for grows in [false, true] {
        let alone = play(grows, None);
        for wait in [0.25, 0.5, 0.6, 1.0, 1.5] {
            let tl = play(grows, Some(wait));
            for t in [0.1, 0.3, 0.6, 0.8, 1.0, 1.4, 1.8, 1.95, 2.0, 2.5] {
                let mut wanted = widths(&alone, t);
                if t >= wait + 0.25 {
                    wanted.remove(0);
                }
                assert_eq!(widths(&tl, t), wanted, "{grows} {wait} {t}");
            }
        }
    }
    // when all its pieces are over, what it leaves goes too
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.play(Succession::new((
        a.anim().shift(UP),
        a.anim().shift(UP),
        Clear::new(),
    )));
    assert!(drawn(&sc.finish(), 2.5).is_empty());
}

/// What an animation does at its very end is already done when it has ended.
#[test]
fn what_another_branch_has_just_left_counts() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    let [b, c] = [2.0, 3.0].map(|side| sc.add_hidden(square(side)));
    sc.play((
        ReplacementTransform::new(a, b),
        Succession::new((Wait(1.0), (FadeIn::new(a), Clear::new(), FadeIn::new(c)))),
    ));
    let tl = sc.finish();
    assert_eq!(widths(&tl, 1.25), [1.0, 2.0, 3.0]);
    assert_eq!(widths(&tl, 1.75), [1.0, 3.0]);
}

#[test]
#[should_panic(expected = "two animations target the square at the same time: `Clear` removes it")]
fn moving_what_goes_panics() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.name(a, "the square");
    sc.play((Clear::new(), a.anim().shift(UP)));
}

#[test]
#[should_panic(expected = "two animations target the square at the same time: `Clear` removes it")]
fn what_was_moving_already_panics_too() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.name(a, "the square");
    sc.play(LaggedStart::new((a.anim().shift(UP), Clear::new()), 0.5));
}

#[test]
#[should_panic(expected = "before a previously recorded segment")]
fn a_later_change_that_is_recorded_before_panics() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.play((
        Succession::new((Wait(1.0), a.anim().shift(UP))),
        Clear::new(),
    ));
}

#[test]
fn a_later_change_shows_it_again() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.play((
        Clear::new(),
        Succession::new((Wait(1.0), a.anim().shift(UP))),
    ));
    let tl = sc.finish();
    assert!(drawn(&tl, 0.75).is_empty());
    assert_eq!(drawn(&tl, 2.0)[0].fill.opacity, 0.8);
}

#[test]
fn nothing_in_sight() {
    let mut sc = scene();
    sc.play(Clear::new());
    let hidden = sc.add_hidden(square(1.0));
    let kept = sc.add(square(2.0));
    sc.play(Clear::new().duration(2.0).keep(kept).keep(hidden));
    assert_eq!(sc.time(), 2.5);
    let tl = sc.finish();
    assert_eq!(tl.cuts(), [0, 30]);
    assert_eq!(widths(&tl, 2.5), [2.0]);
}

#[test]
fn twice_in_a_row() {
    let mut sc = scene();
    let a = sc.add(square(1.0));
    sc.play(Clear::new());
    sc.play(Clear::new());
    sc.play(Succession::new((
        Clear::new(),
        FadeIn::new(a),
        Clear::new(),
    )));
    sc.play(Clear::new().duration(0.0));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_eq!(widths(&tl, 0.25), [1.0]);
    assert_eq!(widths(&tl, 2.0), [1.0]);
    for t in [0.5, 0.75, 1.25, 3.0, 4.0] {
        assert!(drawn(&tl, t).is_empty(), "{t}");
    }
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn keeping_an_item_of_another_scene_panics() {
    let other = scene().add(square(1.0));
    scene().play(Clear::new().keep(other));
}
