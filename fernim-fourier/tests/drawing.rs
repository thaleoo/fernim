//! `FourierDrawing`: the vectors, the line, its glow and the point, in one item.

use fernim_core::prelude::*;
use fernim_core::scene::{Inset, Theme};
use fernim_core::timeline::Timeline;
use fernim_fourier::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3, by: f32) {
    assert!(a.distance(b) <= by, "{a} is not {b}");
}

/// Something with corners, twice as wide as it is high.
fn flag() -> VItem {
    let corners = [
        (-2., 1.),
        (-2., -1.),
        (0., -0.5),
        (2., -1.),
        (1., 0.),
        (2., 1.),
    ];
    Polygon(corners.map(|(x, y)| Vec3::new(x, y, 0.0))).build()
}

fn at(tl: &Timeline, d: Handle<Drawing>, t: f32) -> Drawing {
    tl.eval_item(d, t).unwrap().clone()
}

fn part(d: &Drawing, i: usize) -> &VItem {
    &d.root().children[i]
}

/// The size and the center of the figure.
fn figure(d: &Drawing) -> ([f32; 2], Vec3) {
    let figure = part(d, 0);
    ([figure.width(), figure.height()], figure.center())
}

/// The line itself, without its glow.
fn line(d: &Drawing) -> &VItem {
    part(d, 3).children.last().unwrap()
}

/// The line that goes out, without its glow.
fn old(d: &Drawing) -> Option<&VItem> {
    part(d, 2).children.first()?.children.last()
}

fn pen(d: &Drawing) -> &VItem {
    part(d, 4)
}

/// The opacity of a paint at its two ends.
fn alphas(paint: &Paint) -> [f32; 2] {
    match paint {
        Paint::Solid(c) => [c.3; 2],
        Paint::Along(stops) => [stops[0].1.3, stops[stops.len() - 1].1.3],
        other => panic!("{other:?}"),
    }
}

#[test]
fn three_lines_are_enough() {
    let mut sc = scene();
    let d = FourierDrawing(flag(), 30).on(&mut sc);
    sc.play(FadeIn(d));
    sc.play(d.spin_until(1.0).duration(2.0));
    let tl = sc.finish();
    let first = at(&tl, d, 1.0);
    assert!(line(&first).points.is_empty() && old(&first).is_none());
    let last = at(&tl, d, tl.duration());
    let points = &line(&last).points;
    assert_close(points[0], points[points.len() - 1], 1e-4);
    assert_close(last.tip(), points[0], 1e-4);
    assert_eq!(pen(&last).points, [last.tip()]);
    // as large as fits
    let (size, center) = figure(&last);
    assert!(
        (size[1] - 6.0).abs() < 1e-3 && (size[0] - 12.0).abs() < 1e-3,
        "{size:?}"
    );
    assert_close(center, ORIGIN, 1e-4);
}

#[test]
fn it_fits_the_frame() {
    let square = || Square(1.0).build();
    for (resolution, shape, size) in [
        ((1920, 1080), square(), [6.0, 6.0]),
        ((1080, 1920), square(), [2.5, 2.5]),
        ((1080, 1920), flag(), [2.5, 1.25]),
    ] {
        let mut sc = Scene::new(SceneConfig {
            width: resolution.0,
            height: resolution.1,
            ..SceneConfig::default()
        });
        let d = sc.add(FourierDrawing(shape, 10));
        let d = sc.get(d);
        let is = figure(d).0;
        let off = (is[0] - size[0]).abs() + (is[1] - size[1]).abs();
        assert!(off < 1e-3, "{is:?} is not {size:?}");
        let thin = if resolution.0 < resolution.1 {
            0.6
        } else {
            1.0
        };
        assert_eq!(line(d).stroke.width, 6.0 * thin);
    }
}

#[test]
fn told_how_high_and_where() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 40).height(3.0).move_to(UR));
    let (size, center) = figure(sc.get(d));
    assert!((size[1] - 3.0).abs() < 1e-4);
    assert_close(center, UR, 1e-4);
    assert!(sc.get(d).tip().distance(UR) < 4.0);
}

#[test]
fn the_line_is_that_of_the_epicycles() {
    let mut sc = scene();
    let shape = flag().scale(3.0);
    let arms = sc.add_hidden(Epicycles(&shape, 40));
    let curve = sc.add(arms.curve().stroke(YELLOW, 6.0).fading(0.35));
    let d = sc.add(FourierDrawing(shape, 40).color(YELLOW).height(6.0));
    let go = |turn| (arms.anim().turn(turn), d.spin_until(turn).duration(1.0));
    let mut check = |turn: f32| {
        sc.play(go(turn));
        let (d, curve) = (sc.get(d), sc.get(curve));
        let (a, b) = (line(d), curve.root());
        assert_eq!(a.points.len(), b.points.len(), "at {turn}");
        for (p, q) in a.points.iter().zip(&b.points) {
            assert_close(*p, *q, 2e-3);
        }
        assert_eq!(alphas(&a.stroke.paint)[1], alphas(&b.stroke.paint)[1]);
        assert!((alphas(&a.stroke.paint)[0] - alphas(&b.stroke.paint)[0]).abs() < 1e-3);
    };
    check(0.3);
    check(1.0);
    check(1.7);
}

#[test]
fn the_color_of_the_theme() {
    let mut sc = scene();
    sc.set_theme(Theme::new().accent(RED).color(GREEN));
    let d = sc.add(FourierDrawing(flag(), 5));
    let d = sc.get(d);
    assert_eq!(line(d).stroke.paint, Paint::from(RED));
    assert_eq!(pen(d).fill.paint, Paint::from(GREEN));
    let glow = &part(d, 3).children[0];
    assert!(alphas(&glow.stroke.paint)[0] < 0.1);
}

#[test]
fn no_glow() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 5).glow(false).line_width(3.0));
    let d = sc.get(d);
    assert_eq!(part(d, 3).children.len(), 1);
    assert_eq!(line(d).stroke.width, 3.0);
}

/// How far the line is from the outline at most, with its `n` largest or slowest vectors.
fn off(n: usize, largest: bool) -> f32 {
    let mut sc = scene();
    // a star that is rough: some of its fast vectors are larger than the slow ones
    let corner = |k: usize| {
        let (r, a) = ([3.0, 1.2][k % 2], k as f32 / 14.0 * TAU);
        Vec3::new(r * a.cos(), r * a.sin(), 0.0)
    };
    let star = Polygon((0..14).map(corner)).build();
    let drawing = FourierDrawing(star.clone(), n).height(star.height());
    let d = sc.add(if largest {
        drawing.largest_first()
    } else {
        drawing
    });
    sc.play(d.spin_until(1.0).duration(1.0));
    let d = sc.get(d);
    let to_line = |p: Vec3| {
        let ends = line(d).points.iter().map(|q| p.distance(*q));
        ends.fold(f32::INFINITY, f32::min)
    };
    (0..14).map(|k| to_line(corner(k))).fold(0.0, f32::max)
}

#[test]
fn the_largest_are_more_like_it() {
    for n in [2, 5, 10, 20] {
        let (slow, large) = (off(n, false), off(n, true));
        assert!(large <= slow + 1e-3, "{n}: {large} and {slow}");
    }
    assert!(off(5, true) < 0.5 * off(5, false));
}

#[test]
fn vectors_come_and_go() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 30).vectors(1));
    assert_eq!(sc.get(d).shown(), 1.0);
    sc.play((d.spin(0.2), d.anim().vectors(20)));
    assert_eq!(sc.get(d).shown(), 20.0);
    sc.play(d.anim().vectors(1000));
    assert_eq!(sc.get(d).shown(), 30.0);
    let tl = sc.finish();
    let mut before = 1.0;
    for i in 0..=120 {
        let now = at(&tl, d, i as f32 / 60.0).shown();
        assert!(now >= before);
        before = now;
    }
}

#[test]
fn another_line_in_the_middle_of_a_turn() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25));
    sc.play(d.spin(0.2));
    sc.wait(2.0);
    let t = sc.time();
    sc.play((d.restart(), d.spin(0.4), d.anim().vectors(10)));
    let after = sc.time();
    sc.wait(1.0);
    let tl = sc.finish();

    let (was, now) = (at(&tl, d, t - 1e-3), at(&tl, d, t + 0.02));
    let gone = old(&now).unwrap();
    assert_eq!(gone.points.len(), line(&was).points.len());
    for (p, q) in gone.points.iter().zip(&line(&was).points) {
        assert_close(*p, *q, 0.02);
    }
    // the new one goes on from the same point
    let first = line(&now).points[0];
    assert_close(first, *gone.points.last().unwrap(), 0.02);
    assert_close(*line(&now).points.last().unwrap(), now.tip(), 1e-4);
    // the old one stays still and goes out
    let half = at(&tl, d, t + 0.5);
    assert_eq!(old(&half).unwrap().points, gone.points);
    let alpha = |d: &Drawing| alphas(&old(d).unwrap().stroke.paint)[1];
    assert!((alpha(&half) - 0.5).abs() < 1e-3 && alpha(&now) > 0.95);
    assert!(old(&at(&tl, d, after)).is_none());
}

#[test]
fn it_starts_twice() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25));
    sc.play(d.spin(0.5));
    sc.play(d.restart().duration(0.5));
    sc.play(d.restart());
    sc.wait(0.5);
    let tl = sc.finish();
    let d = at(&tl, d, tl.duration());
    let points = &line(&d).points;
    // half a second, as it speeds up, and 2 more
    let mut other = scene();
    let e = other.add(FourierDrawing(flag(), 25));
    other.play(e.spin_until(1.25).duration(1.0));
    let e = other.get(e);
    assert_close(e.tip(), d.tip(), 1e-3);
    assert!(points[0].distance(d.tip()) > 0.1);
}

#[test]
fn turns_count_from_the_new_line() {
    let whole = |sc: &mut Scene, d: Handle<Drawing>| {
        let d = sc.get(d);
        let points = &line(d).points;
        assert_close(points[0], points[points.len() - 1], 1e-3);
        points[0]
    };
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25));
    sc.play(d.spin(0.25).duration(0.8));
    sc.wait(3.3);
    let t = sc.time();
    let restart = d.restart();
    sc.play((restart, d.spin_until(1.0)));
    // it keeps its speed and slows down in the last second
    assert!((sc.time() - t - 4.5).abs() < 1e-3, "{}", sc.time() - t);
    let first = whole(&mut sc, d);

    sc.play(d.restart());
    sc.play(d.spin_until(1.0).duration(3.0));
    assert_close(whole(&mut sc, d), first, 1e-3);
    sc.play((d.restart(), d.spin(-0.5).until(-1.0)));
    assert_close(whole(&mut sc, d), first, 1e-3);
}

#[test]
#[should_panic(expected = "it is at 0.7")]
fn a_turn_that_is_behind() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25));
    sc.play(d.spin(0.5).until(3.0));
    sc.play(d.restart());
    sc.play(d.spin(0.5).until(0.7));
    sc.play(d.spin_until(0.5));
}

#[test]
fn only_the_line_is_left() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25).outline(0.5));
    sc.play(d.spin_until(1.0).duration(1.0));
    assert!(alphas(&line(sc.get(d)).stroke.paint)[0] < 0.5);
    sc.play(d.finish());
    let end = sc.get(d);
    assert_eq!(alphas(&line(end).stroke.paint), [1.0, 1.0]);
    assert_eq!(line(end).fill.opacity, 0.0);
    for i in [0, 1, 4] {
        for v in part(end, i).family() {
            let seen = alphas(&v.stroke.paint)[1] * v.stroke.width + v.fill.opacity;
            assert!(v.points.is_empty() || seen == 0.0, "part {i}");
        }
    }
    // and they come back
    sc.play(d.restart());
    let back = sc.get(d);
    assert!(pen(back).fill.opacity > 0.9);
    sc.play((d.spin_until(1.0).duration(1.0), d.finish().fill(0.4)));
    assert_eq!(line(sc.get(d)).fill.opacity, 0.4);
}

#[test]
fn moved_scaled_and_faded() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25).height(2.0));
    sc.play(d.spin_until(0.6).duration(1.0));
    let was = sc.get(d).clone();
    sc.play(d.anim().scale(2.0).shift(UP));
    let now = sc.get(d);
    for (p, q) in line(&was).points.iter().zip(&line(now).points) {
        assert_close(*q, *p * 2.0 + UP, 1e-3);
    }
    assert_close(now.tip(), was.tip() * 2.0 + UP, 1e-3);
    sc.play(d.anim().move_to(LEFT * 2.0));
    assert_close(figure(sc.get(d)).1, LEFT * 2.0, 1e-4);
    sc.play(d.anim().opacity(0.5));
    let faded = sc.get(d);
    assert!((alphas(&line(faded).stroke.paint)[1] - 0.5).abs() < 1e-3);
    let glow = &part(faded, 3).children[0];
    assert!(alphas(&glow.stroke.paint)[1] < 0.05);
    sc.play(FadeOut(d));
    let tl = sc.finish();
    assert!(
        !tl.frame_at(tl.duration())
            .unwrap()
            .items
            .iter()
            .any(|_| true)
    );
}

#[test]
fn the_tip_for_others() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 60));
    sc.play(d.spin(0.1));
    let inset = sc.add(Inset(3.0, 2.0).look_at(d.tip(), 0.5));
    sc.play(sc.camera().anim().zoom(5.0).follow(d.tip_of(10)));
    let from = sc.time();
    sc.wait(2.0);
    let tl = sc.finish();
    assert!(tl.eval_item(inset, from).is_some());
    for i in 0..60 {
        let t = from + i as f32 / 30.0;
        let focus = tl.frame_at(t).unwrap().camera.focus;
        let tip = at(&tl, d, t).tip();
        assert!(focus.distance(tip) < 0.5 && focus != tip, "{focus} {tip}");
    }
}

#[test]
fn any_order_of_frames() {
    let mut sc = scene();
    let d = FourierDrawing(flag(), 25).vectors(3).on(&mut sc);
    sc.play((FadeIn(d), d.spin(0.3)));
    sc.play((d.restart(), d.anim().vectors(25)));
    sc.play(d.spin_until(1.0));
    sc.play(d.finish().fill(0.2));
    let tl = sc.finish();
    let n = (tl.duration() * 20.0) as usize;
    let frame = |i: usize| format!("{:?}", at(&tl, d, i as f32 / 20.0).root());
    let forwards: Vec<_> = (0..n).map(frame).collect();
    let backwards: Vec<_> = (0..n).rev().map(frame).collect();
    assert!(forwards.iter().eq(backwards.iter().rev()));
}

#[test]
fn between_two() {
    let mut sc = scene();
    let d = sc.add(FourierDrawing(flag(), 25));
    sc.play(d.spin_until(0.5).duration(1.0));
    let square = Square(2.0).build();
    sc.play(Transform(d, square));
    let end = sc.get(d);
    assert!((end.root().height() - 2.0).abs() < 1e-3);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn nothing_to_draw() {
    scene().add(FourierDrawing(VItem::empty(), 5));
}

#[test]
#[should_panic(expected = "the height of a drawing must be finite and positive")]
fn no_height() {
    let _ = FourierDrawing(flag(), 5).height(0.0);
}
