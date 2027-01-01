//! The distributions against known values, and what is drawn with them.

use fernim_core::prelude::*;
use fernim_stats::{
    Beta, Binomial, BoxPlot, ChiSquared, Columns, Distribution, DropBalls, Exponential, FisherF,
    Fit, GaltonBoard, Gamma, Histogram, Normal, Poisson, StudentT, Summary, Uniform,
};

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

fn all() -> Vec<Distribution> {
    vec![
        Normal(1.0, 2.0),
        Uniform(-1.0, 3.0),
        Exponential(0.7),
        Gamma(2.5, 1.5),
        ChiSquared(4.0),
        Beta(2.0, 5.0),
        StudentT(5.0),
        FisherF(4.0, 30.0),
        Binomial(20, 0.3),
        Poisson(6.5),
    ]
}

/// From the tables that any book has.
#[test]
fn known_quantiles() {
    near(Normal(0.0, 1.0).quantile(0.975), 1.959_963_985, 1e-8);
    near(Normal(0.0, 1.0).below(-3.0), 0.001_349_898, 1e-9);
    near(StudentT(10.0).quantile(0.975), 2.228_138_852, 1e-8);
    near(ChiSquared(3.0).quantile(0.95), 7.814_727_903, 1e-8);
    near(Exponential(2.0).quantile(0.5), 2.0_f64.ln() / 2.0, 1e-12);
    near(StudentT(1.0).quantile(0.75), 1.0, 1e-9); // that of Cauchy
    near(Beta(1.0, 1.0).quantile(0.3), 0.3, 1e-12);
    assert_eq!(Binomial(10, 0.5).quantile(0.5), 5.0);
    assert_eq!(Poisson(3.0).quantile(0.9), 5.0);
}

/// What adds up to `x` is what `below` says, and the mean and the variance come out of it.
#[test]
fn the_density_adds_up() {
    for d in all() {
        let (from, to) = (d.quantile(1e-9), d.quantile(1.0 - 1e-9));
        let (n, discrete) = (200_000, d.is_discrete());
        let step = if discrete {
            1.0
        } else {
            (to - from) / f64::from(n)
        };
        let count = if discrete { (to - from) as i32 + 1 } else { n };
        let (mut sum, mut mean, mut square) = (0.0, 0.0, 0.0);
        for i in 0..count {
            let x = from + step * (f64::from(i) + if discrete { 0.0 } else { 0.5 });
            let part = d.density(x) * step;
            (sum, mean, square) = (sum + part, mean + x * part, square + x * x * part);
            if i % (count / 7 + 1) == 0 {
                let up_to = if discrete { x } else { x + step / 2.0 };
                near(sum, d.below(up_to), 1e-5);
            }
        }
        near(sum, 1.0, 1e-5);
        near(mean, d.mean(), 1e-4);
        near(square - mean * mean, d.variance(), 2e-3);
    }
}

#[test]
fn quantiles_and_below_undo_each_other() {
    for d in all() {
        for p in [0.0, 1e-6, 0.01, 0.3, 0.5, 0.9, 0.999, 1.0] {
            let x = d.quantile(p);
            if x.is_infinite() {
                assert!(p == 0.0 || p == 1.0, "{d:?} {p}");
            } else if d.is_discrete() {
                assert!(
                    d.below(x) >= p && (x == 0.0 || d.below(x - 1.0) < p),
                    "{d:?} {p}"
                );
            } else {
                near(d.below(x), p, 1e-9);
            }
        }
        assert_eq!(
            (d.below(-1e9), d.below(f64::INFINITY)),
            (d.below(-1e9).min(1e-30), 1.0)
        );
    }
    assert_eq!(Binomial(3, 0.0).quantile(0.5), 0.0);
    assert_eq!(Binomial(3, 1.0).quantile(0.5), 3.0);
    near(Binomial(10, 0.5).between(4.0, 6.0), 0.656_25, 1e-12);
    near(Binomial(10, 0.5).between(4.5, 5.5), 0.246_093_75, 1e-12);
}

#[test]
fn samples_are_of_their_distribution() {
    let mut random = Random(5);
    for d in all() {
        let some = Summary(d.samples(20_000, &mut random));
        near(some.mean, d.mean(), 5.0 * some.error());
        near(some.deviation, d.deviation(), 0.05 * d.deviation());
    }
    let same = |seed| Normal(0.0, 1.0).samples(5, &mut Random(seed));
    assert_eq!(same(1), same(1));
    assert_ne!(same(1), same(2));
}

#[test]
fn summaries_and_lines() {
    let s = Summary([4.0, 1.0, 3.0, 2.0]);
    assert_eq!((s.count, s.min, s.max, s.mean), (4, 1.0, 4.0, 2.5));
    assert_eq!(
        (s.first_quartile, s.median, s.third_quartile),
        (1.75, 2.5, 3.25)
    );
    near(s.deviation, (5.0_f64 / 3.0).sqrt(), 1e-12);
    assert_eq!(Summary([7.0]).deviation, 0.0);
    let fit = Fit([(0.0, 1.0), (1.0, 0.0), (2.0, 2.0), (3.0, 3.0)]);
    near(fit.slope, 0.8, 1e-12);
    near(fit.start, 0.3, 1e-12);
    near(fit.correlation, 0.8, 1e-12);
    near(fit.line()(2.0).into(), 1.9, 1e-6);
}

#[test]
#[should_panic(expected = "two different x")]
fn a_vertical_line_has_no_slope() {
    let _ = Fit([(1.0, 1.0), (1.0, 2.0)]);
}

#[test]
#[should_panic(expected = "the data must be finite, and there is NaN")]
fn data_must_be_finite() {
    let _ = Summary([1.0, f64::NAN]);
}

#[test]
fn a_histogram_counts() {
    let axes = Axes().x_range(0.0..=4.0, 1.0).y_range(0.0..=4.0, 1.0);
    let data = [0.0, 0.5, 1.0, 3.9, 4.0, 7.0, -1.0];
    let bars = Histogram(&axes, data, 4);
    assert_eq!(bars.heights(), [2.0, 1.0, 0.0, 2.0]);
    let bars = bars.build();
    assert_eq!(bars.children.len(), 4);
    let first = &bars.children[0];
    assert!((first.points[4] - axes.c2p(0.0, 2.0)).length() < 1e-4);
    assert!((first.right().x - axes.c2p(1.0, 0.0).x).abs() < 1e-4);
    // out of 7
    let dense = Histogram(&axes, data, 2).range(0.0..=1.0).density();
    assert_eq!(dense.heights(), [1.0 / 3.5, 2.0 / 3.5]);
}

#[test]
fn a_histogram_and_columns_change_into_others() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = sc.add(Axes().x_range(0.0..=6.0, 1.0).y_range(0.0..=1.0, 0.5));
    let one = Columns(sc.get(axes), Binomial(5, 0.5).chances(0..=5)).on(&mut sc);
    sc.play(Create(one));
    let other = Columns(sc.get(axes), Binomial(5, 0.9).chances(0..=5)).width(1.0);
    let end = other.clone().build();
    sc.play(Transform(one, other));
    assert_eq!(sc.get(one).children.len(), 6);
    let (a, b) = (sc.get(one).children[4].top(), end.children[4].top());
    assert!((a - b).length() < 1e-4);
}

#[test]
fn a_box_leaves_out_what_is_far() {
    let axes = Axes().x_range(0.0..=20.0, 5.0).y_range(0.0..=2.0, 1.0);
    let plot = BoxPlot(&axes, [1.0, 2.0, 3.0, 4.0, 5.0, 18.0])
        .at(1.0)
        .build();
    let [around, median, whiskers, far] = &plot.children[..] else {
        panic!("{plot:?}");
    };
    let x = |v: &VItem| {
        (
            axes.p2c(v.left()).unwrap().0,
            axes.p2c(v.right()).unwrap().0,
        )
    };
    let is = |got: (f32, f32), a: f32, b: f32| {
        assert!(
            (got.0 - a).abs() < 1e-3 && (got.1 - b).abs() < 1e-3,
            "{got:?}"
        );
    };
    is(x(around), 2.25, 4.75);
    is(x(median), 3.5, 3.5);
    is(x(whiskers), 1.0, 5.0);
    assert_eq!(far.children.len(), 1);
    assert!((far.children[0].center() - axes.c2p(18.0, 1.0)).length() < 1e-4);
    // all the same
    let flat = BoxPlot(&axes, [3.0; 4]).build();
    assert!(
        flat.family()
            .iter()
            .all(|v| v.points.iter().all(|p| p.is_finite()))
    );
}

#[test]
fn the_balls_end_in_the_bins() {
    let mut sc = Scene::new(SceneConfig::default());
    let board = GaltonBoard(6).on(&mut sc);
    sc.play(FadeIn(board));
    sc.play(DropBalls(board, 60, 3).duration(5.0));
    let first = sc.get(board).counts().to_vec();
    assert_eq!(first.iter().sum::<usize>(), 60);
    sc.play(board.anim().shift(RIGHT * 2.0).scale(0.5));
    sc.play(DropBalls(board, 40, 4).duration(5.0));
    let end = sc.get(board);
    assert_eq!(end.counts().iter().sum::<usize>(), 100);
    assert!(first.iter().zip(end.counts()).all(|(a, b)| a <= b));

    // each ball is in its bin, over the floor, and none is over another
    let (balls, bins) = (&end.root().children[2].children, &end.root().children[1]);
    assert_eq!(balls.len(), 100);
    let width = bins.width() / 7.0;
    let mut seen = vec![0; 7];
    for (i, ball) in balls.iter().enumerate() {
        assert!(ball.bottom().y > bins.bottom().y - 1e-3 && ball.top().y < bins.top().y);
        let bin = ((ball.center().x - bins.left().x) / width).floor() as usize;
        seen[bin] += 1;
        for other in &balls[..i] {
            let apart = (ball.center() - other.center()).length();
            assert!(apart > ball.width() * 0.99, "{apart} {}", ball.width());
        }
    }
    assert_eq!(seen, end.counts());

    // on the way none of them jumps
    let tl = sc.finish();
    let at = |t: f32| tl.eval_item(board, t).unwrap().root().children[2].clone();
    let mut last = at(1.0);
    for i in 1..=600 {
        let now = at(1.0 + 5.0 * i as f32 / 600.0);
        for (a, b) in last.children.iter().zip(&now.children) {
            let moved = (a.center() - b.center()).length();
            assert!(moved < 0.35, "{moved}");
        }
        last = now;
    }
}

#[test]
fn all_to_one_side() {
    let mut sc = Scene::new(SceneConfig::default());
    let board = GaltonBoard(3).chance(1.0).on(&mut sc);
    sc.play(DropBalls(board, 5, 0));
    assert_eq!(sc.get(board).counts(), [0, 0, 0, 5]);
}

/// The walls of the board and the lines of a box go up or to the side, and none joins two of them.
#[test]
fn lines_are_straight() {
    let axes = Axes();
    let items = [
        GaltonBoard(6).root().children[1].clone(),
        BoxPlot(&axes, (0..40).map(f64::from)).into_item(),
        Histogram(&axes, (0..40).map(f64::from), 5).into_item(),
    ];
    let mut count = 0;
    for v in items.iter().flat_map(VItem::family) {
        for range in v.subpath_ranges() {
            let points = &v.points[range];
            assert_eq!(points.len() % 4, 0);
            for curve in points.chunks(4) {
                let along = curve[3] - curve[0];
                let third = curve[0].lerp(curve[3], 1.0 / 3.0);
                if curve[1].distance(third) < 1e-4 {
                    assert!(along.x.abs() < 1e-3 || along.y.abs() < 1e-3, "{along}");
                    count += 1;
                }
            }
        }
    }
    // 8 walls and the floor, and those of the box and of the bars
    assert!(count > 9 + 8 + 5 * 4, "{count}");
}

#[test]
fn a_curve_outlives_its_distribution() {
    let curves = [0.0, 1.0].map(|mean| Normal(mean, 1.0).curve());
    assert_eq!(curves[0](0.0), curves[1](1.0));
    let line = Fit([(0.0, 1.0), (1.0, 3.0)]).line();
    near(line(2.0).into(), 5.0, 1e-5);
}
