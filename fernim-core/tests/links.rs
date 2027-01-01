//! Links: items that follow the axes and are still animated on their own.

use fernim_core::coords::CoordChange;
use fernim_core::item::RenderList;
use fernim_core::timeline::{EvalError, Frame, Timeline};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fernim_core::prelude::*;

const P: (f32, f32) = (2.0, 1.0);

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

/// Same structure and style, and points and marks at most 1e-4 apart.
#[track_caller]
fn assert_trees_close(a: &VItem, b: &VItem) {
    assert_eq!(a.points.len(), b.points.len());
    assert_eq!(a.children.len(), b.children.len());
    for (p, q) in a.points.iter().zip(&b.points) {
        assert_close(*p, *q);
    }
    assert_eq!(a.stroke.paint.color(), b.stroke.paint.color());
    assert_eq!(a.stroke.width, b.stroke.width);
    assert_eq!(a.fill.opacity, b.fill.opacity);
    for (x, y) in a.children.iter().zip(&b.children) {
        assert_trees_close(x, y);
    }
}

fn all_finite(v: &VItem) -> bool {
    v.family()
        .iter()
        .all(|i| i.points.iter().chain(&i.marks).all(|p| p.is_finite()))
}

fn center<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> Vec3 {
    tl.eval_item(h, t).unwrap().root().center()
}

/// The times of `n + 1` frames spread over the timeline.
fn times(tl: &Timeline, n: usize) -> Vec<f32> {
    let step = tl.duration() / n as f32;
    (0..=n).map(|i| i as f32 * step).collect()
}

/// Default axes, and a dot pinned at `P`.
fn pinned() -> (Scene, Handle<Axes>, Handle<VItem>) {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(P.0, P.1)));
    (sc, axes, dot)
}

// ---- Following ----

#[test]
fn pin_follows_range_and_transform() {
    type Step = fn(&mut Scene, Handle<Axes>);
    let steps: [Step; 5] = [
        |sc, a| sc.play(a.anim().x_range(0.0..=5.0, 1.0)),
        |sc, a| sc.play(a.anim().shift(Vec3::new(1.0, -2.0, 0.0))),
        |sc, a| sc.play(a.anim().rotate(0.7)),
        |sc, a| sc.play(a.anim().scale(0.4)),
        |sc, a| {
            sc.play(a.anim().op(|_, k, out| {
                out.root_mut().stretch(1.0 + k, 0);
            }));
        },
    ];
    for step in steps {
        let (mut sc, axes, dot) = pinned();
        let width = sc.get(dot).width();
        assert_close(sc.get(dot).center(), Vec3::new(2.0, 1.0, 0.0));
        step(&mut sc, axes);
        assert_close(sc.get(dot).center(), sc.get(axes).c2p(P.0, P.1));
        let tl = sc.finish();
        for t in times(&tl, 20) {
            let now = tl.eval_item(axes, t).unwrap();
            assert_close(center(&tl, dot, t), now.c2p(P.0, P.1));
            let w = tl.eval_item(dot, t).unwrap().width();
            assert!((w - width).abs() < 1e-4);
        }
    }
}

#[test]
fn attach_deforms() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    assert_close(sc.get(line).points[0], ORIGIN);
    let change = axes.anim().x_range(-1.0..=3.0, 1.0).y_range(0.0..=2.0, 1.0);
    sc.play(change.rotate(0.5).shift(UP));
    let tl = sc.finish();
    for t in times(&tl, 20) {
        let (now, line) = (
            tl.eval_item(axes, t).unwrap(),
            tl.eval_item(line, t).unwrap(),
        );
        assert_close(line.points[0], now.c2p(0.0, 0.0));
        assert_close(*line.points.last().unwrap(), now.c2p(1.0, 1.0));
    }
}

#[test]
fn number_lines_are_followed_too() {
    let mut sc = scene();
    let line = sc.add(NumberLine::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(line.at(3.0)));
    sc.play(line.anim().range(0.0..=4.0, 1.0).shift(UP));
    let tl = sc.finish();
    for t in times(&tl, 10) {
        assert_close(center(&tl, dot, t), tl.eval_item(line, t).unwrap().n2p(3.0));
    }
}

#[test]
fn a_chain_of_links() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let line = sc.add(NumberLine::new().length(4.0).attach(axes));
    let dot = sc.add(Dot::new(ORIGIN).pin(line.at(3.0)));
    for i in 0..3 {
        let k = 2.0 + i as f32;
        sc.play((
            axes.anim().x_range(-k..=2.0 * k, 1.0),
            line.anim().shift(UP * 0.5),
        ));
    }
    // 4 / 12 of a unit of the axes for each one of the line, which starts at -2
    let now = sc.get(axes).c2p(1.0, 0.0);
    assert!((sc.get(line).n2p(3.0).x - now.x).abs() < 1e-3);
    let tl = sc.finish();
    for t in times(&tl, 60) {
        assert_close(center(&tl, dot, t), tl.eval_item(line, t).unwrap().n2p(3.0));
    }
}

#[test]
fn linking_does_not_move() {
    let mut sc = scene();
    let axes = sc.add(Axes::new().x_range(0.0..=3.0, 1.0));
    let sq = sc.add(Square::new(1.0));
    sc.set(sq, |s| {
        s.shift(UR);
    });
    let before = sc.get(sq).clone();
    sc.attach(sq, axes);
    assert_eq!(*sc.get(sq), before);
    sc.pin(sq, axes);
    assert_eq!(*sc.get(sq), before);
    sc.pin(sq, axes.at(1.0, 1.0));
    assert_eq!(*sc.get(sq), before);
    let c = sc.get(axes).p2c(UR).unwrap();
    sc.pin(sq, axes);
    sc.play(axes.anim().x_range(-3.0..=3.0, 1.0));
    assert_close(sc.get(sq).center(), sc.get(axes).c2p(c.0, c.1));
}

#[test]
fn label_keeps_its_distance() {
    let (mut sc, axes, dot) = pinned();
    let label = sc.add(Square::new(0.3));
    let at = sc.get(dot).center() + UP * 0.5;
    sc.set(label, |l| {
        l.move_to(at);
    });
    sc.pin(label, axes.at(P.0, P.1));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    sc.play(axes.anim().rotate(1.0).scale(0.5));
    sc.play((axes.anim().y_range(0.0..=9.0, 3.0), Indicate::new(label)));
    let tl = sc.finish();
    for t in times(&tl, 60) {
        let gap = center(&tl, label, t) - center(&tl, dot, t);
        assert_close(gap, UP * 0.5);
    }
}

#[test]
fn a_pinned_item_takes_its_distance_to_other_coordinates() {
    // the zoom before, during and after the move, and in both orders
    for when in 0..4 {
        let (mut sc, axes, dot) = pinned();
        let label = sc.add(Square::new(0.3));
        sc.set(label, |l| {
            l.move_to(Vec3::new(2.0, 1.5, 0.0));
        });
        sc.pin(label, axes.at(P.0, P.1));
        let zoom = || axes.anim().y_range(0.0..=2.0, 1.0).x_range(0.0..=5.0, 1.0);
        let moves = || {
            let to = axes.at(1.0, 2.0);
            (label.anim().move_to(to), dot.anim().move_to(to))
        };
        match when {
            0 => sc.play((moves(), zoom())),
            1 => sc.play((zoom(), moves())),
            2 => {
                sc.play(zoom());
                sc.play(moves());
            }
            _ => {
                sc.play(moves());
                sc.play(zoom());
            }
        }
        for _ in 0..2 {
            let p = sc.get(axes).c2p(1.0, 2.0);
            assert_close(sc.get(dot).center(), p);
            assert_close(sc.get(label).center(), p + UP * 0.5);
            sc.play(axes.anim().x_range(-9.0..=9.0, 3.0).rotate(0.3));
        }
        // a point of the scene is still for the center
        sc.play(label.anim().move_to(ORIGIN));
        assert_close(sc.get(label).center(), ORIGIN);
        let tl = sc.finish();
        for t in times(&tl, 60)
            .into_iter()
            .filter(|t| *t < tl.duration() - 1.0)
        {
            let gap = center(&tl, label, t) - center(&tl, dot, t);
            assert_close(gap, UP * 0.5);
        }
    }
}

#[test]
fn hundreds_of_renewals_do_not_drift() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    for i in 0..300 {
        let (a, b) = ((i % 7) as f32, 1.0 + (i % 5) as f32);
        sc.set(axes, |x| {
            x.set_x_range(-a..=b * 3.0, 1.0);
            x.root_mut().rotate_about(0.3, UP);
        });
        sc.set(dot, |_| ());
    }
    let now = sc.get(axes).clone();
    let end = *sc.get(line).points.last().unwrap();
    assert!((sc.get(dot).center() - now.c2p(P.0, P.1)).length() < 1e-3);
    assert!((sc.get(line).points[0] - now.c2p(0.0, 0.0)).length() < 1e-3);
    assert!((end - now.c2p(1.0, 1.0)).length() < 1e-3);
}

// ---- With animations of its own ----

#[test]
fn own_animation_and_axes_together() {
    for axes_first in [false, true] {
        let (mut sc, axes, dot) = pinned();
        let own = dot.anim().move_to(axes.at(3.0, 2.0)).color(RED);
        let zoom = axes.anim().x_range(-10.0..=5.0, 5.0).shift(DOWN);
        if axes_first {
            sc.play((zoom, own));
        } else {
            sc.play((own, zoom));
        }
        assert_close(sc.get(dot).center(), sc.get(axes).c2p(3.0, 2.0));
        assert_eq!(sc.get(dot).fill.paint.color(), RED);
    }
}

#[test]
fn every_animation_is_carried_by_the_map() {
    type Play = fn(Handle<VItem>, Handle<VItem>) -> Box<dyn Animation>;
    let plays: [Play; 11] = [
        |l, _| Create::new(l).boxed(),
        |l, _| Write::new(l).boxed(),
        |l, _| FadeIn::new(l).boxed(),
        |l, _| GrowFromCenter::new(l).boxed(),
        |l, circle| Transform::new(l, circle).boxed(),
        |l, _| Indicate::new(l).boxed(),
        |l, _| ApplyWave::new(l).duration(1.0).boxed(),
        |l, _| GrowFromEdge::new(l, DL).boxed(),
        |l, _| Homotopy::new(l, |p, t| p + UP * (t * p.x * p.x)).boxed(),
        |l, _| l.anim().shift(UP).rotate(1.0).color(BLUE).boxed(),
        |l, _| l.part(&[0]).anim().shift(UP).boxed(),
    ];
    for (i, play) in plays.into_iter().enumerate() {
        let run = |zoom: bool| {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let circle = sc.add_hidden(Circle::new(1.0));
            let mut line = VItem::from(Line::new(ORIGIN, UR));
            line.add(Square::new(1.0).build());
            let line = sc.add(line.attach(axes));
            let own = play(line, circle);
            if zoom {
                sc.play((own, axes.anim().x_range(0.0..=5.0, 1.0).rotate(0.3)));
            } else {
                sc.play(own);
            }
            (sc.finish(), axes, line)
        };
        let ((alone, axes0, line0), (both, axes1, line1)) = (run(false), run(true));
        let before = alone.eval_item(axes0, 0.0).unwrap().coord_map();
        for t in [0.0, 0.1, 0.5, 0.9, 1.0] {
            let now = both.eval_item(axes1, t).unwrap().coord_map();
            let mut want = alone.eval_item(line0, t).unwrap();
            want.apply_fn(&|p| now.c2p(before.p2c(p).unwrap()));
            let got = both.eval_item(line1, t).unwrap();
            assert!(all_finite(&got), "animation {i} at {t}");
            assert_trees_close(&got, &want);
        }
    }
}

#[test]
fn rebase_after_zoom() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    let before = [sc.get(dot).clone(), sc.get(line).clone()];
    sc.play((dot.anim().shift(RIGHT), line.anim().shift(RIGHT)));
    for (h, before) in [dot, line].into_iter().zip(&before) {
        assert_close(
            sc.get(h).center() - before.center(),
            Vec3::new(1.0, 0.0, 0.0),
        );
    }
    let p = sc.get(axes).c2p(3.0, 2.0);
    sc.play(dot.anim().move_to(p));
    assert_close(sc.get(dot).center(), p);
    sc.play(dot.anim().move_to(ORIGIN));
    sc.play(dot.anim().move_to(axes.at(3.0, 2.0)));
    assert_close(sc.get(dot).center(), p);
    sc.play(
        axes.anim()
            .x_range(-6.0..=20.0, 5.0)
            .y_range(0.0..=5.0, 1.0),
    );
    assert_close(sc.get(dot).center(), sc.get(axes).c2p(3.0, 2.0));
    let tl = sc.finish();
    // no jump where one play ends and the next one starts
    for (h, before) in [dot, line].into_iter().zip(&before) {
        assert_trees_close(&tl.eval_item(h, 0.99999).unwrap(), before);
        assert_eq!(tl.eval_item(h, 1.0).unwrap(), *before);
        assert_trees_close(&tl.eval_item(h, 1.0001).unwrap(), before);
    }
    // and the frames before the renewal are still those of the first link
    let now = tl.eval_item(axes, 0.5).unwrap();
    assert_close(center(&tl, dot, 0.5), now.c2p(P.0, P.1));
}

#[test]
fn set_works_in_scene_units_after_a_zoom() {
    let (mut sc, axes, dot) = pinned();
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    let before = sc.get(dot).center();
    sc.set(dot, |d| {
        assert_eq!(d.center(), before);
        d.shift(RIGHT);
    });
    assert_close(sc.get(dot).center(), before + RIGHT);
}

#[test]
fn ends_can_be_put_on_coordinates() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let linked = sc.add(Line::new(ORIGIN, RIGHT).attach(axes));
    let loose = sc.add(Line::new(ORIGIN, RIGHT));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    for l in [linked, loose] {
        sc.play(l.anim().put_start_on(axes.at(1.0, 1.0)));
        sc.play(l.anim().put_end_on(axes.at(3.0, 2.0)));
        let pts = &sc.get(l).points;
        assert_close(pts[0], sc.get(axes).c2p(1.0, 1.0));
        assert_close(*pts.last().unwrap(), sc.get(axes).c2p(3.0, 2.0));
    }
}

#[test]
fn a_loose_item_goes_where_the_axes_are_when_it_starts() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let shift = sc.add(ValueTracker::new(0.0));
    // the updater counts too
    sc.always(axes, move |a, cx| {
        let v = cx.value(shift);
        a.root_mut().shift(UP * v);
    });
    let dot = sc.add(Dot::new(ORIGIN));
    sc.play(Succession::new(vec![
        shift.anim().value(1.0).boxed(),
        dot.anim().move_to(axes.at(3.0, 0.0)).boxed(),
    ]));
    assert_close(sc.get(dot).center(), Vec3::new(3.0, 1.0, 0.0));
}

#[test]
fn a_part_moves_to_coordinates_through_the_link_of_its_item() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(0.2)].attach(axes));
    sc.play((
        g.part(&[1]).anim().move_to(axes.at(3.0, 2.0)),
        axes.anim().x_range(0.0..=5.0, 1.0),
    ));
    let at = sc.get(g).children[1].center();
    assert_close(at, sc.get(axes).c2p(3.0, 2.0));
}

#[test]
fn succession_uses_the_start_reference() {
    let run = |to: fn(AnimBuilder<VItem>, Handle<Axes>) -> AnimBuilder<VItem>| {
        let (mut sc, axes, dot) = pinned();
        let old = sc.get(axes).clone();
        sc.play(Succession::new(vec![
            axes.anim().x_range(0.0..=5.0, 1.0).boxed(),
            to(dot.anim(), axes).boxed(),
        ]));
        (sc.get(dot).center(), old, sc.get(axes).clone())
    };
    // measured in the old axes
    let (at, old, new) = run(|b, _| b.shift(RIGHT));
    let c = old.p2c(old.c2p(P.0, P.1) + RIGHT).unwrap();
    assert_close(at, new.c2p(c.0, c.1));
    let (at, _, new) = run(|b, axes| b.move_to(axes.at(3.0, 2.0)));
    assert_close(at, new.c2p(3.0, 2.0));
}

// ---- Morphs ----

/// `Transform` or `ReplacementTransform`, by index.
fn morph(kind: usize, a: Handle<VItem>, b: Handle<VItem>) -> Box<dyn Animation> {
    match kind {
        0 => Transform::new(a, b).boxed(),
        _ => ReplacementTransform::new(a, b).boxed(),
    }
}

#[test]
fn morphs_end_in_what_is_seen_of_the_other_item() {
    type Link = fn(&mut Scene, Handle<VItem>, Handle<Axes>, Handle<Axes>);
    let links: [Link; 7] = [
        |_, _, _, _| (),
        |sc, h, a, _| sc.attach(h, a),
        |sc, h, a, _| sc.pin(h, a),
        |sc, h, a, _| sc.pin(h, a.at(2.0, 1.0)),
        |sc, h, _, b| sc.attach(h, b),
        |sc, h, _, b| sc.pin(h, b),
        |sc, h, _, b| sc.pin(h, b.at(-1.0, 1.0)),
    ];
    for kind in 0..2 {
        for (i, from) in links.iter().enumerate() {
            for (j, to) in links.iter().enumerate() {
                let mut sc = scene();
                let axes = sc.add(Axes::new());
                let other = sc.add(Axes::new());
                let a = sc.add(Square::new(1.0));
                let b = sc.add_hidden(Line::new(RIGHT, UR * 2.0));
                from(&mut sc, a, axes, other);
                to(&mut sc, b, axes, other);
                sc.play(Succession::new(vec![
                    vec![
                        axes.anim().x_range(0.0..=5.0, 1.0).boxed(),
                        other.anim().scale(0.5).shift(UP).boxed(),
                    ]
                    .boxed(),
                    morph(kind, a, b),
                    Wait(0.5).boxed(),
                ]));
                let seen = sc.get(b).clone();
                if kind == 0 {
                    assert_trees_close(sc.get(a), &seen);
                }
                let tl = sc.finish();
                // before the morph `a` is where it was
                let before = tl.eval_item(a, 0.9999).unwrap();
                assert_trees_close(&before, &tl.eval_item(a, 1.0001).unwrap());
                let last = tl.eval_item(a, 1.9999).unwrap();
                let (p, q) = (last.points[0], *last.points.last().unwrap());
                assert!((p - seen.points[0]).length() < 1e-3, "{i} to {j}: {p}");
                assert!((q - *seen.points.last().unwrap()).length() < 1e-3);
            }
        }
    }
}

#[test]
fn a_part_morphs_into_what_is_seen_of_the_other_item() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(0.2)].attach(axes));
    let pair = sc.add(vgroup![Line::new(ORIGIN, UR), Square::new(1.0)].pin(axes.at(1.0, 1.0)));
    let line = pair.part(&[0]);
    sc.play(Succession::new(vec![
        axes.anim().x_range(0.0..=5.0, 1.0).boxed(),
        Transform::new(g.part(&[1]), &line).boxed(),
    ]));
    let line = sc.resolve(line);
    assert_trees_close(&sc.get(g).children[1], sc.get(line));
    // and into a part of a pinned item, which moves its center
    let axes2 = sc.add(Axes::new());
    let loose = sc.add(Square::new(0.5));
    let pinned = sc.add(vgroup![Square::new(3.0), Circle::new(0.2)].pin(axes2));
    sc.play(Succession::new(vec![
        axes2.anim().shift(UP).boxed(),
        Transform::new(pinned.part(&[1]), loose).boxed(),
    ]));
    assert_trees_close(&sc.get(pinned).children[1], sc.get(loose));
}

/// With fewer children in the target, the pieces left over shrink into the
/// nearest one. Which one that is must not decide where the others go.
#[test]
fn several_parts_morph_into_fewer_children() {
    let row = |xs: &[f32]| {
        let square = |x: &f32| {
            let mut v: VItem = Square::new(0.5).into();
            v.root_mut().shift(RIGHT * *x);
            v
        };
        VItem::group(xs.iter().map(square).collect())
    };
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let a = sc.add(row(&[-3.0, 3.0, -0.4]).attach(axes));
    let b = sc.add_hidden(row(&[-2.0, 2.0]));
    let parts = sc.resolve(a.parts(&[&[0], &[1], &[2]]));
    let shift = axes.anim().shift(RIGHT).boxed();
    sc.play(Succession::new(vec![
        shift,
        Transform::new(parts, b).boxed(),
    ]));
    for (i, x) in [-2.0, 2.0].into_iter().enumerate() {
        assert_close(sc.get(a).children[i].center(), RIGHT * x);
    }
}

/// The same with items that follow in their own way: what tells that they are
/// right is the pieces that are there.
#[test]
fn several_bars_morph_into_fewer() {
    let row = |xs: &[f32]| {
        let bar = |x: &f32| {
            let mut v: VItem = Square::new(1.0).into();
            v.root_mut().shift(Vec3::new(*x, 0.5, 0.0));
            v
        };
        Bars(VItem::group(xs.iter().map(bar).collect()))
    };
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let a = sc.add(row(&[-3.0, 3.0, -0.4]).attach(axes));
    let b = sc.add_hidden(row(&[-2.0, 2.0]).attach(axes));
    let parts = sc.resolve(a.parts(&[&[0], &[1], &[2]]));
    let range = axes.anim().x_range(-2.0..=4.0, 1.0).boxed();
    sc.play(Succession::new(vec![
        range,
        Transform::new(parts, b).boxed(),
    ]));
    for i in 0..2 {
        let (v, w) = (&sc.get(a).0.children[i], &sc.get(b).0.children[i]);
        assert!((w.width() - 1.0).abs() < 1e-3);
        assert_trees_close(v, w);
    }
}

#[test]
fn a_morph_of_two_items_on_the_same_axes_survives_a_parallel_zoom() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let a = sc.add(Line::new(ORIGIN, UR).attach(axes));
    let b = sc.add_hidden(Line::new(ORIGIN, RIGHT * 2.0).attach(axes));
    sc.play((
        ReplacementTransform::new(a, b),
        axes.anim().x_range(0.0..=5.0, 1.0),
    ));
    sc.wait(0.5);
    let tl = sc.finish();
    let last = tl.eval_item(a, 0.99999).unwrap();
    assert_trees_close(&last, &tl.eval_item(b, 1.0).unwrap());
    assert!(tl.eval_item(a, 1.0).is_none());
}

#[test]
fn a_morph_ends_where_the_other_item_is_when_it_ends() {
    // the axes go on moving after the morph, and only `a` follows them
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let a = sc.add(Line::new(ORIGIN, UR).attach(axes));
    let b = sc.add_hidden(Line::new(LEFT, RIGHT * 2.0));
    sc.play((
        axes.anim().x_range(0.0..=5.0, 1.0).duration(2.0),
        ReplacementTransform::new(a, b),
    ));
    let seen = sc.get(b).clone();
    let last = sc.finish().eval_item(a, 0.99999).unwrap();
    for (p, q) in last.points.iter().zip(&seen.points) {
        assert!((*p - *q).length() < 1e-3, "{p} is not {q}");
    }
}

/// A group in which each child follows as a [`Bar`].
#[derive(Clone)]
struct Bars(VItem);

impl Item for Bars {
    fn render(&self, out: &mut RenderList) {
        out.push(&self.0);
    }
}

impl Visual for Bars {
    fn root(&self) -> &VItem {
        &self.0
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.0
    }
    fn follow(&mut self, change: &CoordChange) {
        for v in &mut self.0.children {
            let mut bar = Bar(std::mem::take(v));
            bar.follow(change);
            *v = bar.0;
        }
    }
}

/// The bar in the docs of `Visual::follow`: its height is measured in the axes,
/// and its width is not.
#[derive(Clone)]
struct Bar(VItem);

impl Item for Bar {
    fn render(&self, out: &mut RenderList) {
        out.push(&self.0);
    }
}

impl Visual for Bar {
    fn root(&self) -> &VItem {
        &self.0
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.0
    }
    fn follow(&mut self, change: &CoordChange) {
        let base = self.0.bottom();
        let by = change.apply(base) - base;
        self.0.apply_fn(&|p| {
            let q = change.apply(p);
            Vec3::new(p.x + by.x, q.y, q.z)
        });
    }
}

#[test]
fn morphs_of_items_that_follow_in_their_own_way() {
    for replace in [false, true] {
        for together in [false, true] {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let bar = |x: f32, height: f32| {
                let mut v: VItem = Rectangle::new(1.0, height).into();
                v.root_mut().shift(Vec3::new(x, height / 2.0, 0.0));
                Bar(v)
            };
            let a = sc.add(bar(1.0, 1.0).attach(axes));
            let b = sc.add_hidden(bar(2.0, 2.0).attach(axes));
            let morph = if replace {
                ReplacementTransform::new(a, b).rate(linear).boxed()
            } else {
                Transform::new(a, b).rate(linear).boxed()
            };
            let range = axes.anim().x_range(-3.0..=3.0, 1.0).rate(linear).boxed();
            let from = if together {
                sc.play(vec![range, morph]);
                0.0
            } else {
                sc.play(Succession::new(vec![range, morph]));
                1.0
            };
            sc.wait(0.5);
            let tl = sc.finish();
            // x = 1 and then x = 2, 2 units to each side
            for i in 0..=20 {
                let k = i as f32 / 20.0;
                let shown = if replace && i == 20 { b } else { a };
                let v = tl.eval_item(shown, from + k).unwrap().0;
                let now = tl.eval_item(axes, from + k).unwrap();
                assert!((v.width() - 1.0).abs() < 1e-3, "{}", v.width());
                let bottom = now.c2p(1.0 + k, 0.0);
                assert!((v.bottom() - bottom).length() < 1e-3);
                assert!((v.height() - 1.0 - k).abs() < 1e-3);
            }
        }
    }
}

// ---- Axes that are replaced ----

/// Smaller axes at another place.
fn small_axes() -> Axes {
    let mut a = Axes::new().size(4.0, 2.0);
    a.root_mut().shift(Vec3::new(3.0, -1.0, 0.0));
    a
}

/// Something shown, and the hidden item it turns into.
type Pair<T> = [Handle<T>; 2];

/// Default axes with a line `y = x / 2` and a dot at `P`, and `small_axes`,
/// which are hidden.
fn to_be_replaced() -> (Scene, Pair<Axes>, Pair<Graph>, Pair<VItem>) {
    let mut sc = scene();
    let axes = [sc.add(Axes::new()), sc.add_hidden(small_axes())];
    let [a, b] = axes;
    let half = |x: f32| x / 2.0;
    let curves = [sc.add(a.plot(half)), sc.add_hidden(b.plot(half))];
    let dots = [a, b].map(|h| Dot::new(ORIGIN).pin(h.at(P.0, P.1)));
    let [d, e] = dots;
    let dots = [sc.add(d), sc.add_hidden(e)];
    (sc, axes, curves, dots)
}

/// `curve` is `y = x / 2` on `on`, with `x` in -6..6, and `dot` is at `P`.
#[track_caller]
fn assert_on(on: &Axes, curve: &Graph, dot: &VItem) {
    let near = |a: Vec3, b: Vec3| assert!((a - b).length() < 1e-3, "{a} is not {b}");
    near(curve.root().points[0], on.c2p(-6.0, -3.0));
    near(*curve.root().points.last().unwrap(), on.c2p(6.0, 3.0));
    near(dot.center(), on.c2p(P.0, P.1));
}

#[test]
fn what_is_linked_stays_where_replaced_axes_went() {
    let (mut sc, [axes, next], [curve, _], [dot, _]) = to_be_replaced();
    let own = sc.get(axes).root().clone();
    sc.play(ReplacementTransform::new(axes, next));
    assert_on(&small_axes(), sc.get(curve), sc.get(dot));
    sc.wait(0.5);
    // Each play takes where things are seen as their place.
    sc.play((dot.anim().color(RED), curve.anim().color(RED)));
    assert_on(&small_axes(), sc.get(curve), sc.get(dot));
    // The new axes are other axes.
    sc.play(next.anim().shift(UP));
    // Shown again, the old ones are where they were, and take what is linked.
    assert_eq!(*sc.get(axes).root(), own);
    sc.show(axes);
    assert_on(&Axes::new(), sc.get(curve), sc.get(dot));
    sc.wait(0.5);
    sc.remove(axes);
    sc.wait(0.5);
    let tl = sc.finish();
    for t in times(&tl, 80) {
        let on = match t {
            t if t < 1.0 => tl.eval_item(axes, t).unwrap(),
            t if t < 3.5 => small_axes(),
            _ => Axes::new(),
        };
        let (curve, dot) = (tl.eval_item(curve, t), tl.eval_item(dot, t));
        assert_on(&on, &curve.unwrap(), &dot.unwrap());
    }
    let last = tl.eval_item(axes, 0.99999).unwrap();
    assert_on(
        &last,
        &tl.eval_item(curve, 1.0).unwrap(),
        &tl.eval_item(dot, 1.0).unwrap(),
    );
}

/// With the same ranges, a new link is enough to go on with the new axes.
#[test]
fn what_was_linked_to_replaced_axes_can_follow_the_new_ones() {
    let (mut sc, [axes, next], [curve, _], [dot, _]) = to_be_replaced();
    sc.play(ReplacementTransform::new(axes, next));
    sc.attach(curve, next);
    sc.pin(dot, next.at(P.0, P.1));
    sc.play(next.anim().shift(UP));
    assert_on(sc.get(next), sc.get(curve), sc.get(dot));
    sc.play(next.anim().x_range(-10.0..=4.0, 2.0));
    // still the curve of its function: it covers the new range
    let (now, points) = (sc.get(next), &sc.get(curve).root().points);
    assert!((points[0] - now.c2p(-10.0, -5.0)).length() < 1e-3);
    assert!((*points.last().unwrap() - now.c2p(4.0, 2.0)).length() < 1e-3);
}

/// What is linked can be replaced at the same time, or after.
#[test]
fn replaced_axes_with_what_is_linked_to_them() {
    for together in [false, true] {
        let (mut sc, [axes, next], [curve, curve2], [dot, dot2]) = to_be_replaced();
        sc.set(next, |a| a.set_x_range(-2.0..=10.0, 1.0));
        let all = vec![
            ReplacementTransform::new(axes, next).boxed(),
            ReplacementTransform::new(curve, curve2).boxed(),
            ReplacementTransform::new(dot, dot2).boxed(),
        ];
        let end = if together {
            sc.play(all);
            1.0
        } else {
            let mut all = all;
            let linked = all.split_off(1).boxed();
            all.push(linked);
            sc.play(Succession::new(all));
            2.0
        };
        sc.wait(0.5);
        let tl = sc.finish();
        let (last, first) = (end - 1e-5, end);
        let pairs = [
            (
                tl.eval_item(curve, last).unwrap().root().clone(),
                tl.eval_item(curve2, first).unwrap().root().clone(),
            ),
            (
                tl.eval_item(dot, last).unwrap(),
                tl.eval_item(dot2, first).unwrap(),
            ),
        ];
        for (v, w) in &pairs {
            assert_eq!(v.points.len(), w.points.len());
            for (p, q) in v.points.iter().zip(&w.points) {
                assert!((*p - *q).length() < 1e-3, "{together}: {p} is not {q}");
            }
        }
    }
}

// ---- Squashed axes ----

#[test]
fn linked_items_shrink_with_their_axes() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    sc.play(GrowFromCenter::new(axes));
    sc.play(axes.anim().scale(0.0));
    sc.wait(0.5);
    // things of its own meanwhile
    sc.play(dot.anim().color(RED));
    assert!(sc.get(line).width() < 1e-6);
    let tl = sc.finish();
    let width = |k: usize| tl.eval_item(line, tl.frame_time(k)).unwrap().width();
    assert_eq!((width(0), width(120), width(150)), (0.0, 0.0, 0.0));
    assert!((width(60) - 1.0).abs() < 1e-4);
    for k in 0..tl.frame_count() {
        let t = tl.frame_time(k);
        let now = tl.eval_item(axes, t).unwrap();
        let scale = now.c2p(1.0, 0.0).x - now.c2p(0.0, 0.0).x;
        assert!((width(k) - scale).abs() < 1e-4, "frame {k}: {}", width(k));
        assert_close(center(&tl, dot, t), now.c2p(P.0, P.1));
        assert!((tl.eval_item(dot, t).unwrap().width() - 0.16).abs() < 1e-4);
    }
}

#[test]
fn links_that_end_on_squashed_axes_leave_things_as_seen() {
    type End = fn(&mut Scene, Handle<VItem>, Handle<Axes>, Handle<Axes>);
    let ends: [End; 4] = [
        |sc, h, _, _| sc.detach(h),
        |sc, h, _, other| sc.attach(h, other),
        |sc, h, _, other| sc.pin(h, other),
        |sc, h, axes, _| sc.attach(h, axes),
    ];
    for end in ends {
        let (mut sc, axes, dot) = pinned();
        let line = sc.add(Line::new(RIGHT, UR).attach(axes));
        let other = sc.add(Axes::new());
        sc.play(axes.anim().scale(0.0));
        let seen = [dot, line].map(|h| sc.get(h).clone());
        for (h, seen) in [dot, line].into_iter().zip(&seen) {
            end(&mut sc, h, axes, other);
            assert_eq!(sc.get(h), seen);
        }
        sc.wait(1.0);
        let tl = sc.finish();
        for (h, seen) in [dot, line].into_iter().zip(&seen) {
            assert_eq!(tl.eval_item(h, 1.5).unwrap(), *seen);
        }
    }
}

#[test]
fn what_is_linked_to_squashed_axes_follows_them_once_they_have_a_size() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.set(axes, |a| {
        a.root_mut().scale_about(0.0, ORIGIN);
    });
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(P.0, P.1)));
    let before = [sc.get(line).clone(), sc.get(dot).clone()];
    sc.wait(0.5);
    sc.set(axes, |a| *a = Axes::new());
    // still where they are
    assert_eq!([sc.get(line).clone(), sc.get(dot).clone()], before);
    sc.play(axes.anim().shift(UP).scale(2.0));
    let now = sc.get(axes);
    assert_close(sc.get(line).points[0], now.c2p(0.0, 0.0));
    assert_close(*sc.get(line).points.last().unwrap(), now.c2p(1.0, 1.0));
    // the point where all the axes were
    assert_close(sc.get(dot).center(), now.c2p(0.0, 0.0));
    sc.play(dot.anim().move_to(axes.at(P.0, P.1)));
    assert_close(sc.get(dot).center(), sc.get(axes).c2p(P.0, P.1));
}

#[test]
fn collapsed_axes() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    sc.play(GrowFromCenter::new(axes));
    assert_close(sc.get(dot).center(), sc.get(axes).c2p(P.0, P.1));
    sc.play(axes.anim().scale(0.0));
    assert_eq!(sc.get(axes).p2c(ORIGIN), None);
    sc.play(axes.anim().scale(2.0));
    // an animation of its own while there are no coordinates
    sc.play(dot.anim().move_to(axes.at(3.0, 2.0)));
    let saved = Axes::new().x_range(0.0..=5.0, 1.0);
    sc.set(axes, |a| *a = saved);
    let now = sc.get(axes).clone();
    assert_close(sc.get(dot).center(), now.c2p(3.0, 2.0));
    assert_close(sc.get(line).points[0], now.c2p(0.0, 0.0));
    assert_close(*sc.get(line).points.last().unwrap(), now.c2p(1.0, 1.0));
    sc.play(axes.anim().shift(UP));
    assert_close(sc.get(dot).center(), sc.get(axes).c2p(3.0, 2.0));
    let tl = sc.finish();
    assert_close(center(&tl, dot, 1.0), Vec3::new(2.0, 1.0, 0.0));
    for t in times(&tl, 300) {
        for h in [dot, line] {
            assert!(all_finite(&tl.eval_item(h, t).unwrap()), "at {t}");
        }
    }
}

#[test]
fn linking_to_collapsed_axes_does_not_panic() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.play(axes.anim().scale(0.0));
    let dot = sc.add(Dot::new(UP).pin(axes.at(2.0, 1.0)));
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    let other = sc.add(Dot::new(UP).pin(axes));
    sc.play(axes.anim().shift(UP));
    for h in [dot, line, other] {
        assert!(all_finite(sc.get(h)));
    }
}

#[test]
fn axes_that_collapse_in_one_dimension() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    sc.play(axes.anim().op(|_, k, out| {
        out.root_mut().stretch(1.0 - k, 0);
    }));
    assert_eq!(sc.get(axes).p2c(ORIGIN), None);
    // something of its own meanwhile
    sc.play((dot.anim().color(RED), line.anim().color(RED)));
    sc.set(axes, |a| *a = Axes::new());
    sc.play(axes.anim().shift(UP));
    let tl = sc.finish();
    for t in times(&tl, 90) {
        let now = tl.eval_item(axes, t).unwrap();
        let line = tl.eval_item(line, t).unwrap();
        assert_close(center(&tl, dot, t), now.c2p(P.0, P.1));
        assert_close(line.points[0], now.c2p(0.0, 0.0));
        assert_close(*line.points.last().unwrap(), now.c2p(1.0, 1.0));
        assert!((line.height() - 1.0).abs() < 1e-4, "at {t}");
    }
    // the size comes back whole
    let end = tl.eval_item(line, 3.0).unwrap();
    assert_close(end.points[0], UP);
    assert_close(*end.points.last().unwrap(), UR + UP);
}

#[test]
fn a_dot_on_a_number_line_on_collapsed_axes() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let line = sc.add(NumberLine::new().length(4.0).attach(axes));
    let dot = sc.add(Dot::new(ORIGIN).pin(line.at(3.0)));
    sc.play(GrowFromCenter::new(axes));
    sc.play(axes.anim().scale(0.0));
    sc.wait(0.5);
    sc.set(axes, |a| *a = Axes::new());
    sc.play(axes.anim().shift(UP));
    let tl = sc.finish();
    for t in times(&tl, 70) {
        assert_close(center(&tl, dot, t), tl.eval_item(line, t).unwrap().n2p(3.0));
    }
    // 4 / 12 of a unit for each one of the line
    assert_close(center(&tl, dot, 1.0), RIGHT);
    let middle = tl.eval_item(axes, 2.2).unwrap().c2p(1.0, 0.0);
    assert_close(center(&tl, dot, 2.2), middle);
    assert_close(center(&tl, dot, 3.5), RIGHT + UP);
}

// ---- Changing links ----

/// It has no center to measure a distance from: once it has points, its center
/// is what follows.
#[test]
fn an_item_without_points_can_be_pinned() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let item = sc.add(VItem::empty().pin(axes.at(P.0, P.1)));
    let other = sc.add(VItem::empty());
    sc.pin(other, axes.at(P.0, P.1));
    sc.pin(other, axes);
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    let at = sc.get(axes).c2p(P.0, P.1);
    for h in [item, other] {
        assert!(sc.get(h).points.is_empty());
        sc.set(h, |v| *v = Dot::new(at).into());
    }
    sc.play(axes.anim().x_range(-6.0..=6.0, 1.0).shift(UP));
    for h in [item, other] {
        assert_close(sc.get(h).center(), sc.get(axes).c2p(P.0, P.1));
    }
}

#[test]
fn detach_keeps_the_place() {
    let (mut sc, axes, dot) = pinned();
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    let seen = sc.get(dot).clone();
    sc.detach(dot);
    assert_eq!(*sc.get(dot), seen);
    sc.play(axes.anim().shift(UP));
    assert_eq!(*sc.get(dot), seen);
    sc.detach(dot); // nothing to do
    let tl = sc.finish();
    assert_eq!(tl.eval_item(dot, 1.5).unwrap(), seen);
    let now = tl.eval_item(axes, 0.5).unwrap();
    assert_close(center(&tl, dot, 0.5), now.c2p(P.0, P.1));
}

#[test]
fn relink_replaces() {
    let (mut sc, axes, dot) = pinned();
    let other = sc.add(Axes::new());
    sc.play(axes.anim().shift(UP));
    let seen = sc.get(dot).clone();
    sc.pin(dot, other);
    assert_eq!(*sc.get(dot), seen);
    sc.play(axes.anim().shift(UP));
    assert_eq!(*sc.get(dot), seen);
    sc.play(other.anim().shift(LEFT));
    assert_close(sc.get(dot).center(), seen.center() + LEFT);
    // from pinned to attached
    let width = sc.get(dot).width();
    sc.attach(dot, other);
    sc.play(other.anim().scale(2.0));
    assert!((sc.get(dot).width() - 2.0 * width).abs() < 1e-4);
}

#[test]
fn hidden_items_can_be_linked() {
    let mut sc = scene();
    let axes = sc.add_hidden(Axes::new());
    let dot = sc.add_hidden(Dot::new(ORIGIN).pin(axes.at(P.0, P.1)));
    let gone = sc.add(Dot::new(ORIGIN).pin(axes.at(P.0, P.1)));
    sc.remove(gone);
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    sc.play(axes.anim().shift(UP));
    sc.wait(1.0);
    sc.play(FadeIn::new(dot));
    let want = sc.get(axes).c2p(P.0, P.1);
    for h in [dot, gone] {
        assert_close(sc.get(h).center(), want);
    }
    sc.show(gone);
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [0.0, 0.5, 1.0, 1.5, 2.0, 2.9] {
        assert!(tl.eval_item(dot, t).is_none(), "visible at {t}");
        assert!(tl.eval_item(gone, t).is_none(), "visible at {t}");
    }
    assert_close(center(&tl, dot, 3.5), want);
    assert_close(center(&tl, gone, 4.5), want);
}

#[test]
fn hidden_parts_stay_hidden() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(0.2)].attach(axes));
    sc.remove(g.part(&[1]));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    sc.play(axes.anim().shift(UP));
    sc.wait(0.5);
    let tl = sc.finish();
    for t in [0.5, 1.0, 1.5, 2.2] {
        let g = tl.eval_item(g, t).unwrap();
        assert_eq!(g.children[1].stroke.paint.color().3, 0.0);
        assert_eq!(g.children[0].stroke.paint.color().3, 1.0);
    }
}

// ---- Updaters and simulations ----

#[test]
fn links_and_updaters() {
    let (mut sc, axes, dot) = pinned();
    let lift = sc.add(ValueTracker::new(0.0));
    sc.always(dot, move |d, cx| {
        // the updater gets the item where the axes have taken it
        let want = cx.get(axes).c2p(P.0, P.1);
        assert!((d.center() - want).length() < 1e-4);
        d.shift(UP * cx.value(lift));
    });
    sc.play((axes.anim().x_range(0.0..=5.0, 1.0), lift.anim().value(1.0)));
    sc.play(axes.anim().shift(LEFT));
    let seen = sc.get(dot).clone();
    assert_close(
        seen.center(),
        sc.get(axes).c2p(P.0, P.1) + Vec3::new(0.0, 1.0, 0.0),
    );
    sc.clear_updaters(dot);
    assert_eq!(*sc.get(dot), seen);
    // what the updater did is now its own, and the link goes on
    sc.play(axes.anim().shift(RIGHT));
    assert_close(sc.get(dot).center(), seen.center() + RIGHT);
    let tl = sc.finish();
    for t in times(&tl, 30) {
        assert!(tl.frame_at(t).is_ok());
    }
}

#[test]
fn simulated_item_with_link() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(0.0, 0.0)));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0));
    let start = sc.get(dot).center();
    let sim = sc.simulate(dot, |d, _, dt| {
        d.shift(RIGHT * dt);
    });
    let before = sc.get(axes).clone();
    // plays of other items while it runs and after it has stopped
    sc.play(axes.anim().shift(UP));
    sc.play(axes.anim().x_range(0.0..=8.0, 2.0));
    sc.stop_simulation(sim);
    sc.play(axes.anim().scale(0.5));
    sc.play(axes.anim().shift(DOWN));
    let tl = sc.finish();
    for i in 0..=40 {
        let s = i as f32 * 0.1;
        let own = start + RIGHT * s.min(2.0);
        let c = before.p2c(own).unwrap();
        let now = tl.eval_item(axes, 1.0 + s).unwrap();
        let at = center(&tl, dot, 1.0 + s);
        assert!((at - now.c2p(c.0, c.1)).length() < 1e-3, "at {s}: {at}");
    }
}

#[test]
fn simulated_axes_are_followed() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(P.0, P.1)));
    let sim = sc.simulate(axes, |a, _, dt| {
        a.root_mut().shift(UP * dt);
    });
    sc.wait(1.0);
    sc.stop_simulation(sim);
    sc.wait(1.0);
    let tl = sc.finish();
    for t in times(&tl, 20) {
        let now = tl.eval_item(axes, t).unwrap();
        assert_close(center(&tl, dot, t), now.c2p(P.0, P.1));
    }
    assert_close(center(&tl, dot, 2.0), Vec3::new(2.0, 2.0, 0.0));
}

#[test]
#[should_panic(expected = "fernim: cannot animate or change VItem#1 at 0s while it is simulated")]
fn linking_a_simulated_item_panics() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN));
    sc.simulate(dot, |_, _, _| {});
    sc.pin(dot, axes);
}

// ---- Errors ----

#[test]
#[should_panic(expected = "fernim: VItem#1[0] is a part; link its item instead")]
fn linking_a_part_panics() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let g = sc.add(vgroup![Square::new(1.0)]);
    let part = sc.resolve(g.part(&[0]));
    sc.attach(part, axes);
}

#[test]
fn link_cycle_is_an_error() {
    let mut sc = scene();
    let a = sc.add(NumberLine::new());
    let b = sc.add(NumberLine::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(b.at(1.0)));
    sc.name(a, "a");
    sc.name(b, "b");
    sc.attach(a, b);
    sc.attach(b, a);
    // recording goes on
    sc.play((a.anim().shift(UP), dot.anim().move_to(b.at(2.0))));
    sc.set(b, |b| b.set_range(0.0..=1.0, 1.0));
    sc.play(b.anim().range(0.0..=4.0, 1.0));
    sc.detach(dot);
    let tl = sc.finish();
    for t in [0.0, 0.5, 1.5] {
        assert_eq!(
            tl.frame_at(t),
            Err(EvalError::Cycle {
                items: vec!["a".into(), "b".into()]
            })
        );
    }
}

#[test]
fn an_item_linked_to_itself_is_an_error() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.attach(axes, axes);
    sc.play(axes.anim().shift(UP));
    assert!(matches!(
        sc.finish().frame_at(0.5),
        Err(EvalError::Cycle { .. })
    ));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn foreign_handle_panics() {
    let axes = scene().add(Axes::new());
    scene().add(Dot::new(ORIGIN).pin(axes.at(0.0, 0.0)));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn foreign_system_panics() {
    let axes = scene().add(Axes::new());
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    sc.attach(dot, axes);
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn moving_to_a_foreign_coordinate_panics() {
    let axes = scene().add(Axes::new());
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    sc.play(dot.anim().move_to(axes.at(0.0, 0.0)));
}

// ---- Evaluation ----

#[test]
fn earlier_frames_do_not_change() {
    type Step = fn(&mut Scene, Handle<Axes>, Handle<VItem>, Handle<VItem>);
    let steps: [Step; 14] = [
        |sc, a, _, _| sc.play(a.anim().x_range(0.0..=5.0, 1.0)),
        |sc, _, d, _| sc.play(d.anim().shift(RIGHT)),
        |sc, a, d, l| sc.play((a.anim().rotate(0.3), d.anim().shift(UP), Create::new(l))),
        |sc, a, _, _| {
            sc.set(a, |a| a.set_y_range(0.0..=1.0, 0.5));
            sc.wait(0.3);
        },
        |sc, a, d, _| sc.play(d.anim().move_to(a.at(1.0, 1.0))),
        |sc, _, d, _| sc.always(d, |d, cx| _ = d.shift(UP * cx.t_local())),
        |sc, a, _, _| sc.play(a.anim().scale(0.0)),
        |sc, _, d, _| {
            sc.clear_updaters(d);
            sc.wait(0.2);
        },
        |sc, a, _, _| {
            sc.set(a, |a| *a = Axes::new());
            sc.wait(0.2);
        },
        |sc, a, _, l| {
            sc.pin(l, a);
            sc.play(a.anim().scale(0.5));
        },
        |sc, a, d, l| sc.play((ReplacementTransform::new(l, d), a.anim().shift(UP))),
        |sc, _, d, _| sc.detach(d),
        |sc, a, _, l| sc.play((a.anim().shift(LEFT), FadeIn::new(l))),
        |sc, a, _, _| sc.play(a.anim().x_range(-5.0..=5.0, 1.0)),
    ];
    let run = |n: usize| {
        let (mut sc, axes, dot) = pinned();
        let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
        for step in &steps[..n] {
            step(&mut sc, axes, dot, line);
        }
        sc.finish()
    };
    let full = run(steps.len());
    for n in 1..steps.len() {
        let short = run(n);
        for k in 0..short.frame_count() {
            let t = short.frame_time(k);
            // `n` steps end at the last instant, which the next one can change
            if t < short.duration() - 1e-4 {
                assert_eq!(short.frame_at(t), full.frame_at(t), "{n} steps, at {t}");
            }
        }
    }
}

#[test]
fn get_matches_render() {
    let (mut sc, axes, dot) = pinned();
    let line = sc.add(Line::new(ORIGIN, UR).attach(axes));
    let label = sc.add(vgroup![Square::new(0.3), Circle::new(0.1)]);
    sc.set(label, |l| {
        l.shift(Vec3::new(2.0, 1.5, 0.0));
    });
    sc.pin(label, axes.at(P.0, P.1));
    let pair = sc.resolve(label.parts(&[&[1], &[0]]));
    let items = [dot, line, label, pair];
    let mut seen = Vec::new();
    let mut check = |sc: &mut Scene| {
        for h in items {
            seen.push((sc.time(), h, sc.get(h).clone()));
        }
        // the next step may change the state at once
        sc.wait(0.1);
    };
    check(&mut sc);
    sc.play(axes.anim().x_range(-10.0..=10.0, 5.0).shift(UP));
    check(&mut sc);
    sc.play((
        dot.anim().move_to(axes.at(3.0, 2.0)),
        label.part(&[1]).anim().color(RED).shift(UP),
        axes.anim().y_range(0.0..=1.0, 0.5),
    ));
    check(&mut sc);
    sc.set(axes, |a| a.set_x_range(1.0..=2.0, 0.5));
    check(&mut sc);
    sc.set(line, |l| {
        l.scale_about(2.0, ORIGIN);
    });
    check(&mut sc);
    sc.always(axes, |a, cx| {
        a.root_mut().shift(UP * cx.t_local());
    });
    sc.wait(0.5);
    check(&mut sc);
    sc.play((Create::new(line), Indicate::new(label)));
    check(&mut sc);
    sc.play(axes.anim().rotate(0.4).x_range(0.0..=9.0, 3.0));
    check(&mut sc);
    sc.clear_updaters(axes);
    sc.detach(line);
    sc.play(axes.anim().scale(0.0));
    check(&mut sc);
    let tl = sc.finish();
    for (t, h, state) in seen {
        assert_eq!(tl.eval_item(h, t).unwrap(), state, "at {t}");
    }
}

#[test]
fn frames_do_not_depend_on_the_order_or_the_thread() {
    let (mut sc, axes, dot) = pinned();
    sc.add(Line::new(ORIGIN, UR).attach(axes));
    for i in 1..4 {
        sc.play((
            axes.anim().x_range(0.0..=i as f32, 1.0).rotate(0.2),
            dot.anim().shift(UP * 0.2),
        ));
    }
    let tl = sc.finish();
    let frames: Vec<Frame> = times(&tl, 40)
        .iter()
        .map(|t| tl.frame_at(*t).unwrap())
        .collect();
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                for f in frames.iter().rev() {
                    assert_eq!(tl.frame_at(f.time).unwrap(), *f);
                }
            });
        }
    });
}

#[test]
fn the_axes_are_drawn_once_per_frame() {
    let calls = |dots: usize| {
        let count = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&count);
        let mut sc = scene();
        let axes = sc.add(Axes::new().numbers_with(move |_, _| {
            c.fetch_add(1, Ordering::Relaxed);
            Square::new(0.1).into()
        }));
        for i in 0..dots {
            sc.add(Dot::new(ORIGIN).pin(axes.at(i as f32, 0.0)));
        }
        sc.play(axes.anim().x_range(0.0..=20.0, 1.0));
        let tl = sc.finish();
        count.store(0, Ordering::Relaxed);
        tl.frame_at(0.5).unwrap();
        count.load(Ordering::Relaxed)
    };
    assert!(calls(0) > 0);
    assert_eq!(calls(30), calls(0));
}

// ---- Extending ----

/// A curve that counts how often it has been carried.
#[derive(Clone)]
struct Counted {
    root: VItem,
    follows: usize,
}

impl Item for Counted {
    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }
}

impl Visual for Counted {
    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
    fn follow(&mut self, change: &CoordChange) {
        assert_eq!(change.from().x_range(), (-6.0, 6.0));
        assert!((change.to().x_range().1 - 6.0).abs() > 0.1);
        self.root.apply_fn(&|p| change.apply(p));
        self.follows += 1;
    }
}

/// What a graph will be: made from a map it is an item, and on a handle it
/// needs the scene.
struct Description<S>(S);

impl IntoItem for Description<CoordMap> {
    type Item = Counted;
    fn into_item(self) -> Counted {
        Counted {
            root: Line::new(self.0.c2p(ORIGIN), self.0.c2p(UR)).into(),
            follows: 0,
        }
    }
}

impl Addable for Description<Handle<Axes>> {
    type Item = Counted;
    fn add_to(self, scene: &mut Scene, visible: bool) -> Handle<Counted> {
        let map = scene.get(self.0).coord_map();
        Description(map).attach(self.0).add_to(scene, visible)
    }
}

#[test]
fn descriptions_and_items_that_follow_in_their_own_way() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let map = sc.get(axes).coord_map();
    let loose = sc.add(Description(map));
    let shown = sc.add(Description(axes));
    let hidden = sc.add_hidden(Description(axes));
    sc.play(axes.anim().x_range(0.0..=5.0, 1.0).rate(linear));
    assert_eq!(sc.get(shown).follows, 1);
    assert_eq!(sc.get(loose).follows, 0);
    let now = sc.get(axes).c2p(1.0, 1.0);
    assert_close(*sc.get(hidden).root.points.last().unwrap(), now);
    let tl = sc.finish();
    // not called if the axes are still where they were
    assert_eq!(tl.eval_item(shown, 0.0).unwrap().follows, 0);
    assert_eq!(tl.eval_item(shown, 0.5).unwrap().follows, 1);
    assert!(tl.eval_item(hidden, 0.5).is_none());
}
