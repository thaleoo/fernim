//! Videos inside of a scene: played, stopped, slowed down and over and over again.
//!
//! cargo run --release -p fernim --example video -- --list
//! cargo run --release -p fernim --example video -- bounces -p
//!
//! The one that they show is made here the first time, so that nothing has to be downloaded. With
//! one of yours it is `Video("experiment.mp4")`.

use fernim::prelude::*;
use fernim::render::{GpuContext, VideoOptions, render_video};
use std::path::PathBuf;

/// How high the ball is after `t` seconds, and how many times it has bounced.
fn height(mut t: f32) -> (f32, usize) {
    const G: f32 = 9.8;
    let mut fall = (2.0 * 4.0 / G).sqrt();
    if t < fall {
        return (4.0 - G * t * t / 2.0, 0);
    }
    t -= fall;
    for bounce in 1.. {
        fall *= 0.8; // it goes up more slowly than it fell
        if t < 2.0 * fall {
            return (G * t * (2.0 * fall - t) / 2.0, bounce);
        }
        t -= 2.0 * fall;
        if fall < 0.05 {
            break;
        }
    }
    (0.0, 0)
}

/// The file with a ball that falls, with a sound each time that it touches the floor.
fn ball() -> PathBuf {
    let path = std::env::temp_dir().join("fernim-example-ball.mp4");
    if path.exists() {
        return path;
    }
    let mut sc = Scene::new(SceneConfig {
        fps: 30,
        width: 960,
        height: 1080,
        background: Color(0.15, 0.2, 0.25, 1.0),
        ..Default::default()
    });
    let floor = Rect(8.0, 1.5)
        .fill(Color(0.54, 0.44, 0.3, 1.0), 1.0)
        .stroke(BLACK, 0.0);
    sc.add(floor.shift(DOWN * 3.25));
    let time = sc.add(ValueTracker(0.0));
    sc.add(Redraw(move |cx| {
        let (h, _) = height(cx.value(time));
        let squeeze = 1.0 - 0.25 * (-6.0 * h).exp();
        let ball = Circle(0.6).fill(RED, 1.0).stroke(WHITE, 3.0);
        ball.stretch(squeeze, 1)
            .move_to(UP * (h - 2.5 + 0.6 * squeeze))
    }));
    let bounces = (1..150).filter(|k| {
        let at = |k: usize| height(k as f32 / 30.0).1;
        at(*k) > at(k - 1)
    });
    for k in bounces {
        let t = k as f32 / 30.0;
        sc.add_sound(Sound::thud().volume(1.6 * (-0.5 * t).exp()).delay(t));
    }
    sc.play(time.anim().value(5.0).duration(5.0).rate(linear));
    let tl = sc.finish();
    let gpu = GpuContext::new().expect("there is no GPU");
    let options = VideoOptions::from(tl.config());
    render_video(&tl, &gpu, options, &path, |_| {}).expect("the ball could not be recorded");
    path
}

/// What is measured in a video, next to it.
#[scene]
fn bounces(sc: &mut Scene) {
    let clip = Video(ball()).height(6.4).to_edge(LEFT, 0.7).on(sc);
    let axes = Axes()
        .x_range(0.0..=5.0, 1.0)
        .y_range(0.0..=4.0, 1.0)
        .size(6.2, 4.0);
    let axes = axes.numbers().labels("t", "h").to_edge(RIGHT, 0.7).on(sc);
    sc.play((FadeIn(clip), FadeIn(axes)));

    // the drawing goes along with the video
    let curve = axes.plot(|t| height(t).0).color(YELLOW).on(sc);
    sc.play((clip.play(), Create(curve).duration(5.0).rate(linear)));

    // it stops at the top of a bounce, and something is said of it
    let top = 1.626;
    let place = axes.at(top, height(top).0);
    sc.play(clip.play().from(0.9).duration(top - 0.9));
    let ring = Circle(0.2).color(RED).move_to(place).on(sc);
    let note = Tex("0.64 h_0")
        .font_size(44.0)
        .color(RED)
        .next_to(ring, UR, 0.1)
        .on(sc);
    sc.play((Create(ring), Write(note)));
    sc.wait(1.0);
    sc.play(clip.play()); // it goes on from there
    sc.wait(0.5);
}

/// The same one three times, each at its own speed, and over and over again.
#[scene]
fn speeds(sc: &mut Scene) {
    let path = ball();
    let speeds = [0.5, 1.0, 2.0];
    let clips = speeds.map(|speed| {
        let clip = Video(&path).height(4.8).lasting(3.0).speed(speed).looped();
        // only one of them is heard
        clip.volume(if speed == 1.0 { 1.0 } else { 0.0 })
    });
    let [a, b, c] = clips;
    let xs = [LEFT * 4.6, ORIGIN, RIGHT * 4.6];
    let clips = [a.shift(xs[0]), b.shift(xs[1]), c.shift(xs[2])].map(|clip| clip.on(sc));
    let names = ["half", "as it is", "double"];
    for (name, x) in names.into_iter().zip(xs) {
        sc.add(Text(name).font_size(36.0).move_to(x + DOWN * 3.0));
    }
    for clip in clips {
        sc.play((clip.start(), FadeIn(clip).duration(0.4)));
    }
    sc.wait(5.0);
    for clip in clips {
        sc.play((
            clip.stop(),
            clip.anim().scale(0.8).opacity(0.4).duration(0.4),
        ));
    }
    sc.wait(0.5);
}

/// It goes on by itself, over and over again, while the rest of the scene happens.
#[scene]
fn energy(sc: &mut Scene) {
    let clip = Video(ball())
        .height(8.0)
        .volume(0.0)
        .looped()
        .to_edge(LEFT, 0.0)
        .on(sc);
    sc.play(clip.start());
    let middle = RIGHT * 3.55;
    let title = Text("Each bounce loses energy")
        .font_size(44.0)
        .move_to(middle + UP * 2.0)
        .on(sc);
    sc.play(Write(title));
    let formula = Tex("h_(n+1) = e^2 h_n")
        .font_size(72.0)
        .move_to(middle)
        .on(sc);
    sc.play(FadeIn(formula).shift(UP * 0.3));
    sc.wait(0.5);
    let result = Tex("h_n = e^(2 n) h_0")
        .font_size(72.0)
        .move_to(middle)
        .on(sc);
    sc.play(TransformMatchingStrings(formula, result));
    sc.wait(2.0);
}

/// A screen in space, while the camera goes around it.
#[scene]
fn in_space(sc: &mut Scene) {
    let frame = RoundedRectangle(5.0, 5.6, 0.2)
        .fill(GRAY_E, 1.0)
        .stroke(GRAY, 3.0)
        .on(sc);
    let clip = Video(ball())
        .height(5.0)
        .volume(0.0)
        .looped()
        .shift(OUT * 0.05)
        .on(sc);
    sc.play((clip.start(), FadeIn((frame, clip))));
    let cam = sc.camera();
    sc.play(
        cam.anim()
            .fov(40.0 * DEGREES)
            .orbit_by(50.0 * DEGREES, 60.0 * DEGREES)
            .duration(2.0),
    );
    sc.play(cam.anim().orbit_by(-100.0 * DEGREES, 0.0).duration(3.0));
    sc.play((frame.anim().shift(OUT), clip.anim().shift(OUT)));
    sc.play(cam.anim().reset().duration(2.0));
}

/// One that stays on the screen, and one in the scene, while the camera moves.
#[scene]
fn fixed(sc: &mut Scene) {
    let plane = NumberPlane().on(sc);
    let path = ball();
    let clip = || Video(&path).volume(0.0).looped();
    let here = clip()
        .height(3.0)
        .to_edge(UR, 0.4)
        .fixed()
        .z_index(1)
        .on(sc);
    let there = clip().height(3.0).shift(LEFT * 2.0).on(sc);
    sc.play((
        FadeIn(plane),
        here.start(),
        FadeIn(here),
        there.start(),
        FadeIn(there),
    ));
    let cam = sc.camera();
    sc.play(cam.anim().zoom(1.8).move_to(LEFT * 2.0).duration(2.0));
    sc.play(
        cam.anim()
            .orbit_by(40.0 * DEGREES, 55.0 * DEGREES)
            .duration(2.0),
    );
    sc.play(cam.anim().reset().duration(2.0));
}

/// It turns into other things, and they into it, while it goes on.
#[scene]
fn into_others(sc: &mut Scene) {
    let clip = Video(ball()).height(5.0).volume(0.0).looped().on(sc);
    sc.play((clip.start(), FadeIn(clip)));
    sc.wait(0.5);
    let circle = Circle(2.0).fill(BLUE, 0.6).shift(RIGHT * 3.0).on(sc);
    sc.play(ReplacementTransform(clip, circle).duration(2.0));
    sc.wait(0.5);
    let again = Video(ball())
        .height(5.0)
        .volume(0.0)
        .looped()
        .shift(LEFT * 3.0)
        .on(sc);
    sc.play((
        again.start(),
        ReplacementTransform(circle, again).duration(2.0),
    ));
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
