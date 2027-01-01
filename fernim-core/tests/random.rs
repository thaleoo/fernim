//! `Random`: the numbers that it gives, and that they are always the same.

use fernim_core::prelude::*;

/// The first numbers of the reference implementation of xoshiro256++, with its state from
/// SplitMix64. If they change, so do the scenes that are already made.
#[test]
fn the_numbers_do_not_change() {
    let mut random = Random(0);
    let got: Vec<u64> = (0..4).map(|_| random.bits()).collect();
    assert_eq!(
        got,
        [
            5987356902031041503,
            7051070477665621255,
            6633766593972829180,
            211316841551650330
        ]
    );
    let mut random = Random(7);
    assert_eq!(random.uniform(-1.0..=1.0), -0.889_279_1);
    // its last digits come from the logarithm and the cosine of the computer
    assert!((random.normal(0.0, 1.0) - -0.12435028).abs() < 1e-6);
    assert_eq!([(); 6].map(|_| random.integer(1..=6)), [1, 5, 4, 1, 1, 4]);
}

#[test]
fn uniform_fills_its_range_evenly() {
    let mut random = Random(1);
    let mut parts = [0; 10];
    for _ in 0..100_000 {
        let x = random.uniform(-2.0..=3.0);
        assert!((-2.0..=3.0).contains(&x));
        parts[((x + 2.0) * 2.0).min(9.0) as usize] += 1;
    }
    assert!(
        parts.iter().all(|n| (9_500..10_500).contains(n)),
        "{parts:?}"
    );
    assert_eq!(random.uniform(2.0..=2.0), 2.0);
}

#[test]
fn normal_has_its_mean_and_its_deviation() {
    let mut random = Random(2);
    let n = 100_000;
    let all: Vec<f64> = (0..n).map(|_| f64::from(random.normal(3.0, 2.0))).collect();
    let mean = all.iter().sum::<f64>() / f64::from(n);
    let variance = all.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / f64::from(n);
    assert!((mean - 3.0).abs() < 0.03, "{mean}");
    assert!((variance.sqrt() - 2.0).abs() < 0.03, "{variance}");
    let far = all.iter().filter(|x| (*x - 3.0).abs() > 4.0).count();
    assert!((4_200..4_900).contains(&far), "{far}");
    assert_eq!(random.normal(1.5, 0.0), 1.5);
}

#[test]
fn integers_reach_both_ends() {
    let mut random = Random(3);
    let mut seen = [0; 5];
    for _ in 0..5_000 {
        seen[(random.integer(-2..3) + 2) as usize] += 1;
    }
    assert!(seen.iter().all(|n| (850..1_150).contains(n)), "{seen:?}");
    assert_eq!(random.integer(4..=4), 4);
    // all of them, without going over
    let all: Vec<i64> = (0..100).map(|_| random.integer(..)).collect();
    assert!(all.iter().any(|n| *n < 0) && all.iter().any(|n| *n > 0));
}

#[test]
fn shuffling_keeps_everything_and_favours_nothing() {
    let mut random = Random(4);
    let mut places = [[0; 4]; 4];
    for _ in 0..8_000 {
        let mut items = [0, 1, 2, 3];
        random.shuffle(&mut items);
        for (place, item) in items.into_iter().enumerate() {
            places[place][item] += 1;
        }
    }
    assert!(
        places.iter().flatten().all(|n| (1_800..2_200).contains(n)),
        "{places:?}"
    );
    random.shuffle::<u8>(&mut []);
}

#[test]
fn chance_and_places() {
    let mut random = Random(5);
    let hits = (0..10_000).filter(|_| random.chance(0.3)).count();
    assert!((2_850..3_150).contains(&hits), "{hits}");
    assert!((0..1_000).all(|_| random.chance(1.0) && !random.chance(0.0)));
    for _ in 0..1_000 {
        let p = random.point(UR, DL * 2.0);
        assert!(p.cmple(UR).all() && p.cmpge(DL * 2.0).all(), "{p}");
        assert!((random.direction().length() - 1.0).abs() < 1e-6);
    }
}

#[test]
fn wrong_ranges_are_explained() {
    for wrong in [1.0..=0.0, f32::NAN..=1.0, 0.0..=f32::INFINITY] {
        assert!(std::panic::catch_unwind(|| Random(1).uniform(wrong.clone())).is_err());
    }
    assert!(std::panic::catch_unwind(|| Random(1).integer(3..3)).is_err());
    assert!(std::panic::catch_unwind(|| Random(1).normal(0.0, -1.0)).is_err());
    assert!(std::panic::catch_unwind(|| Random(1).chance(1.5)).is_err());
    assert!(std::panic::catch_unwind(|| *Random(1).pick::<u8>(&[])).is_err());
}
