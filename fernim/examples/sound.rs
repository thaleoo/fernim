//! Sounds that go with what is seen, and drawings that go with what is heard.
//!
//! cargo run -p fernim --example sound -- --list
//! cargo run -p fernim --example sound -- squares -p

use fernim::prelude::*;
use fernim::recipes::*;
use std::f32::consts::TAU;

/// Each odd number is a corner that makes the square larger.
#[scene]
fn squares(sc: &mut Scene) {
    let place = |i: usize, j: usize| Vec3::new(i as f32, j as f32, 0.0) * 0.75 + DL * 1.7;
    let colors = [YELLOW, TEAL, BLUE, RED, GREEN];
    let sum = |n: usize| {
        let odd: Vec<_> = (0..n).map(|i| (2 * i + 1).to_string()).collect();
        Tex(format!("{} = {n}^2", odd.join(" + "))).font_size(64.0)
    };
    let mut total = sum(1).to_edge(UP, 0.7).on(sc);
    for (n, color) in colors.into_iter().enumerate() {
        let corner = (0..n).map(|i| (i, n)).chain((0..=n).rev().map(|j| (n, j)));
        let dots = corner.map(|(i, j)| Dot(place(i, j)).radius(0.24).color(color).on(sc));
        // one pop for each dot, higher the larger the square is
        let pop = Sound::pop().speed(1.0 + 0.2 * n as f32);
        let appear =
            |dot: Handle<VItem>| (AddSound(pop.clone()), GrowFromCenter(dot).duration(0.25));
        let all: Vec<_> = dots.map(|dot| appear(dot).boxed()).collect();
        sc.play(LaggedStart(all, 0.4));

        sc.add_sound(Sound::ding().volume(0.6));
        if n == 0 {
            sc.play(FadeIn(total).duration(0.6));
        } else {
            let next = sum(n + 1).to_edge(UP, 0.7).on(sc);
            sc.play(FadeTransform(total, next).duration(0.6));
            total = next;
        }
    }
    sc.wait(1.5);
}

/// Three voices of a small melody.
fn melody() -> Sound {
    const BEAT: f32 = 0.3;
    // semitones over the A of 220 hertz, for each beat
    let tune = [
        12, 15, 19, 15, 24, 19, 15, 19, 10, 14, 17, 14, 22, 17, 14, 17,
    ];
    let bass = [0, 0, -4, -4, -2, -2, -2, -5];
    let pitch = |semitones: i32| 220.0 * 2.0_f32.powf(semitones as f32 / 12.0);
    let pluck = |t: f32, frequency: f32, lasts: f32| {
        let wave = |n: f32| (TAU * frequency * n * t).sin() * (-t * n / lasts).exp() / n;
        (t / 0.005).min(1.0) * [1.0, 2.0, 3.0, 4.0].map(wave).iter().sum::<f32>()
    };
    let all = 2.0 * tune.len() as f32 * BEAT;
    Sound::from_fn(all + 1.0, move |t| {
        let (beat, slow) = ((t / BEAT) as usize, (t / (4.0 * BEAT)) as usize);
        if t >= all {
            return 0.25 * pluck(t - all, pitch(0), 0.4);
        }
        let high = pluck(t % BEAT, pitch(tune[beat % tune.len()]), 0.18);
        let low = pluck(t % (4.0 * BEAT), pitch(bass[slow % bass.len()]) / 2.0, 0.7);
        0.16 * high + 0.25 * low
    })
    .fade_out(0.8)
}

/// The bands of a melody, as it is heard.
#[scene]
fn spectrum(sc: &mut Scene) {
    let music = sc.add_sound(melody());
    let end = music.end();
    let bars = 30;
    sc.add(Redraw(move |cx| {
        let bands = music.bands(cx.t(), 42);
        let bands = bands.into_iter().take(bars); // there is nothing over them
        let bar = |(i, loud): (usize, f32)| {
            let x = (i as f32 + 0.5 - bars as f32 / 2.0) * 0.4;
            let color = BLUE.lerp(YELLOW, i as f32 / bars as f32);
            let both = Line(
                Vec3::new(x, -0.05 - 2.5 * loud, 0.0),
                Vec3::new(x, 0.05 + 2.5 * loud, 0.0),
            );
            both.stroke(color, 20.0)
        };
        Group(bands.enumerate().map(bar))
    }));
    sc.wait_until(end);
}

/// A voice leads the scene. Here it is a flute, as no one has lent theirs.
#[scene]
fn narrated(sc: &mut Scene) {
    let flute = Sound::from_fn(6.4, |t| {
        let (sentence, t) = ((t / 2.2) as usize, t % 2.2);
        if t > 1.7 || sentence > 2 {
            return 0.0;
        }
        let pitch = [330.0, 392.0, 294.0][sentence] * (1.0 + 0.004 * (TAU * 5.0 * t).sin());
        let edge = (t / 0.08).min(1.0) * ((1.7 - t) / 0.2).min(1.0);
        0.25 * edge * ((TAU * pitch * t).sin() + 0.15 * (2.0 * TAU * pitch * t).sin())
    });
    let voice = flute.says("This is a circle.\nIt becomes a square,\nand it goes away.");
    sc.narrate(voice, |sc, voice| {
        sc.add(Subtitles(voice.spoken()));
        let [_, second, third] = voice.phrases()[..] else {
            return;
        };
        let shape = Circle(1.5).fill(BLUE, 0.6).on(sc);
        sc.play(Create(shape));
        sc.wait_until(second);
        sc.play(Transform(shape, Square(2.6).fill(YELLOW, 0.6)));
        sc.wait_until(third);
        sc.add_sound(Sound::whoosh());
        sc.play(shape.anim().shift(RIGHT * 10.0).rate(ease_in_cubic));
    });
}

fn main() {
    fernim::run();
}
