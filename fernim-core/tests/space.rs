//! `Axes3D`: where the coordinates are, what is seen from any side, range changes, and the
//! surfaces and curves on them.

use fernim_core::item::Kind;
use fernim_core::prelude::*;

// children of each axis
const LINE: usize = 0;
const TICKS: usize = 1;
const NUMBERS: usize = 2;
const TIP: usize = 3;
const LABEL: usize = 4;

type B = AnimBuilder<Axes3D>;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// x from -2 to 2, y from 0 to 4 and z from 0 to 50, in a box of 4 by 6 by 5.
fn axes() -> Axes3D {
    Axes3D()
        .x_range(-2.0..=2.0, 1.0)
        .y_range(0.0..=4.0, 1.0)
        .z_range(0.0..=50.0, 10.0)
        .size(4.0, 6.0, 5.0)
}

/// Shapes as numbers.
fn shape(_: f64, _: usize) -> VItem {
    let mut s = VItem::from(Rectangle(0.2, 0.1));
    s.root_mut().fill(WHITE, 1.0).stroke(WHITE, 0.0);
    s
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

fn part<'a>(a: &'a Axes3D, path: &[usize]) -> &'a VItem {
    path.iter().fold(a.root(), |v, i| &v.children[*i])
}

/// Where the numbers of an axis are.
fn pivots(a: &Axes3D, axis: usize) -> Vec<Vec3> {
    let numbers = &part(a, &[axis, NUMBERS]).children;
    numbers.iter().map(|n| n.pivot.unwrap()).collect()
}

fn all_finite(v: &VItem) -> bool {
    v.family()
        .iter()
        .all(|i| i.points.iter().chain(&i.marks).all(|p| p.is_finite()))
}

#[test]
fn each_coordinate_has_its_own_scale() {
    let a = axes();
    assert_close(a.c2p(-2.0, 0.0, 0.0), Vec3::new(-2.0, -3.0, -2.5));
    assert_close(a.c2p(2.0, 4.0, 50.0), Vec3::new(2.0, 3.0, 2.5));
    assert_close(a.c2p(1.0, 2.0, 30.0), Vec3::new(1.0, 0.0, 0.5));
    // out of the ranges too
    assert_close(a.c2p(3.0, 0.0, 100.0), Vec3::new(3.0, -3.0, 7.5));
    let (x, y, z) = a.p2c(Vec3::new(1.0, 0.0, 0.5)).unwrap();
    assert_close(Vec3::new(x, y, z), Vec3::new(1.0, 2.0, 30.0));
    let map = a.coord_map();
    assert_eq!(map.x_range(), (-2.0, 2.0));
    assert_eq!(map.y_range(), (0.0, 4.0));
    assert_eq!(map.z_range(), (0.0, 50.0));
}

#[test]
fn by_default_the_coordinates_are_those_of_the_scene() {
    let p = Vec3::new(1.5, -4.0, 2.0);
    assert_close(Axes3D().c2p(p.x, p.y, p.z), p);
}

#[test]
fn coordinates_go_with_the_axes() {
    let mut a = axes();
    let p = a.c2p(1.0, 1.0, 20.0);
    // turned, sheared and longer in one direction
    let go = |p: Vec3| {
        let p = Vec3::new(p.x + 0.5 * p.z, p.y, 3.0 * p.z);
        Mat3::from_rotation_x(1.0) * p + UR
    };
    a.root_mut().apply_fn(&go);
    assert_close(a.c2p(1.0, 1.0, 20.0), go(p));
    let (x, y, z) = a.p2c(go(p)).unwrap();
    assert_close(Vec3::new(x, y, z), Vec3::new(1.0, 1.0, 20.0));
    // and what is drawn after that is there too
    a.set_z_range(0.0..=100.0, 20.0);
    let line = &part(&a, &[2, LINE]).points;
    assert_close(line[3], a.c2p(0.0, 0.0, 100.0));
    assert_close(line[3], go(axes().c2p(0.0, 0.0, 50.0)));
    let tick = &part(&a, &[2, TICKS]).children[1];
    assert_close(
        tick.points[0].lerp(tick.points[3], 0.5),
        a.c2p(0.0, 0.0, 20.0),
    );
}

#[test]
fn squashed_axes_have_no_way_back() {
    let mut a = axes();
    a.root_mut().apply_fn(&|p| p.with_z(0.0));
    assert_eq!(a.p2c(ORIGIN), None);
    assert!(a.c2p(1.0, 1.0, 1.0).is_finite());
}

#[test]
fn they_cross_at_zero_or_at_the_nearest_end() {
    let a = axes().z_range(10.0..=50.0, 10.0);
    // the origin of y is at an end, and z has none
    for axis in 0..3 {
        let line = &part(&a, &[axis, LINE]).points;
        let (start, end) = (line[0], line[3]);
        let crossing = a.c2p(0.0, 0.0, 10.0);
        let along = (end - start).normalize();
        let off = crossing - start;
        assert_close(off - along * off.dot(along), ORIGIN);
        assert!(along[axis] > 0.999);
    }
}

#[test]
fn ticks_are_crosses_along_the_other_two_axes() {
    let a = axes().tick_size(0.2);
    for (axis, count) in [(0, 5), (1, 5), (2, 6)] {
        let ticks = &part(&a, &[axis, TICKS]).children;
        assert_eq!(ticks.len(), count);
        for t in ticks {
            assert_eq!(t.subpath_ranges().len(), 2);
            let (lo, hi) = t.bounding_box().unwrap();
            let mut size = Vec3::splat(0.4);
            size[axis] = 0.0;
            assert_close(hi - lo, size);
        }
    }
    let at = part(&a, &[2, TICKS]).children[1].center();
    assert_close(at, a.c2p(0.0, 0.0, 10.0));
}

#[test]
fn tips_are_solid_and_point_forward() {
    let a = axes();
    for (axis, end) in [(2.0, 0.0, 0.0), (0.0, 4.0, 0.0), (0.0, 0.0, 50.0)]
        .into_iter()
        .enumerate()
    {
        let tip = part(&a, &[axis, TIP]);
        assert!(matches!(tip.kind, Kind::Mesh(_)));
        let end = a.c2p(end.0, end.1, end.2);
        let (lo, hi) = tip.bounding_box().unwrap();
        assert!((lo[axis] - end[axis]).abs() < 1e-4 && hi[axis] > end[axis] + 0.2);
        assert!(tip.points.iter().any(|p| p[axis] == hi[axis]));
    }
    assert!(part(&axes().tips(false), &[0, TIP]).points.is_empty());
}

#[test]
fn numbers_face_the_camera_from_their_ticks() {
    let a = axes().numbers_with(shape);
    let ends = [2.0, 4.0, 50.0];
    for axis in 0..3 {
        let pivots = pivots(&a, axis);
        let mut c = [0.0; 3];
        c[axis] = ends[axis];
        assert_close(*pivots.last().unwrap(), a.c2p(c[0], c[1], c[2]));
        for n in &part(&a, &[axis, NUMBERS]).children {
            assert_eq!(n.placement, Some(Placement::Facing));
            let off = n.center() - n.pivot.unwrap();
            assert_eq!(off.z, 0.0);
            if axis < 2 {
                assert!(off.x.abs() < 1e-4 && off.y < -0.2);
            } else {
                assert!(off.y.abs() < 1e-4 && off.x < -0.2);
            }
        }
    }
}

/// From any side, a number is seen apart from its tick, and upright.
#[test]
fn numbers_are_seen_beside_their_ticks_from_any_side() {
    let a = axes().numbers_with(shape);
    for theta in [0.0, 1.0, 2.5, 4.0] {
        for phi in [0.3, 1.2, 1.5] {
            let mut cam = Camera::default();
            (cam.theta, cam.phi, cam.fov) = (theta, phi, 0.6);
            for axis in 0..3 {
                for n in &part(&a, &[axis, NUMBERS]).children {
                    let pivot = n.pivot.unwrap();
                    let seen = |p: Vec3| cam.project(pivot).unwrap() + (p - pivot).with_z(0.0);
                    let (lo, hi) = n.bounding_box().unwrap();
                    let (lo, hi, tick) = (seen(lo), seen(hi), cam.project(pivot).unwrap());
                    let gap = if axis < 2 {
                        tick.y - hi.y
                    } else {
                        tick.x - hi.x
                    };
                    assert!(gap > 0.1, "{theta} {phi} {axis}: {gap}");
                    assert!((hi - lo - Vec3::new(0.2, 0.1, 0.0)).length() < 1e-4);
                }
            }
        }
    }
}

#[test]
fn zero_is_left_out_only_where_all_of_them_cross() {
    let count = |a: &Axes3D| [0, 1, 2].map(|axis| pivots(a, axis).len());
    let a = axes().numbers_with(shape);
    assert_eq!(count(&a), [4, 4, 5]);
    // z has no 0, so that of x and that of y are not where the three cross
    let a = a.z_range(10.0..=50.0, 10.0);
    assert_eq!(count(&a), [5, 5, 5]);
    let a = a.exclude_x([1.0]).exclude_y([1.0, 2.0]).exclude_z([50.0]);
    assert_eq!(count(&a), [4, 3, 4]);
}

#[test]
fn labels_go_past_the_tips_and_face_the_camera() {
    let word = || Rectangle(1.0, 0.2);
    let a = axes()
        .x_label_with(word())
        .y_label_with(word())
        .z_label_with(word());
    // half of what they can be seen to take along their axis: that of z is never lying down
    for (axis, half) in [0.5, 0.5, 0.1].into_iter().enumerate() {
        let label = part(&a, &[axis, LABEL]);
        assert_eq!(label.placement, Some(Placement::Facing));
        let tip = part(&a, &[axis, TIP]).bounding_box().unwrap().1[axis];
        let gap = label.pivot.unwrap()[axis] - half - tip;
        assert!((gap - 0.15).abs() < 1e-3, "{gap}");
    }
}

#[test]
fn a_change_of_range_keeps_the_box_and_what_was_done_to_it() {
    let mut sc = scene();
    let a = sc.add(axes().numbers_with(shape).z_label_with(Square(0.2)));
    sc.play(a.anim().shift(UP));
    sc.play(a.z_axis().anim().color(RED));
    sc.play(
        a.anim()
            .x_range(0.0..=4.0, 2.0)
            .z_range(-100.0..=100.0, 50.0),
    );
    let now = sc.get(a);
    assert_close(now.c2p(0.0, 0.0, -100.0), Vec3::new(-2.0, -2.0, -2.5));
    assert_close(now.c2p(4.0, 4.0, 100.0), Vec3::new(2.0, 4.0, 2.5));
    assert_eq!(pivots(now, 2).len(), 4);
    assert_close(pivots(now, 2)[3], now.c2p(0.0, 0.0, 100.0));
    // it went to where the 0 of x is, with its tip and its label
    assert_close(part(now, &[2, LINE]).points[0], now.c2p(0.0, 0.0, -100.0));
    assert!((part(now, &[2, TIP]).center().x + 2.0).abs() < 1e-3);
    assert!((part(now, &[2, LABEL]).pivot.unwrap().x + 2.0).abs() < 1e-3);
    for child in [LINE, TICKS] {
        assert_eq!(part(now, &[2, child]).stroke.paint, RED.into());
    }
    assert_eq!(part(now, &[2, TICKS, 0]).stroke.paint, RED.into());
    assert_eq!(part(now, &[0, LINE]).stroke.paint, WHITE.into());
}

#[test]
fn it_is_the_same_as_setting_it_at_once() {
    let mut a = axes().numbers_with(shape);
    a.root_mut().shift(OUT).scale_about(0.5, ORIGIN);
    let mut b = a.clone();
    b.set_x_range(0.0..=1.0, 0.5);
    b.set_y_range(-1.0..=1.0, 1.0);
    b.set_z_range(0.0..=3.0, 1.0);
    let mut sc = scene();
    let h = sc.add(a);
    let change: B = h.anim().x_range(0.0..=1.0, 0.5);
    sc.play(change.y_range(-1.0..=1.0, 1.0).z_range(0.0..=3.0, 1.0));
    let (a, b) = (sc.get(h).root().clone(), b.root().clone());
    let (a, b) = (a.family(), b.family());
    assert_eq!(a.len(), b.len());
    for (v, w) in a.iter().zip(&b) {
        assert_eq!(v.points.len(), w.points.len());
        v.points
            .iter()
            .zip(&w.points)
            .for_each(|(p, q)| assert_close(*p, *q));
        assert_eq!(v.pivot.is_some(), w.pivot.is_some());
    }
}

#[test]
fn they_are_drawn_change_and_go_at_any_moment() {
    let mut sc = scene();
    let a = sc.add_hidden(axes().numbers_with(shape).x_label_with(Square(0.2)));
    let s = sc.add_hidden(a.plot_surface(|x, y| x * y));
    sc.play((Create(a), Create(s)));
    sc.play((
        a.anim().y_range(-3.0..=3.0, 1.0).rotate(0.5),
        s.anim().opacity(0.5),
    ));
    sc.play(Transform(a, Axes3D().numbers_with(shape)));
    sc.play((GrowFromCenter(a), Uncreate(s)));
    sc.play(FadeOut(a));
    let tl = sc.finish();
    for i in 0..=60 {
        let t = tl.duration() * i as f32 / 60.0;
        if let Some(v) = tl.eval_item(a, t) {
            assert!(all_finite(v.root()), "{t}");
        }
        if let Some(v) = tl.eval_item(s, t) {
            assert!(all_finite(v.root()), "{t}");
        }
    }
}

#[test]
fn halfway_between_two_axes() {
    let a = axes().numbers_with(shape);
    let mut b = axes().numbers_with(shape).z_range(0.0..=100.0, 10.0);
    b.root_mut().shift(RIGHT * 2.0);
    let mid = a.interpolate(&b, 0.5);
    assert_eq!(mid.coord_map().z_range(), (0.0, 75.0));
    assert_close(mid.c2p(0.0, 0.0, 0.0), a.c2p(0.0, 0.0, 0.0) + RIGHT);
    assert_close(pivots(&mid, 0)[0], mid.c2p(-2.0, 0.0, 0.0));
    let bare = axes().tips(false);
    assert!(all_finite(bare.interpolate(&axes(), 0.5).root()));
}

/// The vertex of a surface of `nu` cells along x, at the column `i` of the row `j`.
fn vertex(g: &Graph, nu: usize, i: usize, j: usize) -> Vec3 {
    g.root().points[j * (nu + 1) + i]
}

#[test]
fn a_surface_is_to_scale_in_z() {
    let mut sc = scene();
    let a = sc.add(axes());
    let s = sc.add(a.plot_surface(|x, y| 10.0 * x + y).resolution(4, 2));
    let (g, now) = (sc.get(s), sc.get(a));
    assert_eq!(g.root().points.len(), 5 * 3);
    for (i, x) in [-2.0, -1.0, 0.0, 1.0, 2.0].into_iter().enumerate() {
        for (j, y) in [0.0, 2.0, 4.0].into_iter().enumerate() {
            assert_close(vertex(g, 4, i, j), now.c2p(x, y, 10.0 * x + y));
        }
    }
}

#[test]
fn a_surface_covers_the_new_ranges() {
    let f = |x: f32, y: f32| x * x + y;
    let mut sc = scene();
    let a = sc.add(axes());
    let looks = [
        sc.add(a.plot_surface(f).resolution(8, 8)),
        sc.add(a.plot_surface(f).resolution(8, 8).wireframe()),
        sc.add(a.plot_surface(f).resolution(8, 8).dots()),
        sc.add(a.plot_surface(f).resolution(8, 8).checkerboard([RED, BLUE])),
    ];
    let own = sc.add(a.plot_surface(f).u_range(0.0..=1.0).v_range(0.0..=1.0));
    sc.play(looks[0].anim().shift(OUT).color(RED));
    sc.play(a.anim().x_range(-4.0..=4.0, 1.0).y_range(1.0..=2.0, 1.0));
    let now = sc.get(a);
    for (i, h) in looks.into_iter().enumerate() {
        let g = sc.get(h);
        let by = if i == 0 { OUT } else { ORIGIN };
        let (first, last) = (g.root().points[0], *g.root().points.last().unwrap());
        assert_close(first, now.c2p(-4.0, 1.0, f(-4.0, 1.0)) + by);
        assert_close(last, now.c2p(4.0, 2.0, f(4.0, 2.0)) + by);
    }
    assert_eq!(sc.get(looks[0]).root().fill.paint, RED.into());
    let g = sc.get(own);
    assert_close(g.root().points[0], now.c2p(0.0, 0.0, 0.0));
    assert_close(
        *g.root().points.last().unwrap(),
        now.c2p(1.0, 1.0, f(1.0, 1.0)),
    );
}

#[test]
fn half_a_cloud_stays_half() {
    let mut sc = scene();
    let a = sc.add(axes());
    let s = sc.add_hidden(a.plot_surface(|x, y| x + y).resolution(9, 9).dots());
    sc.play((
        Create(s).rate(linear),
        a.anim().x_range(-4.0..=4.0, 1.0).rate(linear),
    ));
    let tl = sc.finish();
    let half = tl.eval_item(s, 0.5).unwrap();
    assert_eq!(half.root().points.len(), 50);
    let now = tl.eval_item(a, 0.5).unwrap();
    assert_close(half.root().points[0], now.c2p(-3.0, 0.0, -3.0));
}

#[test]
fn a_surface_with_holes_follows_too() {
    let f = |x: f32, y: f32| if x * x + y * y < 1.0 { f32::NAN } else { x };
    let mut sc = scene();
    let a = sc.add(axes());
    let s = sc.add(a.plot_surface(f).resolution(8, 8));
    sc.play(a.anim().x_range(-4.0..=4.0, 1.0));
    let g = sc.get(s);
    assert_close(g.root().points[0], sc.get(a).c2p(-4.0, 0.0, -4.0));
    assert!(g.root().points.iter().any(|p| !p.is_finite()));
}

#[test]
fn colors_go_with_the_height() {
    let mut sc = scene();
    let a = sc.add(axes());
    let colors = [BLUE, GREEN, YELLOW];
    let s = sc.add(a.plot_surface(|x, _| x).colorscale(colors));
    let heights = |sc: &Scene| {
        let Paint::Linear { from, to, .. } = sc.get(s).root().fill.paint.clone() else {
            panic!("it is a gradient");
        };
        (from.z, to.z)
    };
    assert_eq!(heights(&sc), (-2.5, 2.5));
    sc.play(a.anim().z_range(0.0..=100.0, 10.0));
    // each color is still at its z
    let (low, high) = heights(&sc);
    assert!(
        (low + 2.5).abs() < 1e-4 && high.abs() < 1e-4,
        "{low} {high}"
    );
    // and a loose one takes those of the axes as they are
    let loose = sc.get(a).plot_surface(|x, _| x).fill_opacity(0.4);
    let loose: VItem = loose.colorscale(colors).into();
    let Paint::Linear { to, .. } = &loose.fill.paint else {
        panic!("it is a gradient");
    };
    assert_eq!((to.z, loose.fill.opacity), (2.5, 0.4));
}

#[test]
fn curves_and_surfaces_with_parameters() {
    let mut sc = scene();
    let a = sc.add(axes());
    let helix = move |t: f32| (t.cos(), t.sin() + 2.0, 5.0 * t);
    let curve = sc.add(a.parametric(helix, 0.0..=4.0).stroke(YELLOW, 4.0));
    let tube = |u: f32, v: f32| (u.cos(), u.sin(), v);
    let tube = sc.add(a.parametric_surface(tube, 0.0..=TAU, 0.0..=50.0));
    let flat = sc.add(a.plot(|x| x * x));
    sc.play(a.anim().scale(0.5).z_range(0.0..=25.0, 5.0));
    let now = sc.get(a);
    let (x, y, z) = helix(4.0);
    let end = *sc.get(curve).root().points.last().unwrap();
    assert_close(end, now.c2p(x, y, z));
    assert_close(sc.get(tube).root().points[0], now.c2p(1.0, 0.0, 0.0));
    assert_close(sc.get(flat).root().points[0], now.c2p(-2.0, 4.0, 0.0));
}

#[test]
fn what_is_pinned_and_what_is_drawn_again_follow() {
    let mut sc = scene();
    let a = sc.add(axes());
    let ball = sc.add(Sphere(0.1).pin(a.at(1.0, 1.0, 10.0)));
    let net = sc.add(Redraw(move |cx| {
        let on = cx.get(a);
        on.plot_surface(|x, y| x + y).resolution(2, 2).wireframe()
    }));
    sc.play(a.anim().z_range(0.0..=20.0, 5.0).shift(RIGHT));
    let now = sc.get(a);
    assert_close(sc.get(ball).center(), now.c2p(1.0, 1.0, 10.0));
    assert_close(sc.get(net).root().points[0], now.c2p(-2.0, 0.0, -2.0));
    sc.play(ball.anim().move_to(a.at(0.0, 4.0, 20.0)));
    assert_close(sc.get(ball).center(), sc.get(a).c2p(0.0, 4.0, 20.0));
}

#[test]
#[should_panic(expected = "min < max")]
fn a_reversed_range_panics() {
    let _ = Axes3D().z_range(1.0..=0.0, 1.0);
}

#[test]
#[should_panic(expected = "size of Axes3D")]
fn a_flat_size_panics() {
    let _ = Axes3D().size(1.0, 1.0, 0.0);
}

#[test]
#[should_panic(expected = "min < max")]
fn an_empty_range_of_a_surface_panics() {
    let _ = Axes3D().plot_surface(|x, _| x).u_range(1.0..=1.0);
}
