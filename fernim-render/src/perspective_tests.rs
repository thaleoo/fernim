//! Items seen by a camera that is turned or has perspective.
//!
//! What is right comes from `Camera::project` or from rays traced by hand.

use crate::draw_list::DrawList;
use crate::project::{Lens, Projected};
use crate::view::View;
use fernim_core::prelude::*;
use glam::{DMat3, DVec2, DVec3, Vec2};

fn view() -> View {
    View {
        width: 1920,
        height: 1080,
    }
}

const PX: f32 = 8.0 / 1080.0;
/// Half the size of the view.
const HALF: Vec2 = Vec2::new(64.0 / 9.0, 4.0);

fn camera(theta: f32, phi: f32, roll: f32, fov: f32) -> Camera {
    let mut cam = Camera::default();
    (cam.theta, cam.phi, cam.roll) = (theta * DEGREES, phi * DEGREES, roll * DEGREES);
    cam.fov = fov * DEGREES;
    cam
}

#[track_caller]
fn lens(cam: &Camera) -> Lens {
    Lens::new(cam).expect("the camera makes sense")
}

#[track_caller]
fn project<'a>(item: &'a VItem, cam: &Camera) -> Projected<'a> {
    let seen = lens(cam).project_item(item, &view());
    seen.expect("the item is seen")
}

/// The mesh of `item`. Every number in it must be one that the GPU can take.
#[track_caller]
fn mesh(item: &VItem, cam: &Camera) -> DrawList {
    let mut m = DrawList::default();
    m.append_item(item, &lens(cam), &view());
    for v in &m.vertices {
        let all = v.pos.iter().chain(&v.aa).chain(&v.color).chain([&v.t]);
        assert!(all.copied().all(f32::is_finite), "{v:?}");
        let [x, y, depth, w] = v.pos;
        assert!((0.0..=1.0).contains(&depth), "{v:?}");
        assert!((0.0099..=1e18).contains(&w), "{v:?}");
        assert!(x.abs().max(y.abs()) < 2100.0, "{v:?}");
        assert!([x * w, y * w].iter().all(|c| c.is_finite()), "{v:?}");
    }
    m
}

fn filled(mut item: VItem) -> VItem {
    item.stroke.width = 0.0;
    item.root_mut().fill(RED, 1.0);
    item
}

fn stroked(mut item: VItem, width: f32) -> VItem {
    item.fill.opacity = 0.0;
    item.root_mut().stroke(WHITE, width);
    item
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

fn curve_at(c: &[Vec3], t: f32) -> Vec3 {
    let c = [0, 1, 2, 3].map(|i| c[i].as_dvec3());
    let t = f64::from(t);
    let u = 1.0 - t;
    let p = c[0] * u.powi(3) + (c[1] * u + c[2] * t) * (3.0 * u * t) + c[3] * t.powi(3);
    p.as_vec3()
}

/// `item` with a stroke this wide and no fill, and the paint that it had.
fn with_width(item: &VItem, width: f32) -> VItem {
    let paint = item.stroke.paint.clone();
    let mut v = stroked(item.clone(), width);
    v.stroke.paint = paint;
    v
}

fn curve(points: [Vec3; 4]) -> VItem {
    let mut v = stroked(Line::new(LEFT, RIGHT).build(), 4.0);
    v.points = points.to_vec();
    v
}

/// What the ray of a pixel hits on the plane `z = 0` of the scene: the point and
/// its `w`, or `None` if it goes away from the plane. For a camera with
/// perspective.
fn on_floor(cam: &Camera, p: Vec2) -> Option<(DVec3, f64)> {
    let turn = |v: DVec3| {
        let [theta, phi, roll] = [cam.theta, cam.phi, cam.roll].map(f64::from);
        DMat3::from_rotation_z(theta)
            * (DMat3::from_rotation_x(phi) * (DMat3::from_rotation_z(roll) * v))
    };
    let height = f64::from(cam.height);
    let p = p.as_dvec2() * height / 8.0;
    let focus = cam.focus.as_dvec3();
    let away = height / 2.0 / (f64::from(cam.fov) / 2.0).tan();
    // from the eye, through where the pixel is in the plane of the focus
    let eye = focus + turn(DVec3::Z * away);
    let dir = focus + turn(p.extend(0.0)) - eye;
    let w = -eye.z / dir.z;
    (w > 0.0).then(|| (eye + dir * w, w))
}

/// What a triangle has at a point of the frame.
struct Sample {
    depth: f32,
    /// The parameter of the gradient, with the perspective that the GPU gives it.
    t: f32,
}

/// The triangles that cover `p`.
fn samples(m: &DrawList, p: Vec2) -> Vec<Sample> {
    let p = p.as_dvec2();
    let triangles = m.indices.chunks_exact(3).filter_map(|t| {
        let v = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize]);
        let at = v.map(|v| DVec2::new(v.pos[0].into(), v.pos[1].into()));
        let area = (at[1] - at[0]).perp_dot(at[2] - at[0]);
        let part = [(1, 2), (2, 0), (0, 1)].map(|(i, j)| (at[i] - p).perp_dot(at[j] - p) / area);
        if area == 0.0 || part.iter().any(|b| *b < 0.0) {
            return None;
        }
        let sum = |f: &dyn Fn(usize) -> f32| {
            let terms = part.iter().enumerate().map(|(i, b)| b * f64::from(f(i)));
            terms.sum::<f64>()
        };
        let over_w = |f: &dyn Fn(usize) -> f32| sum(&|i| f(i) / v[i].pos[3]);
        Some(Sample {
            depth: sum(&|i| v[i].pos[2]) as f32,
            t: (over_w(&|i| v[i].t) / over_w(&|_| 1.0)) as f32,
        })
    });
    triangles.collect()
}

fn covered(m: &DrawList, p: Vec2) -> bool {
    !samples(m, p).is_empty()
}

/// Points all over the view.
fn grid() -> impl Iterator<Item = Vec2> {
    let cells = (0..48 * 27).map(|i| Vec2::new((i % 48) as f32, (i / 48) as f32));
    // not on the axes, where outlines are
    cells.map(|c| ((c + 0.513) / Vec2::new(24.0, 13.5) - 1.0) * HALF)
}

#[test]
fn projected_curves_match_exact_points() {
    let mut random = Random(1);
    let in_view = |p: Vec2| p.abs().cmple(HALF).all();
    let (mut worst, mut most, mut seen, mut pieces) = (0.0_f32, 0, 0, 0);
    for _ in 0..500 {
        let item = curve([0; 4].map(|_| random.point(6.0)));
        let tilt = 85.0 * random.next();
        let cam = camera(180.0 * random.next(), tilt, 0.0, 40.0);
        let Some(projected) = lens(&cam).project_item(&item, &view()) else {
            continue;
        };
        let outline = projected.outline;
        most = most.max(outline.spans.len());
        pieces += outline.spans.len();
        for (piece, [from, to]) in outline.points.chunks_exact(4).zip(&outline.spans) {
            for i in 0..=50 {
                let t = i as f32 / 50.0;
                let got = curve_at(piece, t).truncate();
                let exact = cam.project(curve_at(&item.points, from + (to - from) * t));
                // the cut is where `project` stops, so an end may be just out
                let Some(exact) = exact.map(Vec3::truncate) else {
                    assert!(!in_view(got));
                    continue;
                };
                if in_view(got) || in_view(exact) {
                    seen += 1;
                    worst = worst.max(got.distance(exact) / PX);
                }
            }
        }
    }
    println!("{seen} points, worst error {worst} px, at most {most} pieces, {pieces} in all");
    assert!(seen > 20_000);
    assert!(worst < 0.25, "{worst} px");
    assert!(most <= 64, "{most} pieces");
}

#[test]
fn orthographic_is_never_split() {
    let mut random = Random(2);
    for _ in 0..100 {
        let item = curve([0; 4].map(|_| random.point(4.0)));
        let cam = camera(180.0 * random.next(), 85.0 * random.next(), 20.0, 0.0);
        let outline = project(&item, &cam).outline;
        assert_eq!(outline.points.len(), 4);
        for (got, p) in outline.points.iter().zip(&item.points) {
            let exact = cam.project(*p).unwrap();
            assert!((*got - exact).truncate().length() < 1e-5);
        }
    }
}

#[test]
fn a_straight_line_is_one_piece() {
    let item = curve([-6.0, -2.0, 2.0, 6.0].map(|y| Vec3::new(1.0, y, 0.0)));
    let outline = project(&item, &camera(20.0, 80.0, 0.0, 40.0)).outline;
    assert_eq!(outline.points.len(), 4);
}

/// The depth in the frame of the plane `z = 0`, from three of its points.
fn floor_depth(cam: &Camera) -> impl Fn(Vec2) -> f64 {
    let corners = [ORIGIN, RIGHT, UP].map(|p| cam.project(p).unwrap().as_dvec3());
    move |p| {
        let [a, b, c] = corners;
        let (u, v, p) = (b - a, c - a, p.as_dvec2() - a.truncate());
        let area = u.truncate().perp_dot(v.truncate());
        let (s, t) = (p.perp_dot(v.truncate()), u.truncate().perp_dot(p));
        a.z + (u.z * s + v.z * t) / area
    }
}

#[test]
fn depth_of_a_flat_item_is_exact() {
    let mut star = Annulus::new(1.0, 2.5).build();
    star.apply_fn(&|p| p * (1.0 + 0.3 * (p.y.atan2(p.x) * 5.0).sin()));
    for (phi, fov) in [(60.0, 40.0), (85.0, 40.0), (30.0, 100.0), (-70.0, 0.0)] {
        let cam = camera(25.0, phi, 10.0, fov);
        let want = floor_depth(&cam);
        let mut items = vec![filled(star.clone()), stroked(star.clone(), 4.0)];
        if phi.abs() < 80.0 {
            // the stroke goes far out of it, but its plane is not steep
            items.push(stroked(Circle::new(0.05).build(), 40.0));
        }
        for item in items {
            let m = mesh(&item, &cam);
            assert!(m.vertices.len() > 50);
            for v in &m.vertices {
                let want = want(Vec2::new(v.pos[0], v.pos[1])) as f32;
                let error = (v.pos[2] - want).abs() / want;
                assert!(error < 1e-4, "{phi}, {fov}: {v:?} instead of {want}");
            }
        }
    }
}

fn helix() -> VItem {
    let points = (0..=200).map(|i| {
        let a = i as f32 * 0.1;
        Vec3::new(2.0 * a.cos(), 2.0 * a.sin(), 0.15 * a - 1.5)
    });
    stroked(Polyline::new(points).build(), 6.0)
}

#[test]
fn helix_takes_the_depth_of_its_path() {
    let round = helix();
    let mut sharp = round.clone();
    sharp.stroke.join = Join::Miter;
    let mut colors = round.clone();
    colors.stroke.paint = Paint::per_point([RED, BLUE]);
    for cam in [
        camera(0.0, 0.0, 0.0, 0.0),
        camera(0.0, 0.0, 0.0, 40.0),
        camera(30.0, 70.0, 0.0, 40.0),
        camera(30.0, 70.0, 0.0, 0.0),
    ] {
        let path = round.points.chunks_exact(4).flat_map(|c| [c[0], c[3]]);
        let path: Vec<Vec3> = path.map(|p| cam.project(p).unwrap()).collect();
        for item in [&round, &sharp, &colors] {
            let m = mesh(item, &cam);
            for v in &m.vertices {
                // it comes from a corner that is as near as the stroke is wide
                let from = path.iter().filter(|p| {
                    let d = p.truncate().distance(Vec2::new(v.pos[0], v.pos[1]));
                    d < 1.5 * 3.5 * PX
                });
                let off = from.map(|p| (p.z - v.pos[2]).abs() / p.z);
                let off = off.fold(f32::INFINITY, f32::min);
                assert!(off < 1e-5, "{off}: {v:?}");
            }
            // from its axis the turns are one over another
            let depths = m.vertices.iter().map(|v| v.pos[2]);
            let (lo, hi) = depths.fold((1.0_f32, 0.0_f32), |(a, b), z| (a.min(z), b.max(z)));
            let ends = [cam.project(item.points[0]), cam.project(item.points[799])];
            let [a, b] = ends.map(|p| p.unwrap().z);
            assert!(lo <= a.min(b) + 1e-6 && hi >= a.max(b) - 1e-6);
        }
    }
}

/// Two subpaths of different depth: the end of the first is not the start of the
/// second.
#[test]
fn each_subpath_has_its_own_depth() {
    let mut item = curve([LEFT * 3.0, LEFT * 2.5, LEFT * 1.5, LEFT]);
    let other = [RIGHT, RIGHT * 1.5 + UP, RIGHT * 2.5 + UP, RIGHT * 3.0];
    item.points.extend(other.map(|p| p + OUT * 3.0));
    item.subpath_starts = vec![0, 4];
    item.stroke.width = 30.0;
    for (cap, join) in [(Cap::Round, Join::Round), (Cap::Butt, Join::Miter)] {
        (item.stroke.cap, item.stroke.join) = (cap, join);
        for fov in [0.0, 40.0] {
            let cam = camera(0.0, 0.0, 0.0, fov);
            let [far, near] = [LEFT, RIGHT + OUT * 3.0].map(|p| cam.project(p).unwrap().z);
            for v in mesh(&item, &cam).vertices {
                let want = if v.pos[0] < 0.0 { far } else { near };
                assert!((v.pos[2] - want).abs() < 1e-5 * want, "{v:?}, not {want}");
            }
        }
    }
}

/// Depth alone does not move the stroke.
#[test]
fn the_shadow_of_a_helix_is_the_same() {
    let cam = Camera::default();
    let item = helix();
    let mut shadow = item.clone();
    shadow.points.iter_mut().for_each(|p| p.z = 0.0);
    let [a, b] = [item, shadow].map(|v| mesh(&v, &cam));
    let flat = |m: &DrawList| -> Vec<[f32; 3]> {
        let vertices = m.vertices.iter();
        vertices.map(|v| [v.pos[0], v.pos[1], v.aa[0]]).collect()
    };
    assert_eq!(flat(&a), flat(&b));
    assert_eq!(a.indices, b.indices);
}

#[test]
fn edge_on_items_are_lines_or_nothing() {
    let square = Square::new(4.0).build();
    let reach = 5.5 * PX;
    for fov in [0.0, 40.0] {
        for cam in [camera(0.0, 90.0, 0.0, fov), camera(30.0, 90.0, 0.0, fov)] {
            assert!(mesh(&filled(square.clone()), &cam).indices.is_empty());
            for item in [square.clone(), Circle::new(2.0).build()] {
                let m = mesh(&stroked(item, 10.0), &cam);
                assert!(m.vertices.iter().all(|v| v.pos[1].abs() < reach * 1.5));
                for x in [-1.8, 0.0, 1.8] {
                    assert!(covered(&m, Vec2::new(x, 0.5 * reach)));
                }
            }
        }
        // almost: it does not get farther or nearer than it is
        for phi in [89.0, 89.9, 89.99, 89.9999, 90.0001, 91.0] {
            let cam = camera(20.0, phi, 0.0, fov);
            let depths = square.points.iter().map(|p| cam.project(*p).unwrap().z);
            let (lo, hi) = depths.fold((1.0_f32, 0.0_f32), |(a, b), z| (a.min(z), b.max(z)));
            for item in [filled(square.clone()), stroked(square.clone(), 10.0)] {
                for v in mesh(&item, &cam).vertices {
                    assert!(v.pos[2] >= lo - 1e-6 && v.pos[2] <= hi + 1e-6, "{v:?}");
                }
            }
        }
        // a line from one end is a dot, or nothing
        let mut line = stroked(Line::new(DOWN, UP).build(), 10.0);
        let cam = camera(0.0, 90.0, 0.0, fov);
        assert!(covered(&mesh(&line, &cam), Vec2::ZERO));
        line.stroke.cap = Cap::Butt;
        assert!(!covered(&mesh(&line, &cam), Vec2::ZERO));
    }
}

/// Cameras near the floor that have part of it behind.
fn low_cameras() -> [Camera; 4] {
    let mut cams = [
        camera(0.0, 80.0, 0.0, 60.0),
        camera(30.0, 85.0, 25.0, 60.0),
        camera(-100.0, 70.0, 170.0, 100.0),
        camera(10.0, 100.0, -5.0, 40.0),
    ];
    cams[0].focus = Vec3::new(0.4, 0.3, 0.5);
    cams[3].focus = Vec3::new(0.0, 0.0, -0.7);
    cams
}

/// Shapes on the floor, and whether a point is in them.
type Region = (VItem, fn(DVec3) -> bool);

fn floors() -> Vec<Region> {
    let square = |side: f32| Square::new(side).build();
    let join = |mut a: VItem, b: VItem, rule| {
        a.subpath_starts.push(a.points.len());
        a.points.extend(b.points);
        a.fill_rule(rule);
        a
    };
    let mut open = square(40.0);
    // without its last side
    open.points.truncate(12);
    let mut moved = square(40.0);
    moved.root_mut().shift(UR * 10.0);
    vec![
        (square(40.0), |p| p.x.abs().max(p.y.abs()) < 20.0),
        (open, |p| p.x.abs().max(p.y.abs()) < 20.0),
        (Circle::new(15.0).build(), |p| p.length() < 15.0),
        (join(square(40.0), square(6.0), FillRule::EvenOdd), |p| {
            (3.0..20.0).contains(&p.x.abs().max(p.y.abs()))
        }),
        (join(square(40.0), moved.clone(), FillRule::EvenOdd), |p| {
            let a = p.x.abs().max(p.y.abs()) < 20.0;
            let b = (p.x - 10.0).abs().max((p.y - 10.0).abs()) < 20.0;
            a != b
        }),
        (join(square(40.0), moved, FillRule::NonZero), |p| {
            let a = p.x.abs().max(p.y.abs()) < 20.0;
            let b = (p.x - 10.0).abs().max((p.y - 10.0).abs()) < 20.0;
            a || b
        }),
    ]
}

#[test]
fn crossing_the_near_plane() {
    for (c, cam) in low_cameras().iter().enumerate() {
        for (i, (item, inside)) in floors().into_iter().enumerate() {
            let paint = Paint::gradient(LEFT * 20.0, RIGHT * 20.0, [RED, BLUE]);
            let mut item = filled(item);
            item.fill.paint = paint;
            let m = mesh(&item, cam);
            let (mut full, mut empty) = (0, 0);
            for p in grid() {
                let hit = on_floor(cam, p).filter(|(_, w)| *w > 0.01);
                let want = hit.is_some_and(|(q, _)| inside(q));
                let samples = samples(&m, p);
                // a curve is not exact, and an edge may go through the point
                let near = [LEFT, RIGHT, UP, DOWN].iter().any(|d| {
                    let hit = on_floor(cam, p + d.truncate() * PX);
                    hit.is_some_and(|(q, w)| w > 0.01 && inside(q)) != want
                });
                if near {
                    continue;
                }
                assert_eq!(!samples.is_empty(), want, "camera {c}, item {i}, at {p}");
                let (true, Some((q, _))) = (want, hit) else {
                    empty += 1;
                    continue;
                };
                full += 1;
                let depth = cam.project(q.as_vec3()).unwrap().z;
                for s in samples {
                    assert!((s.depth - depth).abs() < 1e-5 + 1e-3 * depth, "at {p}");
                    let t = (q.x / 40.0 + 0.5) as f32;
                    assert!((s.t - t).abs() < 2e-3, "{c}, {i}: {} at {p}, not {t}", s.t);
                }
            }
            assert!(
                full > 0 && empty > 0,
                "camera {c}, item {i}: {full}, {empty}"
            );
        }
    }
}

#[test]
fn a_stroke_that_crosses_the_near_plane_is_cut() {
    for (c, cam) in low_cameras().iter().enumerate() {
        for (i, (item, _)) in floors().into_iter().enumerate() {
            let path = item.points.chunks_exact(4).flat_map(|c| {
                let points = (0..=4000).map(|i| curve_at(c, i as f32 / 4000.0));
                points.collect::<Vec<_>>()
            });
            let path: Vec<Vec2> = path
                .filter_map(|p| cam.project(p).map(Vec3::truncate))
                .filter(|p| p.abs().cmplt(HALF * 1.2).all())
                .collect();
            let m = mesh(&stroked(item, 6.0), cam);
            for p in path.iter().step_by(37) {
                assert!(covered(&m, *p), "camera {c}, item {i}: a gap at {p}");
            }
            for p in grid().step_by(7) {
                let gaps = path.iter().map(|q| p.distance(*q));
                if gaps.fold(f32::INFINITY, f32::min) > 0.1 {
                    assert!(!covered(&m, p), "camera {c}, item {i}: more at {p}");
                }
            }
        }
    }
}

/// The corner where a closed outline starts is still a corner if another part of
/// it is cut.
#[test]
fn a_cut_outline_keeps_its_corners() {
    let cam = camera(0.0, 60.0, 0.0, 60.0);
    let far = [LEFT * 2.0 + UP, RIGHT * 2.0 + UP];
    let near = [RIGHT * 2.0 + DOWN * 30.0, LEFT * 2.0 + DOWN * 30.0];
    for corners in [
        [far[0], far[1], near[0], near[1]],
        [near[0], near[1], far[0], far[1]],
    ] {
        let mut item = stroked(Polygon::new(corners.to_vec()).build(), 40.0);
        (item.stroke.join, item.stroke.cap) = (Join::Miter, Cap::Butt);
        let m = mesh(&item, &cam);
        for corner in far {
            let at = cam.project(corner).unwrap().truncate();
            let out = Vec2::new(at.x.signum(), 1.0) * 15.0 * PX;
            assert!(covered(&m, at + out), "{corner} of {corners:?}");
        }
    }
}

#[test]
fn behind_the_camera_draws_nothing() {
    // the camera is 11 units away
    let cam = camera(40.0, 30.0, 0.0, 40.0);
    let away = cam.rotation() * OUT;
    for distance in [11.0, 12.0, 1e3, 1e30] {
        let mut item = Square::new(3.0).fill(RED, 1.0).stroke(WHITE, 9.0).build();
        item.root_mut()
            .rotate_axis(cam.phi, RIGHT, ORIGIN)
            .rotate_about(cam.theta, ORIGIN);
        item.root_mut().shift(away * distance);
        assert!(mesh(&item, &cam).vertices.is_empty(), "{distance}");
    }
}

#[test]
fn fov_starts_without_a_jump() {
    let paint = Paint::gradient(DL * 2.0, UR * 2.0, [RED, BLUE]);
    let item = Circle::new(2.0)
        .fill(paint.clone(), 1.0)
        .stroke(paint, 30.0);
    let mut line = Line::new(LEFT * 3.0, RIGHT * 3.0).stroke(RED, 30.0).build();
    line.stroke.paint = Paint::gradient(DL, UR, [RED, BLUE]);
    let mut turn = stroked(helix(), 30.0);
    turn.points.truncate(240);
    let items = [item.build(), line, turn];
    for (theta, phi) in [(0.0, 0.0), (20.0, 50.0)] {
        for item in &items {
            let mut cams = [camera(theta, phi, 0.0, 0.0); 2];
            cams[1].fov = 1e-3;
            let [a, b] = cams.map(|cam| project(item, &cam).outline.points);
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b.iter()) {
                let moved = (a - b).truncate().length() / PX;
                assert!(moved < 0.5, "{moved} px");
            }
            // and the colors, also far from the path of the stroke
            let [a, b] = cams.map(|cam| mesh(item, &cam));
            let mut seen = 0;
            for p in (0..60 * 60).map(|i| Vec2::new((i % 60) as f32, (i / 60) as f32)) {
                let p = (p + 0.513) / 10.0 - 3.0;
                if let ([a], [b]) = (&samples(&a, p)[..], &samples(&b, p)[..]) {
                    seen += 1;
                    assert!((a.t - b.t).abs() < 2e-3, "{} to {}", a.t, b.t);
                }
            }
            assert!(seen > 10, "{theta}, {}: {seen}", item.points.len());
        }
    }
}

#[test]
fn any_camera_gives_numbers() {
    let mut shapes = vec![
        Circle::new(1.0).build(),
        Line::new(DL * 1e10, UR * 1e10).build(),
        Line::new(Vec3::splat(-f32::MAX), Vec3::splat(f32::MAX)).build(),
        Square::new(1e30).build(),
        helix(),
        curve([ORIGIN; 4]),
        curve([ORIGIN, UP * 1e20, RIGHT * 1e-20, OUT * 1e5]),
    ];
    let mut random = Random(3);
    shapes.extend((0..20).map(|_| curve([0; 4].map(|_| random.point(30.0)))));
    let paint = Paint::gradient(IN * 1e-3, UR * 1e30, [RED, BLUE]);
    for height in [f32::MIN_POSITIVE, 1e-20, 0.1, 8.0, 300.0, 1e20, f32::MAX] {
        for fov in [0.0, 1e-30, 1.0, PI.next_down()] {
            for (theta, phi) in [(0.0, 0.0), (0.0, PI / 2.0), (1.0, 1.5), (4.0, -2.0)] {
                let mut cam = Camera::default();
                (cam.theta, cam.phi, cam.fov, cam.height) = (theta, phi, fov, height);
                for shape in &shapes {
                    for join in [Join::Round, Join::Miter] {
                        let mut item = shape.clone();
                        item.root_mut()
                            .stroke(paint.clone(), 5.0)
                            .fill(paint.clone(), 1.0);
                        item.stroke.join = join;
                        let m = mesh(&item, &cam);
                        assert!(m.vertices.len() < 100_000, "{}", m.vertices.len());
                    }
                }
            }
        }
    }
}

#[test]
fn bad_subpaths_do_not_panic() {
    let cam = camera(0.0, 80.0, 0.0, 60.0);
    for starts in [vec![0, 100], vec![0, 6], vec![4, 0], vec![50], vec![]] {
        let mut item = Square::new(30.0).fill(RED, 1.0).build();
        item.subpath_starts = starts;
        assert!(mesh(&item, &cam).vertices.is_empty());
    }
}

/// What the ray of a pixel hits on the plane `z = 0` of the scene: the point, and
/// its distance to the focus towards the viewer. For any camera.
fn floor_hit(cam: &Camera, p: Vec2) -> Option<(DVec3, f64)> {
    let out = cam.rotation().as_dmat3() * DVec3::Z;
    let focus = cam.focus.as_dvec3();
    let hit = if cam.fov > 0.0 {
        on_floor(cam, p)?.0
    } else {
        let from = cam.unproject(p).as_dvec3();
        from - out * (from.z / out.z)
    };
    Some((hit, (hit - focus).dot(out)))
}

/// The depth of what is at `z` towards the viewer, for a camera of the usual
/// height: `(z + 1000) / (n + 1000) * w_n / w`.
fn depth_at(cam: &Camera, z: f64) -> f64 {
    let k = 2.0 * (f64::from(cam.fov) / 2.0).tan() / 8.0;
    let near = if k > 0.0 { (0.99 / k).min(1e3) } else { 1e3 };
    let depth = (z + 1e3) / (near + 1e3) * (1.0 - k * near) / (1.0 - k * z);
    depth.clamp(0.0, 1.0)
}

/// A floor that goes far beyond where depth ends. What is seen of it is all there
/// and has the depth that the camera gives it.
#[test]
fn depth_of_a_huge_item_is_exact_in_the_view() {
    let side = 2e4;
    let floor = filled(Square::new(side).build());
    let mut turned = floor.clone();
    turned
        .root_mut()
        .rotate_axis(1.3, RIGHT, ORIGIN)
        .rotate_about(0.4, ORIGIN);
    let front = camera(0.0, 0.0, 0.0, 0.0);
    let as_turned = camera(0.0, -1.3 / DEGREES, 0.0, 0.0);
    for (item, cam, same) in [
        (&floor, camera(0.0, 60.0, 0.0, 0.0), None),
        (&floor, camera(20.0, 60.0, 30.0, 40.0), None),
        (&floor, camera(0.0, 85.0, 0.0, 40.0), None),
        (&floor, camera(30.0, 89.0, 5.0, 2.0), None),
        (&floor, camera(0.0, 89.9, 0.0, 0.0), None),
        (&floor, camera(0.0, 60.0, 0.0, 0.1), None),
        // the default camera sees the same if the floor is what turns
        (&turned, front, Some(as_turned)),
    ] {
        let m = mesh(item, &cam);
        let mut seen = 0;
        for p in grid() {
            let as_floor = match &same {
                // the item was turned around the axis of the view too
                Some(cam) => floor_hit(cam, Vec2::from_angle(-0.4).rotate(p)),
                None => floor_hit(&cam, p),
            };
            let hit = as_floor.filter(|(q, _)| q.abs().max_element() < side as f64 / 2.0);
            let samples = samples(&m, p);
            let Some((_, z)) = hit else {
                assert!(samples.is_empty(), "{cam:?}: something at {p}");
                continue;
            };
            seen += 1;
            assert_eq!(samples.len(), 1, "{cam:?}, at {p}");
            let want = depth_at(&cam, z);
            let error = (f64::from(samples[0].depth) - want).abs();
            assert!(
                error < 1e-6 + 1e-4 * want,
                "{cam:?}: off by {error} at {p}, z = {z}"
            );
        }
        assert!(seen > 200, "{cam:?}: {seen}");
    }
}

/// The same for a line that goes away: it is not cut where depth ends.
#[test]
fn depth_of_a_huge_line_is_exact_in_the_view() {
    for (width, join) in [(6.0, Join::Round), (30.0, Join::Miter)] {
        let mut line = stroked(Line::new(DOWN * 1e4, UP * 1e4).build(), width);
        line.stroke.join = join;
        for cam in [
            camera(20.0, 60.0, 0.0, 0.0),
            camera(20.0, 60.0, 0.0, 40.0),
            camera(3.0, 88.0, 0.0, 40.0),
            camera(0.01, 89.9, 0.0, 0.0),
        ] {
            let m = mesh(&line, &cam);
            let mut seen = 0;
            for i in -4000..4000 {
                // more of them near the focus
                let y = 1e4 * (i as f32 / 4000.0 + 1e-5).powi(3);
                let Some(at) = cam.project(UP * y) else {
                    continue;
                };
                if at.truncate().abs().cmpge(HALF).any() {
                    continue;
                }
                seen += 1;
                let samples = samples(&m, at.truncate());
                assert!(!samples.is_empty(), "{cam:?}: nothing at y = {y}");
                for s in samples {
                    let error = (s.depth - at.z).abs();
                    assert!(
                        error < 1e-6 + 1e-4 * at.z,
                        "{cam:?}: off by {error} at y = {y}"
                    );
                }
            }
            assert!(seen > 50, "{seen}");
        }
    }
}

/// Where `p` is in a linear gradient: `0` at the start of it and `1` at the end.
fn place_in(paint: &Paint, p: Vec3) -> f32 {
    let Paint::Linear { from, to, .. } = paint else {
        panic!("it is not a linear gradient");
    };
    (p - *from).dot(*to - *from) / (*to - *from).length_squared()
}

/// Checks that the vertices that `item` has at its point `p` give the color of
/// that place.
fn check_place(item: &VItem, paint: &Paint, cam: &Camera, p: Vec3) {
    let samples = samples(&mesh(item, cam), cam.project(p).unwrap().truncate());
    assert!(!samples.is_empty(), "{cam:?}: nothing at {p}");
    let want = place_in(paint, p);
    for s in samples {
        let error = (s.t - want).abs();
        assert!(error < 1e-3, "{cam:?}: {} is not {want} at {p}", s.t);
    }
}

/// A line that goes `along * 3` from the origin to each side.
fn line_with(along: Vec3, paint: &Paint) -> VItem {
    let mut v = stroked(Line::new(-along * 3.0, along * 3.0).build(), 20.0);
    v.stroke.paint = paint.clone();
    v
}

/// Whether `cam` sees a line in this direction as a line and not as a point.
fn sees_from_the_side(cam: &Camera, along: Vec3) -> bool {
    cam.rotation().z_axis.cross(along.normalize()).length() > 0.3
}

fn cameras_around() -> Vec<Camera> {
    let mut cams = vec![Camera::default()];
    for fov in [0.0, 40.0] {
        for phi in [0.0, 30.0, 60.0, 80.0, 90.0] {
            cams.extend([0.0, 20.0, 70.0, 90.0].map(|theta| camera(theta, phi, 0.0, fov)));
        }
    }
    cams
}

#[test]
fn a_line_has_the_colors_of_its_points() {
    let tilted = UR * 0.7 + OUT * 0.3;
    for (along, to) in [
        (RIGHT, UR * 2.0),
        (UP, UR * 2.0),
        (RIGHT, UR * 2.0 + OUT),
        (RIGHT, OUT),
        (tilted, RIGHT * 2.0),
        (tilted, UR * 2.0 + OUT),
        (OUT, OUT * 2.0),
        (OUT, RIGHT * 2.0 + OUT),
    ] {
        let paint = Paint::gradient(-to, to, [RED, BLUE]);
        let item = line_with(along, &paint);
        for cam in cameras_around() {
            if sees_from_the_side(&cam, along) {
                for x in [-2.0, -1.0, 0.3, 1.0, 2.5] {
                    check_place(&item, &paint, &cam, along * x);
                }
            }
        }
    }
}

/// Nothing jumps when it is upright.
#[test]
fn the_colors_of_a_line_that_turns_do_not_jump() {
    let paint = Paint::gradient(DL * 2.0 + IN, UR * 2.0 + OUT, [RED, BLUE]);
    for cam in [camera(20.0, 60.0, 0.0, 0.0), camera(20.0, 60.0, 0.0, 40.0)] {
        for angle in [-0.1, -1e-3, -1e-4, -1e-5, 0.0, 1e-5, 1e-4, 1e-3, 0.1_f32] {
            let along = Vec3::new(angle.sin(), 0.0, angle.cos());
            let item = line_with(along, &paint);
            for x in [-2.0, 0.0, 1.0, 2.0] {
                check_place(&item, &paint, &cam, along * x);
            }
        }
    }
}

/// A line that points at the camera is a dot with all that its nearest end has.
#[test]
fn a_line_towards_the_camera_shows_its_nearest_end() {
    let linear = Paint::gradient(DL * 2.0 + IN, UR * 2.0 + OUT, [RED, BLUE]);
    let list = Paint::per_point([RED, GREEN, BLUE]);
    for fov in [0.0, 40.0] {
        let cam = camera(0.0, 0.0, 0.0, fov);
        for (paint, join) in [
            (&linear, Join::Round),
            (&linear, Join::Miter),
            (&list, Join::Round),
        ] {
            for (reach, angle) in [3.0, -3.0]
                .into_iter()
                .flat_map(|r| [0.0, 1e-5, 1e-4, 1e-3, 1e-2_f32].map(|a| (r, a)))
            {
                let along = Vec3::new(angle.sin(), 0.0, angle.cos()) * reach;
                let mut item = stroked(Line::new(-along, along).build(), 20.0);
                (item.stroke.paint, item.stroke.join) = (paint.clone(), join);
                // from the start of the line to its end
                let ends = [-along, along].map(|p| match paint {
                    Paint::Linear { .. } => place_in(paint, p),
                    _ => f32::from(p == along),
                });
                let seen = [-along, along].map(|p| cam.project(p).unwrap());
                let nearest = usize::from(reach > 0.0);
                let m = mesh(&item, &cam);
                assert!(!m.vertices.is_empty());
                for v in &m.vertices {
                    let end = if angle < 1e-3 {
                        nearest
                    } else {
                        // the round ends, out of the line
                        let [a, b] = seen.map(|p| p.x);
                        let x = v.pos[0];
                        match (x < a.min(b) - 1e-4, x > a.max(b) + 1e-4) {
                            (true, _) => usize::from(b < a),
                            (_, true) => usize::from(b > a),
                            _ => continue,
                        }
                    };
                    let error = (v.t - ends[end]).abs();
                    assert!(
                        error < 0.01,
                        "{fov}, {reach}, {angle}: {}, not {ends:?}",
                        v.t
                    );
                    let error = (v.pos[2] - seen[end].z).abs() / seen[end].z;
                    assert!(error < 1e-3, "{fov}, {reach}, {angle}: {v:?}");
                }
            }
        }
    }
}

/// A saddle, whose nearest plane is `z = 0`, with a gradient along the depth. The
/// color is that of the plane until the camera is very low, and it never jumps,
/// not even when the camera goes under the plane.
#[test]
fn a_bent_fill_keeps_its_gradient() {
    let mut item = filled(Circle::new(3.0).build());
    item.points
        .iter_mut()
        .for_each(|p| p.z = 0.1 * (p.x * p.x - p.y * p.y));
    item.fill.paint = Paint::gradient(DOWN * 3.0, UP * 3.0, [RED, BLUE]);
    for fov in [0.0, 40.0] {
        let mut before: [Option<f32>; 12] = [None; 12];
        for step in 0..=800 {
            let cam = camera(0.0, 70.0 + step as f32 * 0.05, 0.0, fov);
            let m = mesh(&item, &cam);
            let is_low = cam.phi.cos().abs() < 0.101;
            let out = cam.rotation() * OUT;
            let zs = item
                .points
                .iter()
                .map(|p| f64::from((*p - cam.focus).dot(out)));
            let (lo, hi) = zs.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
            let mut range = (1.0_f32, 0.0_f32);
            for v in &m.vertices {
                let hit = floor_hit(&cam, Vec2::new(v.pos[0], v.pos[1]));
                let Some((p, _)) = hit.filter(|(_, z)| (lo..hi).contains(z)) else {
                    continue;
                };
                let want = place_in(&item.fill.paint, p.as_vec3());
                let right = is_low || (v.t - want).abs() < 0.02;
                assert!(right, "{cam:?}: {} is not {want}", v.t);
                range = (range.0.min(v.t), range.1.max(v.t));
            }
            let whole = range.0 < 0.2 && range.1 > 0.8;
            assert!(is_low || whole, "{cam:?}: {range:?}");
            // Between two points of the rim, one at each side, which are the edges of
            // the sliver that is left when the camera is low. It changes a little when
            // the triangles do, because those that go out of the item are not exact.
            let across = |turn: f32| {
                let rim = |turn: f32| {
                    let along = turn * (item.points.len() / 4) as f32;
                    let curve = &item.points[4 * along as usize..];
                    cam.project(curve_at(curve, along.fract()))
                };
                let [a, b] = [turn, 1.0 - turn].map(|t| rim(t).unwrap().truncate());
                [0.25, 0.5, 0.75].map(|t| a.lerp(b, t))
            };
            let places = [0.12, 0.2, 0.26, 0.31].into_iter().flat_map(across);
            let now = places.map(|at| samples(&m, at).first().map(|s| s.t));
            let now: Vec<Option<f32>> = now.collect();
            let count = now.iter().flatten().count();
            // without perspective, and right from the side, only a line is left
            let is_line = fov == 0.0 && step == 400;
            assert!(count >= 7 || is_line, "{cam:?}: {count} places");
            // where nothing is seen counts what was seen last
            for (last, now) in before.iter_mut().zip(now) {
                let Some(now) = now else { continue };
                if let Some(last) = last.replace(now) {
                    assert!((last - now).abs() < 0.15, "{cam:?}: {last}, {now}");
                }
            }
        }
    }
}

/// A corner a little beyond where an outline is broken looks like any other.
#[test]
fn a_break_does_not_change_a_corner() {
    let cam = camera(0.0, 89.9, 0.0, 0.0);
    // where depth ends
    let limit = 1e3 / cam.phi.sin();
    let tip = |y: f32| {
        let corner = UP * y;
        let points = vec![LEFT * 3.0, corner, RIGHT * 3.0];
        let mut item = stroked(Polyline::new(points).build(), 20.0);
        (item.stroke.join, item.stroke.cap) = (Join::Miter, Cap::Butt);
        let top = mesh(&item, &cam)
            .vertices
            .iter()
            .fold(f32::MIN, |m, v| m.max(v.pos[1]));
        (top - cam.project(corner).unwrap().y) / PX
    };
    let want = tip(limit - 5.0);
    assert!(want > 11.0, "{want}");
    for i in -20..60 {
        let y = limit + i as f32 * 0.02;
        let got = tip(y);
        assert!(
            (got - want).abs() < 0.1,
            "{}: {got} px, not {want}",
            y - limit
        );
    }
}

/// `mesh` checks the numbers.
#[test]
fn a_figure_around_the_eye_gives_numbers() {
    let cam = camera(0.0, 0.0, 0.0, 40.0);
    let eye = OUT * (4.0 / (20.0 * DEGREES).tan());
    for item in [
        Square::new(4.0).build(),
        Line::new(LEFT, RIGHT).build(),
        Line::new(IN, OUT).build(),
    ] {
        for turn in [0.0, 0.7, PI / 2.0] {
            let mut item = stroked(item.clone(), 30.0);
            item.stroke.paint = Paint::gradient(LEFT, OUT, [RED, BLUE]);
            item.root_mut().fill(RED, 1.0);
            item.root_mut().rotate_axis(turn, RIGHT, ORIGIN).shift(eye);
            mesh(&item, &cam);
        }
    }
}

/// A line that spins about itself, with its gradient, is always the same.
#[test]
fn a_line_that_spins_keeps_its_colors() {
    for cam in cameras_around() {
        if !sees_from_the_side(&cam, RIGHT) {
            continue;
        }
        for angle in [0.0, 0.5, 1.2, PI / 2.0, 2.0, 3.0] {
            let paint = Paint::gradient(DL * 2.0, UR * 2.0, [RED, BLUE]);
            let mut item = line_with(RIGHT, &paint);
            item.root_mut().rotate_axis(angle, RIGHT, ORIGIN);
            for x in [-2.0, 0.3, 1.0] {
                // the gradient of before it turned
                check_place(&item, &paint, &cam, RIGHT * x);
            }
        }
    }
}

/// A line on a figure, both with the same paint, cannot be told from it. The ends
/// of the gradient are out of the plane.
#[test]
fn a_line_has_the_colors_of_what_it_is_on() {
    let paint = Paint::gradient(DL * 2.0 + IN, UR * 2.0 + OUT * 2.0, [RED, BLUE]);
    for tilt in [0.0, 0.4, 1.0] {
        let mut square = filled(Square::new(6.0).build());
        square.root_mut().rotate_axis(tilt, UR, ORIGIN);
        square.fill.paint = paint.clone();
        let mut along = Line::new(ORIGIN, Vec3::new(0.9, -0.3, 0.0)).build();
        along.root_mut().rotate_axis(tilt, UR, ORIGIN);
        let along = along.points[3];
        let line = line_with(along, &paint);
        for cam in cameras_around() {
            let mut out = Line::new(ORIGIN, OUT).build();
            out.root_mut().rotate_axis(tilt, UR, ORIGIN);
            let sine = cam.rotation().z_axis.dot(out.points[3].normalize()).abs();
            if sine < 0.1 || !sees_from_the_side(&cam, along) {
                continue;
            }
            for x in [-2.0, -0.5, 1.5, 2.5] {
                check_place(&square, &paint, &cam, along * x);
                check_place(&line, &paint, &cam, along * x);
            }
        }
    }
}

/// The outline of a floor so large that it goes up to the horizon, with one side
/// next to the focus. Depth and gradient are those of the floor all across it, up to
/// 50 units behind the focus, and nearly so farther away.
#[test]
fn the_outline_of_a_huge_floor_is_exact() {
    let mut floor = Square::new(2e4).build();
    floor.root_mut().shift(LEFT * (1e4 - 1.0));
    let paint = Paint::gradient(DOWN * 30.0 + LEFT, UP * 30.0 + RIGHT * 3.0, [RED, BLUE]);
    floor.stroke.paint = paint.clone();
    let mut bad = Vec::new();
    for width in [4.0, 30.0] {
        let item = with_width(&floor, width);
        for (phi, theta) in [60.0, 75.0, 80.0, 85.0]
            .into_iter()
            .flat_map(|phi| [(phi, 0.0), (phi, 45.0)])
        {
            let cam = camera(theta, phi, 0.0, 40.0);
            let m = mesh(&item, &cam);
            let k = 2.0 * (f64::from(cam.fov) / 2.0).tan() / 8.0;
            let factor = 0.01 / (0.99 / k + 1e3);
            let (mut seen, mut worst, mut far) = (0, [0.0_f64; 2], Vec::new());
            for i in -1000..1000 {
                let y = 2000.0 * ((i as f32 + 0.37) / 1000.0).powi(3);
                let ends = [y, y + 0.01].map(|y| cam.project(RIGHT + UP * y));
                let [Some(at), Some(next)] = ends.map(|p| p.map(Vec3::truncate)) else {
                    continue;
                };
                let across = (next - at).perp().normalize_or_zero() * width / 2.0 * PX;
                for side in [-0.95, -0.4, 0.0, 0.4, 0.95] {
                    let p = at + across * side;
                    let Some((hit, z)) = floor_hit(&cam, p).filter(|(_, z)| *z > -900.0) else {
                        continue;
                    };
                    if p.abs().cmpge(HALF).any() {
                        continue;
                    }
                    let samples = samples(&m, p);
                    assert!(
                        !samples.is_empty(),
                        "{width}, {phi}, {theta}: nothing at {p}"
                    );
                    for s in samples {
                        // the `z` that has this depth
                        let v = f64::from(s.depth) / factor;
                        let got = (v - 1e3) / (1.0 + k * v);
                        if z < -50.0 {
                            far.push(((got - z) / z).abs());
                            continue;
                        }
                        seen += 1;
                        let t = place_in(&paint, hit.as_vec3()).clamp(0.0, 1.0);
                        worst[0] = worst[0].max((got - z).abs());
                        worst[1] = worst[1].max(f64::from(s.t.clamp(0.0, 1.0) - t).abs());
                    }
                }
            }
            assert!(seen > 200);
            // next to the horizon the sides are past it, but only there
            if width < 5.0 && !far.is_empty() && phi < 82.0 {
                far.sort_by(f64::total_cmp);
                let most = far[far.len() * 9 / 10];
                assert!(most < 0.025, "{phi}, {theta}: {most} far away");
            }
            if worst[0] > 0.02 || worst[1] > 2e-3 {
                bad.push((width, phi, theta, worst));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// What is of a usual size is not cut to be seen in perspective.
#[test]
fn a_usual_outline_gets_no_more_points() {
    let mut item = stroked(Square::new(6.0).build(), 4.0);
    for join in [Join::Round, Join::Miter] {
        item.stroke.join = join;
        for (phi, fov) in [
            (0.0, 40.0),
            (60.0, 0.0),
            (60.0, 40.0),
            (75.0, 40.0),
            (80.0, 40.0),
        ] {
            let cam = camera(20.0, phi, 0.0, fov);
            let seen = project(&item, &cam);
            assert_eq!(seen.outline.points.len(), item.points.len(), "{phi}, {fov}");
        }
    }
}

/// A loop that is not flat, starts in the view and has a part behind the camera.
/// Its two ends meet, and there it goes on from the last curve to the first one.
#[test]
fn a_cut_loop_has_the_values_of_its_curves() {
    let mut item = stroked(Circle::new(12.0).build(), 8.0);
    item.points
        .iter_mut()
        .for_each(|p| p.z = 0.03 * (p.x * p.x - p.y * p.y) - 3.0);
    let (from, to) = (LEFT * 12.0, RIGHT * 12.0 + UP * 5.0);
    let gradient = Paint::gradient(from, to, [RED, BLUE]);
    let mut cam = camera(-80.0, 75.0, 0.0, 60.0);
    cam.focus = RIGHT * 4.0;
    let start = cam.project(item.points[0]).expect("it starts in front");
    assert!(start.truncate().abs().cmplt(HALF).all());
    let path = item.points.chunks_exact(4).flat_map(|c| {
        let points = (0..=2000).map(|i| curve_at(c, i as f32 / 2000.0));
        points.collect::<Vec<_>>()
    });
    let path: Vec<Vec3> = path.collect();
    assert!(path.iter().any(|p| cam.project(*p).is_none()));
    let along = to - from;
    let seen: Vec<(Vec2, f32, f32)> = path
        .iter()
        .filter_map(|p| {
            let at = cam.project(*p)?;
            let t = (*p - from).dot(along) / along.length_squared();
            Some((at.truncate(), at.z, t))
        })
        .collect();
    for paint in [gradient, WHITE.into()] {
        for join in [Join::Round, Join::Miter] {
            let mut item = item.clone();
            (item.stroke.paint, item.stroke.join) = (paint.clone(), join);
            let m = mesh(&item, &cam);
            let mut near = 0;
            for v in &m.vertices {
                let at = Vec2::new(v.pos[0], v.pos[1]);
                if at.abs().cmpge(HALF).any() {
                    continue;
                }
                near += 1;
                let from = seen.iter().filter(|(p, ..)| p.distance(at) < 6.0 * PX);
                let off = from.map(|(_, depth, t)| {
                    let t = if v.stops[1] > 0 { *t } else { v.t };
                    ((depth - v.pos[2]) / depth).abs().max((t - v.t).abs())
                });
                let off = off.fold(f32::INFINITY, f32::min);
                assert!(off < 5e-3, "{join:?}: {off} at {v:?}");
            }
            assert!(near > 20, "{near}");
        }
    }
}

/// Curves that pass next to the eye, at 1080 and 2160 px.
#[test]
fn pieces_go_where_they_are_needed() {
    let mut random = Random(7);
    let (mut most, mut bad, mut seen) = (0, Vec::new(), 0);
    for i in 0..6000 {
        let size = [6.0, 12.0, 20.0][i % 3];
        let mut points = [0; 4].map(|_| random.point(size));
        if size == 20.0 {
            points.iter_mut().for_each(|p| p.z = 0.0);
        }
        let item = curve(points);
        let fov = 50.0 + 10.0 * random.next();
        let mut cam = camera(180.0 * random.next(), 88.0 * random.next(), 0.0, fov);
        cam.focus.z = random.next();
        let height = 1080 * (1 + i as u32 % 2);
        let (view, px) = (
            View {
                width: height * 16 / 9,
                height,
            },
            8.0 / height as f32,
        );
        let Some(projected) = lens(&cam).project_item(&item, &view) else {
            continue;
        };
        let outline = projected.outline;
        most = most.max(outline.spans.len());
        let mut worst = 0.0_f32;
        for (piece, [from, to]) in outline.points.chunks_exact(4).zip(&outline.spans) {
            for i in 0..=20 {
                let t = i as f32 / 20.0;
                let got = curve_at(piece, t).truncate();
                let exact = cam.project(curve_at(&item.points, from + (to - from) * t));
                let Some(exact) = exact.map(Vec3::truncate) else {
                    continue;
                };
                if exact.abs().cmple(HALF).all() {
                    seen += 1;
                    worst = worst.max(got.distance(exact) / px);
                }
            }
        }
        if worst > 0.25 {
            bad.push((i, worst));
        }
    }
    println!("{seen} points, at most {most} pieces, off: {bad:?}");
    assert!(seen > 100_000 && most <= 64);
    assert!(bad.is_empty(), "{bad:?}");
}
