//! Numbers at random: the same scene comes out each time that it is rendered.
//!
//! cargo run -p fernim --example random -- --list
//! cargo run -p fernim --example random -- walks -q preview

use fernim::prelude::*;

/// Each path takes a step in any direction, 400 times.
#[scene]
fn walks(sc: &mut Scene) {
    let mut random = Random(4);
    let colors = color_gradient(&[BLUE, TEAL, YELLOW, RED], 14, false);
    let paths = colors.into_iter().map(|color| {
        let mut place = ORIGIN;
        let steps = (0..400).map(|_| {
            place += random.direction() * 0.13;
            place
        });
        Polyline(steps.collect::<Vec<_>>()).stroke(color, 2.5)
    });
    let paths: Vec<_> = paths
        .map(|path| Create(path.on(sc)).duration(6.0).rate(linear))
        .collect();
    sc.play(paths);
    sc.wait(1.0);
}

/// What two dice add up to: the more they are thrown, the nearer to a triangle.
#[scene]
fn dice(sc: &mut Scene) {
    let mut random = Random(20);
    let chart = BarChart([0.0; 11]).names((2..=12).map(|sum| sum.to_string()));
    let chart = chart.range(0.0..=20.0, 5.0).show_values(1).on(sc);
    let title = |throws: i32| Text(format!("{throws} throws, in %")).to_edge(UP, 0.4);
    let mut thrown = title(0).on(sc);
    sc.play((Create(chart), Write(thrown)));

    let mut times = [0; 11];
    let mut total = 0;
    for throws in [10, 100, 1_000, 100_000] {
        for _ in total..throws {
            let sum = random.integer(1..=6) + random.integer(1..=6);
            times[sum as usize - 2] += 1;
        }
        total = throws;
        let percent = times.map(|n| 100.0 * f64::from(n) / f64::from(total));
        let next = title(total).on(sc);
        sc.play((chart.anim().values(percent), FadeTransform(thrown, next)));
        thrown = next;
        sc.wait(0.6);
    }
}

/// The part of the points of a square that are in its circle is a quarter of pi.
#[scene]
fn quarter_of_pi(sc: &mut Scene) {
    let mut random = Random(1);
    let place = LEFT * 3.0;
    let corner = Vec3::new(3.0, 3.0, 0.0);
    let points: Vec<Vec3> = (0..4_000).map(|_| random.point(-corner, corner)).collect();
    let is_inside = |p: &Vec3| p.length() < 3.0;

    let square = Square(6.0).move_to(place).on(sc);
    let circle = Circle(3.0).color(BLUE).move_to(place).on(sc);
    sc.play((Create(square), Create(circle)));

    let count = sc.add(ValueTracker(0.0));
    let some = points.clone();
    sc.add(Redraw(move |cx| {
        let shown = &some[..cx.value(count) as usize];
        let side = |inside: bool| {
            let here = shown.iter().filter(move |p| is_inside(p) == inside);
            Dots(here.map(|p| *p + place))
        };
        Group((
            side(true).radius(2.5).fill(YELLOW, 1.0),
            side(false).radius(2.5).fill(GRAY, 1.0),
        ))
    }));
    sc.add(Redraw(move |cx| {
        let shown = cx.value(count) as usize;
        let inside = points[..shown].iter().filter(|p| is_inside(p)).count();
        let pi = 4.0 * inside as f32 / shown.max(1) as f32;
        DecimalNumber(pi)
            .decimals(3)
            .font_size(110.0)
            .move_to(RIGHT * 3.5)
    }));
    sc.play(count.anim().value(4_000.0).duration(8.0).rate(ease_in_quad));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
