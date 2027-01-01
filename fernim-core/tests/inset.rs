//! `Inset`: a part of the scene seen from near, in a rectangle that comes out of it.

use fernim_core::anim::Clear;
use fernim_core::item::{Kind, Point, RenderList};
use fernim_core::math::rate::RateFn;
use fernim_core::prelude::*;
use fernim_core::scene::{Follow, Inset, InsetView, Theme};
use fernim_core::timeline::{EvalError, Timeline};

/// How wide the frame of a video of 16:9 is.
const FRAME_WIDTH: f32 = 8.0 * 16.0 / 9.0;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn vertical() -> Scene {
    Scene::new(SceneConfig {
        width: 1080,
        height: 1920,
        ..SceneConfig::default()
    })
}

/// A rectangle of the frame: its center and its sides.
#[derive(Clone, Copy, Debug)]
struct Rect {
    center: Vec2,
    size: Vec2,
}

impl Rect {
    fn of(points: &[Vec3]) -> Self {
        let first = points[0].truncate();
        let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| {
            (lo.min(p.truncate()), hi.max(p.truncate()))
        });
        Self {
            center: (lo + hi) / 2.0,
            size: hi - lo,
        }
    }

    fn at(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            center: Vec2::new(x, y),
            size: Vec2::new(width, height),
        }
    }

    /// Whether `p` is inside, and not at its edges.
    fn has(&self, p: Vec2) -> bool {
        let far = (p - self.center).abs();
        far.x < self.size.x / 2.0 - 1e-4 && far.y < self.size.y / 2.0 - 1e-4
    }

    fn corners(&self) -> [Vec2; 4] {
        [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
            .map(|(x, y)| self.center + Vec2::new(x, y) * self.size / 2.0)
    }
}

#[track_caller]
fn assert_same(a: Rect, b: Rect) {
    let off = (a.center - b.center).length() + (a.size - b.size).length();
    assert!(off < 1e-3, "{a:?} is not {b:?}");
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-3, "{a} is not {b}");
}

/// The insets that are drawn at `t`: the camera of each, where it is and the item.
fn drawn(tl: &Timeline, t: f32) -> Vec<(Camera, Rect, VItem)> {
    let items = tl.frame_at(t).unwrap().items.into_iter();
    let views = items.filter_map(|v| match v.kind {
        Kind::View { camera, .. } => Some((camera, Rect::of(&v.points), v)),
        _ => None,
    });
    views.collect()
}

/// The only inset that is drawn at `t`.
#[track_caller]
fn seen(tl: &Timeline, t: f32) -> (Camera, Rect) {
    let mut all = drawn(tl, t);
    assert_eq!(all.len(), 1, "at {t}");
    let (camera, rect, _) = all.remove(0);
    (camera, rect)
}

/// Where `height` units around `p` are seen through the camera of the scene at `t`, in the
/// proportion of 4 by 3, without perspective.
fn around(tl: &Timeline, t: f32, p: Vec3, height: f32) -> Rect {
    let cam = tl.frame_at(t).unwrap().camera;
    assert_eq!(cam.fov, 0.0);
    let high = height * 8.0 / cam.height;
    let at = cam.project(p).unwrap();
    Rect::at(at.x, at.y, high * 4.0 / 3.0, high)
}

/// Whether two cameras are at the same distance from what they look at.
#[track_caller]
fn assert_as_far(a: &Camera, b: &Camera) {
    let slope = |c: &Camera| (c.fov / 2.0).tan() / c.height;
    assert!((slope(a) - slope(b)).abs() < 1e-5, "{a:?}, {b:?}");
}

#[test]
fn it_starts_where_it_looks() {
    let p = Vec3::new(1.5, 0.5, 0.3);
    let turned = |c: &mut Camera| {
        (c.theta, c.phi, c.roll) = (0.4, 0.9, 0.2);
        (c.focus, c.height) = (UP * 0.5, 5.0);
    };
    let moved = |c: &mut Camera| c.focus = RIGHT * 2.0;
    let zoomed = |c: &mut Camera| (c.focus, c.height) = (RIGHT, 3.0);
    let changes: [&dyn Fn(&mut Camera); 4] = [&|_| {}, &moved, &zoomed, &turned];
    for change in changes {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, |c| change(c));
        let lens = Inset(4.0, 3.0).to_edge(UR, 0.4).look_at(p, 0.6);
        let lens = lens.on(&mut sc);
        sc.play(lens.open());
        let tl = sc.finish();
        let (camera, rect) = seen(&tl, 0.0);
        assert_same(rect, around(&tl, 0.0, p, 0.6));
        let outer = tl.frame_at(0.0).unwrap().camera;
        assert_close(camera.focus, p);
        assert_eq!((camera.height, camera.fov), (0.6, 0.0));
        let angles = |c: &Camera| [c.theta, c.phi, c.roll];
        assert_eq!(angles(&camera), angles(&outer));
        // half way: its center and its sides are half way too
        let half = seen(&tl, 0.5).1;
        let end = Rect::at(FRAME_WIDTH / 2.0 - 2.4, 2.1, 4.0, 3.0);
        assert_same(half, half_of(rect, end));
    }
}

fn half_of(a: Rect, b: Rect) -> Rect {
    Rect {
        center: a.center.midpoint(b.center),
        size: a.size.midpoint(b.size),
    }
}

#[test]
fn it_starts_where_it_looks_in_perspective() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| (c.phi, c.fov, c.height) = (0.8, 0.9, 6.0));
    let p = Vec3::new(1.0, 1.5, 0.7);
    let lens = Inset(4.0, 3.0).look_at(p, 0.5).on(&mut sc);
    sc.play(lens.open());
    let tl = sc.finish();
    let (inner, rect) = seen(&tl, 0.0);
    let outer = tl.frame_at(0.0).unwrap().camera;
    assert_as_far(&inner, &outer);
    // the ends of a line through the point that is as tall as what is seen
    let up = outer.rotation() * UP * 0.25;
    let [top, bottom] = [p + up, p - up].map(|p| outer.project(p).unwrap());
    let high = top.y - bottom.y;
    assert_same(
        rect,
        Rect::at(top.x, (top.y + bottom.y) / 2.0, high * 4.0 / 3.0, high),
    );
}

#[test]
fn it_ends_in_its_place() {
    for (mut sc, half_width) in [(scene(), FRAME_WIDTH / 2.0), (vertical(), 2.25)] {
        let corner = Inset(2.0, 1.5).to_edge(DR, 0.25).look_at(UL, 1.0);
        let corner = sc.add(corner);
        let end = Rect::at(half_width - 1.25, -3.0, 2.0, 1.5);
        assert_same(Rect::of(&sc.get(corner).root().points), end);
        sc.play(corner.open());
        sc.wait(1.0);
        let tl = sc.finish();
        for t in [1.0, 1.5, 2.0] {
            assert_same(seen(&tl, t).1, end);
        }
    }
    // the last thing that is said is what counts, as in an item
    let place = |inset: Inset| {
        let mut sc = scene();
        let h = sc.add(inset.look_at(ORIGIN, 1.0));
        Rect::of(&sc.get(h).root().points)
    };
    let inset = || Inset::new(2.0, 1.0);
    assert_same(place(inset()), Rect::at(0.0, 0.0, 2.0, 1.0));
    assert_same(
        place(inset().move_to((1.0, 2.0))),
        Rect::at(1.0, 2.0, 2.0, 1.0),
    );
    let both = inset().move_to((1.0, 2.0)).to_edge(DOWN, 0.5);
    assert_same(place(both), Rect::at(1.0, -3.0, 2.0, 1.0));
    let both = inset().to_edge(DOWN, 0.5).to_edge(LEFT, 0.0);
    let left = 1.0 - FRAME_WIDTH / 2.0;
    assert_same(place(both), Rect::at(left, -3.0, 2.0, 1.0));
    let both = inset().to_edge(DOWN, 0.5).move_to(UP);
    assert_same(place(both), Rect::at(0.0, 1.0, 2.0, 1.0));
}

/// Whatever moves the point, and whenever that was said, all goes with it.
#[test]
fn it_follows_what_moves() {
    type Move = fn(&mut Scene, Handle<VItem>);
    let updater: Move = |sc, dot| {
        sc.always(dot, |d, cx| {
            d.move_to((cx.t().sin(), cx.t().cos()));
        });
    };
    let pinned: Move = |sc, dot| {
        let axes = sc.add(Axes());
        sc.pin(dot, axes.at(1.0, 1.0));
        sc.play(axes.anim().x_range(-2.0..=2.0, 1.0).duration(2.0));
    };
    let animated: Move = |sc, dot| sc.play(dot.anim().shift(UL * 2.0).duration(2.0));
    let simulated: Move = |sc, dot| {
        sc.simulate(dot, |d, _, dt| {
            d.shift(RIGHT * dt);
        });
    };
    for change in [updater, pinned, animated, simulated] {
        for camera_follows in [false, true] {
            let mut sc = scene();
            let dot = sc.add(Dot(RIGHT));
            let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(dot, 0.6);
            let lens = lens.on(&mut sc);
            let frame = sc.add(lens.frame());
            let lines = sc.add(lens.lines());
            if camera_follows {
                let cam = sc.camera();
                sc.set(cam, |c| c.height = 4.0);
                let tip = Follow::from(dot);
                sc.always(cam, move |c, cx| c.focus = cx.at(&tip) + LEFT * 0.5);
            }
            sc.play(lens.open());
            change(&mut sc, dot);
            sc.wait(1.0);
            let tl = sc.finish();
            let last = tl.frame_count() - 1;
            // in any order
            for k in [last, 0, 30, 59, 60, 61, 90, last / 2, 1] {
                let t = tl.frame_time(k);
                let p = tl.eval_item(dot, t).unwrap().center();
                let (camera, rect) = seen(&tl, t);
                assert_close(camera.focus, p);
                let small = around(&tl, t, p, 0.6);
                let open = if t < 1.0 { smooth(t) } else { 1.0 };
                let end = Rect::at(FRAME_WIDTH / 2.0 - 2.4, -2.1, 4.0, 3.0);
                let now = Rect {
                    center: small.center.lerp(end.center, open),
                    size: small.size.lerp(end.size, open),
                };
                assert_same(rect, now);
                assert_same(Rect::of(&tl.eval_item(frame, t).unwrap().points), small);
                check_lines(&tl.eval_item(lines, t).unwrap(), small, rect);
            }
        }
    }
}

/// In one `play`, with the point and the camera moving in it.
#[test]
fn all_in_the_same_play() {
    let mut sc = scene();
    let dot = Dot(ORIGIN).on(&mut sc);
    let lens = Inset(4.0, 3.0).to_edge(UL, 0.4).look_at(dot, 0.5);
    let lens = lens.on(&mut sc);
    let cam = sc.camera();
    sc.play((
        lens.open(),
        dot.anim().shift(RIGHT * 3.0),
        cam.anim().zoom(2.0).shift(DOWN),
    ));
    let tl = sc.finish();
    for t in [0.0, 0.2, 0.7, 1.0] {
        let p = tl.eval_item(dot, t).unwrap().center();
        assert_close(seen(&tl, t).0.focus, p);
    }
    assert_same(seen(&tl, 0.0).1, around(&tl, 0.0, ORIGIN, 0.5));
}

#[test]
fn among_other_animations() {
    let mut sc = vertical();
    let dot = sc.add(Dot(RIGHT));
    let lens = Inset(2.0, 1.5).to_edge(DOWN, 0.4).look_at(dot, 0.5);
    let lens = lens.on(&mut sc);
    let steps = Succession((
        dot.anim().shift(UP),
        lens.open().rate(linear),
        FadeIn(lens.frame()),
        lens.close().rate(linear),
        Wait(1.0),
    ));
    // five steps of 2 s
    sc.play(steps.duration(10.0));
    let tl = sc.finish();
    assert!(drawn(&tl, 1.9).is_empty());
    let small = Rect::at(1.0, 1.0, 2.0 / 3.0, 0.5);
    let end = Rect::at(0.0, -2.85, 2.0, 1.5);
    for (t, want) in [
        (2.0, small),
        (3.0, half_of(small, end)),
        (4.0, end),
        (6.0, end),
        (7.0, half_of(small, end)),
    ] {
        assert_same(seen(&tl, t).1, want);
    }
    assert!(drawn(&tl, 8.0).is_empty());
}

#[test]
fn an_animation_may_add_it() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT));
    let lens = Inset(4.0, 3.0).look_at(dot, 0.5).into_target();
    sc.play((dot.anim().shift(UP), FadeIn(&lens)));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_close(seen(&tl, 0.0).0.focus, RIGHT);
    assert_close(seen(&tl, 1.5).0.focus, RIGHT + UP);
}

#[test]
fn closed_and_open_again() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT));
    let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(dot, 0.6);
    let lens = lens.on(&mut sc);
    let before = sc.get(lens).clone();
    sc.play(lens.open());
    assert_eq!(sc.get(lens), &before);
    sc.play((lens.close(), dot.anim().shift(UP)));
    sc.wait(1.0);
    sc.play(lens.open().duration(2.0).rate(linear));
    sc.play(lens.close());
    sc.play(FadeIn(lens));
    let tl = sc.finish();
    let up = RIGHT + UP;
    let end = Rect::at(FRAME_WIDTH / 2.0 - 2.4, -2.1, 4.0, 3.0);
    assert_same(seen(&tl, 1.0).1, end);
    let near = 2.0 - 1e-4;
    assert_same(seen(&tl, near).1, around(&tl, near, up, 0.6));
    assert!(drawn(&tl, 2.0).is_empty() && drawn(&tl, 2.9).is_empty());
    let small = around(&tl, 3.0, up, 0.6);
    assert_same(seen(&tl, 3.0).1, small);
    assert_same(seen(&tl, 4.0).1, half_of(small, end));
    assert_same(seen(&tl, 5.0).1, end);
    // and it is shown in its place
    assert_same(seen(&tl, 6.5).1, end);
}

#[test]
fn faded() {
    let mut sc = scene();
    let lens = Inset(4.0, 3.0).look_at(UP, 0.6).border(YELLOW, 3.0);
    let lens = lens.on(&mut sc);
    sc.play(FadeIn(lens).rate(linear));
    sc.play(FadeOut(lens).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    for (t, opacity) in [(0.25, 0.25), (1.0, 1.0), (1.75, 0.25)] {
        let (camera, rect, v) = drawn(&tl, t).remove(0);
        assert_close(camera.focus, UP);
        assert_same(rect, Rect::at(0.0, 0.0, 4.0, 3.0));
        assert!((v.fill.opacity - opacity).abs() < 1e-4);
        assert!((v.stroke.paint.color().3 - opacity).abs() < 1e-4);
    }
    assert!(drawn(&tl, 2.5).is_empty());
}

#[test]
fn zoomed_by_an_animation() {
    let mut sc = scene();
    let lens = sc.add(Inset(4.0, 3.0).to_edge(UP, 0.4).look_at(ORIGIN, 1.0));
    let frame = sc.add(lens.frame());
    sc.play(lens.anim().height(0.25).rate(linear));
    let tl = sc.finish();
    // the zoom is even
    for (t, height) in [(0.0, 1.0), (0.5, 0.5), (1.0, 0.25)] {
        let (camera, rect) = seen(&tl, t);
        assert!((camera.height - height).abs() < 1e-5, "{}", camera.height);
        assert_same(rect, Rect::at(0.0, 2.1, 4.0, 3.0));
        let small = Rect::of(&tl.eval_item(frame, t).unwrap().points);
        assert_same(small, Rect::at(0.0, 0.0, height * 4.0 / 3.0, height));
    }
}

#[test]
fn moved_by_an_animation() {
    let mut sc = scene();
    let lens = sc.add(Inset(4.0, 3.0).look_at(UP, 1.0));
    sc.play(lens.anim().move_to(LEFT * 3.0).scale(0.5).rate(linear));
    sc.play(lens.close().rate(linear));
    let tl = sc.finish();
    assert_same(seen(&tl, 0.5).1, Rect::at(-1.5, 0.0, 3.0, 2.25));
    let end = Rect::at(-3.0, 0.0, 2.0, 1.5);
    assert_same(seen(&tl, 1.0).1, end);
    assert_eq!(seen(&tl, 1.0).0.height, 1.0);
    let small = Rect::at(0.0, 1.0, 4.0 / 3.0, 1.0);
    assert_same(seen(&tl, 1.5).1, half_of(small, end));
}

/// The first instant of something that grows, when it has no size.
#[test]
fn grown_from_nothing() {
    let mut sc = scene();
    let lens = Inset(4.0, 3.0).to_edge(UL, 0.4).look_at(ORIGIN, 1.0);
    let lens = lens.on(&mut sc);
    let frame = sc.add(lens.frame());
    sc.play(GrowFromCenter(lens));
    let tl = sc.finish();
    let small = Rect::of(&tl.eval_item(frame, 0.0).unwrap().points);
    assert_same(small, Rect::at(0.0, 0.0, 4.0 / 3.0, 1.0));
}

#[test]
fn the_frame_is_around_the_point() {
    let mut sc = scene();
    let dot = sc.add(Dot(RIGHT));
    let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(dot, 0.6);
    let lens = lens.border(YELLOW, 3.0).on(&mut sc);
    let frame = lens.frame().on(&mut sc);
    let own = sc.add(lens.frame().stroke(RED, 1.0));
    sc.play((lens.open(), Create(frame).rate(linear)));
    let cam = sc.camera();
    sc.play((cam.anim().zoom(2.0).move_to(RIGHT), dot.anim().shift(UP)));
    sc.play(lens.close());
    sc.wait(1.0);
    let tl = sc.finish();
    for t in [1.0, 1.4, 2.0, 2.5, 3.5] {
        let v = tl.eval_item(frame, t).unwrap();
        let p = tl.eval_item(dot, t).unwrap().center();
        assert_same(Rect::of(&v.points), around(&tl, t, p, 0.6));
        assert_eq!(v.placement, Some(Placement::Screen));
        assert!(!v.has_fill());
    }
    // that of the inset, unless it is told otherwise
    let stroke = |h: Handle<VItem>| tl.eval_item(h, 1.0).unwrap().stroke;
    assert_eq!(stroke(frame), Stroke::new(YELLOW, 3.0));
    assert_eq!(stroke(own), Stroke::new(RED, 1.0));
    // it is drawn side by side
    assert_eq!(tl.eval_item(frame, 0.5).unwrap().points.len(), 8);
}

/// Checks `lines`, which join `small` and `large`, if they should be there.
#[track_caller]
fn check_lines(lines: &VItem, small: Rect, large: Rect) {
    let ends: Vec<[Vec2; 2]> = (lines.children.iter())
        .filter(|v| !v.points.is_empty())
        .map(|v| [v.points[0], v.points[3]].map(Vec3::truncate))
        .collect();
    // `None` if it is at the limit
    let contains = |a: &Rect, b: &Rect| {
        let out = (b.center - a.center).abs() + (b.size - a.size) / 2.0;
        let out = out.max_element();
        ((out - 1e-4).abs() > 5e-5).then_some(out < 1e-4)
    };
    let inside = [contains(&small, &large), contains(&large, &small)];
    if inside.contains(&Some(true)) || inside.contains(&None) && ends.is_empty() {
        assert!(ends.is_empty(), "{small:?}, {large:?}: {ends:?}");
        return;
    }
    assert_eq!(ends.len(), 2, "{small:?}, {large:?}");
    let index = |rect: &Rect, p: Vec2| {
        let near = |q: &Vec2| (*q - p).length() < 1e-3;
        rect.corners().iter().position(near)
    };
    for [a, b] in &ends {
        let (from, to) = (index(&small, *a), index(&large, *b));
        assert!(from.is_some() && from == to, "{a}, {b}: {from:?}, {to:?}");
    }
    let mut sides = Vec::new();
    for [a, b] in ends {
        for i in 1..100 {
            let p = a.lerp(b, i as f32 / 100.0);
            assert!(!small.has(p) && !large.has(p), "{a} to {b} crosses");
        }
        if a.distance(b) < 0.01 {
            continue; // too short to know its direction
        }
        // both are at the same side of it, and each line has them at another one
        let along = (b - a).normalize();
        let away = |p: Vec2| along.perp_dot(p - a);
        let all = small.corners().into_iter().chain(large.corners());
        let (lo, hi) = all.fold((0f32, 0f32), |(lo, hi), p| {
            (lo.min(away(p)), hi.max(away(p)))
        });
        assert!(lo > -1e-3 || hi < 1e-3, "{lo}, {hi}");
        sides.push(hi > -lo);
    }
    if let [first, second] = sides[..] {
        assert_ne!(first, second);
    }
}

/// How far `p` is from the segment between `a` and `b`.
fn away_from([a, b]: [Vec2; 2], p: Vec2) -> f32 {
    let along = b - a;
    let part = (p - a).dot(along) / along.length_squared().max(1e-12);
    p.distance(a + along * part.clamp(0.0, 1.0))
}

/// The most that something of the lines of `now` is away from what is drawn in `other`: its
/// lines and the borders of its rectangles.
fn appears(now: &VItem, other: &VItem, borders: [Rect; 2]) -> f32 {
    let ends = |v: &VItem| [v.points[0], v.points[3]].map(Vec3::truncate);
    let lines = |v: &VItem| -> Vec<[Vec2; 2]> {
        let there = v.children.iter().filter(|v| !v.points.is_empty());
        there.map(ends).collect()
    };
    let mut drawn = lines(other);
    for rect in borders {
        let corners = rect.corners();
        drawn.extend((0..4).map(|i| [corners[i], corners[(i + 1) % 4]]));
    }
    let near = |p: Vec2| {
        let all = drawn.iter().map(|line| away_from(*line, p));
        all.fold(f32::MAX, f32::min)
    };
    let points = lines(now)
        .into_iter()
        .flat_map(|[a, b]| (0..=50).map(move |i| a.lerp(b, i as f32 / 50.0)));
    points.map(near).fold(0.0, f32::max)
}

/// Checks that `lines` go from one instant to the next, 1/240 s later, as the rectangles do.
#[track_caller]
fn check_steps(tl: &Timeline, lens: Handle<InsetView>, frame: Handle<VItem>, lines: Handle<VItem>) {
    let at = |t| {
        let small = Rect::of(&tl.eval_item(frame, t).unwrap().points);
        let shown = tl.eval_item(lens, t).is_some();
        let large = if shown { seen(tl, t).1 } else { small };
        (tl.eval_item(lines, t).unwrap(), [small, large])
    };
    let mut before = at(0.0);
    for k in 1..=(tl.duration() * 240.0) as usize {
        let t = k as f32 / 240.0;
        let now = at(t);
        let corners = |(_, rects): &(VItem, [Rect; 2])| rects.map(|r| r.corners()).concat();
        let moved = corners(&before).into_iter().zip(corners(&now));
        let moved = moved.map(|(a, b)| a.distance(b)).fold(0.0, f32::max);
        let jump = appears(&now.0, &before.0, before.1).max(appears(&before.0, &now.0, now.1));
        assert!(
            jump <= 1.5 * moved + 1e-2,
            "at {t}: {jump}, and it moves {moved}"
        );
        check_lines(&now.0, now.1[0], now.1[1]);
        before = now;
    }
}

/// They come out of the border of the larger rectangle and go back into it.
#[test]
fn the_lines_do_not_jump() {
    for edge in [UL, UR, DL, DR, UP, DOWN, LEFT, RIGHT] {
        for p in [ORIGIN, UP * 2.5, Vec3::new(4.9, -2.0, 0.0), LEFT * 6.0] {
            let mut sc = scene();
            let lens = Inset(4.0, 3.0).to_edge(edge, 0.4).look_at(p, 0.6);
            let lens = lens.on(&mut sc);
            let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
            sc.play(lens.open());
            sc.play(lens.close());
            check_steps(&sc.finish(), lens, frame, lines);
        }
    }
}

#[test]
fn the_lines_do_not_jump_if_the_point_goes_under_it() {
    let around = [
        LEFT * 5.0,
        LEFT * 4.0 + UP * 2.0,
        ORIGIN,
        RIGHT * 5.0 + UP * 0.5,
        UP * 3.0 + RIGHT,
        DOWN * 3.0 + LEFT * 2.0,
    ];
    for from in around {
        for to in [RIGHT * 4.0 + UP, LEFT * 4.5, DOWN * 3.0] {
            let mut sc = scene();
            let dot = sc.add(Dot(from));
            let lens = sc.add(Inset(4.0, 3.0).look_at(dot, 0.6));
            let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
            sc.play(dot.anim().move_to(Vec3::new(0.3, -0.2, 0.0)));
            sc.play(dot.anim().move_to(to));
            check_steps(&sc.finish(), lens, frame, lines);
        }
    }
}

/// What it looks at is always as wide for its height as the inset, so the lines are there too.
#[test]
fn stretched() {
    let mut sc = scene();
    let lens = Inset(3.0, 2.0).look_at(LEFT * 5.0, 0.6).on(&mut sc);
    let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
    sc.set(lens, |l| {
        l.root_mut().stretch(2.0, 0);
    });
    sc.play(lens.open());
    sc.play(
        lens.anim()
            .apply_fn(|p| Vec3::new(p.x * 0.3, p.y + 1.0, p.z)),
    );
    let tl = sc.finish();
    assert_same(
        Rect::of(&tl.eval_item(frame, 1.0).unwrap().points),
        Rect::at(-5.0, 0.0, 1.8, 0.6),
    );
    check_steps(&tl, lens, frame, lines);

    // nor does it fail with no width at all
    let mut sc = scene();
    let lens = Inset(3.0, 2.0).look_at(LEFT * 5.0, 0.6).on(&mut sc);
    let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
    sc.play(lens.open());
    sc.play(lens.anim().apply_fn(|p| Vec3::new(0.0, p.y, p.z)));
    sc.play(lens.close());
    let tl = sc.finish();
    for k in 0..tl.frame_count() {
        let t = tl.frame_time(k);
        for h in [frame, lines] {
            let v = tl.eval_item(h, t).unwrap();
            assert!(
                v.family()
                    .iter()
                    .all(|v| v.points.iter().all(|p| p.is_finite()))
            );
        }
        let items = tl.frame_at(t).unwrap().items;
        assert!(items.iter().all(|v| v.points.iter().all(|p| p.is_finite())));
    }
}

/// Looking at what is drawn at the same time, from its first instant to the last.
#[test]
fn it_follows_what_is_being_drawn() {
    let mut sc = scene();
    let dot = Dot((3.0, 1.0)).on(&mut sc);
    let lens = Inset(1.0, 1.0).look_at(dot, 1.0).on(&mut sc);
    sc.play((Create(dot), lens.open()));
    sc.play(Uncreate(dot).rate(linear));
    // there it has no points for a while
    sc.show(dot);
    sc.play(Uncreate(dot).rate(|a: f32| (a * 1.0005).min(1.0)));
    let nothing = sc.add(VItem::group(Vec::new()));
    let lost = sc.add(Inset(1.0, 1.0).look_at(nothing, 1.0));
    let tl = sc.finish();
    // what is drawn of it first
    let start = tl.eval_item(dot, 1.0).unwrap().points[0];
    let focus = |t| {
        let Kind::View { camera, .. } = tl.eval_item(lens, t).unwrap().root().kind else {
            panic!("no view");
        };
        camera.focus
    };
    assert_close(focus(0.0), start);
    for t in [0.0, 1.0 / 60.0, 1e-6, 1e-3, 1.999, 3.0f32.next_down()] {
        assert!((focus(t) - Vec3::new(3.0, 1.0, 0.0)).length() < 0.1, "{t}");
    }
    assert!((focus(3.0f32.next_down()) - start).length() < 0.01);
    let Kind::View { camera, .. } = tl.eval_item(lost, 3.0).unwrap().root().kind else {
        panic!("no view");
    };
    assert_eq!(camera.focus, ORIGIN);
}

/// What has no points is found where it is drawn, however long the way there is, and what never
/// has them does not hide the rest.
#[test]
fn it_ends_without_points() {
    let mut sc = scene();
    let nothing = sc.add(VItem::group(Vec::new()));
    let mut last = Follow::from(nothing);
    for _ in 0..12 {
        let h = sc.add(VItem::group(Vec::new()));
        sc.always(h, {
            let last = last.clone();
            move |v, cx| {
                let at = cx.at(&last);
                v.shift(at);
            }
        });
        last = h.into();
    }
    let dot = Dot(UP).on(&mut sc);
    sc.always(dot, move |v, cx| {
        let at = cx.at(&last);
        v.shift(at);
    });
    let lens = sc.add(Inset(1.0, 1.0).look_at(dot, 1.0));
    sc.wait(20.0);
    sc.play(Create(dot));
    let tl = sc.finish();
    let Kind::View { camera, .. } = tl.eval_item(lens, 20.0).unwrap().root().kind else {
        panic!("no view");
    };
    assert!(camera.focus.distance(UP) < 0.1, "{}", camera.focus);
}

/// Some rates go back at first, or stay for a while where nothing is drawn.
#[test]
fn it_waits_for_what_is_being_drawn() {
    fn check(rate: RateFn, draws: bool) {
        let mut sc = scene();
        let line = Line((3.0, 1.0), (5.0, 1.0)).on(&mut sc);
        let lens = sc.add(Inset(1.0, 1.0).look_at(line, 1.0));
        if draws {
            sc.play(Create(line).rate(rate));
        } else {
            sc.show(line);
            sc.play(Uncreate(line).rate(rate));
        }
        let tl = sc.finish();
        let mut without = 0;
        for k in 0..60 {
            let t = tl.frame_time(k);
            if !tl.eval_item(line, t).unwrap().points.is_empty() {
                continue;
            }
            without += 1;
            let Kind::View { camera, .. } = tl.eval_item(lens, t).unwrap().root().kind else {
                panic!("no view");
            };
            let off = camera.focus.distance(Vec3::new(3.0, 1.0, 0.0));
            assert!(off < 0.02, "{t}: {}", camera.focus);
        }
        assert!(without > 0);
    }
    for rate in [ease_in_back, ease_in_elastic, ease_in_out_back] {
        check(rate, true);
    }
    for rate in [
        lingering,
        ease_out_back,
        ease_out_elastic,
        ease_in_out_quint,
    ] {
        check(rate, false);
    }
}

/// One that is hidden soon after it is drawn, and one that is drawn where another one is,
/// which has no points either.
#[test]
fn a_short_wait_and_a_double_one() {
    let mut sc = scene();
    let line = Line((3.0, 1.0), (5.0, 1.0)).on(&mut sc);
    let dot = Dot(ORIGIN).on(&mut sc);
    sc.always(dot, {
        let line = Follow::from(line);
        move |dot, cx| {
            let at = cx.at(&line);
            dot.shift(at);
        }
    });
    let near = sc.add(Inset(1.0, 1.0).look_at(line, 1.0));
    let nearer = sc.add(Inset(1.0, 1.0).look_at(dot, 1.0));
    let draw = (
        Create(line).rate(ease_in_back),
        Create(dot).rate(ease_in_back),
    );
    sc.play(draw);
    sc.remove(line);
    sc.wait(1.0);
    let tl = sc.finish();
    for k in 0..38 {
        let t = tl.frame_time(k);
        for lens in [near, nearer] {
            let Kind::View { camera, .. } = tl.eval_item(lens, t).unwrap().root().kind else {
                panic!("no view");
            };
            let off = camera.focus.distance(Vec3::new(3.0, 1.0, 0.0));
            assert!(off < 0.1, "{t}: {}", camera.focus);
        }
    }
}

/// Its border and what is inside of its root go with the rectangle.
#[test]
fn all_of_it_goes_together() {
    let mut sc = scene();
    let border = Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, BLUE]);
    let lens = Inset(4.0, 3.0).look_at(LEFT * 4.0, 0.6);
    let lens = lens.to_edge(DR, 0.4).border(border, 2.0).on(&mut sc);
    let center = sc.get(lens).root().center();
    sc.set(lens, |l| {
        let label = Square(0.5).shift(center + UP * 1.25);
        l.root_mut().children.push(label);
    });
    let frame = sc.add(lens.frame());
    let own = Paint::gradient(LEFT, RIGHT, [RED, BLUE]);
    let other = sc.add(lens.frame().stroke(own.clone(), 1.0));
    sc.play(lens.open());
    sc.play(lens.anim().shift(UP));
    let tl = sc.finish();
    let ends = |v: &VItem| match &v.stroke.paint {
        Paint::Linear { from, to, .. } => [*from, *to].map(Vec3::truncate),
        paint => panic!("{paint:?}"),
    };
    for t in [0.0, 0.3, 0.5, 1.0, 2.0] {
        let items = tl.frame_at(t).unwrap().items;
        let i = (items.iter()).position(|v| matches!(v.kind, Kind::View { .. }));
        let (view, label) = (&items[i.unwrap()], &items[i.unwrap() + 1]);
        let rect = Rect::of(&view.points);
        let off = |[a, b]: [Vec2; 2], rect: Rect| {
            let half = Vec2::X * rect.size.x / 2.0;
            a.distance(rect.center - half) + b.distance(rect.center + half)
        };
        assert!(off(ends(view), rect) < 1e-3, "{t}");
        let k = rect.size.y / 3.0;
        let want = Rect {
            center: rect.center + Vec2::Y * 1.25 * k,
            size: Vec2::splat(0.5 * k),
        };
        assert_same(Rect::of(&label.points), want);
        // that of the frame is the same one
        let frame = tl.eval_item(frame, t).unwrap();
        assert!(off(ends(&frame), Rect::of(&frame.points)) < 1e-3, "{t}");
        // and its own one is where it was said
        assert_eq!(tl.eval_item(other, t).unwrap().stroke.paint, own);
    }
}

/// What else shows it, hides it or changes it.
#[test]
fn with_other_animations() {
    let end = Rect::at(0.0, 0.0, 4.0, 3.0);
    let small = Rect::at(-4.0, 0.0, 0.8, 0.6);
    let open = |sc: &mut Scene| {
        let lens = Inset(4.0, 3.0).look_at(LEFT * 4.0, 0.6).on(sc);
        sc.play(lens.open().rate(linear));
        lens
    };

    // all is cleared, and it comes back whole
    let mut sc = scene();
    let lens = open(&mut sc);
    sc.add(lens.frame());
    sc.add(lens.lines());
    sc.play(Clear());
    let time = sc.time();
    sc.play(lens.open().rate(linear));
    let tl = sc.finish();
    let half = seen(&tl, 1.0 + (time - 1.0) / 2.0);
    assert_same(half.1, end);
    assert!(tl.frame_at(time - 1e-4).unwrap().items.len() >= 4);
    let after = tl.frame_at(time + 0.5).unwrap().items;
    assert_eq!(after.len(), 1);
    assert_same(seen(&tl, time + 0.5).1, half_of(small, end));

    // after a `FadeOut` it starts from its point and is opaque
    let mut sc = scene();
    let lens = open(&mut sc);
    sc.play(FadeOut(lens));
    sc.play(lens.open().rate(linear));
    let tl = sc.finish();
    let view = drawn(&tl, 2.5).remove(0);
    assert_same(view.1, half_of(small, end));
    assert_eq!(
        (view.2.fill.opacity, view.2.stroke.paint.color().3),
        (1.0, 1.0)
    );

    // twice: again from its point, and `close` shows what was closed
    let mut sc = scene();
    let lens = open(&mut sc);
    sc.play(lens.open().rate(linear));
    sc.play(lens.close().rate(linear));
    sc.play(lens.close().rate(linear));
    // and back to its point, where it stays
    sc.play(lens.open().rate(there_and_back));
    sc.wait(1.0);
    let tl = sc.finish();
    assert_same(seen(&tl, 1.0).1, small);
    assert_same(seen(&tl, 1.5).1, half_of(small, end));
    assert_same(seen(&tl, 2.0).1, end);
    assert_same(seen(&tl, 3.0).1, end);
    assert_same(seen(&tl, 5.5).1, small);
}

#[test]
fn turned_into_something_else() {
    let mut sc = scene();
    let lens = sc.add(Inset(4.0, 3.0).look_at(LEFT * 4.0, 0.6));
    let circle = Circle(1.0).fill(RED, 1.0).shift(RIGHT * 3.0);
    let circle = circle.on(&mut sc);
    sc.play(Transform(lens, circle));
    sc.wait(1.0);
    let want = sc.get(circle).clone();
    let tl = sc.finish();
    assert_eq!(drawn(&tl, 0.0).len(), 1);
    let half = tl.frame_at(0.5).unwrap().items;
    assert!(half.iter().any(|v| matches!(v.kind, Kind::View { .. })));
    for t in [1.0, 1.5] {
        assert!(drawn(&tl, t).is_empty());
        let found = &tl.frame_at(t).unwrap().items[0];
        assert_eq!((&found.fill, &found.points), (&want.fill, &want.points));
    }

    // one that is still over what it looks at, but not hidden
    let mut sc = scene();
    let lens = sc.add(Inset(4.0, 3.0).look_at(LEFT * 4.0, 0.6));
    let circle = Circle(1.0).fill(RED, 1.0).shift(RIGHT * 3.0);
    let circle = circle.on(&mut sc);
    sc.play(lens.open().rate(there_and_back));
    sc.play(Transform(lens, circle));
    sc.wait(1.0);
    let want = sc.get(circle).clone();
    let tl = sc.finish();
    for t in [1.9999, 2.0, 2.5] {
        let items = tl.frame_at(t).unwrap().items;
        let is_circle = |v: &&VItem| v.points.len() == want.points.len();
        let found = items.iter().find(is_circle).unwrap();
        assert_same(Rect::of(&found.points), Rect::at(3.0, 0.0, 2.0, 2.0));
    }
    assert_eq!(tl.frame_at(2.0).unwrap().items[0].points, want.points);

    // of another inset it only takes the rectangle
    let mut sc = scene();
    let a = sc.add(Inset(4.0, 3.0).look_at(LEFT * 4.0, 0.6));
    let b = Inset(2.0, 1.0).move_to(UP).look_at(RIGHT, 3.0).on(&mut sc);
    sc.play(Transform(a, b));
    let tl = sc.finish();
    let (camera, rect) = seen(&tl, 1.0);
    assert_same(rect, Rect::at(0.0, 1.0, 2.0, 1.0));
    assert_eq!((camera.focus, camera.height), (LEFT * 4.0, 0.6));
}

#[test]
fn the_lines_do_not_cross_the_frames() {
    let corners = [UL, UR, DL, DR, UP, DOWN, LEFT, RIGHT];
    let points = [ORIGIN, UP * 2.5, Vec3::new(4.9, -2.0, 0.0), LEFT * 6.0];
    for edge in corners {
        for p in points {
            let mut sc = scene();
            let lens = Inset(4.0, 3.0).to_edge(edge, 0.4).look_at(p, 0.6);
            let lens = lens.on(&mut sc);
            let lines = sc.add(lens.lines().stroke(BLUE, 1.0));
            sc.play(lens.open());
            let tl = sc.finish();
            for k in 0..=60 {
                let t = tl.frame_time(k);
                let lines = tl.eval_item(lines, t).unwrap();
                assert_eq!(lines.placement, Some(Placement::Screen));
                let small = around(&tl, t, p, 0.6);
                check_lines(&lines, small, seen(&tl, t).1);
                for line in &lines.children {
                    assert_eq!(line.stroke, Stroke::new(BLUE, 1.0));
                }
            }
        }
    }
}

/// There are lines only while the inset is seen, and they grow from the small frame.
#[test]
fn the_lines_come_and_go_with_it() {
    let mut sc = scene();
    let lens = Inset(4.0, 3.0).to_edge(DR, 0.4).look_at(LEFT * 4.0, 0.6);
    let lens = lens.on(&mut sc);
    let lines = sc.add(lens.lines());
    let count = |v: &VItem| v.children.iter().filter(|v| !v.points.is_empty()).count();
    sc.wait(1.0);
    assert_eq!(count(sc.get(lines)), 0);
    sc.play(lens.open());
    assert_eq!(count(sc.get(lines)), 2);
    sc.play(lens.close().rate(linear));
    sc.wait(1.0);
    sc.show(lens);
    let drawn = lens.lines().on(&mut sc);
    sc.play(Create(drawn).rate(linear));
    let tl = sc.finish();
    let there = |t| count(&tl.eval_item(lines, t).unwrap());
    assert_eq!(
        [0.5, 1.0, 1.05, 2.0, 2.99, 3.0, 3.5, 4.5].map(there),
        [0, 0, 2, 2, 2, 0, 0, 2]
    );
    let whole = tl.eval_item(lines, 4.5).unwrap();
    let half = tl.eval_item(drawn, 4.5).unwrap();
    for (whole, half) in whole.children.iter().zip(&half.children) {
        assert_close(half.points[0], whole.points[0]);
        assert_close(half.points[3], whole.points[0].midpoint(whole.points[3]));
    }
}

#[test]
fn a_follow_of_each_kind() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(0.0..=3.0, 1.0));
    let dot = sc.add(Dot(LEFT));
    let label = sc.add(Square(1.0).facing());
    let fixed = sc.add(Square(1.0).move_to((4.0, 2.0)).fixed());
    let group = sc.add(vgroup![Dot(DOWN), Dot(UP)]);
    let part = sc.resolve(group.part(&[1]));
    let time = sc.add(ValueTracker(0.0));
    let cam = sc.camera();
    sc.set(cam, |c| (c.focus, c.height) = (RIGHT, 4.0));
    let follows: Vec<(Follow, Vec3)> = vec![
        (Vec3::new(1.0, 2.0, 3.0).into(), Vec3::new(1.0, 2.0, 3.0)),
        ((1.0, 2.0).into(), Vec3::new(1.0, 2.0, 0.0)),
        (Point(UP).into(), UP),
        (axes.at(3.0, 1.0).into(), sc.get(axes).c2p(3.0, 1.0) + UP),
        (dot.into(), LEFT + UP),
        (label.into(), UP),
        (part.into(), UP * 2.0),
        // what is seen where it is
        (fixed.into(), RIGHT * 3.0 + UP * 1.5),
        (
            Follow::new(move |cx| RIGHT * (cx.value(time) + cx.t_local())),
            RIGHT * 6.0,
        ),
    ];
    let lenses: Vec<_> = (follows.iter())
        .map(|(follow, _)| sc.add(Inset(1.0, 1.0).look_at(follow.clone(), 1.0)))
        .collect();
    // it is where it was when it was added
    let early = sc.add(Square(0.5).next_to(follows[4].0.clone(), DOWN, 0.1));
    assert_close(sc.get(early).top(), LEFT + DOWN * 0.1);
    sc.play((
        axes.anim().shift(UP),
        dot.anim().shift(UP),
        label.anim().shift(UP),
        group.anim().shift(UP),
        fixed.anim().shift(UP),
        time.anim().value(5.0),
    ));
    // `t_local` is the time of the scene, whoever reads it
    for (follow, want) in &follows {
        let square = sc.add(Square(0.5).next_to(follow, RIGHT, 0.1));
        assert_close(sc.get(square).left(), *want + RIGHT * 0.1);
    }
    let tl = sc.finish();
    for (lens, (follow, want)) in lenses.into_iter().zip(&follows) {
        let view = tl.eval_item(lens, 1.0).unwrap();
        let Kind::View { camera, .. } = view.root().kind else {
            panic!("{follow:?} has no view");
        };
        assert_close(camera.focus, *want);
    }
}

/// What turns into something else leaves the point where it was.
#[test]
fn what_it_follows_goes_away() {
    let mut sc = scene();
    let dot = sc.add(Dot(LEFT));
    sc.add(Inset(1.0, 1.0).look_at(dot, 1.0));
    let square = Square(1.0).move_to(RIGHT).on(&mut sc);
    sc.play(ReplacementTransform(dot, square));
    sc.wait(1.0);
    sc.show(dot);
    sc.play(FadeOut(dot));
    sc.show(dot);
    sc.play(Uncreate(dot));
    sc.wait(1.0);
    let tl = sc.finish();
    let focus = |t| seen(&tl, t).0.focus;
    assert_close(focus(0.999), RIGHT);
    assert_close(focus(1.0), RIGHT);
    assert_close(focus(1.9), RIGHT);
    assert_close(focus(3.0), LEFT);
    assert_close(focus(4.9), LEFT);
}

/// Axes that turn into others that are fixed on the screen leave their coordinates there, as seen.
#[test]
fn coordinates_of_axes_that_go_away() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| (c.focus, c.height) = (RIGHT, 4.0));
    let axes = sc.add(Axes());
    let other = sc.add_hidden(Axes().shift(UP).fixed());
    let dot = sc.add(Dot(ORIGIN));
    let at = Follow::from(axes.at(1.0, 1.0));
    sc.always(dot, move |dot, cx| {
        dot.move_to(cx.at(&at));
    });
    let on_screen = sc.get(other).c2p(1.0, 1.0);
    sc.play(ReplacementTransform(axes, other));
    let recorded = sc.get(dot).center();
    sc.wait(1.0);
    let tl = sc.finish();
    // the camera sees half of the frame, around its focus
    let want = RIGHT + on_screen / 2.0;
    assert_close(recorded, want);
    for t in [1.0f32.next_down(), 1.0, 1.5] {
        assert_close(tl.eval_item(dot, t).unwrap().center(), want);
    }
}

#[test]
fn a_point_behind_the_camera() {
    let mut sc = scene();
    let cam = sc.camera();
    sc.set(cam, |c| c.fov = 0.9);
    let dot = sc.add(Dot(OUT * 30.0));
    let lens = Inset(4.0, 3.0).to_edge(UR, 0.4).look_at(dot, 0.6);
    let lens = lens.on(&mut sc);
    let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
    sc.play(lens.open());
    // in front of the camera and back
    sc.play(dot.anim().shift(IN * 30.0));
    sc.play(dot.anim().shift(OUT * 30.0));
    let nowhere = sc.add(ValueTracker(0.0));
    let nan = Follow::new(move |cx| UP * (0.0 / cx.value(nowhere)));
    let lost = Inset(4.0, 3.0).look_at(nan, 0.6).on(&mut sc);
    sc.play((lens.close(), lost.open()));
    sc.wait(1.0);
    let tl = sc.finish();
    let end = Rect::at(FRAME_WIDTH / 2.0 - 2.4, 2.1, 4.0, 3.0);
    // it comes out of the middle of its place
    let (camera, rect) = seen(&tl, 0.5);
    let half = Rect {
        size: end.size / 2.0,
        ..end
    };
    assert_same(rect, half);
    assert_close(camera.focus, OUT * 30.0);
    let nothing = |t| {
        let frame = tl.eval_item(frame, t).unwrap();
        let lines = tl.eval_item(lines, t).unwrap();
        frame.points.is_empty() && lines.children.iter().all(|v| v.points.is_empty())
    };
    assert_eq!(
        [0.0, 0.5, 1.0, 2.0, 3.0].map(nothing),
        [true, true, true, false, true]
    );
    for k in 0..tl.frame_count() {
        for v in tl.frame_at(tl.frame_time(k)).unwrap().items {
            assert!(v.points.iter().all(|p| p.is_finite()));
        }
    }
}

/// Through a camera that sees nothing it does not see anything either.
#[test]
fn a_camera_that_makes_no_sense() {
    let bad: [fn(&mut Camera); 4] = [
        |c| c.height = 0.0,
        |c| c.height = -8.0,
        |c| c.fov = 4.0,
        |c| c.phi = f32::NAN,
    ];
    for change in bad {
        let mut sc = scene();
        let cam = sc.camera();
        sc.set(cam, change);
        let lens = Inset(4.0, 3.0).look_at(ORIGIN, 0.6).on(&mut sc);
        let frame = sc.add(lens.frame());
        sc.play(lens.open());
        let tl = sc.finish();
        let (camera, rect) = seen(&tl, 0.5);
        assert_eq!(camera.project(camera.focus), None);
        assert_same(rect, Rect::at(0.0, 0.0, 2.0, 1.5));
        assert!(tl.eval_item(frame, 0.5).unwrap().points.is_empty());
    }
}

#[test]
fn its_background_is_that_of_the_scene() {
    let mut sc = scene();
    let clear = Color(0.2, 0.1, 0.0, 0.5);
    let own = Inset(1.0, 1.0).look_at(ORIGIN, 1.0).background(clear);
    sc.add(own);
    sc.add(Inset(1.0, 1.0).look_at(ORIGIN, 1.0));
    // also if it is set later, because it is that of the whole video
    sc.set_theme(Theme().background(BLUE));
    sc.wait(1.0);
    let tl = sc.finish();
    let fills: Vec<_> = (drawn(&tl, 0.0).into_iter())
        .map(|(_, _, v)| (v.fill.paint, v.fill.opacity))
        .collect();
    let opaque = Color(0.2, 0.1, 0.0, 1.0);
    assert_eq!(fills, [(opaque.into(), 1.0), (BLUE.into(), 1.0)]);
}

/// Without its updaters it goes on looking at where the point was.
#[test]
fn left_where_it_is() {
    let mut sc = scene();
    let dot = sc.add(Dot(LEFT));
    let lens = sc.add(Inset(1.0, 1.0).look_at(dot, 1.0));
    let frame = sc.add(lens.frame());
    sc.play(dot.anim().shift(UP));
    sc.clear_updaters(lens);
    sc.play(dot.anim().shift(UP));
    sc.clear_updaters(frame);
    sc.play(frame.anim().shift(RIGHT));
    sc.play(lens.close());
    let tl = sc.finish();
    assert_close(seen(&tl, 2.0).0.focus, LEFT + UP);
    let small = Rect::of(&tl.eval_item(frame, 3.0).unwrap().points);
    assert_same(small, Rect::at(0.0, 1.0, 1.0, 1.0));
    let near = 4.0 - 1e-4;
    assert_same(seen(&tl, near).1, Rect::at(-1.0, 1.0, 1.0, 1.0));
}

#[test]
fn over_other_layers() {
    let mut sc = scene();
    let lens = sc.add(Inset(1.0, 1.0).look_at(ORIGIN, 1.0));
    assert_eq!(sc.get(lens).root().z_index, 0);
    sc.set(lens, |l| l.root_mut().z_index = 3);
    let (frame, lines) = (sc.add(lens.frame()), sc.add(lens.lines()));
    assert_eq!(sc.get(frame).z_index, 3);
    assert!(sc.get(lines).children.iter().all(|v| v.z_index == 3));
}

#[test]
fn following_each_other() {
    let mut sc = scene();
    let dot = sc.add(Dot(ORIGIN));
    let lens = sc.add(Inset(1.0, 1.0).look_at(dot, 1.0));
    sc.always(dot, move |d, cx| {
        d.move_to(cx.get(lens).root().center());
    });
    let found = sc.finish().frame_at(0.0);
    assert!(matches!(found, Err(EvalError::Cycle { .. })), "{found:?}");

    // nor can the camera follow what is fixed in front of it
    let mut sc = scene();
    let fixed = Follow::from(sc.add(Dot(UP).fixed()));
    let cam = sc.camera();
    sc.always(cam, move |c, cx| c.focus = cx.at(&fixed));
    let found = sc.finish().frame_at(0.0);
    assert!(matches!(found, Err(EvalError::Cycle { .. })), "{found:?}");
}

/// Two that have no points and follow each other: it ends.
#[test]
fn nothing_following_nothing() {
    let mut sc = scene();
    let [a, b] = [0, 1].map(|_| sc.add(VItem::group(Vec::new())));
    for (h, other) in [(a, b), (b, a)] {
        let other = Follow::from(other);
        sc.always(h, move |v, cx| {
            let p = cx.at(&other);
            v.shift(p);
        });
    }
    let found = sc.finish().frame_at(0.0);
    assert!(matches!(found, Err(EvalError::Cycle { .. })), "{found:?}");
}

#[test]
fn between_two() {
    let mut sc = scene();
    let [a, b] = [(LEFT, 4.0), (RIGHT, 1.0)]
        .map(|(p, height)| sc.add(Inset(2.0, 1.0).move_to(p).look_at(p, height)));
    let half = sc.get(a).interpolate(sc.get(b), 0.5);
    let mut out = RenderList::default();
    half.render(&mut out);
    let view = &out.items()[0];
    let Kind::View { camera, .. } = view.kind else {
        panic!("{:?}", view.kind);
    };
    assert_same(Rect::of(&view.points), Rect::at(0.0, 0.0, 2.0, 1.0));
    assert!((camera.height - 2.0).abs() < 1e-5);
}

#[test]
#[should_panic(expected = "fernim: the sides of an inset must be finite and positive, got 0 and 3")]
fn sizes_that_make_no_sense() {
    let _ = Inset(0.0, 3.0);
}

#[test]
#[should_panic(
    expected = "fernim: the sides of an inset must be finite and positive, got 4 and -3"
)]
fn a_negative_side() {
    let _ = Inset(4.0, -3.0);
}

#[test]
#[should_panic(expected = "fernim: the height that an inset shows must be finite and positive")]
fn a_height_that_is_not_a_number() {
    let _ = Inset(4.0, 3.0).look_at(ORIGIN, f32::NAN);
}

#[test]
#[should_panic(expected = "fernim: the height that an inset shows must be finite and positive")]
fn a_zoom_to_nothing() {
    let mut sc = scene();
    let lens = sc.add(Inset(4.0, 3.0).look_at(ORIGIN, 1.0));
    let _ = lens.anim().height(0.0);
}

#[test]
#[should_panic(expected = "fernim: an inset has to look at something: use `look_at`")]
fn looking_at_nothing() {
    scene().add(Inset(4.0, 3.0));
}

#[test]
#[should_panic(expected = "belongs to another scene")]
fn a_point_of_another_scene() {
    let dot = scene().add(Dot(ORIGIN));
    scene().add(Inset(4.0, 3.0).look_at(dot, 1.0));
}
