//! Surfaces: triangle meshes made from a function, and what the scene does with them.

use fernim_core::item::{Kind, MeshTopology, RenderList, align_vitems};
use fernim_core::prelude::*;
use std::sync::Arc as Shared;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn topology(v: &VItem) -> &Shared<MeshTopology> {
    let Kind::Mesh(topology) = &v.kind else {
        panic!("{:?} is not a mesh", v.kind);
    };
    topology
}

/// A flat sheet of 2 by 1 units.
fn sheet(nu: usize, nv: usize) -> VItem {
    Surface::new(|u, v| Vec3::new(2.0 * u - 1.0, v, 0.0))
        .resolution(nu, nv)
        .build()
}

fn near(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

#[test]
fn a_surface_goes_over_its_ranges() {
    let v = Surface::new(|u, v| Vec3::new(u, v, u * v))
        .u_range(-2.0..=3.0)
        .v_range(1.0..=0.1)
        .resolution(5, 3)
        .fill(RED, 0.5)
        .build();
    assert_eq!(v.points.len(), 6 * 4);
    // `u` goes first, and the ends are exact
    assert_eq!(v.points[0], Vec3::new(-2.0, 1.0, -2.0));
    near(v.points[1], Vec3::new(-1.0, 1.0, -1.0));
    assert_eq!(v.points[5], Vec3::new(3.0, 1.0, 3.0));
    assert_eq!(v.points[23], Vec3::new(3.0, 0.1, 3.0 * 0.1));
    assert_eq!(v.fill, Fill::new(RED, 0.5));
    assert!(v.has_fill() && !v.has_stroke());
    let mesh = topology(&v);
    assert_eq!((mesh.vertices(), mesh.triangles().len()), (24, 30));
    // the first cell
    assert_eq!(mesh.triangles()[..2], [[0, 1, 7], [0, 7, 6]]);

    let v = VItem::from(Surface::new(|u, v| Vec3::new(u, v, 0.0)));
    assert_eq!(v.points.len(), 33 * 33);
    assert_eq!(v.bounding_box(), Some((ORIGIN, UP + RIGHT)));
    assert!(v.has_fill());
    // at least a cell
    assert_eq!(sheet(0, 0).points, sheet(1, 1).points);
    assert_eq!(topology(&sheet(0, 1)).triangles().len(), 2);
}

#[test]
fn a_sphere_looks_outwards() {
    let v = Sphere::new(1.5).resolution(12, 8).build();
    for p in &v.points {
        assert!((p.length() - 1.5).abs() < 1e-5);
    }
    near(v.center(), ORIGIN);
    let mut area = 0.0;
    for t in topology(&v).triangles() {
        let [a, b, c] = t.map(|i| v.points[i as usize]);
        let normal = (b - a).cross(c - a);
        area += normal.length() / 2.0;
        assert!(normal.dot(a + b + c) > -1e-6);
    }
    assert!((area / (4.0 * PI * 1.5 * 1.5) - 1.0).abs() < 0.06, "{area}");
}

#[test]
fn bad_topology_is_an_error() {
    let error = MeshTopology::new(3, vec![[0, 1, 2], [0, 3, 1]]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "triangle 1 has the vertex 3, but there are only 3"
    );
    let _: &dyn std::error::Error = &error;
    assert!(MeshTopology::new(0, vec![[0, 0, 0]]).is_err());
    assert!(MeshTopology::new(0, vec![]).is_ok());
    let good = MeshTopology::new(3, vec![[0, 1, 2]]).unwrap();
    // alone, or in an `Arc` that others may share
    let shared = Shared::new(good.clone());
    let v = VItem::mesh(vec![ORIGIN, RIGHT, UP], good);
    assert_eq!(v, VItem::mesh(vec![ORIGIN, RIGHT, UP], shared));
    assert!(v.has_fill() && !v.has_stroke());
    assert_eq!(v.center(), (RIGHT + UP) / 2.0);
}

#[test]
fn a_mesh_has_no_outline() {
    let mut v = sheet(2, 2);
    v.root_mut().stroke(RED, 5.0).backdrop(BLACK, 8.0);
    assert!(!v.has_stroke());
    let mut out = RenderList::default();
    out.push(&v);
    assert_eq!(out.items().len(), 1);
    assert!(v.curves().is_empty());
}

#[test]
fn create_reveals_by_rows() {
    let mut sc = scene();
    let v = sheet(4, 6);
    let h = sc.add_hidden(v.clone());
    sc.play(Create::new(h).rate(linear));
    sc.play(Uncreate::new(h).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let all = topology(&v).triangles();
    for (t, rows) in [(0.0, 0), (0.5, 3), (1.0, 6), (1.5, 3)] {
        let now = tl.eval_item(h, t).unwrap();
        assert_eq!(topology(&now).triangles(), &all[..rows * 8], "at {t}");
        assert_eq!((&now.points, &now.fill), (&v.points, &v.fill));
    }
    // also within a row
    let now = tl.eval_item(h, 0.3).unwrap();
    assert_eq!(topology(&now).triangles().len(), 14);
    assert_eq!(tl.eval_item(h, 1.0).unwrap(), v);
    assert!(tl.eval_item(h, 2.0).is_none());
}

#[test]
fn write_fades_a_surface_in() {
    for border in [true, false] {
        let mut sc = scene();
        let h = sc.add_hidden(sheet(2, 2));
        if border {
            sc.play(DrawBorderThenFill::new(h).rate(linear));
        } else {
            sc.play(Write::new(h).rate(linear));
        }
        let tl = sc.finish();
        let now = tl.eval_item(h, 0.25).unwrap();
        assert_eq!((now.fill.opacity, &now.kind), (0.25, &sheet(2, 2).kind));
        assert_eq!(tl.eval_item(h, 1.0).unwrap(), sheet(2, 2));
    }
}

#[test]
fn sphere_to_sphere_moves_and_other_resolution_crossfades() {
    let ball = |r: f32, n: usize| Sphere::new(r).resolution(n, 8);
    let mut sc = scene();
    let a = sc.add(ball(1.0, 16));
    let b = sc.add_hidden(ball(2.0, 16));
    let c = sc.add_hidden(ball(3.0, 20));
    sc.play(Transform::new(a, b).rate(linear));
    sc.play(Transform::new(a, c).rate(linear));
    let tl = sc.finish();
    let half = tl.eval_item(a, 0.5).unwrap();
    assert!(half.children.is_empty());
    for (p, q) in half.points.iter().zip(&ball(1.5, 16).build().points) {
        near(*p, *q);
    }
    let half = tl.eval_item(a, 1.5).unwrap();
    assert_eq!((half.points.len(), half.children.len()), (0, 2));
    let opacity = half.children.iter().map(|v| v.fill.opacity);
    assert_eq!(opacity.collect::<Vec<_>>(), [0.5, 0.5]);
    assert_eq!(tl.eval_item(a, 2.0).unwrap(), ball(3.0, 20).build());
}

/// What is joined in one of them is not in the other, but the triangles are the same.
#[test]
fn a_sheet_rolls_into_a_sphere() {
    let mut flat = sheet(16, 8);
    flat.root_mut().fill(RED, 1.0);
    let ball = Sphere::new(1.0).resolution(16, 8).build();
    assert_ne!(flat.kind, ball.kind);
    for (a, b) in [(&flat, &ball), (&ball, &flat)] {
        let (from, to) = align_vitems(a, b);
        assert_eq!((&from, &to), (a, b));
        assert_eq!(&from.interpolate(&to, 0.0), a);
        assert_eq!(&from.interpolate(&to, 1.0), b);
        let half = from.interpolate(&to, 0.5);
        near(half.points[40], (a.points[40] + b.points[40]) / 2.0);
        // the seam is joined all the way
        assert_eq!(half.kind, ball.kind);
    }
}

#[test]
fn circle_to_sphere() {
    let mut sc = scene();
    let a = sc.add(Circle::new(1.0).fill(RED, 1.0));
    let b = sc.add_hidden(Sphere::new(2.0));
    sc.play(ReplacementTransform::new(a, b).rate(linear));
    sc.wait(1.0);
    let tl = sc.finish();
    let half = tl.eval_item(a, 0.5).unwrap();
    let [circle, ball] = &half.children[..] else {
        panic!("{} children", half.children.len());
    };
    assert_eq!((&circle.kind, circle.fill.opacity), (&Kind::Curves, 0.5));
    assert_eq!(
        (topology(ball).vertices(), ball.fill.opacity),
        (65 * 33, 0.5)
    );
    assert!(tl.eval_item(a, 1.5).is_none());
    assert_eq!(tl.eval_item(b, 1.5).unwrap(), Sphere::new(2.0).build());
}

#[test]
fn a_surface_attached_to_axes_follows_them() {
    let mut sc = scene();
    let axes = sc.add(
        Axes::new()
            .x_range(-2.0..=2.0, 1.0)
            .y_range(-2.0..=2.0, 1.0),
    );
    let place = sc.get(axes).coord_map();
    let bowl = Surface::new(move |u, v| place.c2p(Vec3::new(u, v, 0.0)) + OUT * (u * u + v * v))
        .u_range(-1.0..=1.0)
        .v_range(-1.0..=1.0)
        .resolution(4, 4);
    let bowl = sc.add(bowl.attach(axes));
    let ball = sc.add(Sphere::new(0.3).resolution(8, 4).pin(axes.at(1.0, 2.0)));
    sc.play(axes.anim().shift(LEFT).scale(0.5));
    sc.play(axes.anim().x_range(-4.0..=4.0, 1.0));
    let (axes, bowl, ball) = (sc.get(axes), sc.get(bowl), sc.get(ball));
    for (i, u) in [-1.0, -0.5, 0.0, 0.5, 1.0].into_iter().enumerate() {
        near(bowl.points[i].with_z(0.0), axes.c2p(u, -1.0));
        near(bowl.points[20 + i].with_z(0.0), axes.c2p(u, 1.0));
    }
    near(ball.center(), axes.c2p(1.0, 2.0));
    assert!((ball.width() - 0.6).abs() < 1e-4);
}

#[test]
fn holes_where_not_finite() {
    let v = Surface::new(|u, v| Vec3::new(u, v, 0.5 / u))
        .u_range(0.0..=1.0)
        .resolution(2, 2)
        .build();
    assert!(v.points[0].z.is_infinite());
    // the rest is where it is
    let (lo, hi) = v.bounding_box().unwrap();
    assert_eq!((lo, hi), (Vec3::new(0.5, 0.0, 0.5), Vec3::ONE));
    let mut moved = v.clone();
    moved.root_mut().move_to(ORIGIN);
    near(moved.points[8], Vec3::new(0.25, 0.5, -0.25));
    let nothing = Surface::new(|_, _| Vec3::splat(f32::NAN)).build();
    assert_eq!(nothing.bounding_box(), None);

    let mut sc = scene();
    let h = sc.add(v);
    let cam = sc.camera();
    sc.play(cam.anim().frame(h, 0.5));
    assert!(sc.get(cam).focus.is_finite());
    near(sc.get(cam).focus, Vec3::new(0.75, 0.5, 0.75));
    let c = sc.add_hidden(Circle::new(1.0));
    sc.play(Transform::new(h, c));
    let now = sc.finish().eval_item(h, 1.5).unwrap();
    assert!(now.children[1].points.iter().all(|p| p.is_finite()));
}

#[test]
fn colors_go_with_their_vertices() {
    let mut a = sheet(2, 1);
    a.fill.paint = Paint::per_point([RED, GREEN]);
    let mut b = a.clone();
    b.fill.paint = Paint::per_point([WHITE, WHITE, BLACK, WHITE]);
    // the last one is that of all the rest
    let half = a.interpolate(&b, 0.5);
    let want = [(RED, WHITE), (GREEN, WHITE), (GREEN, BLACK), (GREEN, WHITE)];
    let want = want.map(|(a, b)| a.lerp(b, 0.5));
    assert_eq!(half.fill.paint, Paint::per_point(want));
    a.fill.paint = Paint::per_point([TRANSPARENT, RED]);
    assert!(a.has_fill());
}

#[test]
fn the_light_is_in_the_frames() {
    let frame = |config: SceneConfig| Scene::new(config).finish().frame_at(0.0).unwrap();
    let light = frame(SceneConfig::default()).light;
    assert_eq!((light.ambient, light.directional), (0.35, 0.65));
    assert_eq!(light, Light::default());
    let config = SceneConfig {
        light: Light::new(1.0, 0.0),
        ..SceneConfig::default()
    };
    assert_eq!(frame(config).light, Light::new(1.0, 0.0));
}

/// The compiler warns about each of these lines, and about an expected warning that does
/// not come.
#[test]
fn what_is_built_and_not_used_warns() {
    let pixels = Pixels::from_rgba(1, 1, vec![255; 4]).unwrap();
    #[expect(unused_must_use)]
    Surface::new(|u, v| Vec3::new(u, v, 0.0)).resolution(1, 1);
    #[expect(unused_must_use)]
    Sphere::new(1.0).resolution(3, 2);
    #[expect(unused_must_use)]
    Dots::new([ORIGIN]).radius(3.0);
    #[expect(unused_must_use)]
    ImageItem::from_pixels(pixels).width(2.0);
    let sc = scene();
    let cam = sc.camera();
    #[expect(unused_must_use)]
    cam.anim().zoom(2.0);
    assert_eq!(*sc.get(cam), Camera::default());
}

#[test]
#[should_panic(expected = "fernim: ")]
fn too_many_vertices() {
    let _ = sheet(usize::MAX, 70_000);
}

#[test]
fn a_hole_is_only_in_the_surface_that_has_it() {
    let whole = |z: f32| Surface::new(move |u, v| Vec3::new(u, v, z)).resolution(4, 4);
    let hole = |x: f32| {
        let f = move |u: f32, v: f32| {
            let there = u == 0.5 && v == 0.5;
            if there {
                Vec3::splat(x)
            } else {
                Vec3::new(u, v, 1.0)
            }
        };
        Surface::new(f).resolution(4, 4).build()
    };
    let finite = |v: &VItem| v.points.iter().filter(|p| p.is_finite()).count();
    for x in [f32::NAN, f32::INFINITY] {
        let (a, b) = (whole(0.0).build(), hole(x));
        for (from, to, ends) in [(&a, &b, [25, 24]), (&b, &a, [24, 25])] {
            let at = |t| finite(&from.interpolate(to, t));
            assert_eq!([at(0.0), at(1.0)], ends);
            assert_eq!([at(0.01), at(0.5), at(0.99)], [24; 3]);
        }
    }
}
