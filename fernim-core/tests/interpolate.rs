use fernim_core::item::{RenderList, align_vitems, align_vitems_arc};
use fernim_core::prelude::*;

#[test]
fn interpolate_midpoint() {
    let a: VItem = Square::new(2.0).into();
    let mut b = a.clone();
    b.root_mut().shift(RIGHT * 2.0);
    b.stroke.paint = RED.into();
    let m = a.interpolate(&b, 0.5);
    assert!((m.center() - RIGHT).length() < 1e-4);
}

#[test]
fn interpolate_mismatch_snaps() {
    let a: VItem = Square::new(1.0).into();
    // Circle and Square both have 4 curves; a Line (1 curve) forces the mismatch.
    let b: VItem = Line::new(LEFT, RIGHT).into();
    assert_ne!(a.points.len(), b.points.len());
    assert_eq!(a.interpolate(&b, 0.3), a);
    assert_eq!(a.interpolate(&b, 1.0), b);
}

#[test]
fn align_makes_same_shape() {
    let (a, b) = align_vitems(&Square::new(1.0).into(), &Circle::new(1.0).into());
    assert_eq!(a.points.len(), b.points.len());
}

#[test]
fn align_pads_children() {
    let (a, b) = align_vitems(
        &vgroup![Square::new(1.0)],
        &vgroup![Square::new(1.0), Circle::new(1.0)],
    );
    assert_eq!(a.children.len(), 2);
    assert_eq!(b.children.len(), 2);
    assert_eq!(a.children[1].fill.opacity, 0.0);
    assert_eq!(a.children[1].points.len(), b.children[1].points.len());
}

#[test]
fn align_empty_vs_shape() {
    let (a, b) = align_vitems(&VItem::empty(), &Circle::new(1.0).into());
    assert_eq!(a.points.len(), b.points.len());
    assert_eq!(a.subpath_starts, b.subpath_starts);
    assert!(!a.points.is_empty());
}

/// A piece without points has no place: it takes that of the other one.
#[test]
fn an_empty_piece_grows_from_the_center_of_the_other_one() {
    let at = Vec3::new(3.0, -2.0, 0.0);
    let mut circle: VItem = Circle::new(1.0).into();
    circle.root_mut().shift(at);
    let nested = |v: VItem| VItem::group(vec![Square::new(1.0).into(), v]);
    for (empty, full) in [
        (VItem::empty(), circle.clone()),
        (nested(VItem::empty()), nested(circle.clone())),
    ] {
        let last = |v: &VItem| v.children.last().unwrap_or(v).points.clone();
        let (a, b) = align_vitems(&empty, &full);
        let (b2, a2) = align_vitems(&full, &empty);
        for (a, b) in [(a, b), (a2, b2)] {
            assert_eq!(last(&b), circle.points);
            assert_eq!(last(&a).len(), circle.points.len());
            assert!(last(&a).iter().all(|p| (*p - at).length() < 1e-5));
        }
    }
    // A group has the place of its children.
    let mut group = nested(Square::new(1.0).into());
    group.root_mut().shift(UP * 5.0);
    let (a, _) = align_vitems(&group, &circle);
    assert!(!a.points.is_empty());
    assert!(a.points.iter().all(|p| (*p - UP * 5.0).length() < 1e-5));
}

/// Whether every point of `v` and its family is at `at`, and nothing is seen of it.
fn is_gone_at(v: &VItem, at: Vec3) -> bool {
    let at_it = |v: &&VItem| v.points.iter().all(|p| (*p - at).length() < 1e-5);
    let clear = |v: &&VItem| v.fill.opacity == 0.0 && v.stroke.paint.color().3 == 0.0;
    v.family().iter().all(|v| at_it(v) && clear(v))
}

fn placed(mut v: VItem, at: Vec3) -> VItem {
    v.root_mut().move_to(at);
    v
}

/// Three squares around (-3, 0), and two circles somewhere else, of which none is at the
/// center of both.
fn three_and_two() -> (VItem, VItem) {
    let square = |x: f32| placed(Square::new(0.5).into(), RIGHT * x);
    let three = VItem::group(vec![square(-4.0), square(-3.0), square(-2.0)]);
    let circle = |r: f32, at: Vec3| placed(Circle::new(r).into(), at);
    let two = vec![
        circle(1.0, Vec3::new(3.0, 2.0, 0.0)),
        circle(0.2, Vec3::new(5.0, 2.0, 0.0)),
    ];
    (three, VItem::group(two))
}

#[test]
fn extra_child_shrinks_into_the_other() {
    let (three, two) = three_and_two();
    let (a, b) = align_vitems(&three, &two);
    assert_eq!(a.children[2], three.children[2]);
    assert!(is_gone_at(&b.children[2], two.center()));
    let (a, b) = align_vitems_arc(&three, &two, 1.0);
    assert_eq!(a.children[2], three.children[2]);
    assert!(is_gone_at(&b.children[2], two.center()));

    // It is the center of the one it is in, not of the whole tree.
    let whole = |v: &VItem| VItem::group(vec![Square::new(1.0).into(), v.clone()]);
    let (_, b) = align_vitems(&whole(&three), &whole(&two));
    assert!(is_gone_at(&b.children[1].children[2], two.center()));

    // One with points of its own and no children, too, and all of a nested child.
    let circle = placed(Circle::new(1.0).into(), UP * 3.0);
    let (_, b) = align_vitems(&whole(&three), &circle);
    assert!(b.children.iter().all(|c| is_gone_at(c, UP * 3.0)));
}

#[test]
fn extra_child_grows_out_of_the_other() {
    let (three, two) = three_and_two();
    let (b, a) = align_vitems(&two, &three);
    assert_eq!(a.children[2], three.children[2]);
    assert!(is_gone_at(&b.children[2], two.center()));
    let half = b.interpolate(&a, 0.5).children[2].center();
    let middle = (two.center() + three.children[2].center()) * 0.5;
    assert!((half - middle).length() < 1e-5);
}

#[test]
fn extra_child_stays_if_the_other_is_empty() {
    let (three, _) = three_and_two();
    for empty in [VItem::empty(), VItem::group(vec![VItem::empty()])] {
        let (a, b) = align_vitems(&three, &empty);
        let (d, c) = align_vitems(&empty, &three);
        assert_eq!(
            (&a.children[2], &c.children[2]),
            (&three.children[2], &three.children[2])
        );
        for padded in [b, d] {
            let own = three.children[2].center();
            assert!(is_gone_at(&padded.children[2], own));
        }
    }
}

#[test]
fn align_annulus_vs_circle_subpaths() {
    let ring: VItem = Annulus::new(1.0, 2.0).into();
    let circle: VItem = Circle::new(1.0).into();
    let (a, b) = align_vitems(&ring, &circle);
    assert_eq!(a.subpath_starts, b.subpath_starts);
    assert_eq!(a.subpath_starts.len(), 2);
    assert_eq!(a.points.len(), b.points.len());
    // and the other way round
    let (b2, a2) = align_vitems(&circle, &ring);
    assert_eq!(a2.subpath_starts, b2.subpath_starts);
    // the result interpolates without snapping
    let m = a.interpolate(&b, 0.5);
    assert_eq!(m.points.len(), a.points.len());
    assert_ne!(m, a);
}

#[test]
fn align_then_interpolate_endpoints() {
    let (a, b) = align_vitems(&Square::new(1.0).into(), &Circle::new(1.0).into());
    assert_eq!(a.interpolate(&b, 1.0).points, b.points);
    assert_eq!(a.interpolate(&b, 0.0).points, a.points);
}

#[test]
fn render_flattens_family() {
    let g = vgroup![Circle::new(1.0), Square::new(1.0)];
    let mut out = RenderList::default();
    g.render(&mut out);
    assert_eq!(out.items().len(), 3);
    assert!(out.items().iter().all(|v| v.children.is_empty()));
}

#[test]
fn visual_root() {
    let mut v = VItem::empty();
    v.root_mut().stroke.width = 7.0;
    assert_eq!(v.root().stroke.width, 7.0);
}

#[test]
fn tracker_interpolates() {
    assert_eq!(
        ValueTracker::new(0.0)
            .interpolate(&ValueTracker::new(10.0), 0.25)
            .value(),
        2.5
    );
}

#[test]
fn complex_tracker() {
    let c = ComplexTracker::new(0.0, 2.0).interpolate(&ComplexTracker::new(4.0, 4.0), 0.5);
    assert_eq!(c.as_vec3(), Vec3::new(2.0, 3.0, 0.0));
}

fn open_polyline() -> VItem {
    let mut v = VItem::empty();
    v.start_new_path(Vec3::new(-1.0, 1.0, 0.0));
    v.add_line_to(Vec3::new(-1.0, -1.0, 0.0));
    v.add_line_to(Vec3::new(1.0, -1.0, 0.0));
    v.add_line_to(Vec3::new(1.0, 1.0, 0.0));
    v.finish_path();
    v
}

fn assert_joined(v: &VItem) {
    for i in 0..v.points.len() / 4 - 1 {
        assert!((v.points[i * 4 + 3] - v.points[(i + 1) * 4]).length() < 1e-4);
    }
}

#[test]
fn align_open_path_keeps_order() {
    let open = open_polyline();
    let circle: VItem = Circle::new(1.0).into();
    let (a, _) = align_vitems(&open, &circle);
    assert_joined(&a);
    let (_, b) = align_vitems(&circle, &open);
    assert_joined(&b);
    assert_eq!(b.points[0], open.points[0]);
    assert_eq!(*b.points.last().unwrap(), *open.points.last().unwrap());
    // t = 1 gives back the original shape
    let (c, d) = align_vitems(&circle, &open);
    assert_eq!(c.interpolate(&d, 1.0).points, d.points);
}

#[test]
fn align_closed_still_rotates() {
    let mut sq: VItem = Square::new(2.0).into();
    sq.root_mut().rotate_about(0.7, ORIGIN);
    let circle: VItem = Circle::new(2.0).into();
    let (_, b) = align_vitems(&circle, &sq);
    assert_ne!(b.points, sq.points);
    assert_eq!(b.points.len(), sq.points.len());
}

#[test]
fn interpolate_extrapolates_without_panic() {
    let (a, b) = align_vitems(&Square::new(1.0).into(), &Circle::new(1.0).into());
    assert_eq!(a.interpolate(&b, -0.5).points.len(), a.points.len());
    assert_eq!(a.interpolate(&b, 1.5).points.len(), a.points.len());
}

#[test]
fn marks_interpolate() {
    let mut a: VItem = Square::new(2.0).into();
    a.marks = vec![ORIGIN, RIGHT];
    let mut b = a.clone();
    b.marks = vec![UP * 2.0, RIGHT * 3.0];
    assert_eq!(a.interpolate(&b, 0.5).marks, [UP, RIGHT * 2.0]);

    b.marks.pop();
    assert_eq!(a.interpolate(&b, 0.5).marks, a.marks);

    let mut c: VItem = Circle::new(1.0).into();
    c.marks = vec![DOWN];
    let (x, y) = align_vitems(&a, &c);
    assert_eq!((&x.marks, &y.marks), (&a.marks, &c.marks));

    // Padding a missing child (a degenerate copy) leaves its marks in place.
    let (x, y) = align_vitems(&VItem::group(vec![a.clone()]), &VItem::empty());
    assert_eq!(x.children[0].marks, a.marks);
    assert_eq!(y.children[0].marks, a.marks);
}
