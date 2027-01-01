//! Times `Timeline::frame_at` and `Renderer::render` at 1920×1080 on some
//! animated scenes: a few shapes, and axes with numbers, a grid and ten curves
//! whose range changes, seen from the front, with a zoom and in perspective, a
//! sphere of 10,000 triangles on some axes with the camera turning around it, and
//! 10,000 dots over an image of 1920×1080, also with the camera turning. Then 150 and 1000
//! epicycles that draw a π, alone and with an inset that follows their tip.
//! `render` includes tessellation, drawing and reading the pixels back.
//!
//! Then it times whole exports of two scenes of 660 frames, with pauses as those of any
//! explanation have, if there is an ffmpeg.
//!
//! ```text
//! cargo run --release -p fernim --features fourier --example bench
//! ```

use fernim::core::item::ImageError;
use fernim::core::timeline::Timeline;
use fernim::fourier::Epicycles;
use fernim::prelude::*;
use fernim::render::{
    GpuContext, RenderError, RenderOptions, Renderer, VideoOptions, render_video,
};
use std::error::Error;
use std::time::{Duration, Instant};

const FRAMES: usize = 120;
const WARM_UP: usize = 10;

fn new_scene() -> Scene {
    Scene::new(SceneConfig {
        width: 1920,
        height: 1080,
        ..SceneConfig::default()
    })
}

/// The shapes of `quality_showcase`, with the circle and the square moving.
fn shapes() -> Timeline {
    let mut sc = new_scene();

    let circle = sc.add(
        Circle(1.4)
            .fill(BLUE, 0.9)
            .stroke(WHITE, 6.0)
            .move_to((-4.6, 1.4)),
    );

    for (w, y) in [(1.0, 3.2), (3.0, 2.6), (6.0, 2.0)] {
        sc.add(Line((-1.8, y), (6.2, y)).stroke(WHITE, w));
    }

    for (color, x) in [(RED, -0.6), (GREEN, 0.6), (YELLOW, 1.8)] {
        sc.add(
            Circle(1.1)
                .fill(color, 0.5)
                .stroke(WHITE, 0.0)
                .move_to((x, -1.2)),
        );
    }

    let square = sc.add(
        Square(1.2)
            .fill(PURPLE, 1.0)
            .stroke(WHITE, 3.0)
            .rotate(PI / 7.0)
            .move_to((4.6, -1.4)),
    );

    sc.play((circle.anim().shift(DOWN * 2.0), square.anim().rotate(PI)).duration(2.0));
    sc.finish()
}

/// Axes with a grid, numbers and ten curves, while both ranges grow, seen
/// through the camera that `aim` leaves.
fn axes(aim: impl FnOnce(&mut Camera)) -> Timeline {
    let mut sc = new_scene();
    let axes = sc.add(
        Axes()
            .x_range(-3.0..=3.0, 1.0)
            .y_range(-2.0..=2.0, 1.0)
            .grid()
            .numbers(),
    );
    for i in 0..10 {
        let phase = i as f32 * 0.3;
        sc.add(
            axes.plot(move |x| (x + phase).sin() * 1.5)
                .stroke(BLUE, 4.0),
        );
    }
    let wider = axes
        .anim()
        .x_range(-6.0..=6.0, 1.0)
        .y_range(-4.0..=4.0, 1.0);
    sc.set(sc.camera(), aim);
    sc.play(wider.duration(2.0));
    sc.finish()
}

/// A sphere of 100 by 50 cells on axes with a grid, while the camera goes around it.
fn sphere() -> Timeline {
    let mut sc = new_scene();
    sc.add(
        Axes()
            .x_range(-6.0..=6.0, 1.0)
            .y_range(-4.0..=4.0, 1.0)
            .grid()
            .numbers(),
    );
    let paint = Paint::gradient(IN * 2.0, OUT * 2.0, [BLUE, GREEN, YELLOW]);
    sc.add(Sphere(2.0).resolution(100, 50).fill(paint, 1.0));
    let cam = sc.camera();
    sc.set(cam, |c| (c.phi, c.fov) = (65.0 * DEGREES, 40.0 * DEGREES));
    sc.play(cam.anim().orbit(PI, 65.0 * DEGREES).duration(2.0));
    sc.finish()
}

/// A cloud of 10,000 dots, each with its color, over an image that lies on the floor,
/// while the camera goes around them.
fn dots() -> Result<Timeline, ImageError> {
    let mut sc = new_scene();
    let bytes = (0..1080_u32).flat_map(|y| {
        (0..1920_u32).flat_map(move |x| [(x / 8) as u8, (y / 5) as u8, (x ^ y) as u8, 255])
    });
    let pixels = Pixels::from_rgba(1920, 1080, bytes.collect())?;
    sc.add(ImageItem::from_pixels(pixels).width(10.0));
    let count = 10_000;
    let part = move |i: usize| i as f32 / count as f32;
    let cloud = (0..count).map(|i| {
        let (y, x) = (i as f32 * 2.4).sin_cos();
        let r = 3.0 * part(i * 7919 % count).sqrt();
        Vec3::new(r * x, r * y, 3.0 * part(i))
    });
    let colors = (0..count).map(|i| BLUE.lerp(YELLOW, part(i)));
    sc.add(Dots(cloud).fill(Paint::per_point(colors), 0.9));
    let cam = sc.camera();
    sc.set(cam, |c| (c.phi, c.fov) = (65.0 * DEGREES, 40.0 * DEGREES));
    sc.play(cam.anim().orbit(PI, 65.0 * DEGREES).duration(2.0));
    Ok(sc.finish())
}

/// `n` vectors that draw a π in one turn, with an inset around the tip or without it.
fn epicycles(n: usize, has_inset: bool) -> Timeline {
    let mut sc = new_scene();
    let pi = Text("π").font_size(900.0).move_to(LEFT * 3.0);
    let arms = sc.add(Epicycles(&pi, n));
    sc.add(arms.curve().stroke(YELLOW, 6.0).fading(0.4));
    if has_inset {
        let lens = Inset(5.0, 3.75).to_edge(DR, 0.5).look_at(arms.tip(), 1.0);
        let lens = sc.add(lens);
        sc.add(lens.frame());
        sc.add(lens.lines());
    }
    sc.play(arms.anim().turn(1.0).rate(linear).duration(2.0));
    sc.finish()
}

/// Flat shapes, a formula and waits.
fn explanation() -> Timeline {
    let mut sc = new_scene();
    let c = Circle(1.5).stroke(BLUE, 6.0).fill(BLUE, 0.4).on(&mut sc);
    sc.play(Create(c));
    sc.wait(2.0);
    let square = Square(3.0).stroke(RED, 6.0).fill(RED, 0.4);
    sc.play(Transform(c, square));
    let formula = Tex("a^2 + b^2 = c^2").font_size(80.0);
    sc.play(Write(formula.move_to(DOWN * 2.6)));
    sc.wait(3.0);
    sc.play(c.anim().shift(RIGHT * 3.0).duration(3.0));
    sc.finish()
}

/// Axes with numbers and a curve, a camera that turns and a wait.
fn plot() -> Timeline {
    let mut sc = new_scene();
    let axes = Axes()
        .x_range(-4.0..=4.0, 1.0)
        .y_range(-2.0..=2.0, 1.0)
        .size(8.0, 4.0)
        .numbers()
        .labels("x", "y")
        .on(&mut sc);
    let title = Text("A plot").font_size(44.0);
    let title = title.move_to(UP * 3.4).fixed();
    sc.play((Write(title), Write(axes)));
    let curve = axes.plot(|x: f32| 1.5 * x.sin()).stroke(YELLOW, 6.0);
    sc.play(Create(curve));
    let turn = sc.camera().anim().orbit(TAU, 65.0 * DEGREES);
    sc.play(turn.duration(6.0));
    sc.wait(2.0);
    sc.finish()
}

fn report(what: &str, mut times: Vec<Duration>) {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    println!(
        "  {what:<9} median {:8.3} ms   max {:8.3} ms",
        ms(times[times.len() / 2]),
        ms(times[times.len() - 1]),
    );
}

fn measure(name: &str, tl: &Timeline, gpu: &GpuContext) -> Result<(), Box<dyn Error>> {
    let mut renderer = Renderer::new(gpu, RenderOptions::from(tl.config()))?;
    let time = |k: usize| tl.duration() * k as f32 / FRAMES as f32;
    for k in 0..WARM_UP {
        renderer.render(&tl.frame_at(time(k * FRAMES / WARM_UP))?)?;
    }

    let (mut eval, mut render) = (Vec::new(), Vec::new());
    for k in 0..FRAMES {
        let start = Instant::now();
        let frame = tl.frame_at(time(k))?;
        eval.push(start.elapsed());

        let start = Instant::now();
        renderer.render(&frame)?;
        render.push(start.elapsed());
    }
    println!("{name}");
    report("frame_at", eval);
    report("render", render);
    Ok(())
}

/// Times the export of `tl` to a file that is then removed.
fn export(name: &str, tl: &Timeline, gpu: &GpuContext) -> Result<(), Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!("fernim-bench-{}.mp4", std::process::id()));
    let start = Instant::now();
    let result = render_video(tl, gpu, VideoOptions::from(tl.config()), &path, |_| {});
    let seconds = start.elapsed().as_secs_f64();
    if let Err(RenderError::FfmpegNotFound) = result {
        println!("{name}: there is no ffmpeg");
        return Ok(());
    }
    result?;
    std::fs::remove_file(&path)?;
    let frames = tl.frame_count();
    let fps = frames as f64 / seconds;
    println!("{name}\n  export    {frames} frames in {seconds:.2} s, {fps:.0} fps");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let gpu = GpuContext::new()?;
    println!("{FRAMES} frames at 1920x1080 on {}", gpu.adapter_name());
    measure("shapes", &shapes(), &gpu)?;
    measure("axes", &axes(|_| {}), &gpu)?;
    let near = axes(|cam| (cam.focus, cam.height) = (RIGHT * 2.0 + UP, 2.0));
    measure("axes, zoomed", &near, &gpu)?;
    let tilted = axes(|cam| (cam.phi, cam.fov) = (60.0 * DEGREES, 40.0 * DEGREES));
    measure("axes, in perspective", &tilted, &gpu)?;
    measure("sphere", &sphere(), &gpu)?;
    measure("dots and an image", &dots()?, &gpu)?;
    for n in [150, 1000] {
        measure(&format!("{n} epicycles"), &epicycles(n, false), &gpu)?;
        let name = format!("{n} epicycles and an inset");
        measure(&name, &epicycles(n, true), &gpu)?;
    }
    export("explanation", &explanation(), &gpu)?;
    export("plot", &plot(), &gpu)
}
