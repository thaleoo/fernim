//! The last pass, on textures: no window is opened.

use crate::error::RenderError;
use crate::gpu::{GpuContext, caught, watch_loss};
use crate::image::Image;
use crate::renderer::tests::gpu;
use crate::renderer::{RenderOptions, Renderer, padded_row, read_back, render_png};
use crate::screen::{Area, Canvas, Screen, ScreenRect, drawable, fit, surface_format};
use crate::tess::{linear_to_srgb, srgb_to_linear};
use fernim_core::prelude::*;
use fernim_core::timeline::Frame;
use raw_window_handle as rwh;
use std::process::Command;
use wgpu::TextureFormat as Format;

const FORMATS: [Format; 3] = [
    Format::Rgba8UnormSrgb,
    Format::Bgra8UnormSrgb,
    Format::Bgra8Unorm,
];

fn area(x: u32, y: u32, width: u32, height: u32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn scene(background: Color, f: impl FnOnce(&mut Scene)) -> (RenderOptions, Frame) {
    let mut sc = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        background,
        ..SceneConfig::default()
    });
    f(&mut sc);
    let tl = sc.finish();
    (RenderOptions::from(tl.config()), tl.frame_at(0.0).unwrap())
}

/// Something different in each corner, with edges, a gradient and what is seen through.
fn opaque() -> (RenderOptions, Frame) {
    scene(Color(0.1, 0.12, 0.2, 1.0), |sc| {
        let across = Paint::gradient(LEFT * 6.0, RIGHT * 6.0, [RED, GREEN, BLUE, WHITE]);
        let band = Rectangle::new(12.0, 1.5).stroke(WHITE, 0.0);
        sc.add(band.fill(across, 1.0).move_to(UP * 3.0));
        let square = Square::new(2.5).stroke(YELLOW, 6.0).fill(RED, 0.4);
        sc.add(square.move_to(LEFT * 5.0 + DOWN * 2.0));
        sc.add(Circle::new(1.7).fill(GREEN, 0.7).move_to(DOWN));
    })
}

fn rect(place: [f32; 4], color: Color, opacity: f32) -> ScreenRect {
    let [x, y, width, height] = place;
    ScreenRect {
        x,
        y,
        width,
        height,
        color,
        opacity,
    }
}

/// What a window with this canvas would show.
fn shown(gpu: &GpuContext, canvas: &mut Canvas, frame: &Frame, over: &[ScreenRect]) -> Image {
    let (width, height) = canvas.size();
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("window"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: canvas.format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    canvas.prepare(frame, over).unwrap();
    canvas.draw(&target.create_view(&Default::default()));

    let row = padded_row(width);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("window"),
        size: u64::from(row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    let index = gpu.queue.submit([encoder.finish()]);
    let mut rgba = Vec::new();
    read_back(&gpu.device, &buffer, index, row, |padded| {
        rgba.extend_from_slice(&padded[..width as usize * 4]);
    })
    .unwrap();
    if canvas.format().remove_srgb_suffix() == Format::Bgra8Unorm {
        rgba.chunks_exact_mut(4).for_each(|px| px.swap(0, 2));
    }
    assert!(rgba.chunks_exact(4).all(|px| px[3] == 255), "it is opaque");
    Image {
        width,
        height,
        rgba,
    }
}

fn pixel(img: &Image, x: u32, y: u32) -> [u8; 3] {
    let i = (y * img.width + x) as usize * 4;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

/// The bytes of a color, given in linear light.
fn bytes(linear: [f32; 3]) -> [u8; 3] {
    linear.map(|c| (linear_to_srgb(c) * 255.0).round() as u8)
}

fn is_near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1)
}

/// `img` has `inside` in `area`, and black around it.
fn assert_framed(img: &Image, area: Area, inside: &Image, what: &str) {
    assert_eq!((area.width, area.height), (inside.width, inside.height));
    for y in 0..img.height {
        for x in 0..img.width {
            let (column, row) = (x.wrapping_sub(area.x), y.wrapping_sub(area.y));
            let want = if column < area.width && row < area.height {
                pixel(inside, column, row)
            } else {
                [0; 3]
            };
            let got = pixel(img, x, y);
            assert!(
                is_near(got, want),
                "{what}: {got:?} at {x}, {y}, not {want:?}"
            );
        }
    }
}

#[test]
fn the_frame_is_as_large_as_it_fits() {
    let hd = (1920, 1080);
    assert_eq!(fit((1000, 1000), hd), area(0, 219, 1000, 562));
    assert_eq!(fit((1000, 200), hd), area(322, 0, 355, 200));
    for size in [hd, (1280, 720), (3840, 2160), (16, 9)] {
        assert_eq!(fit(size, hd), area(0, 0, size.0, size.1));
    }
    // no side is 0, however narrow the window or the scene
    assert_eq!(fit((1, 1000), hd), area(0, 499, 1, 1));
    assert_eq!(fit((1000, 1), hd), area(499, 0, 1, 1));
    assert_eq!(fit((1, 1), hd), area(0, 0, 1, 1));
    assert_eq!(fit((800, 600), (8000, 1)), area(0, 299, 800, 1));
    let max = u32::MAX;
    assert_eq!(fit((max, max), (max, max)), area(0, 0, max, max));
}

#[test]
fn a_window_too_large_is_drawn_up_to_the_limit() {
    assert_eq!(drawable((1280, 720), 8192), Some((1280, 720)));
    assert_eq!(drawable((10_000, 720), 8192), Some((8192, 720)));
    assert_eq!(drawable((u32::MAX, u32::MAX), 8192), Some((8192, 8192)));
    for nothing in [(0, 0), (0, 720), (1280, 0)] {
        assert_eq!(drawable(nothing, 8192), None);
    }
}

#[test]
fn an_srgb_format_is_better() {
    let (rgba, bgra) = (Format::Rgba8UnormSrgb, Format::Bgra8UnormSrgb);
    let plain = Format::Bgra8Unorm;
    assert_eq!(surface_format(&[plain, bgra, rgba]), Some(bgra));
    // this one takes linear light, although it is not sRGB
    let float = Format::Rgba16Float;
    assert_eq!(surface_format(&[float, plain]), Some(plain));
    assert_eq!(surface_format(&[float]), None);
    assert_eq!(surface_format(&[]), None);
}

#[test]
fn it_shows_the_pixels_of_the_image() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = opaque();
    for format in FORMATS {
        // the size of the scene, bars above and below, and at the sides
        for (size, place) in [
            ((320, 180), area(0, 0, 320, 180)),
            ((300, 301), area(0, 66, 300, 168)),
            ((401, 100), area(112, 0, 177, 100)),
        ] {
            let mut canvas = Canvas::new(gpu, format, opts, size).unwrap();
            let got = shown(gpu, &mut canvas, &frame, &[]);
            let opts = RenderOptions {
                width: place.width,
                height: place.height,
                ..opts
            };
            let want = Renderer::new(gpu, opts).unwrap().render(&frame).unwrap();
            assert_framed(&got, place, &want, &format!("{format:?} {size:?}"));
        }
    }
}

/// A scene with a surface, and a view of it that goes out by a corner.
fn with_a_view() -> (RenderOptions, Frame) {
    scene(Color(0.1, 0.12, 0.2, 1.0), |sc| {
        sc.add(Sphere::new(1.5).resolution(16, 8));
        sc.add(Line::new(LEFT * 7.0, RIGHT * 7.0).stroke(YELLOW, 20.0));
        let mut near = Camera::default();
        (near.focus, near.height, near.phi) = (RIGHT, 2.0, 0.5);
        let mut view = VItem::view(near, 6.0, 4.0);
        view.root_mut().fill(RED, 1.0).stroke(WHITE, 8.0);
        sc.add(view.move_to(RIGHT * 5.0 + UP * 2.6));
        sc.add(Square::new(1.0).fill(GREEN, 1.0).move_to(DL * 3.0).fixed());
    })
}

/// It is cut to the pixels of the frame and not to those of the window.
#[test]
fn a_view_is_the_same_on_the_window() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = with_a_view();
    for (size, place) in [
        ((320, 180), area(0, 0, 320, 180)),
        ((300, 301), area(0, 66, 300, 168)),
        ((401, 100), area(112, 0, 177, 100)),
    ] {
        let mut canvas = Canvas::new(gpu, FORMATS[0], opts, size).unwrap();
        let line = [rect([0.0, 0.0, 4.0, 4.0], WHITE, 1.0)];
        shown(gpu, &mut canvas, &frame, &line);
        let got = shown(gpu, &mut canvas, &frame, &[]);
        let opts = RenderOptions {
            width: place.width,
            height: place.height,
            ..opts
        };
        let want = Renderer::new(gpu, opts).unwrap().render(&frame).unwrap();
        assert_framed(&got, place, &want, &format!("{size:?}"));
        // the background of the view, up to the corner, and what is outside of it
        let [w, h] = [place.width, place.height];
        assert_eq!(pixel(&want, w - 2, 1), [240, 68, 68]);
        assert_ne!(pixel(&want, w / 4, 1), [240, 68, 68]);
        assert_ne!(pixel(&want, w - 2, h - 2), [240, 68, 68]);
    }
}

#[test]
fn what_is_transparent_is_over_black() {
    let Some(gpu) = gpu() else { return };
    let fill = Color(0.9, 0.5, 0.2, 1.0);
    let (opts, frame) = scene(Color(0.0, 0.0, 0.0, 0.0), |sc| {
        sc.add(Square::new(4.0).stroke(WHITE, 0.0).fill(fill, 0.4));
    });
    let tinted = RenderOptions {
        background: Some(Color(0.2, 0.8, 0.6, 0.5)),
        ..opts
    };
    let over_black = |c: Color, a: f32| bytes([c.0, c.1, c.2].map(|c| srgb_to_linear(c) * a));
    for format in FORMATS {
        let mut canvas = Canvas::new(gpu, format, opts, (320, 180)).unwrap();
        let got = shown(gpu, &mut canvas, &frame, &[]);
        assert_eq!(pixel(&got, 5, 5), [0; 3]);
        let (middle, want) = (pixel(&got, 160, 90), over_black(fill, 0.4));
        assert!(
            is_near(middle, want),
            "{format:?}: {middle:?}, not {want:?}"
        );

        let mut canvas = Canvas::new(gpu, format, tinted, (320, 180)).unwrap();
        let got = pixel(&shown(gpu, &mut canvas, &frame, &[]), 5, 5);
        let want = over_black(Color(0.2, 0.8, 0.6, 1.0), 0.5);
        assert!(is_near(got, want), "{format:?}: {got:?}, not {want:?}");
    }
}

#[test]
fn a_rectangle_changes_only_its_pixels() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = opaque();
    let (red, blue) = (Color(0.8, 0.3, 0.1, 1.0), Color(0.1, 0.4, 0.9, 1.0));
    let over = [
        // from the bar above the frame into it
        rect([20.0, 50.0, 31.0, 40.0], red, 1.0),
        // over the first one
        rect([30.0, 60.0, 5.0, 5.0], blue, 1.0),
        // partly out of the window
        rect([290.0, 295.0, 50.0, 50.0], blue, 1.0),
        // these draw nothing
        rect([100.0, 100.0, 0.0, 10.0], red, 1.0),
        rect([100.0, 100.0, 10.0, -10.0], red, 1.0),
        rect([f32::NAN, 100.0, 10.0, 10.0], red, 1.0),
        rect([100.0, 100.0, f32::INFINITY, 10.0], red, 1.0),
        rect([100.0, 100.0, 10.0, 10.0], red, 0.0),
        rect([100.0, 100.0, 10.0, 10.0], red, f32::NAN),
    ];
    for format in FORMATS {
        let mut canvas = Canvas::new(gpu, format, opts, (300, 300)).unwrap();
        let before = shown(gpu, &mut canvas, &frame, &[]);
        let got = shown(gpu, &mut canvas, &frame, &over);
        for y in 0..300 {
            for x in 0..300 {
                let is_in = |r: &ScreenRect| {
                    let (x, y) = (x as f32 - r.x, y as f32 - r.y);
                    x >= 0.0 && y >= 0.0 && x < r.width && y < r.height
                };
                let got = pixel(&got, x, y);
                match over[..3].iter().rfind(|r| is_in(r)) {
                    Some(r) => {
                        let Color(r, g, b, _) = r.color;
                        let want = [r, g, b].map(|c| (c * 255.0).round() as u8);
                        assert!(is_near(got, want), "{format:?} at {x}, {y}: {got:?}");
                    }
                    None => assert_eq!(got, pixel(&before, x, y), "{format:?} at {x}, {y}"),
                }
            }
        }
        // they are gone in the next frame
        assert!(shown(gpu, &mut canvas, &frame, &[]) == before);
    }
}

#[test]
fn a_rectangle_can_be_seen_through() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = scene(Color(0.0, 0.0, 1.0, 1.0), |_| {});
    let half = bytes([0.5; 3])[0];
    // half of it in linear light, or in sRGB if the surface only takes that
    for (format, half) in FORMATS.into_iter().zip([half, half, 128]) {
        let mut canvas = Canvas::new(gpu, format, opts, (320, 180)).unwrap();
        let place = [10.0, 10.0, 20.0, 20.0];
        let faint = Color(1.0, 1.0, 1.0, 0.5);
        for (color, opacity) in [(WHITE, 0.5), (faint, 1.0)] {
            let over = [rect(place, color, opacity)];
            let got = pixel(&shown(gpu, &mut canvas, &frame, &over), 15, 15);
            assert!(is_near(got, [half, half, 255]), "{format:?}: {got:?}");
        }
    }
}

#[test]
fn there_can_be_many_rectangles() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = scene(BLACK, |_| {});
    let mut canvas = Canvas::new(gpu, FORMATS[0], opts, (320, 180)).unwrap();
    let over: Vec<_> = (0..160)
        .map(|i| rect([i as f32 * 2.0, 3.0, 1.0, 1.0], WHITE, 1.0))
        .collect();
    for count in [1, 160, 2] {
        let got = shown(gpu, &mut canvas, &frame, &over[..count]);
        for x in 0..320 {
            let is_white = x % 2 == 0 && x < count as u32 * 2;
            assert_eq!(pixel(&got, x, 3), [if is_white { 255 } else { 0 }; 3]);
        }
    }
}

#[test]
fn a_resized_canvas_is_as_new() {
    let Some(gpu) = gpu() else { return };
    let (opts, frame) = opaque();
    let over = [rect([3.0, 4.0, 50.0, 20.0], YELLOW, 0.5)];
    let mut resized = Canvas::new(gpu, FORMATS[1], opts, (320, 180)).unwrap();
    shown(gpu, &mut resized, &frame, &over);
    // the frame is the same in the second and in the third, but not where it is
    for size in [(200, 300), (200, 113), (200, 301), (1, 1), (640, 360)] {
        resized.resize(size).unwrap();
        let mut new = Canvas::new(gpu, FORMATS[1], opts, size).unwrap();
        let got = shown(gpu, &mut resized, &frame, &over);
        assert!(got == shown(gpu, &mut new, &frame, &over), "{size:?}");
    }
}

#[test]
fn a_scene_without_size_is_an_error() {
    let Some(gpu) = gpu() else { return };
    let (opts, _) = opaque();
    for (width, height) in [(0, 180), (320, 0), (0, 0)] {
        let opts = RenderOptions {
            width,
            height,
            ..opts
        };
        let made = Canvas::new(gpu, FORMATS[0], opts, (320, 180)).map(|_| ());
        assert!(
            matches!(made, Err(RenderError::InvalidSize { .. })),
            "{width}x{height} gave {made:?}"
        );
    }
}

#[test]
fn a_failure_of_the_gpu_does_not_panic() {
    let Some(gpu) = gpu() else { return };
    let buffer = |usage| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage,
            mapped_at_creation: false,
        })
    };
    let good = wgpu::BufferUsages::VERTEX;
    // it cannot be mapped and be for vertices
    let bad = good | wgpu::BufferUsages::MAP_READ;
    let inner = caught(&gpu.device, || {
        let inner = caught(&gpu.device, || buffer(bad)).map(|_| ());
        buffer(good);
        inner
    });
    // the one outside does not see what the other one has caught
    let message = inner.unwrap().unwrap_err();
    assert!(message.contains("create_buffer"), "{message}");
    assert_eq!(caught(&gpu.device, || 7), Ok(7));
}

/// Whether this process only runs `test`. If not, runs it in one that does: a test that
/// breaks the device takes it from the others, and with two of them the process may crash,
/// see `GpuContext`.
fn is_alone(test: &str) -> bool {
    const ALONE: &str = "FERNIM_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let mut alone = Command::new(std::env::current_exe().unwrap());
    alone.args(["--exact", &format!("screen_tests::{test}")]);
    let done = alone.env(ALONE, "1").output().unwrap();
    let out = String::from_utf8_lossy(&done.stdout);
    let err = String::from_utf8_lossy(&done.stderr);
    let has_passed = done.status.success() && out.contains("1 passed");
    assert!(has_passed, "{}\n{out}\n{err}", done.status);
    false
}

/// As when the driver fails while the window is open and a frame is saved.
#[test]
fn a_picture_without_the_device_is_an_error() {
    if !is_alone("a_picture_without_the_device_is_an_error") {
        return;
    }
    let Some(gpu) = gpu() else { return };
    let mut sc = Scene::new(SceneConfig::default());
    sc.add(Circle::new(1.0));
    let tl = sc.finish();
    gpu.device.destroy();
    let name = format!("fernim-no-device-{}.png", std::process::id());
    let path = std::env::temp_dir().join(name);
    let saved = render_png(&tl, 0.0, gpu, RenderOptions::from(tl.config()), &path);
    assert!(matches!(saved, Err(RenderError::Gpu(_))), "{saved:?}");
    assert!(!path.exists());
}

#[test]
fn a_lost_device_is_noticed() {
    if !is_alone("a_lost_device_is_noticed") {
        return;
    }
    let Some(gpu) = gpu() else { return };
    let loss = watch_loss(&gpu.device);
    assert_eq!(loss.get(), None);
    gpu.device.destroy();
    gpu.device.poll(wgpu::PollType::Poll).unwrap();
    let why = loss.get().expect("it was destroyed");
    assert!(why.contains("Destroyed"), "{why}");
}

/// The handle of a window that was closed.
struct Closed;

impl rwh::HasWindowHandle for Closed {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        Err(rwh::HandleError::Unavailable)
    }
}

impl rwh::HasDisplayHandle for Closed {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Err(rwh::HandleError::Unavailable)
    }
}

#[test]
fn a_window_without_handle_is_an_error() {
    let (opts, _) = opaque();
    let made = Screen::new(Closed, (320, 180), opts).map(|_| ());
    assert!(matches!(made, Err(RenderError::Surface(_))), "{made:?}");
}
