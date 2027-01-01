//! CLI behaviour through `run_with_args`. No `#[scene]` here, so the file
//! also compiles with `--no-default-features`.

use fernim::prelude::*;
use fernim::registry::build_timeline;
use fernim::{RunError, run_with_args};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

fn a(sc: &mut Scene) {
    sc.add(Square::new(2.0).fill(RED, 1.0));
}
fn b(sc: &mut Scene) {
    sc.add(Circle::new(1.0).fill(BLUE, 1.0));
}
fn one_second(sc: &mut Scene) {
    sc.wait(1.0);
}

static SEEN: Mutex<(u32, u32, u32)> = Mutex::new((0, 0, 0));
static FPS_CALLS: AtomicU32 = AtomicU32::new(0);

/// Records the config it was given, to prove the flags reach `build`.
fn probe(sc: &mut Scene) {
    let c = sc.config();
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = (c.fps, c.width, c.height);
    FPS_CALLS.fetch_add(1, Ordering::SeqCst);
    sc.wait(0.5);
}

/// An empty directory under the temp dir, named after the test and this
/// process, removed with its contents when dropped.
struct OutDir(PathBuf);

impl OutDir {
    fn new(test: &str) -> OutDir {
        let d = std::env::temp_dir().join(format!("fernim-cli-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        OutDir(d)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for OutDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every test that touches the GPU holds this: several devices created and
/// dropped at once in one process have crashed the Vulkan loader before
/// (see `fernim-render/tests/common`).
static GPU_LOCK: Mutex<()> = Mutex::new(());

/// The GPU lock, or `None` (after printing the skip line) when no adapter
/// exists.
fn gpu_guard() -> Option<MutexGuard<'static, ()>> {
    let guard = GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static OK: OnceLock<bool> = OnceLock::new();
    let ok = *OK.get_or_init(|| match fernim::render::GpuContext::new() {
        Ok(_) => true,
        Err(fernim::render::RenderError::NoAdapter) => false,
        Err(e) => panic!("GPU setup failed: {e}"),
    });
    if !ok {
        println!("skipping: no GPU adapter");
        return None;
    }
    Some(guard)
}

#[test]
fn list_prints_ok() {
    assert!(run_with_args(scenes![a, b], ["fernim", "--list"]).is_ok());
}

#[test]
fn ambiguous_scene_lists_names() {
    let err = run_with_args(scenes![a, b], ["fernim"]).unwrap_err();
    match &err {
        RunError::AmbiguousScene { available } => assert_eq!(available, &["a", "b"]),
        other => panic!("unexpected {other:?}"),
    }
    assert!(err.to_string().contains("\n  a\n  b"), "{err}");
}

#[test]
fn unknown_scene_lists_names() {
    let err = run_with_args(scenes![a, b], ["fernim", "zzz"]).unwrap_err();
    match &err {
        RunError::UnknownScene { name, available } => {
            assert_eq!(name, "zzz");
            assert_eq!(available, &["a", "b"]);
        }
        other => panic!("unexpected {other:?}"),
    }
    let text = err.to_string();
    assert!(
        text.contains("zzz") && text.ends_with("\n  a\n  b"),
        "{text}"
    );
}

#[test]
fn no_scenes_is_error() {
    let err = run_with_args(&[], ["fernim"]).unwrap_err();
    assert!(matches!(err, RunError::NoScenes), "{err:?}");
}

#[test]
fn duplicate_scene_names_are_error() {
    let defs = &[
        SceneDef {
            name: "a",
            build: a,
        },
        SceneDef {
            name: "a",
            build: b,
        },
    ];
    let err = run_with_args(defs, ["fernim", "a"]).unwrap_err();
    assert!(
        matches!(&err, RunError::DuplicateScene(n) if n == "a"),
        "{err:?}"
    );
}

#[test]
fn bad_quality_is_args_error() {
    let err = run_with_args(scenes![a], ["fernim", "-q", "potato"]).unwrap_err();
    assert!(matches!(err, RunError::Args(_)), "{err:?}");
}

/// What clap says is wrong in the arguments, which go after `fernim a`.
fn args_error(args: &[&str]) -> clap::error::ErrorKind {
    let args = ["fernim", "a"].iter().chain(args);
    match run_with_args(scenes![a, b], args) {
        Err(RunError::Args(e)) => e.kind(),
        other => panic!("unexpected {other:?}"),
    }
}

#[cfg(feature = "player")]
#[test]
fn preview_writes_no_file() {
    use clap::error::ErrorKind::ArgumentConflict;
    assert_eq!(args_error(&["-p", "-o", "x.mp4"]), ArgumentConflict);
    assert_eq!(args_error(&["--preview", "-s"]), ArgumentConflict);
}

#[cfg(feature = "player")]
#[test]
fn at_needs_a_preview() {
    use clap::error::ErrorKind::MissingRequiredArgument;
    assert_eq!(args_error(&["--at", "1"]), MissingRequiredArgument);
}

#[cfg(feature = "player")]
#[test]
fn at_is_a_time() {
    use clap::error::ErrorKind::ValueValidation;
    for time in ["-1", "-0.5", "nan", "inf", "-inf", "1e99", "soon"] {
        assert_eq!(args_error(&["-p", "--at", time]), ValueValidation, "{time}");
    }
}

/// It fails before there is a window.
#[cfg(feature = "player")]
#[test]
fn preview_of_nothing_is_an_error() {
    use fernim::player::PlayerError;
    use std::error::Error;
    let error = run_with_args(scenes![a], ["fernim", "-p", "--at", "2"]).unwrap_err();
    assert!(
        matches!(&error, RunError::Preview(PlayerError::EmptyTimeline)),
        "{error:?}"
    );
    let cause = error.source().unwrap().to_string();
    assert_eq!(
        cause,
        fernim::render::RenderError::EmptyTimeline.to_string()
    );
}

#[cfg(feature = "player")]
#[test]
fn watch_needs_a_preview() {
    use clap::error::ErrorKind::MissingRequiredArgument;
    assert_eq!(args_error(&["--watch"]), MissingRequiredArgument);
    #[cfg(feature = "slides")]
    assert_eq!(
        args_error(&["--present", "--features", "a"]),
        MissingRequiredArgument
    );
    assert_eq!(
        args_error(&["-p", "--features", "a"]),
        MissingRequiredArgument
    );
}

#[cfg(all(not(unix), feature = "player"))]
#[test]
fn watch_needs_unix() {
    use fernim::WatchError;
    let error = run_with_args(scenes![a], ["fernim", "-p", "--watch"]).unwrap_err();
    assert!(
        matches!(&error, RunError::Watch(WatchError::UnsupportedSystem)),
        "{error:?}"
    );
}

/// This program is not where cargo leaves the ones that it runs.
#[cfg(all(unix, feature = "player"))]
#[test]
fn watch_needs_cargo_run() {
    use fernim::WatchError;
    for window in ["-p", "--present"] {
        if window == "--present" && cfg!(not(feature = "slides")) {
            continue;
        }
        let error = run_with_args(scenes![a], ["fernim", window, "--watch"]).unwrap_err();
        assert!(
            matches!(&error, RunError::Watch(WatchError::NotCargoRun)),
            "{error:?}"
        );
    }
}

#[cfg(not(feature = "player"))]
#[test]
fn there_is_no_preview_without_the_player() {
    use clap::error::ErrorKind::UnknownArgument;
    assert_eq!(args_error(&["-p"]), UnknownArgument);
    assert_eq!(args_error(&["--at", "1"]), UnknownArgument);
    assert_eq!(args_error(&["--watch"]), UnknownArgument);
}

#[cfg(feature = "slides")]
#[test]
fn presenting_writes_no_file() {
    use clap::error::ErrorKind::{ArgumentConflict, MissingRequiredArgument, ValueValidation};
    for other in [
        &["-p"][..],
        &["-s"],
        &["-o", "a.mp4"],
        &["--format", "gif"],
        &["-t"],
    ] {
        let args: Vec<&str> = ["--present"].iter().chain(other).copied().collect();
        assert_eq!(args_error(&args), ArgumentConflict, "{other:?}");
    }
    for option in ["--slide", "--screen"] {
        assert_eq!(args_error(&[option, "2"]), MissingRequiredArgument);
        assert_eq!(args_error(&["-p", option, "2"]), ArgumentConflict);
        let zero = args_error(&["--present", option, "0"]);
        assert_eq!(zero, ValueValidation);
    }
}

#[cfg(not(feature = "slides"))]
#[test]
fn there_is_no_presentation_without_the_slides() {
    use clap::error::ErrorKind::UnknownArgument;
    assert_eq!(args_error(&["--present"]), UnknownArgument);
}

#[test]
fn single_scene_needs_no_name() {
    // Fails later (unwritable output) but never with AmbiguousScene.
    let _gpu = GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = OutDir::new("single-scene");
    let out = dir.file("single-dir");
    std::fs::create_dir_all(&out).unwrap();
    let r = run_with_args(
        scenes![a],
        ["fernim", "-s", "-q", "preview", "-o", out.to_str().unwrap()],
    );
    assert!(!matches!(
        r,
        Err(RunError::AmbiguousScene { .. } | RunError::NoScenes)
    ));
}

#[test]
fn save_last_frame_writes_png() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("save-last-frame");
    let path = dir.file("x.png");
    run_with_args(
        scenes![a, b],
        [
            "fernim",
            "a",
            "-s",
            "-q",
            "preview",
            "-o",
            path.to_str().unwrap(),
        ],
    )
    .unwrap();
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
            .read_info()
            .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!((info.width, info.height), (854, 480));
    let ch = info.color_type.samples();
    let i = ((240 * info.width + 427) as usize) * ch;
    let (r, g, bl) = (buf[i], buf[i + 1], buf[i + 2]);
    assert!(
        r > 200 && g < 100 && bl < 100,
        "center = {:?}",
        &buf[i..i + ch]
    );
}

#[test]
fn render_error_names_the_output_path() {
    let Some(_gpu) = gpu_guard() else { return };
    // A video needs a non-empty timeline; scene `a` has duration 0.
    let dir = OutDir::new("render-error");
    let path = dir.file("empty.mp4");
    let err = run_with_args(
        scenes![a],
        ["fernim", "-q", "preview", "-o", path.to_str().unwrap()],
    )
    .unwrap_err();
    let text = err.to_string();
    assert!(text.contains(path.to_str().unwrap()), "{text}");
}

#[test]
fn fps_flag_changes_recording() {
    let def = SceneDef {
        name: "one_second",
        build: one_second,
    };
    let at10 = SceneConfig {
        fps: 10,
        ..SceneConfig::default()
    };
    assert_eq!(build_timeline(&def, at10).frame_count(), 10);
    assert_eq!(
        build_timeline(&def, SceneConfig::default()).frame_count(),
        60
    );
}

#[test]
fn flags_reach_build_before_it_runs() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("flags");
    let path = dir.file("probe.png");
    let out = path.to_str().unwrap();
    run_with_args(
        scenes![probe],
        ["fernim", "--fps", "10", "-q", "hd", "-s", "-o", out],
    )
    .unwrap();
    assert_eq!(*SEEN.lock().unwrap(), (10, 1280, 720));
    run_with_args(scenes![probe], ["fernim", "-q", "preview", "-s", "-o", out]).unwrap();
    assert_eq!(*SEEN.lock().unwrap(), (60, 854, 480));
    assert!(FPS_CALLS.load(Ordering::SeqCst) >= 2);
}

#[test]
fn unsupported_msaa_is_render_error() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("msaa");
    let path = dir.file("msaa.png");
    let err = run_with_args(
        scenes![a],
        [
            "fernim",
            "-s",
            "-q",
            "preview",
            "--msaa",
            "3",
            "-o",
            path.to_str().unwrap(),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(
            &err,
            RunError::Render {
                source: fernim::render::RenderError::UnsupportedMsaa { requested: 3, .. },
                ..
            }
        ),
        "{err:?}"
    );
}

/// Where [`command_line`] finds its arguments, one per line.
const ARGS: &str = "FERNIM_CLI_TEST_ARGS";

/// Not a test of its own: the command line that [`run_apart`] runs in another process.
#[test]
fn command_line() {
    let Ok(args) = std::env::var(ARGS) else {
        return;
    };
    if let Err(e) = run_with_args(scenes![one_second], args.lines()) {
        eprintln!("error: {e}");
    }
}

/// What the command line says that it wrote, in another process that works in `dir`, with
/// `FERNIM_OUTPUT_DIR` if there is a `variable`.
fn wrote(dir: &OutDir, args: &[&str], variable: Option<&str>) -> String {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["command_line", "--exact", "--nocapture"])
        .env(ARGS, args.join("\n"))
        .env_remove("FERNIM_OUTPUT_DIR")
        .current_dir(&dir.0)
        .stdin(Stdio::null());
    if let Some(variable) = variable {
        cmd.env("FERNIM_OUTPUT_DIR", variable);
    }
    let output = cmd.output().unwrap();
    let out = String::from_utf8(output.stdout.clone()).unwrap();
    let path = out.lines().find_map(|l| l.split_once("wrote "));
    let (_, path) = path.unwrap_or_else(|| panic!("{output:?}"));
    assert!(dir.file(path).is_file(), "{path}");
    path.replace('\\', "/")
}

#[test]
fn the_directory_can_be_changed() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("directory");
    let image = ["bin/demo", "-q", "preview", "-s"];
    let with = |more: &[&'static str]| [&image[..], more].concat();
    let file = |args: &[&str], variable| wrote(&dir, args, variable);
    assert_eq!(file(&image, None), "outputs/demo/one_second-480p.png");
    // an empty variable is as none
    assert_eq!(file(&image, Some("")), "outputs/demo/one_second-480p.png");
    assert_eq!(file(&image, Some("v")), "v/demo/one_second-480p.png");
    let to = with(&["--output-dir", "a/b"]);
    assert_eq!(file(&to, None), "a/b/demo/one_second-480p.png");
    assert_eq!(file(&to, Some("v")), "a/b/demo/one_second-480p.png");
    let exact = with(&["--output-dir", "a/b", "-o", "c.png"]);
    assert_eq!(file(&exact, Some("v")), "c.png");
    assert_eq!(
        args_error(&["--output-dir", ""]),
        clap::error::ErrorKind::InvalidValue
    );
}

/// Each kind of video has its extension, and a GIF fewer frames.
#[test]
fn kinds_of_video() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("kinds");
    let file = |args: &[&str]| {
        let args = [&["bin/demo", "-q", "preview"], args].concat();
        wrote(&dir, &args, None)
    };
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        println!("skipping: ffmpeg not found");
        return;
    }
    let gif = file(&["--format", "gif"]);
    assert_eq!(gif, "outputs/demo/one_second-480p25.gif");
    let gif = file(&["--format", "gif", "--fps", "10", "-t"]);
    assert_eq!(gif, "outputs/demo/one_second-480p10.gif");
    assert_eq!(file(&["-o", "a.GIF", "--fps", "5"]), "a.GIF");
    let video = file(&["-t", "--fps", "5"]);
    assert_eq!(video, "outputs/demo/one_second-480p5.mov");
}

/// Without background, the corner of the image is not there.
#[test]
fn transparent_image() {
    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("transparent");
    let path = dir.file("x.png");
    let out = path.to_str().unwrap();
    let corner = |more: &[&'static str]| {
        let args = [&["fernim", "-s", "-q", "preview", "-o", out], more].concat();
        run_with_args(scenes![a], args).unwrap();
        let file = std::io::BufReader::new(std::fs::File::open(&path).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut buf).unwrap();
        buf[3]
    };
    assert_eq!(corner(&[]), 255);
    assert_eq!(corner(&["-t"]), 0);
}

#[test]
fn an_mp4_cannot_be_transparent() {
    let _gpu = GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let args = ["fernim", "-t", "--format", "mp4", "-q", "preview"];
    let e = run_with_args(scenes![one_second], args).unwrap_err();
    assert!(matches!(e, RunError::Render { .. }), "{e:?}");
    for with in [&["-o", "a.gif"][..], &["-s"]] {
        assert_eq!(
            args_error(&[&["--format", "gif"], with].concat()),
            clap::error::ErrorKind::ArgumentConflict
        );
    }
}

/// Runs the command line over `one_second` in a process of its own, with stdout and stderr
/// in pipes. `path` replaces the `PATH` of that process.
fn run_apart(out: &Path, path: Option<&Path>) -> Output {
    let out = out.to_str().unwrap();
    let args = ["fernim", "--fps", "30", "-q", "preview", "-o", out];
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["command_line", "--exact", "--nocapture"])
        .env(ARGS, args.join("\n"))
        .stdin(Stdio::null());
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    cmd.output().unwrap()
}

/// The output of a video of 30 frames that went well, or `None` (after printing the skip
/// line) without a GPU or ffmpeg.
fn export(test: &str) -> Option<(PathBuf, Output)> {
    let _gpu = gpu_guard()?;
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        println!("skipping: ffmpeg not found");
        return None;
    }
    let dir = OutDir::new(test);
    let path = dir.file("clip.mp4");
    let output = run_apart(&path, None);
    assert!(path.is_file(), "{output:?}");
    Some((path, output))
}

#[test]
fn no_bar_if_stderr_is_not_a_terminal() {
    let Some((_, output)) = export("no-bar") else {
        return;
    };
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(!err.contains(['\r', '\x1b', '━', '%']), "{err:?}");
}

#[test]
fn last_line_has_frames_time_and_speed() {
    let Some((path, output)) = export("last-line") else {
        return;
    };
    let err = String::from_utf8(output.stderr).unwrap();
    let last = err.lines().last().unwrap();
    let words: Vec<&str> = last.split_whitespace().collect();
    let ["30", "frames", "in", time, unit @ .., speed, "fps"] = &words[..] else {
        panic!("{last}");
    };
    // `9.2 s ·`, or `1:05 ·` from a minute on.
    assert!(matches!(unit, ["s", "·"] | ["·"]), "{last}");
    assert!(time.starts_with(|c: char| c.is_ascii_digit()), "{last}");
    assert!(speed.parse::<f64>().unwrap() > 0.0, "{last}");

    // Scripts read this one.
    let out = String::from_utf8(output.stdout).unwrap();
    let wrote = format!("wrote {}", path.display());
    assert!(out.lines().any(|l| l.ends_with(&wrote)), "{out}");
}

/// An ffmpeg that stops after a few frames.
#[cfg(unix)]
#[test]
fn error_is_readable_below_the_bar() {
    use std::os::unix::fs::PermissionsExt;

    let Some(_gpu) = gpu_guard() else { return };
    let dir = OutDir::new("error-below");
    let ffmpeg = dir.file("ffmpeg");
    let script = "#!/bin/sh\nPATH=/usr/bin:/bin head -c 8000000 >/dev/null\nexit 1\n";
    std::fs::write(&ffmpeg, script).unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();

    let path = dir.file("clip.mp4");
    let output = run_apart(&path, Some(&dir.0));
    let err = String::from_utf8(output.stderr).unwrap();
    // Drivers may print warnings between these two.
    let error = format!("error: rendering {}", path.display());
    assert_eq!(err.lines().next(), Some("one_second  854x480 · 30 fps"));
    assert_eq!(err.lines().last(), Some(&*error), "{err:?}");
}
