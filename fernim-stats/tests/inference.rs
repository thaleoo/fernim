//! Curves, intervals and tests, against what SciPy gives with the same data.

use fernim_core::prelude::*;
use fernim_stats::*;

#[track_caller]
fn near(a: f64, b: f64) {
    let by = 1e-7 * b.abs().max(1e-3);
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

/// How near they are, for a number that is far from 1.
#[track_caller]
fn times(a: f64, b: f64) {
    assert!((a / b - 1.0).abs() < 1e-8, "{a} is not {b}");
}

#[test]
fn far_tails() {
    times(ChiSquared(3.0).above(80.0), 3.069_277_486_172_416_6e-17);
    times(StudentT(9.0).above(40.0), 9.491_499_224_669_911e-12);
    times(Gamma(2.5, 1.5).above(60.0), 5.351_088_245_355_147e-37);
    times(Beta(2.0, 5.0).above(0.97), 1.421_55e-7);
    times(Binomial(20, 0.3).above(17.0), 3.773_088_142_370_997e-8);
    times(Poisson(6.5).above(30.0), 3.632_126_440_685_866_5e-12);
    times(FisherF(3.0, 8.0).above(400.0), 4.721_056_777_997_285e-9);
    times(Normal(0.0, 1.0).below(-10.0), 7.619_853_024_160_47e-24);
    for of in [
        Normal(1.0, 2.0),
        Uniform(0.0, 3.0),
        Binomial(9, 0.4),
        Poisson(2.0),
    ] {
        for x in [-1.0, 0.0, 0.5, 2.0, 9.0, 20.0] {
            near(of.above(x) + of.below(x), 1.0);
        }
        assert!(of.above(f64::NAN).is_nan());
    }
}

#[test]
fn the_distribution_of_fisher() {
    let f = FisherF(3.0, 8.0);
    near(f.density(1.7), 0.195_629_678_002_740_56);
    near(f.below(1.7), 0.756_303_185_106_448_1);
    near(f.quantile(0.95), 4.066_180_551_351_16);
    near(f.mean(), 4.0 / 3.0);
    near(f.variance(), 8.0 / 3.0);
    assert_eq!(
        (f.below(-1.0), f.density(-1.0), f.below(f64::INFINITY)),
        (0.0, 0.0, 1.0)
    );
    assert!(FisherF(2.0, 2.0).mean().is_infinite() && FisherF(2.0, 4.0).variance().is_infinite());
}

/// The numbers, their errors, R², the deviation, and half of each band at 2.5.
struct Known<const N: usize> {
    numbers: [f64; N],
    errors: [f64; N],
    rest: [f64; 4],
}

#[track_caller]
fn check<const N: usize>(points: &[(f64, f64)], fit: &CurveFit, known: &Known<N>) {
    // up to what an iteration leaves, which is less than anybody needs
    let near = |a: f64, b: f64| {
        assert!(
            (a - b).abs() < 1e-5 * b.abs().max(0.1),
            "{a} is not {b} of {fit:?}"
        );
    };
    assert_eq!((fit.numbers.len(), fit.freedom), (N, points.len() - N));
    for i in 0..N {
        near(fit.numbers[i], known.numbers[i]);
        near(fit.errors[i], known.errors[i]);
    }
    let [determination, deviation, band, own] = known.rest;
    near(fit.determination, determination);
    near(fit.deviation, deviation);
    let half = |low: f32, high: f32| f64::from(high - low) / 2.0;
    let (low, high) = fit.band(0.95);
    near(half(low(2.5), high(2.5)), band);
    let (low, high) = fit.point_band(0.95);
    near(half(low(2.5), high(2.5)), own);
    let middle = f64::from(low(2.5) + high(2.5)) / 2.0;
    near(middle, fit.at(2.5));
    near(fit.curve()(2.5).into(), fit.at(2.5));
}

fn from_0<const N: usize>(heights: [f64; N]) -> Vec<(f64, f64)> {
    let heights = heights.into_iter().enumerate();
    heights.map(|(x, y)| (x as f64, y)).collect()
}

#[test]
fn an_exponential_and_a_parabola() {
    let points = from_0([1.1, 1.4, 2.4, 3.1, 5.2, 7.6]);
    let known = Known {
        numbers: [0.989_360_486_9, 0.408_218_119_1],
        errors: [0.073_553_853_3, 0.016_951_510_1],
        rest: [
            0.995_643_327_1,
            0.184_440_651_6,
            0.265_412_809,
            0.576_783_716_6,
        ],
    };
    let points_of = || points.iter().copied();
    check(&points, &CurveFit(points_of(), Model::Exponential), &known);
    // and the same one written by hand
    let own = CurveFit::of(points_of(), [1.0, 0.1], |x, p| p[0] * (p[1] * x).exp());
    check(&points, &own, &known);
    let known = Known {
        numbers: [1.167_857_142_9, -0.056_071_428_6, 0.266_071_428_6],
        errors: [0.218_137_984_9, 0.205_186_850_7, 0.039_391_084],
        rest: [
            0.994_435_889_6,
            0.240_683_550_5,
            0.481_114_167_7,
            0.904_527_145_2,
        ],
    };
    check(
        &points,
        &CurveFit(points_of(), Model::Polynomial(2)),
        &known,
    );
}

#[test]
fn a_power_and_a_logarithm() {
    let points = [
        (1.0, 2.1),
        (2.0, 3.3),
        (3.0, 4.1),
        (5.0, 5.8),
        (8.0, 7.9),
        (13.0, 10.6),
    ];
    let known = Known {
        numbers: [2.094_450_15, 0.633_445_467_8],
        errors: [0.034_103_964_6, 0.007_538_864_8],
        rest: [
            0.999_590_296_8,
            0.071_644_248_9,
            0.102_406_91,
            0.223_729_477_7,
        ],
    };
    check(&points, &CurveFit(points, Model::Power), &known);
    let known = Known {
        numbers: [1.231_187_258_4, 3.282_901_818_9],
        errors: [0.632_414_368_1, 0.397_585_887_5],
        rest: [
            0.944_582_607_9,
            0.833_239_198_1,
            1.054_386_024_6,
            2.542_390_196,
        ],
    };
    check(&points, &CurveFit(points, Model::Logarithm), &known);
}

#[test]
fn curves_that_bend() {
    let points = from_0([0.4, 0.7, 1.9, 3.8, 6.4, 8.3, 9.1, 9.8, 9.7]);
    let known = Known {
        numbers: [9.875_300_183_1, 1.030_997_109_7, 3.423_697_366_9],
        errors: [0.088_919_102_7, 0.033_593_997, 0.038_327_119_9],
        rest: [
            0.999_345_568_9,
            0.115_638_269_7,
            0.186_775_423_1,
            0.339_042_071_1,
        ],
    };
    let of = |points: &[(f64, f64)], model| CurveFit(points.iter().copied(), model);
    check(&points, &of(&points, Model::Logistic), &known);
    let points = from_0([0.1, 0.5, 1.8, 3.9, 5.1, 4.2, 1.7, 0.6, 0.2]);
    let known = Known {
        numbers: [5.162_444_146_9, 4.030_861_225_5, 1.388_021_597_9],
        errors: [0.092_199_826_7, 0.028_623_01, 0.028_630_712_4],
        rest: [
            0.997_140_367_6,
            0.118_068_533_3,
            0.211_736_313_4,
            0.358_186_235_5,
        ],
    };
    check(&points, &of(&points, Model::Bell), &known);
    let points = from_0([1.0, 2.7, 3.1, 1.9, 0.2, -0.9, -0.3, 1.4, 2.9]);
    let known = Known {
        numbers: [
            2.022_968_125_3,
            0.924_821_098_7,
            -0.052_256_006_1,
            1.125_438_204_5,
        ],
        errors: [
            0.018_513_358_6,
            0.003_150_272_3,
            0.014_419_278_3,
            0.013_067_397_5,
        ],
        rest: [
            0.999_585_037_6,
            0.037_362_195_7,
            0.060_254_340_1,
            0.113_378_847_1,
        ],
    };
    check(&points, &of(&points, Model::Sine), &known);
}

/// From curves that are known, also when they go down or are under 0.
#[test]
fn a_curve_finds_itself() {
    type Curve = fn(f64) -> f64;
    let curves: [(Model, &[f64], Curve); 10] = [
        (Model::Polynomial(3), &[-2.0, 0.5, 1.5, -0.2], |x| {
            -2.0 + 0.5 * x + 1.5 * x * x - 0.2 * x * x * x
        }),
        (Model::Exponential, &[-3.0, -0.8], |x| {
            -3.0 * (-0.8 * x).exp()
        }),
        (Model::Exponential, &[40.0, -2.5], |x| {
            40.0 * (-2.5 * x).exp()
        }),
        (Model::Power, &[2.0, -1.5], |x| 2.0 * x.powf(-1.5)),
        (Model::Logarithm, &[1.0, -4.0], |x| 1.0 - 4.0 * x.ln()),
        (Model::Logistic, &[-6.0, 1.5, 3.0], |x| {
            -6.0 / (1.0 + (-1.5 * (x - 3.0)).exp())
        }),
        (Model::Logistic, &[80.0, -2.0, 5.0], |x| {
            80.0 / (1.0 + (2.0 * (x - 5.0)).exp())
        }),
        (Model::Bell, &[-2.0, 7.0, 0.8], |x| {
            -2.0 * (-((x - 7.0) / 0.8).powi(2) / 2.0).exp()
        }),
        (Model::Sine, &[3.0, 4.0, 1.0, -20.0], |x| {
            3.0 * (4.0 * x + 1.0).sin() - 20.0
        }),
        (Model::Sine, &[0.2, 0.7, -2.0, 5.0], |x| {
            0.2 * (0.7 * x - 2.0).sin() + 5.0
        }),
    ];
    let mut random = Random(7);
    for (model, numbers, curve) in curves {
        let mut points = |noise: f64| -> Vec<(f64, f64)> {
            let x = (1..=60).map(|i| f64::from(i) / 6.0);
            x.map(|x| (x, curve(x) + noise * Normal(0.0, 1.0).sample(&mut random)))
                .collect()
        };
        let fit = CurveFit(points(0.0), model);
        for (a, b) in fit.numbers.iter().zip(numbers) {
            assert!(
                (a - b).abs() < 1e-6 * b.abs().max(1.0),
                "{fit:?} is not {numbers:?}"
            );
        }
        assert!(fit.determination > 1.0 - 1e-9);
        // with some noise it is as far as its errors say
        let fit = CurveFit(points(0.02), model);
        for i in 0..numbers.len() {
            assert!(
                fit.number(i, 0.9999).holds(numbers[i]),
                "{fit:?} is not {numbers:?}"
            );
        }
    }
}

#[test]
fn intervals() {
    let weights = [4.9, 5.1, 5.0, 5.3, 4.8, 5.2];
    let mean = MeanInterval(weights, 0.95);
    near(mean.from, 4.853_668_569_301_967);
    near(mean.to, 5.246_331_430_698_032);
    let deviation = DeviationInterval(weights, 0.95);
    near(deviation.value, 0.187_082_869_338_697);
    near(deviation.from, 0.116_778_624_127);
    near(deviation.to, 0.458_842_062_358);
    let share = ShareInterval(540, 1000, 0.95);
    near(share.from, 0.509_015_286_202_262);
    near(share.to, 0.570_678_573_118_893);
    let none = ShareInterval(0, 20, 0.95);
    assert_eq!((none.value, none.from), (0.0, 0.0));
    assert!(none.to > 0.1 && ShareInterval(20, 20, 0.95).to == 1.0);
    let (a, b) = welch_data();
    let apart = DifferenceInterval(a, b, 0.95);
    near(apart.from, 0.655_712_327_232_812_5);
    near(apart.to, 2.955_716_244_195_756);
    assert!(apart.holds(1.0) && !apart.holds(0.0));
}

fn welch_data() -> ([f64; 5], [f64; 7]) {
    let b = [12.9, 13.1, 14.0, 12.2, 13.6, 12.7, 13.3];
    ([14.1, 15.2, 13.8, 16.0, 15.5], b)
}

/// It is what the word confidence says: of many intervals, so many have the real one.
#[test]
fn as_many_as_the_confidence_says() {
    let mut random = Random(11);
    let real = Normal(3.0, 2.0);
    let mut held = [0; 3];
    for _ in 0..2000 {
        let data = real.samples(8, &mut random);
        let data = || data.iter().copied();
        held[0] += usize::from(MeanInterval(data(), 0.9).holds(3.0));
        held[1] += usize::from(DeviationInterval(data(), 0.9).holds(2.0));
        // and a test rejects what is true as many times as its level
        held[2] += usize::from(TTest(data(), 3.0).rejects(0.1));
    }
    let [mean, deviation, rejected] = held.map(|n| n as f64 / 2000.0);
    assert!((mean - 0.9).abs() < 0.02, "{mean}");
    assert!((deviation - 0.9).abs() < 0.02, "{deviation}");
    assert!((rejected - 0.1).abs() < 0.02, "{rejected}");
}

#[test]
fn a_bootstrap_is_as_the_interval_of_a_mean() {
    let data = Normal(10.0, 3.0).samples(400, &mut Random(2));
    let mean = |data: &[f64]| data.iter().sum::<f64>() / data.len() as f64;
    let own = Bootstrap(data.iter().copied(), 0.95, 4000, &mut Random(3), mean);
    let known = MeanInterval(data, 0.95);
    assert!((own.value - known.value).abs() < 1e-9);
    assert!((own.from - known.from).abs() < 0.03 && (own.to - known.to).abs() < 0.03);
}

#[test]
fn tests_of_means() {
    let one = TTest([4.7, 4.9, 4.6, 5.0, 4.8, 4.7], 5.0);
    near(one.statistic, -3.605_551_275_463_974_5);
    near(one.p(), 0.015_452_621_285_895_245);
    near(one.less().p(), 0.015_452_621_285_895_245 / 2.0);
    near(one.more().p(), 1.0 - 0.015_452_621_285_895_245 / 2.0);
    let (a, b) = welch_data();
    let two = WelchTest(a, b);
    near(two.statistic, 3.801_679_996_034_563_3);
    near(two.p(), 0.008_227_086_772_427_441);
    let before_after = [(5.0, 4.0), (7.0, 6.5), (8.0, 6.0), (6.0, 6.5), (9.0, 7.0)];
    let pairs = PairedTTest(before_after);
    near(pairs.statistic, -2.108_185_106_778_919_7);
    near(pairs.p(), 0.102_700_427_495_511_81);
    let plants = [
        vec![4.2, 4.5, 4.1],
        vec![5.1, 5.6, 5.3],
        vec![4.4, 4.0, 4.6],
    ];
    let groups = Anova(plants);
    near(groups.statistic, 16.066_666_666_666_645);
    near(groups.p(), 0.003_895_286_824_769_941_6);
    let changes = VarianceTest(a, b);
    near(changes.statistic, 2.495_528_455_284_549);
    near(changes.p(), 0.304_108_604_730_061_5);
}

#[test]
fn tests_of_counts() {
    near(BinomialTest(16, 20, 0.5).p(), 0.011_817_932_128_906_25);
    near(BinomialTest(4, 20, 0.5).p(), 0.011_817_932_128_906_25);
    near(BinomialTest(10, 20, 0.5).p(), 1.0);
    near(BinomialTest(20, 20, 0.5).more().p(), 0.5_f64.powi(20));
    let die = ChiSquaredTest([22.0, 17.0, 20.0, 26.0, 22.0, 13.0].map(|n| (n, 20.0)));
    near(die.p(), 0.403_798_457_104_207_8);
    let table = IndependenceTest([[20.0, 30.0, 25.0], [30.0, 20.0, 15.0]]);
    near(table.statistic, 5.815_384_615_384_616);
    near(table.p(), 0.054_601_588_257_327_68);
    let points = [
        (1.0, 2.1),
        (2.0, 6.9),
        (3.0, 3.5),
        (4.0, 7.2),
        (5.0, 5.9),
        (6.0, 9.1),
    ];
    near(CorrelationTest(points).p(), 0.091_097_442_383_298_85);
}

/// The columns of a coin that are as far as what came out.
#[test]
fn the_tails_of_a_coin() {
    let far = |test: Test| -> Vec<i32> {
        let parts = test.tails(-1.0..=21.0);
        let is_far = |k: &i32| parts.iter().any(|part| part.contains(&(*k as f32)));
        (0..=20).filter(is_far).collect()
    };
    let both = [0, 1, 2, 3, 4, 16, 17, 18, 19, 20];
    assert_eq!(far(BinomialTest(16, 20, 0.5)), both);
    assert_eq!(far(BinomialTest(4, 20, 0.5)), both);
    assert_eq!(far(BinomialTest(4, 20, 0.5).less()), both[..5]);
    assert_eq!(far(BinomialTest(17, 20, 0.7).more()), [17, 18, 19, 20]);
    // where it is rejected and p say the same
    for (yes, probability) in (0..=20).flat_map(|k| [(k, 0.5), (k, 0.1), (k, 0.83)]) {
        for test in [
            BinomialTest(yes, 20, probability),
            BinomialTest(yes, 20, probability).less(),
            BinomialTest(yes, 20, probability).more(),
        ] {
            let ends = test.critical(0.05);
            let mean = test.distribution.mean();
            let is_far = ends.iter().any(|&end| {
                if end < mean {
                    test.statistic <= end
                } else {
                    test.statistic >= end
                }
            });
            assert_eq!(is_far, test.rejects(0.05), "{test:?} {ends:?}");
        }
    }
    // with three tosses nothing is too far
    assert!(BinomialTest(3, 3, 0.5).critical(0.05).is_empty());
}

/// The area of what is painted is what it says.
#[test]
fn the_area_of_the_tails_is_p() {
    let (a, b) = welch_data();
    let tests = [
        WelchTest(a, b),
        WelchTest(b, a),
        WelchTest(a, b).more(),
        WelchTest(a, b).less(),
        VarianceTest(a, b),
        VarianceTest(b, a),
        ChiSquaredTest([(5.0, 1.0), (9.0, 1.0), (14.0, 1.0)]),
    ];
    for test in tests {
        let area = |parts: Vec<std::ops::RangeInclusive<f32>>| -> f64 {
            let each = |part: &std::ops::RangeInclusive<f32>| {
                let of = test.distribution;
                of.between((*part.start()).into(), (*part.end()).into())
            };
            parts.iter().map(each).sum()
        };
        let own = area(test.tails(-1000.0..=1000.0));
        assert!(
            (own - test.p()).abs() < 1e-5,
            "{own} is not {} of {test:?}",
            test.p()
        );
        let level = area(test.rejection(0.05, -1000.0..=1000.0));
        assert!((level - 0.05).abs() < 1e-4, "{level} of {test:?}");
        let is_far = test.critical(0.05).iter().any(|x| {
            if *x < test.distribution.quantile(0.5) {
                test.statistic <= *x
            } else {
                test.statistic >= *x
            }
        });
        assert_eq!(is_far, test.rejects(0.05), "{test:?}");
    }
    // what is not on the axis is not painted
    assert!(WelchTest(a, b).more().tails(-2.0..=2.0).is_empty());
}

#[test]
fn a_bar_on_the_axes() {
    let mut sc = Scene::new(SceneConfig::default());
    let axes = Axes().x_range(0.0..=10.0, 1.0).y_range(0.0..=5.0, 1.0);
    let axes = sc.add(axes);
    let map = sc.get(axes).coord_map();
    let of = Estimate {
        value: 4.0,
        from: 3.0,
        to: 7.0,
        confidence: 0.9,
    };
    assert_eq!(of.margin(), 2.0);
    let bar = ErrorBar(sc.get(axes), of).at(2.0).build();
    let at = |x: f32, y: f32| map.c2p(Vec3::new(x, y, 0.0));
    assert!((bar.children[1].center() - at(4.0, 2.0)).length() < 1e-4);
    assert!((bar.children[0].width() - (at(7.0, 0.0) - at(3.0, 0.0)).x).abs() < 1e-4);
    assert!((bar.children[0].height() - 0.16).abs() < 1e-4);
    let up = ErrorBar(sc.get(axes), of).at(2.0).vertical().ends(0.5);
    let up = up.build();
    assert!((up.children[1].center() - at(2.0, 4.0)).length() < 1e-4);
    assert!((up.children[0].width() - 0.5).abs() < 1e-4);
}

#[test]
#[should_panic = "between 0 and 1"]
fn a_confidence_is_not_a_percentage() {
    let _ = MeanInterval([1.0, 2.0], 95.0);
}

#[test]
#[should_panic = "all the numbers are the same"]
fn nothing_changes() {
    let _ = TTest([2.0, 2.0, 2.0], 1.0);
}

#[test]
#[should_panic = "only for a positive x"]
fn a_power_of_a_negative_number() {
    let _ = CurveFit([(-1.0, 1.0), (2.0, 3.0), (3.0, 3.0)], Model::Power);
}

#[test]
#[should_panic = "do not tell the numbers"]
fn a_parabola_through_two_places() {
    let _ = CurveFit([(1.0, 1.0), (1.0, 3.0), (3.0, 3.0)], Model::Polynomial(2));
}

#[test]
#[should_panic = "it is not known how far"]
fn a_band_needs_more_points() {
    let _ = CurveFit([(1.0, 1.0), (2.0, 3.0)], Model::Polynomial(1)).band(0.9);
}
