//! What each item is tessellated into.

use crate::draw_list::DrawList;
use crate::project::Lens;
use crate::shade::GradientStop;
use crate::tess::{Vertex, linear_to_srgb, srgb_to_linear};
use crate::view::View;
use fernim_core::prelude::*;
use fernim_core::timeline::Frame;
use fernim_text::Text;
use glam::{Vec2, Vec4};
use std::collections::HashMap;

fn view() -> View {
    View {
        width: 1920,
        height: 1080,
    }
}

/// The default camera.
fn front() -> Lens {
    Lens::new(&Camera::default()).unwrap()
}

#[test]
fn view_matches_manim_frame() {
    let v = view();
    assert!((v.frame_width() - 8.0 * 1920.0 / 1080.0).abs() < 1e-4);
    let p = v.view_proj() * Vec4::new(v.frame_width() / 2.0, 4.0, 0.0, 1.0);
    assert!((p.x - 1.0).abs() < 1e-5 && (p.y - 1.0).abs() < 1e-5);
    let sq = View {
        width: 500,
        height: 500,
    };
    assert!((sq.frame_width() - 8.0).abs() < 1e-5);
    assert!((v.stroke_frame_width(4.0) - 4.0 * 8.0 / 1080.0).abs() < 1e-6);
}

#[test]
fn srgb_curve() {
    assert_eq!(srgb_to_linear(0.0), 0.0);
    assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
    assert!((srgb_to_linear(0.5) - 0.214_041).abs() < 1e-5);
}

#[test]
fn square_has_fill_then_stroke() {
    let sq = Square::new(2.0).fill(RED, 1.0).stroke(WHITE, 4.0).build();
    let mut m = DrawList::default();
    m.append_item(&sq, &front(), &view());
    assert!(!m.indices.is_empty());
    assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    // first vertex belongs to the fill: linear red, alpha 1
    let c = m.vertices[0].color;
    assert!((c[0] - srgb_to_linear(RED.0)).abs() < 1e-6 && c[3] == 1.0);
    // last vertex belongs to the stroke: white
    let c = m.vertices.last().unwrap().color;
    assert!((c[0] - 1.0).abs() < 1e-6);
}

#[test]
fn fill_alpha_is_product() {
    let mut it = Square::new(1.0).build();
    it.stroke.width = 0.0;
    it.fill.paint = Color(1.0, 0.0, 0.0, 0.5).into();
    it.fill.opacity = 0.5;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    let c = m.vertices[0].color;
    // premultiplied: linear red (1.0) times alpha, other channels stay 0
    assert!((c[0] - 0.25).abs() < 1e-6, "{c:?}");
    assert_eq!((c[1], c[2]), (0.0, 0.0));
    assert!((c[3] - 0.25).abs() < 1e-6, "{c:?}");
}

#[test]
fn stroke_vertices_are_premultiplied() {
    let mut it = Square::new(1.0).build();
    it.fill.opacity = 0.0;
    it.stroke.paint = Color(1.0, 0.5, 0.0, 0.5).into();
    it.stroke.width = 4.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    assert!(!m.vertices.is_empty());
    for v in &m.vertices {
        let c = v.color;
        assert!((c[0] - 0.5).abs() < 1e-6, "{c:?}");
        assert!((c[1] - srgb_to_linear(0.5) * 0.5).abs() < 1e-6, "{c:?}");
        assert_eq!(c[2], 0.0);
        assert!((c[3] - 0.5).abs() < 1e-6, "{c:?}");
    }
}

#[test]
fn premultiplication_happens_in_linear_space() {
    let mut it = Square::new(1.0).build();
    it.stroke.width = 0.0;
    it.fill.paint = Color(0.5, 0.5, 0.5, 1.0).into();
    it.fill.opacity = 0.5;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    let want = srgb_to_linear(0.5) * 0.5;
    let c = m.vertices[0].color;
    assert!(
        (c[0] - want).abs() < 1e-6 && (c[1] - want).abs() < 1e-6,
        "{c:?}"
    );
}

#[test]
fn linear_to_srgb_inverts_srgb_to_linear() {
    for i in 0..=255 {
        let c = i as f32 / 255.0;
        assert!((linear_to_srgb(srgb_to_linear(c)) - c).abs() < 1e-5, "{c}");
    }
    assert_eq!(linear_to_srgb(0.0), 0.0);
    assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-6);
}

#[test]
fn bad_items_produce_no_geometry() {
    let v = view();
    let mut cases = Vec::new();
    let mut nan = Circle::new(1.0).fill(RED, 1.0).build();
    nan.points[3].x = f32::NAN;
    cases.push(nan);
    let mut inf = Circle::new(1.0).build();
    inf.points[0].y = f32::INFINITY;
    cases.push(inf);
    let mut short = VItem::empty();
    short.points = vec![Vec3::ZERO; 3];
    cases.push(short);
    let mut ragged = Circle::new(1.0).build();
    ragged.points.pop();
    cases.push(ragged);
    let mut invisible = Circle::new(1.0).build();
    invisible.stroke.width = 0.0;
    invisible.fill.opacity = 0.0;
    cases.push(invisible);
    for it in &cases {
        let mut m = DrawList::default();
        m.append_item(it, &front(), &v); // must not panic
        assert!(m.indices.is_empty(), "{it:?}");
    }
}

#[test]
fn indices_offset_across_items() {
    let a = Circle::new(1.0).fill(RED, 1.0).build();
    let b = Square::new(1.0).fill(BLUE, 1.0).build();
    let mut m = DrawList::default();
    m.append_item(&a, &front(), &view());
    let n = m.vertices.len() as u32;
    m.append_item(&b, &front(), &view());
    assert!(m.indices.iter().any(|&i| i >= n));
    assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
}

#[test]
fn vertex_bytes_layout() {
    let mut m = DrawList::default();
    m.vertices.push(Vertex {
        pos: [1.0, 2.0, 0.75, 3.0],
        color: [0.5; 4],
        aa: [0.0; 2],
        t: 0.75,
        stops: [7, 9],
    });
    let mut out = Vec::new();
    m.write_vertex_bytes(&mut out);
    assert_eq!(out.len(), Vertex::STRIDE);
    assert_eq!(&out[0..4], &1.0f32.to_le_bytes());
    assert_eq!(&out[32..36], &0.0f32.to_le_bytes());
    assert_eq!(&out[40..44], &0.75f32.to_le_bytes());
    assert_eq!(&out[44..48], &7u32.to_le_bytes());
    assert_eq!(&out[48..52], &9u32.to_le_bytes());

    m.stops.push(GradientStop {
        color: [0.1, 0.2, 0.3, 0.4],
        at: 0.5,
    });
    out.clear();
    m.write_stop_bytes(&mut out);
    assert_eq!(out.len(), GradientStop::STRIDE);
    assert_eq!(&out[12..16], &0.4f32.to_le_bytes());
    assert_eq!(&out[16..20], &0.5f32.to_le_bytes());
}

#[test]
fn invalid_subpath_starts_produce_no_geometry() {
    let v = view();
    for starts in [
        vec![0, 100],
        vec![0, 6],
        vec![0, 4, 2],
        vec![4, 0],
        vec![0, 4, 4],
        vec![4],
        vec![],
    ] {
        let mut it = Square::new(1.0).fill(RED, 1.0).build();
        it.points.extend(it.points.clone());
        it.subpath_starts = starts.clone();
        let mut m = DrawList::default();
        m.append_item(&it, &front(), &v); // must not panic
        assert!(m.indices.is_empty() && m.vertices.is_empty(), "{starts:?}");
    }
    let mut ok = Square::new(1.0).fill(RED, 1.0).build();
    ok.points.extend(ok.points.clone());
    ok.subpath_starts = vec![0, 16];
    let mut m = DrawList::default();
    m.append_item(&ok, &front(), &v);
    assert!(!m.indices.is_empty());
}

#[test]
fn offscreen_huge_item_is_culled() {
    let v = view();
    let mut far = Circle::new(1.0).fill(RED, 1.0).build();
    far.root_mut().shift(Vec3::new(1e9, 0.0, 0.0));
    let mut m = DrawList::default();
    m.append_item(&far, &front(), &v);
    assert!(m.indices.is_empty() && m.vertices.is_empty());
    // just outside the right edge, but the stroke reaches in: kept
    let mut edge = Circle::new(1.0).stroke(WHITE, 40.0).build();
    let half_w = v.frame_width() / 2.0;
    edge.root_mut().shift(Vec3::new(
        half_w + 1.0 + v.stroke_frame_width(40.0) / 4.0,
        0.0,
        0.0,
    ));
    m.append_item(&edge, &front(), &v);
    assert!(!m.indices.is_empty());
    // fully past the stroke's reach: dropped
    let mut gone = Circle::new(1.0).stroke(WHITE, 40.0).build();
    gone.root_mut().shift(Vec3::new(
        half_w + 1.0 + v.stroke_frame_width(40.0),
        0.0,
        0.0,
    ));
    let mut m = DrawList::default();
    m.append_item(&gone, &front(), &v);
    assert!(m.indices.is_empty());
    // above the top edge
    let mut above = Square::new(1.0).fill(RED, 1.0).build();
    above.root_mut().shift(Vec3::new(0.0, 4.0 + 0.6, 0.0));
    above.stroke.width = 0.0;
    m.append_item(&above, &front(), &v);
    assert!(m.indices.is_empty());
}

/// Distance from `p` to the segment `a`–`b`.
fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// The stroke vertices of `item` alone (no fill) at 1920×1080.
fn stroke_mesh(mut item: VItem) -> DrawList {
    item.fill.opacity = 0.0;
    let mut m = DrawList::default();
    m.append_item(&item, &front(), &view());
    assert!(!m.indices.is_empty());
    m
}

#[test]
fn stroke_vertices_carry_distance() {
    // 10 px wide at 1080: hw 5, tessellated 11 px wide
    let (a, b) = (Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0));
    let m = stroke_mesh(
        Line::new(a.extend(0.0), b.extend(0.0))
            .stroke(WHITE, 10.0)
            .build(),
    );
    let mut off = 0;
    for v in &m.vertices {
        assert!((v.aa[1] - 5.0).abs() < 1e-5, "{v:?}");
        let p = Vec2::new(v.pos[0], v.pos[1]);
        if seg_dist(p, a, b) < 1e-3 {
            assert_eq!(v.aa[0], 0.0, "centerline vertex {v:?}");
        } else {
            off += 1;
            assert!((v.aa[0].abs() - 5.5).abs() < 0.01, "{v:?}");
        }
    }
    assert!(off > 0);
    let mut sq = Square::new(1.0).fill(RED, 1.0).build();
    sq.stroke.width = 0.0;
    let mut m = DrawList::default();
    m.append_item(&sq, &front(), &view());
    assert!(!m.vertices.is_empty());
    assert!(m.vertices.iter().all(|v| v.aa[1] < 0.0));
}

/// Checks that, inside every stroke triangle, the linearly interpolated
/// `|aa[0]|` is within `tol` px of the true distance (from `dist`, in world
/// units; `None` skips the point) to the centerline. This is what the fragment shader sees, so it
/// covers the triangles of round caps and joins, not just the vertices.
fn check_interpolated_distance(m: &DrawList, dist: impl Fn(Vec2) -> Option<f32>, tol: f32) -> f32 {
    let px = view().px_size();
    let mut worst = 0.0f32;
    // barycentric samples: centroid, vertices pulled in, edge midpoints
    let mut samples = vec![[1.0 / 3.0; 3]];
    for i in 0..3 {
        let mut s = [0.05; 3];
        s[i] = 0.9;
        samples.push(s);
        let mut s = [0.5; 3];
        s[i] = 0.0;
        samples.push(s);
    }
    for t in m.indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| m.vertices[t[k] as usize]);
        assert!(
            v.iter().all(|v| v.aa[1] >= 0.0),
            "fill triangle in a stroke"
        );
        for s in &samples {
            let p = v.iter().zip(s).fold(Vec2::ZERO, |acc, (v, w)| {
                acc + Vec2::new(v.pos[0], v.pos[1]) * *w
            });
            let Some(want) = dist(p) else { continue };
            let d: f32 = v.iter().zip(s).map(|(v, w)| v.aa[0] * w).sum();
            let err = (d.abs() - want / px).abs();
            worst = worst.max(err);
            assert!(
                err <= tol,
                "at {p:?}: interpolated |d| {} px, true {} px (triangle {v:?})",
                d.abs(),
                want / px
            );
        }
    }
    worst
}

fn polyline_dist(pts: &[Vec2], closed: bool) -> impl Fn(Vec2) -> Option<f32> + '_ {
    move |p| {
        let n = if closed { pts.len() } else { pts.len() - 1 };
        Some(
            (0..n)
                .map(|i| seg_dist(p, pts[i], pts[(i + 1) % pts.len()]))
                .fold(f32::INFINITY, f32::min),
        )
    }
}

#[test]
fn stroke_distance_matches_geometry() {
    // round caps plus joins turning 90°, ~130° and ~85°
    let open = [
        Vec2::new(-3.0, -1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(1.2, 1.5),
        Vec2::new(3.0, 1.5),
    ];
    let m = stroke_mesh(
        Polyline::new(open.iter().map(|p| p.extend(0.0)))
            .stroke(WHITE, 108.0)
            .build(),
    );
    let w = check_interpolated_distance(&m, polyline_dist(&open, false), 0.25);
    println!("open polyline: worst error {w} px");
    // closed: 90° corners, then 120° turns
    let sq = [
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
        Vec2::new(1.0, 1.0),
        Vec2::new(-1.0, 1.0),
    ];
    let m = stroke_mesh(
        Polygon::new(sq.iter().map(|p| p.extend(0.0)))
            .stroke(WHITE, 108.0)
            .build(),
    );
    let w = check_interpolated_distance(&m, polyline_dist(&sq, true), 0.25);
    println!("square: worst error {w} px");
    let tri = [
        Vec2::new(-1.5, -1.0),
        Vec2::new(1.5, -1.0),
        Vec2::new(0.0, 1.6),
    ];
    let m = stroke_mesh(
        Polygon::new(tri.iter().map(|p| p.extend(0.0)))
            .stroke(WHITE, 108.0)
            .build(),
    );
    let w = check_interpolated_distance(&m, polyline_dist(&tri, true), 0.25);
    println!("triangle: worst error {w} px");
    // a flattened circle: its centerline chords sit up to 0.125 px (the
    // stroke tolerance) inside the circle, on top of the 0.25 px above
    let m = stroke_mesh(Circle::new(2.0).stroke(WHITE, 108.0).build());
    let w = check_interpolated_distance(&m, |p| Some((p.length() - 2.0).abs()), 0.375);
    println!("circle: worst error {w} px");
}

#[test]
fn folded_join_distance_is_radial() {
    // a 177° turn: lyon folds the join, and the chord closing its arc passes
    // beside the turn point instead of through it
    let turn = Vec2::new(1.0, 0.0);
    let m = stroke_mesh(
        Polyline::new(vec![LEFT, RIGHT, Vec3::new(-1.0, 0.05, 0.0)])
            .stroke(WHITE, 40.0)
            .build(),
    );
    // past the turn point the nearest centerline point is the turn point
    let w = check_interpolated_distance(
        &m,
        |p| (p.x > turn.x + 0.01).then(|| (p - turn).length()),
        0.25,
    );
    println!("folded join: worst error {w} px");
}

#[test]
fn subpixel_stroke_is_one_px_with_scaled_alpha() {
    // 2 px at 1080 is 0.4 px at 216: drawn 1 px wide (hw 0.5) at alpha 0.4
    let v = View {
        width: 384,
        height: 216,
    };
    let mut it = Line::new(LEFT, RIGHT)
        .stroke(Color(1.0, 0.5, 0.0, 0.5), 2.0)
        .build();
    it.fill.opacity = 0.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &v);
    assert!(!m.vertices.is_empty());
    let a = 0.5 * 0.4;
    for v in &m.vertices {
        assert!((v.aa[1] - 0.5).abs() < 1e-6, "{v:?}");
        assert!(v.aa[0].abs() <= 1.0 + 1e-4, "{v:?}");
        let c = v.color;
        assert!((c[0] - a).abs() < 1e-5, "{c:?}");
        assert!((c[1] - srgb_to_linear(0.5) * a).abs() < 1e-5, "{c:?}");
        assert_eq!(c[2], 0.0);
        assert!((c[3] - a).abs() < 1e-5, "{c:?}");
    }
}

#[test]
fn culling_bound_covers_widened_stroke() {
    // a 0.1 px stroke is drawn 2 px wide (1 px plus the 1 px AA margin), so
    // a line 0.9 px past the right edge still reaches into the frame
    let v = view();
    let px = v.px_size();
    let x = v.frame_width() / 2.0 + 0.9 * px;
    let mut it = Line::new(Vec3::new(x, -1.0, 0.0), Vec3::new(x, 1.0, 0.0))
        .stroke(WHITE, 0.1)
        .build();
    it.fill.opacity = 0.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &v);
    assert!(!m.indices.is_empty());
    let x = v.frame_width() / 2.0 + 1.1 * px;
    let mut it = Line::new(Vec3::new(x, -1.0, 0.0), Vec3::new(x, 1.0, 0.0))
        .stroke(WHITE, 0.1)
        .build();
    it.fill.opacity = 0.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &v);
    assert!(m.indices.is_empty());
}

/// Overshooting easings push colors and opacities past `[0, 1]` in the
/// middle of ordinary animations. Each channel and each alpha factor is
/// clamped before it reaches the vertex.
#[test]
fn out_of_range_colors_are_clamped() {
    let mut it = Square::new(1.0).build();
    it.stroke.width = 0.0;
    it.fill.paint = Color(1.5, -0.2, 0.5, 1.4).into();
    it.fill.opacity = 1.3;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    assert!(!m.vertices.is_empty());
    let want = [1.0, 0.0, srgb_to_linear(0.5), 1.0];
    for v in &m.vertices {
        assert_eq!(v.color, want);
    }

    let mut it = Square::new(1.0).build();
    it.fill.opacity = 0.0;
    it.stroke.paint = Color(2.0, 0.5, -1.0, 3.0).into();
    it.stroke.width = 4.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    assert!(!m.vertices.is_empty());
    let want = [1.0, srgb_to_linear(0.5), 0.0, 1.0];
    for v in &m.vertices {
        assert_eq!(v.color, want);
    }

    // Two negative factors multiply to a positive alpha; clamped, the fill
    // is invisible and adds nothing.
    let mut it = Square::new(1.0).build();
    it.stroke.width = 0.0;
    it.fill.paint = Color(1.0, 0.0, 0.0, -1.0).into();
    it.fill.opacity = -1.0;
    let mut m = DrawList::default();
    m.append_item(&it, &front(), &view());
    assert!(m.vertices.is_empty(), "{} vertices", m.vertices.len());
}

#[test]
fn non_finite_color_draws_nothing() {
    let base = || Square::new(1.0).fill(RED, 1.0).stroke(WHITE, 4.0).build();
    type Spoil = fn(&mut VItem);
    let cases: [(&str, Spoil); 5] = [
        ("fill channel", |it| {
            it.fill.paint = Color(f32::NAN, 0.3, 0.3, 1.0).into()
        }),
        ("fill alpha", |it| {
            it.fill.paint = Color(0.9, 0.3, 0.3, f32::INFINITY).into()
        }),
        ("fill opacity", |it| it.fill.opacity = f32::NAN),
        ("stroke channel", |it| {
            it.stroke.paint = Color(1.0, 1.0, f32::NAN, 1.0).into()
        }),
        ("stroke alpha", |it| {
            it.stroke.paint = Color(1.0, 1.0, 1.0, f32::NAN).into()
        }),
    ];
    for (what, spoil) in cases {
        let mut it = base();
        spoil(&mut it);
        let mut m = DrawList::default();
        m.append_item(&it, &front(), &view());
        assert!(
            m.vertices.is_empty(),
            "{what}: {} vertices",
            m.vertices.len()
        );
        assert!(m.indices.is_empty(), "{what}");
    }
}

/// Whether `p` lies inside any triangle of the mesh.
fn covered(m: &DrawList, p: Vec2) -> bool {
    let sign = |a: Vec2, b: Vec2, c: Vec2| (a.x - c.x) * (b.y - c.y) - (b.x - c.x) * (a.y - c.y);
    m.indices.chunks_exact(3).any(|t| {
        let v = |i: u32| {
            let q = m.vertices[i as usize].pos;
            Vec2::new(q[0], q[1])
        };
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let (d1, d2, d3) = (sign(p, a, b), sign(p, b, c), sign(p, c, a));
        // one without area has nothing inside, but seems to have it all
        sign(a, b, c) != 0.0
            && !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    })
}

/// Two overlapping counter-clockwise squares in one item, fill only.
fn overlapping_squares(rule: FillRule) -> VItem {
    let a = Square::new(2.0).build();
    let mut b = Square::new(2.0).build();
    b.root_mut().shift(RIGHT + UP);
    let mut v = a;
    v.start_new_path(b.points[0]);
    v.points.extend_from_slice(&b.points[1..]);
    v.stroke.width = 0.0;
    v.root_mut().fill(RED, 1.0).fill_rule(rule);
    v
}

fn fill_mesh(item: &VItem) -> DrawList {
    let mut m = DrawList::default();
    m.append_item(item, &front(), &view());
    m
}

#[test]
fn nonzero_fills_overlapping_same_direction_contours() {
    let m = fill_mesh(&overlapping_squares(FillRule::NonZero));
    assert!(covered(&m, Vec2::new(0.5, 0.5)), "overlap must be filled");
    assert!(covered(&m, Vec2::new(-0.5, -0.5)));
}

#[test]
fn evenodd_leaves_overlap_empty() {
    let m = fill_mesh(&overlapping_squares(FillRule::EvenOdd));
    assert!(!covered(&m, Vec2::new(0.5, 0.5)), "overlap must be empty");
    assert!(covered(&m, Vec2::new(-0.5, -0.5)));
}

#[test]
fn annulus_still_has_hole() {
    let mut ring = Annulus::new(1.0, 2.0).fill(RED, 1.0).build();
    ring.stroke.width = 0.0;
    let m = fill_mesh(&ring);
    assert!(!covered(&m, Vec2::ZERO), "hole must stay empty");
    assert!(covered(&m, Vec2::new(1.5, 0.0)));
}

/// Next to a pole lyon would make millions of vertices, all out of the view.
#[test]
fn poles_take_few_vertices() {
    let axes = Axes::new();
    let shapes: [(&str, VItem); 8] = [
        ("area 1/x²", axes.area(|x| 1.0 / (x * x), 0.0..=1.0).into()),
        ("area 1/x", axes.area(|x| 1.0 / x, 0.0..=1.0).into()),
        ("area from 1e-4", axes.area(|x| 1.0 / x, 1e-4..=1.0).into()),
        (
            "outline",
            axes.area(|x| 1.0 / (x * x), 0.0..=1.0)
                .stroke(RED, 4.0)
                .into(),
        ),
        ("plot ln", axes.plot(|x| x.ln()).into()),
        ("plot 1/√x", axes.plot(|x| 1.0 / x.sqrt()).into()),
        ("plot 1/x²", axes.plot(|x| 1.0 / (x * x)).into()),
        (
            "plot 1/x",
            axes.plot(|x| 1.0 / x).discontinuities([0.0]).into(),
        ),
    ];
    for (name, v) in shapes {
        let mut m = DrawList::default();
        m.append_item(&v, &front(), &view());
        assert!(!m.vertices.is_empty(), "{name}: nothing is drawn");
        assert!(m.vertices.len() < 20_000, "{name}: {}", m.vertices.len());
    }
}

#[test]
fn an_area_with_a_pole_is_filled_where_it_is_seen() {
    let axes = Axes::new();
    let v: VItem = axes.area(|x| 1.0 / (x * x), 0.0..=1.0).into();
    let mut m = DrawList::default();
    m.append_item(&v, &front(), &view());
    for (x, y, inside) in [
        (0.01, 0.5, true),
        (0.01, 3.9, true),
        (0.4, 3.9, true),
        (0.6, 2.6, true),
        (0.6, 2.9, false),
        (0.9, 3.9, false),
        (-0.01, 2.0, false),
        (0.5, -0.01, false),
        (1.01, 0.5, false),
    ] {
        assert_eq!(covered(&m, Vec2::new(x, y)), inside, "({x}, {y})");
    }
}

/// The straight edge that closes the fill of an open curve goes to where the
/// curve ends, however far that is.
#[test]
fn an_open_curve_that_goes_far_is_filled_up_to_its_chord() {
    // y = e^x, from (0, 1) to (10, 22026): the chord is almost vertical
    let axes = Axes::new().x_range(0.0..=10.0, 1.0).y_range(0.0..=6.0, 1.0);
    let v: VItem = axes.plot(f32::exp).fill(BLUE, 1.0).into();
    let m = fill_mesh(&v);
    for y in [-1.0, 0.0, 2.0, 3.9] {
        let edge = -6.0 + 12.0 * (y + 2.0) / (10f32.exp() - 1.0);
        assert!(covered(&m, Vec2::new(edge + 1e-3, y)), "y = {y}");
        assert!(!covered(&m, Vec2::new(edge - 1e-3, y)), "y = {y}");
    }
    // y = x (4 - x) up to x = 3, seen next to 0: the slope of the curve is 0.4
    // in the scene, and that of the chord 0.1
    let axes = Axes::new().x_range(0.0..=0.002, 0.001);
    let axes = axes.y_range(0.0..=0.01, 0.005);
    let v = axes.plot(|x| x * (4.0 - x)).domain(0.0..=3.0);
    let m = fill_mesh(&v.fill(BLUE, 1.0).into());
    for x in [1.0, 4.0, 7.0, 10.0, 12.5] {
        for (slope, inside) in [(0.09, false), (0.11, true), (0.36, true), (0.44, false)] {
            let p = Vec2::new(x - 6.0, slope * x - 3.0);
            assert_eq!(covered(&m, p), inside, "{x}, {slope}");
        }
    }
}

#[test]
fn the_stroke_of_an_open_curve_that_goes_far_is_not_closed() {
    let axes = Axes::new().x_range(0.0..=0.002, 0.001);
    let axes = axes.y_range(0.0..=0.01, 0.005);
    let curve = axes.plot(|x| x * (4.0 - x)).domain(0.0..=3.0);
    let (mut stroke, mut both) = (DrawList::default(), DrawList::default());
    stroke.append_item(&curve.clone().into(), &front(), &view());
    both.append_item(&curve.fill(BLUE, 1.0).into(), &front(), &view());
    let first = both.vertices.len() - stroke.vertices.len();
    assert!(first > 0);
    assert_eq!(both.vertices[first..], stroke.vertices);
    assert!(covered(&stroke, Vec2::new(-1.0, -1.0)));
    for x in [1.0, 4.0, 7.0, 10.0] {
        assert!(!covered(&stroke, Vec2::new(x - 6.0, 0.1 * x - 3.0)));
    }
}

#[test]
fn a_gradient_takes_no_more_triangles() {
    let paint = Paint::gradient(LEFT * 2.0, RIGHT * 2.0, [RED, BLUE]);
    let square = Square::new(4.0).stroke(WHITE, 0.0).fill(paint, 1.0).build();
    let view = View {
        width: 320,
        height: 180,
    };
    let mut mesh = DrawList::default();
    mesh.append_item(&square, &front(), &view);
    assert_eq!(mesh.indices.len(), 6, "two triangles");
}

// ---- cameras ----

/// The mesh of `frame` at 1920×1080.
fn frame_mesh(frame: &Frame) -> DrawList {
    DrawList::build(frame, &view())
}

/// `items` through a camera at `focus` that magnifies by `zoom`.
fn zoomed(items: &[VItem], focus: Vec3, zoom: f32) -> DrawList {
    let mut sc = Scene::new(SceneConfig::default());
    for item in items {
        sc.add(item.clone());
    }
    let cam = sc.camera();
    sc.play(cam.anim().move_to(focus).zoom(zoom));
    let m = frame_mesh(&sc.finish().frame_at(1.0).unwrap());
    let finite = |v: &Vertex| v.pos.iter().chain(&v.aa).all(|c| c.is_finite());
    assert!(m.vertices.iter().all(finite), "zoom {zoom}");
    m
}

fn bits(m: &DrawList) -> (Vec<u32>, &[u32]) {
    let of = |v: &Vertex| {
        let floats = v.pos.into_iter().chain(v.color).chain(v.aa).chain([v.t]);
        floats.map(f32::to_bits).chain(v.stops).collect::<Vec<_>>()
    };
    (m.vertices.iter().flat_map(of).collect(), &m.indices)
}

#[test]
fn default_camera_is_identical() {
    let record = |with_camera: fn(&mut Scene)| {
        let mut sc = Scene::new(SceneConfig::default());
        let paint = Paint::gradient(LEFT, UR, [RED, BLUE]);
        sc.add(Circle::new(1.7).fill(paint, 0.5).stroke(WHITE, 5.0));
        sc.add(Axes::new().grid().plot(|x| 1.0 / x));
        sc.add(Text::new("bits").font_size(70.0));
        with_camera(&mut sc);
        sc.finish().frame_at(100.0).unwrap()
    };
    let without = record(|_| {});
    let direct = {
        let mut m = DrawList::default();
        for item in &without.items {
            m.append_item(item, &front(), &view());
        }
        m
    };
    let without = frame_mesh(&without);
    assert!(!without.vertices.is_empty());
    assert_eq!(bits(&without), bits(&direct));
    let asked = frame_mesh(&record(|sc| {
        sc.camera();
    }));
    assert_eq!(bits(&asked), bits(&without));
    let back = frame_mesh(&record(|sc| {
        let cam = sc.camera();
        sc.play(cam.anim().zoom(3.0).shift(UR).orbit(1.0, 1.0));
        sc.play(cam.anim().reset());
    }));
    assert_eq!(bits(&back), bits(&without));
}

#[test]
fn extreme_zooms() {
    let text: VItem = Text::new("Willow fjord").into_item().root().clone();
    let axes = Axes::new();
    let curve = axes.plot(|x| (3.0 * x).sin()).stroke(YELLOW, 4.0);
    let line = Line::new(LEFT * 7.0, RIGHT * 7.0).stroke(WHITE, 4.0);
    // its center is 10 units away, and its edge goes through the origin
    let mut far = Circle::new(10.0).fill(BLUE, 1.0).stroke(WHITE, 4.0).build();
    far.root_mut().shift(RIGHT * 10.0);
    let letter = text.family().into_iter().find(|v| !v.points.is_empty());
    let letter = letter.expect("it has letters").points[0];
    let items = [far, text, curve.into(), line.build()];
    for focus in [ORIGIN, letter] {
        for zoom in [1000.0, 0.001] {
            let m = zoomed(&items, focus, zoom);
            println!("zoom {zoom} at {focus}: {} vertices", m.vertices.len());
            assert!(m.vertices.len() < 200_000);
            assert!(covered(&m, Vec2::ZERO), "zoom {zoom} at {focus}");
        }
    }
    let m = zoomed(&items[..1], ORIGIN, 1000.0);
    assert!(covered(&m, Vec2::new(0.1, 0.0)) && !covered(&m, Vec2::new(-0.1, 0.0)));
    assert!(covered(&m, Vec2::new(7.0, 3.9)) && !covered(&m, Vec2::new(-7.0, 3.9)));
    // the line goes from side to side, and is as wide as always
    let m = zoomed(&items[3..], ORIGIN, 1000.0);
    for x in [-7.1, 0.0, 7.1] {
        assert!(covered(&m, Vec2::new(x, 0.0)));
        assert!(!covered(&m, Vec2::new(x, 4.0 * view().px_size())));
    }
}

#[test]
fn a_magnified_circle_is_round() {
    let center = Vec3::new(2.0, 1.0, 0.0);
    let mut circle = Circle::new(0.003).stroke(WHITE, 4.0).build();
    circle.root_mut().shift(center);
    circle.fill.opacity = 0.0;
    let m = zoomed(&[circle.clone()], center, 1000.0);
    let edge = |p: Vec2| Some((p.length() - 3.0).abs());
    let worst = check_interpolated_distance(&m, edge, 0.5);
    println!("stroke: worst error {worst} px");

    circle.stroke.width = 0.0;
    circle.root_mut().fill(WHITE, 1.0);
    let m = zoomed(&[circle], center, 1000.0);
    let mut sides: HashMap<[u32; 2], u32> = HashMap::new();
    for t in m.indices.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    let at = |i: u32| Vec2::from_slice(&m.vertices[i as usize].pos);
    let outline = sides.iter().filter(|(_, n)| **n == 1);
    let off = outline.map(|([a, b], _)| edge((at(*a) + at(*b)) / 2.0).unwrap());
    let worst = off.fold(0.0, f32::max) / view().px_size();
    println!("fill: worst error {worst} px");
    assert!(worst < 0.5, "{worst}");
}
