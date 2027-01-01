//! Complex numbers, and the functions of them that move points.

use fernim_core::prelude::*;

fn near(a: Complex, b: Complex) -> bool {
    (a - b).abs() < 1e-4 * (1.0 + b.abs())
}

/// Some numbers in all the quadrants, and on the axes.
fn numbers() -> impl Iterator<Item = Complex> {
    let parts = [-2.0, -0.5, 0.0, 0.3, 1.0];
    let all = parts.map(|re| parts.map(|im| Complex::new(re, im)));
    all.into_iter()
        .flatten()
        .filter(|z| *z != Complex::default())
}

#[test]
fn the_functions_agree_with_each_other() {
    for z in numbers() {
        assert!(near(z * z.inv(), 1.0.into()), "{z:?}");
        assert!(near(z / z, 1.0.into()), "{z:?}");
        assert!(near(z.ln().exp(), z), "{z:?}");
        assert!(near(z.sqrt() * z.sqrt(), z), "{z:?}");
        assert!(z.sqrt().re >= -1e-6, "{z:?}");
        assert!(
            near(z.sin() * z.sin() + z.cos() * z.cos(), 1.0.into()),
            "{z:?}"
        );
        assert!(near(z.powi(3), z * z * z), "{z:?}");
        assert!(near(z.powi(-2), 1.0 / (z * z)), "{z:?}");
        assert_eq!(z.powi(0), 1.0.into());
        assert!(near(z.powf(0.5), z.sqrt()), "{z:?}");
        assert!(near(z * z.conj(), (z.abs() * z.abs()).into()), "{z:?}");
        assert!(near(Complex::polar(z.abs(), z.arg()), z), "{z:?}");
    }
}

#[test]
fn a_real_number_goes_on_either_side() {
    let z = Complex::new(1.0, 2.0);
    assert_eq!(z + 1.0, Complex::new(2.0, 2.0));
    assert_eq!(1.0 - z, Complex::new(0.0, -2.0));
    assert_eq!(2.0 * z, z + z);
    assert_eq!(-z * Complex::I, Complex::new(2.0, -1.0));
    assert_eq!(Complex::from(ComplexTracker(1.0, 2.0)), z);
    assert_eq!(Vec3::from(z), Vec3::new(1.0, 2.0, 0.0));
}

/// Numbers whose square, or whose absolute value, does not fit in an `f32`.
#[test]
fn the_inverse_of_a_large_number_is_not_zero() {
    let z = Complex::new(1e25, 0.0);
    assert!((z.inv().re * 1e25 - 1.0).abs() < 1e-5);
    let most = Complex::new(f32::MAX, f32::MAX);
    assert!(most.abs().is_infinite());
    let inverse = most.inv();
    assert!((inverse.re * f32::MAX - 0.5).abs() < 1e-5, "{inverse:?}");
    assert_eq!(inverse.im, -inverse.re);
    let small = Complex::new(0.0, 1e-30).inv();
    assert!((small.im * 1e-30 + 1.0).abs() < 1e-5, "{small:?}");
    assert!(!Complex::default().inv().re.is_finite());
}

#[test]
fn the_points_move_and_keep_their_depth() {
    let mut v = VItem::from(Line(Vec3::new(1.0, 0.0, 2.0), Vec3::new(0.0, 1.0, 3.0)));
    v.apply_complex_fn(|z| z * z);
    assert!((v.points[0] - Vec3::new(1.0, 0.0, 2.0)).length() < 1e-5);
    let end = *v.points.last().unwrap(); // it is divided, to bend
    assert!((end - Vec3::new(-1.0, 0.0, 3.0)).length() < 1e-5);

    let mut sc = Scene::new(SceneConfig::default());
    let dot = sc.add(Dot(RIGHT * 2.0));
    sc.play(dot.anim().apply_complex_fn(|z| z * Complex::I));
    assert!((sc.get(dot).center() - UP * 2.0).length() < 1e-3);
}

/// Where a tracker at `from` is at `t`, 1 s being the end of what `play` plays.
fn at(
    from: Complex,
    t: f32,
    play: impl Fn(AnimBuilder<ComplexTracker>) -> AnimBuilder<ComplexTracker>,
) -> Complex {
    let mut sc = Scene::new(SceneConfig::default());
    let z = sc.add(ComplexTracker(from.re, from.im));
    sc.play(play(z.anim()).rate(linear));
    sc.finish().eval_item(z, t).unwrap().value()
}

#[test]
fn a_complex_tracker_goes_straight_or_around_zero() {
    let (one, i) = (Complex::new(1.0, 0.0), Complex::I);
    assert!(near(at(one, 0.5, |z| z.value(i)), Complex::new(0.5, 0.5)));
    assert!(near(
        at(one, 0.5, |z| z.turn_to(i)),
        Complex::polar(1.0, PI / 4.0)
    ));
    // its size changes evenly too
    let far = at(one, 0.25, |z| z.turn_to((0.0, 5.0)));
    assert!(near(far, Complex::polar(2.0, PI / 8.0)), "{far:?}");
}

#[test]
fn it_ends_just_where_it_is_told() {
    for from in numbers().chain([Complex::default()]) {
        for to in numbers().chain([Complex::default()]) {
            assert_eq!(at(from, 1.0, |z| z.turn_to(to)), to);
            assert_eq!(at(from, 0.0, |z| z.turn_to(to)), from);
            assert_eq!(at(from, 1.0, |z| z.value(to)), to);
        }
    }
}

#[test]
fn it_turns_to_the_nearer_side() {
    let unit = |turns: f32| Complex::polar(1.0, turns * TAU);
    // over the cut of `arg`, both ways
    for (from, to, half) in [
        (0.4, 0.6, 0.5),
        (0.6, 0.4, 0.5),
        (0.9, 0.1, 0.0),
        (0.1, 0.9, 0.0),
    ] {
        let z = at(unit(from), 0.5, |z| z.turn_to(unit(to)));
        assert!(near(z, unit(half)), "from {from} to {to}: {z:?}");
    }
    // half a turn is counterclockwise, whatever the rounding of its angle
    for k in 0..16 {
        let from = unit(k as f32 / 16.0);
        for to in [
            -from,
            unit(k as f32 / 16.0 + 0.5),
            unit(k as f32 / 16.0 - 0.5),
        ] {
            let z = at(from, 0.5, |z| z.turn_to(to));
            assert!(near(z, from * Complex::I), "from {from:?} to {to:?}: {z:?}");
        }
    }
}

#[test]
fn zero_has_no_angle() {
    let z = Complex::new(-3.0, 4.0);
    assert!(near(at(Complex::default(), 0.5, |t| t.turn_to(z)), z / 2.0));
    assert!(near(at(z, 0.5, |t| t.turn_to(0.0)), z / 2.0));
    assert_eq!(at(0.0.into(), 0.5, |t| t.turn_to(0.0)), 0.0.into());
}

#[test]
fn it_rotates_as_many_turns_as_told() {
    let two = Complex::new(2.0, 0.0);
    let half = at(two, 0.5, |z| z.rotate(-3.0 * TAU));
    assert!(near(half, -two), "{half:?}");
    assert!(near(at(two, 1.0, |z| z.rotate(-3.0 * TAU)), two));
}

#[test]
fn the_steps_of_a_complex_tracker_follow_one_another() {
    let i = Complex::I;
    assert_eq!(
        at(i, 1.0, |z| z.value(3.0).increment(i)),
        Complex::new(3.0, 1.0)
    );
    assert_eq!(at(i, 1.0, |z| z.increment(3.0).value(i)), i);
    assert_eq!(at(i, 1.0, |z| z.increment(3.0).turn_to(1.0)), 1.0.into());
    // the turn is that of the sum: a spiral, as the size grows too
    let z = at(i, 1.0, |z| z.value(3.0).rotate(PI / 2.0));
    assert!(near(z, 3.0 * i), "{z:?}");
}
