//! Solids, and the four ways to draw a surface.

use fernim_core::item::{Kind, MeshTopology};
use fernim_core::prelude::*;

#[track_caller]
fn topology(v: &VItem) -> &MeshTopology {
    let Kind::Mesh(topology) = &v.kind else {
        panic!("{:?} is not a mesh", v.kind);
    };
    topology
}

/// The volume inside a closed mesh, which is positive if its triangles look outwards.
fn volume(v: &VItem) -> f32 {
    let triangles = topology(v).triangles().iter();
    let part = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| v.points[i as usize]);
        a.dot(b.cross(c)) / 6.0
    };
    triangles.map(part).sum()
}

#[test]
fn solids_have_their_size_and_look_outwards() {
    let fine = (128, 64);
    let (nu, nv) = fine;
    for (solid, size, expected) in [
        (
            Torus(2.0, 0.5).resolution(nu, nv).build(),
            Vec3::new(5.0, 5.0, 1.0),
            2.0 * PI * PI * 2.0 * 0.25,
        ),
        (
            Cylinder(1.5, 2.0).resolution(nu, nv).build(),
            Vec3::new(3.0, 3.0, 2.0),
            PI * 2.25 * 2.0,
        ),
        (
            Cone(1.5, 2.0).resolution(nu, nv).build(),
            Vec3::new(3.0, 3.0, 2.0),
            PI * 2.25 * 2.0 / 3.0,
        ),
        (Cube(2.0).build(), Vec3::splat(2.0), 8.0),
    ] {
        let (low, high) = solid.bounding_box().unwrap();
        assert!((high - low - size).length() < 1e-3, "{low} {high}");
        assert!((high + low).length() < 1e-3, "{low} {high}");
        let found = volume(&solid);
        assert!((found / expected - 1.0).abs() < 0.01, "{found} {expected}");
    }
}

#[test]
fn few_rows_leave_a_solid_open() {
    // the sides alone: all the rows are at the radius
    let far = |v: &VItem| {
        let far = v.points.iter().map(|p| p.truncate().length());
        far.fold(f32::INFINITY, f32::min)
    };
    let tube = Cylinder(1.0, 2.0).resolution(16, 4).build();
    assert!((far(&tube) - 1.0).abs() < 1e-5);
    let can = Cylinder(1.0, 2.0).resolution(16, 5).build();
    assert!(far(&can) < 1e-5);
    // at least a cell, without a division by zero
    for v in [
        Torus(1.0, 0.2).resolution(0, 0).build(),
        Cylinder(1.0, 2.0).resolution(0, 0).build(),
        Cone(1.0, 2.0).resolution(1, 1).build(),
        Cone(1.0, 2.0).resolution(3, 2).build(),
    ] {
        assert!(v.points.iter().all(|p| p.is_finite()));
    }
}

#[test]
fn a_chessboard_has_a_color_for_each_cell() {
    let sheet = |u: f32, v: f32| Vec3::new(u, v, 0.0);
    let plain = Surface(sheet).resolution(3, 2).build();
    let board = Surface(sheet).resolution(3, 2).fill(GREEN, 0.5);
    let board = board.checkerboard([RED, BLUE]).build();
    assert_eq!(board.points.len(), 2 * plain.points.len());
    assert_eq!(board.fill.opacity, 0.5);
    let Paint::PerPoint(colors) = &board.fill.paint else {
        panic!("{:?}", board.fill.paint);
    };
    let triangles = topology(&board).triangles();
    assert_eq!(triangles.len(), 2 * 6);
    for (cell, pair) in triangles.chunks(2).enumerate() {
        let (i, j) = (cell % 3, cell / 3);
        let expected = [RED, BLUE][(i + j) % 2];
        for vertex in pair.iter().flatten() {
            assert_eq!(colors[*vertex as usize], expected, "cell {i}, {j}");
        }
        // in the same place as that of a single color
        let place = |v: &VItem, t: usize| topology(v).triangles()[t].map(|i| v.points[i as usize]);
        assert_eq!(place(&board, 2 * cell), place(&plain, 2 * cell));
    }
}

#[test]
fn chessboards_turn_into_each_other() {
    let mut sc = Scene::new(SceneConfig::default());
    let colors = [BLUE_D, BLUE_E];
    let solid = sc.add(Torus(1.0, 0.3).resolution(16, 8).checkerboard(colors));
    let can = Cylinder(1.0, 2.0).resolution(16, 8).checkerboard(colors);
    let (from, to) = (sc.get(solid).clone(), can.build());
    sc.play(Transform::new(solid, to.clone()).rate(linear));
    let timeline = sc.finish();
    let middle = timeline.eval_item(solid, 0.5).unwrap();
    // it moves point by point, it does not fade
    let halfway = from.points[9].midpoint(to.points[9]);
    assert!((middle.points[9] - halfway).length() < 1e-5);
    assert_eq!(middle.fill.opacity, 1.0);
}

#[test]
fn a_wireframe_has_a_line_for_each_row_and_column() {
    let net = Torus(2.0, 0.5).resolution(12, 6).fill(RED, 0.5);
    let net = net.surface().wireframe();
    assert_eq!(net.subpath_ranges().len(), 7 + 13);
    assert!(net.has_stroke() && !net.has_fill());

    // cut where it is not finite: the column of the middle is not there, and each row is in two
    let hole = |u: f32, v: f32| Vec3::new(u, v, if u == 0.5 { f32::NAN } else { 0.0 });
    let net = Surface(hole).resolution(4, 2).wireframe();
    assert!(net.points.iter().all(|p| p.is_finite()));
    assert_eq!(net.subpath_ranges().len(), 3 * 2 + 4);
}

#[test]
fn a_surface_as_dots_has_its_corners() {
    let cone = || Cone(1.0, 2.0).resolution(10, 6).fill(YELLOW, 0.8);
    let dots = cone().surface().dots();
    assert_eq!(dots.points, cone().build().points);
    assert_eq!(dots.fill, Fill::new(YELLOW, 0.8));
    assert!(matches!(dots.kind, Kind::Dots { .. }));
}

#[test]
fn a_sphere_is_also_a_surface() {
    let ball = || Sphere(1.5).resolution(12, 8).fill(RED, 0.5);
    assert_eq!(ball().surface().build(), ball().build());
}

#[test]
fn a_solid_knows_that_it_has_an_inside() {
    let closes = |v: VItem| match &v.kind {
        Kind::Mesh(topology) => topology.closes(),
        _ => panic!("it is not a mesh"),
    };
    let closed: [VItem; 9] = [
        Sphere(1.0).into(),
        Sphere(1.0).checkerboard([RED, BLUE]).into(),
        Torus(2.0, 0.5).into(),
        Cylinder(1.0, 2.0).into(),
        Cone(1.0, 2.0).into(),
        Cube(1.0).into(),
        Line3D(LEFT, RIGHT).into(),
        Arrow3D(LEFT, RIGHT).into(),
        Dot3D(UP).into(),
    ];
    assert!(closed.into_iter().all(closes));
    let tube = |u: f32, v: f32| Vec3::new((TAU * u).cos(), (TAU * u).sin(), v);
    let open: [VItem; 3] = [
        Surface(|u, v| Vec3::new(u, v, 0.0)).into(),
        Surface(tube).into(),
        Cylinder(1.0, 2.0).resolution(12, 4).into(),
    ];
    assert!(!open.into_iter().any(closes));
}

/// Where the edge of the top meets the line where the sides close, each has its own light.
#[test]
fn sharp_edges_stay_sharp_where_it_closes() {
    for (solid, edges) in [(Cylinder(1.0, 2.0).build(), 2), (Cone(1.0, 2.0).build(), 1)] {
        let Kind::Mesh(topology) = &solid.kind else {
            panic!("it is not a mesh")
        };
        let at = |i: &u32| solid.points[*i as usize];
        let on_edge = |place: &&Vec<u32>| (at(&place[0]).truncate() - Vec2::X).length() < 1e-5;
        let mut heights: Vec<f32> = (topology.joined().iter())
            .filter(on_edge)
            .map(|place| at(&place[0]).z)
            .collect();
        heights.sort_by(f32::total_cmp);
        let twice = heights.windows(2).filter(|z| z[0] == z[1]).count();
        assert_eq!(twice, edges, "{heights:?}");
        assert!(topology.closes());
    }
}
