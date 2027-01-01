//! Shared helpers for the GPU tests: adapter lookup, scene building and
//! golden-image comparison.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, Image, RenderError, RenderOptions, Renderer};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The GPU context shared by every test in this binary, or `None` (after
/// printing why) on a machine without an adapter, so GPU tests pass
/// trivially there.
///
/// One context per process, not one per test. In debug builds wgpu names
/// every Vulkan object through `VK_EXT_debug_utils`, and the Vulkan loader
/// (seen with 1.4.341) finds the device behind each name by walking every
/// device of every instance under a lock that `vkDestroyDevice` does not
/// take. With a context per test, one test dropping its device while another
/// named an object segfaulted the binary in about 1 run of 30.
#[allow(dead_code)]
pub fn gpu() -> Option<&'static GpuContext> {
    static GPU: OnceLock<Option<GpuContext>> = OnceLock::new();
    let gpu = GPU
        .get_or_init(|| match GpuContext::new() {
            Ok(gpu) => Some(gpu),
            Err(RenderError::NoAdapter) => None,
            Err(e) => panic!("GPU setup failed: {e}"),
        })
        .as_ref();
    if gpu.is_none() {
        println!("skipping: no GPU adapter");
    }
    gpu
}

/// Records a scene at 320×180 with the default background.
#[allow(dead_code)]
pub fn scene(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

/// Records a scene at 1080p with the default background.
#[allow(dead_code)]
pub fn large(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig::default());
    f(&mut sc);
    sc.finish()
}

/// The frame at `t`, with the options of the scene.
#[allow(dead_code)]
pub fn render(gpu: &GpuContext, tl: &Timeline, t: f32) -> Image {
    let opts = RenderOptions::from(tl.config());
    let frame = tl.frame_at(t).unwrap();
    Renderer::new(gpu, opts).unwrap().render(&frame).unwrap()
}

/// Sees the scene from `theta`, `phi` with this field of view, in degrees.
#[allow(dead_code)]
pub fn look(sc: &mut Scene, (theta, phi, fov): (f32, f32, f32)) {
    let cam = sc.camera();
    sc.set(cam, |c| {
        (c.theta, c.phi, c.fov) = (theta * DEGREES, phi * DEGREES, fov * DEGREES);
    });
}

#[allow(dead_code)]
pub fn at(img: &Image, column: usize, row: usize) -> [u8; 3] {
    let i = (row * img.width as usize + column) * 4;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

/// The column and the row where a place of the frame is, if it is in it.
#[allow(dead_code)]
pub fn place(img: &Image, p: Vec2) -> Option<[usize; 2]> {
    let px = 8.0 / img.height as f32;
    let column = (img.width as f32 / 2.0 + p.x / px).floor();
    let row = (img.height as f32 / 2.0 - p.y / px).floor();
    let inside = column >= 0.0 && row >= 0.0;
    let inside = inside && column < img.width as f32 && row < img.height as f32;
    inside.then_some([column as usize, row as usize])
}

/// The color where the point `p` of the scene is, if it is in the frame.
#[allow(dead_code)]
pub fn pixel(img: &Image, cam: &Camera, p: Vec3) -> Option<[u8; 3]> {
    let [column, row] = place(img, cam.project(p)?.truncate())?;
    Some(at(img, column, row))
}

#[allow(dead_code)]
pub fn bytes(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.to_array().map(|v| (v * 255.0).round() as u8);
    [r, g, b]
}

/// How much the channel that differs the most does.
#[allow(dead_code)]
pub fn off(a: [u8; 3], b: [u8; 3]) -> u8 {
    let off = a.iter().zip(b).map(|(a, b)| a.abs_diff(b));
    off.fold(0, u8::max)
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.png"))
}

fn read_png(path: &PathBuf) -> (u32, u32, Vec<u8>) {
    let file = File::open(path).unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    let mut reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()));
    let mut buf = vec![0; reader.output_buffer_size().expect("png too large")];
    let info = reader
        .next_frame(&mut buf)
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()));
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{} is not 8-bit RGBA",
        path.display()
    );
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// Compares `img` with `tests/golden/<name>.png`.
///
/// A pixel matches when every channel differs by at most 8; the test fails
/// unless at least 99.5% of the pixels match. With `FERNIM_BLESS=1`, or when
/// the golden file does not exist yet, writes it instead. A missing golden is
/// an error when the `CI` environment variable is set.
#[allow(dead_code)]
pub fn check_golden(name: &str, img: &Image) {
    let path = golden_path(name);
    let bless = std::env::var("FERNIM_BLESS").is_ok_and(|v| v == "1");
    if !bless && !path.exists() && std::env::var_os("CI").is_some() {
        panic!("{name}: golden {} is missing and CI is set", path.display());
    }
    if bless || !path.exists() {
        img.save_png(&path)
            .unwrap_or_else(|e| panic!("bless {name}: {e}"));
        println!("blessed {name}");
        return;
    }
    let (w, h, gold) = read_png(&path);
    assert_eq!(
        (w, h),
        (img.width, img.height),
        "{name}: golden size differs from the render"
    );
    let total = (w * h) as usize;
    let mut bad = 0usize;
    let mut first_bad = None;
    for (i, (a, b)) in img
        .rgba
        .chunks_exact(4)
        .zip(gold.chunks_exact(4))
        .enumerate()
    {
        if a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > 8) {
            bad += 1;
            if first_bad.is_none() {
                first_bad = Some((i as u32 % w, i as u32 / w, a.to_vec(), b.to_vec()));
            }
        }
    }
    let frac = bad as f64 / total as f64;
    if let Some((x, y, got, want)) = first_bad
        && frac > 0.005
    {
        panic!(
            "{name}: {:.3}% of pixels differ (limit 0.5%); first bad pixel ({x}, {y}): got {got:?}, golden {want:?}",
            frac * 100.0
        );
    }
}
