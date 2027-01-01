//! Matrices, tables, graphs, charts of bars and angles.
//!
//! cargo run -p fernim --example tables -- --list
//! cargo run -p fernim --example tables -- product -q preview

use fernim::prelude::*;

/// The product of two matrices, a cell after another: a row of the first by a column of the second.
#[scene]
fn product(sc: &mut Scene) {
    let (a, b) = ([[1, 2], [3, 4]], [[5, 6], [7, 8]]);
    let row = [Matrix(a), Matrix(b)].map(|m| m.font_size(60.0));
    let [left, right] = row;
    let left = left.shift(LEFT * 4.4).on(sc);
    let right = right.shift(LEFT * 1.4).on(sc);
    let equals = Tex("=").font_size(60.0).shift(RIGHT * 0.3).on(sc);
    let cells = [0, 1].map(|i| [0, 1].map(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j]));
    let result = Matrix(cells).font_size(60.0).color(YELLOW);
    let result = result.shift(RIGHT * 2.4).on(sc);
    let places = [(0, 0), (0, 1), (1, 0), (1, 1)];
    // each number comes when it is found
    sc.remove(places.map(|(i, j)| result.cell(i, j)));
    sc.play((Create(left), Create(right), FadeIn(equals)));
    sc.play(Create(result.lines()));

    for (i, j) in places {
        let sum = format!(
            "{} dot {} + {} dot {} = {}",
            a[i][0], b[0][j], a[i][1], b[1][j], cells[i][j]
        );
        let sum = Tex(sum).to_edge(DOWN, 1.0).on(sc);
        let row = SurroundingRectangle(left.row(i)).color(BLUE).on(sc);
        let column = SurroundingRectangle(right.column(j)).color(BLUE).on(sc);
        sc.play((Create(row), Create(column), Write(sum)));
        sc.play(FadeIn(result.cell(i, j)));
        sc.play(FadeOut((row, column, sum)));
    }
    sc.wait(0.5);
}

/// The values of a function in a table.
#[scene]
fn values(sc: &mut Scene) {
    let table = Table([
        ["$x$", "$x^2$", "$2^x$", "larger"],
        ["1", "1", "2", "$2^x$"],
        ["2", "4", "4", "none"],
        ["3", "9", "8", "$x^2$"],
        ["4", "16", "16", "none"],
        ["5", "25", "32", "$2^x$"],
    ]);
    let table = table.stroke(GRAY, 2.0).on(sc);
    sc.play(Create(table).duration(2.0));
    sc.play(table.row(0).anim().color(YELLOW));
    sc.play(table.column(3).anim().color(TEAL));
    let frame = SurroundingRectangle(table.row(3)).on(sc);
    sc.play(Create(frame));
    sc.play(Transform(frame, SurroundingRectangle(table.row(5))));
    sc.play(Indicate(table.cell(5, 2)));
    sc.wait(0.5);
}

/// The angles of a triangle, while one of its corners moves.
#[scene]
fn angles(sc: &mut Scene) {
    let (a, b) = (Vec3::new(-3.0, -2.0, 0.0), Vec3::new(3.0, -2.0, 0.0));
    let top = Dot((-1.0, 2.0)).color(YELLOW).on(sc);
    let sides = Redraw(move |cx| Polygon([a, b, cx.get(top).center()]).stroke(WHITE, 4.0));
    let sides = sides.on(sc);
    let angle = move |cx: &mut UpdateCx, i: usize| {
        let all = [a, b, cx.get(top).center()];
        let color = [BLUE, GREEN, RED][i];
        let angle = Angle(all[(i + 1) % 3], all[i], all[(i + 2) % 3]);
        angle.radius(0.7).color(color).fill(color, 0.4)
    };
    let arcs = [0, 1, 2].map(|i| Redraw(move |cx| angle(cx, i)).on(sc));
    let numbers = [0, 1, 2].map(|i| {
        let number = Redraw(move |cx| {
            let angle = angle(cx, i);
            let degrees = DecimalNumber(angle.value() / DEGREES).decimals(0);
            angle.label(degrees.unit("°").font_size(32.0))
        });
        number.on(sc)
    });
    sc.play((Create(sides), FadeIn(top)));
    sc.play((FadeIn(arcs), FadeIn(numbers)));
    sc.play(top.anim().move_to((2.6, 1.6)).duration(2.0));
    sc.play(top.anim().move_to((-3.0, 1.0)).duration(2.0));
    sc.wait(0.5);
}

/// A search over a graph from one of its vertices, and the same graph in three ways.
#[scene]
fn search(sc: &mut Scene) {
    let edges = [
        (0, 1),
        (0, 2),
        (1, 3),
        (1, 4),
        (2, 5),
        (4, 5),
        (4, 6),
        (5, 7),
    ];
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"].map(Tex);
    let net = Network(8, edges).labels(names).size(8.0, 5.6).on(sc);
    sc.play(Create(net).duration(2.0));
    sc.play(net.anim().layout(Layout::Spring).duration(1.5));
    sc.play(net.anim().layout(Layout::Tree(0)).duration(1.5));

    sc.play(net.vertex(0).anim().color(YELLOW));
    let found = [
        vec![(0, 1), (0, 2)],
        vec![(1, 3), (1, 4), (2, 5)],
        vec![(4, 6), (5, 7)],
    ];
    for (i, step) in found.into_iter().enumerate() {
        let color = [ORANGE, RED, PURPLE][i];
        let lit = step.into_iter().map(|(from, to)| {
            let edge = net.edge_between(from, to).anim().color(color);
            (edge, net.vertex(to).anim().color(color))
        });
        sc.play(lit.collect::<Vec<_>>());
    }
    // the edges go with it
    sc.play(
        net.vertex(5)
            .anim()
            .shift(RIGHT * 1.5 + UP)
            .rate(there_and_back)
            .duration(2.0),
    );
    sc.wait(0.5);
}

/// A chart whose values change.
#[scene]
fn bars(sc: &mut Scene) {
    let days = ["Mon", "Tue", "Wed", "Thu", "Fri"];
    let chart = BarChart([12.0, 19.0, 7.0, 15.0, 22.0])
        .names(days)
        .show_values(0);
    let chart = chart.range(0.0..=30.0, 5.0).on(sc);
    sc.play(Create(chart).duration(2.0));
    sc.play(
        chart
            .anim()
            .values([20.0, 11.0, 16.0, 28.0, 9.0])
            .duration(1.5),
    );
    sc.play(
        chart
            .anim()
            .values([14.0, 25.0, 21.0, 6.0, 18.0])
            .duration(1.5),
    );
    sc.play((chart.bar(1).anim().color(ORANGE), Indicate(chart.value(1))));
    sc.wait(0.5);
}

fn main() {
    fernim::run();
}
