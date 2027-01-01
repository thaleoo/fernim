//! `NumberPlane`: axes with a grid that are ready for a plane, and the fainter lines of a grid.

use fernim_core::prelude::*;
use fernim_core::scene::FRAME_HEIGHT;

/// How wide the frame of a video of 16:9 is.
const FRAME_WIDTH: f32 = 8.0 * 16.0 / 9.0;

// children of the root, and of the grid
const GRID: usize = 0;
const X: usize = 1;
const Y: usize = 2;
const COLUMNS: usize = 0;
const ROWS: usize = 1;
const FADED_COLUMNS: usize = 2;
const FADED_ROWS: usize = 3;
// children of each axis
const TICKS: usize = 1;
const NUMBERS: usize = 2;
const TIP: usize = 3;

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

#[track_caller]
fn assert_close(a: Vec3, b: Vec3) {
    assert!((a - b).length() < 1e-4, "{a} is not {b}");
}

fn lines(axes: &Axes, group: usize) -> &[VItem] {
    &axes.root().children[GRID].children[group].children
}

/// The x of each column of a group, or the y of each row.
fn places(axes: &Axes, group: usize) -> Vec<f32> {
    let along = |v: &VItem| {
        let p = v.center();
        if group == COLUMNS || group == FADED_COLUMNS {
            p.x
        } else {
            p.y
        }
    };
    let round = |x: f32| (x * 1000.0).round() / 1000.0;
    lines(axes, group).iter().map(|v| round(along(v))).collect()
}

/// Shapes as numbers.
fn shape(_: f64, _: usize) -> VItem {
    Rectangle(0.2, 0.1).fill(WHITE, 1.0).build()
}

#[test]
fn its_coordinates_are_those_of_the_scene_and_it_covers_the_frame() {
    let plane = NumberPlane();
    assert_close(plane.c2p(0.0, 0.0), ORIGIN);
    assert_close(plane.c2p(2.0, -1.5), Vec3::new(2.0, -1.5, 0.0));
    let root = plane.root();
    assert!(root.width() >= FRAME_WIDTH);
    assert!(root.height() >= FRAME_HEIGHT);
}

#[test]
fn it_has_a_grid_and_neither_ticks_nor_tips() {
    let plane = NumberPlane();
    assert_eq!(lines(&plane, COLUMNS).len(), 17);
    assert_eq!(lines(&plane, ROWS).len(), 9);
    for axis in [X, Y] {
        let axis = &plane.root().children[axis];
        assert!(axis.children[TICKS].children.is_empty());
        assert!(axis.children[TIP].points.is_empty());
    }
    // the lines are not white, as the axes are
    let color = lines(&plane, COLUMNS)[0].stroke.paint.color();
    assert_ne!(color, WHITE);
}

#[test]
fn a_unit_stays_a_unit_with_other_ranges() {
    let plane = NumberPlane()
        .x_range(-1.0..=5.0, 1.0)
        .y_range(0.0..=2.0, 0.5);
    let (o, x, y) = (
        plane.c2p(0.0, 0.0),
        plane.c2p(1.0, 0.0),
        plane.c2p(0.0, 1.0),
    );
    assert_close(x - o, RIGHT);
    assert_close(y - o, UP);
    // the box is centered, as that of any other axes
    assert_close(plane.c2p(2.0, 1.0), ORIGIN);
}

#[test]
fn a_size_of_its_own_wins_in_any_order() {
    let before = NumberPlane().size(3.0, 2.0).x_range(0.0..=10.0, 1.0);
    let after = NumberPlane().x_range(0.0..=10.0, 1.0).size(3.0, 2.0);
    for plane in [before, after] {
        assert_close(plane.c2p(10.0, 4.0), Vec3::new(1.5, 1.0, 0.0));
    }
}

#[test]
fn other_axes_keep_their_size() {
    let axes = Axes().x_range(0.0..=1.0, 1.0);
    assert_close(axes.c2p(1.0, 0.0), RIGHT * 6.0);
}

#[test]
fn in_a_scene_it_does_what_axes_do() {
    let mut sc = scene();
    let plane = sc.add(NumberPlane());
    let dot = sc.add(Dot(ORIGIN).pin(plane.at(1.0, 1.0)));
    let v = sc.add(Vector((1.0, 0.0)).attach(plane));
    sc.play(plane.anim().apply_matrix([[2.0, 1.0], [0.0, 1.0]]));
    assert_close(sc.get(dot).center(), Vec3::new(3.0, 1.0, 0.0));
    assert_close(sc.get(plane).c2p(0.0, 1.0), UR);
    assert_close(sc.get(v).children[1].points[0], RIGHT * 2.0);
}

#[test]
fn a_change_of_range_keeps_the_box() {
    let mut sc = scene();
    let plane = sc.add(NumberPlane());
    sc.play(plane.anim().x_range(-4.0..=4.0, 1.0));
    assert_close(sc.get(plane).c2p(4.0, 0.0), RIGHT * 8.0);
}

#[test]
fn grid_stroke_shows_the_grid_with_that_stroke() {
    let axes = Axes().grid_stroke(TEAL, 3.0);
    let line = &lines(&axes, COLUMNS)[0];
    assert_eq!(line.stroke.paint, TEAL.into());
    assert_eq!(line.stroke.width, 3.0);
    // and that of the axes is another one
    assert_eq!(
        axes.root().children[X].children[0].stroke.paint,
        WHITE.into()
    );
}

#[test]
fn faded_lines_go_between_the_others() {
    let axes = Axes()
        .x_range(0.0..=3.0, 1.0)
        .y_range(0.0..=2.0, 2.0)
        .size(3.0, 2.0)
        .faded_lines(1);
    assert_eq!(places(&axes, COLUMNS), [-1.5, -0.5, 0.5, 1.5]);
    assert_eq!(places(&axes, FADED_COLUMNS), [-1.0, 0.0, 1.0]);
    assert_eq!(places(&axes, FADED_ROWS), [0.0]);

    let axes = axes.faded_lines(3);
    assert_eq!(lines(&axes, FADED_COLUMNS).len(), 9);
    assert_eq!(places(&axes, FADED_ROWS), [-0.5, 0.0, 0.5]);
    assert_eq!(lines(&axes, COLUMNS).len(), 4);
}

#[test]
fn faded_lines_also_fall_between_steps_that_do_not_divide() {
    let axes = Axes().x_range(0.0..=3.0, 1.0).size(3.0, 2.0).faded_lines(2);
    let third = [-1.167, -0.833, -0.167, 0.167, 0.833, 1.167];
    assert_eq!(places(&axes, FADED_COLUMNS), third);
}

#[test]
fn faded_lines_are_thinner_and_fainter() {
    let axes = Axes().grid_stroke(TEAL, 3.0).faded_lines(1);
    let main = &lines(&axes, ROWS)[0].stroke;
    let faded = &lines(&axes, FADED_ROWS)[0].stroke;
    assert_eq!(faded.width, main.width / 2.0);
    let (a, b) = (main.paint.color(), faded.paint.color());
    assert_eq!((a.0, a.1, a.2), (b.0, b.1, b.2));
    assert_eq!(b.3, a.3 / 2.0);
}

#[test]
fn without_faded_lines_the_grid_has_two_groups() {
    for axes in [Axes().grid(), Axes().faded_lines(2).faded_lines(0)] {
        assert_eq!(axes.root().children[GRID].children.len(), 2);
    }
}

#[test]
fn a_change_of_step_turns_a_faded_line_into_one_that_is_not() {
    let mut sc = scene();
    let axes = sc.add(Axes().x_range(0.0..=4.0, 2.0).size(4.0, 2.0).faded_lines(1));
    let there = |axes: &Axes, group: usize| places(axes, group).contains(&-1.0);
    assert!(there(sc.get(axes), FADED_COLUMNS) && !there(sc.get(axes), COLUMNS));
    sc.play(axes.anim().x_range(0.0..=4.0, 1.0).rate(linear));
    let half = {
        let tl = sc.finish();
        let mid = tl.eval_item(axes, 0.5).unwrap();
        // that of 1: a line of each kind, half seen
        let of = |group: usize| {
            let i = places(&mid, group).iter().position(|x| *x == -1.0).unwrap();
            lines(&mid, group)[i].stroke.paint.color().3
        };
        let end = tl.eval_item(axes, 1.0).unwrap();
        assert!(there(&end, COLUMNS) && !there(&end, FADED_COLUMNS));
        (of(COLUMNS), of(FADED_COLUMNS))
    };
    assert!((half.0 - 0.5).abs() < 1e-3, "{half:?}");
    assert!((half.1 - 0.25).abs() < 1e-3, "{half:?}");
}

#[test]
#[should_panic(expected = "fernim: at most 99 faded lines")]
fn too_many_faded_lines() {
    let _ = Axes().faded_lines(100);
}

#[test]
fn numbers_of_a_plane_are_off_its_lines() {
    let plane = NumberPlane().numbers_with(shape);
    let of = |axis: usize| &plane.root().children[axis].children[NUMBERS].children;
    for n in of(X) {
        let (lo, hi) = n.bounding_box().unwrap();
        assert!(hi.y < 0.0, "under the axis");
        assert!(lo.x.ceil() > hi.x, "no line goes through {lo}..{hi}");
    }
    for n in of(Y) {
        let (lo, hi) = n.bounding_box().unwrap();
        assert!(hi.x < 0.0, "to the left of the axis");
        assert!(lo.y.ceil() > hi.y, "no line goes through {lo}..{hi}");
    }
    // those of other axes are centered on their ticks
    let axes = Axes().numbers_with(shape);
    let first = &axes.root().children[X].children[NUMBERS].children[0];
    assert!((first.center().x + 6.0).abs() < 1e-4);
}

#[test]
fn numbers_of_a_plane_keep_their_place_when_the_range_changes() {
    let mut sc = scene();
    let plane = sc.add(NumberPlane().numbers_with(shape));
    sc.play(plane.anim().x_range(-4.0..=4.0, 1.0));
    let plane = sc.get(plane);
    let line = plane.c2p(1.0, 0.0).x;
    let near = plane.root().children[X].children[NUMBERS].children.iter();
    let gap = near.map(|n| line - n.right().x).filter(|gap| *gap > 0.0);
    let gap = gap.fold(f32::INFINITY, f32::min);
    assert!(gap > 0.02 && gap < 0.2, "{gap}");
}

#[test]
fn it_can_be_told_from_its_options() {
    // what it is made of is what `Axes` has, so it can be written by hand
    let made = Axes()
        .x_range(-8.0..=8.0, 1.0)
        .y_range(-4.0..=4.0, 1.0)
        .size(16.0, 8.0)
        .ticks(false)
        .tips(false)
        .grid_stroke(lines(&NumberPlane(), COLUMNS)[0].stroke.paint.clone(), 2.0);
    assert_eq!(made.root(), NumberPlane().root());
}
