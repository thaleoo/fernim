//! `column` and `row`: the children of a group that are in line.

use fernim_core::prelude::*;

/// A grid of squares of several sizes, with `columns` columns.
fn grid(sc: &mut Scene, count: usize, columns: usize) -> Handle<VItem> {
    let square = |i| Square(0.3 + 0.1 * (i % 5) as f32).into();
    let squares: Vec<VItem> = (0..count).map(square).collect();
    let squares = VItem::group(squares).arrange_in_grid(columns, 0.37);
    sc.add(squares.shift(LEFT * 3.0 + UP))
}

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

/// The children of `line`, by their position in `g`.
fn children(sc: &mut Scene, g: Handle<VItem>, line: Target<VItem>) -> Vec<usize> {
    let line = sc.resolve(line);
    let all = &sc.get(g).children;
    let position = |c: &VItem| all.iter().position(|a| a.center() == c.center());
    let line = sc.get(line).children.iter();
    line.map(|c| position(c).expect("a child of the group"))
        .collect()
}

#[test]
fn columns_go_from_left_to_right_and_rows_from_the_top() {
    let mut sc = scene();
    let g = grid(&mut sc, 14, 4);
    assert_eq!(children(&mut sc, g, g.column(0)), [0, 4, 8, 12]);
    assert_eq!(children(&mut sc, g, g.column(3)), [3, 7, 11]); // the last row has only two
    assert_eq!(children(&mut sc, g, g.row(0)), [0, 1, 2, 3]);
    assert_eq!(children(&mut sc, g, g.row(3)), [12, 13]);
}

#[test]
fn a_line_is_what_is_there_when_it_is_used() {
    let mut sc = scene();
    let g = grid(&mut sc, 6, 3);
    let first = g.column(0);
    assert_eq!(children(&mut sc, g, first.clone()), [0, 3]);
    sc.play(g.anim().rotate(PI));
    assert_eq!(children(&mut sc, g, first), [2, 5]);
    assert_eq!(children(&mut sc, g, g.row(0)), [3, 4, 5]);
    // a quarter of a turn makes a column of each row
    sc.play(g.anim().rotate(PI / 2.0));
    assert_eq!(children(&mut sc, g, g.column(1)), [0, 1, 2]);
}

#[test]
fn only_the_line_moves() {
    let mut sc = scene();
    let g = grid(&mut sc, 9, 3);
    let before = sc.get(g).clone();
    sc.play((g.column(1).anim().color(RED), g.column(2).anim().shift(UP)));
    for (i, (a, b)) in before.children.iter().zip(&sc.get(g).children).enumerate() {
        let moved = b.center() - a.center();
        let wanted = if i % 3 == 2 { UP } else { ORIGIN };
        assert!((moved - wanted).length() < 1e-5, "{i}: {moved}");
        assert_eq!(b.stroke.paint == RED.into(), i % 3 == 1, "{i}");
    }
}

#[test]
fn any_order_and_what_draws_nothing() {
    let mut sc = scene();
    let at = |x: f32, y: f32| Square(0.2).move_to((x, y));
    let empty = VItem::group(Vec::new());
    let g = sc.add(vgroup![at(2.0, 0.0), empty, at(-1.0, 1.0), at(2.0, 1.0)]);
    assert_eq!(children(&mut sc, g, g.column(0)), [2]);
    assert_eq!(children(&mut sc, g, g.column(1)), [0, 3]);
    assert_eq!(children(&mut sc, g, g.row(0)), [2, 3]);
    assert!(sc.try_resolve(g.column(2)).is_none());
}

#[test]
fn a_part_has_lines_too() {
    let mut sc = scene();
    let dots = VItem::group(vec![Dot(ORIGIN).into(); 6]).arrange_in_grid(2, 0.5);
    let g = sc.add(vgroup![Circle(3.0), dots]);
    let dots = sc.resolve(g.part(&[1]));
    sc.play(FadeOut(dots.row(1)));
    let column = sc.resolve(dots.column(1));
    assert_eq!(sc.get(column).children.len(), 3);
}

#[test]
fn a_single_line_is_one_column() {
    let mut sc = scene();
    let g = grid(&mut sc, 5, 1);
    assert_eq!(children(&mut sc, g, g.column(0)), [0, 1, 2, 3, 4]);
    // turned, so that they are in line but for the rounding
    sc.play(g.anim().rotate(PI / 2.0));
    assert_eq!(children(&mut sc, g, g.row(0)), [0, 1, 2, 3, 4]);
    let one = sc.add(vgroup![Square(1.0)]);
    assert!(sc.try_resolve(one.column(0)).is_some());
    assert!(sc.try_resolve(one.row(0)).is_some());
}

#[test]
#[should_panic(expected = "has no column 3: it has 3 columns")]
fn a_column_that_is_not_there() {
    let mut sc = scene();
    let g = grid(&mut sc, 9, 3);
    sc.play(FadeOut(g.column(3)));
}

#[test]
#[should_panic(expected = "has no row 1: it has 1 row")]
fn a_row_that_is_not_there() {
    let mut sc = scene();
    let g = grid(&mut sc, 3, 3);
    sc.play(FadeOut(g.row(1)));
}
