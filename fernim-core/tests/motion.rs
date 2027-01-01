//! `MoveAlongPath`, `Swap` and `Cycle`.

mod curve;

use curve::bezier;
use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

fn center<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> Vec3 {
    let v = tl.eval_item(h, t).expect("it is seen");
    v.root().center()
}

/// The last point drawn of `h`.
fn tip<T: Visual>(tl: &Timeline, h: Handle<T>, t: f32) -> Option<Vec3> {
    let v = tl.eval_item(h, t).expect("it is seen");
    v.root().curves().last().copied()
}

/// `n + 1` instants of the first second.
fn instants(n: usize) -> impl Iterator<Item = f32> {
    (0..=n).map(move |i| i as f32 / n as f32)
}

/// The centers of a dot that goes along `path` in one second, at `n + 1` instants.
fn along(path: impl IntoItem<Item = VItem>, even: bool, n: usize) -> Vec<Vec3> {
    let mut sc = scene();
    let path = sc.add_hidden(path.into_item());
    let dot = sc.add(Dot::new(UR * 3.0));
    let mut go = MoveAlongPath::new(dot, path).rate(linear);
    if even {
        go = go.even_speed();
    }
    sc.play(go);
    let tl = sc.finish();
    let out: Vec<Vec3> = instants(n).map(|t| center(&tl, dot, t)).collect();
    assert!(out.iter().all(|p| p.is_finite()), "{out:?}");
    out
}

/// A cubic from `LEFT` to `RIGHT` that starts slowly.
fn uneven_line() -> VItem {
    let mut v = VItem::empty();
    v.start_new_path(LEFT);
    v.add_cubic_bezier_curve_to(LEFT * 0.95, LEFT * 0.8, RIGHT);
    v
}

// ---- MoveAlongPath ----

#[test]
fn dot_is_at_the_tip_of_create() {
    let paths = [
        FunctionGraph::new(f32::sin).into_item(),
        Circle::new(2.0).into_item(),
        // at the middle, one ring ends and the other starts
        Annulus::new(1.0, 2.0).into_item(),
        uneven_line(),
    ];
    for path in paths {
        for rate in [Rate::new(smooth), Rate::new(linear)] {
            let mut sc = scene();
            let path = sc.add_hidden(path.clone());
            let dot = sc.add(Dot::new(ORIGIN));
            sc.play((
                Create::new(path).rate(rate.clone()),
                MoveAlongPath::new(dot, path).rate(rate),
            ));
            let first = sc.get(path).points[0];
            let tl = sc.finish();
            for t in instants(20) {
                near(center(&tl, dot, t), tip(&tl, path, t).unwrap_or(first));
            }
        }
    }
}

#[test]
fn both_have_the_same_rate_by_default() {
    let mut sc = scene();
    let path = sc.add_hidden(Circle::new(2.0));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.play((Create::new(path), MoveAlongPath::new(dot, path)));
    assert_eq!(sc.time(), 1.0);
    let tl = sc.finish();
    near(center(&tl, dot, 0.3), tip(&tl, path, 0.3).unwrap());
}

/// The distances between the points, over what they would be if they were all equal.
fn steps(points: &[Vec3]) -> Vec<f32> {
    let steps: Vec<f32> = points.windows(2).map(|p| p[0].distance(p[1])).collect();
    let mean = steps.iter().sum::<f32>() / steps.len() as f32;
    steps.into_iter().map(|s| s / mean).collect()
}

#[test]
fn even_speed_is_even() {
    let is_even = |points: &[Vec3]| steps(points).iter().all(|s| (s - 1.0).abs() < 0.01);
    // 20 steps of half a unit, so that none of them goes around a corner
    let rectangle = Rectangle::new(4.0, 1.0);
    assert!(is_even(&along(rectangle.clone(), true, 20)));
    assert!(!is_even(&along(rectangle, false, 20)));
    assert!(is_even(&along(uneven_line(), true, 50)));
    assert!(!is_even(&along(uneven_line(), false, 50)));
}

#[test]
fn path_and_dot_follow_the_axes() {
    for axes_first in [false, true] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let line = Polyline::new(vec![ORIGIN, Vec3::new(1.0, 2.0, 0.0), RIGHT * 3.0]);
        let path = sc.add_hidden(line.attach(axes));
        let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(-1.0, 1.0)));
        let go = (Create::new(path), MoveAlongPath::new(dot, path));
        let zoom = axes.anim().x_range(-2.0..=4.0, 1.0).y_range(0.0..=9.0, 3.0);
        if axes_first {
            sc.play((zoom, go));
        } else {
            sc.play((go, zoom));
        }
        assert!((sc.get(path).points[0] - ORIGIN).length() > 1.0);
        let tl = sc.finish();
        for t in instants(20).skip(1) {
            near(center(&tl, dot, t), tip(&tl, path, t).unwrap());
        }
    }
}

/// A graph is drawn again for the new range, and the dot goes on over it.
#[test]
fn dot_stays_on_a_graph_whose_range_changes() {
    let mut sc = scene();
    let axes = sc.add(Axes::new().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0));
    let curve = sc.add(axes.plot(|x| x * x));
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(0.0, 0.0)));
    sc.play((
        MoveAlongPath::new(dot, curve).rate(linear),
        axes.anim()
            .x_range(-4.0..=4.0, 1.0)
            .y_range(0.0..=16.0, 4.0),
    ));
    let tl = sc.finish();
    for t in instants(20) {
        let axes = tl.eval_item(axes, t).unwrap();
        let (x, y) = axes.p2c(center(&tl, dot, t)).unwrap();
        assert!((x - (4.0 * t - 2.0)).abs() < 1e-3, "{x} at {t}");
        assert!((y - x * x).abs() < 0.01, "({x}, {y}) at {t}");
    }
}

/// The axes have changed in the same `play` when the dot starts to move.
#[test]
fn path_on_axes_that_have_just_changed() {
    let line = || Polyline::new(vec![ORIGIN, Vec3::new(1.0, 2.0, 0.0), RIGHT * 3.0]);
    type Link = fn(&mut Scene, Handle<Axes>) -> Handle<VItem>;
    let dots: [Link; 4] = [
        |sc, axes| sc.add(Dot::new(UP).pin(axes)),
        |sc, axes| sc.add(Dot::new(UP).attach(axes)),
        |sc, _| sc.add(Dot::new(UP)),
        |sc, axes| {
            // pinned at some distance of its center
            let h = sc.add(Dot::new(UP));
            sc.pin(h, axes.at(0.5, 0.5));
            h
        },
    ];
    for (i, dot) in dots.into_iter().enumerate() {
        for attached in [true, false] {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let dot = dot(&mut sc, axes);
            let path = if attached {
                sc.add(line().attach(axes))
            } else {
                sc.add(line())
            };
            sc.play(Succession::new(vec![
                axes.anim().x_range(-2.0..=4.0, 1.0).shift(UP).boxed(),
                MoveAlongPath::new(dot, path).rate(linear).boxed(),
            ]));
            let seen = sc.get(path).clone();
            let tl = sc.finish();
            for t in instants(10) {
                let (got, want) = (center(&tl, dot, 1.0 + t), seen.point_from_proportion(t));
                assert!((got - want).length() < 1e-4, "dot {i}: {got} is not {want}");
            }
        }
    }
}

/// Something pinned while the axes are squashed does not follow them until the next
/// `play`.
#[test]
fn dot_pinned_to_squashed_axes() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.set(axes, |a| {
        a.root_mut().scale_about(0.0, ORIGIN);
    });
    let dot = sc.add(Dot::new(UP).pin(axes));
    sc.play(Succession::new(vec![
        Transform::new(axes, Axes::new()).boxed(),
        MoveAlongPath::new(dot, Line::new(LEFT, UR)).boxed(),
    ]));
    near(sc.get(dot).center(), UR);
    near(center(&sc.finish(), dot, 1.0), LEFT);
}

/// What starts to change the path in the same instant does not count, in any order.
#[test]
fn path_is_the_one_before_the_animation() {
    type Change = fn(Handle<VItem>) -> Box<dyn Animation>;
    let changes: [Change; 6] = [
        |path| path.anim().shift(UP * 2.0).boxed(),
        |path| path.part(&[]).anim().shift(UP * 2.0).boxed(),
        |path| Create::new(path).rate(there_and_back).boxed(),
        |path| Uncreate::new(path).boxed(),
        |path| Transform::new(path, Circle::new(2.0)).boxed(),
        |path| ReplacementTransform::new(path, Circle::new(2.0)).boxed(),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        for waits in [false, true] {
            for change_first in [false, true] {
                let mut sc = scene();
                let path = sc.add(Line::new(LEFT, RIGHT));
                let dot = sc.add(Dot::new(ORIGIN));
                let later = |anim: Box<dyn Animation>| {
                    let wait = Wait(if waits { 0.7 } else { 0.0 });
                    Succession::new(vec![wait.boxed(), anim])
                };
                let change = later(change(path));
                let go = later(MoveAlongPath::new(dot, path).rate(there_and_back).boxed());
                if change_first {
                    sc.play((change, go));
                } else {
                    sc.play((go, change));
                }
                let tl = sc.finish();
                let start = if waits { 0.7 } else { 0.0 };
                for (t, want) in [(0.0, LEFT), (0.5, RIGHT), (1.0, LEFT)] {
                    let got = center(&tl, dot, start + t);
                    assert!((got - want).length() < 1e-4, "change {i}: {got} at {t}");
                }
            }
        }
    }
}

/// What had started before counts as finished, also if it has not.
#[test]
fn path_that_was_changed_before() {
    let moved = |from: f32| {
        let mut sc = scene();
        let path = sc.add(Line::new(LEFT, RIGHT));
        let dot = sc.add(Dot::new(ORIGIN));
        let changes = Succession::new(vec![
            path.anim().shift(UP).boxed(),
            path.anim().shift(UP).boxed(),
        ]);
        let go = MoveAlongPath::new(dot, path).rate(linear).boxed();
        sc.play((changes, Succession::new(vec![Wait(from).boxed(), go])));
        center(&sc.finish(), dot, from)
    };
    near(moved(0.0), LEFT);
    near(moved(0.5), LEFT + UP);
    near(moved(1.0), LEFT + UP);
    near(moved(1.5), LEFT + UP * 2.0);
    near(moved(2.0), LEFT + UP * 2.0);

    // and with what it leaves at its end
    let mut sc = scene();
    let path = sc.add(Line::new(LEFT, RIGHT));
    let dot = sc.add(Dot::new(ORIGIN));
    sc.play(Succession::new(vec![
        Transform::new(path, Line::new(UL, UR)).boxed(),
        MoveAlongPath::new(dot, path).boxed(),
        Uncreate::new(path).boxed(),
        MoveAlongPath::new(dot, path).boxed(),
    ]));
    let tl = sc.finish();
    for (t, want) in [(1.0, UL), (2.0, UR), (3.0, UL), (4.0, UR)] {
        near(center(&tl, dot, t), want);
    }
}

/// The item that has the path as a part changes with it.
#[test]
fn path_in_a_group_that_moves() {
    for group_first in [false, true] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let line = Line::new(LEFT, RIGHT).into_item();
        let g = sc.add(vgroup![line, Square::new(1.0)].attach(axes));
        let dot = sc.add(Dot::new(ORIGIN).pin(axes));
        let go = MoveAlongPath::new(dot, g.part(&[0]));
        let up = g.anim().shift(UP);
        if group_first {
            sc.play((up, go));
        } else {
            sc.play((go, up));
        }
        near(sc.get(dot).center(), RIGHT);
        near(center(&sc.finish(), dot, 0.0), LEFT);
    }
}

type Along = fn(&mut Scene, Handle<Axes>) -> (Target<VItem>, Target<VItem>);

/// A dot and a line from `LEFT` to `UR`, all of it linked to the axes.
const ON_AXES: [Along; 5] = [
    |sc, axes| {
        let path = sc.add(Line::new(LEFT, UR).attach(axes));
        let dot = sc.add(Dot::new(UP).attach(axes));
        (dot.into_target(), path.into_target())
    },
    |sc, axes| {
        let path = sc.add(Line::new(LEFT, UR).attach(axes));
        let dot = sc.add(Dot::new(UP).pin(axes));
        (dot.into_target(), path.into_target())
    },
    |sc, axes| {
        let path = sc.add(Line::new(LEFT, UR).attach(axes));
        let dot = sc.add(Dot::new(UP));
        sc.pin(dot, axes.at(0.5, 0.5));
        (dot.into_target(), path.into_target())
    },
    |sc, axes| {
        let g = sc.add(vgroup![Line::new(LEFT, UR), Dot::new(UP)].attach(axes));
        (g.part(&[1]), g.part(&[0]))
    },
    |sc, axes| {
        let g = sc.add(vgroup![Line::new(LEFT, UR), Dot::new(UP)].pin(axes));
        (g.part(&[1]), g.part(&[0]))
    },
];

/// Axes that start as a point take the dot and its path with them as they grow.
#[test]
fn path_on_axes_that_grow() {
    for (i, on_axes) in ON_AXES.into_iter().enumerate() {
        for axes_first in [false, true] {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let (dot, path) = on_axes(&mut sc, axes);
            let (dot, path) = (sc.resolve(dot), sc.resolve(path));
            let at = sc.get(path).center();
            let go = MoveAlongPath::new(dot, path).rate(linear);
            let grow = GrowFromCenter::new(axes);
            if axes_first {
                sc.play((grow, go));
            } else {
                sc.play((go, grow));
            }
            near(sc.get(path).center(), at);
            let end = sc.get(dot).center();
            assert!((end - UR).length() < 1e-4, "{i}: {end}");
            let tl = sc.finish();
            for t in instants(10) {
                let (Some(dot), Some(path)) = (tl.eval_item(dot, t), tl.eval_item(path, t)) else {
                    panic!("{i}: they are not seen at {t}");
                };
                let got = dot.center();
                assert!(got.is_finite());
                // the third one keeps its distance to the axes
                let want = path.point_from_proportion(t);
                assert!(i == 2 || (got - want).length() < 1e-4, "{i} at {t}: {got}");
            }
        }
    }
}

/// Only the axes of the dot are a point when it starts. The path is where it is seen.
#[test]
fn path_on_other_axes_than_those_that_grow() {
    let mut sc = scene();
    let (small, other) = (sc.add(Axes::new()), sc.add(Axes::new()));
    let path = sc.add(Line::new(LEFT, UR).attach(other));
    let dot = sc.add(Dot::new(UP).attach(small));
    let go = MoveAlongPath::new(dot, path).boxed();
    sc.play(Succession::new(vec![
        other.anim().shift(UP).boxed(),
        vec![GrowFromCenter::new(small).boxed(), go].boxed(),
    ]));
    near(sc.get(dot).center(), UR + UP);
}

#[test]
fn path_on_squashed_axes_that_come_back() {
    for (i, on_axes) in ON_AXES.into_iter().enumerate() {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let (dot, path) = on_axes(&mut sc, axes);
        let dot = sc.resolve(dot);
        sc.play(axes.anim().scale(0.0));
        sc.play(MoveAlongPath::new(dot, path));
        sc.play(Transform::new(axes, Axes::new()));
        let end = sc.get(dot).center();
        assert!((end - UR).length() < 1e-4, "{i}: {end}");
    }
}

#[test]
fn part_of_a_pinned_item_goes_along_a_path() {
    for shifted_before in [false, true] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let g = sc.add(vgroup![Square::new(1.0), Dot::new(UP)].pin(axes.at(1.0, 1.0)));
        sc.play(axes.anim().x_range(-2.0..=4.0, 1.0));
        let square = sc.get(g).children[0].center();
        let go = MoveAlongPath::new(g.part(&[1]), Line::new(LEFT, UR)).boxed();
        let by = if shifted_before { DOWN } else { ORIGIN };
        sc.play(Succession::new(vec![axes.anim().shift(by).boxed(), go]));
        near(sc.get(g).children[1].center(), UR);
        near(sc.get(g).children[0].center(), square + by);
        let g = sc.finish().eval_item(g, 2.0).unwrap();
        near(g.children[1].center(), LEFT);
    }
}

/// The box of what is attached has another center when it turns.
#[test]
fn triangle_on_axes_that_have_turned() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let h = sc.add(Triangle::new(0.5).attach(axes));
    sc.play(Succession::new(vec![
        axes.anim().rotate(0.5).boxed(),
        MoveAlongPath::new(h, Line::new(LEFT, UR)).boxed(),
    ]));
    near(sc.get(h).center(), UR);
    near(center(&sc.finish(), h, 1.0), LEFT);
}

#[test]
fn hidden_path_works_and_stays_hidden() {
    let mut sc = scene();
    let path = sc.add_hidden(Line::new(LEFT, RIGHT));
    let dot = sc.add_hidden(Dot::new(ORIGIN));
    sc.play(MoveAlongPath::new(dot, path).rate(linear));
    // also when both are new
    sc.play(MoveAlongPath::new(Dot::new(UP), Line::new(LEFT, RIGHT)));
    sc.wait(1.0);
    near(sc.get(dot).center(), RIGHT);
    let tl = sc.finish();
    near(center(&tl, dot, 0.25), LEFT * 0.5);
    let drawn = [0.5, 1.5, 2.5].map(|t| tl.frame_at(t).unwrap().items.len());
    assert_eq!(drawn, [1, 2, 2]);
}

#[test]
fn part_of_a_group_as_a_path() {
    let mut sc = scene();
    let g = sc.add(vgroup![Circle::new(1.0), Line::new(UP, UR), Dot::new(DOWN)]);
    sc.play(MoveAlongPath::new(g.part(&[2]), g.part(&[1])).rate(linear));
    near(sc.get(g).children[2].center(), UR);
    near(sc.get(g).children[1].center(), UP + RIGHT * 0.5);
    near(sc.get(g).children[0].center(), ORIGIN);
    let tl = sc.finish();
    let half = tl.eval_item(g, 0.5).unwrap();
    near(half.children[2].center(), UP + RIGHT * 0.5);
}

/// The curves of the whole family, one after another.
#[test]
fn path_of_a_family() {
    let mut path = Line::new(ORIGIN, RIGHT).into_item();
    path.add(vgroup![Line::new(UP, UL), Line::new(DOWN, DL)]);
    path.add(Line::new(UP, UR).into_item());
    let got = along(path, false, 8);
    let want = [ORIGIN, RIGHT * 0.5, RIGHT, UP + LEFT * 0.5, UL];
    for (got, want) in got.iter().zip(want) {
        near(*got, want);
    }
    near(got[5], DOWN + LEFT * 0.5);
    near(got[8], UR);
}

#[test]
fn dashed_line_as_a_path() {
    let dashed = DashedLine::new(LEFT, RIGHT)
        .dash_length(0.5)
        .dash_ratio(0.5);
    let last = *dashed.clone().build().children[3].points.last().unwrap();
    for even in [false, true] {
        let got = along(dashed.clone(), even, 40);
        near(got[0], LEFT);
        near(got[40], last);
        assert!(got.windows(2).all(|p| p[0].x < p[1].x + 1e-5), "{got:?}");
        assert!(got.iter().all(|p| p.y.abs() < 1e-5));
    }
}

#[test]
fn closed_path_ends_where_it_starts() {
    for even in [false, true] {
        let got = along(Circle::new(2.0), even, 40);
        near(got[0], RIGHT * 2.0);
        near(got[10], UP * 2.0);
        near(got[40], RIGHT * 2.0);
        assert!(got.iter().all(|p| (p.length() - 2.0).abs() < 1e-2));
    }
}

#[test]
fn path_without_length() {
    let point = |p: Vec3| Line::new(p, p).into_item();
    for even in [false, true] {
        for got in along(point(UL), even, 10) {
            near(got, UL);
        }
        // two points, and curves without length around another one
        let got = along(vgroup![point(UL), point(DR)], even, 10);
        near(got[0], UL);
        near(got[10], DR);
        let parts = vgroup![point(UL), Line::new(LEFT, RIGHT), point(DR)];
        let got = along(parts, even, 10);
        near(got[5], ORIGIN);
        near(got[10], DR);
    }
}

/// The first piece that is measured has no length: `f32` rounds it away.
#[test]
fn path_that_starts_very_slowly() {
    let from = RIGHT * 1000.0;
    let mut path = VItem::empty();
    path.start_new_path(from);
    path.add_cubic_bezier_curve_to(from, from, from + RIGHT);
    let got = along(path, true, 10);
    assert!((got[0] - from).length() < 1e-3, "{}", got[0]);
    assert!((got[5] - from - RIGHT * 0.5).length() < 1e-2, "{}", got[5]);
}

#[test]
fn play_without_duration() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let square = sc.add(Square::new(1.0));
    sc.play(MoveAlongPath::new(dot, Line::new(LEFT, UP)).duration(0.0));
    near(sc.get(dot).center(), UP);
    sc.play(Swap::new(dot, square).duration(0.0));
    near(sc.get(dot).center(), ORIGIN);
    near(sc.get(square).center(), UP);
    sc.wait(1.0);
    near(center(&sc.finish(), dot, 0.5), ORIGIN);
}

#[test]
#[should_panic(expected = "fernim: VItem#1 has no curves")]
fn path_without_curves_panics() {
    let mut sc = scene();
    let dot = sc.add(Dot::new(ORIGIN));
    let path = sc.add(vgroup![Dots::new([LEFT, RIGHT])]);
    sc.play(MoveAlongPath::new(dot, path));
}

#[test]
fn overshooting_rate_stays_on_the_path() {
    for even in [false, true] {
        let mut sc = scene();
        let dot = sc.add(Dot::new(ORIGIN));
        let mut go = MoveAlongPath::new(dot, Line::new(LEFT, RIGHT)).rate(|t: f32| 3.0 * t - 1.0);
        if even {
            go = go.even_speed();
        }
        sc.play(go);
        near(sc.get(dot).center(), RIGHT);
        let tl = sc.finish();
        for (t, want) in [(0.0, LEFT), (0.2, LEFT), (0.5, ORIGIN), (0.8, RIGHT)] {
            near(center(&tl, dot, t), want);
        }
    }
}

/// Moving is not a change of shape: the rest of the item, and what draws it, is kept.
#[test]
fn moved_item_is_only_shifted() {
    let mut sc = scene();
    let axes = Axes::new().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0);
    let axes = sc.add(axes);
    let curve = sc.add(axes.plot(|x| x * x));
    let c = sc.get(curve).root().center();
    let way = sc.add_hidden(Line::new(c, c + UP));
    sc.play((
        axes.anim().x_range(-4.0..=4.0, 1.0).duration(2.0),
        Succession::new(vec![
            Wait(1.0).boxed(),
            MoveAlongPath::new(curve, way).boxed(),
        ]),
    ));
    // sampled again, it goes to the ends of the new range
    let end = *sc.get(curve).root().points.last().unwrap();
    let corner = sc.get(axes).c2p(4.0, 16.0);
    assert!(
        (end.x - corner.x).abs() < 2e-3,
        "{end} is not over {corner}"
    );

    let mut sc = scene();
    let label = vgroup![Square::new(1.0), Dot::new(RIGHT)].facing();
    let h = sc.add(label.clone());
    sc.play(MoveAlongPath::new(h, Line::new(UP, UL)));
    let by = UL - label.center();
    near(sc.get(h).pivot.unwrap(), label.pivot.unwrap() + by);
    let mut want = label;
    want.root_mut().shift(by);
    assert_eq!(
        sc.get(h).children[1].points.len(),
        want.children[1].points.len()
    );
    near(sc.get(h).children[1].points[0], want.children[1].points[0]);
}

#[test]
fn control_points_do_not_need_to_be_even() {
    let curve = [LEFT, LEFT * 0.95, LEFT * 0.8, RIGHT];
    for (t, got) in instants(10).zip(along(uneven_line(), false, 10)) {
        near(got, bezier(&curve, t));
    }
}

// ---- Swap ----

#[test]
fn swap_exchanges_centers() {
    let mut sc = scene();
    let (p, q) = (Vec3::new(-2.0, 1.0, 0.0), Vec3::new(3.0, -1.0, 2.0));
    let a = sc.add(Square::new(1.0).move_to(p));
    let b = sc.add(Triangle::new(1.0).move_to(q));
    let (was_a, was_b) = (sc.get(a).clone(), sc.get(b).clone());
    let (p, q) = (was_a.center(), was_b.center());
    sc.play(Swap::new(a, b).rate(linear));
    assert_eq!(sc.time(), 1.0);
    for (h, was, by) in [(a, &was_a, q - p), (b, &was_b, p - q)] {
        for (got, was) in sc.get(h).points.iter().zip(&was.points) {
            near(*got, *was + by);
        }
    }
    let tl = sc.finish();
    // a quarter of a turn: at the middle, half of the distance times tan(PI / 8)
    // to the side
    let flat = (q - p).truncate();
    let side = (flat.perp() * -0.5 * (PI / 8.0).tan()).extend(0.0);
    near(center(&tl, a, 0.5), (p + q) * 0.5 + side);
    near(center(&tl, b, 0.5), (p + q) * 0.5 - side);
}

#[test]
fn swapped_items_do_not_meet() {
    let run = |arc: Option<f32>| {
        let mut sc = scene();
        let a = sc.add(Square::new(1.0));
        let b = sc.add(Square::new(1.0).shift(RIGHT * 3.0));
        let mut swap = Swap::new(a, b);
        if let Some(arc) = arc {
            swap = swap.path_arc(arc);
        }
        sc.play(swap);
        let tl = sc.finish();
        let gap = instants(60).map(|t| {
            let away = (center(&tl, a, t) - center(&tl, b, t)).abs();
            away.x.max(away.y) - 1.0
        });
        gap.fold(f32::MAX, f32::min)
    };
    assert!(run(None) > 0.0);
    assert!(run(Some(0.0)) < 0.0, "in a straight line they do");
}

#[test]
#[should_panic(expected = "fernim: the angle of an arc")]
fn full_turn_in_a_swap_panics() {
    let mut sc = scene();
    let (a, b) = (sc.add(Square::new(1.0)), sc.add(Circle::new(1.0)));
    let _ = Swap::new(a, b).path_arc(TAU);
}

#[test]
fn swap_of_pinned_items() {
    // the zoom at the same time, and before in the same `play`
    for before in [false, true] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let a = sc.add(Dot::new(ORIGIN).pin(axes.at(1.0, 1.0)));
        let b = sc.add(Square::new(0.5).pin(axes.at(3.0, 2.0)));
        let loose = sc.add(Dot::new(UL));
        let zoom = axes.anim().x_range(-2.0..=4.0, 1.0).shift(DOWN);
        if before {
            let swap = Swap::new(a, b).boxed();
            sc.play(Succession::new(vec![zoom.boxed(), swap]));
        } else {
            sc.play((zoom, Swap::new(a, b)));
        }
        let at = |sc: &Scene, x, y| sc.get(axes).c2p(x, y);
        near(sc.get(a).center(), at(&sc, 3.0, 2.0));
        near(sc.get(b).center(), at(&sc, 1.0, 1.0));
        // they are still pinned
        sc.play(axes.anim().y_range(0.0..=9.0, 3.0));
        near(sc.get(a).center(), at(&sc, 3.0, 2.0));
        near(sc.get(b).center(), at(&sc, 1.0, 1.0));
        // and with one that is not
        sc.play(Swap::new(loose, a));
        near(sc.get(loose).center(), at(&sc, 3.0, 2.0));
        near(sc.get(a).center(), UL);
    }
}

/// One of them follows axes that have changed in the same `play`.
#[test]
fn swap_of_a_pinned_item_and_a_loose_one() {
    for pinned_first in [false, true] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(1.0, 1.0)));
        let loose = sc.add(Triangle::new(0.5).move_to(UL));
        let swap = if pinned_first {
            Swap::new(dot, loose)
        } else {
            Swap::new(loose, dot)
        };
        let zoom = axes.anim().x_range(-2.0..=4.0, 1.0).shift(DOWN).rotate(0.5);
        sc.play(Succession::new(vec![zoom.boxed(), swap.boxed()]));
        near(sc.get(dot).center(), UL);
        near(sc.get(loose).center(), sc.get(axes).c2p(1.0, 1.0));
    }
}

#[test]
#[should_panic(expected = "at the same time")]
fn swap_of_an_item_with_itself_panics() {
    let mut sc = scene();
    let a = sc.add(Square::new(1.0));
    sc.play(Swap::new(a, a));
}

/// So the centers do not depend on the order in which the animations are written.
#[test]
fn nothing_else_moves_what_is_swapped() {
    for seconds in [0.0, 1.0] {
        for swap_first in [false, true] {
            let result = std::panic::catch_unwind(|| {
                let mut sc = scene();
                let a = sc.add(Square::new(1.0));
                let b = sc.add(Square::new(1.0).shift(RIGHT * 3.0));
                let up = b.anim().shift(UP).duration(seconds);
                if swap_first {
                    sc.play((Swap::new(a, b), up));
                } else {
                    sc.play((up, Swap::new(a, b)));
                    near(sc.get(a).center(), RIGHT * 3.0 + UP);
                }
            });
            // only an instant can be there, and before
            assert_eq!(result.is_ok(), seconds == 0.0 && !swap_first);
        }
    }
}

#[test]
fn swap_on_axes_that_have_turned() {
    let triangle = || Triangle::new(0.5).into_item();
    for other in [triangle(), Dot::new(ORIGIN).into_item()] {
        let mut sc = scene();
        let axes = sc.add(Axes::new());
        let a = sc.add(triangle().move_to(UL).attach(axes));
        let b = sc.add(other.move_to(UR * 2.0).attach(axes));
        sc.play(Succession::new(vec![
            axes.anim().rotate(0.5).boxed(),
            Swap::new(a, b).boxed(),
        ]));
        let ends = [a, b].map(|h| sc.get(h).center());
        let tl = sc.finish();
        near(ends[0], center(&tl, b, 1.0));
        near(ends[1], center(&tl, a, 1.0));
    }
}

/// Also if they follow the axes in different ways.
#[test]
fn swap_on_axes_that_grow() {
    type Link = fn(&mut Scene, Handle<VItem>, Handle<Axes>);
    let links: [Link; 3] = [
        |sc, h, axes| sc.pin(h, axes),
        |sc, h, axes| sc.pin(h, axes.at(0.5, 0.5)),
        |sc, h, axes| sc.attach(h, axes),
    ];
    for (i, of_a) in links.into_iter().enumerate() {
        for (j, of_b) in links.into_iter().enumerate() {
            for axes_first in [false, true] {
                let mut sc = scene();
                let axes = sc.add(Axes::new());
                let (a, b) = (sc.add(Dot::new(UL)), sc.add(Dot::new(UR * 2.0)));
                of_a(&mut sc, a, axes);
                of_b(&mut sc, b, axes);
                let (grow, swap) = (GrowFromCenter::new(axes), Swap::new(a, b));
                if axes_first {
                    sc.play((grow, swap));
                } else {
                    sc.play((swap, grow));
                }
                let (a, b) = (sc.get(a).center(), sc.get(b).center());
                let off = (a - UR * 2.0).length().max((b - UL).length());
                assert!(off < 1e-4, "{i} and {j}: {a}, {b}");
            }
        }
    }
}

#[test]
fn swap_of_parts() {
    let mut sc = scene();
    let g = sc.add(vgroup![Square::new(1.0), Circle::new(1.0), Dot::new(UP)]);
    sc.set(g, |g| {
        g.arrange(RIGHT, 0.5);
    });
    let was: Vec<Vec3> = sc.get(g).children.iter().map(VItem::center).collect();
    sc.play(Swap::new(g.part(&[0]), g.part(&[2])));
    let now: Vec<Vec3> = sc.get(g).children.iter().map(VItem::center).collect();
    for (now, was) in now.iter().zip([was[2], was[1], was[0]]) {
        near(*now, was);
    }
}

#[test]
fn swap_in_the_same_placement() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |cam| cam.theta = 0.7);
    // a part has the placement of what it is in
    let g = sc.add(vgroup![Dot::new(LEFT), Dot::new(RIGHT)].fixed());
    let title = sc.add(Square::new(1.0).shift(UP).fixed());
    sc.play(Swap::new(g.part(&[0]), title));
    near(sc.get(title).center(), LEFT);
    near(sc.get(g).children[0].center(), UP);
    sc.play(Swap::new(g.parts(&[&[0], &[1]]), title));
    // the parts, one at `UP` and the other at `RIGHT`, are a group
    near(sc.get(title).center(), UR * 0.5);
    let both = sc.resolve(g.parts(&[&[0], &[1]]));
    near(sc.get(both).center(), LEFT);
    let labels = [LEFT, RIGHT].map(|p| sc.add(Square::new(1.0).shift(p).facing()));
    sc.play(Swap::new(labels[0], labels[1]));
    near(sc.get(labels[0]).pivot.unwrap(), RIGHT);
}

#[test]
fn swap_of_different_placements_panics() {
    type Pair = fn(&mut Scene) -> (Target<VItem>, Target<VItem>);
    let pairs: [Pair; 4] = [
        |sc| {
            let (a, b) = (Square::new(1.0), Square::new(1.0).fixed());
            (sc.add(a).into_target(), sc.add(b).into_target())
        },
        |sc| {
            let (a, b) = (Square::new(1.0).facing(), Square::new(1.0));
            (sc.add(a).into_target(), sc.add(b).into_target())
        },
        |sc| {
            // the part does not say it, but it is on the screen
            let g = sc.add(vgroup![Square::new(1.0), Dot::new(UP)].fixed());
            (g.part(&[1]), sc.add(Square::new(1.0)).into_target())
        },
        |sc| {
            let g = vgroup![Square::new(1.0), Dot::new(UP).fixed(), Dot::new(DOWN)];
            let g = sc.add(g);
            (g.parts(&[&[0], &[1]]), g.part(&[2]))
        },
    ];
    for (i, pair) in pairs.into_iter().enumerate() {
        let error = std::panic::catch_unwind(|| {
            let mut sc = scene();
            let (a, b) = pair(&mut sc);
            sc.play(Swap::new(a, b));
        });
        let error = error.expect_err("it does not panic");
        let message = error.downcast_ref::<String>().expect("it has a message");
        assert!(message.starts_with("fernim: cannot swap"), "{i}: {message}");
    }
}

// ---- Cycle ----

#[test]
fn each_one_goes_to_the_next() {
    let mut sc = scene();
    let at = [LEFT * 3.0, UP, RIGHT * 2.0];
    let square = sc.add(Square(1.0).shift(at[0]));
    let axes = sc.add(Axes().size(1.0, 1.0));
    sc.set(axes, |a| {
        a.move_to(at[1]);
    });
    let row = sc.add(vgroup![Dot(LEFT), Dot(RIGHT)].shift(at[2]));
    sc.play(Cycle((square, axes, row)).path_arc(0.0).rate(linear));
    near(sc.get(square).center(), at[1]);
    near(sc.get(axes).root().center(), at[2]);
    near(sc.get(row).center(), at[0]);
    let tl = sc.finish();
    near(center(&tl, square, 0.5), (at[0] + at[1]) / 2.0);
    near(center(&tl, row, 0.5), (at[2] + at[0]) / 2.0);
}

#[test]
fn a_cycle_of_two_is_a_swap() {
    let play = |swap: bool| {
        let mut sc = scene();
        let (a, b) = (sc.add(Dot(LEFT)), sc.add(Square(1.0).shift(RIGHT)));
        if swap {
            sc.play(Swap(a, b));
        } else {
            sc.play(Cycle((a, b)));
        }
        let tl = sc.finish();
        [0.0, 0.3, 0.7, 1.0].map(|t| (tl.eval_item(a, t), tl.eval_item(b, t)))
    };
    assert_eq!(play(true), play(false));
}

/// Lists take it as tuples do, also of parts and with one or none.
#[test]
fn a_cycle_of_a_list() {
    let mut sc = scene();
    let dots = [0.0, 1.0, 2.0, 3.0].map(|x| Dot(RIGHT * x));
    let row = sc.add(vgroup![dots[0].clone(), dots[1].clone(), dots[2].clone()]);
    let parts: Vec<_> = (0..3).map(|i| row.part(&[i])).collect();
    sc.play(Cycle(parts).path_arc(-1.0));
    let xs: Vec<f32> = sc.get(row).children.iter().map(|v| v.center().x).collect();
    assert!((Vec3::new(xs[0], xs[1], xs[2]) - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-4);
    let one = sc.add(dots[3].clone());
    sc.play(Cycle(one));
    sc.play(Cycle(vec![one]));
    sc.play(Cycle(Vec::<Handle<VItem>>::new()));
    near(sc.get(one).center(), RIGHT * 3.0);
}

#[test]
#[should_panic(expected = "two animations target")]
fn nothing_is_twice_in_a_cycle() {
    let mut sc = scene();
    let (a, b) = (sc.add(Dot(LEFT)), sc.add(Dot(RIGHT)));
    sc.play(Cycle((a, b, a)));
}

#[test]
#[should_panic(expected = "cannot cycle")]
fn a_cycle_needs_the_same_placement() {
    let mut sc = scene();
    let (a, b) = (sc.add(Dot(LEFT)), sc.add(Dot(RIGHT)));
    let title = sc.add(Dot(UP).fixed());
    sc.play(Cycle((a, b, title)));
}
