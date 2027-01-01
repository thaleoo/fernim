//! `Homotopy` and `ApplyWave`, and `apply_fn` on a curve of some axes.

mod curve;

use curve::bezier;
use fernim_core::item::Kind;
use fernim_core::prelude::*;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn near(got: Vec3, want: Vec3) {
    assert!((got - want).length() < 1e-4, "{got} is not {want}");
}

fn line(a: Vec3, b: Vec3) -> VItem {
    Line::new(a, b).build()
}

/// Points of the scene, each one a dot, so that they are nothing but themselves.
fn cloud() -> VItem {
    let at = |i: i32| Vec3::new(i as f32 * 0.5, (i % 3) as f32, 0.0);
    Dots::new((-6..=6).map(at)).build()
}

fn count(v: &VItem) -> usize {
    v.family().iter().map(|v| v.points.len()).sum()
}

#[track_caller]
fn all_finite(v: &VItem) {
    let family = v.family();
    assert!(
        family
            .iter()
            .all(|v| v.points.iter().all(|p| p.is_finite()))
    );
}

/// Items of every kind, some of them degenerate.
fn all_kinds() -> VItem {
    let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    let painted = Square::new(1.0)
        .fill(Paint::gradient(LEFT, UP, [RED, BLUE]), 1.0)
        .stroke(Paint::per_point([RED, GREEN, BLUE]), 6.0)
        .backdrop(BLACK, 8.0);
    let mut marked = line(DOWN, RIGHT * 3.0);
    marked.marks = vec![LEFT * 5.0, UP];
    let mut open = VItem::empty();
    open.start_new_path(ORIGIN);
    open.add_line_to(RIGHT); // not finished
    vgroup![
        line(LEFT * 3.0, RIGHT * 3.0),
        Annulus::new(0.5, 1.0),
        DashedLine::new(LEFT * 2.0, UP),
        painted,
        marked,
        open,
        line(UP, UP),
        cloud(),
        Dots::new(Vec::<Vec3>::new()),
        ImageItem::from_pixels(pixels),
        Sphere::new(1.0),
        Square::new(0.5).facing(),
        VItem::empty(),
    ]
}

// ---- Homotopy ----

/// Up to a sine as `t` goes on.
fn sine(p: Vec3, t: f32) -> Vec3 {
    p + UP * (t * p.x.sin())
}

#[test]
fn homotopy_bends_a_line_smoothly() {
    let mut sc = scene();
    let h = sc.add(line(LEFT * 3.0, RIGHT * 3.0));
    sc.play(Homotopy::new(h, sine).rate(linear));
    let tl = sc.finish();
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let v = tl.eval_item(h, t).unwrap();
        assert_eq!(v.points.len(), 4 * 24);
        for i in 0..=200 {
            let p = v.point_from_proportion(i as f32 / 200.0);
            assert!((p.y - t * p.x.sin()).abs() < 0.02, "{t}: {p}");
        }
    }
}

#[test]
fn homotopy_ends_at_t_one() {
    let v = cloud();
    let f = |p: Vec3, t: f32| p * (1.0 + t) + UP;
    let all_at = |t: f32| v.points.iter().map(|p| f(*p, t)).collect::<Vec<_>>();
    let mut sc = scene();
    let (h, back) = (sc.add(v.clone()), sc.add(v.clone()));
    sc.play((
        Homotopy::new(h, f).duration(2.0),
        Homotopy::new(back, f).duration(2.0).rate(there_and_back),
    ));
    assert_eq!(sc.get(h).points, all_at(1.0));
    assert_eq!(sc.get(back).points, all_at(0.0));
    let tl = sc.finish();
    assert_eq!(tl.eval_item(h, 0.0).unwrap().points, all_at(0.0));
    assert_eq!(tl.eval_item(h, 0.5).unwrap().points, all_at(smooth(0.25)));
    assert_eq!(tl.eval_item(h, 2.0).unwrap().points, all_at(1.0));
}

/// The rate is not clamped.
#[test]
fn homotopy_goes_beyond_one() {
    let mut sc = scene();
    let h = sc.add(cloud());
    sc.play(Homotopy::new(h, |p, t| p + UP * t).rate(ease_out_elastic));
    let v = sc.finish().eval_item(h, 0.1).unwrap();
    near(v.points[0], cloud().points[0] + UP * 1.25);
}

#[test]
fn homotopy_without_duration() {
    let mut sc = scene();
    let h = sc.add(cloud());
    sc.play(Homotopy::new(h, |p, t| p + UP * t).duration(0.0));
    near(sc.get(h).points[0], cloud().points[0] + UP);
}

/// The points of a part are where it is in the scene, and the rest does not change.
#[test]
fn homotopy_of_a_part() {
    let mut sc = scene();
    let g = vgroup![Square::new(1.0), Dots::new([RIGHT * 2.0]), Square::new(2.0)];
    let h = sc.add(g.clone());
    sc.play(Homotopy::new(h.part(&[1]), |p, t| p * (1.0 + t)).rate(linear));
    assert_eq!(sc.get(h).children[1].points, [RIGHT * 4.0]);
    let half = sc.finish().eval_item(h, 0.5).unwrap();
    assert_eq!(half.children[1].points, [RIGHT * 3.0]);
    assert_eq!(half.children[0], g.children[0]);
    assert_eq!(half.children[2], g.children[2]);
}

#[test]
fn homotopy_moves_all_that_has_a_place() {
    let mut sc = scene();
    let mut v = Square::new(1.0)
        .fill(Paint::gradient(LEFT, UP, [RED, BLUE]), 1.0)
        .shift(RIGHT * 2.0);
    v.marks = vec![UP];
    let h = sc.add(v.facing());
    sc.play(Homotopy::new(h, |p, t| p * (1.0 + t)));
    let v = sc.get(h);
    assert_eq!(
        v.fill.paint,
        Paint::gradient(RIGHT * 2.0, UR * 2.0 + RIGHT * 2.0, [RED, BLUE])
    );
    assert_eq!(v.marks, [UP * 2.0]);
    near(v.pivot.unwrap(), RIGHT * 4.0);
}

#[test]
fn homotopy_of_every_kind_stays_whole() {
    let v = all_kinds();
    let mut sc = scene();
    let h = sc.add(v.clone());
    sc.play(Homotopy::new(h, |p, t| {
        p + Vec3::new(0.0, p.x.cos(), p.y) * t
    }));
    let tl = sc.finish();
    for t in [0.0, 0.3, 0.8, 1.0] {
        let now = tl.eval_item(h, t).unwrap();
        all_finite(&now);
        for (was, is) in v.family().into_iter().zip(now.family()) {
            let (a, b) = (was.subpath_ranges(), is.subpath_ranges());
            assert_eq!(a.len(), b.len());
            if was.kind != Kind::Curves {
                assert_eq!(was.points.len(), is.points.len());
                continue;
            }
            for (a, b) in a.into_iter().zip(b) {
                let (a, b) = (&was.points[a], &is.points[b]);
                // what was closed is, and it has no gaps
                assert_eq!(a[0] == a[a.len() - 1], b[0] == b[b.len() - 1]);
                let gaps = |p: &[Vec3]| {
                    let joints = p[3..].chunks_exact(4);
                    joints.filter(|c| (c[0] - c[1]).length() > 1e-6).count()
                };
                assert_eq!((gaps(a), gaps(b)), (0, 0));
            }
        }
    }
}

/// Where the function is not finite, the points are lost only while it is so.
#[test]
fn homotopy_that_is_not_finite() {
    let mut sc = scene();
    let h = sc.add(cloud());
    let f = |p: Vec3, t: f32| if t > 0.2 && t < 0.8 { p / 0.0 } else { p };
    sc.play(Homotopy::new(h, f).rate(linear));
    assert_eq!(sc.get(h), &cloud());
    let tl = sc.finish();
    assert!(!tl.eval_item(h, 0.5).unwrap().points[0].is_finite());
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), cloud());
}

// ---- functions on a curve of some axes ----

const BENT: fn(Vec3) -> Vec3 = |p| Vec3::new(p.x * 0.5, p.y + 0.2 * p.x * p.x, 0.0);

type Play = fn(Handle<Graph>, fn(Vec3) -> Vec3) -> Box<dyn Animation>;

const DEFORM: [Play; 2] = [
    |h, f| h.anim().apply_fn(f).rate(linear).boxed(),
    |h, f| {
        Homotopy::new(h, move |p, t| p.lerp(f(p), t))
            .rate(linear)
            .boxed()
    },
];

/// The curve is no longer that of its function: from then on it is stretched with the axes,
/// each point with its coordinates.
#[test]
fn a_deformed_graph_is_stretched_with_the_axes() {
    for play in DEFORM {
        let mut sc = scene();
        let axes = sc.add(Axes::new().x_range(-2.0..=2.0, 1.0));
        let curve = sc.add(axes.plot(|x| x));
        let before = sc.get(curve).root().clone();
        sc.play(play(curve, BENT));
        let bent = sc.get(curve).root().clone();
        // its pieces are short already
        assert_eq!(bent.points.len(), before.points.len());
        for (p, q) in before.points.iter().zip(&bent.points) {
            near(*q, BENT(*p));
        }
        let was = sc.get(axes).coord_map();
        sc.play(axes.anim().x_range(-4.0..=6.0, 1.0));
        let now = sc.get(axes).coord_map();
        let stretched = &sc.get(curve).root().points;
        assert_eq!(stretched.len(), bent.points.len());
        for (p, q) in bent.points.iter().zip(stretched) {
            near(*q, now.c2p(was.p2c(*p).unwrap()));
        }
    }
}

/// If all that the function does is to move it, it goes on being sampled.
#[test]
fn a_graph_that_a_function_shifts_is_still_sampled() {
    for play in DEFORM {
        let mut sc = scene();
        let axes = sc.add(Axes::new().x_range(-2.0..=2.0, 1.0));
        let curve = sc.add(axes.plot(f32::sin));
        sc.play(play(curve, |p| p + UP));
        sc.play(axes.anim().x_range(-6.0..=6.0, 1.0));
        let (first, last) = (
            sc.get(axes).c2p(-6.0, (-6f32).sin()),
            sc.get(axes).c2p(6.0, 6f32.sin()),
        );
        let points = &sc.get(curve).root().points;
        near(points[0], first + UP);
        near(*points.last().unwrap(), last + UP);
    }
}

/// The function gets points of the scene as the `play` finds them, and the axes take the
/// result with them.
#[test]
fn a_function_while_the_axes_move() {
    for play in DEFORM {
        for turns in [false, true] {
            let mut sc = scene();
            let axes = sc.add(Axes::new());
            let curve = sc.add(axes.plot(f32::sin));
            let was = sc.get(axes).coord_map();
            let points = sc.get(curve).root().points.clone();
            let own = play(curve, BENT);
            if turns {
                sc.play((axes.anim().scale(0.5).rotate(1.0), own));
            } else {
                sc.play((axes.anim().shift(UP), own));
            }
            let now = sc.get(axes).coord_map();
            for (p, q) in points.iter().zip(&sc.get(curve).root().points) {
                near(*q, now.c2p(was.p2c(BENT(*p)).unwrap()));
            }
        }
    }
}

/// A line of a grid has only its ends, and still bends when nothing is animated.
#[test]
fn a_function_bends_a_plane_at_once() {
    // the opposite of `BENT`
    let back = |p: Vec3| Vec3::new(p.x * 2.0, p.y - 0.8 * p.x * p.x, 0.0);
    // how far from a straight line they are, taken back
    let farthest = |v: &VItem| -> f32 {
        let mut most = 0.0_f32;
        for line in v.children[0].family() {
            let (Some(first), Some(last)) = (line.points.first(), line.points.last()) else {
                continue;
            };
            let (first, along) = (back(*first), back(*last) - back(*first));
            for i in 0..=40 {
                let p = back(line.point_from_proportion(i as f32 / 40.0)) - first;
                most = most.max((p - p.project_onto(along)).length());
            }
        }
        most
    };
    let mut sc = scene();
    let (now, later) = (sc.add(NumberPlane()), sc.add(NumberPlane()));
    sc.set(now, |plane| {
        plane.apply_fn(&BENT);
    });
    sc.play(later.anim().apply_fn(BENT));
    for plane in [now, later] {
        let off = farthest(sc.get(plane).root());
        assert!(off < 0.02, "{off}");
    }
}

/// What does not bend is not divided.
#[test]
fn a_function_that_moves_leaves_the_curves_whole() {
    let mut v = all_kinds();
    let n = count(&v);
    v.apply_fn(&|p| Vec3::new(p.y * 2.0, 1.0 - p.x, p.z));
    assert_eq!(count(&v), n);
    v.apply_fn(&|p| p + UP * p.x * p.x);
    assert!(count(&v) > n);
}

/// The coordinates stay where they were, and what is on the plane goes with it by its own.
#[test]
fn a_bent_plane_keeps_its_coordinates() {
    let mut sc = scene();
    let plane = sc.add(NumberPlane());
    let curve = sc.add(plane.plot(f32::cos));
    let dot = sc.add(Dot(ORIGIN).pin(plane.at(2.0, 1.0)));
    let was = sc.get(plane).coord_map();
    let points = sc.get(curve).root().points.clone();
    sc.play((plane.anim().apply_fn(BENT), curve.anim().apply_fn(BENT)));
    assert_eq!(sc.get(plane).coord_map(), was);
    near(sc.get(dot).center(), Vec3::new(2.0, 1.0, 0.0));
    for (p, q) in points.iter().zip(&sc.get(curve).root().points) {
        near(*q, BENT(*p));
    }
    // and they go with whatever moves it later
    sc.play(plane.anim().shift(UP).scale(0.5));
    near(sc.get(dot).center(), sc.get(plane).c2p(2.0, 1.0));
    near(
        sc.get(plane).c2p(0.0, 2.0),
        sc.get(plane).c2p(0.0, 0.0) + UP,
    );
}

/// A function that takes a grid to another one takes the coordinates too.
#[test]
fn a_function_that_does_not_bend_moves_the_coordinates() {
    let turn = |p: Vec3| Vec3::new(1.0 - p.y, p.x * 2.0, p.z);
    let mut sc = scene();
    let (plane, polar) = (sc.add(NumberPlane()), sc.add(PolarPlane()));
    let (line, space) = (sc.add(NumberLine()), sc.add(Axes3D()));
    let at = [
        sc.get(plane).c2p(2.0, 1.0),
        sc.get(polar).c2p(2.0, 1.0),
        sc.get(line).n2p(2.0),
        sc.get(space).c2p(2.0, 1.0, 0.5),
    ];
    sc.play((
        plane.anim().apply_fn(turn),
        polar.anim().apply_fn(turn),
        line.anim().apply_fn(turn),
        space.anim().apply_fn(turn),
    ));
    near(sc.get(plane).c2p(2.0, 1.0), turn(at[0]));
    near(sc.get(polar).c2p(2.0, 1.0), turn(at[1]));
    near(sc.get(line).n2p(2.0), turn(at[2]));
    near(sc.get(space).c2p(2.0, 1.0, 0.5), turn(at[3]));
}

// ---- ApplyWave ----

/// How high the wave is at `u`, from 0 to 1 along the item.
fn height(t: f32, u: f32, width: f32) -> f32 {
    let s = ((t * (1.0 + width) - u) / width).clamp(0.0, 1.0);
    (std::f32::consts::PI * s).sin().powi(2)
}

#[test]
fn wave_leaves_the_item_as_it_was() {
    let items = [all_kinds(), line(LEFT, RIGHT), VItem::empty(), cloud()];
    let rates: [fn(f32) -> f32; 6] = [
        linear,
        smooth,
        there_and_back,
        // these do not end at 0 or 1
        exponential_decay,
        |t| 0.4 * t,
        |t| 0.3 + ease_in_out_elastic(t),
    ];
    for v in items {
        for rate in rates {
            for duration in [2.0, 0.0] {
                let mut sc = scene();
                let g = sc.add(vgroup![v.clone(), Square::new(1.0)]);
                let h = sc.add(v.clone());
                let all = sc.get(g).clone();
                sc.play((
                    ApplyWave::new(h).rate(rate).duration(duration),
                    ApplyWave::new(g.part(&[0])).rate(rate).duration(duration),
                ));
                assert_eq!(sc.get(h), &v);
                assert_eq!(sc.get(g), &all);
                sc.wait(1.0);
                let tl = sc.finish();
                for t in [duration, duration + 0.5] {
                    assert_eq!(tl.eval_item(h, t).unwrap(), v);
                    assert_eq!(tl.eval_item(g, t).unwrap(), all);
                }
                if rate(0.0) == 0.0 {
                    assert_eq!(tl.eval_item(h, 0.0).unwrap(), v);
                }
                for i in 0..=20 {
                    all_finite(&tl.eval_item(h, i as f32 / 10.0).unwrap());
                }
            }
        }
    }
}

/// Each point is raised as the formula says, and no other thing happens to it.
#[test]
fn wave_moves_from_left_to_right() {
    let v = cloud(); // from x = -3 to 3
    for width in [0.1, 0.5, 2.0] {
        let mut sc = scene();
        let h = sc.add(v.clone());
        sc.play(ApplyWave::new(h).amplitude(0.7).width(width));
        assert_eq!(sc.time(), 2.0);
        let tl = sc.finish();
        for i in 0..=40 {
            let t = i as f32 / 40.0;
            let now = tl.eval_item(h, 2.0 * t).unwrap();
            for (p, q) in v.points.iter().zip(&now.points) {
                near(*q, *p + UP * 0.7 * height(t, (p.x + 3.0) / 6.0, width));
            }
        }
    }
}

/// Which of the points at `at` is moved first, and where to.
fn first_moved(direction: Vec3, at: [Vec3; 2]) -> (usize, Vec3) {
    let mut sc = scene();
    let h = sc.add(Dots::new(at));
    sc.play(ApplyWave::new(h).direction(direction).amplitude(1.0));
    // the crest is at the first one
    let now = sc.finish().eval_item(h, 2.0 * 0.25 / 1.5).unwrap();
    let by = [now.points[0] - at[0], now.points[1] - at[1]];
    let first = usize::from(by[1].length() > by[0].length());
    near(by[1 - first], ORIGIN);
    (first, by[first])
}

#[test]
fn wave_goes_a_quarter_of_a_turn_from_its_direction() {
    let check = |direction, at, first, by| {
        let got = first_moved(direction, at);
        assert_eq!(got.0, first, "{direction}");
        near(got.1, by);
    };
    check(UP, [LEFT, RIGHT], 0, UP);
    check(DOWN, [LEFT, RIGHT], 1, DOWN);
    check(RIGHT, [UP, DOWN], 0, RIGHT);
    // the length does not matter
    check(UP * 3.0, [LEFT, RIGHT], 0, UP);
    check(UR, [UL, DR], 0, UR.normalize());
    // towards the camera there is no such turn: from the left
    check(OUT, [LEFT, RIGHT], 0, OUT);
}

/// `v` has no width, so all of it goes at the same time, halfway through, and is not divided.
#[track_caller]
fn assert_moves_whole(what: &str, mut sc: Scene, h: Handle<VItem>, direction: Vec3) {
    let v = sc.get(h).clone();
    let start = sc.time();
    sc.play(ApplyWave::new(h).direction(direction));
    let tl = sc.finish();
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let now = tl.eval_item(h, start + 2.0 * t).unwrap();
        assert_eq!(count(&now), count(&v), "{what}");
        let by = direction.normalize() * 0.2 * height(t, 0.5, 0.5);
        for (v, now) in v.family().into_iter().zip(now.family()) {
            for (p, q) in v.points.iter().zip(&now.points) {
                assert!((*q - *p - by).length() < 1e-4, "{what}, {t}: {p} to {q}");
            }
        }
    }
}

#[test]
fn wave_of_a_flat_item() {
    let flat = [line(DOWN, UP), line(UP, UP), Dots::new([UP]).build()];
    for v in flat {
        let mut sc = scene();
        let h = sc.add(v);
        assert_moves_whole("exact", sc, h, UP);
    }
}

/// The rounding of a turn is not a width.
#[test]
fn wave_of_an_item_that_is_flat_but_for_rounding() {
    let lying = |half: f32, at: Vec3| line(at - RIGHT * half, at + RIGHT * half);
    let places = [
        ORIGIN,
        RIGHT / 3.0,
        RIGHT * 7.1 + UP,
        Vec3::new(-100.3, 40.0, 0.0),
    ];
    for half in [1e-3, 0.05, 1.0, 30.0] {
        for at in places {
            let v = lying(half, at);
            let mut sc = scene();
            let h = sc.add(v.clone().rotate(PI / 2.0));
            assert_moves_whole(&format!("turned, {half} at {at}"), sc, h, UP);
            let mut sc = scene();
            let h = sc.add(v.clone());
            sc.play(h.anim().rotate(PI / 2.0));
            assert_moves_whole(&format!("played, {half} at {at}"), sc, h, UP);
            // many small turns
            let mut sc = scene();
            let turned = (0..90).fold(v, |v, _| v.rotate(PI / 180.0));
            let h = sc.add(turned);
            assert_moves_whole(&format!("in steps, {half} at {at}"), sc, h, UP);
        }
    }
    // from far away to the origin: the rounding is that of where it was
    let mut far = lying(1.0, UR * 300.7);
    for _ in 0..90 {
        far.root_mut().rotate_about(PI / 180.0, RIGHT * 300.7);
    }
    let (width, center) = (far.width(), far.center());
    assert!(
        width > 2e-5 && center.length() < 0.01,
        "{width} at {center}"
    );
    let mut sc = scene();
    let h = sc.add(far);
    assert_moves_whole("around a far point", sc, h, UP);
    let mut sc = scene();
    let two = vgroup![lying(1.0, ORIGIN), lying(0.5, RIGHT * 2.0)];
    let h = sc.add(two.rotate(PI / 2.0));
    assert_moves_whole("group", sc, h, UP);
    let mut sc = scene();
    let h = sc.add(lying(1.0, UP / 3.0).rotate(1.0));
    assert_moves_whole(
        "along the direction",
        sc,
        h,
        Vec3::new(1f32.cos(), 1f32.sin(), 0.0),
    );
}

/// What is small, thin or far away has a width all the same.
#[test]
fn wave_of_a_small_or_thin_item() {
    let items = [
        line(ORIGIN, RIGHT * 1e-3),
        line(RIGHT * 10.0, RIGHT * 10.0005),
        line(RIGHT * 100.0, RIGHT * 100.005),
        Rectangle::new(0.01, 6.0).build(),
    ];
    for v in items {
        let (left, right) = v.bounding_box().map(|(lo, hi)| (lo.x, hi.x)).unwrap();
        let mut sc = scene();
        let h = sc.add(v.clone());
        sc.play(ApplyWave::new(h));
        // the crest is on the left side, and the right one is still
        let now = sc.finish().eval_item(h, 2.0 * 0.25 / 1.5).unwrap();
        let bottom = |v: &VItem, x: f32| {
            let there = v.points.iter().filter(|p| p.x == x);
            there.map(|p| p.y).fold(f32::INFINITY, f32::min)
        };
        let by = |x: f32| bottom(&now, x) - bottom(&v, x);
        assert!((by(left) - 0.2).abs() < 1e-3, "{left}: {}", by(left));
        assert!(by(right).abs() < 1e-3, "{right}: {}", by(right));
    }
}

#[test]
fn wave_bends_a_line_smoothly() {
    for (length, width) in [(0.3, 0.5), (6.0, 0.5), (6.0, 0.1), (6.0, 1.5)] {
        let mut sc = scene();
        let h = sc.add(line(ORIGIN, RIGHT * length));
        sc.play(ApplyWave::new(h).width(width));
        let tl = sc.finish();
        for i in 1..20 {
            let t = i as f32 / 20.0;
            let v = tl.eval_item(h, 2.0 * t).unwrap();
            for c in v.points.chunks_exact(4) {
                for u in [0.0, 0.25, 0.5, 0.75] {
                    let p = bezier(c, u);
                    let want = 0.2 * height(t, p.x / length, width);
                    // a third of a pixel
                    assert!(
                        (p.y - want).abs() < 2.5e-3,
                        "{length} {width} {t}: {p}, {want}"
                    );
                }
            }
        }
    }
}

/// It is one wave that goes through the whole group, whose small pieces do not bend.
#[test]
fn wave_crosses_the_whole_group() {
    let squares = (0..60).map(|i| Square::new(0.1).shift(RIGHT * 0.2 * i as f32));
    let v = VItem::group(squares.collect());
    let (lo, hi) = v.bounding_box().unwrap();
    let mut sc = scene();
    let h = sc.add(v.clone());
    sc.play(ApplyWave::new(h));
    let tl = sc.finish();
    for i in 1..10 {
        let t = i as f32 / 10.0;
        let now = tl.eval_item(h, 2.0 * t).unwrap();
        assert_eq!(count(&now), count(&v));
        for (v, now) in v.children.iter().zip(&now.children) {
            let (p, q) = (v.points[0], now.points[0]);
            near(
                q,
                p + UP * 0.2 * height(t, (p.x - lo.x) / (hi.x - lo.x), 0.5),
            );
        }
    }
}

/// What is across the way of the wave is moved and does not bend, however long it is.
#[test]
fn wave_does_not_divide_what_is_across() {
    let v = vgroup![
        line(LEFT * 3.0 + DOWN, LEFT * 3.0 + UP * 5.0),
        line(DOWN, UP),
        line(RIGHT * 3.0 + DOWN, RIGHT * 3.0 + UP),
    ];
    let mut sc = scene();
    let h = sc.add(v.clone());
    sc.play(ApplyWave::new(h));
    let now = sc.finish().eval_item(h, 1.0).unwrap();
    assert_eq!(count(&now), count(&v));
}

/// The corners of a translucent stroke are painted twice between pieces shorter than half of
/// its width, which depends on the zoom for what is in the scene.
#[test]
fn wave_does_not_divide_a_translucent_stroke_too_much() {
    let px = 8.0 / 1080.0;
    let clear = Color(1.0, 1.0, 1.0, 0.5);
    let square = |c: Color| Square::new(1.0).stroke(c, 12.0).build();
    // the shortest side of a piece, halfway through the wave
    let shortest = |v: VItem, zoom: f32| {
        let mut sc = scene();
        let h = sc.add(v);
        sc.set(sc.camera(), |c| c.height /= zoom);
        sc.play(ApplyWave::new(h).amplitude(0.0));
        let v = sc.finish().eval_item(h, 1.0).unwrap();
        let sides = v.points.chunks_exact(4).map(|c| c[0].distance(c[3]));
        sides.fold(f32::INFINITY, f32::min)
    };
    let half = 6.0 * px;
    let whole = shortest(square(WHITE), 1.0);
    assert!(whole < half);
    let cases = [
        (square(clear), 1.0),
        (square(clear), 0.5),
        (square(clear), 2.0),
        (square(WHITE).fixed(), 0.5),
    ];
    for (i, (mut v, zoom)) in cases.into_iter().enumerate() {
        v.stroke.paint = clear.into();
        let limit = if v.placement.is_none() {
            half / zoom
        } else {
            half
        };
        let side = shortest(v, zoom);
        assert!(side >= limit * 0.999 && side < 0.5, "{i}: {side}, {limit}");
    }
    // a backdrop is a stroke too, and what is not seen does not count
    let behind = Square::new(1.0).stroke(WHITE, 4.0).backdrop(clear, 12.0);
    assert!(shortest(behind.build(), 1.0) >= half * 0.999);
    assert_eq!(shortest(square(TRANSPARENT), 1.0), whole);
}

#[test]
fn wave_keeps_colors_in_their_place() {
    let paint = Paint::per_point([RED, GREEN, BLUE]);
    let mut sc = scene();
    let h = sc.add(Line::new(LEFT, RIGHT).stroke(paint, 4.0));
    sc.play(ApplyWave::new(h));
    let v = sc.finish().eval_item(h, 1.0).unwrap();
    assert!(v.points.len() > 4 * 10);
    // the line is one curve, so what is along it is where it was
    let Paint::Along(stops) = &v.stroke.paint else {
        panic!("{:?}", v.stroke.paint)
    };
    let green = stops.iter().find(|s| s.1 == GREEN).unwrap();
    assert!((green.0 - 0.5).abs() < 1e-4);
}

fn is_sampled(sc: &Scene, axes: Handle<Axes>, curve: Handle<Graph>, x: f32) {
    let points = &sc.get(curve).root().points;
    near(points[0], sc.get(axes).c2p(-x, (-x).sin()));
    near(*points.last().unwrap(), sc.get(axes).c2p(x, x.sin()));
}

#[test]
fn wave_on_a_graph_keeps_it_sampled() {
    let mut sc = scene();
    let axes = sc.add(Axes::new().x_range(-2.0..=2.0, 1.0));
    let curve = sc.add(axes.plot(f32::sin));
    let before = sc.get(curve).root().clone();
    sc.play(ApplyWave::new(curve));
    assert_eq!(sc.get(curve).root(), &before);
    sc.play(axes.anim().x_range(-6.0..=6.0, 1.0));
    is_sampled(&sc, axes, curve, 6.0);
    // and if they change meanwhile, or before in the same `play`
    let range = |x: f32| axes.anim().x_range(-x..=x, 1.0).boxed();
    sc.play((range(3.0), ApplyWave::new(curve)));
    is_sampled(&sc, axes, curve, 3.0);
    sc.play(Succession::new(vec![
        range(5.0),
        ApplyWave::new(curve).boxed(),
    ]));
    is_sampled(&sc, axes, curve, 5.0);
    let tl = sc.finish();
    for i in 0..=100 {
        let t = tl.duration() * i as f32 / 100.0;
        all_finite(tl.eval_item(curve, t).unwrap().root());
    }
}

/// The coordinates of the axes do not go with the wave, so neither does what is linked to
/// them.
#[test]
fn wave_on_axes_leaves_their_coordinates() {
    let mut sc = scene();
    let axes = sc.add(Axes::new());
    let dot = sc.add(Dot::new(ORIGIN).pin(axes.at(2.0, 1.0)));
    let curve = sc.add(axes.plot(f32::sin));
    let (d, c) = (sc.get(dot).clone(), sc.get(curve).root().clone());
    let still = sc.get(axes).root().clone();
    sc.play(ApplyWave::new(axes));
    let tl = sc.finish();
    for t in [0.5, 1.0, 1.5] {
        assert_ne!(tl.eval_item(axes, t).unwrap().root(), &still);
        assert_eq!(tl.eval_item(dot, t).unwrap(), d);
        assert_eq!(tl.eval_item(curve, t).unwrap().root(), &c);
    }
}

/// What faces the camera keeps its size, and so does its wave, whatever the zoom.
#[test]
fn wave_of_an_item_that_faces_the_camera() {
    let v = Dots::new([ORIGIN, RIGHT * 2.0]).build();
    let mut by_hand = v.clone();
    by_hand.placement = Some(Placement::Facing);
    for v in [v.facing(), by_hand] {
        let mut sc = scene();
        let h = sc.add(v);
        sc.play(ApplyWave::new(h));
        let tl = sc.finish();
        let now = tl.eval_item(h, 2.0 * 0.25 / 1.5).unwrap();
        near(now.points[0], UP * 0.2);
        near(now.pivot.unwrap(), RIGHT);
    }
}

/// A label inside of what waves goes with its place.
#[test]
fn wave_takes_the_labels_of_a_group() {
    let mut sc = scene();
    let label = Square::new(0.2).shift(RIGHT * 4.0).facing();
    let h = sc.add(vgroup![line(ORIGIN, RIGHT * 8.0), label]);
    sc.play(ApplyWave::new(h));
    let now = sc.finish().eval_item(h, 1.0).unwrap();
    near(now.children[1].pivot.unwrap(), Vec3::new(4.0, 0.2, 0.0));
}

#[test]
fn waves_one_after_another_and_with_other_things() {
    let mut sc = scene();
    let v = Square::new(1.0).build();
    let hs: Vec<_> = (0..3).map(|_| sc.add(v.clone())).collect();
    let g = sc.add(vgroup![Dot::new(LEFT), Dot::new(RIGHT)]);
    let all = sc.get(g).clone();
    let waves: Vec<_> = hs.iter().map(|h| ApplyWave::new(*h).boxed()).collect();
    sc.play((
        LaggedStart::new(waves, 0.25),
        // two parts at the same time, the second one for longer
        ApplyWave::new(g.part(&[0])).duration(1.0),
        ApplyWave::new(g.part(&[1])),
    ));
    assert_eq!(sc.time(), 3.0);
    assert_eq!(sc.get(g), &all);
    let h = hs[0];
    sc.play(Succession::new(vec![
        h.anim().shift(UP).boxed(),
        ApplyWave::new(h).boxed(),
        ApplyWave::new(h).boxed(),
        h.anim().shift(UP).boxed(),
    ]));
    assert_eq!(sc.get(h), &v.clone().shift(UP).shift(UP));
    let tl = sc.finish();
    // each one starts when it has to
    assert_eq!(tl.eval_item(hs[2], 1.0).unwrap(), v);
    assert_ne!(tl.eval_item(hs[2], 2.0).unwrap(), v);
    assert_eq!(tl.eval_item(hs[0], 2.0).unwrap(), v);
    assert_eq!(tl.eval_item(h, 6.0).unwrap(), v.shift(UP));
}

#[test]
#[should_panic(expected = "fernim: two animations target")]
fn two_waves_of_an_item_at_the_same_time_panic() {
    let mut sc = scene();
    let h = sc.add(cloud());
    sc.play((ApplyWave::new(h), ApplyWave::new(h)));
}

#[test]
fn wave_shows_a_hidden_item() {
    let mut sc = scene();
    let h = sc.add_hidden(cloud());
    sc.play(ApplyWave::new(h));
    sc.wait(1.0);
    assert_eq!(sc.finish().eval_item(h, 2.5).unwrap(), cloud());
}

/// The parameters are checked when they are set, with a message that says what is wrong.
#[test]
fn senseless_waves_panic() {
    type Set = fn(ApplyWave<VItem>) -> ApplyWave<VItem>;
    let wrong: [(Set, &str); 7] = [
        (|w| w.direction(ORIGIN), "direction"),
        (|w| w.direction(Vec3::splat(f32::NAN)), "direction"),
        (|w| w.amplitude(f32::NAN), "amplitude"),
        (|w| w.amplitude(f32::INFINITY), "amplitude"),
        (|w| w.width(0.0), "width"),
        (|w| w.width(-1.0), "width"),
        (|w| w.width(f32::NAN), "width"),
    ];
    for (set, what) in wrong {
        let make = || drop(set(ApplyWave::new(cloud())));
        let error = std::panic::catch_unwind(make).unwrap_err();
        let text = error.downcast_ref::<String>().unwrap();
        assert!(
            text.starts_with("fernim: ") && text.contains(what),
            "{text}"
        );
    }
    // downwards, and very narrow or wide ones
    for (amplitude, width) in [(-1.0, 0.5), (0.0, 0.5), (1.0, 1e-30), (1.0, 1e30)] {
        let mut sc = scene();
        let h = sc.add(line(LEFT, RIGHT));
        sc.play(ApplyWave::new(h).amplitude(amplitude).width(width));
        let tl = sc.finish();
        for i in 0..=10 {
            all_finite(&tl.eval_item(h, i as f32 / 5.0).unwrap());
        }
    }
}
