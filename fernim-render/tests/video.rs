mod common;
#[path = "common/ffmpeg.rs"]
mod ffmpeg;

use fernim_core::prelude::*;
use fernim_core::timeline::{EvalError, Timeline};
use fernim_render::{
    GpuContext, Progress, RenderError, Renderer, VideoOptions, linear_to_srgb, render_video,
    srgb_to_linear,
};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// Held by every test that starts ffmpeg, including the probe, so that
/// `ffmpeg_children()` only ever sees the running test's ffmpeg.
static FFMPEG: Mutex<()> = Mutex::new(());

/// The ffmpeg lock, or `None` (after printing the skip line) when there is no
/// ffmpeg with libx264. The lock is taken before the probe runs.
fn ffmpeg_ready() -> Option<MutexGuard<'static, ()>> {
    let guard = FFMPEG.lock().unwrap_or_else(|e| e.into_inner());
    ffmpeg::has_x264().then_some(guard)
}

/// `true` when ffprobe runs; otherwise prints the skip line. Call it with
/// the ffmpeg lock held.
fn ffprobe_ready() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    let ok = *OK.get_or_init(|| {
        let version = Command::new("ffprobe").arg("-version").output();
        version.is_ok_and(|o| o.status.success())
    });
    if !ok {
        println!("skipping: ffprobe not found");
    }
    ok
}

/// An empty directory under the temp dir, named after the test and this
/// process, removed with its contents when dropped.
struct OutDir(PathBuf);

impl OutDir {
    fn new(name: &str) -> OutDir {
        let d = std::env::temp_dir().join(format!("fernim-video-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        OutDir(d)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Names of the entries in the directory (hidden ones included), sorted.
    fn entries(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

impl Drop for OutDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 320×180 at 10 fps; `f` records the scene.
fn scene10(f: impl FnOnce(&mut Scene)) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        fps: 10,
        width: 320,
        height: 180,
        ..SceneConfig::default()
    });
    f(&mut sc);
    sc.finish()
}

/// A circle shifting right for 0.5 s: 5 frames at 10 fps.
fn shifting_circle() -> Timeline {
    scene10(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 0.8).stroke(WHITE, 4.0));
        sc.play(c.anim().shift(RIGHT * 3.0).duration(0.5).rate(linear));
    })
}

fn opts(tl: &Timeline) -> VideoOptions {
    VideoOptions::from(tl.config())
}

fn run(tl: &Timeline, gpu: &GpuContext, o: VideoOptions, path: &Path) -> Result<(), RenderError> {
    render_video(tl, gpu, o, path, |_| {})
}

/// Frame `n` of the video at `path` as RGBA, converted from YUV with the
/// BT.709 matrix and limited range whatever the file's tags say, the way a
/// player shows HD video.
fn decode_frame(path: &Path, n: usize) -> Vec<u8> {
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .arg("-vf")
        .arg(format!(
            "select=eq(n\\,{n}),scale=in_color_matrix=bt709:in_range=tv:flags=accurate_rnd+full_chroma_int"
        ))
        .args(["-vframes", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .unwrap();
    assert!(decoded.status.success(), "decode failed: {decoded:?}");
    decoded.stdout
}

/// RGBA of pixel (x, y) in a 320-pixel-wide frame.
fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * 320 + x) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

/// Largest difference between the RGB channels of `a` and `b`.
fn rgb_diff(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
}

#[test]
fn video_has_exact_frame_count() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    if !ffprobe_ready() {
        return;
    }
    let tl = shifting_circle();
    assert_eq!(tl.frame_count(), 5);
    let dir = OutDir::new("frame-count");
    let out = dir.file("out.mp4");
    // A previous file is replaced by the new video.
    std::fs::write(&out, b"previous video").unwrap();
    run(&tl, gpu, opts(&tl), &out).unwrap();
    assert_eq!(dir.entries(), ["out.mp4"], "temp file left behind");
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(probe.status.success(), "ffprobe failed: {probe:?}");
    let n = String::from_utf8_lossy(&probe.stdout);
    println!(
        "video_has_exact_frame_count: ffprobe nb_read_frames = {}",
        n.trim()
    );
    assert_eq!(n.trim(), "5");
}

#[test]
fn video_frames_match_single_renders() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = shifting_circle();
    let dir = OutDir::new("frames-match");
    let out = dir.file("out.mp4");
    // Small blocks so frame 2 comes from the second block.
    let o = VideoOptions {
        block_size: 2,
        ..opts(&tl)
    };
    render_video(&tl, gpu, o, &out, |_| {}).unwrap();

    let got = decode_frame(&out, 2);

    let frame = tl.frame_at(tl.frame_time(2)).unwrap();
    let want = Renderer::new(gpu, o.render)
        .unwrap()
        .render(&frame)
        .unwrap();
    assert_eq!(got.len(), want.rgba.len());

    let mut within = 0usize;
    let mut max_diff = 0u8;
    for (a, b) in got.chunks_exact(4).zip(want.rgba.chunks_exact(4)) {
        let d = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        max_diff = max_diff.max(d);
        if d <= 24 {
            within += 1;
        }
    }
    let total = got.len() / 4;
    let pct = within as f64 * 100.0 / total as f64;
    println!(
        "video_frames_match_single_renders: {pct:.3}% of pixels within 24, max diff {max_diff}"
    );
    assert!(pct >= 98.0, "only {pct:.3}% of pixels within 24");

    // Frame 2 must differ from frame 0, or the comparison proves nothing.
    let f0 = Renderer::new(gpu, o.render)
        .unwrap()
        .render(&tl.frame_at(tl.frame_time(0)).unwrap())
        .unwrap();
    assert_ne!(f0.rgba, want.rgba);
}

#[test]
fn odd_size_video_is_error() {
    let Some(gpu) = common::gpu() else { return };
    let tl = shifting_circle();
    let dir = std::env::temp_dir().join(format!("fernim-odd-{}", std::process::id()));
    let path = dir.join("out.mp4");
    let mut o = opts(&tl);
    o.render.width = 321;
    let e = run(&tl, gpu, o, &path).unwrap_err();
    assert!(
        matches!(
            e,
            RenderError::OddVideoSize {
                width: 321,
                height: 180
            }
        ),
        "{e:?}"
    );
    assert!(!dir.exists(), "the output directory was created");
}

#[test]
fn invalid_render_options_fail_before_ffmpeg() {
    let Some(gpu) = common::gpu() else { return };
    let tl = shifting_circle();
    let dir = std::env::temp_dir().join(format!("fernim-msaa-{}", std::process::id()));
    let path = dir.join("out.mp4");
    let mut o = opts(&tl);
    o.render.msaa = 3;
    let e = run(&tl, gpu, o, &path).unwrap_err();
    assert!(matches!(e, RenderError::UnsupportedMsaa { .. }), "{e:?}");
    assert!(!dir.exists(), "the output directory was created");
}

#[test]
fn empty_timeline_is_error() {
    let Some(gpu) = common::gpu() else { return };
    let tl = scene10(|sc| {
        sc.add(Circle::new(1.0));
    });
    assert_eq!(tl.frame_count(), 0);
    let dir = OutDir::new("empty");
    let e = run(&tl, gpu, opts(&tl), &dir.file("out.mp4")).unwrap_err();
    assert!(matches!(e, RenderError::EmptyTimeline), "{e:?}");
    assert_eq!(dir.entries(), Vec::<String>::new());
}

#[test]
fn directory_output_is_error() {
    let Some(gpu) = common::gpu() else { return };
    let tl = shifting_circle();
    let dir = OutDir::new("dir-output");
    let e = run(&tl, gpu, opts(&tl), &dir.0).unwrap_err();
    match &e {
        RenderError::Io { path, source } => {
            assert_eq!(path, &dir.0);
            assert_eq!(source.kind(), std::io::ErrorKind::IsADirectory);
        }
        other => panic!("expected Io, got {other:?}"),
    }
    assert!(dir.0.is_dir());
    assert_eq!(dir.entries(), Vec::<String>::new());
}

#[test]
fn ffmpeg_failure_reports_stderr() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    // 3 s at 10 fps: 30 frames of 86 KB, far more than the pipe buffer, so
    // ffmpeg (which rejects the extension before reading any input) is dead
    // long before the last frame and a write must fail.
    let tl = scene10(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 0.8));
        sc.play(c.anim().shift(RIGHT * 3.0).duration(3.0));
    });
    let total = tl.frame_count();
    assert_eq!(total, 30);
    let dir = OutDir::new("ffmpeg-failure");
    let mut done = 0;
    let e = render_video(&tl, gpu, opts(&tl), &dir.file("out.notavideo"), |p| {
        done = p.done
    })
    .unwrap_err();
    let RenderError::Ffmpeg { status, stderr } = &e else {
        panic!("expected Ffmpeg, got {e:?}");
    };
    println!(
        "ffmpeg_failure_reports_stderr: {done}/{total} frames written, status {status:?}, stderr:\n{stderr}"
    );
    // Fewer frames than the total: the error came from a failed write
    // (broken pipe), not from ffmpeg's exit status after the last frame.
    assert!(done < total, "{done} of {total} frames were written");
    assert!(status.is_some_and(|s| s != 0), "status {status:?}");
    // ffmpeg's own wording, naming the file it could not open.
    assert!(stderr.contains("Error opening output file"), "{stderr}");
    assert!(stderr.contains(".notavideo"), "{stderr}");
    assert!(e.to_string().contains("Error opening output file"), "{e}");
    assert!(!e.to_string().to_lowercase().contains("broken pipe"), "{e}");
    assert_eq!(dir.entries(), Vec::<String>::new());
}

#[test]
fn progress_reaches_total() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = shifting_circle();
    let dir = OutDir::new("progress");
    let mut seen = Vec::new();
    let o = VideoOptions {
        block_size: 0,
        ..opts(&tl)
    };
    render_video(&tl, gpu, o, &dir.file("out.mp4"), |p| seen.push(p)).unwrap();
    let n = tl.frame_count();
    let want: Vec<Progress> = (1..=n).map(|done| Progress { done, total: n }).collect();
    assert_eq!(seen, want);
    let last = seen.last().unwrap();
    assert_eq!((last.done, last.total), (n, n));
}

/// Pids of this process's children whose command name is `ffmpeg`, zombies
/// included.
#[cfg(target_os = "linux")]
fn ffmpeg_children() -> Vec<u32> {
    let me = std::process::id().to_string();
    let mut out = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        // "pid (comm) state ppid ...": comm may contain spaces, so split at
        // the last ')'.
        let Some((head, rest)) = stat.rsplit_once(')') else {
            continue;
        };
        let comm = head.split_once('(').map(|(_, c)| c).unwrap_or("");
        let ppid = rest.split_whitespace().nth(1).unwrap_or("");
        if ppid == me && comm == "ffmpeg" {
            out.push(pid);
        }
    }
    out
}

/// Without `/proc` there is no portable way to list children; the check is
/// skipped.
#[cfg(not(target_os = "linux"))]
fn ffmpeg_children() -> Vec<u32> {
    Vec::new()
}

/// `total` frames at 10 fps, all of them different, with two trackers that read
/// each other only from frame `bad` on: the ones before evaluate, and that one is a
/// cycle.
fn cycle_at_frame(bad: usize, total: usize) -> Timeline {
    let from = (bad as f32 - 0.5) / 10.0;
    let tl = scene10(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 1.0));
        sc.always(c, |c, cx| {
            c.shift(RIGHT * cx.t());
        });
        let a = sc.add(ValueTracker::new(1.0));
        let b = sc.add(ValueTracker::new(2.0));
        sc.name(a, "a");
        sc.name(b, "b");
        sc.always(a, move |v, cx| {
            if cx.t() > from {
                v.value = cx.value(b);
            }
        });
        sc.always(b, move |v, cx| {
            if cx.t() > from {
                v.value = cx.value(a);
            }
        });
        sc.wait(total as f32 / 10.0);
    });
    assert_eq!(tl.frame_count(), total);
    assert!(bad == 0 || tl.frame_at(tl.frame_time(bad - 1)).is_ok());
    assert!(tl.frame_at(tl.frame_time(bad)).is_err());
    tl
}

#[test]
fn eval_error_mid_stream_stops_ffmpeg() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = cycle_at_frame(3, 5);
    let dir = OutDir::new("eval-error");
    let mut written = 0;
    let o = VideoOptions {
        block_size: 2,
        ..opts(&tl)
    };
    let e = render_video(&tl, gpu, o, &dir.file("out.mp4"), |p| written = p.done).unwrap_err();
    match &e {
        RenderError::Eval { time, source } => {
            assert_eq!(*time, tl.frame_time(3));
            assert!(matches!(source, EvalError::Cycle { .. }), "{source:?}");
        }
        other => panic!("expected Eval, got {other:?}"),
    }
    assert_eq!(written, 3, "frames before the failing one are written");
    assert_eq!(ffmpeg_children(), Vec::<u32>::new(), "ffmpeg left behind");
    assert_eq!(
        dir.entries(),
        Vec::<String>::new(),
        "partial output left behind"
    );
}

#[test]
fn failed_render_keeps_existing_output() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = cycle_at_frame(3, 5);
    let dir = OutDir::new("keeps-existing");
    let out = dir.file("out.mp4");
    std::fs::write(&out, b"last good video").unwrap();
    let e = run(&tl, gpu, opts(&tl), &out).unwrap_err();
    assert!(matches!(e, RenderError::Eval { .. }), "{e:?}");
    assert_eq!(std::fs::read(&out).unwrap(), b"last good video");
    assert_eq!(dir.entries(), ["out.mp4"], "temp file left behind");
    assert_eq!(ffmpeg_children(), Vec::<u32>::new(), "ffmpeg left behind");
}

/// How many frames the scenes below have, and which one fails.
const TOTAL: usize = 40;
const BAD: [usize; 3] = [0, TOTAL / 2, TOTAL - 1];

/// Exports `tl` over a previous video, and checks that when it fails that one is
/// still there, with nothing else, and ffmpeg is gone. Returns the panic or the
/// error, and how many frames were written.
fn fail(
    tl: &Timeline,
    gpu: &GpuContext,
    mut progress: impl FnMut(Progress),
) -> (std::thread::Result<RenderError>, usize) {
    let dir = OutDir::new("fail");
    let out = dir.file("out.mp4");
    std::fs::write(&out, b"last good video").unwrap();
    let mut written = 0;
    let o = VideoOptions {
        block_size: 4,
        ..opts(tl)
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        render_video(tl, gpu, o, &out, |p| {
            written = p.done;
            progress(p);
        })
        .expect_err("it fails")
    }));
    assert_eq!(ffmpeg_children(), Vec::<u32>::new(), "ffmpeg left behind");
    assert_eq!(std::fs::read(&out).unwrap(), b"last good video");
    assert_eq!(dir.entries(), ["out.mp4"], "temp file left behind");
    (result, written)
}

#[test]
fn eval_error_in_any_frame() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    for bad in BAD {
        let tl = cycle_at_frame(bad, TOTAL);
        let (result, written) = fail(&tl, gpu, |_| {});
        let e = result.expect("no panic");
        let is_bad = |time| time == tl.frame_time(bad);
        assert!(
            matches!(e, RenderError::Eval { time, .. } if is_bad(time)),
            "{e:?}"
        );
        assert_eq!(written, bad);
    }
}

#[test]
fn panic_in_the_scene_in_any_frame() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    for bad in BAD {
        // it does not panic while the scene is made
        let is_made = Arc::new(OnceLock::new());
        let made = is_made.clone();
        let tl = scene10(|sc| {
            let c = sc.add(Circle::new(1.0).fill(BLUE, 1.0));
            sc.always(c, move |c, cx| {
                c.shift(RIGHT * cx.t());
                let k = (cx.t() * 10.0).round() as usize;
                if k >= bad && made.get().is_some() {
                    // Unwinds like a panic without printing a panic message.
                    resume_unwind(Box::new(k));
                }
            });
            sc.wait(TOTAL as f32 / 10.0);
        });
        is_made.set(()).unwrap();
        let (result, written) = fail(&tl, gpu, |_| {});
        let payload = result.expect_err("it panics");
        assert_eq!(payload.downcast_ref(), Some(&bad));
        assert_eq!(written, bad);
    }
}

#[test]
fn panic_in_progress_in_any_frame() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = scene10(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 1.0));
        sc.play(c.anim().shift(RIGHT * 3.0).duration(4.0));
    });
    assert_eq!(tl.frame_count(), TOTAL);
    for bad in BAD {
        let (result, written) = fail(&tl, gpu, |p| {
            if p.done == bad + 1 {
                resume_unwind(Box::new(bad));
            }
        });
        let payload = result.expect_err("it panics");
        assert_eq!(payload.downcast_ref(), Some(&bad));
        assert_eq!(written, bad + 1);
    }
}

/// ffmpeg is killed after a frame was written.
#[cfg(target_os = "linux")]
#[test]
fn ffmpeg_dies_in_any_frame() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = scene10(|sc| {
        let c = sc.add(Circle::new(1.0).fill(BLUE, 1.0));
        sc.play(c.anim().shift(RIGHT * 3.0).duration(4.0));
    });
    for bad in BAD {
        let (result, written) = fail(&tl, gpu, |p| {
            if p.done == bad + 1 {
                let children = ffmpeg_children();
                assert_eq!(children.len(), 1);
                let mut kill = Command::new("kill");
                let kill = kill.arg("-9").arg(children[0].to_string());
                assert!(kill.status().unwrap().success());
            }
        });
        let e = result.expect("no panic");
        assert!(
            matches!(e, RenderError::Ffmpeg { status: None, .. }),
            "{e:?}"
        );
        // a frame is larger than what fits in the pipe
        assert_eq!(written, bad + 1);
    }
}

#[test]
fn progress_is_in_order_on_the_callers_thread() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = shifting_circle();
    let dir = OutDir::new("progress-thread");
    // it cannot be sent to another thread
    let seen = Rc::new(Cell::new(0));
    let (counter, caller) = (seen.clone(), std::thread::current().id());
    render_video(&tl, gpu, opts(&tl), &dir.file("out.mp4"), move |p| {
        assert_eq!(std::thread::current().id(), caller);
        assert_eq!(p.done, counter.get() + 1);
        counter.set(p.done);
    })
    .unwrap();
    assert_eq!(seen.get(), tl.frame_count());
}

#[test]
fn panic_in_progress_stops_ffmpeg() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = shifting_circle();
    let dir = OutDir::new("panic");
    let out = dir.file("out.mp4");
    let result = catch_unwind(AssertUnwindSafe(|| {
        render_video(&tl, gpu, opts(&tl), &out, |p| {
            if p.done == 2 {
                // Unwinds like a panic without printing a panic message.
                resume_unwind(Box::new("progress callback failed"));
            }
        })
    }));
    assert!(result.is_err(), "the panic did not propagate");
    assert_eq!(ffmpeg_children(), Vec::<u32>::new(), "ffmpeg left behind");
    assert!(
        !out.exists(),
        "a truncated video was left at the output path"
    );
    assert_eq!(dir.entries(), Vec::<String>::new(), "temp file left behind");
}

#[test]
fn video_is_tagged_bt709() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    if !ffprobe_ready() {
        return;
    }
    let tl = shifting_circle();
    let dir = OutDir::new("tags");
    let out = dir.file("out.mp4");
    run(&tl, gpu, opts(&tl), &out).unwrap();
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=pix_fmt,color_space,color_primaries,color_transfer,color_range",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(probe.status.success(), "ffprobe failed: {probe:?}");
    let text = String::from_utf8_lossy(&probe.stdout);
    println!("video_is_tagged_bt709:\n{}", text.trim());
    let mut tags: Vec<&str> = text.lines().map(str::trim).collect();
    tags.sort();
    assert_eq!(
        tags,
        [
            "color_primaries=bt709",
            "color_range=tv",
            "color_space=bt709",
            "color_transfer=bt709",
            "pix_fmt=yuv420p",
        ]
    );
}

/// A flat color must survive encoding and BT.709 decoding. The color has
/// a lot of blue and little red, where the BT.601 and BT.709 matrices
/// disagree most: encoded with BT.601 and shown as BT.709 it decodes 11
/// levels off in red.
#[test]
fn flat_color_round_trips_through_bt709() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let mut sc = Scene::new(SceneConfig {
        fps: 10,
        width: 320,
        height: 180,
        background: Color(88.0 / 255.0, 196.0 / 255.0, 1.0, 1.0),
        ..SceneConfig::default()
    });
    sc.wait(0.1);
    let tl = sc.finish();
    let dir = OutDir::new("flat-color");
    let out = dir.file("out.mp4");
    run(&tl, gpu, opts(&tl), &out).unwrap();
    let want = Renderer::new(gpu, opts(&tl).render)
        .unwrap()
        .render(&tl.frame_at(0.0).unwrap())
        .unwrap();
    let want = pixel(&want.rgba, 160, 90);
    assert_eq!(want, [88, 196, 255, 255]);
    let got = pixel(&decode_frame(&out, 0), 160, 90);
    let d = rgb_diff(got, want);
    println!("flat_color_round_trips_through_bt709: want {want:?}, got {got:?}, diff {d}");
    // Measured: 1 with BT.709 conversion, 11 with swscale's default BT.601.
    // Limited-range 8-bit YUV and the round trip through it cost a level
    // or two on a flat color.
    assert!(d <= 3, "want {want:?}, got {got:?}");
}

/// The video has no alpha channel: a half-transparent fill on a transparent
/// background must come out as that fill composited over black, not as the
/// fill at full strength.
#[test]
fn transparent_background_is_composited_over_black() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let mut sc = Scene::new(SceneConfig {
        fps: 10,
        width: 320,
        height: 180,
        background: Color(0.0, 0.0, 0.0, 0.0),
        ..SceneConfig::default()
    });
    let mut sq = Square::new(4.0).build();
    sq.stroke.width = 0.0;
    sq.fill.paint = Color(1.0, 0.0, 0.0, 1.0).into();
    sq.fill.opacity = 0.5;
    sc.add(sq);
    sc.wait(0.1);
    let tl = sc.finish();
    let dir = OutDir::new("over-black");
    let out = dir.file("out.mp4");
    run(&tl, gpu, opts(&tl), &out).unwrap();
    let red = (linear_to_srgb(0.5 * srgb_to_linear(1.0)) * 255.0).round() as u8;
    let want = [red, 0, 0, 255];
    let got = pixel(&decode_frame(&out, 0), 160, 90);
    let d = rgb_diff(got, want);
    println!(
        "transparent_background_is_composited_over_black: want {want:?}, got {got:?}, diff {d}"
    );
    // Measured: 0 here, and 67 (full red) when frames were piped with
    // straight alpha. 3 levels leave room for YUV rounding, as above.
    assert!(d <= 3, "want {want:?}, got {got:?}");
}

/// The frames of the video at `path` as RGBA, with its transparency.
fn decode_rgba(path: &Path) -> Vec<Vec<u8>> {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error"]);
    if path.extension().is_some_and(|e| e == "webm") {
        // the decoder of ffmpeg itself leaves the alpha out
        command.args(["-c:v", "libvpx-vp9"]);
    }
    let decoded = command
        .arg("-i")
        .arg(path)
        .args(["-vf", "scale=in_color_matrix=bt709:in_range=tv"])
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .output()
        .unwrap();
    assert!(decoded.status.success(), "decode failed: {decoded:?}");
    let frames = decoded.stdout.chunks(320 * 180 * 4);
    frames.map(<[u8]>::to_vec).collect()
}

/// A solid square that goes from the left to the right for `seconds`, above two that stay: one
/// that is seen a quarter and one that is seen three quarters. There is no background.
fn over_nothing(fps: u32, seconds: f32) -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        fps,
        width: 320,
        height: 180,
        background: Color(0.0, 0.0, 0.0, 0.0),
        ..SceneConfig::default()
    });
    let square = |at: Vec3, opacity| {
        let square = Square(2.0).fill(Color(0.2, 0.4, 0.8, 1.0), opacity);
        square.stroke(WHITE, 0.0).shift(at)
    };
    let moves = sc.add(square(LEFT * 5.0 + UP * 2.0, 1.0));
    sc.add(square(LEFT * 3.0 + DOWN * 2.0, 0.25));
    sc.add(square(RIGHT * 3.0 + DOWN * 2.0, 0.75));
    let shift = moves.anim().shift(RIGHT * 10.0);
    sc.play(shift.duration(seconds).rate(linear));
    sc.finish()
}

/// Pixels of [`over_nothing`]: where the solid square starts and where it ends, the other two,
/// and where there is nothing.
const PLACES: [(usize, usize); 5] = [(48, 45), (272, 45), (93, 135), (227, 135), (160, 135)];

#[test]
fn transparency_is_kept() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = over_nothing(10, 1.0);
    let dir = OutDir::new("alpha");
    let mut renderer = Renderer::new(gpu, opts(&tl).render).unwrap();
    for (name, encoder) in [("a.mov", "prores_ks"), ("a.webm", "libvpx-vp9")] {
        if !ffmpeg::has(encoder) {
            continue;
        }
        let o = VideoOptions {
            alpha: true,
            ..opts(&tl)
        };
        let out = dir.file(name);
        run(&tl, gpu, o, &out).unwrap();
        let frames = decode_rgba(&out);
        assert_eq!(frames.len(), 10, "{name}");
        for (k, frame) in frames.iter().enumerate() {
            let want = renderer.render(&tl.frame_at(tl.frame_time(k)).unwrap());
            let want = want.unwrap().rgba;
            for (x, y) in PLACES {
                let (got, want) = (pixel(frame, x, y), pixel(&want, x, y));
                let case = format!("{name}, frame {k}, {x},{y}: {got:?}, {want:?}");
                assert!(got[3].abs_diff(want[3]) <= 3, "{case}");
                // the color of what is hardly seen has less precision
                let off = if want[3] == 0 { 255 } else { 4 };
                assert!(rgb_diff(got, want) <= off, "{case}");
            }
        }
    }
    assert!(dir.entries().iter().all(|name| !name.starts_with('.')));
}

#[test]
fn gif_is_transparent_and_leaves_no_trail() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    // the time of a frame at 60 fps does not fit in a GIF
    for (fps, count) in [(10, 10), (25, 25), (60, 50)] {
        let tl = over_nothing(fps, 1.0);
        let dir = OutDir::new(&format!("gif-{fps}"));
        let out = dir.file("a.gif");
        let o = VideoOptions {
            alpha: true,
            ..opts(&tl)
        };
        let mut done = 0;
        render_video(&tl, gpu, o, &out, |p| done = p.done).unwrap();
        assert_eq!(done, tl.frame_count());
        assert_eq!(dir.entries(), ["a.gif"]);
        let frames = decode_rgba(&out);
        assert_eq!(frames.len(), count, "{fps}");
        let blue = [51, 102, 204, 255];
        for (k, frame) in frames.iter().enumerate() {
            let [start, end, quarter, most, nothing] = PLACES.map(|(x, y)| pixel(frame, x, y));
            // one that is seen three quarters is solid, and one of a quarter is not there
            for (seen, px) in [
                (k == 0, start),
                (k == count - 1, end),
                (false, quarter),
                (true, most),
                (false, nothing),
            ] {
                let case = format!("{fps} fps, frame {k}: {px:?}");
                if seen {
                    assert!(rgb_diff(px, blue) <= 3 && px[3] == 255, "{case}");
                } else if k == 0 || k == count - 1 {
                    assert_eq!(px[3], 0, "{case}");
                }
            }
        }
    }
}

/// Without `alpha` it is over black, as any other video, and its sides can be odd.
#[test]
fn gif_over_black() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = over_nothing(10, 0.3);
    let dir = OutDir::new("gif-black");
    let out = dir.file("a.gif");
    run(&tl, gpu, opts(&tl), &out).unwrap();
    let frames = decode_rgba(&out);
    let quarter = |c: f32| (linear_to_srgb(0.25 * srgb_to_linear(c)) * 255.0).round() as u8;
    let want = [quarter(0.2), quarter(0.4), quarter(0.8), 255];
    for frame in &frames {
        assert_eq!(pixel(frame, 160, 135), [0, 0, 0, 255]);
        let got = pixel(frame, 93, 135);
        assert!(rgb_diff(got, want) <= 3 && got[3] == 255, "{got:?}");
    }

    let mut odd = opts(&tl);
    (odd.render.width, odd.render.height) = (161, 91);
    run(&tl, gpu, odd, &dir.file("odd.gif")).unwrap();
    let webm = run(&tl, gpu, odd, &dir.file("odd.webm")).unwrap_err();
    assert!(matches!(webm, RenderError::OddVideoSize { .. }));
}

/// The files that a GIF is made from do not stay if it fails.
#[test]
fn failed_gif_leaves_nothing() {
    let Some(gpu) = common::gpu() else { return };
    let Some(_g) = ffmpeg_ready() else { return };
    let tl = over_nothing(10, 1.0);
    let dir = OutDir::new("gif-fails");
    let out = dir.file("a.gif");
    let failed = catch_unwind(AssertUnwindSafe(|| {
        render_video(&tl, gpu, opts(&tl), &out, |p| assert!(p.done < 5))
    }));
    assert!(failed.is_err());
    assert_eq!(dir.entries(), Vec::<String>::new());
    assert!(ffmpeg_children().is_empty());
}

#[test]
fn an_mp4_has_no_transparency() {
    let Some(gpu) = common::gpu() else { return };
    let tl = over_nothing(10, 1.0);
    let dir = OutDir::new("no-alpha");
    let o = VideoOptions {
        alpha: true,
        ..opts(&tl)
    };
    let e = run(&tl, gpu, o, &dir.file("new/a.mp4")).unwrap_err();
    assert!(matches!(e, RenderError::NoAlpha { .. }), "{e}");
    assert!(e.to_string().contains(".webm"), "{e}");
    assert_eq!(dir.entries(), Vec::<String>::new());
}

/// A note on the left side, as long as it is told.
struct Note(f64);

impl fernim_core::sound::Audible for Note {
    fn duration(&self) -> f64 {
        self.0
    }

    fn add_to(&self, first: u64, out: &mut [[f32; 2]]) {
        for (i, pair) in out.iter_mut().enumerate() {
            let t = (first + i as u64) as f32 / 48_000.0;
            if f64::from(t) < self.0 {
                pair[0] += 0.4 * (TAU * 500.0 * t).sin();
            }
        }
    }
}

/// The samples of the video at `path`, or `None` if it has no sound.
fn decode_sound(path: &Path) -> Option<Vec<[f32; 2]>> {
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a"])
        .args(["-show_entries", "stream=codec_name", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    if probe.stdout.is_empty() {
        return None;
    }
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-f", "f32le", "-ar", "48000", "-ac", "2", "-"])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    let numbers = decoded.stdout.as_chunks::<4>().0.iter();
    let numbers: Vec<f32> = numbers.map(|b| f32::from_le_bytes(*b)).collect();
    Some(numbers.as_chunks::<2>().0.to_vec())
}

#[test]
fn what_is_heard_is_in_the_video_at_its_time() {
    let (Some(gpu), Some(_lock)) = (common::gpu(), ffmpeg_ready()) else {
        return;
    };
    if !ffprobe_ready() {
        return;
    }
    let dir = OutDir::new("sound");
    let record = |has_sound: bool| {
        scene10(|sc| {
            sc.add(Circle::new(1.0));
            sc.wait(0.7);
            if has_sound {
                sc.add_audible(Arc::new(Note(5.0))); // longer than what is left
            }
            sc.wait(0.8);
        })
    };
    let (loud, silent) = (record(true), record(false));
    for name in ["a.mp4", "a.webm", "a.mov"] {
        let path = dir.file(name);
        run(&loud, gpu, opts(&loud), &path).unwrap();
        let sound = decode_sound(&path).unwrap();
        let seconds = sound.len() as f32 / 48_000.0;
        assert!((seconds - 1.5).abs() < 0.05, "{name}: {seconds}");
        let loudest = |from: f32, to: f32, side: usize| {
            let part = (from * 48_000.0) as usize..(to * 48_000.0) as usize;
            let part = sound[part].iter().map(|pair| pair[side].abs());
            part.fold(0.0, f32::max)
        };
        assert!(loudest(0.0, 0.65, 0) < 0.01, "{name}");
        assert!((loudest(0.75, 1.4, 0) - 0.4).abs() < 0.05, "{name}");
        assert!(loudest(0.0, 1.4, 1) < 0.05, "{name}");
    }
    let gif = dir.file("a.gif");
    run(&loud, gpu, opts(&loud), &gif).unwrap();
    assert!(decode_sound(&gif).is_none());
    let path = dir.file("silent.mp4");
    run(&silent, gpu, opts(&silent), &path).unwrap();
    assert!(decode_sound(&path).is_none());
    // nor is the file with the samples left
    let all = ["a.gif", "a.mov", "a.mp4", "a.webm", "silent.mp4"];
    assert_eq!(dir.entries(), all);
}
