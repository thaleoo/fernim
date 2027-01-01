//! `fourier`: the series of an outline, and the vectors that draw it.

mod curve;

use fernim_core::item::Kind;
use fernim_core::prelude::*;
use fernim_core::scene::{Inset, InsetView};
use fernim_core::timeline::Timeline;
use fernim_fourier::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3, by: f32) {
    assert!(a.distance(b) <= by, "{a} is not {b}");
}

/// Many points along the curves of `v`.
fn points_of(v: &VItem) -> Vec<Vec3> {
    let point = |c: &[Vec3], t: f32| curve::bezier(c, t);
    let curves = v.points.chunks_exact(4);
    curves
        .flat_map(|c| (0..8).map(move |k| point(c, k as f32 / 8.0)))
        .collect()
}

/// How far the series goes from the straight lines between `corners`, which are closed.
fn error(series: &Series, corners: &[Vec3]) -> f32 {
    let far = |p: Vec3| {
        let sides = (0..corners.len()).map(|i| (corners[i], corners[(i + 1) % corners.len()]));
        let to_side = |(a, b): (Vec3, Vec3)| {
            let along = (p - a).dot(b - a) / (b - a).length_squared();
            p.distance(a.lerp(b, along.clamp(0.0, 1.0)))
        };
        sides.map(to_side).fold(f32::INFINITY, f32::min)
    };
    let turns = (0..500).map(|k| k as f32 / 500.0);
    turns.map(|t| far(series.at(t))).fold(0.0, f32::max)
}

/// Something like the letter π, with straight sides.
fn pi_corners() -> Vec<Vec3> {
    let corners = [
        (-2.0, 2.0),
        (-2.0, 1.5),
        (-1.0, 1.5),
        (-1.3, -2.0),
        (-0.8, -2.0),
        (-0.5, 1.5),
        (0.6, 1.5),
        (0.6, -1.6),
        (1.0, -2.0),
        (1.5, -1.8),
        (1.4, -1.5),
        (1.1, -1.5),
        (1.1, 1.5),
        (2.0, 1.5),
        (2.0, 2.0),
    ];
    corners.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec()
}

fn pi() -> VItem {
    Polygon(pi_corners()).build()
}

/// The circle and the vector of number `i`.
fn vector(arms: &Epicycles, i: usize) -> (&VItem, &VItem) {
    let [circle, vector] = arms.root().children[i].children.as_slice() else {
        panic!("a circle and a vector");
    };
    (circle, vector)
}

/// Where a vector starts and where it ends.
fn ends(vector: &VItem) -> [Vec3; 2] {
    // a line and, if it is not too short, the arrow tip, whose first side ends there
    let points = &vector.points;
    [points[0], *points.get(7).unwrap_or(&points[3])]
}

#[test]
fn a_circle_is_one_vector() {
    for clockwise in [false, true] {
        let mut circle = Circle(2.0).build();
        if clockwise {
            circle.points.reverse();
        }
        circle.root_mut().shift(UR);
        let series = fourier_series(&circle, 5);
        assert_close(series.center, UR, 1e-4);
        assert_eq!(series.terms.len(), 5);
        let first = series.terms[0];
        assert_eq!(first.frequency, 1);
        assert!((first.radius - 2.0).abs() < 1e-3, "{}", first.radius);
        assert!(first.angle.abs() < 1e-3, "{}", first.angle);
        assert!(series.terms[1..].iter().all(|t| t.radius < 1e-3));
        assert_close(series.at(0.25), UR + UP * 2.0, 2e-3);
    }
}

#[test]
fn more_vectors_less_error() {
    let square = [UL, DL, DR, UR].map(|p| p * 2.0).to_vec();
    for corners in [pi_corners(), square] {
        let figure = Polygon(corners.clone()).build();
        let errors = [5, 20, 150].map(|n| error(&fourier_series(&figure, n), &corners));
        assert!(errors[0] > 2.0 * errors[1], "{errors:?}");
        assert!(errors[1] > 2.0 * errors[2], "{errors:?}");
        assert!(errors[2] < 0.03, "{errors:?}");
    }
}

#[test]
fn the_order_of_the_vectors() {
    let of = |n| {
        let terms = fourier_series(&pi(), n).terms;
        terms.iter().map(|t| t.frequency).collect::<Vec<_>>()
    };
    assert_eq!(of(5), [1, -1, 2, -2, 3]);
    assert_eq!(of(4), [1, -1, 2, -2]);
    // those that there are do not depend on how many there are
    let (few, many) = (fourier_series(&pi(), 5), fourier_series(&pi(), 150));
    for (a, b) in few.terms.iter().zip(&many.terms) {
        assert!((a.radius - b.radius).abs() < 1e-5);
    }
}

#[test]
fn at_constant_speed() {
    // one side is a single long curve, and another has many short ones
    let mut figure = VItem::empty();
    figure.start_new_path(ORIGIN);
    figure.add_cubic_bezier_curve_to(RIGHT * 0.1, RIGHT * 0.2, RIGHT * 4.0);
    for k in 1..=20 {
        figure.add_line_to(RIGHT * 4.0 + UP * (k as f32 / 20.0));
    }
    figure.add_line_to(UP);
    figure.close_path(ORIGIN);
    let series = fourier_series(&figure, 2000);
    for (turn, x, y) in [
        (0.1, 1.0, 0.0),
        (0.3, 3.0, 0.0),
        (0.45, 4.0, 0.5),
        (0.6, 3.0, 1.0),
        (0.95, 0.0, 0.5),
    ] {
        assert_close(series.at(turn), Vec3::new(x, y, 0.0), 0.01);
    }
}

#[test]
fn the_longest_outline() {
    let other = Square(1.0).shift(LEFT * 3.0);
    let ring = Annulus(1.0, 2.0).shift(RIGHT * 3.0);
    let figure = vgroup![other, ring];
    let series = fourier_series(&figure, 3);
    assert_close(series.center, RIGHT * 3.0, 1e-3);
    assert!((series.terms[0].radius - 2.0).abs() < 1e-3);
    // it is the one in the plane
    let tall = fourier_series(&Circle(1.0).shift(OUT * 5.0), 3);
    assert_eq!(tall.center.z, 0.0);
    // points that are not of curves, or not finite, are not those of an outline
    let mut broken = Circle(5.0).build();
    broken.points[3].x = f32::NAN;
    let figure = vgroup![Circle(1.0), broken, Sphere(4.0).resolution(8, 8)];
    let series = fourier_series(&figure, 3);
    assert!((series.terms[0].radius - 1.0).abs() < 1e-3);
}

/// A half circle over the origin, from `from` to `-from`.
fn arch(from: f32) -> VItem {
    let angle = if from < 0.0 { [PI, -PI] } else { [0.0, PI] };
    Arc::new(from.abs(), angle[0], angle[1]).build()
}

#[test]
fn an_open_path_keeps_its_direction() {
    for from in [-2.0, 2.0] {
        let arch = arch(from);
        let series = fourier_series(&arch, 200);
        let length = 2.0 * PI + 4.0;
        // the arch goes first, and then the line that closes it
        let top = series.at(PI / length);
        assert_close(top, UP * 2.0, 0.02);
        let early = series.at(0.1);
        assert!(early.y > 0.5 && early.x * from > 0.0, "{from}: {early}");
        assert_close(series.at((2.0 * PI + 2.0) / length), ORIGIN, 0.02);
    }
}

#[test]
fn a_figure_eight_goes_its_own_way() {
    let eight = ParametricFunction(|t: f32| Vec3::new((2.0 * t).sin(), 1.5 * t.sin(), 0.0));
    let mut eight = eight.t_range(0.0..=TAU).samples(127).build();
    // where its lobes have not quite the same area once it is rounded
    for k in 0..60 {
        let angle = k as f32;
        let mut there = eight.clone();
        there.root_mut().rotate_about(angle, ORIGIN);
        there
            .root_mut()
            .shift(Vec3::new(5.3 * angle.sin(), 0.37 * angle, 0.0));
        let series = fourier_series(&there, 100);
        let quarter = curve::bezier(&there.points[..4], 0.5);
        let start = there.points[0];
        let forward = (series.at(0.01) - series.at(0.0)).dot(quarter - start);
        assert!(forward > 0.0, "{k}");
    }
    // and one that is seen from behind goes the other way along
    eight.points.reverse();
    let back = fourier_series(&eight, 100);
    let step = back.at(0.01) - back.at(0.0);
    assert!(step.dot(eight.points[3] - eight.points[0]) > 0.0);
}

#[test]
fn of_two_as_long_the_first_one() {
    for k in 0..60 {
        let away = Vec3::new(0.713 * k as f32, 0.31, 0.0);
        let mut both = VItem::group(vec![Square(1.0).build(), Square(1.0).build()]);
        both.children[0]
            .root_mut()
            .rotate_about(0.1 * k as f32, ORIGIN);
        both.children[0].root_mut().shift(away);
        both.children[1].root_mut().shift(LEFT * 3.0);
        assert_close(fourier_series(&both, 5).center, away, 1e-3);
    }
}

#[test]
fn an_open_path_is_closed() {
    let corners = [ORIGIN, RIGHT * 2.0, RIGHT * 2.0 + UP * 2.0, UP * 2.0];
    let (open, closed) = (Polyline(corners).build(), Polygon(corners).build());
    assert_eq!(open.points.len() + 4, closed.points.len());
    let (a, b) = (fourier_series(&open, 40), fourier_series(&closed, 40));
    for k in 0..50 {
        let turn = k as f32 / 50.0;
        assert_close(a.at(turn), b.at(turn), 1e-5);
    }
}

#[test]
fn points_that_repeat() {
    let mut corners = pi_corners();
    let whole = fourier_series(&Polygon(corners.clone()).build(), 50);
    for i in [14, 7, 7, 3, 0] {
        corners.insert(i, corners[i]);
    }
    let repeated = fourier_series(&Polygon(corners).build(), 50);
    for k in 0..50 {
        let turn = k as f32 / 50.0;
        assert_close(repeated.at(turn), whole.at(turn), 1e-5);
    }
}

#[test]
fn the_chain_is_joined() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 20));
    sc.play(arms.anim().turn(0.37));
    for turn in [0.0, 0.2, 0.37] {
        let arms = if turn == 0.37 {
            sc.get(arms).clone()
        } else {
            Epicycles(&pi(), 20).turn(turn)
        };
        let series = fourier_series(&pi(), 20);
        let mut at = series.center;
        for (i, term) in series.terms.iter().enumerate() {
            let (circle, vector) = vector(&arms, i);
            assert_close(circle.center(), at, 1e-4);
            assert!((circle.width() - 2.0 * term.radius).abs() < 1e-3);
            let [from, to] = ends(vector);
            assert_close(from, at, 1e-5);
            assert!((from.distance(to) - term.radius).abs() < 1e-5);
            at = to;
        }
        assert_close(at, arms.tip(), 1e-5);
        assert_close(at, series.at(turn), 1e-5);
    }
}

/// The curve and the tip at `t`.
fn curve_and_tip(tl: &Timeline, curve: Handle<VItem>, arms: Handle<Epicycles>, t: f32) -> VItem {
    let v = tl.eval_item(curve, t).unwrap();
    let tip = tl.eval_item(arms, t).unwrap().tip();
    assert_eq!(v.points.last(), Some(&tip), "at {t}");
    assert_eq!(v.subpath_starts, [0]);
    for (a, b) in v.points.chunks_exact(4).zip(v.points[4..].chunks_exact(4)) {
        assert_eq!(a[3], b[0]);
    }
    v
}

#[test]
fn the_curve_ends_at_the_tip() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 60).vectors(3));
    let curve = sc.add(arms.curve());
    let turn = |to: f32| arms.anim().turn(to).rate(linear);
    sc.play(turn(0.613));
    sc.play(turn(2.3));
    sc.play(turn(0.2));
    sc.play(turn(-1.7));
    // while they come in
    sc.play(turn(0.9).vectors(60));
    sc.play(turn(1.1).vectors(4));
    let tl = sc.finish();
    assert!(tl.eval_item(curve, 0.0).unwrap().points.is_empty());
    for k in 1..=360 {
        let t = k as f32 / 60.0 + 0.003;
        let now = tl.eval_item(arms, t).unwrap();
        let v = curve_and_tip(&tl, curve, arms, t);
        // no corner, not even next to the tip
        for (a, b) in v.points.chunks_exact(4).zip(v.points[4..].chunks_exact(4)) {
            let (before, after) = (a[3] - a[2], b[1] - b[0]);
            if before.length().min(after.length()) > 1e-4 {
                let angle = before.angle_between(after);
                assert!(angle < 0.01, "{angle} at {t}");
            }
        }
        // and never more than a turn
        let turned = now.clone().turn(0.0).tip();
        if t < 0.98 {
            assert_close(v.points[0], turned, 1e-5);
        }
    }
    // more than one turn: it is closed
    let v = curve_and_tip(&tl, curve, arms, 1.9);
    assert_close(v.points[0], *v.points.last().unwrap(), 1e-6);
    // it depends only on the time, and not on what was looked at before
    let times = [0.5, 4.3, 1.9, 5.5];
    let first = times.map(|t| tl.eval_item(curve, t).unwrap());
    for k in 0..40 {
        // each with another number of vectors
        tl.eval_item(curve, 4.0 + k as f32 / 20.0).unwrap();
        let i = 7 * k % times.len();
        assert_eq!(tl.eval_item(curve, times[i]).unwrap(), first[i], "{k}");
    }
}

/// The curve is that of the series, also between the points that are calculated.
#[test]
fn the_curve_is_that_of_the_series() {
    for (n, turn) in [
        (1usize, 0.4f32),
        (2, 1.0),
        (5, 0.73),
        (33, 0.9),
        (150, 0.99),
        (40, -0.6),
    ] {
        let series = fourier_series(&pi(), n);
        let mut sc = scene();
        let arms = sc.add(Epicycles(&pi(), n).turn(turn));
        let curve = sc.add(arms.curve());
        let curve = sc.get(curve);
        // it is made at equal steps of the turn, but for the last one
        let count = curve.points.len() / 4;
        let step = (256.0f32).max((8 * n.div_ceil(2)).next_power_of_two() as f32);
        assert_eq!(count, (turn.abs() * step).ceil() as usize, "{n}");
        for (k, c) in curve.points.chunks_exact(4).enumerate().take(count - 1) {
            let at = (k as f32 + 0.5) / step * turn.signum();
            let middle = curve::bezier(c, 0.5);
            assert_close(middle, series.at(at), 2e-5);
        }
    }
}

#[test]
fn vectors_come_in_from_nothing() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 40).vectors(2).turn(0.4));
    let curve = sc.add(arms.curve());
    sc.play(arms.anim().vectors(12).rate(linear));
    sc.play(arms.anim().vectors(100));
    sc.play(arms.anim().vectors(0));
    let tl = sc.finish();
    let at = |t: f32| tl.eval_item(arms, t).unwrap();
    let series = fourier_series(&pi(), 40);
    // half of the sixth one
    let now = at(0.35);
    let long = |i: usize| {
        let (circle, vector) = vector(&now, i);
        if vector.points.is_empty() {
            assert!(circle.points.is_empty());
            return 0.0;
        }
        let [from, to] = ends(vector);
        assert!((circle.width() / 2.0 - from.distance(to)).abs() < 1e-3);
        from.distance(to)
    };
    assert!((long(4) - series.terms[4].radius).abs() < 1e-4);
    assert!((long(5) - series.terms[5].radius / 2.0).abs() < 1e-3);
    assert_eq!((long(6), long(39)), (0.0, 0.0));
    // nothing jumps
    let steps: Vec<_> = (0..=600).map(|k| at(k as f32 / 600.0).tip()).collect();
    for w in steps.windows(2) {
        assert!(w[0].distance(w[1]) < 0.02);
    }
    let shapes = (0..=600).map(|k| tl.eval_item(curve, k as f32 / 600.0).unwrap());
    let middle: Vec<_> = shapes.map(|v| v.point_from_proportion(0.5)).collect();
    for w in middle.windows(2) {
        assert!(w[0].distance(w[1]) < 0.02);
    }
    // all that there are, and none
    assert_close(at(2.0).tip(), series.at(0.4), 1e-5);
    assert_close(at(3.0).tip(), series.center, 1e-6);
    assert!(tl.eval_item(curve, 3.0).unwrap().points.is_empty());
}

#[test]
fn moved_turned_and_scaled() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 30));
    let curve = sc.add(arms.curve());
    let place = |p: Vec3| {
        let turned = Mat3::from_rotation_z(1.0) * (p + RIGHT);
        turned * 0.5 + UP
    };
    sc.play(arms.anim().turn(0.5));
    let whole = sc.get(arms).clone();
    let at_rest = sc.get(curve).clone();
    let moves = arms.anim().shift(RIGHT).rotate_about(1.0, ORIGIN);
    sc.play(moves.apply_fn(|p| p * 0.5 + UP));
    let moved = sc.get(arms).clone();
    assert_close(moved.tip(), place(whole.tip()), 1e-5);
    for (p, q) in sc.get(curve).points.iter().zip(&at_rest.points) {
        assert_close(*p, place(*q), 1e-5);
    }
    // it turns where it is, at the same time as it moves
    sc.play(arms.anim().turn(0.8).shift(UP));
    let series = fourier_series(&pi(), 30);
    let want = place(series.at(0.8)) + UP;
    assert_close(sc.get(arms).tip(), want, 1e-5);
    let [_, to] = ends(vector(sc.get(arms), 29).1);
    assert_close(to, want, 1e-5);
    assert_close(*sc.get(curve).points.last().unwrap(), want, 1e-5);

    // something follows the tip
    let dot = sc.add(Dot(ORIGIN));
    let tip = arms.tip();
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&tip));
    });
    sc.play(arms.anim().turn(1.0));
    assert_close(sc.get(dot).center(), sc.get(arms).tip(), 1e-5);

    // with some axes
    let mut sc = scene();
    let axes = sc.add(Axes());
    let arms = sc.add(Epicycles(&pi(), 30).turn(0.3).attach(axes));
    let curve = sc.add(arms.curve());
    let tip = sc.get(arms).tip();
    sc.play(axes.anim().shift(RIGHT * 2.0));
    assert_close(sc.get(arms).tip(), tip + RIGHT * 2.0, 1e-4);
    assert_close(
        *sc.get(curve).points.last().unwrap(),
        tip + RIGHT * 2.0,
        1e-4,
    );
}

#[test]
fn fixed_on_the_screen() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 9).turn(0.3).fixed());
    let curve = sc.add(arms.curve());
    let dot = sc.add(Dot(ORIGIN));
    let tip = arms.tip();
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&tip));
    });
    let cam = sc.camera();
    sc.play(cam.anim().move_to(RIGHT * 2.0));
    assert_eq!(sc.get(curve).placement, Some(Placement::Screen));
    let want = sc.get(arms).tip() + RIGHT * 2.0;
    assert_close(sc.get(dot).center(), want, 1e-4);
}

#[test]
fn faded_and_recolored() {
    let mut sc = scene();
    let figure = pi();
    let arms = Epicycles(&figure, 10).circles_stroke(GREEN, 3.0);
    let arms = sc.add(arms.vectors_stroke(RED, 1.0));
    let opacity = |v: &VItem| v.stroke.paint.color().3;
    let series = fourier_series(&figure, 10);
    let mut by_radius: Vec<_> = (0..10).collect();
    by_radius.sort_by(|a, b| series.terms[*a].radius.total_cmp(&series.terms[*b].radius));
    let mut vectors = Vec::new();
    let all: Vec<f32> = (by_radius.iter())
        .map(|i| {
            let (circle, vector) = vector(sc.get(arms), *i);
            assert_eq!((circle.stroke.width, vector.stroke.width), (3.0, 1.0));
            let Color(red, green, blue, _) = vector.stroke.paint.color();
            assert_eq!((red, green, blue), (RED.0, RED.1, RED.2));
            assert_eq!(vector.fill.paint, vector.stroke.paint);
            vectors.push(opacity(vector));
            opacity(circle)
        })
        .collect();
    assert!(vectors.is_sorted() && vectors[0] >= 0.35, "{vectors:?}");
    assert!(vectors[0] < 0.6 && (vectors[9] - 1.0).abs() < 1e-6);
    assert!(all.is_sorted() && all[0] >= 0.15, "{all:?}");
    assert!((all[9] - 0.5).abs() < 1e-6);

    // what is done to them stays as they turn
    sc.play(arms.anim().color(BLUE).turn(0.3));
    sc.play(arms.part(&[2, 0]).anim().stroke_color(YELLOW));
    sc.play(arms.anim().turn(0.6));
    let now = sc.get(arms);
    assert_eq!(vector(now, 2).0.stroke.paint, YELLOW.into());
    assert_eq!(vector(now, 3).0.stroke.paint, BLUE.into());
    assert_eq!(vector(now, 3).1.fill.paint, BLUE.into());

    // the curve stays when they go, and fades by itself
    let curve = sc.add(arms.curve());
    let shape = sc.get(curve).points.clone();
    sc.play(FadeOut(arms));
    assert_eq!(sc.get(curve).points, shape);
    sc.play(curve.anim().stroke_color(WHITE));
    sc.play(FadeOut(curve));
    let tl = sc.finish();
    let half = tl.eval_item(curve, 5.5).unwrap();
    assert!((opacity(&half) - 0.5).abs() < 1e-3);
    assert_eq!(half.points, shape);
}

/// The colors along the curve, with where each one is.
fn colors(v: &VItem) -> Vec<(f32, Color)> {
    match &v.stroke.paint {
        Paint::Along(stops) => stops.to_vec(),
        paint => panic!("{paint:?}"),
    }
}

#[test]
fn the_oldest_part_of_the_curve_is_faded() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 10));
    let curve = sc.add(arms.curve().stroke(GREEN, 5.0).fading(0.2));
    let steady = sc.add(arms.curve().fading(1.0));
    let gradient = Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, BLUE]);
    let graded = sc.add(arms.curve().stroke(gradient, 5.0).fading(0.2));
    sc.play(arms.anim().turn(1.7).rate(linear));
    let tl = sc.finish();
    for t in [0.001, 0.1, 0.33, 0.7, 1.0] {
        let v = tl.eval_item(curve, t).unwrap();
        let (stops, count) = (colors(&v), (v.points.len() / 4) as f32);
        let (first, last) = (stops[0], stops[stops.len() - 1]);
        assert_eq!((first.0, last.0), (0.0, 1.0));
        assert!((first.1.3 - 0.2).abs() < 1e-5 && (last.1.3 - 1.0).abs() < 1e-5);
        assert!(
            stops
                .iter()
                .all(|(_, c)| (c.0, c.1, c.2) == (GREEN.0, GREEN.1, GREEN.2))
        );
        // it goes with the turn, although the pieces at the ends are shorter
        let turned = (1.7 * t).min(1.0) * 256.0;
        if turned < 256.0 && count > 2.0 {
            let (before, color) = stops[stops.len() - 2];
            assert!((before - (count - 1.0) / count).abs() < 1e-5);
            let want = 0.2 + 0.8 * (count - 1.0) / turned;
            assert!((color.3 - want).abs() < 1e-3, "{} {want}", color.3);
        }
    }
    // with its own colors where they are
    let v = tl.eval_item(graded, 0.4).unwrap();
    let stops = colors(&v);
    for (s, color) in &stops {
        let x = v.point_from_proportion(*s).x;
        let want = RED.lerp(BLUE, ((x + 2.0) / 4.0).clamp(0.0, 1.0));
        assert!(
            (color.0 - want.0).abs() + (color.2 - want.2).abs() < 0.03,
            "{s}"
        );
    }
    assert!((stops[0].1.3 - 0.2).abs() < 1e-5);
    let v = tl.eval_item(steady, 0.5).unwrap();
    assert_eq!(v.stroke, Stroke::new(YELLOW, 4.0));
}

/// What is done to it starts from its own style, and not from one that is faded already.
#[test]
fn a_faded_curve_is_faded_only_once() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 10));
    let curve = sc.add(arms.curve().fading(0.4));
    sc.play(arms.anim().turn(0.7));
    sc.play(curve.anim().stroke_width(6.0));
    sc.set(curve, |c| c.stroke.width = 8.0);
    sc.play(arms.anim().turn(1.4));
    sc.play(FadeOut(curve));
    let tl = sc.finish();
    for (t, width, opacity) in [
        (1.5, 5.0, 1.0),
        (2.0, 8.0, 1.0),
        (2.5, 8.0, 1.0),
        (3.5, 8.0, 0.5),
    ] {
        let v = tl.eval_item(curve, t).unwrap();
        let stops = colors(&v);
        let ends = [stops[0].1.3, stops[stops.len() - 1].1.3];
        assert!((ends[0] - 0.4 * opacity).abs() < 1e-3, "{t}: {ends:?}");
        assert!((ends[1] - opacity).abs() < 1e-3, "{t}: {ends:?}");
        assert!((v.stroke.width - width).abs() < 1e-3, "{t}");
    }
}

#[test]
fn the_curve_goes_over_the_vectors() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 10).turn(0.4));
    sc.add(arms.curve().stroke(GREEN, 4.0));
    sc.wait(0.1);
    let items = sc.finish().frame_at(0.0).unwrap().items;
    let line = Stroke::new(GREEN, 4.0);
    let at = items.iter().position(|v| v.stroke == line);
    assert!(items.len() > 20 && at == Some(items.len() - 1), "{at:?}");
}

#[test]
fn no_vectors() {
    let series = fourier_series(&Circle(1.0).shift(UP), 0);
    assert!(series.terms.is_empty());
    assert_close(series.at(0.3), UP, 1e-4);
    let mut sc = scene();
    let arms = sc.add(Epicycles(&Circle(1.0).shift(UP), 0));
    let curve = sc.add(arms.curve().fading(0.5));
    sc.play(arms.anim().turn(1.5).vectors(3));
    assert_close(sc.get(arms).tip(), UP, 1e-4);
    assert!(sc.get(curve).points.is_empty());
    assert!(sc.get(arms).root().children.is_empty());
}

#[test]
fn the_arrow_tip_shrinks_with_the_vector() {
    let arms = Epicycles(&pi(), 150);
    let mut longest = 0.0f32;
    for (i, term) in fourier_series(&pi(), 150).terms.iter().enumerate() {
        let points = &vector(&arms, i).1.points;
        let Some(tip) = points.get(4..) else { continue };
        let long = points.get(7).map_or(0.0, |to| to.distance(points[3]));
        assert_eq!(tip.is_empty(), term.radius < 0.005, "{i}: {}", term.radius);
        assert!(long <= term.radius * 0.2 + 1e-5);
        longest = longest.max(long);
    }
    assert!(longest > 0.03 && longest < 0.05, "{longest}");
}

/// Those that are as long as the rounding draw nothing.
#[test]
fn vectors_of_no_length() {
    let series = fourier_series(&Square(2.0).build(), 40);
    let arms = Epicycles(&Square(2.0).build(), 40).turn(0.3);
    let nothing = |i: &usize| series.terms[*i].radius < 1e-6;
    assert!((0..40).filter(nothing).count() > 20);
    for i in 0..40 {
        let (circle, vector) = vector(&arms, i);
        assert_eq!(circle.points.is_empty(), nothing(&i), "{i}");
        assert_eq!(vector.points.is_empty(), nothing(&i), "{i}");
        let all = circle.points.iter().chain(&vector.points);
        assert!(all.into_iter().all(|p| p.is_finite()));
    }
}

#[test]
fn squashed_and_grown() {
    let mut sc = scene();
    let arms = Epicycles(&pi(), 10).turn(0.4).on(&mut sc);
    let curve = sc.add(arms.curve());
    sc.play(GrowFromCenter(arms));
    sc.play(arms.anim().turn(0.6));
    sc.play(FadeOut(arms));
    let tl = sc.finish();
    for t in [0.0, 0.5, 1.0, 1.5, 2.5] {
        let v = tl.eval_item(curve, t).unwrap();
        assert!(v.points.iter().all(|p| p.is_finite()));
        tl.frame_at(t).unwrap();
    }
    let want = fourier_series(&pi(), 10).at(0.6);
    assert_close(tl.eval_item(arms, 2.0).unwrap().tip(), want, 1e-4);
}

#[test]
fn turned_into_something_else() {
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 10).turn(0.4));
    let curve = sc.add(arms.curve());
    let tip = sc.get(arms).tip();
    let square = Square(1.0).on(&mut sc);
    sc.play(Transform(arms, square));
    sc.play(arms.anim().turn(0.7));
    assert_eq!(sc.get(arms).root().points, sc.get(square).points);
    assert!(sc.get(arms).tip().distance(tip) > 0.1);
    sc.clear_updaters(curve);
    sc.play(Transform(curve, square));
    assert_eq!(sc.get(curve).points, sc.get(square).points);
}

/// The tip and the curve stay where they were moved to.
#[test]
fn moved_and_then_turned_into_something_else() {
    let moves: [fn(&mut VItem); 4] = [
        |v| _ = v.shift(RIGHT * 3.0),
        |v| _ = v.rotate_about(1.0, UP),
        |v| _ = v.scale_about(1.7, LEFT),
        |v| {
            _ = v
                .scale_about(0.5, ORIGIN)
                .rotate_about(-2.0, ORIGIN)
                .shift(UL)
        },
    ];
    for (i, by) in moves.into_iter().enumerate() {
        for animated in [false, true] {
            let mut sc = scene();
            let arms = sc.add(Epicycles(&pi(), 10).turn(0.4));
            let curve = sc.add(arms.curve());
            let dot = sc.add(Dot(ORIGIN));
            sc.always(dot, move |dot, cx: &mut UpdateCx| {
                let tip = cx.at(&arms.tip());
                dot.root_mut().move_to(tip);
            });
            match (animated, i) {
                (false, _) => sc.set(arms, |a| by(a.root_mut())),
                (true, 0) => sc.play(arms.anim().shift(RIGHT * 3.0)),
                (true, 1) => sc.play(arms.anim().rotate(1.0)),
                (true, 2) => sc.play(arms.anim().scale(1.7)),
                (true, _) => sc.play(arms.anim().scale(0.5).rotate(-2.0).shift(UL)),
            };
            sc.wait(0.1);
            let start = sc.time();
            let square = Square(1.0).on(&mut sc);
            sc.play(Transform(arms, square));
            sc.wait(0.1);
            let tl = sc.finish();
            let end = |t: f32| *tl.eval_item(curve, t).unwrap().points.last().unwrap();
            let want = end(start - 0.05);
            for k in 0..=21 {
                let t = start + k as f32 / 20.0;
                assert_close(end(t), want, 1e-4);
                let dot = tl.eval_item(dot, t).unwrap();
                assert_close(dot.root().center(), want, 1e-4);
            }
        }
    }
}

/// Where the tip is at `t`: the end of `curve`, what `dot` follows and what `lens` looks at.
#[track_caller]
fn tip_of_all(
    tl: &Timeline,
    (curve, dot, lens): (Handle<VItem>, Handle<VItem>, Handle<InsetView>),
    t: f32,
) -> Vec3 {
    let line = tl.eval_item(curve, t).unwrap();
    let tip = *line.points.last().unwrap();
    let Kind::View { camera, .. } = tl.eval_item(lens, t).unwrap().root().kind else {
        panic!("it is a view");
    };
    assert_close(tl.eval_item(dot, t).unwrap().center(), tip, 1e-4);
    assert_close(camera.focus, tip, 1e-4);
    tip
}

/// The epicycles go back to where they were, hidden, and what follows them does not.
#[test]
fn replaced_by_something_else() {
    let figure = pi();
    let others: [fn(&mut Scene, Handle<Epicycles>); 3] = [
        |sc, arms| {
            let other = Epicycles(&Square(2.0).build(), 30).move_to(RIGHT * 4.0);
            sc.play(ReplacementTransform(arms, other));
        },
        |sc, arms| {
            let fewer = sc.get(arms).clone().turn(0.9).vectors(4).move_to(UP * 2.0);
            sc.play(ReplacementTransform(arms, fewer));
        },
        |sc, arms| {
            // they turn on their own, also once they are hidden
            sc.always(arms, |arms, cx: &mut UpdateCx| {
                arms.set_turn(0.6 + 0.2 * cx.t())
            });
            sc.play(ReplacementTransform(arms, Square(1.0).move_to(DL)));
        },
    ];
    for (i, turn_into) in others.into_iter().enumerate() {
        let mut sc = scene();
        let arms = sc.add(Epicycles(&figure, 30).turn(0.6));
        let curve = sc.add(arms.curve());
        let dot = sc.add(Dot(ORIGIN));
        sc.always(dot, move |dot, cx: &mut UpdateCx| {
            let tip = cx.at(&arms.tip());
            dot.root_mut().move_to(tip);
        });
        let lens = sc.add(Inset(4.0, 3.0).look_at(arms.tip(), 0.6));
        let all = (curve, dot, lens);
        let start = sc.get(arms).tip();
        turn_into(&mut sc, arms);
        let recorded = (sc.get(curve).clone(), sc.get(dot).center());
        sc.wait(1.0);
        sc.show(arms);
        let shown = sc.get(arms).tip();
        assert_close(*sc.get(curve).points.last().unwrap(), shown, 1e-5);
        sc.wait(1.0);
        let tl = sc.finish();

        assert_close(tip_of_all(&tl, all, 0.0), start, 1e-4);
        let last = tip_of_all(&tl, all, 1.0f32.next_down());
        assert!(last.distance(start) > 0.1, "{i}: {last}");
        let line = |t| tl.eval_item(curve, t).unwrap();
        let seen = line(1.0f32.next_down());
        for t in [1.0, 1.0f32.next_up(), 1.3, 1.99] {
            assert_close(tip_of_all(&tl, all, t), last, 1e-4);
            assert_eq!(line(t).points.len(), seen.points.len(), "{i}, {t}");
            for (p, q) in line(t).points.iter().zip(&seen.points) {
                assert_close(*p, *q, 1e-4);
            }
        }
        assert_eq!(recorded.0.points, line(1.0).points);
        assert_close(recorded.1, last, 1e-4);
        // once they are shown again it goes with them
        assert_close(tip_of_all(&tl, all, 2.0), shown, 1e-4);

        // it depends only on the time, and not on what was looked at before
        let times = [0.0, 0.7, 1.0, 1.5, 2.5];
        let frames = times.map(|t| tl.frame_at(t).unwrap());
        for k in 0..20 {
            let k = 7 * k % times.len();
            assert_eq!(tl.frame_at(times[k]).unwrap(), frames[k], "{i}, {k}");
        }
    }
}

#[test]
fn between_two() {
    let a = Epicycles(&pi(), 12).turn(0.2).vectors(3);
    let mut b = a.clone().turn(0.6).vectors(8);
    b.root_mut().shift(RIGHT * 2.0);
    let half = a.interpolate(&b, 0.5);
    let mut want = a.clone().turn(0.4);
    want.set_vectors(5);
    let whole = want.root().children[..5].iter().enumerate();
    for (i, child) in whole {
        for (p, q) in (vector(&half, i).1.points.iter()).zip(&child.children[1].points) {
            assert_close(*p, *q + RIGHT, 1e-4);
        }
    }
    assert_eq!(a.interpolate(&b, 0.0).root(), a.root());
    assert_eq!(a.interpolate(&b, 1.0).root(), b.root());
    // of others it is only the drawing
    let other = Epicycles(&Square(2.0).build(), 4).turn(0.5);
    let half = a.interpolate(&other, 0.5);
    assert!(
        half.root()
            .bounding_box()
            .is_some_and(|(lo, _)| lo.is_finite())
    );
}

/// It does not depend on the way there, however many turns there are.
#[test]
fn it_does_not_drift() {
    let series = fourier_series(&pi(), 400);
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 400));
    sc.play(arms.anim().turn(4096.25).duration(2.0));
    sc.play(arms.anim().turn(-1000.75));
    assert_close(sc.get(arms).tip(), series.at(0.25), 1e-5);
    let tl = sc.finish();
    let later = tl.eval_item(arms, 1.3).unwrap().tip();
    tl.eval_item(arms, 0.1).unwrap();
    assert_eq!(tl.eval_item(arms, 1.3).unwrap().tip(), later);
    assert_close(
        tl.eval_item(arms, 2.0).unwrap().tip(),
        series.at(0.25),
        1e-5,
    );
    // a part of a turn that needs all of the digits: 200 times it has too many for an f32
    let far = 4096.3f32;
    let arms = Epicycles(&pi(), 400).turn(far);
    assert_close(arms.tip(), series.at(far.fract()), 1e-5);
    assert_close(series.at(far), series.at(far.fract()), 1e-5);
}

/// So many turns that there is nothing left of the last one.
#[test]
fn a_huge_turn() {
    for turn in [1e6f32, 16_777_215.0, 1e16, -1e16, 1e18, f32::MAX, f32::MIN] {
        let mut sc = scene();
        let arms = sc.add(Epicycles(&pi(), 10).turn(turn));
        let curve = sc.add(arms.curve().fading(0.3));
        let v = sc.get(curve);
        assert!(v.points.len() <= 4 * 257, "{turn}: {}", v.points.len());
        assert!(v.points.iter().all(|p| p.is_finite()));
        let stops = colors(v);
        assert!(stops.iter().all(|(s, c)| s.is_finite() && c.3.is_finite()));
        assert!(stops.is_sorted_by(|a, b| a.0 < b.0));
        assert!((stops[0].1.3 - 0.3).abs() < 1e-5);
        assert_eq!(v.points.last(), Some(&sc.get(arms).tip()));
        let whole = Epicycles(&pi(), 10).tip();
        assert_close(sc.get(arms).tip(), whole, 1e-4);
    }
}

#[test]
#[should_panic(expected = "fernim: ")]
fn nothing_to_go_along() {
    let _ = fourier_series(&VItem::empty(), 5);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn a_single_point() {
    let _ = Epicycles(&Polyline([UP, UP, UP]).build(), 5);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn a_turn_that_is_not_finite() {
    let _ = Epicycles(&pi(), 5).turn(f32::NAN);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn a_curve_of_another_scene() {
    let mut other = scene();
    other.add(Dot(ORIGIN));
    let arms = other.add(Epicycles(&pi(), 5));
    scene().add(arms.curve());
}

#[test]
fn a_thousand_vectors() {
    let corners = pi_corners();
    let series = fourier_series(&pi(), 1000);
    let off = error(&series, &corners);
    assert!(off < 0.004, "{off}");
    let mut sc = scene();
    let arms = sc.add(Epicycles(&pi(), 1000).turn(0.9));
    let curve = sc.add(arms.curve());
    assert_close(sc.get(arms).tip(), series.at(0.9), 1e-5);
    let v = sc.get(curve);
    assert_eq!(v.points.last(), Some(&sc.get(arms).tip()));
    assert!(points_of(v).iter().all(|p| p.is_finite()));
    // more of them than points in the figure
    let many = fourier_series(&Square(2.0).build(), 20_000);
    assert!(
        many.terms
            .iter()
            .all(|t| t.radius.is_finite() && t.angle.is_finite())
    );
    assert_close(many.at(0.0), Square(2.0).build().points[0], 1e-3);
}
