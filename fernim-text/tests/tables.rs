//! `Matrix`, `Table` and `BarChart`.

use fernim_core::prelude::*;
use fernim_text::{
    BarChart, BarChartAnimExt, BarChartHandleExt, Cell, Matrix, Table, TableHandleExt, Tex, Text,
};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn scene() -> Scene {
    Scene::new(SceneConfig::default())
}

fn message(f: impl FnOnce()) -> String {
    let e = catch_unwind(AssertUnwindSafe(f)).expect_err("it has to panic");
    match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e.downcast::<&str>().unwrap().to_string(),
    }
}

/// The paint of the first thing drawn in `v`.
fn paint(v: &VItem) -> Paint {
    let mut v = v;
    while v.points.is_empty() {
        v = &v.children[0];
    }
    v.fill.paint.clone()
}

#[test]
fn a_matrix_is_centered_with_its_columns_apart() {
    let m = Matrix([["1", "x + y + z"], ["2", "3"]]).into_item();
    assert_eq!(m.size(), (2, 2));
    assert!(m.root().center().length() < 1e-3);
    let cells = &m.root().children[0].children;
    assert!((cells[0].center().x - cells[2].center().x).abs() < 1e-3);
    assert!((cells[1].center().x - cells[3].center().x).abs() < 1e-3);
    assert!((cells[1].left().x - cells[0].right().x) > 0.5);
    assert!(cells[0].center().y > cells[2].center().y);
    // the brackets are around them
    let brackets = &m.root().children[1].children;
    assert!(brackets[0].right().x < cells[0].left().x);
    assert!(brackets[1].left().x > cells[1].right().x);
    assert!(brackets[0].top().y > cells[0].top().y);
}

#[test]
fn a_matrix_can_have_other_brackets() {
    let count = |open: &str| {
        let m = Matrix([[1]]).brackets(open).into_item();
        m.root().children[1].children.len()
    };
    assert_eq!(["[", "(", "|", ""].map(count), [2, 2, 2, 0]);
    assert!(message(|| drop(Matrix([[1]]).brackets("<"))).contains("got \"<\""));
}

#[test]
fn rows_columns_and_cells_are_parts() {
    let mut sc = scene();
    let m = sc.add(Matrix([[1, 2, 3], [4, 5, 6]]));
    sc.play(m.row(1).anim().color(RED));
    sc.play(m.column(2).anim().color(BLUE));
    sc.play(m.cell(0, 1).anim().color(GREEN).shift(UP * 2.0));
    // a cell that goes away is still in its row
    sc.play(m.row(0).anim().scale(0.5));
    let v = sc.get(m).root().clone();
    let paints = v.children[0].children.iter().map(paint);
    let expected = [WHITE, GREEN, BLUE, RED, RED, BLUE].map(Paint::from);
    assert_eq!(paints.collect::<Vec<_>>(), expected);
    let lost = message(|| sc.play(m.cell(2, 0).anim().color(RED)));
    assert!(
        lost.contains("there is no cell (2, 0) in 2 rows and 3 columns"),
        "{lost}"
    );
    let lost = message(|| sc.play(m.row(2).anim().color(RED)));
    assert!(lost.contains("it has 2 rows"), "{lost}");
    let lost = message(|| sc.play(m.column(3).anim().color(RED)));
    assert!(lost.contains("it has 3 columns"), "{lost}");
}

#[test]
fn a_hidden_cell_can_come_later() {
    let mut sc = scene();
    let m = Matrix([[1, 2]]).on(&mut sc);
    sc.remove([m.cell(0, 0), m.cell(0, 1)]);
    sc.play(Create(m.lines()));
    sc.play(FadeIn(m.cell(0, 1)));
    let tl = sc.finish();
    let seen = |t: f32| {
        let items = tl.frame_at(t).unwrap().items;
        items.iter().filter(|v| v.fill.opacity > 0.5).count()
    };
    assert_eq!((seen(0.9), seen(1.99)), (0, 1));
}

#[test]
fn the_texts_of_a_row_are_on_a_line() {
    let table = Table([["age", "Tab", "$x$"], ["1", "2", "3"]]).into_item();
    let cells = &table.root().children[0].children;
    // the feet of "T" and of "x" are at the same height, whatever hangs from "g"
    assert!((cells[1].bottom().y - cells[2].bottom().y).abs() < 0.02);
    assert!(cells[0].bottom().y < cells[1].bottom().y - 0.05);
}

#[test]
fn a_table_has_its_lines_between_the_cells() {
    let table = Table([["a", "b"], ["c", "d"], ["e", "f"]]);
    let lines = table.clone().into_item().root().children[1].clone();
    assert_eq!(lines.children.len(), 2 + 1);
    let framed = table.border().into_item();
    assert_eq!(framed.root().children[1].children.len(), 4 + 3);
    assert!(framed.root().center().length() < 1e-3);
}

#[test]
fn a_cell_can_be_an_item() {
    let ball = Circle(1.0).fill(RED, 1.0).build();
    let table = Table([
        [Cell::from(ball), "a circle".into()],
        [Tex("pi").into(), 2.5.into()],
    ]);
    let v = table.into_item();
    assert!((v.root().children[0].children[0].height() - 2.0).abs() < 1e-3);
    let rows = [["a"].map(Text), ["b"].map(Text)];
    assert_eq!(Table(rows).into_item().size(), (2, 1));
}

#[test]
fn a_wrong_table_says_why() {
    let none: [[i32; 0]; 0] = [];
    assert!(message(|| drop(Matrix(none))).contains("a matrix needs at least one cell"));
    let rows = || drop(Table([vec![1, 2], vec![3]]));
    let why = message(rows);
    assert!(
        why.contains("the row 1 has 1 cells and the first one 2"),
        "{why}"
    );
    let why = message(|| drop(Matrix([["x^"]]).into_item()));
    assert!(why.contains("cannot typeset the cell \"x^\""), "{why}");
}

#[test]
fn the_axis_of_a_chart_ends_at_a_round_number() {
    let ticks = |values: &[f64]| {
        let chart = BarChart(values.iter().copied()).into_item();
        // two axes, and then the ticks
        chart.root().children[1].children.len() - 2
    };
    assert_eq!(ticks(&[3.0, 22.0]), 6); // 0, 5... 25
    assert_eq!(ticks(&[0.3]), 4); // 0, 0.1, 0.2, 0.3
    assert_eq!(ticks(&[-1.0, 4.0]), 6); // -1, 0... 4
    assert_eq!(ticks(&[0.0]), 6);
    assert!(ticks(&[1e-9]) > 1 && ticks(&[1e12]) > 1);
}

#[test]
fn the_bars_go_to_their_values() {
    let mut sc = scene();
    let chart = BarChart([1.0, 2.0]).range(-5.0..=5.0, 1.0).size(4.0, 5.0);
    let chart = sc.add(chart.show_values(1).bar_width(0.5));
    let bar = |sc: &Scene, i: usize| sc.get(chart).root().children[0].children[i].clone();
    assert!((bar(&sc, 1).height() - 1.0).abs() < 1e-3 && (bar(&sc, 1).width() - 1.0).abs() < 1e-3);
    sc.play(chart.anim().shift(UP).scale(2.0));
    sc.play(chart.anim().values([4.0, -3.0]));
    assert!((bar(&sc, 0).height() - 4.0).abs() < 1e-3);
    let down = bar(&sc, 1);
    assert!((down.top().y - 1.0).abs() < 1e-3 && (down.bottom().y + 2.0).abs() < 1e-3);
    // the number is under a bar that goes down
    let v = sc.get(chart).root().clone();
    assert!(v.children[4].children[1].top().y < down.bottom().y);
    assert_eq!(sc.get(chart).values(), [4.0, -3.0]);
    let lost = message(|| sc.play(chart.anim().values([1.0])));
    assert!(
        lost.contains("a bar chart of 2 bars needs as many values, got 1"),
        "{lost}"
    );
}

#[test]
fn what_was_painted_stays_when_the_values_change() {
    let mut sc = scene();
    let chart = BarChart([1.0, 2.0]).names(["a", "b"]).show_values(0);
    let chart = sc.add(chart.range(0.0..=9.0, 1.0));
    sc.play((
        chart.bar(0).anim().color(RED),
        chart.value(0).anim().color(PINK),
    ));
    sc.play(chart.name(1).anim().color(TEAL));
    sc.play(chart.anim().values([7.0, 8.0]));
    let v = sc.get(chart).root().clone();
    assert_eq!(paint(&v.children[0].children[0]), RED.into());
    assert_eq!(paint(&v.children[4].children[0]), PINK.into());
    assert_eq!(paint(&v.children[4].children[1]), WHITE.into());
    assert_eq!(paint(&v.children[3].children[1]), TEAL.into());
}

#[test]
fn a_wrong_chart_says_why() {
    let none: [f64; 0] = [];
    assert!(message(|| drop(BarChart(none))).contains("at least one value"));
    assert!(message(|| drop(BarChart([f64::NAN]))).contains("must be finite"));
    let names = || drop(BarChart([1.0, 2.0]).names(["a"]));
    assert!(message(names).contains("a name for each of its 2 bars, got 1"));
    let range = || drop(BarChart([1.0]).range(2.0..=1.0, 1.0));
    assert!(message(range).contains("cannot go from 2 to 1"));
}
