mod curve;

use fernim_core::prelude::*;
use std::f32::consts::PI;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[test]
fn shift_and_color_end_state() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    sc.play(h.anim().shift(RIGHT).stroke_color(RED));
    assert!((sc.get(h).center() - RIGHT).length() < 1e-4);
    assert_eq!(sc.get(h).stroke.paint.color(), RED);
}

#[test]
fn deltas_accumulate_and_apply_to_family() {
    let mut sc = scene();
    let h = sc.add(vgroup![Square::new(2.0), Circle::new(1.0)]);
    sc.play(
        h.anim()
            .shift(UP)
            .shift(RIGHT)
            .scale(2.0)
            .color(RED)
            .fill_opacity(0.5),
    );
    let v = sc.get(h);
    // scales around the current center: doesn't drag the earlier shift along
    assert!((v.center() - (UP + RIGHT)).length() < 1e-3);
    assert!((v.width() - 4.0).abs() < 1e-3);
    for c in &v.children {
        assert_eq!(c.stroke.paint.color(), RED);
        assert_eq!(c.fill.paint.color(), RED);
        assert!((c.fill.opacity - 0.5).abs() < 1e-5);
    }
}

#[test]
fn move_to_and_put_ends() {
    let mut sc = scene();
    let a = sc.add(Square::new(2.0));
    sc.play(a.anim().move_to(UP * 3.0));
    assert!((sc.get(a).center() - UP * 3.0).length() < 1e-4);
    let l = sc.add(Line::new(LEFT, RIGHT).build());
    sc.play(l.anim().put_end_on(UP * 2.0));
    assert!((*sc.get(l).points.last().unwrap() - UP * 2.0).length() < 1e-3);
    assert!((sc.get(l).points[0] - LEFT).length() < 1e-3);
    sc.play(l.anim().put_start_on(DOWN));
    assert!((sc.get(l).points[0] - DOWN).length() < 1e-3);
}

#[test]
fn match_style_end_state() {
    let mut sc = scene();
    let a = sc.add(Square::new(2.0));
    let mut t: VItem = Circle::new(1.0).into();
    t.root_mut().stroke(BLUE, 9.0);
    t.root_mut().fill(GREEN, 0.7);
    sc.play(a.anim().match_style(&t));
    assert_eq!(sc.get(a).stroke.paint.color(), BLUE);
    assert_eq!(sc.get(a).stroke.width, 9.0);
    assert_eq!(sc.get(a).fill.paint.color(), GREEN);
}

#[test]
fn rotate_preserves_size_midway() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    sc.play(h.anim().rotate(PI / 2.0).rate(linear).duration(1.0));
    let tl = sc.finish();
    let mid = tl.eval_item(h, 0.5).unwrap();
    // a side-2 square turned 45 degrees: bbox width 2*sqrt(2)
    assert!((mid.width() - 2.0 * 2f32.sqrt()).abs() < 1e-3);
    let end = tl.eval_item(h, 1.0).unwrap();
    assert!((end.width() - 2.0).abs() < 1e-3);
}

#[test]
fn tracker_set_value() {
    let mut sc = scene();
    let v = sc.add(ValueTracker::new(2.0));
    sc.play(v.anim().value(0.0).rate(linear).duration(2.0));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(v, 1.0).unwrap().value(), 1.0);
    assert_eq!(tl.eval_item(v, 2.0).unwrap().value(), 0.0);
}

#[test]
fn tracker_increment_and_complex() {
    let mut sc = scene();
    let v = sc.add(ValueTracker::new(1.0));
    sc.play(v.anim().increment(3.0));
    assert_eq!(sc.value(v), 4.0);
    let c = sc.add(ComplexTracker::new(0.0, 0.0));
    sc.play(c.anim().value((2.0, -4.0)).rate(linear));
    let tl = sc.finish();
    let mid = tl.eval_item(c, 1.5).unwrap();
    assert!((mid.re - 1.0).abs() < 1e-5 && (mid.im + 2.0).abs() < 1e-5);
}

#[test]
fn double_easing_regression() {
    let mut sc = scene();
    let v = sc.add(ValueTracker::new(0.0));
    sc.play(v.anim().value(10.0).duration(1.0));
    let tl = sc.finish();
    let got = tl.eval_item(v, 0.25).unwrap().value();
    assert!((got - smooth(0.25) * 10.0).abs() < 1e-4);
    assert!((got - smooth(smooth(0.25)) * 10.0).abs() > 1e-2);
}

#[test]
fn timeline_keeps_config() {
    let sc = Scene::new(SceneConfig {
        width: 640,
        height: 360,
        background: RED,
        ..Default::default()
    });
    let tl = sc.finish();
    assert_eq!((tl.config().width, tl.config().height), (640, 360));
    assert_eq!(tl.config().background, RED);
}

#[test]
fn rotate_after_shift_spins_in_place() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    sc.play(h.anim().shift(RIGHT).rotate(PI).rate(linear));
    assert!((sc.get(h).center() - RIGHT).length() < 1e-3);
    let tl = sc.finish();
    // halfway the center is at RIGHT/2 and the size doesn't shrink
    let mid = tl.eval_item(h, 0.5).unwrap();
    assert!((mid.center() - RIGHT * 0.5).length() < 1e-3);
    assert!((mid.width() - 2.0).abs() < 1e-2); // 90 degrees: no shrinking
}

#[test]
fn shift_then_scale_keeps_shift() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    sc.play(h.anim().shift(UP * 2.0).scale(3.0));
    assert!((sc.get(h).center() - UP * 2.0).length() < 1e-3);
    assert!((sc.get(h).width() - 6.0).abs() < 1e-3);
}

#[test]
fn shift_then_move_to_ends_at_target() {
    let mut sc = scene();
    let h = sc.add(Square::new(2.0));
    let t = Vec3::new(-3.0, 1.0, 0.0);
    sc.play(h.anim().shift(RIGHT).move_to(t));
    assert!((sc.get(h).center() - t).length() < 1e-3);
}

#[test]
fn tracker_set_value_then_increment() {
    let mut sc = scene();
    let v = sc.add(ValueTracker::new(1.0));
    sc.play(v.anim().value(5.0).increment(2.0));
    assert_eq!(sc.value(v), 7.0);
}

#[test]
fn add_infers_handle_type() {
    let mut sc = scene();
    let c = sc.add(Circle::new(1.0));
    let t = sc.add(ValueTracker::new(1.0));
    let _: Handle<VItem> = c;
    let _: Handle<ValueTracker> = t;
    let hid = sc.add_hidden(Square::new(1.0));
    let _: Handle<VItem> = hid;
}

#[test]
fn style_steps_reach_children_added_by_an_earlier_step() {
    let mut sc = scene();
    let h = sc.add(vgroup![Square::new(2.0)]);
    sc.play(
        h.anim()
            .op(|_, _, out| {
                out.add(Circle::new(1.0).build());
                out.add(Circle::new(1.0).build());
            })
            .color(RED)
            .stroke_width(9.0)
            .fill_opacity(0.5),
    );
    let v = sc.get(h);
    assert_eq!(v.children.len(), 3);
    for c in &v.children {
        assert_eq!((c.stroke.paint.color(), c.fill.paint.color()), (RED, RED));
        assert_eq!((c.stroke.width, c.fill.opacity), (9.0, 0.5));
    }
}

// ---- movements in an arc ----

type Builder = AnimBuilder<VItem>;
type Step = fn(Builder) -> Builder;

/// The way from the origin to `by` that has been made at `t`, on an arc of `angle`:
/// turned around the center of the circle.
fn arc_way(by: Vec3, angle: f32, t: f32) -> Vec3 {
    let center = by * 0.5 + Vec3::new(-by.y, by.x, 0.0) * (0.5 / (angle / 2.0).tan());
    let (sin, cos) = (angle * t).sin_cos();
    let r = -center;
    center + Vec3::new(r.x * cos - r.y * sin, r.x * sin + r.y * cos, 0.0)
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

/// What `play` does to `v` at 9 instants, at a constant speed.
fn played(v: &VItem, play: impl FnOnce(Builder) -> Builder) -> Vec<(f32, VItem)> {
    let mut sc = scene();
    let h = sc.add(v.clone());
    sc.play(play(h.anim()).rate(linear));
    let tl = sc.finish();
    let at = |i| i as f32 / 8.0;
    (0..=8)
        .map(|i| (at(i), tl.eval_item(h, at(i)).unwrap()))
        .collect()
}

fn line(a: Vec3, b: Vec3) -> VItem {
    Line::new(a, b).build()
}

/// A flat shear, the same for a function and a matrix.
fn shear(p: Vec3) -> Vec3 {
    Vec3::new(p.x + p.y, p.y, p.z)
}

const MOVES: [(&str, Step); 6] = [
    ("shift", |b| b.shift(UR)),
    ("move_to", |b| b.move_to(UP * 2.0)),
    ("put_start_on", |b| b.put_start_on(UP)),
    ("put_end_on", |b| b.put_end_on(UP)),
    ("apply_fn", |b| b.apply_fn(shear)),
    ("apply_matrix", |b| b.apply_matrix([[1.0, 1.0], [0.0, 1.0]])),
];

#[test]
fn path_arc_before_or_after_the_step_is_the_same() {
    let v = line(Vec3::new(-1.0, 0.5, 0.0), Vec3::new(1.0, 1.5, 0.0));
    for (name, step) in MOVES {
        let after = played(&v, |b| step(b).path_arc(1.5));
        assert_eq!(played(&v, |b| step(b.path_arc(1.5))), after, "{name}");
        // the last one counts
        let twice = played(&v, |b| step(b.path_arc(-2.0)).path_arc(1.5));
        assert_eq!(twice, after, "{name}");
        // it is another way to the same end
        let straight = played(&v, step);
        let far = |i: usize| {
            let points = after[i].1.points.iter().zip(&straight[i].1.points);
            points.map(|(p, q)| p.distance(*q)).fold(0.0, f32::max)
        };
        assert!(far(4) > 0.1, "{name}: {}", far(4));
        assert!(far(0) < 1e-5 && far(8) < 1e-5, "{name}");
        assert_eq!(played(&v, |b| step(b).path_arc(0.0)), straight, "{name}");
    }
}

/// The same bits as before there were arcs.
#[test]
fn without_an_arc_it_goes_straight() {
    let v = Square::new(1.3).build();
    let to = Vec3::new(3.1, -0.7, 0.2);
    for (t, got) in played(&v, |b| b.shift(to)) {
        let mut want = v.clone();
        want.root_mut().shift(to * t);
        assert_eq!(got, want);
    }
    for (t, got) in played(&v, |b| b.move_to(to)) {
        let mut want = v.clone();
        want.root_mut().shift((to - v.center()) * t);
        assert_eq!(got, want);
    }
}

#[test]
fn move_to_in_an_arc() {
    let v = Square::new(1.0).build();
    let angle = PI / 2.0;
    let all = played(&v, |b| b.move_to(RIGHT * 4.0).path_arc(angle));
    // half the chord times the tangent of a quarter of the angle, below
    near(
        all[4].1.center(),
        Vec3::new(2.0, -2.0 * (angle / 4.0).tan(), 0.0),
    );
    for (t, got) in all {
        let by = arc_way(RIGHT * 4.0, angle, t);
        for (p, q) in got.points.iter().zip(&v.points) {
            near(*p, *q + by); // it does not turn
        }
    }
}

#[test]
fn chained_shifts_make_their_own_arcs() {
    let v = Square::new(1.0).build();
    let (a, b) = (RIGHT * 2.0, Vec3::new(1.0, 3.0, 0.0));
    for (t, got) in played(&v, |s| s.shift(a).shift(b).path_arc(1.2)) {
        near(got.center(), arc_way(a, 1.2, t) + arc_way(b, 1.2, t));
    }
}

#[test]
fn ends_go_in_an_arc() {
    let v = line(LEFT, RIGHT);
    for (t, got) in played(&v, |b| b.put_end_on(UP * 2.0).path_arc(-1.0)) {
        near(got.points[0], LEFT);
        let way = arc_way(UP * 2.0 - RIGHT, -1.0, t);
        near(*got.points.last().unwrap(), RIGHT + way);
    }
    for (t, got) in played(&v, |b| b.put_start_on(UP * 2.0).path_arc(1.0)) {
        near(got.points[0], LEFT + arc_way(UP * 2.0 - LEFT, 1.0, t));
        near(*got.points.last().unwrap(), RIGHT);
    }
}

#[test]
fn pinned_label_in_an_arc_keeps_its_distance() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let from = sc.get(axes).c2p(-2.0, 1.0);
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(-2.0, 1.0)));
    let gap = Vec3::new(0.2, 0.5, 0.0);
    let label = sc.add_hidden(Square::new(0.3).build().facing());
    sc.set(label, |l| {
        l.shift(from + gap);
    });
    sc.pin(label, axes.at(-2.0, 1.0));
    let to = axes.at(3.0, 2.0);
    sc.play((
        dot.anim().move_to(to).path_arc(PI / 2.0).rate(linear),
        label.anim().path_arc(PI / 2.0).move_to(to).rate(linear),
    ));
    let way = sc.get(axes).c2p(3.0, 2.0) - from;
    let tl = sc.finish();
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let dot = tl.eval_item(dot, t).unwrap().center();
        let label = tl.eval_item(label, t).unwrap();
        near(dot, from + arc_way(way, PI / 2.0, t));
        near(label.center(), dot + gap);
        near(label.pivot.unwrap(), dot + gap);
    }
}

#[test]
fn graph_shifted_in_an_arc_is_still_sampled() {
    let mut sc = scene();
    let axes = Axes::new().x_range(-2.0..=2.0, 1.0).y_range(0.0..=4.0, 1.0);
    let axes = sc.add(axes);
    let curve = sc.add(axes.plot(|x| x * x));
    let by = Vec3::new(1.0, 2.0, 0.0);
    let shift = curve.anim().shift(by).path_arc(PI / 2.0).rate(linear);
    // the range is changing already when the curve starts to move
    sc.play((
        axes.anim().x_range(-4.0..=4.0, 1.0).duration(2.0),
        Succession::new(vec![Wait(1.0).boxed(), shift.boxed()]),
    ));
    let tl = sc.finish();
    for i in 0..=16 {
        let t = i as f32 / 8.0;
        let v = tl.eval_item(curve, t).unwrap();
        let axes = tl.eval_item(axes, t).unwrap();
        // the shift is made in the old axes, whose units were longer
        let (lo, hi) = axes.coord_map().x_range();
        let way = arc_way(by, PI / 2.0, (t - 1.0).max(0.0));
        let way = Vec3::new(way.x * 4.0 / (hi - lo), way.y, 0.0);
        let points = &v.root().points;
        for (x, p) in [(lo, points[0]), (hi, *points.last().unwrap())] {
            assert!((p - way - axes.c2p(x, x * x)).length() < 2e-3, "{t}: {p}");
        }
    }
}

#[test]
fn full_turn_in_the_builder_panics() {
    for angle in [TAU, -TAU, f32::NAN, f32::INFINITY] {
        let error = std::panic::catch_unwind(|| {
            let mut sc = scene();
            let h = sc.add(Square::new(1.0));
            let _ = h.anim().shift(UP).path_arc(angle);
        });
        let error = error.expect_err("it does not panic");
        let message = error.downcast_ref::<String>().expect("it has a message");
        assert!(message.starts_with("fernim: "), "{message}");
    }
}

// ---- turns ----

#[test]
fn rotate_about_a_point_keeps_the_radius() {
    let mut v = Square::new(1.0).build();
    v.root_mut().shift(RIGHT * 2.0);
    let about = Vec3::new(0.5, 1.0, 0.0);
    // an arc says nothing about a turn
    for (t, got) in played(&v, |b| b.rotate_about(2.0, about).path_arc(1.0)) {
        let mut want = v.clone();
        want.root_mut().rotate_about(2.0 * t, about);
        for (p, q) in got.points.iter().zip(&want.points) {
            near(*p, *q);
        }
        let radius = got.center().distance(about);
        assert!((radius - v.center().distance(about)).abs() < 1e-4);
    }
}

#[test]
fn full_turn_about_axes_point() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    sc.set(axes, |a| {
        a.root_mut().shift(UP * 0.5);
    });
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(3.0, 1.0)));
    let line = sc.add(line(ORIGIN, UR).attach(axes));
    let gap = Vec3::new(0.3, 0.5, 0.0);
    let label = sc.add(Square::new(0.2));
    let at = |sc: &Scene, x, y| sc.get(axes).c2p(x, y);
    let (center, from) = (at(&sc, 1.0, 1.0), at(&sc, 3.0, 1.0));
    sc.set(label, |l| {
        l.shift(from + gap);
    });
    sc.pin(label, axes.at(3.0, 1.0));
    sc.play((
        dot.anim().rotate_about(TAU, axes.at(1.0, 1.0)).rate(linear),
        line.anim().rotate_about(PI, axes.at(1.0, 1.0)).rate(linear),
        label.anim().rotate_about(PI, axes.at(1.0, 1.0)),
    ));
    near(sc.get(dot).center(), from);
    near(sc.get(line).points[0], center * 2.0);
    // the point is the one it turns around, not one at the distance of the pin
    near(sc.get(label).center(), center * 2.0 - from - gap);
    // still linked
    sc.play(axes.anim().shift(UP));
    near(sc.get(dot).center(), from + UP);
    let tl = sc.finish();
    for (t, way) in [(0.25, UP), (0.5, LEFT), (0.75, DOWN)] {
        let dot = tl.eval_item(dot, t).unwrap().center();
        near(dot, center + way * from.distance(center));
    }
}

#[test]
fn rotate_axis_leaves_the_plane() {
    let v = line(ORIGIN, RIGHT * 2.0);
    // the axis does not need to be a unit vector
    let all = played(&v, |b| b.rotate_axis(-PI / 2.0, UP * 3.0, ORIGIN));
    near(all[8].1.points[3], OUT * 2.0);
    let half = Vec3::new(1.0, 0.0, 1.0) * 2f32.sqrt();
    near(all[4].1.points[3], half);
}

#[test]
#[should_panic(expected = "fernim: the axis")]
fn rotate_axis_without_an_axis_panics() {
    let mut sc = scene();
    let h = sc.add(Square::new(1.0));
    let _ = h.anim().rotate_axis(1.0, ORIGIN, ORIGIN);
}

// ---- functions and matrices ----

#[test]
fn matrix_goes_straight() {
    let v = Square::new(2.0).build();
    let mut end = v.clone();
    end.root_mut().shift(RIGHT);
    let v = end.clone();
    end.apply_matrix([[0.0, -1.0], [1.0, 0.0]]); // a quarter of a turn around the origin
    for (t, got) in played(&v, |b| b.apply_matrix([[0.0, -1.0], [1.0, 0.0]])) {
        for ((p, a), b) in got.points.iter().zip(&v.points).zip(&end.points) {
            near(*p, a.lerp(*b, t));
        }
    }
}

/// Each step starts from where the ones before leave it.
#[test]
fn function_after_a_shift() {
    let v = line(ORIGIN, RIGHT);
    let all = played(&v, |b| b.shift(UP).apply_fn(|p| p * 2.0));
    let end = &all[8].1.points;
    near(end[0], UP * 2.0);
    near(*end.last().unwrap(), Vec3::new(2.0, 2.0, 0.0));
}

#[test]
fn apply_fn_bends_a_line() {
    let v = line(LEFT * 3.0, RIGHT * 3.0);
    let sine = |p: Vec3| Vec3::new(p.x, p.x.sin(), p.z);
    let all = played(&v, |b| b.apply_fn(sine));
    for i in 0..=200 {
        let s = i as f32 / 200.0;
        let p = all[8].1.point_from_proportion(s);
        assert!((p.y - p.x.sin()).abs() < 0.02, "{p}");
        let p = all[4].1.point_from_proportion(s);
        assert!((p.y - 0.5 * p.x.sin()).abs() < 0.02, "{p}");
    }
}

#[test]
fn apply_fn_moves_gradients_marks_and_children() {
    let mut v = Square::new(1.0)
        .fill(Paint::gradient(LEFT, UP, [RED, BLUE]), 1.0)
        .build();
    v.marks = vec![UP];
    let v = vgroup![v];
    let all = played(&v, |b| b.apply_fn(shear));
    let end = &all[8].1.children[0];
    assert_eq!(end.fill.paint, Paint::gradient(LEFT, UR, [RED, BLUE]));
    assert_eq!(end.marks, [UR]);
}

/// A family with a line, curves whose handles are uneven, several subpaths and a cloud.
fn shapes() -> VItem {
    let mut uneven = VItem::empty();
    uneven.start_new_path(LEFT);
    uneven.add_cubic_bezier_curve_to(LEFT, UP * 3.0, RIGHT);
    uneven.finish_path();
    vgroup![
        line(LEFT * 3.0, RIGHT * 3.0),
        uneven,
        Annulus::new(0.1, 2.0),
        DashedLine::new(LEFT * 2.0, UP),
        Dots::new([LEFT, UP]),
        VItem::empty(),
    ]
}

/// The point at `u` of a curve.
fn on(c: &[Vec3], u: f32) -> Vec3 {
    curve::bezier(c, u)
}

/// With a function that moves nothing, only the division is left.
#[test]
fn splitting_does_not_move_points() {
    let v = shapes();
    let divided = &played(&v, |b| b.apply_fn(|p| p))[4].1;
    let length = |c: &[Vec3]| c.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
    assert_eq!(divided.children[0].points.len(), 4 * 24);
    assert_eq!(divided.children[4], v.children[4]);
    assert_eq!(divided.children[5], v.children[5]);
    for (old, new) in v.children[..4].iter().zip(&divided.children) {
        let (was, is) = (old.subpath_ranges(), new.subpath_ranges());
        assert_eq!(was.len(), is.len());
        for (was, is) in was.into_iter().zip(is) {
            let mut pieces = new.points[is].chunks_exact(4).peekable();
            for c in old.points[was].chunks_exact(4) {
                // as many pieces as go from one end of the old one to the other
                let mut own = vec![pieces.next().unwrap()];
                assert_eq!(own[0][0], c[0]);
                while own.last().unwrap()[3] != c[3] {
                    own.push(pieces.next().unwrap());
                }
                assert!(own.len() <= 64);
                for (i, piece) in own.iter().enumerate() {
                    assert!(length(piece) <= 0.2501, "{}", length(piece));
                    for u in [0.0, 0.3, 0.5, 1.0] {
                        near(on(piece, u), on(c, (i as f32 + u) / own.len() as f32));
                    }
                }
            }
            assert!(pieces.next().is_none());
        }
    }
}

#[test]
fn a_long_curve_has_64_pieces_at_most() {
    let v = line(LEFT * 500.0, RIGHT * 500.0);
    let all = played(&v, |b| b.apply_fn(|p| p));
    assert_eq!(all[8].1.points.len(), 4 * 64);
}

/// Dividing it would spread the hole to all its pieces.
#[test]
fn a_curve_that_is_not_finite_is_not_divided() {
    for x in [f32::NAN, f32::INFINITY] {
        let mut v = line(LEFT, RIGHT);
        v.points[1] = Vec3::splat(x);
        let all = played(&v, |b| b.apply_fn(|p| p));
        assert_eq!(all[8].1.points.len(), 4);
        assert_eq!(all[8].1.points[3], RIGHT);
    }
}

/// What is divided already is not divided again.
#[test]
fn a_second_function_does_not_divide_more() {
    let count = |v: &VItem| v.family().iter().map(|v| v.points.len()).sum::<usize>();
    let once = played(&shapes(), |b| b.apply_fn(|p| p));
    let twice = played(&shapes(), |b| b.apply_fn(|p| p).apply_fn(|p| p));
    assert_eq!(count(&once[8].1), count(&twice[8].1));
}

#[test]
fn a_function_that_is_not_finite_starts_whole() {
    let v = line(ORIGIN, RIGHT);
    // it is nowhere at the origin
    let inverse = |p: Vec3| p / p.length_squared();
    let all = played(&v, |b| b.apply_fn(inverse).path_arc(1.0));
    assert!(all[0].1.points.iter().all(|p| p.is_finite()));
    let straight = played(&v, |b| b.apply_fn(inverse));
    assert!(straight[0].1.points.iter().all(|p| p.is_finite()));
}

/// The style of an item of the scene is the one that it has when the animation starts.
#[test]
fn match_style_of_an_item_of_the_scene() {
    let mut sc = scene();
    let a = sc.add(Square::new(2.0));
    let b = sc.add(Circle::new(1.0).shift(RIGHT).fill(GREEN, 0.7));
    let shape = sc.get(a).points.clone();
    sc.play(a.anim().match_style(b));
    assert_eq!(sc.get(a).fill, sc.get(b).fill);
    assert_eq!(sc.get(a).points, shape);

    let later = a.anim().match_style(b);
    sc.play(Succession((b.anim().color(BLUE).stroke_width(9.0), later)));
    assert_eq!(sc.get(a).stroke, sc.get(b).stroke);

    // of a part, with what another step did before, and into several
    let row = sc.add(vgroup![Dot(UP).color(RED), Dot(DOWN)]);
    sc.play(a.anim().color(WHITE).match_style(row.part(&[0])).shift(UP));
    assert_eq!(sc.get(a).fill, sc.get(row).children[0].fill);
    assert!((sc.get(a).center() - UP).length() < 1e-4);
    sc.play(row.anim().match_style(b));
    for v in &sc.get(row).children {
        assert_eq!(v.stroke, sc.get(b).stroke);
    }
}

/// It does the same from an item of the scene as from one that is not there.
#[test]
fn match_style_is_the_same_both_ways() {
    let play = |of_scene: bool| {
        let mut sc = scene();
        let a = sc.add(vgroup![Square::new(2.0).fill(RED, 0.3), Dot(LEFT)]);
        let like = Circle::new(1.0).fill(GREEN, 0.7).stroke(BLUE, 9.0);
        let b = sc.add_hidden(like.clone());
        if of_scene {
            sc.play(a.anim().match_style(b));
        } else {
            sc.play(a.anim().match_style(&like));
        }
        let tl = sc.finish();
        [0.0, 0.2, 0.5, 1.0].map(|t| tl.eval_item(a, t).unwrap())
    };
    assert_eq!(play(true), play(false));
}

/// A graph is still sampled when its axes change in the same `play`.
#[test]
fn match_style_does_not_stop_a_graph() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let curve = sc.add(axes.plot(f32::sin));
    let dot = sc.add(Dot(ORIGIN).color(RED));
    let wide = axes.anim().x_range(-20.0..=20.0, 5.0);
    sc.play((wide, curve.anim().match_style(dot)));
    let got = sc.get(curve).root().points.clone();
    let again = sc.add(axes.plot(f32::sin));
    assert_eq!(got.len(), sc.get(again).root().points.len());
}
