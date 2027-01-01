use fernim_core::item::{IntoMatrix, RenderList};
use fernim_core::prelude::*;
use glam::Mat4;

#[test]
fn shift_moves_children() {
    let mut g = vgroup![Circle::new(1.0), Square::new(1.0)];
    g.root_mut().shift(RIGHT * 2.0);
    assert!((g.children[0].center() - RIGHT * 2.0).length() < 1e-4);
}

#[test]
fn next_to_places_with_buff() {
    let a: VItem = Square::new(2.0).into();
    let mut b: VItem = Square::new(2.0).into();
    b.root_mut().next_to(&a, RIGHT, 0.5);
    assert!((b.left().x - 1.5).abs() < 1e-4);
}

#[test]
fn arrange_row() {
    let mut g = vgroup![Square::new(1.0), Square::new(1.0), Square::new(1.0)];
    g.root_mut().arrange(RIGHT, 0.25);
    assert!((g.children[1].left().x - g.children[0].right().x - 0.25).abs() < 1e-4);
}

#[test]
fn empty_item_bbox_is_none() {
    assert!(VItem::empty().bounding_box().is_none());
}

#[test]
fn defaults_are_a_white_stroke_without_fill() {
    let v = VItem::default();
    assert_eq!(v.stroke.paint.color(), WHITE);
    assert_eq!(v.stroke.width, 4.0);
    assert_eq!(v.fill.opacity, 0.0);
    assert_eq!(v.subpath_starts, vec![0]);
    assert!(v.points.is_empty() && v.children.is_empty());
}

#[test]
fn family_is_dfs_including_self() {
    let g = vgroup![vgroup![Dot::new(ORIGIN)], Square::new(1.0)];
    assert_eq!(g.family().len(), 4);
}

#[test]
fn move_to_and_scale_about_center() {
    let mut s: VItem = Square::new(2.0).into();
    s.root_mut().move_to(UP * 3.0).scale_about(2.0, UP * 3.0);
    assert!((s.center() - UP * 3.0).length() < 1e-4);
    assert!((s.width() - 4.0).abs() < 1e-4);
}

#[test]
fn set_width_and_height() {
    let mut r: VItem = Rectangle::new(2.0, 1.0).into();
    r.root_mut().fit_width(6.0);
    assert!((r.width() - 6.0).abs() < 1e-4);
    r.root_mut().fit_height(1.0);
    assert!((r.height() - 1.0).abs() < 1e-4);
}

#[test]
fn rotate_quarter_turn() {
    let mut r: VItem = Rectangle::new(4.0, 2.0).into();
    r.root_mut().rotate_about(PI / 2.0, ORIGIN);
    assert!((r.width() - 2.0).abs() < 1e-4 && (r.height() - 4.0).abs() < 1e-4);
}

#[test]
fn to_edge_touches_frame_with_buff() {
    let mut s: VItem = Square::new(1.0).into();
    s.root_mut().to_edge(UP, 0.5);
    assert!((s.top().y - (4.0 - 0.5)).abs() < 1e-4);
}

#[test]
fn align_to_matches_edge_only() {
    let a: VItem = Square::new(2.0).into();
    let mut b: VItem = Square::new(1.0).into();
    b.root_mut().shift(UP * 5.0).align_to(&a, LEFT);
    assert!((b.left().x - a.left().x).abs() < 1e-4);
    assert!((b.center().y - 5.0).abs() < 1e-4);
}

#[test]
fn path_building_and_close() {
    let mut v = VItem::empty();
    v.start_new_path(ORIGIN);
    v.add_line_to(RIGHT);
    v.add_line_to(UP);
    v.close_path(ORIGIN);
    assert_eq!(v.points.len() % 4, 0);
    assert_eq!(v.points.len(), 12);
    assert_eq!(v.points[0], ORIGIN);
    assert_eq!(*v.points.last().unwrap(), ORIGIN);
}

/// Whoever does not finish a path has the same one.
#[test]
fn a_path_does_not_need_an_end() {
    let corners = [UP, UP + RIGHT, RIGHT];
    let open = |ends: bool| {
        let mut v = VItem::empty();
        for at in [ORIGIN, RIGHT * 3.0] {
            v.start_new_path(at);
            v.add_points_as_corners(&corners.map(|p| at + p));
            if ends {
                v.finish_path();
            }
        }
        v
    };
    let (ended, left) = (open(true), open(false));
    assert_eq!(left.points.len(), 24);
    assert_eq!(left.points, ended.points);
    assert_eq!(left.subpath_starts, [0, 12]);
    assert_eq!(ended.subpath_starts, [0, 12]);
}

#[test]
fn a_path_can_end_twice_and_go_on() {
    let mut once = VItem::empty();
    once.start_new_path(ORIGIN)
        .add_points_as_corners(&[UP, RIGHT]);
    let mut twice = VItem::empty();
    twice.start_new_path(ORIGIN).add_line_to(UP).finish_path();
    twice.finish_path().add_line_to(RIGHT).finish_path();
    assert_eq!(twice.points, once.points);
    assert_eq!(twice.points.len(), 8);

    // closed where it already ends, it loses nothing
    let mut closed = once.clone();
    closed.close_path(ORIGIN).close_path(ORIGIN);
    assert_eq!(closed.points.len(), 12);
}

#[test]
fn a_start_with_nothing_after_it_is_no_path() {
    let mut v = VItem::empty();
    v.start_new_path(UP)
        .start_new_path(ORIGIN)
        .add_line_to(RIGHT);
    v.start_new_path(LEFT).finish_path();
    let paths = v.subpath_ranges();
    assert_eq!((paths.len(), &paths[0]), (1, &(0..4)));
    assert_eq!((v.points[0], v.points[3]), (ORIGIN, RIGHT));
}

#[test]
fn point_from_proportion_hits_ends_and_middle() {
    let l: VItem = Line::new(LEFT, RIGHT).into();
    assert!((l.point_from_proportion(0.0) - LEFT).length() < 1e-5);
    assert!((l.point_from_proportion(1.0) - RIGHT).length() < 1e-5);
    assert!(l.point_from_proportion(0.5).length() < 1e-5);
}

#[test]
fn put_start_and_end_on_places_line() {
    let mut l: VItem = Line::new(LEFT, RIGHT).into();
    l.put_start_and_end_on(UP, UP + UP * 4.0);
    assert!((l.points[0] - UP).length() < 1e-4);
    assert!((*l.points.last().unwrap() - UP * 5.0).length() < 1e-4);
}

#[test]
fn style_setters_apply_to_family() {
    let mut g = vgroup![Circle::new(1.0), Square::new(1.0)];
    g.root_mut().stroke(RED, 2.0).fill(BLUE, 0.5);
    assert_eq!(g.children[1].stroke.paint.color(), RED);
    assert_eq!(g.children[1].fill.opacity, 0.5);
}

#[test]
fn match_style_copies_style_not_points() {
    let mut a: VItem = Square::new(1.0).into();
    let mut b: VItem = Circle::new(1.0).into();
    b.root_mut().stroke(GREEN, 9.0).fill(RED, 0.3);
    let pts = a.points.clone();
    a.match_style(&b);
    assert_eq!(a.stroke.width, 9.0);
    assert_eq!(a.points, pts);
}

#[test]
fn stretch_scales_one_axis() {
    let mut s: VItem = Square::new(2.0).into();
    s.root_mut().stretch(3.0, 0);
    assert!((s.width() - 6.0).abs() < 1e-4 && (s.height() - 2.0).abs() < 1e-4);
}

#[test]
fn has_fill_uses_effective_alpha() {
    let mut v: VItem = Square::new(1.0).into();
    v.fill.paint = Color(1.0, 0.0, 0.0, 0.0).into();
    v.fill.opacity = 1.0;
    assert!(!v.has_fill(), "color alpha 0 hides the fill");
    v.fill.paint = Color(1.0, 0.0, 0.0, 0.5).into();
    assert!(v.has_fill());
    v.fill.opacity = 0.0;
    assert!(!v.has_fill());
    v.fill.paint = Color(1.0, 0.0, 0.0, -0.1).into();
    v.fill.opacity = -0.1;
    assert!(!v.has_fill(), "a positive product of two negatives");
    let mut empty = VItem::empty();
    empty.fill.paint = RED.into();
    empty.fill.opacity = 1.0;
    assert!(!empty.has_fill(), "no points, nothing to fill");
}

// ---- marks ----

fn marked_square() -> VItem {
    let mut v: VItem = Square::new(2.0).into();
    v.marks = vec![ORIGIN, RIGHT];
    v
}

#[track_caller]
fn assert_marks(v: &VItem, want: &[Vec3]) {
    assert_eq!(v.marks.len(), want.len(), "{:?}", v.marks);
    for (m, w) in v.marks.iter().zip(want) {
        assert!((*m - *w).length() < 1e-5, "{:?}, want {want:?}", v.marks);
    }
}

fn shift_rotate_scale(v: &mut VItem) {
    v.shift(UP).rotate_about(PI / 2.0, UP).scale_about(2.0, UP);
}

#[test]
fn marks_move_with_the_item() {
    assert!(VItem::empty().marks.is_empty());

    let want = [UP, UP + UP * 2.0];
    let mut v = marked_square();
    shift_rotate_scale(&mut v);
    assert_marks(&v, &want);

    let mut g = vgroup![marked_square()];
    shift_rotate_scale(&mut g);
    assert_marks(&g.children[0], &want);
}

#[test]
fn every_transform_moves_marks() {
    let mut v = marked_square();
    v.root_mut().stretch(3.0, 0);
    assert_marks(&v, &[ORIGIN, RIGHT * 3.0]);

    let mut v = marked_square();
    v.apply_matrix(Mat4::from_translation(UP));
    assert_marks(&v, &[UP, UP + RIGHT]);

    let mut v = marked_square();
    v.root_mut().move_to(UP);
    assert_marks(&v, &[UP, UP + RIGHT]);

    let mut v = marked_square();
    v.root_mut().fit_width(4.0);
    assert_marks(&v, &[ORIGIN, RIGHT * 2.0]);

    let mut v: VItem = Line::new(ORIGIN, RIGHT).into();
    v.marks = vec![ORIGIN, RIGHT];
    v.put_start_and_end_on(UP, UP * 3.0);
    assert_marks(&v, &[UP, UP * 3.0]);
}

#[test]
fn marks_are_not_geometry() {
    let plain: VItem = Square::new(2.0).into();
    let mut marked = plain.clone();
    marked.marks = vec![RIGHT * 100.0];
    assert_eq!(marked.bounding_box(), plain.bounding_box());
    assert_eq!(marked.center(), plain.center());
    assert_eq!(marked.has_stroke(), plain.has_stroke());
    assert_eq!(marked.family().len(), 1);

    // An item with marks and no points does not weigh on its group.
    let mut only_marks = VItem::empty();
    only_marks.marks = vec![RIGHT * 100.0];
    let g = VItem::group(vec![plain.clone(), only_marks]);
    assert_eq!(g.center(), plain.center());

    let drawn = |v: VItem| {
        let mut sc = Scene::new(SceneConfig::default());
        sc.add(v);
        sc.finish().frame_at(0.0).unwrap().items
    };
    assert_eq!(drawn(marked), drawn(plain));
}

#[test]
fn put_end_on_moves_marks() {
    let mut line: VItem = Line::new(ORIGIN, RIGHT).into();
    line.marks = vec![ORIGIN, RIGHT];
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(line);
    sc.play(h.anim().put_end_on(UP * 2.0));
    assert_marks(sc.get(h), &[ORIGIN, UP * 2.0]);
}

#[test]
fn shifting_parts_moves_marks() {
    let mut sc = Scene::new(SceneConfig::default());
    let g = sc.add(vgroup![marked_square(), marked_square(), marked_square()]);
    let ends = sc.resolve(g.parts(&[&[0], &[2]]));
    sc.play(ends.anim().shift(UP));
    let children = &sc.get(g).children;
    assert_marks(&children[0], &[UP, UP + RIGHT]);
    assert_marks(&children[1], &[ORIGIN, RIGHT]);
    assert_marks(&children[2], &[UP, UP + RIGHT]);
}

#[test]
fn marks_survive_create_and_style() {
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(marked_square());
    sc.play(Create::new(h).rate(linear));
    let tl = sc.finish();
    let part = tl.eval_item(h, 0.25).unwrap();
    assert!(part.points.len() < marked_square().points.len());
    assert_marks(&part, &[ORIGIN, RIGHT]);

    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(marked_square());
    let target = Circle::new(1.0).fill(BLUE, 1.0).build();
    sc.play(h.anim().color(RED));
    sc.play(h.anim().match_style(&target));
    assert_marks(sc.get(h), &[ORIGIN, RIGHT]);

    let mut v = marked_square();
    v.root_mut()
        .stroke(RED, 2.0)
        .fill(RED, 0.5)
        .match_style(&target);
    assert_marks(&v, &[ORIGIN, RIGHT]);
}

#[test]
fn growing_from_the_center_moves_marks() {
    let mut sc = Scene::new(SceneConfig::default());
    let h = sc.add(marked_square());
    sc.play(GrowFromCenter::new(h).rate(linear));
    let tl = sc.finish();
    assert_marks(&tl.eval_item(h, 0.5).unwrap(), &[ORIGIN, RIGHT * 0.5]);
}

#[test]
fn what_is_drawn_keeps_all_but_the_family() {
    let mut v = Dots::new([ORIGIN, UP]).radius(7.0).fill(RED, 0.4).build();
    v.root_mut().stroke(GREEN, 3.0).fill_rule(FillRule::EvenOdd);
    v.subpath_starts = vec![0, 1];
    (v.z_index, v.marks) = (3, vec![RIGHT]);
    v.placement = Some(Placement::Facing);
    v.pivot = Some(LEFT);
    let mut want = v.clone();
    want.marks.clear();
    v.add(Square::new(1.0).build());
    let mut out = RenderList::default();
    out.push(&v);
    assert_eq!(out.items().len(), 2);
    assert_eq!(out.items()[0], want);
}

#[test]
fn matrix_from_rows() {
    let near = |got: Vec3, want: Vec3| assert!((got - want).length() < 1e-6, "{got}");
    let apply = |mat: Mat4, p: Vec3| {
        let mut v = VItem::empty();
        v.points = vec![p];
        v.apply_matrix(mat);
        v.points[0]
    };
    let shear = [[1.0, 1.0], [0.0, 1.0]].into_matrix();
    near(apply(shear, UP), UP + RIGHT);
    near(apply(shear, RIGHT), RIGHT);
    near(apply(shear, OUT), OUT);

    let rows = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]];
    let want = Vec3::new(1.0 + 4.0 + 9.0, 4.0 + 10.0 + 18.0, 7.0 + 16.0 + 27.0);
    near(apply(rows.into_matrix(), Vec3::new(1.0, 2.0, 3.0)), want);

    let turn = Mat3::from_rotation_z(PI / 2.0);
    near(apply(turn.into_matrix(), RIGHT), UP);
    let shift = Mat4::from_translation(UP);
    assert_eq!(shift.into_matrix(), shift);

    // all of them go straight into the method
    let mut v: VItem = Line::new(ORIGIN, UP).into();
    v.apply_matrix([[1.0, 1.0], [0.0, 1.0]]).apply_matrix(turn);
    v.apply_matrix([[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    near(v.points[3], Vec3::new(-2.0, 1.0, 0.0));
}

#[test]
fn scale_opacity_reaches_the_family() {
    let style = |v: &VItem| {
        let backdrop = v.backdrop.as_ref().map(|b| b.paint.color().3);
        (v.stroke.paint.color().3, v.fill.opacity, backdrop)
    };
    let figure = || {
        let square = Square::new(1.0).fill(RED, 0.5).backdrop(BLACK, 8.0);
        vgroup![
            vgroup![square],
            Circle::new(1.0).stroke(Color(1.0, 0.0, 0.0, 0.8), 2.0)
        ]
    };
    let mut g = figure();
    g.scale_opacity(0.5).scale_opacity(0.5);
    assert_eq!(style(&g), (0.25, 0.0, None));
    assert_eq!(style(&g.children[0].children[0]), (0.25, 0.125, Some(0.25)));
    assert_eq!(style(&g.children[1]), (0.2, 0.0, None));
    assert_eq!(g.children[1].stroke.width, 2.0);

    // `k` is kept between 0 and 1
    assert_eq!(*figure().scale_opacity(3.0), figure());
    assert_eq!(figure().scale_opacity(-1.0), figure().scale_opacity(0.0));
    let mut hidden = figure();
    hidden.scale_opacity(0.0);
    assert!(
        hidden
            .family()
            .iter()
            .all(|v| !v.has_stroke() && !v.has_fill())
    );
}

#[test]
fn smooth_paths_do_not_mix_their_subpaths() {
    let path = |at: Vec3| {
        let mut v = VItem::empty();
        v.start_new_path(at);
        v.add_points_as_corners(&[at + UP, at + UP + RIGHT, at + RIGHT * 2.0]);
        v.finish_path();
        v
    };
    let (mut a, mut b) = (path(ORIGIN), path(RIGHT * 9.0));
    let mut both = VItem::empty();
    both.points = [a.points.clone(), b.points.clone()].concat();
    both.subpath_starts = vec![0, a.points.len()];
    both.make_smooth();
    a.make_smooth();
    b.make_smooth();
    assert_eq!(both.points, [a.points, b.points].concat());
}

#[test]
fn a_line_turns_half_a_turn_in_any_direction() {
    for (from, to) in [
        (RIGHT, LEFT),
        (UP, DOWN),
        (OUT, IN),
        (IN, OUT),
        (OUT + UP, IN + DOWN),
    ] {
        let mut line = Line(ORIGIN, from).build();
        line.put_start_and_end_on(ORIGIN, to);
        let end = *line.points.last().unwrap();
        assert!((end - to).length() < 1e-4, "{from} to {to}: {end}");
    }
}

#[test]
fn every_outline_is_as_wide_as_that_of_a_circle() {
    let shapes = [
        Circle(1.0).build(),
        Square(1.0).build(),
        Arc(1.0, 0.0, 1.0).build(),
        Ellipse(2.0, 1.0).build(),
        Sector(1.0, 0.0, 1.0).build(),
        Annulus(0.5, 1.0).build(),
        AnnulusSector(0.5, 1.0, 0.0, 1.0).build(),
    ];
    assert!(shapes.iter().all(|v| v.stroke == Stroke::new(WHITE, 4.0)));
}
