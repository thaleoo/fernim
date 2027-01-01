//! The series of waves whose numbers are known, and what is drawn with them.

use fernim_core::prelude::*;
use fernim_waves::{Harmonics, Phasors, Roll, Tune, Winding, sawtooth, spectrum, square, triangle};
use std::f32::consts::{PI, TAU};

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

#[test]
fn known_series() {
    let wave = Harmonics::of(square, 1.0, 9);
    for k in 1..=9 {
        let expected = if k % 2 == 1 {
            4.0 / (PI * k as f32)
        } else {
            0.0
        };
        near(wave.amplitude(k), expected, 1e-3);
    }
    let wave = Harmonics::of(sawtooth, 1.0, 9);
    for k in 1..=9 {
        near(wave.amplitude(k), 2.0 / (PI * k as f32), 1e-3);
        // it goes down first: -sin
        near(wave.wave(k)(0.25 / k as f32), -2.0 / (PI * k as f32), 1e-3);
    }
    let wave = Harmonics::of(triangle, 1.0, 9);
    for k in [1, 3, 5, 7, 9] {
        near(wave.amplitude(k), 8.0 / (PI * k as f32).powi(2), 1e-4);
    }
    assert_eq!(
        [triangle(0.0), triangle(0.25), triangle(0.75)],
        [0.0, 1.0, -1.0]
    );
}

#[test]
fn a_sum_comes_back() {
    let f = |t: f32| 0.7 + 2.0 * (TAU * t / 3.0).sin() - 0.5 * (TAU * 4.0 * t / 3.0).cos();
    let wave = Harmonics::of(f, 3.0, 6);
    near(wave.mean(), 0.7, 1e-5);
    assert_eq!((wave.len(), wave.period()), (6, 3.0));
    let sum = wave.partial(6);
    for i in 0..50 {
        let t = i as f32 * 0.13 - 2.0;
        near(sum(t), f(t), 1e-3);
    }
    // with fewer it is another one
    near(wave.partial(0)(1.0), 0.7, 1e-5);
    near(wave.partial(3)(0.75), 2.7, 1e-3);
}

#[test]
#[should_panic(expected = "there are waves from 1 to 3, and not 4")]
fn a_wave_that_is_not_there() {
    let _ = Harmonics::of(square, 1.0, 3).amplitude(4);
}

#[test]
fn the_spectrum_of_two_notes() {
    let signal = |t: f32| 0.8 * (TAU * 5.0 * t).sin() + 0.3 * (TAU * 12.0 * t).cos() + 0.1;
    let samples: Vec<f32> = (0..200).map(|i| signal(i as f32 / 100.0)).collect();
    let found = spectrum(&samples, 100.0);
    assert_eq!(found.len(), 101);
    for (frequency, height) in found {
        let expected = match frequency {
            0.0 => 0.1,
            5.0 => 0.8,
            12.0 => 0.3,
            _ => 0.0,
        };
        near(height, expected, 1e-3);
    }
}

#[test]
fn circles_draw_the_wave() {
    let wave = Harmonics::of(square, 1.0, 7);
    let sum = wave.partial(7);
    let mut sc = Scene::new(SceneConfig::default());
    let circles = Phasors(&wave, 7).on(&mut sc);
    // the even ones are not there
    assert_eq!(sc.get(circles).root().children[0].children.len(), 4);
    for i in 1..=8 {
        sc.play(Roll(circles).turns(0.27).duration(0.5));
        near(sc.get(circles).value(), sum(0.27 * i as f32), 1e-3);
    }
    // the line that it leaves is the wave, from now to before
    let line = sc.get(circles).root().children[3].points.clone();
    near(line[0].y, 1.5 * sum(0.27 * 8.0), 1e-2);
    near(line[4 * 55].y, 1.5 * sum(0.27 * 8.0 - 0.5), 1e-2);
    assert!(line.last().unwrap().x < 6.41);
}

#[test]
fn a_winding_finds_the_frequencies() {
    let signal = |t: f32| 1.0 + (TAU * 3.0 * t).cos();
    let winding = Winding(signal, 4.0);
    near(winding.center_of_mass().x, 1.0, 1e-4);
    let transform = winding.transform();
    near(transform(3.0), 0.5, 1e-3);
    for not_there in [1.0, 2.0, 2.5, 4.0, 5.0] {
        near(transform(not_there), 0.0, 1e-3);
    }
    // it can be moved and scaled, and it goes on from there
    let mut sc = Scene::new(SceneConfig::default());
    let winding = winding.scale(0.5).shift(LEFT * 3.0).on(&mut sc);
    sc.play(Tune(winding, 3.0).duration(1.0));
    let dot = sc.get(winding).root().children[2].center();
    near(dot.x, -3.0 + 0.25, 1e-3);
    near(dot.y, 0.0, 1e-3);
}

#[test]
#[should_panic(expected = "a signal lasts some time")]
fn a_signal_without_time() {
    let _ = Winding(|t| t, 0.0);
}

#[test]
fn a_wave_outlives_its_harmonics() {
    let first = Harmonics::of(square, 1.0, 3).wave(1);
    near(first(0.25), 4.0 / PI, 1e-2);
    let sum = Harmonics::of(square, 1.0, 3).partial(1);
    near(sum(0.25), first(0.25), 1e-4);
    let transform = Winding(|t| (TAU * t).cos(), 4.0).transform();
    near(transform(1.0), 0.5, 1e-2);
}
