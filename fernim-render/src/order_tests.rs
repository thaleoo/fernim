//! What is drawn over what.

use crate::order::draw_order;
use fernim_core::item::RenderList;
use fernim_core::prelude::*;
use fernim_core::scene::FRAME_HEIGHT;
use fernim_text::{AxesTextExt, Text};
use glam::DVec3;

fn camera(theta: f32, phi: f32, fov: f32) -> Camera {
    let mut cam = Camera::default();
    (cam.theta, cam.phi) = (theta * DEGREES, phi * DEGREES);
    cam.fov = fov * DEGREES;
    cam
}

/// The order of `items`, after checking that it has each of them once.
#[track_caller]
fn order(items: &[VItem], cam: &Camera) -> Vec<usize> {
    let order = draw_order(items, cam).items;
    let mut all = order.clone();
    all.sort_unstable();
    assert!(all.into_iter().eq(0..items.len()), "{order:?}");
    order
}

/// Whether the item `a` is drawn over `b`.
fn is_over(order: &[usize], a: usize, b: usize) -> bool {
    let at = |i| order.iter().position(|j| *j == i);
    at(a) > at(b)
}

fn square(side: f32, at: Vec3) -> VItem {
    let mut v = Square::new(side).fill(BLUE, 1.0).build();
    v.root_mut().shift(at);
    v
}

fn line(from: Vec3, to: Vec3) -> VItem {
    Line::new(from, to).build()
}

fn turned(mut v: VItem, angle: f32, axis: Vec3) -> VItem {
    v.root_mut().rotate_axis(angle * DEGREES, axis, ORIGIN);
    v
}

/// Axes with everything that goes on them, all of it at `z = 0`.
fn graph() -> Vec<VItem> {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes::new()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(-3.0..=3.0, 1.0);
    let axes = sc.add(axes.grid().numbers());
    sc.add(axes.area(|x| x.sin(), -2.0..=2.0));
    sc.add(axes.plot(|x| x.sin()).stroke(YELLOW, 4.0));
    // it goes very far
    sc.add(axes.plot(|x| 1.0 / (x * x)).stroke(RED, 4.0));
    sc.add(line(DL * 2.0, UR * 2.0));
    sc.add(Dot::new(UR));
    let mut name = Text::new("sin x.").backdrop(BLACK, 8.0).into_item();
    name.root_mut().shift(UL * 2.0);
    sc.add(name);
    sc.finish().frame_at(0.0).unwrap().items
}

/// Turns and moves items made at `z = 0` to a plane that no axis is on.
fn tilt(v: &mut VItem) {
    v.rotate_axis(1.1, Vec3::new(0.3, -1.0, 0.4), ORIGIN);
    v.rotate_axis(-0.7, RIGHT, UP * 2.0);
    v.shift(Vec3::new(1.0, 2.0, -3.0));
}

#[test]
fn same_plane_keeps_add_order() {
    for place in [|_: &mut VItem| {}, tilt] {
        // with something in the middle that is in front of the plane
        let mut items = graph();
        let n = items.len();
        let other = Circle::new(0.5).fill(RED, 1.0).build();
        let mut other = turned(other, 20.0, UR);
        other.root_mut().shift(OUT * 1.5);
        items.insert(n / 2, other);
        let mut up = line(ORIGIN, OUT);
        items.iter_mut().chain([&mut up]).for_each(place);
        let (origin, normal) = (up.points[0], up.points[3] - up.points[0]);
        let mut alone = items.clone();
        alone.remove(n / 2);

        for step in 0..72 {
            for (phi, fov) in [(30.0, 40.0), (89.0, 0.0), (89.0, 40.0), (180.0, 0.0)] {
                let cam = camera(step as f32 * 5.0, phi, fov);
                assert!(order(&alone, &cam).into_iter().eq(0..n), "{cam:?}");

                let back = cam.rotation() * OUT;
                let distance = if fov == 0.0 {
                    1e6
                } else {
                    4.0 / (cam.fov / 2.0).tan()
                };
                let side = normal.dot(back * distance - origin);
                if side.abs() < 0.1 {
                    continue;
                }
                let rest = (0..=n).filter(|i| *i != n / 2);
                let want: Vec<usize> = if side > 0.0 {
                    rest.chain([n / 2]).collect()
                } else {
                    [n / 2].into_iter().chain(rest).collect()
                };
                assert_eq!(order(&items, &cam), want, "{cam:?}");
            }
        }
    }
}

#[test]
fn a_plane_is_the_same_however_it_is_turned() {
    let mut random = Random(11);
    let flat = graph();
    for i in 0..60 {
        let (axis, center, by) = (random.point(1.0), random.point(5.0), random.point(20.0));
        let mut items = flat.clone();
        for v in &mut items {
            // little by little, as with several animations
            for _ in 0..5 {
                v.rotate_axis(0.3, axis.normalize(), center);
            }
            v.shift(by);
        }
        let got = order(&items, &camera(20.0, 50.0, 40.0));
        assert!(got.into_iter().eq(0..flat.len()), "case {i}");
    }
}

#[test]
fn a_flat_scene_keeps_the_order_of_today() {
    let mut items = graph();
    items.insert(3, VItem::empty());
    items.insert(0, VItem::empty());
    let mut bad = square(1.0, ORIGIN);
    bad.points[2].z = f32::NAN;
    items.insert(7, bad);
    let mut hidden = square(1.0, OUT);
    hidden.fill.opacity = 0.0;
    hidden.stroke.width = 0.0;
    items.insert(9, hidden);
    items.push(line(LEFT, LEFT));
    let same: Vec<usize> = (0..items.len()).collect();
    assert_eq!(order(&items, &Camera::default()), same);
    let mut nothing = Camera::default();
    nothing.height = 0.0;
    items[5].root_mut().shift(OUT);
    assert_eq!(order(&items, &nothing), same);
    assert!(order(&[], &Camera::default()).is_empty());
    assert_eq!(
        order(&[VItem::empty(), VItem::empty()], &Camera::default()),
        [0, 1]
    );
}

#[test]
fn what_is_not_drawn_does_not_count() {
    let mut hidden = square(9.0, IN * 5.0);
    (hidden.fill.opacity, hidden.stroke.width) = (0.0, 0.0);
    let deep = turned(hidden.clone(), 80.0, UP);
    let cam = Camera::default();
    assert_eq!(order(&[hidden.clone(), deep.clone()], &cam), [0, 1]);
    // one that goes with the near square, and is behind the other
    let items = [square(1.0, OUT), hidden, deep, square(1.0, ORIGIN)];
    assert_eq!(order(&items, &cam), [3, 0, 1, 2]);
}

#[test]
fn what_is_not_valid_does_not_count() {
    let floor = square(6.0, ORIGIN);
    let wall = turned(square(6.0, ORIGIN), 90.0, RIGHT);
    // on both, so it goes with the last one before it
    let edge = line(LEFT * 3.0, RIGHT * 3.0);
    let spoil: [fn(&mut VItem); 7] = [
        |v| v.stroke.width = f32::NAN,
        |v| v.fill.opacity = f32::INFINITY,
        |v| v.fill.paint = Color(f32::NAN, 0.0, 0.0, 1.0).into(),
        |v| v.stroke.paint = Paint::gradient(LEFT, RIGHT * f32::INFINITY, [RED, BLUE]),
        |v| v.points.truncate(7),
        |v| v.subpath_starts = vec![0, 3],
        |v| v.points[1].x = f32::NAN,
    ];
    let cam = camera(10.0, 40.0, 0.0);
    let valid = [&floor, &wall, &square(1.0, ORIGIN), &edge].map(VItem::clone);
    let with_it = order(&valid, &cam);
    assert!(!is_over(&with_it, 3, 1) || !is_over(&with_it, 1, 0));
    for (i, spoil) in spoil.into_iter().enumerate() {
        let mut items = valid.clone();
        spoil(&mut items[2]);
        let got: Vec<usize> = order(&items, &cam)
            .into_iter()
            .filter(|i| *i != 2)
            .collect();
        let without = [&floor, &wall, &edge].map(VItem::clone);
        let want = order(&without, &cam).into_iter().map(|i| [0, 1, 3][i]);
        assert!(got.iter().copied().eq(want), "case {i}: {got:?}");
    }
}

#[test]
fn closer_is_in_front() {
    let pairs = [
        (square(2.0, OUT), square(2.0, RIGHT)),
        (square(0.1, OUT * 0.001), square(4.0, ORIGIN)),
        (line(LEFT + OUT, RIGHT + OUT), line(DOWN, UP)),
        // both on a plane that is seen edge-on
        (line(LEFT + OUT, RIGHT + OUT), line(LEFT, RIGHT * 3.0)),
        (line(LEFT + OUT, RIGHT + OUT), square(2.0, ORIGIN)),
        (line(OUT, OUT), line(LEFT, RIGHT)),
    ];
    for (i, (near, far)) in pairs.into_iter().enumerate() {
        for fov in [0.0, 1e-3, 60.0] {
            for (phi, near_first) in [(0.0, false), (180.0, true)] {
                let cam = camera(20.0, phi, fov);
                let got = order(&[near.clone(), far.clone()], &cam);
                assert_eq!(got == [0, 1], near_first, "pair {i}, {cam:?}");
                let got = order(&[far.clone(), near.clone()], &cam);
                assert_eq!(got == [1, 0], near_first, "pair {i}, {cam:?}");
            }
        }
    }
}

#[test]
fn a_small_item_over_a_big_plane() {
    let mut circle = Circle::new(0.5).fill(RED, 1.0).build();
    // the camera is on the side of DOWN, so the center of this is farther
    circle.root_mut().shift(UP * 5.0 + OUT);
    let mut items = vec![circle];
    for i in -8..=8 {
        let (x, y) = (RIGHT * i as f32, UP * i as f32);
        items.push(line(x + DOWN * 8.0, x + UP * 8.0));
        items.push(line(y + LEFT * 8.0, y + RIGHT * 8.0));
    }
    let n = items.len();
    for fov in [0.0, 40.0] {
        let cam = camera(0.0, 60.0, fov);
        let away = |p: Vec3| (cam.rotation() * OUT).dot(p);
        assert!(away(UP * 5.0 + OUT) < away(ORIGIN));
        let got = order(&items, &cam);
        assert!(got.into_iter().eq((1..n).chain([0])), "fov {fov}");
        let below = order(&items, &camera(0.0, 120.0, fov));
        assert!(below.into_iter().eq(0..n), "fov {fov}, from below");
    }
}

#[test]
fn z_index_wins_over_distance() {
    let mut items = [square(1.0, IN * 5.0), square(1.0, OUT), square(1.0, ORIGIN)];
    items[2].z_index = 1;
    items[0].z_index = 1;
    // as they are in a frame
    items.sort_by_key(|v| v.z_index);
    assert_eq!(order(&items, &Camera::default()), [0, 1, 2]);
    assert_eq!(order(&items, &camera(0.0, 180.0, 0.0)), [0, 2, 1]);
}

#[test]
fn lines_and_dots_join_a_plane_that_contains_them() {
    let floor = square(6.0, ORIGIN);
    let wall = turned(square(6.0, ORIGIN), 90.0, RIGHT);
    // on both
    let edge = line(LEFT * 3.0, RIGHT * 3.0);
    let point = line(LEFT, LEFT);
    for (theta, phi) in [(10.0, 40.0), (10.0, 140.0), (100.0, 80.0)] {
        let cam = camera(theta, phi, 30.0);
        for on_edge in [&edge, &point] {
            let items = [floor.clone(), on_edge.clone(), wall.clone()];
            let got = order(&items, &cam);
            assert!(got == [0, 1, 2] || got == [2, 0, 1], "{got:?}");
            let items = [floor.clone(), wall.clone(), on_edge.clone()];
            let got = order(&items, &cam);
            assert!(got == [0, 1, 2] || got == [1, 2, 0], "{got:?}");
            // before any: with the first that is added
            let items = [on_edge.clone(), wall.clone(), floor.clone()];
            let got = order(&items, &cam);
            assert!(got == [0, 1, 2] || got == [2, 0, 1], "{got:?}");
        }
    }
    // no other plane but that of the lines, the first of which are parallel
    let mut grid: Vec<VItem> = Vec::new();
    for i in -5..=5 {
        grid.push(line(
            Vec3::new(-5.0, i as f32, 0.0),
            Vec3::new(5.0, i as f32, 0.0),
        ));
    }
    for i in -5..=5 {
        grid.push(line(
            Vec3::new(i as f32, -5.0, 0.0),
            Vec3::new(i as f32, 5.0, 0.0),
        ));
    }
    // over a part of one of them
    grid.push(line(LEFT * 4.0, LEFT * 2.0));
    let grid: Vec<VItem> = grid.into_iter().map(|v| turned(v, 35.0, UR)).collect();
    for step in 0..36 {
        let got = order(&grid, &camera(step as f32 * 10.0, 70.0, 40.0));
        assert!(got.into_iter().eq(0..grid.len()));
    }
    // nor even that
    let two = [line(LEFT, RIGHT + OUT), line(ORIGIN, RIGHT + OUT)];
    let far = [line(LEFT, RIGHT + OUT), line(LEFT, OUT * 0.5)];
    for step in 0..36 {
        let cam = camera(step as f32 * 10.0, 70.0, 40.0);
        assert_eq!(order(&two, &cam), [0, 1]);
        assert_eq!(order(&far, &cam), [0, 1]);
    }
}

#[test]
fn what_is_not_flat() {
    let helix = (0..=60).map(|i| {
        let a = i as f32 * TAU / 20.0;
        Vec3::new(a.cos(), a.sin(), 0.05 * i as f32)
    });
    let helix = Polyline::new(helix).stroke(GREEN, 5.0).build();
    for first in [true, false] {
        let floor = square(8.0, DOWN * 3.0);
        let mut items = vec![helix.clone(), floor];
        if !first {
            items.reverse();
        }
        let helix = usize::from(!first);
        for theta in (0..360).step_by(20) {
            let above = order(&items, &camera(theta as f32, 70.0, 40.0));
            assert!(is_over(&above, helix, 1 - helix));
            let below = order(&items, &camera(theta as f32, 110.0, 40.0));
            assert!(is_over(&below, 1 - helix, helix));
        }
    }
    // the same thing twice, as an outline behind and what goes over it
    for step in 0..72 {
        let cam = camera(step as f32 * 5.0, 50.0, 40.0);
        assert_eq!(order(&[helix.clone(), helix.clone()], &cam), [0, 1]);
    }
}

/// The order in each of 200 frames, and how many times it changes.
fn changes(frame: impl Fn(f32) -> (Vec<VItem>, Camera)) -> (Vec<Vec<usize>>, usize) {
    let frames = (0..200).map(|i| {
        let (items, cam) = frame(i as f32);
        order(&items, &cam)
    });
    let orders: Vec<_> = frames.collect();
    let changes = orders.windows(2).filter(|w| w[0] != w[1]).count();
    (orders, changes)
}

#[test]
fn equal_squares_that_cross_keep_add_order() {
    let tall = |x: f32, angle: f32| {
        let mut v = turned(square(4.0, ORIGIN), 90.0, RIGHT);
        v.root_mut().rotate_about(angle, ORIGIN);
        v.root_mut().shift(RIGHT * x + UP * 0.3);
        v
    };
    let (a, b) = (tall(-0.001, 0.4), tall(0.001, -0.4));
    for items in [vec![a.clone(), b.clone()], vec![b, a]] {
        for fov in [0.0, 40.0] {
            // the camera turns, and one center becomes the nearest
            let turn = |i: f32| (items.clone(), camera((i - 100.0) * 0.01, 80.0, fov));
            let (orders, changes) = changes(turn);
            assert_eq!((&orders[0][..], changes), (&[0, 1][..], 0), "fov {fov}");
        }
    }
    // they turn together, so their sizes differ in the last bits
    let (a, mut b) = (square(4.0, ORIGIN), turned(square(4.0, ORIGIN), 70.0, UR));
    b.root_mut().shift(Vec3::new(0.35, 0.3, 0.1));
    let turn = |i: f32| {
        let axis = Vec3::new(0.3, 1.0, 0.2).normalize();
        let turned = [&a, &b].map(|v| {
            let mut v = v.clone();
            v.root_mut().rotate_axis(0.01 + i * 0.004, axis, ORIGIN);
            v
        });
        (turned.to_vec(), camera(20.0, 30.0, 0.0))
    };
    let (orders, changes) = changes(turn);
    assert_eq!((&orders[0][..], changes), (&[0, 1][..], 0));
}

#[test]
fn what_starts_to_turn_does_not_flicker() {
    let corner = |at: Vec3| {
        let ends = [DL * 0.5, DR * 0.5, UL * 0.5, DL * 0.5].map(|p| p + at);
        let mut v = Polyline::new(ends.to_vec()).build();
        v.root_mut().fill(RED, 1.0);
        v
    };
    for cam in [Camera::default(), camera(20.0, 60.0, 40.0)] {
        for (item, at) in [(corner(UP * 3.0), UP * 3.0), (corner(DOWN), DOWN)] {
            for (axis, sense) in [(UR, 1.0), (UR, -1.0), (DR, 1.0), (DR, -1.0), (UP, 1.0)] {
                let turn = |i: f32| {
                    let mut item = item.clone();
                    // as slow as the start of an animation
                    item.root_mut()
                        .rotate_axis(sense * (i * 0.0005).powi(2), axis, at);
                    (vec![square(10.0, ORIGIN), item], cam)
                };
                let (orders, changes) = changes(turn);
                assert_eq!(orders[0], [0, 1]);
                assert!(changes <= 1, "{changes} changes, {axis} {sense}, {cam:?}");
            }
        }
    }
}

#[test]
fn a_figure_that_leaves_its_axes_stays_over_them() {
    let cam = camera(20.0, 60.0, 40.0);
    for place in [|_: &mut VItem| {}, tilt] {
        let mut axes = graph();
        // without the one that goes far, which takes the center with it
        axes.retain(|v| v.height() < 100.0);
        let n = axes.len();
        for at in [UL * 2.0, UP * 2.5, DR * 2.0] {
            let turn = |i: f32| {
                let mut items = axes.clone();
                let mut figure = square(0.8, at);
                figure.root_mut().rotate_axis(i * 0.01, UP, at);
                items.push(figure);
                items.iter_mut().for_each(place);
                (items, cam)
            };
            let (orders, changes) = changes(turn);
            assert!(orders[0].iter().copied().eq(0..=n));
            assert_eq!(changes, 0, "at {at}");
        }
    }
}

/// A square that can be crossed by a ray.
struct Tile {
    item: VItem,
    center: DVec3,
    /// To the middle of two of its sides.
    sides: [DVec3; 2],
}

impl Tile {
    fn new(side: f32, at: Vec3, turns: &[(f32, Vec3)]) -> Self {
        let mut item = square(side, ORIGIN);
        for (angle, axis) in turns {
            item = turned(item, *angle, *axis);
        }
        item.root_mut().shift(at);
        let corner = |i: usize| item.points[i * 4].as_dvec3();
        let center = (corner(0) + corner(2)) / 2.0;
        let sides = [(corner(1) - corner(0)) / 2.0, (corner(2) - corner(1)) / 2.0];
        Self {
            item,
            center,
            sides,
        }
    }

    /// How far along the ray it is, if it goes through.
    fn hit(&self, from: DVec3, dir: DVec3) -> Option<f64> {
        let normal = self.sides[0].cross(self.sides[1]);
        let t = normal.dot(self.center - from) / normal.dot(dir);
        let p = from + dir * t - self.center;
        let inside = |s: &DVec3| p.dot(*s).abs() < s.length_squared();
        (t > 0.0 && self.sides.iter().all(inside)).then_some(t)
    }
}

/// Rays through the frame, from far away.
fn rays(cam: &Camera) -> Vec<(DVec3, DVec3)> {
    let back = (cam.rotation() * OUT).as_dvec3();
    let mut out = Vec::new();
    for i in -20..=20 {
        for j in -12..=12 {
            let at = cam
                .unproject(Vec2::new(i as f32, j as f32) / 3.0)
                .as_dvec3();
            out.push(if cam.fov == 0.0 {
                (at + back * 100.0, -back)
            } else {
                let eye = back * (4.0 / (f64::from(cam.fov) / 2.0).tan());
                (eye, (at - eye).normalize())
            });
        }
    }
    out
}

/// Which of two is in front where they overlap, for `a * n + b` with `b < a`,
/// after checking that the order is that.
#[track_caller]
fn check(tiles: &[Tile], cam: &Camera) -> Vec<Option<bool>> {
    let items: Vec<VItem> = tiles.iter().map(|t| t.item.clone()).collect();
    let n = items.len();
    let mut front: Vec<Option<bool>> = vec![None; n * n];
    for (from, dir) in rays(cam) {
        let hits: Vec<_> = tiles.iter().map(|t| t.hit(from, dir)).collect();
        for a in 0..n {
            for b in 0..a {
                if let (Some(s), Some(t)) = (hits[a], hits[b])
                    && (s - t).abs() > 1e-3
                {
                    front[a * n + b] = Some(s < t);
                }
            }
        }
    }
    let got = order(&items, cam);
    for a in 0..n {
        for b in 0..a {
            if let Some(over) = front[a * n + b] {
                assert_eq!(is_over(&got, a, b), over, "{a} and {b}, {cam:?}");
            }
        }
    }
    front
}

#[test]
fn a_full_orbit_is_right() {
    // a room, boxes, and things that hang: none goes through another
    let tiles = [
        Tile::new(1.0, Vec3::new(0.0, 0.0, 2.8), &[]),
        Tile::new(6.0, ORIGIN, &[]),
        Tile::new(1.0, Vec3::new(1.5, 1.0, 0.5), &[(90.0, UP)]),
        Tile::new(1.0, Vec3::new(1.0, 1.5, 0.5), &[(90.0, RIGHT)]),
        Tile::new(1.0, Vec3::new(1.0, 1.0, 1.0), &[]),
        Tile::new(1.0, Vec3::new(0.5, 1.0, 0.5), &[(90.0, UP)]),
        Tile::new(1.0, Vec3::new(1.0, 0.5, 0.5), &[(90.0, RIGHT)]),
        Tile::new(
            1.4,
            Vec3::new(-1.8, -1.0, 1.2),
            &[(60.0, RIGHT), (30.0, OUT)],
        ),
        Tile::new(3.0, Vec3::new(0.0, 0.0, -1.0), &[]),
    ];
    let n = tiles.len();
    let mut checked = 0;
    for phi in [20.0, 60.0, 85.0, 95.0, 160.0] {
        for fov in [0.0, 50.0] {
            let mut last: Option<Vec<Option<bool>>> = None;
            let mut changes = vec![0; n * n];
            for step in 0..180 {
                let front = check(&tiles, &camera(step as f32 * 2.0 + 0.7, phi, fov));
                checked += front.iter().flatten().count();
                if let Some(last) = last {
                    for (i, (a, b)) in last.iter().zip(&front).enumerate() {
                        changes[i] += u32::from(a.is_some() && b.is_some() && a != b);
                    }
                }
                last = Some(front);
            }
            // twice at most: when the camera goes through the plane of one
            assert!(changes.iter().all(|c| *c <= 2), "{changes:?}");
        }
    }
    assert!(checked > 10_000, "{checked}");
}

#[test]
fn labels_go_to_both_sides_of_what_divides_them() {
    let wall = || Tile::new(2.0, ORIGIN, &[(90.0, RIGHT)]);
    let label = |x: f32, y: f32| Tile::new(0.8, Vec3::new(x, y, 0.0), &[]);
    let faces = || {
        [RIGHT, LEFT, UP, DOWN, OUT, IN].map(|to| {
            let axis = if to.x != 0.0 { UP } else { RIGHT };
            let angle = if to.z != 0.0 { 0.0 } else { 90.0 };
            Tile::new(1.0, to * 0.5, &[(angle, axis)])
        })
    };
    let around = || {
        let places = [(0.0, -1.2), (1.3, 1.3), (-1.2, 0.0), (0.0, 1.2), (1.2, 0.0)];
        places.map(|(x, y)| label(x, y))
    };
    let scenes: [Vec<Tile>; 4] = [
        vec![label(0.0, -0.6), label(0.0, 0.6), wall()],
        vec![wall(), label(0.0, -0.6), label(0.0, 0.6)],
        faces().into_iter().chain(around()).collect(),
        around().into_iter().chain(faces()).collect(),
    ];
    for tiles in scenes {
        let mut checked = 0;
        for phi in [30.0, 60.0, 80.0, 100.0, 150.0] {
            for fov in [0.0, 40.0] {
                for theta in (0..360).step_by(10) {
                    let front = check(&tiles, &camera(theta as f32 + 0.7, phi, fov));
                    checked += front.iter().flatten().count();
                }
            }
        }
        assert!(checked > 300, "{checked}");
    }
}

#[test]
fn what_is_far_away_does_not_change_the_order_of_a_plane() {
    // a table with borders that touch, and what marks its first cell
    let cells = [(-0.5, 0.5), (0.5, 0.5), (-0.5, -0.5), (0.5, -0.5)];
    let table = || {
        let mut items = cells
            .map(|(x, y)| square(1.0, Vec3::new(x, y, 0.0)))
            .to_vec();
        items.push(square(1.0, Vec3::new(-0.5, 0.5, 0.0)));
        items
    };
    let cams = [
        Camera::default(),
        camera(20.0, 50.0, 0.0),
        camera(200.0, 50.0, 40.0),
    ];
    let check = |at: usize, other: VItem, name: &str| {
        let mut items = table();
        items.insert(at, other);
        for cam in &cams {
            let mut got = order(&items, cam);
            got.retain(|i| *i != at);
            assert!(got.is_sorted(), "{name}, at {at}: {got:?}, {cam:?}");
        }
    };
    for at in 0..=5 {
        // the border between the columns is on the plane of both
        for step in 0..=60 {
            let angle = step as f32 * 3.0;
            let mut card = turned(square(0.8, ORIGIN), angle, UP);
            card.root_mut().shift(UP * 3.0);
            check(at, card, &format!("a card at {angle}"));
        }
        let mut upright = turned(square(0.6, ORIGIN), 90.0, UP);
        upright.root_mut().shift(UP * 3.0);
        check(at, upright, "an upright square");
    }

    // the same with something that is only behind the second column, or in front
    for (z, is_first) in [(-1.0, true), (1.0, false)] {
        let mut upright = turned(square(0.6, ORIGIN), 90.0, UP);
        upright.root_mut().shift(UP * 3.0);
        for at in 0..=5 {
            let mut items = table();
            items.insert(at, square(0.4, Vec3::new(0.6, 0.0, z)));
            items.push(upright.clone());
            let mut got = order(&items, &Camera::default());
            got.retain(|i| *i != 6);
            let place = if is_first { 0 } else { 5 };
            assert_eq!(got.remove(place), at, "{z}, at {at}: {got:?}");
            assert!(got.is_sorted(), "{z}, at {at}: {got:?}");
        }
    }
}

/// One of the sides of a triangle, each of which goes over the next one, and the
/// last over the first.
fn bar(angle: f32) -> VItem {
    let mut v = line(LEFT * 2.5, RIGHT * 2.5);
    // the end at the right is down
    v.root_mut().rotate_axis(0.3, UP, ORIGIN);
    v.root_mut().shift(DOWN);
    turned(v, angle, OUT)
}

#[test]
fn a_cycle_does_not_disturb_the_rest() {
    let angles = [240.0, 120.0, 0.0];
    let mut checked = 0;
    for (which, angle) in angles.into_iter().enumerate() {
        for along in [-0.9, -0.6, -0.3, 0.0, 0.3, 0.6, 0.9] {
            // a tile that hangs over one of them
            let mut tile = square(0.6, RIGHT * along + OUT * 0.15);
            tile.root_mut().rotate_axis(0.3, UP, ORIGIN);
            tile.root_mut().shift(DOWN);
            let mut items: Vec<VItem> = angles.map(bar).to_vec();
            items.push(turned(tile, angle, OUT));
            for phi in [0.0, 20.0, 40.0] {
                for theta in (0..360).step_by(15) {
                    let cam = camera(theta as f32 + 1.0, phi, 0.0);
                    // what goes behind another bar is a part of the cycle
                    let behind = |i: usize| {
                        order(&[items[3].clone(), items[i].clone()], &cam) == [0, 1]
                            && order(&[items[i].clone(), items[3].clone()], &cam) == [1, 0]
                    };
                    if (0..3).any(behind) {
                        continue;
                    }
                    checked += 1;
                    let got = order(&items, &cam);
                    assert!(is_over(&got, 3, which), "{which} at {along}, {cam:?}");
                }
            }
        }
    }
    assert!(checked > 700, "{checked}");
}

#[test]
fn a_cycle_starts_with_the_farthest() {
    let mut items = vec![bar(240.0), bar(120.0), bar(0.0)];
    let mut starts = [0; 3];
    for step in 0..72 {
        for fov in [0.0, 40.0] {
            let cam = camera(step as f32 * 5.0 + 1.0, 20.0, fov);
            let got = order(&items, &cam);
            assert_eq!([got[1], got[2]], [(got[0] + 2) % 3, (got[0] + 1) % 3]);
            let away = |i: usize| (cam.rotation() * OUT).dot(items[i].center());
            assert!((0..3).all(|i| away(got[0]) <= away(i) + 1e-4), "{cam:?}");
            starts[got[0]] += 1;
        }
    }
    assert!(starts.iter().all(|n| *n > 30), "{starts:?}");
    // all at the same distance: the first that was added
    assert_eq!(order(&items, &Camera::default()), [0, 2, 1]);
    // the rest is where it has to be
    items.insert(0, square(9.0, OUT * 3.0));
    items.push(square(9.0, IN * 3.0));
    assert_eq!(order(&items, &Camera::default()), [4, 1, 3, 2, 0]);
}

/// Numbers in `[-1, 1]`, always the same.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        let next = self.0.wrapping_mul(6364136223846793005);
        self.0 = next.wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }

    fn point(&mut self, size: f32) -> Vec3 {
        Vec3::new(self.next(), self.next(), self.next()) * size
    }
}

#[test]
fn any_scene_has_an_order() {
    let mut random = Random(7);
    for count in [3, 40, 400] {
        for size in [0.0, 1e-20, 1.0, 1e10, 1e38] {
            let items: Vec<VItem> = (0..count)
                .map(|i| {
                    let (a, b) = (random.point(size), random.point(size));
                    match i % 5 {
                        0 => line(a, b),
                        1 => line(a, a),
                        2 => turned(square(size.min(1e30), ORIGIN), 90.0 * a.x, b),
                        3 => Polyline::new((0..5).map(|_| random.point(size))).build(),
                        _ => square(1.0, a),
                    }
                })
                .collect();
            for (phi, fov) in [(0.0, 0.0), (50.0, 40.0), (90.0, 170.0)] {
                let cam = camera(30.0, phi, fov);
                assert_eq!(order(&items, &cam), order(&items, &cam));
            }
        }
    }
}

#[test]
fn many_planes_go_by_distance() {
    let mut random = Random(3);
    let mut items: Vec<VItem> = (0..600)
        .map(|_| turned(square(0.2, random.point(3.0)), 90.0 * random.next(), UR))
        .collect();
    // several on the same place keep their order
    for i in 0..10 {
        items.insert(50 * i, square(1.0, OUT * 5.0));
    }
    let cam = camera(20.0, 30.0, 40.0);
    let back = cam.rotation() * OUT;
    let got = order(&items, &cam);
    let away = |i: usize| back.dot(items[i].center());
    let fixed = |i: usize| i.is_multiple_of(50) && i < 500;
    let sorted: Vec<usize> = got.iter().copied().filter(|i| !fixed(*i)).collect();
    assert!(sorted.windows(2).all(|w| away(w[0]) <= away(w[1]) + 1e-4));
    let same: Vec<usize> = got.into_iter().filter(|i| fixed(*i)).collect();
    assert!(same.into_iter().eq((0..10).map(|i| 50 * i)));
}

#[test]
fn many_planes_are_still_planes() {
    let mut random = Random(5);
    let mut items: Vec<VItem> = (0..600)
        .map(|_| turned(square(1.0, random.point(3.0)), 90.0 * random.next(), UR))
        .collect();
    // small, so this is the last plane that is looked for
    for i in 0..10 {
        items.push(square(0.05, Vec3::new(3.0 - i as f32, i as f32, 5.0)));
    }
    let got = order(&items, &camera(20.0, 30.0, 40.0));
    let start = got.iter().position(|i| *i == 600).expect("it is there");
    let plane: Vec<usize> = (600..610).collect();
    assert!(got[start..].starts_with(&plane));

    // distances are compared as they are
    items.truncate(600);
    items.push(square(0.1, OUT * 4e-6));
    items.push(square(0.1, ORIGIN));
    assert!(is_over(&order(&items, &Camera::default()), 600, 601));
}

/// The flat items of a tree, as a frame has them.
fn flat(v: &VItem) -> Vec<VItem> {
    let mut out = RenderList::default();
    v.render(&mut out);
    out.items().to_vec()
}

/// Two words with an outline behind. `at` is the center, which is between them.
fn label(at: Vec3) -> VItem {
    let mut name = Text::new("so on").backdrop(BLACK, 8.0).into_item();
    name.root_mut().move_to(at);
    name.into()
}

#[test]
fn a_facing_label_is_ordered_by_its_pivot() {
    // it stays over a graph in whose plane it is, at any angle
    for place in [|_: &mut VItem| {}, tilt] {
        let at = Vec3::new(1.0, 0.5, 0.0);
        let mut on = label(at);
        // its center is on the plane, and it has letters at both sides
        on.root_mut().rotate_axis(1.2, UP, at);
        let mut on = on.facing();
        place(&mut on);
        let mut items = graph();
        items.iter_mut().for_each(place);
        items.extend(flat(&on));
        let n = items.len();
        for theta in (0..360).step_by(15) {
            for (phi, fov) in [(0.0, 0.0), (60.0, 0.0), (89.0, 40.0), (130.0, 40.0)] {
                let cam = camera(theta as f32, phi, fov);
                assert!(order(&items, &cam).into_iter().eq(0..n), "{cam:?}");
            }
        }
    }
}

#[test]
fn a_facing_label_hides_behind() {
    let wall = turned(square(3.0, ORIGIN), 90.0, RIGHT);
    // its letters go through the wall, but not its center
    let through = |at: Vec3| {
        let mut v = label(at);
        v.root_mut().rotate_about(PI / 2.0, at);
        flat(&v.facing())
    };
    let (front, behind) = (through(DOWN * 0.1), through(UP * 0.1));
    let count = front.len();
    let items = [&behind[..], &[wall], &front[..]].concat();
    for theta in 0..360 {
        for fov in [0.0, 40.0] {
            let cam = camera(theta as f32, 75.0, fov);
            let got = order(&items, &cam);
            // the camera is on this side of the wall
            let side = (cam.rotation() * OUT).y;
            if side.abs() < 0.1 {
                continue;
            }
            let over = |i| is_over(&got, i, count);
            let (first, last) = (0..count, count + 1..2 * count + 1);
            assert!(first.clone().all(|i| over(i) == (side > 0.0)), "{cam:?}");
            assert!(last.clone().all(|i| over(i) == (side < 0.0)), "{cam:?}");
            // and the letters go together, each over its backdrop
            for own in [first, last] {
                let at = got.iter().position(|i| *i == own.start).unwrap();
                assert!(got[at..].iter().copied().take(count).eq(own), "{got:?}");
            }
        }
    }
}

/// A label of this size that faces the camera from `at`.
fn plate(width: f32, height: f32, at: Vec3) -> VItem {
    let mut v = Rectangle::new(width, height).fill(RED, 1.0).build();
    v.root_mut().shift(at);
    v.facing()
}

/// A picture of this size, with its sides along `u` and `v`.
fn picture(at: Vec3, u: Vec3, v: Vec3) -> Tile {
    let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    let mut item = ImageItem::from_pixels(pixels).build();
    item.points = vec![at - u + v, at + u + v, at + u - v, at - u - v];
    Tile {
        item,
        center: at.as_dvec3(),
        sides: [u.as_dvec3(), v.as_dvec3()],
    }
}

/// Whether `label`, which faces the camera, is in front of `tile` where they overlap.
/// `None` if they do not, or if there it goes through the plane of the tile or touches it.
fn is_in_front(label: &VItem, tile: &Tile, cam: &Camera) -> Option<bool> {
    let pivot = label.pivot.unwrap();
    let (lo, hi) = label.bounding_box().unwrap();
    cam.project(pivot)?;
    let turn = cam.rotation();
    let k = 2.0 * (cam.fov / 2.0).tan() / cam.height;
    let w = 1.0 - k * (turn.transpose() * (pivot - cam.focus)).z;
    let mut hits = Vec::new();
    for i in 0..=40 {
        for j in 0..=10 {
            let part = Vec3::new(i as f32 / 40.0, j as f32 / 10.0, 0.0);
            let off = lo + (hi - lo) * part - pivot;
            let p = pivot + turn * off.with_z(0.0) * (w * cam.height / FRAME_HEIGHT);
            let from = p.as_dvec3();
            // toward the camera, and away from it
            let ray = (turn * OUT - (p - cam.focus) * k).as_dvec3();
            hits.extend(tile.hit(from, -ray));
            hits.extend(tile.hit(from, ray).map(|t| -t));
        }
    }
    let first = *hits.first()?;
    let is_clear = |t: &f64| t * first.signum() > 0.1;
    hits.iter().all(is_clear).then_some(first > 0.0)
}

/// Checks the order of a label and a tile, added first one and then the other, and says
/// if the label is in front.
#[track_caller]
fn check_label(label: &VItem, tile: &Tile, cam: &Camera) -> Option<bool> {
    let front = is_in_front(label, tile, cam)?;
    let after = order(&[tile.item.clone(), label.clone()], cam);
    let before = order(&[label.clone(), tile.item.clone()], cam);
    let got = (is_over(&after, 1, 0), is_over(&before, 0, 1));
    assert_eq!(got, (front, front), "{:?}, {cam:?}", label.pivot);
    Some(front)
}

#[test]
fn a_label_is_behind_a_figure_that_only_hides_its_end() {
    let wall = Tile::new(4.0, ORIGIN, &[(-60.0, UP)]);
    let (cos, sin) = (0.5, 3.0_f32.sqrt() / 2.0);
    let image = picture(ORIGIN, Vec3::new(cos, 0.0, sin) * 2.0, UP * 2.0);
    for tile in [&wall, &image] {
        for x in [2.0, 1.6, 1.2, 0.95] {
            let cam = Camera::default();
            let label = |z| plate(2.8, 0.5, Vec3::new(x, 0.0, z));
            // at x = 0.8 the wall is at z = 1.39
            for label_first in [false, true] {
                let mut items = [tile.item.clone(), label(1.0)];
                if label_first {
                    items.reverse();
                }
                let (wall, label) = (usize::from(label_first), usize::from(!label_first));
                assert!(is_over(&order(&items, &cam), wall, label), "{x}");
            }
            // from the other side of the plane of the wall
            assert_eq!(check_label(&label(4.0), tile, &cam), Some(true), "{x}");
        }
    }
}

#[test]
fn a_label_does_not_jump_at_the_border_of_a_figure() {
    let mut inside = 0;
    let mut outside = 0;
    for (tile, half) in [
        (Tile::new(3.0, ORIGIN, &[(90.0, RIGHT)]), 1.5),
        (picture(ORIGIN, RIGHT * 2.0, OUT * 1.2), 2.0),
    ] {
        for (phi, fov) in [(60.0, 0.0), (85.0, 0.0), (85.0, 40.0), (110.0, 40.0)] {
            let places = [-1.5, -0.4, 0.4, 1.5].map(|y| [0.3, half + 0.2].map(|x| (x, y)));
            for (x, y) in places.into_iter().flatten() {
                let label = plate(1.6, 0.4, Vec3::new(x, y, 0.2));
                for step in 0..360 {
                    let cam = camera(step as f32 + 0.1, phi, fov);
                    let side = (cam.rotation() * OUT).y;
                    if side.abs() < 0.05 {
                        // the label goes through the little that is seen of the wall
                        continue;
                    }
                    if check_label(&label, &tile, &cam).is_none() {
                        continue;
                    }
                    // where the line from the camera through the center meets the wall
                    let toward = cam.rotation() * OUT
                        - label.pivot.unwrap() * { (cam.fov / 2.0).tan() * 2.0 / cam.height };
                    let x = x - toward.x * y / toward.y;
                    if x.abs() < half {
                        inside += 1;
                    } else {
                        outside += 1;
                    }
                }
            }
        }
    }
    assert!(inside > 1000 && outside > 1000, "{inside}, {outside}");
}

#[test]
fn a_label_among_axes_and_a_picture() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes::new()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.0, 4.0)
        .grid();
    let axes = sc.add(axes.numbers().labels("x", "y"));
    sc.add(axes.plot(|x| 1.5 * x.sin()).stroke(YELLOW, 6.0));
    let on_axes = sc.finish().frame_at(0.0).unwrap().items;
    let floor = picture(ORIGIN, RIGHT * 4.0, UP * 2.0);
    let tile = picture(
        Vec3::new(0.0, 2.8, 1.25),
        RIGHT * 2.0,
        Vec3::new(0.0, 0.0, 1.25),
    );
    let mut name = Text::new("1.5 sin x").font_size(44.0).into_item();
    name.root_mut().move_to(Vec3::new(PI / 2.0, 1.5, 0.5));
    let name = name.facing().into_item();
    let name = name.root();
    let mut letters = flat(name);
    letters.retain(|v| !v.points.is_empty());
    let (n, count) = (on_axes.len(), letters.len());
    let items = [&on_axes[..], std::slice::from_ref(&tile.item), &letters].concat();
    let (mut before, mut behind) = (0, 0);
    let coarse = (0..360).map(|k| k as f32 + 0.05);
    let fine = (0..100).flat_map(|k| [134.0, 216.0].map(|from| from + k as f32 / 10.0));
    for theta in coarse.chain(fine) {
        for phi in [65.0, 85.0, 95.0] {
            let cam = camera(theta, phi, 40.0);
            let got = order(&items, &cam);
            let letters = n + 1..n + 1 + count;
            let over = |i: usize| letters.clone().map(|l| is_over(&got, l, i)).collect();
            for (tile, last) in [(&floor, n - 1), (&tile, n)] {
                let Some(front) = is_in_front(name, tile, &cam) else {
                    continue;
                };
                let all: Vec<bool> = over(last);
                assert_eq!(all, vec![front; count], "{last}, {theta}, {phi}");
                before += i32::from(front);
                behind += i32::from(!front);
            }
        }
    }
    assert!(before > 50 && behind > 50, "{before}, {behind}");
}

#[test]
fn what_is_on_the_screen_goes_last_in_its_layer() {
    let title = |z: f32| square(1.0, OUT * z).fixed();
    let mut items = vec![title(-5.0), square(2.0, OUT), title(-9.0), label(OUT * 3.0)];
    items[3].placement = Some(Placement::Facing);
    items = items.iter().flat_map(flat).collect();
    let on_screen = |v: &VItem| v.placement == Some(Placement::Screen);
    let titles: Vec<usize> = (0..items.len()).filter(|i| on_screen(&items[*i])).collect();
    let mut over = square(1.0, IN * 4.0);
    over.z_index = 1;
    items.push(over);
    let top = items.len() - 1;
    for cam in [Camera::default(), camera(30.0, 60.0, 40.0)] {
        let got = order(&items, &cam);
        let end = [titles.clone(), vec![top]].concat();
        assert!(got.ends_with(&end), "{got:?}");
        // alone too, or with nothing that is drawn
        let alone = vec![title(1.0), title(-1.0)];
        assert_eq!(order(&alone, &cam), [0, 1]);
        let mut lost = square(1.0, ORIGIN);
        lost.points[0].z = f32::NAN;
        let with_lost = [alone, vec![lost]].concat();
        let got = draw_order(&with_lost, &cam).items;
        let titles: Vec<usize> = got.into_iter().filter(|i| *i < 2).collect();
        assert_eq!(titles, [0, 1]);
    }
}
