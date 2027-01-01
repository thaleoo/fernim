//! `DoubleArrow`, `CurvedArrow`, `Star` and the polyhedra.

use fernim_core::prelude::*;

/// How long a tip is if nothing is said.
const ARROW_TIP_LENGTH: f32 = 0.35;

/// Where the tip `i` of an arrow ends.
fn apex(arrow: &VItem, i: usize) -> Vec3 {
    arrow.children[i].points[0]
}

#[test]
fn a_tip_at_each_end() {
    let arrow = DoubleArrow(LEFT * 2.0, UP).build();
    assert_eq!(arrow.children.len(), 3);
    assert_eq!((apex(&arrow, 1), apex(&arrow, 2)), (UP, LEFT * 2.0));
    // the shaft goes from tip to tip
    let shaft = &arrow.children[0].points;
    assert!((shaft[0].distance(LEFT * 2.0) - ARROW_TIP_LENGTH).abs() < 1e-5);
    assert!((shaft[3].distance(UP) - ARROW_TIP_LENGTH).abs() < 1e-5);
}

#[test]
fn a_short_one_has_small_tips() {
    let arrow = DoubleArrow(ORIGIN, RIGHT * 0.3).build();
    assert!((arrow.width() - 0.3).abs() < 0.02, "{}", arrow.width());
    assert!(DoubleArrow(UP, UP).build().children.is_empty());
    assert!(CurvedArrow(UP, UP, 1.0).build().children.is_empty());
}

#[test]
fn a_curved_one_ends_where_it_says() {
    for angle in [-6.0, -PI, -1.0, -0.01, 0.0, 0.3, PI / 2.0, PI, 5.0] {
        for double in [false, true] {
            let (a, b) = (Vec3::new(-1.0, 0.5, 0.0), Vec3::new(2.0, 1.0, 0.0));
            let arrow = CurvedArrow(a, b, angle);
            let arrow = if double { arrow.double() } else { arrow }.build();
            assert!((apex(&arrow, 1) - b).length() < 1e-4, "{angle}");
            let shaft = &arrow.children[0].points;
            let start = if double { apex(&arrow, 2) } else { shaft[0] };
            assert!((start - a).length() < 1e-4, "{angle}: {start}");
            // the shaft ends in the middle of the base of the tip
            let base = (arrow.children[1].points[4] + arrow.children[1].points[8]) / 2.0;
            assert!((base - shaft[shaft.len() - 1]).length() < 1e-4, "{angle}");
            assert!(
                (base.distance(b) - ARROW_TIP_LENGTH).abs() < 1e-4,
                "{angle}"
            );
            // as the arc between both points
            if angle != 0.0 {
                let arc = ArcBetweenPoints(a, b, angle).build();
                let near = |p: Vec3| {
                    let on = (0..=20_000).map(|i| arc.point_from_proportion(i as f32 / 20_000.0));
                    on.map(|q| q.distance(p)).fold(f32::MAX, f32::min)
                };
                let far = shaft
                    .iter()
                    .step_by(4)
                    .map(|p| near(*p))
                    .fold(0.0, f32::max);
                assert!(far < 5e-3, "{angle}: {far}");
            }
        }
    }
}

#[test]
#[should_panic(expected = "|angle| < TAU")]
fn less_than_a_turn() {
    let _ = CurvedArrow(LEFT, RIGHT, 7.0);
}

#[test]
fn stars() {
    let star = Star(5, 1.0).build();
    // the sides are in line with each other
    let at = |i: usize| star.points[4 * (i % 10)];
    let line = (at(1) - at(0))
        .normalize()
        .cross((at(4) - at(3)).normalize());
    assert!(line.length() < 1e-4, "{line}");
    for n in 2..12 {
        let star = Star(n, 2.0).build();
        let radii: Vec<f32> = star.points.iter().step_by(4).map(|p| p.length()).collect();
        assert!(
            radii.chunks(2).all(|r| r[0] > r[1] && r[1] > 0.0),
            "{n}: {radii:?}"
        );
    }
    let sharp = Star(4, 2.0).inner_radius(0.2).start_angle(0.0).build();
    assert!((sharp.right().x - 2.0).abs() < 1e-5);
}

/// The volume inside of a mesh, positive if its triangles look outwards.
fn volume(v: &VItem) -> f32 {
    let fernim_core::item::Kind::Mesh(mesh) = &v.kind else {
        panic!("it is not a mesh");
    };
    let of = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| v.points[i as usize]);
        a.dot(b.cross(c)) / 6.0
    };
    assert!(mesh.closes());
    mesh.triangles().iter().map(of).sum()
}

#[test]
fn the_regular_solids() {
    let phi = 1.618_034f32;
    let known = [
        (Tetrahedron(2.0), 4, 4, 6, 1.0 / (6.0 * 2f32.sqrt())),
        (Octahedron(2.0), 6, 8, 12, 2f32.sqrt() / 3.0),
        (
            Dodecahedron(2.0),
            20,
            12,
            30,
            (15.0 + 7.0 * 5f32.sqrt()) / 4.0,
        ),
        (Icosahedron(2.0), 12, 20, 30, 5.0 * phi * phi / 6.0),
    ];
    for (solid, vertices, faces, edges, size) in known {
        assert_eq!(
            (solid.vertices().len(), solid.faces().len()),
            (vertices, faces)
        );
        let all = solid.edges();
        assert_eq!(all.len(), edges);
        assert!(all.iter().all(|(a, b)| (a.distance(*b) - 2.0).abs() < 1e-4));
        let is = volume(&solid.build());
        assert!(
            (is - size * 8.0).abs() < 1e-3 * is,
            "{is} and {}",
            size * 8.0
        );
    }
}

#[test]
fn faces_look_outwards_whatever_their_order() {
    let base = [
        (1.0, 1.0, 5.0),
        (-1.0, 1.0, 5.0),
        (-1.0, -1.0, 5.0),
        (1.0, -1.0, 5.0),
    ];
    let vertices = base.into_iter().chain([(0.0, 0.0, 6.5)]);
    let faces = [
        vec![0, 1, 2, 3],
        vec![4, 1, 0],
        vec![1, 2, 4],
        vec![2, 4, 3],
        vec![3, 0, 4],
    ];
    let pyramid = Polyhedron(vertices, faces).build();
    assert!((volume(&pyramid) - 2.0).abs() < 1e-3);
}

#[test]
fn an_open_one_is_drawn_too() {
    let corners = [
        (0.0, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (0.0, 1.0, 0.0),
        (0.0, 0.0, 1.0),
    ];
    let open = Polyhedron(corners, [[0, 1, 2], [0, 1, 3]]).build();
    assert_eq!(open.points.len(), 6);
}

#[test]
#[should_panic(expected = "face 1 has the vertex 3, and there are 3")]
fn a_vertex_that_does_not_exist() {
    let corners = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)];
    let _ = Polyhedron(corners, [[0, 1, 2], [0, 1, 3]]);
}
