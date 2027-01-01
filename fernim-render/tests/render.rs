mod common;

use common::{check_golden, scene};
use fernim_core::prelude::*;
use fernim_core::timeline::{Frame, Timeline};
use fernim_render::{Image, RenderError, RenderOptions, Renderer, render_png};
use std::error::Error;
use std::fs::File;
use std::io::BufReader;

fn px(img: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

fn center(img: &Image) -> [u8; 4] {
    px(img, img.width / 2, img.height / 2)
}

fn render(gpu: &fernim_render::GpuContext, tl: &Timeline, opts: RenderOptions) -> Image {
    let frame = tl.frame_at(0.0).unwrap();
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

fn render_default(gpu: &fernim_render::GpuContext, tl: &Timeline) -> Image {
    render(gpu, tl, RenderOptions::from(tl.config()))
}

fn no_stroke(mut v: VItem) -> VItem {
    v.stroke.width = 0.0;
    v
}

fn basic_shapes() -> Timeline {
    scene(|sc| {
        let mut c = Circle::new(1.2).fill(BLUE, 0.8).stroke(WHITE, 4.0).build();
        c.root_mut().shift(LEFT * 4.0);
        sc.add(c);
        sc.add(Square::new(2.0).fill(RED, 1.0).stroke(YELLOW, 6.0));
        let mut t = Triangle::new(1.3)
            .fill(GREEN, 1.0)
            .stroke(WHITE, 3.0)
            .build();
        t.root_mut().shift(RIGHT * 4.0);
        sc.add(t);
    })
}

#[test]
fn background_is_exact() {
    let Some(gpu) = common::gpu() else { return };
    let bg = Color::from_hex("#1e1e2e").unwrap();
    let tl = scene(|_| {});
    let img = render(
        gpu,
        &tl,
        RenderOptions {
            background: Some(bg),
            ..RenderOptions::from(tl.config())
        },
    );
    assert_eq!(img.rgba.len(), 320 * 180 * 4);
    let want = [0x1e, 0x1e, 0x2e, 255];
    for (i, p) in img.rgba.chunks_exact(4).enumerate() {
        assert!(
            p.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1),
            "pixel {i}: {p:?}, want {want:?}"
        );
    }
    println!("background_is_exact: pixel 0 = {:?}", &img.rgba[0..4]);
}

#[test]
fn background_is_that_of_the_scene_unless_told() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|_| {});
    let opts = RenderOptions::from(tl.config());
    assert_eq!(opts.background, None);
    let plain = |r: &mut Renderer, color: Color| {
        let mut sc = Scene::new(SceneConfig {
            background: color,
            ..tl.config().clone()
        });
        sc.wait(1.0);
        let img = r.render(&sc.finish().frame_at(0.0).unwrap()).unwrap();
        center(&img)
    };
    // one renderer, frames of several scenes
    let mut r = Renderer::new(gpu, opts).unwrap();
    assert_eq!(plain(&mut r, Color(1.0, 0.0, 0.0, 1.0)), [255, 0, 0, 255]);
    assert_eq!(plain(&mut r, Color(0.0, 0.0, 1.0, 1.0)), [0, 0, 255, 255]);
    let background = Some(Color(0.0, 1.0, 0.0, 1.0));
    let mut r = Renderer::new(gpu, RenderOptions { background, ..opts }).unwrap();
    assert_eq!(plain(&mut r, Color(1.0, 0.0, 0.0, 1.0)), [0, 255, 0, 255]);
}

#[test]
fn mid_gray_round_trips() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(no_stroke(
            Square::new(20.0)
                .fill(Color(0.5, 0.5, 0.5, 1.0), 1.0)
                .build(),
        ));
    });
    let p = center(&render_default(gpu, &tl));
    println!("mid_gray_round_trips: center = {p:?}");
    assert!(p[..3].iter().all(|c| c.abs_diff(128) <= 1), "{p:?}");
    assert_eq!(p[3], 255);
}

#[test]
fn half_white_over_black_blends_linearly() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(no_stroke(Square::new(20.0).fill(WHITE, 0.5).build()));
    });
    let img = render(
        gpu,
        &tl,
        RenderOptions {
            background: Some(BLACK),
            ..RenderOptions::from(tl.config())
        },
    );
    let p = center(&img);
    println!("half_white_over_black_blends_linearly: center = {p:?}");
    assert!(p[..3].iter().all(|c| c.abs_diff(188) <= 2), "{p:?}");
    assert_eq!(p[3], 255);
}

fn transparency_scene() -> Timeline {
    scene(|sc| {
        for (color, dir) in [(RED, UP), (GREEN, DL), (BLUE, DR)] {
            let mut c = no_stroke(Circle::new(1.5).fill(color, 0.5).build());
            c.root_mut().shift(dir * 0.8);
            sc.add(c);
        }
    })
}

fn transparent() -> RenderOptions {
    RenderOptions {
        background: Some(Color(0.0, 0.0, 0.0, 0.0)),
        width: 320,
        height: 180,
        msaa: 4,
    }
}

#[test]
fn half_red_on_transparent_is_straight() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(no_stroke(
            Square::new(2.0)
                .fill(Color(1.0, 0.0, 0.0, 1.0), 0.5)
                .build(),
        ));
    });
    let p = center(&render(gpu, &tl, transparent()));
    println!("half_red_on_transparent_is_straight: center = {p:?}");
    let want = [255u8, 0, 0, 128];
    assert!(
        p.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2),
        "{p:?}, want {want:?}"
    );
}

#[test]
fn fully_transparent_pixels_are_zero() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(no_stroke(
            Square::new(2.0)
                .fill(Color(1.0, 0.0, 0.0, 1.0), 0.5)
                .build(),
        ));
    });
    let img = render(gpu, &tl, transparent());
    assert_eq!(px(&img, 2, 2), [0, 0, 0, 0]);
    assert_eq!(px(&img, 317, 177), [0, 0, 0, 0]);
}

#[test]
fn opaque_background_results_unchanged() {
    let Some(gpu) = common::gpu() else { return };
    // the existing golden, compared without blessing
    check_golden("transparency", &render_default(gpu, &transparency_scene()));
}

#[test]
fn render_is_deterministic() {
    let Some(gpu) = common::gpu() else { return };
    let tl = basic_shapes();
    let frame = tl.frame_at(0.0).unwrap();
    let mut r = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
    let a = r.render(&frame).unwrap();
    let b = r.render(&frame).unwrap();
    assert!(a.rgba == b.rgba, "two renders of the same frame differ");
}

#[test]
fn frame_with_bad_item_still_renders() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(
            Circle::new(1.0)
                .fill(Color::rgb(1.0, 0.0, 0.0), 1.0)
                .stroke(RED, 0.0),
        );
    });
    let mut frame = tl.frame_at(0.0).unwrap();
    let mut nan = Circle::new(2.0).fill(BLUE, 1.0).build();
    nan.points[2].x = f32::NAN;
    frame.items.push(nan);
    let img = Renderer::new(gpu, RenderOptions::from(tl.config()))
        .unwrap()
        .render(&frame)
        .unwrap();
    assert_eq!(center(&img), [255, 0, 0, 255]);
}

#[test]
fn invalid_sizes_are_errors() {
    let Some(gpu) = common::gpu() else { return };
    let opts = |width, height| RenderOptions {
        width,
        height,
        background: Some(BLACK),
        msaa: 4,
    };
    let max = match Renderer::new(gpu, opts(0, 180)) {
        Err(RenderError::InvalidSize {
            width: 0,
            height: 180,
            max,
        }) => max,
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("0x180 accepted"),
    };
    assert!(max >= 2048);
    assert!(matches!(
        Renderer::new(gpu, opts(max + 1, 180)),
        Err(RenderError::InvalidSize { .. })
    ));
    assert!(matches!(
        Renderer::new(gpu, opts(320, 0)),
        Err(RenderError::InvalidSize { .. })
    ));
    let e = Renderer::new(gpu, opts(0, 180)).err().unwrap();
    assert!(e.to_string().contains("0x180"), "{e}");
}

#[test]
fn png_round_trip() {
    let Some(gpu) = common::gpu() else { return };
    let img = render_default(gpu, &basic_shapes());
    let dir = std::env::temp_dir().join(format!("fernim-render-png-{}", std::process::id()));
    let path = dir.join("nested/out.png");
    img.save_png(&path).unwrap();
    let mut reader = png::Decoder::new(BufReader::new(File::open(&path).unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((info.width, info.height), (img.width, img.height));
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert!(buf == img.rgba, "PNG bytes differ from the image");
}

#[test]
fn render_png_reports_eval_error() {
    let Some(gpu) = common::gpu() else { return };
    let tl = basic_shapes();
    let path = std::env::temp_dir().join(format!(
        "fernim-render-never-written-{}.png",
        std::process::id()
    ));
    let e = render_png(&tl, f32::NAN, gpu, RenderOptions::from(tl.config()), &path)
        .err()
        .unwrap();
    assert!(matches!(e, RenderError::Eval { .. }), "{e}");
    assert!(e.source().is_some());
    assert!(!path.exists());
}

#[test]
fn save_png_into_a_file_path_is_io_error() {
    let img = Image {
        width: 1,
        height: 1,
        rgba: vec![0, 0, 0, 255],
    };
    let dir = std::env::temp_dir().join(format!("fernim-render-io-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let blocker = dir.join("file");
    std::fs::write(&blocker, b"x").unwrap();
    let e = img.save_png(&blocker.join("out.png")).err().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(matches!(e, RenderError::Io { .. }), "{e}");
    assert!(e.source().is_some());
}

#[test]
fn golden_basic_shapes() {
    let Some(gpu) = common::gpu() else { return };
    check_golden("basic_shapes", &render_default(gpu, &basic_shapes()));
}

#[test]
fn golden_thin_strokes() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        for (w, y) in [(3.0, 2.4), (6.0, 0.8), (12.0, -0.8), (24.0, -2.4)] {
            sc.add(Line::new(Vec3::new(-5.5, y, 0.0), Vec3::new(5.5, y, 0.0)).stroke(WHITE, w));
        }
    });
    check_golden("thin_strokes", &render_default(gpu, &tl));
}

#[test]
fn golden_transparency() {
    let Some(gpu) = common::gpu() else { return };
    check_golden("transparency", &render_default(gpu, &transparency_scene()));
}

#[test]
fn golden_holes() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene(|sc| {
        sc.add(Annulus::new(1.2, 2.5).fill(BLUE, 1.0).stroke(WHITE, 3.0));
    });
    check_golden("holes", &render_default(gpu, &tl));
}

fn red_disc() -> Timeline {
    scene(|sc| {
        sc.add(no_stroke(
            Circle::new(2.03)
                .fill(Color(1.0, 0.0, 0.0, 1.0), 1.0)
                .build(),
        ));
    })
}

/// Pixels of the center row that are neither black nor red (±2).
fn partial_pixels(gpu: &fernim_render::GpuContext, msaa: u32) -> Vec<[u8; 4]> {
    let tl = red_disc();
    let img = render(
        gpu,
        &tl,
        RenderOptions {
            background: Some(BLACK),
            msaa,
            ..RenderOptions::from(tl.config())
        },
    );
    let y = img.height / 2;
    (0..img.width)
        .map(|x| px(&img, x, y))
        .filter(|p| {
            let is = |want: [u8; 4]| p.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2);
            !is([0, 0, 0, 255]) && !is([255, 0, 0, 255])
        })
        .collect()
}

#[test]
fn msaa_1_has_hard_edges() {
    let Some(gpu) = common::gpu() else { return };
    let partial = partial_pixels(gpu, 1);
    println!("msaa_1_has_hard_edges: partial pixels = {partial:?}");
    assert!(partial.is_empty(), "{partial:?}");
    // the row really crosses the disc: red inside, black outside
    let tl = red_disc();
    let img = render(
        gpu,
        &tl,
        RenderOptions {
            background: Some(BLACK),
            msaa: 1,
            ..RenderOptions::from(tl.config())
        },
    );
    assert_eq!(center(&img), [255, 0, 0, 255]);
    assert_eq!(px(&img, 0, 0), [0, 0, 0, 255]);
}

#[test]
fn msaa_4_has_partial_edges() {
    let Some(gpu) = common::gpu() else { return };
    let partial = partial_pixels(gpu, 4);
    println!("msaa_4_has_partial_edges: partial pixels = {partial:?}");
    assert!(!partial.is_empty());
}

#[test]
fn msaa_3_is_error() {
    let Some(gpu) = common::gpu() else { return };
    let tl = red_disc();
    let opts = RenderOptions {
        msaa: 3,
        ..RenderOptions::from(tl.config())
    };
    match Renderer::new(gpu, opts) {
        Err(RenderError::UnsupportedMsaa { requested: 3, .. }) => {}
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("msaa 3 accepted"),
    }
    let opts = RenderOptions { msaa: 0, ..opts };
    assert!(matches!(
        Renderer::new(gpu, opts),
        Err(RenderError::UnsupportedMsaa { requested: 0, .. })
    ));
}

#[test]
fn msaa_supported_list_contains_1_and_4() {
    let Some(gpu) = common::gpu() else { return };
    let tl = red_disc();
    let opts = RenderOptions {
        msaa: 3,
        ..RenderOptions::from(tl.config())
    };
    let supported = match Renderer::new(gpu, opts) {
        Err(RenderError::UnsupportedMsaa { supported, .. }) => supported,
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("msaa 3 accepted"),
    };
    println!("msaa_supported_list_contains_1_and_4: supported = {supported:?}");
    assert!(
        supported.contains(&1) && supported.contains(&4),
        "{supported:?}"
    );
    for msaa in supported {
        if let Err(e) = Renderer::new(gpu, RenderOptions { msaa, ..opts }) {
            panic!("msaa {msaa} is listed as supported but fails: {e}");
        }
    }
}

/// White-on-black render at `msaa` 1, so only analytic AA softens edges.
fn render_aa(gpu: &fernim_render::GpuContext, tl: &Timeline) -> Image {
    render(
        gpu,
        tl,
        RenderOptions {
            background: Some(BLACK),
            msaa: 1,
            ..RenderOptions::from(tl.config())
        },
    )
}

/// Linear-light coverage of a white-on-black pixel: its red channel.
fn coverage(img: &Image, x: u32, y: u32) -> f32 {
    fernim_render::srgb_to_linear(px(img, x, y)[0] as f32 / 255.0)
}

#[test]
fn stroke_edge_profile_is_smooth() {
    let Some(gpu) = common::gpu() else { return };
    // 18 px at 1080 is 3 px at 180; y = 0 is a pixel boundary, so a pixel
    // center is at 0.5 px and the line sits 0.3 px above it
    let px_size = 8.0 / 180.0;
    let y = 0.8 * px_size;
    let tl = scene(|sc| {
        sc.add(Line::new(Vec3::new(-3.0, y, 0.0), Vec3::new(3.0, y, 0.0)).stroke(WHITE, 18.0));
    });
    let img = render_aa(gpu, &tl);
    let x = img.width / 2;
    let profile: Vec<(u32, f32)> = (0..img.height)
        .map(|y| (y, coverage(&img, x, y)))
        .filter(|&(_, c)| c > 0.0)
        .collect();
    let sum: f32 = profile.iter().map(|&(_, c)| c).sum();
    let partial = profile.iter().filter(|&&(_, c)| c < 1.0).count();
    println!(
        "stroke_edge_profile_is_smooth: sum = {sum}, partial = {partial}, profile = {profile:?}"
    );
    assert!((sum - 3.0).abs() <= 0.25, "sum {sum}, profile {profile:?}");
    assert!(partial >= 2, "{profile:?}");
}

#[test]
fn subpixel_line_never_vanishes() {
    let Some(gpu) = common::gpu() else { return };
    // 3 px at 1080 is 0.5 px at 180; a slight slope sweeps the line across
    // pixel centers and boundaries
    let tl = scene(|sc| {
        sc.add(Line::new(Vec3::new(-5.0, -0.3, 0.0), Vec3::new(5.0, 0.4, 0.0)).stroke(WHITE, 3.0));
    });
    let img = render_aa(gpu, &tl);
    // x = ±5 falls on columns 47.5 and 272.5; check the columns in between
    let empty: Vec<u32> = (48..=272)
        .filter(|&x| (0..img.height).all(|y| px(&img, x, y)[0] == 0))
        .collect();
    println!(
        "subpixel_line_never_vanishes: {} empty columns of 225: {empty:?}",
        empty.len()
    );
    assert!(empty.is_empty(), "{} empty columns: {empty:?}", empty.len());
    // drawn 1 px wide at alpha 0.5, each column's linear coverage sums to
    // the true width; columns 49..=271 stay clear of the round caps. The
    // slope 0.07 makes the exact sum 0.5 / cos(atan 0.07) = 0.5012, and 8-bit
    // sRGB rounding of the two lit pixels moves it by up to about 0.003;
    // measured 0.4978..0.5041, so 0.01 leaves twice the observed margin
    let sums: Vec<f32> = (49..=271)
        .map(|x| (0..img.height).map(|y| coverage(&img, x, y)).sum())
        .collect();
    let (lo, hi) = sums.iter().fold((f32::INFINITY, 0.0f32), |(lo, hi), &s| {
        (lo.min(s), hi.max(s))
    });
    println!("subpixel_line_never_vanishes: column sums in [{lo}, {hi}]");
    for (x, s) in (49..).zip(&sums) {
        assert!((s - 0.5).abs() <= 0.01, "column {x}: sum {s}");
    }
}

/// One context shared by renderers on several threads. A poll or submit on
/// one thread can pick up another thread's map callback and run it after
/// that thread's own poll has returned; every frame must still come back.
#[test]
fn renderers_on_many_threads_share_one_context() {
    let Some(gpu) = common::gpu() else { return };
    let tl = red_disc();
    let frame = tl.frame_at(0.0).unwrap();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let mut r = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
                for _ in 0..40 {
                    let img = r.render(&frame).unwrap();
                    assert_eq!(center(&img), [255, 0, 0, 255]);
                }
            });
        }
    });
}

/// A frame with only flat items, and one with something of each kind around an opaque sphere,
/// with strokes lying on it.
fn every_kind() -> [Frame; 2] {
    let flat = basic_shapes().frame_at(0.0).unwrap();
    let solid = scene(|sc| {
        let bytes = (0..64_u8).flat_map(|i| [i * 4, 255 - i * 3, (i % 8) * 30, 255]);
        let pixels = Pixels::from_rgba(8, 8, bytes.collect()).unwrap();
        sc.add(ImageItem::from_pixels(pixels).width(9.0));
        sc.add(Sphere::new(1.8).fill(BLUE, 1.0));
        for i in 0..6 {
            let mut circle = Circle::new(1.8).stroke(YELLOW, 4.0).build();
            circle
                .root_mut()
                .rotate_axis(i as f32 * PI / 6.0, RIGHT, ORIGIN);
            sc.add(circle);
        }
        let glass = Sphere::new(0.9).fill(GREEN, 0.5);
        sc.add(glass.shift(RIGHT * 2.4));
        let dots = (0..40).map(|i| Vec3::new(i as f32 * 0.25 - 5.0, 1.5, 1.0));
        let across = Paint::gradient(LEFT * 5.0, RIGHT * 5.0, [RED, WHITE]);
        sc.add(Dots::new(dots).radius(12.0).fill(across, 0.8));
        common::look(sc, (30.0, 60.0, 40.0));
    });
    [flat, solid.frame_at(0.0).unwrap()]
}

/// The frames of [`every_kind`], one after another.
fn render_all(r: &mut Renderer, frames: &[Frame]) -> Vec<Image> {
    frames.iter().map(|f| r.render(f).unwrap()).collect()
}

#[test]
fn resized_is_as_new() {
    let Some(gpu) = common::gpu() else { return };
    let frames = every_kind();
    for msaa in [1, 4] {
        let new = |width, height| {
            let opts = RenderOptions {
                width,
                height,
                background: None,
                msaa,
            };
            Renderer::new(gpu, opts).unwrap()
        };
        let mut resized = new(640, 360);
        render_all(&mut resized, &frames);
        // the last one is the size it already has
        for (width, height) in [(320, 200), (800, 450), (800, 450)] {
            resized.resize(width, height).unwrap();
            let size = (resized.view().width, resized.view().height);
            assert_eq!(size, (width, height));
            let got = render_all(&mut resized, &frames);
            let want = render_all(&mut new(width, height), &frames);
            for (i, (got, want)) in got.iter().zip(&want).enumerate() {
                assert_eq!((got.width, got.height), (width, height));
                let bad = got.rgba.iter().zip(&want.rgba).filter(|(a, b)| a != b);
                let bad = bad.count();
                assert_eq!(bad, 0, "{width}x{height}, msaa {msaa}, frame {i}");
                assert_eq!(got.rgba.len(), want.rgba.len());
            }
        }
    }
}

#[test]
fn a_bad_size_changes_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let frames = every_kind();
    let tl = basic_shapes();
    let mut r = Renderer::new(gpu, RenderOptions::from(tl.config())).unwrap();
    let before = render_all(&mut r, &frames);
    let max = match r.resize(0, 100) {
        Err(RenderError::InvalidSize {
            width: 0,
            height: 100,
            max,
        }) => max,
        other => panic!("0x100 gave {other:?}"),
    };
    for (width, height) in [
        (100, 0),
        (max + 1, 100),
        (100, max + 1),
        (u32::MAX, u32::MAX),
    ] {
        let result = r.resize(width, height);
        assert!(
            matches!(result, Err(RenderError::InvalidSize { .. })),
            "{width}x{height} gave {result:?}"
        );
        assert_eq!((r.view().width, r.view().height), (320, 180));
        assert!(render_all(&mut r, &frames) == before, "{width}x{height}");
    }
}
