use fernim_core::prelude::*;

#[test]
fn circle_bbox_matches_radius() {
    let c: VItem = Circle::new(2.0).into();
    assert!((c.width() - 4.0).abs() < 1e-3 && (c.height() - 4.0).abs() < 1e-3);
    assert!(c.center().length() < 1e-4);
}

#[test]
fn circle_points_are_cubic() {
    let c: VItem = Circle::new(1.0).into();
    assert_eq!(c.points.len() % 4, 0);
}

#[test]
fn square_side() {
    let s: VItem = Square::new(3.0).into();
    assert!((s.width() - 3.0).abs() < 1e-5);
}

#[test]
fn line_endpoints() {
    let l: VItem = Line::new(LEFT, RIGHT).into();
    assert_eq!(l.points[0], LEFT);
    assert_eq!(*l.points.last().unwrap(), RIGHT);
}

#[test]
fn build_is_shortcut_for_into() {
    let a: VItem = Rectangle::new(2.0, 1.0).into();
    let b = Rectangle::new(2.0, 1.0).build();
    assert_eq!(a, b);
}

#[test]
fn dot_is_filled_without_stroke() {
    let d = Dot::new(UP).color(RED).build();
    assert_eq!(d.fill.opacity, 1.0);
    assert_eq!(d.stroke.width, 0.0);
    assert!((d.center() - UP).length() < 1e-4);
}

#[test]
fn annulus_has_two_subpaths() {
    let a = Annulus::new(1.0, 2.0).build();
    assert_eq!(a.subpath_ranges().len(), 2);
    assert_eq!(a.points.len() % 4, 0);
}

#[test]
fn arrow_has_shaft_and_tip() {
    let a = Arrow::new(ORIGIN, RIGHT * 3.0).build();
    assert_eq!(a.children.len(), 2);
    assert!((a.right().x - 3.0).abs() < 1e-4);
}

#[test]
fn every_builder_yields_cubic_points() {
    let items: Vec<VItem> = vec![
        Arc::new(1.0, 0.0, PI).into(),
        ArcBetweenPoints::new(LEFT, RIGHT, 1.0).into(),
        Triangle::new(1.0).into(),
        Polygon::new(vec![LEFT, RIGHT, UP]).into(),
        RoundedRectangle::new(2.0, 1.0, 0.2).into(),
        Ellipse::new(2.0, 1.0).into(),
        Sector::new(1.0, 0.0, PI / 2.0).into(),
        AnnulusSector::new(1.0, 2.0, 0.0, PI / 2.0).into(),
        Polyline::new(vec![LEFT, ORIGIN, UP]).into(),
    ];
    for it in items {
        assert!(!it.points.is_empty());
        assert_eq!(it.points.len() % 4, 0);
    }
}

fn assert_arc_ends(start: Vec3, end: Vec3, angle: f32) {
    let a: VItem = ArcBetweenPoints::new(start, end, angle).into();
    assert!(
        (a.points[0] - start).length() < 1e-4,
        "start, angle {angle}"
    );
    assert!(
        (*a.points.last().unwrap() - end).length() < 1e-4,
        "end, angle {angle}"
    );
}

#[test]
fn arc_between_points_hits_both_endpoints() {
    for angle in [PI / 2.0, -PI / 2.0, PI, -PI, 0.3, 5.0] {
        assert_arc_ends(LEFT, RIGHT, angle);
        assert_arc_ends(Vec3::new(1.0, 2.0, 0.0), Vec3::new(-2.0, 0.5, 0.0), angle);
    }
}

#[test]
fn arc_between_points_positive_angle_is_counterclockwise() {
    // LEFT -> RIGHT with a positive angle passes below (center above).
    let a: VItem = ArcBetweenPoints::new(LEFT, RIGHT, PI / 2.0).into();
    assert!(a.bottom().y < -0.1);
}

#[test]
fn arc_between_points_zero_angle_is_line() {
    assert_arc_ends(LEFT, RIGHT, 0.0);
    let a: VItem = ArcBetweenPoints::new(LEFT, RIGHT, 0.0).into();
    assert_eq!(a.points.len(), 4);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn arc_between_points_full_turn_panics() {
    let _ = ArcBetweenPoints::new(LEFT, RIGHT, TAU);
}

#[test]
#[should_panic(expected = "fernim: ")]
fn dashed_line_zero_length_panics() {
    let _ = DashedLine::new(LEFT, RIGHT).dash_length(0.0).build();
}

#[test]
#[should_panic(expected = "fernim: ")]
fn dashed_line_zero_ratio_panics() {
    let _ = DashedLine::new(LEFT, RIGHT).dash_ratio(0.0).build();
}

#[test]
#[should_panic(expected = "fernim: DashedLine has too many dashes")]
fn dashed_line_tiny_dash_panics() {
    let _ = DashedLine::new(LEFT, RIGHT).dash_length(1e-30).build();
}

#[test]
#[should_panic(expected = "fernim: DashedLine has too many dashes")]
fn dashed_line_infinite_length_panics() {
    let _ = DashedLine::new(LEFT, RIGHT * f32::INFINITY).build();
}

#[test]
#[should_panic(expected = "fernim: Polyline")]
fn polyline_too_few_vertices_panics() {
    let _ = Polyline::new(vec![ORIGIN]);
}

#[test]
#[should_panic(expected = "fernim: Annulus ")]
fn annulus_bad_radii_panics() {
    let _ = Annulus::new(2.0, 1.0);
}

#[test]
fn odd_polygons_point_up() {
    let items: [VItem; 2] = [
        Triangle::new(1.0).into(),
        RegularPolygon::new(5, 1.0).into(),
    ];
    for v in items {
        let top = v.points.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y));
        assert!((top.unwrap() - UP).length() < 1e-5, "{top:?}");
    }
}

// ---- One thing of the style at a time ----

#[test]
fn color_leaves_the_width_and_the_opacity() {
    let v = Circle::new(1.0)
        .stroke(RED, 7.0)
        .fill(RED, 0.4)
        .color(BLUE)
        .build();
    assert_eq!(v.stroke, Stroke::new(BLUE, 7.0));
    assert_eq!(v.fill, Fill::new(BLUE, 0.4));
}

#[test]
fn color_does_not_fill() {
    for v in [
        Circle::new(1.0).color(BLUE).build(),
        Square::new(1.0).color(BLUE).build(),
        Line::new(LEFT, RIGHT).color(BLUE).build(),
        FunctionGraph::new(f32::sin).color(BLUE).build(),
    ] {
        assert_eq!(v.stroke.paint, BLUE.into());
        assert!(!v.has_fill());
    }
}

#[test]
fn fill_opacity_takes_the_paint_of_the_stroke_if_there_is_none() {
    let shape = || Square::new(1.0).stroke(RED, 2.0);
    assert_eq!(shape().fill_opacity(0.5).build().fill, Fill::new(RED, 0.5));
    let filled = shape().fill(BLUE, 1.0).fill_opacity(0.5).build();
    assert_eq!(filled.fill, Fill::new(BLUE, 0.5));
    // in either order
    let a = shape().color(GREEN).fill_opacity(0.5).build();
    let b = shape().fill_opacity(0.5).color(GREEN).build();
    assert_eq!(a, b);
    assert_eq!(a.fill, Fill::new(GREEN, 0.5));
}

#[test]
fn stroke_width_leaves_the_paint() {
    let width = |v: VItem| (v.stroke.paint.color(), v.stroke.width);
    assert_eq!(
        width(Square::new(1.0).stroke_width(9.0).build()),
        (WHITE, 9.0)
    );
    let line = Line::new(LEFT, RIGHT).color(RED).stroke_width(9.0);
    assert_eq!(width(line.build()), (RED, 9.0));
    let arrow = Arrow::new(LEFT, RIGHT).stroke_width(9.0).build();
    assert_eq!(arrow.children[0].stroke.width, 9.0);
}

#[test]
fn curves_and_regions_have_them_too() {
    let axes = Axes::new();
    let curve = axes
        .plot(f32::sin)
        .color(BLUE)
        .stroke_width(6.0)
        .into_item();
    assert_eq!(curve.root().stroke, Stroke::new(BLUE, 6.0));
    let area = axes.area(f32::sin, 0.0..=1.0).color(RED).fill_opacity(0.8);
    let area = area.into_item();
    assert_eq!(area.root().fill, Fill::new(RED, 0.8));
    let tangent = axes.tangent(f32::sin, 0.0).color(YELLOW).into_item();
    assert_eq!(tangent.root().stroke, Stroke::new(YELLOW, 4.0));
}
