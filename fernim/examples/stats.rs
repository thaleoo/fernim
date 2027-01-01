//! Balls through a board, means that become a bell, curves through some points, intervals of
//! confidence and tests.
//!
//! cargo run -p fernim --features stats --example stats -- --list
//! cargo run -p fernim --features stats --example stats -- board -q preview

use fernim::prelude::*;
use fernim::stats::*;

/// Balls that go to one side or the other at each peg, and what was expected.
#[scene]
fn board(sc: &mut Scene) {
    let board = GaltonBoard(10).fits(34).on(sc);
    sc.play(FadeIn(board));
    sc.play(DropBalls(board, 120, 4).duration(11.0));
    sc.play(board.anim().shift(LEFT * 3.4));

    let axes = Axes()
        .x_range(-0.8..=10.8, 1.0)
        .y_range(0.0..=36.0, 10.0)
        .size(5.8, 4.6)
        .numbers()
        .shift(RIGHT * 3.4)
        .on(sc);
    let counts = sc.get(board).counts().to_vec();
    let counts = counts.iter().enumerate();
    let counted = counts.map(|(i, &n)| (i as f64, n as f64));
    let counted = Columns(sc.get(axes), counted).fill(YELLOW, 0.9).on(sc);
    sc.play((Create(axes), FadeIn(counted)));

    let expected = Binomial(10, 0.5).chances(0..=10);
    let expected = expected.into_iter().map(|(k, p)| (k, 120.0 * p));
    let expected = Columns(sc.get(axes), expected).fill(BLUE, 0.0);
    let expected = expected.stroke(BLUE, 5.0).on(sc);
    sc.play(Create(expected).duration(2.0));
    sc.wait(1.0);
}

/// Whatever some numbers are like, the mean of many of them is as a bell.
#[scene]
fn means(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=4.0, 1.0)
        .y_range(0.0..=2.4, 1.0)
        .size(11.0, 5.0)
        .numbers()
        .shift(DOWN * 0.6)
        .on(sc);
    let wait = Exponential(1.0);
    let mut random = Random(12);
    let mut title = Text("One number").to_edge(UP, 0.5).on(sc);
    sc.play((Create(axes), Write(title)));
    let ones = wait.samples(6000, &mut random);
    let bars = Histogram(sc.get(axes), ones, 60).density().on(sc);
    let curve = axes.plot(wait.curve()).stroke(YELLOW, 5.0).on(sc);
    sc.play(FadeIn(bars));
    sc.play(Create(curve));

    for n in [2, 5, 30] {
        let mean = |_| Summary(wait.samples(n, &mut random)).mean;
        let means: Vec<f64> = (0..6000).map(mean).collect();
        let next = Text(format!("The mean of {n}")).to_edge(UP, 0.5).on(sc);
        let bell = Normal(1.0, 1.0 / (n as f64).sqrt());
        sc.play((
            FadeTransform(title, next),
            Transform(bars, Histogram(sc.get(axes), means, 60).density()),
            Transform(curve, axes.plot(bell.curve()).stroke(YELLOW, 5.0)),
        ));
        title = next;
        sc.wait(0.8);
    }
}

/// The line that is nearest to some points, and what is left of each one.
#[scene]
fn line(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=10.0, 2.0)
        .y_range(0.0..=10.0, 2.0)
        .size(9.0, 6.0)
        .numbers()
        .on(sc);
    let mut random = Random(8);
    let noise = StudentT(5.0);
    let points: Vec<(f64, f64)> = (0..30)
        .map(|i| {
            let x = 0.4 + 0.31 * f64::from(i);
            (x, 1.5 + 0.7 * x + 0.8 * noise.sample(&mut random))
        })
        .collect();
    let map = sc.get(axes).coord_map();
    let at = |x: f64, y: f64| map.c2p(Vec3::new(x as f32, y as f32, 0.0));
    let dots = points.iter().map(|&(x, y)| Dot(at(x, y)).color(YELLOW));
    let dots = Group(dots.collect::<Vec<_>>()).on(sc);
    sc.play(Create(axes));
    sc.play(LaggedStartMap(GrowFromCenter, dots, 0.05));

    let fit = Fit(points.iter().copied());
    let line = axes.plot(fit.line()).stroke(BLUE, 6.0).on(sc);
    let left = points.iter().map(|&(x, y)| {
        let line = Line(at(x, y), at(x, fit.at(x)));
        line.stroke(RED, 3.0)
    });
    let left = Group(left.collect::<Vec<_>>()).z_index(-1);
    sc.play(Create(line));
    let words = format!("y = {:.2} x + {:.2}", fit.slope, fit.start);
    sc.play((Create(left), Write(Tex(words).move_to(at(2.6, 9.0)))));
    sc.wait(1.0);
}

/// The quartiles of three groups.
#[scene]
fn boxes(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=20.0, 5.0)
        .y_range(0.0..=4.0, 1.0)
        .size(11.0, 6.0)
        .numbers()
        .on(sc);
    sc.play(Create(axes));
    let mut random = Random(2);
    let groups = [
        (BLUE, Normal(8.0, 2.0)),
        (GREEN, Normal(11.0, 1.2)),
        (YELLOW, Exponential(0.2)),
    ];
    for (i, (color, group)) in groups.into_iter().enumerate() {
        let some = group.samples(60, &mut random);
        let place = 1.0 + i as f64;
        let one = BoxPlot(sc.get(axes), some).at(place).fill(color, 0.6);
        sc.play(FadeIn(one));
    }
    sc.wait(1.0);
}

/// Some bacteria that grow until there is no room, and three curves that try to say how. The band has
/// the real curve with a confidence of 95%.
#[scene]
fn growth(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=12.0, 2.0)
        .y_range(0.0..=12.0, 2.0)
        .size(10.0, 5.6)
        .numbers()
        .shift(DOWN * 0.6)
        .on(sc);
    let mut random = Random(21);
    let noise = Normal(0.0, 0.45);
    let real = |x: f64| 10.0 / (1.0 + (-0.9 * (x - 5.0)).exp());
    let points = (0..22).map(|i| 0.5 + 0.5 * f64::from(i));
    let points = points.map(|x| (x, (real(x) + noise.sample(&mut random)).max(0.1)));
    let points: Vec<(f64, f64)> = points.collect();
    let map = sc.get(axes).coord_map();
    let dots = points.iter().map(|&(x, y)| {
        let at = map.c2p(Vec3::new(x as f32, y as f32, 0.0));
        Dot(at).color(YELLOW)
    });
    let dots = Group(dots.collect::<Vec<_>>()).z_index(1).on(sc);
    sc.play(Create(axes));
    sc.play(LaggedStartMap(GrowFromCenter, dots, 0.05));

    let models = [
        (Model::Polynomial(1), RED),
        (Model::Exponential, ORANGE),
        (Model::Logistic, BLUE),
    ];
    let mut before = None;
    for (model, color) in models {
        let fit = CurveFit(points.iter().copied(), model);
        let range = 0.0..=12.0;
        let curve = axes.plot(fit.curve());
        let curve = curve.stroke(color, 6.0).on(sc);
        let (low, high) = fit.band(0.95);
        let band = axes.area_between(low, high, range).fill(color, 0.3).on(sc);
        let words = format!("{} quad quad R^2 = {:.3}", fit.tex(2), fit.determination);
        let words = Tex(words).font_size(40.0).to_edge(UP, 0.4).on(sc);
        if let Some((curve, band, words)) = before {
            sc.play((FadeOut(curve), FadeOut(band), FadeOut(words)));
        }
        sc.play((Create(curve), Write(words)));
        sc.play(FadeIn(band));
        sc.wait(1.0);
        before = Some((curve, band, words));
    }
    sc.wait(0.5);
}

/// Of forty intervals with a confidence of 90%, about four do not have the real mean.
#[scene]
fn confidence(sc: &mut Scene) {
    let axes = Axes()
        .x_range(0.0..=20.0, 5.0)
        .y_range(0.0..=41.0, 50.0)
        .size(11.0, 5.8)
        .numbers()
        .shift(DOWN * 0.3)
        .on(sc);
    let map = sc.get(axes).coord_map();
    let real = Normal(10.0, 4.0);
    let at = |y: f32| map.c2p(Vec3::new(10.0, y, 0.0));
    let mean = Line(at(0.0), at(41.0)).stroke(YELLOW, 4.0).on(sc);
    sc.play((Create(axes), Create(mean)));
    let mut random = Random(16);
    let (mut bars, mut held) = (Vec::new(), 0);
    for i in 1..=40 {
        let data = real.samples(10, &mut random);
        let interval = MeanInterval(data, 0.9);
        let color = if interval.holds(10.0) { BLUE } else { RED };
        held += i32::from(interval.holds(10.0));
        let bar = ErrorBar(sc.get(axes), interval).at(f64::from(i));
        bars.push(bar.radius(0.045).ends(0.1).stroke(color, 3.0).on(sc));
    }
    let bars = bars.into_iter().map(|bar| FadeIn(bar).scale(0.3));
    sc.play(LaggedStart(bars.collect::<Vec<_>>(), 0.4).duration(6.0));
    let words = Text(format!("{held} of 40 have the real mean"));
    sc.play(Write(words.to_edge(UP, 0.35)));
    sc.wait(1.2);
}

/// Whether two groups have the same mean: how far they are, among how far they would be by chance.
#[scene]
fn difference(sc: &mut Scene) {
    let mut random = Random(5);
    let groups = [
        (BLUE, Normal(5.0, 1.0), 1.0),
        (GREEN, Normal(6.1, 1.3), 2.0),
    ];
    let above = Axes()
        .x_range(0.0..=10.0, 2.0)
        .y_range(0.0..=3.0, 5.0)
        .size(9.0, 2.2)
        .numbers()
        .shift(UP * 2.2)
        .on(sc);
    sc.play(Create(above));
    let map = sc.get(above).coord_map();
    let all = groups.map(|(color, of, y)| {
        let data = of.samples(16, &mut random);
        let dots = data.iter().map(|&x| {
            let at = map.c2p(Vec3::new(x as f32, y, 0.0));
            Dot(at).color(color).opacity(0.5)
        });
        let dots = Group(dots.collect::<Vec<_>>()).on(sc);
        sc.play(LaggedStartMap(GrowFromCenter, dots, 0.05).duration(0.8));
        let mean = MeanInterval(data.iter().copied(), 0.95);
        let bar = ErrorBar(sc.get(above), mean).at(f64::from(y) - 0.45);
        sc.play(FadeIn(bar.color(color)));
        data
    });
    let [a, b] = all;
    let test = WelchTest(b, a);

    let axes = Axes()
        .x_range(-5.0..=5.0, 1.0)
        .y_range(0.0..=0.45, 1.0)
        .size(11.0, 2.8)
        .numbers()
        .shift(DOWN * 1.9)
        .on(sc);
    let curve = axes.plot(test.distribution.curve()).stroke(WHITE, 5.0);
    sc.play((Create(axes), Create(curve)));
    for part in test.rejection(0.05, -5.0..=5.0) {
        let area = axes.area(test.distribution.curve(), part);
        sc.play(FadeIn(area.fill(GRAY, 0.6)).duration(0.5));
    }
    let map = sc.get(axes).coord_map();
    let t = map.c2p(Vec3::new(test.statistic as f32, 0.0, 0.0));
    let mark = Line(t, t + UP * 1.6).stroke(RED, 5.0);
    let words = Tex(format!("t = {:.2}", test.statistic));
    let words = words.color(RED).font_size(38.0).next_to(&mark, UP, 0.12);
    sc.play((Create(mark), FadeIn(words)));
    for part in test.tails(-5.0..=5.0) {
        let area = axes.area(test.distribution.curve(), part);
        sc.play(FadeIn(area.fill(RED, 0.9)).duration(0.5));
    }
    let p = Tex(format!("p = {:.4}", test.p()));
    sc.play(Write(p.move_to(LEFT * 4.6 + DOWN * 0.8)));
    sc.wait(1.2);
}

/// A coin that fell on heads 15 times out of 20, and how likely that or something farther is.
#[scene]
fn coin(sc: &mut Scene) {
    let test = BinomialTest(15, 20, 0.5);
    let axes = Axes()
        .x_range(-1.0..=21.0, 2.0)
        .y_range(0.0..=0.2, 0.05)
        .size(11.5, 5.0)
        .numbers()
        .shift(DOWN * 0.7)
        .on(sc);
    let columns = Columns(sc.get(axes), test.distribution.chances(0..=20)).on(sc);
    let title = Text("20 tosses, 15 heads").to_edge(UP, 0.4).on(sc);
    sc.play((Create(axes), Write(title)));
    sc.play(FadeIn(columns));
    let tails = test.tails(-1.0..=21.0);
    let is_far = |k: usize| tails.iter().any(|part| part.contains(&(k as f32)));
    let far = (0..=20).filter(|k| is_far(*k));
    let red = far.map(|k| columns.part(&[k]).anim().fill(RED, 0.9));
    sc.play(red.collect::<Vec<_>>());
    let p = Tex(format!("p = {:.4}", test.p()));
    sc.play(Write(p.move_to(RIGHT * 4.2 + UP * 1.4)));
    sc.wait(1.2);
}

fn main() {
    fernim::run();
}
