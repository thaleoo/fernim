//! Command line: argument parsing, scene selection and rendering.

use crate::progress::{Bar, summary};
use crate::registry::{SceneDef, build_timeline, names};
#[cfg(all(unix, feature = "player"))]
use crate::watch::run as watch;
use clap::{Parser, ValueEnum};
use fernim_core::math::consts::TRANSPARENT;
use fernim_core::prelude::SceneConfig;
#[cfg(feature = "player")]
use fernim_player::{PlayerError, PreviewOptions, link};
use fernim_render::{GpuContext, RenderError, RenderOptions, VideoOptions};
#[cfg(feature = "slides")]
use fernim_slides::PresentOptions;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Why a run failed. [`run_scenes`](crate::run_scenes) prints it with its
/// chain of causes, as `error: rendering out.mp4: ...: <cause>`, and exits
/// with status 1.
///
/// `Display` describes only this level: [`Render`](RunError::Render) shows
/// the output path, and the [`RenderError`] behind it is its
/// [`source`](std::error::Error::source). [`Args`](RunError::Args) shows
/// clap's message as it is.
#[derive(Debug)]
#[non_exhaustive]
pub enum RunError {
    /// The list of scenes is empty.
    NoScenes,
    /// Several scenes exist and none was named.
    AmbiguousScene {
        /// Every scene name, sorted.
        available: Vec<String>,
    },
    /// The named scene does not exist.
    UnknownScene {
        /// What the user typed.
        name: String,
        /// Every scene name, sorted.
        available: Vec<String>,
    },
    /// Two scenes share this name.
    DuplicateScene(String),
    /// The command line is wrong, or it asked for `--help` or `--version`
    /// (see [`clap::Error::kind`]).
    Args(clap::Error),
    /// Rendering to `path` failed. `path` is the file the user asked for;
    /// `source` may mention a hidden temporary file next to it.
    Render {
        /// The output file.
        path: PathBuf,
        /// What went wrong.
        source: RenderError,
    },
    /// The window of `-p` could not open, or stopped. Only exists with the `player` feature
    /// (on by default).
    #[cfg(feature = "player")]
    Preview(PlayerError),
    /// The window of `--present` could not open, or stopped. Only exists with the `slides`
    /// feature (on by default).
    #[cfg(feature = "slides")]
    Present(PlayerError),
    /// `--watch` could not start. Only exists with the `player` feature (on by default).
    #[cfg(feature = "player")]
    Watch(WatchError),
}

fn list(names: &[String]) -> String {
    names.iter().map(|n| format!("\n  {n}")).collect()
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::NoScenes => f.write_str(
                "no scenes found: mark a function with #[scene], or call \
                 fernim::run_scenes(fernim::scenes![...])",
            ),
            RunError::AmbiguousScene { available } => write!(
                f,
                "several scenes exist, name one of them:{}",
                list(available)
            ),
            RunError::UnknownScene { name, available } => {
                write!(
                    f,
                    "no scene named `{name}`, available scenes:{}",
                    list(available)
                )
            }
            RunError::DuplicateScene(name) => {
                write!(
                    f,
                    "two scenes are named `{name}`; scene names must be unique"
                )
            }
            RunError::Args(e) => e.fmt(f),
            RunError::Render { path, .. } => write!(f, "rendering {}", path.display()),
            #[cfg(feature = "player")]
            RunError::Preview(_) => f.write_str("previewing the scene"),
            #[cfg(feature = "slides")]
            RunError::Present(_) => f.write_str("presenting the scene"),
            #[cfg(feature = "player")]
            RunError::Watch(_) => f.write_str("watching the code"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            // Display is clap's own message, so skip to what caused it.
            RunError::Args(e) => e.source(),
            RunError::Render { source, .. } => Some(source),
            #[cfg(feature = "player")]
            RunError::Preview(source) => Some(source),
            #[cfg(feature = "slides")]
            RunError::Present(source) => Some(source),
            #[cfg(feature = "player")]
            RunError::Watch(source) => Some(source),
            _ => None,
        }
    }
}

/// Why `--watch` could not start. Only exists with the `player` feature (on by default).
#[cfg(feature = "player")]
#[derive(Debug)]
#[non_exhaustive]
pub enum WatchError {
    /// This system does not let cargo replace a program that is running. Windows is one.
    UnsupportedSystem,
    /// It is not known how to build the program again: it was not started by `cargo run`, or
    /// its directory does not look like a target directory of cargo.
    NotCargoRun,
    /// A file could not be used.
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
}

#[cfg(feature = "player")]
impl fmt::Display for WatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WatchError::UnsupportedSystem => f.write_str(
                "--watch does not work on this system, where cargo cannot replace a program \
                 that is running",
            ),
            WatchError::NotCargoRun => f.write_str(
                "cannot tell how to build the program again: it has to be started with \
                 `cargo run`, from a directory called `target` or one that cargo has created",
            ),
            WatchError::Io { path, .. } => write!(f, "cannot use {}", path.display()),
        }
    }
}

#[cfg(feature = "player")]
impl std::error::Error for WatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WatchError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Output resolution presets.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum Quality {
    /// 854x480
    Preview,
    /// 1280x720
    Hd,
    /// 1920x1080
    Fhd,
    /// 3840x2160
    Uhd,
}

impl Quality {
    fn size(self) -> (u32, u32) {
        match self {
            Quality::Preview => (854, 480),
            Quality::Hd => (1280, 720),
            Quality::Fhd => (1920, 1080),
            Quality::Uhd => (3840, 2160),
        }
    }
}

/// Kinds of video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Format {
    /// H.264.
    Mp4,
    /// 25 frames per second unless --fps says another number, and at most 50.
    Gif,
    /// H.264, or ProRes 4444 with -t: for video editors.
    Mov,
    /// VP9, also with -t: for web pages.
    Webm,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Mp4 => "mp4",
            Format::Gif => "gif",
            Format::Mov => "mov",
            Format::Webm => "webm",
        }
    }
}

/// Frames per second of a GIF without `--fps`.
const GIF_FPS: u32 = 25;

#[cfg_attr(
    feature = "player",
    doc = "Render a scene to a video, or its last frame to a PNG, or show it in a window."
)]
#[cfg_attr(
    not(feature = "player"),
    doc = "Render a scene to a video, or its last frame to a PNG."
)]
#[derive(Parser, Debug)]
#[command(version)]
struct Cli {
    /// Scene to render; optional when there is only one.
    scene: Option<String>,
    /// Output resolution (default: the scene's, 1920x1080).
    #[arg(short, long, value_enum)]
    quality: Option<Quality>,
    /// Frames per second (default: 60, or 25 for a GIF).
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    fps: Option<u32>,
    /// Output file, whose extension says what it is, as with --format (default:
    /// <DIR>/<program>/<scene>-<quality>.mp4, or .png with -s).
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Kind of video (default: mp4, or mov with -t).
    #[arg(long, value_enum, conflicts_with_all = ["output", "save_last_frame"])]
    format: Option<Format>,
    /// Without background, in a .mov, .webm, .gif or .png.
    #[arg(short, long)]
    transparent: bool,
    /// Directory for the files without -o [env: FERNIM_OUTPUT_DIR] [default: outputs].
    #[arg(long, value_name = "DIR")]
    output_dir: Option<PathBuf>,
    /// Save only the last frame, as a PNG.
    #[arg(short, long)]
    save_last_frame: bool,
    /// Show the scene in a window and write no file.
    #[cfg(feature = "player")]
    #[arg(short, long, group = "window",
          conflicts_with_all = ["output", "save_last_frame", "format", "transparent"])]
    preview: bool,
    /// Where the preview starts, in seconds.
    #[cfg(feature = "player")]
    #[arg(long, value_name = "SECONDS", requires = "preview", value_parser = seconds,
          allow_negative_numbers = true, allow_hyphen_values = true)]
    at: Option<f32>,
    /// Build again when the code changes, and replace the window.
    #[cfg(feature = "player")]
    #[arg(long, requires = "window")]
    watch: bool,
    /// The features for those builds, if the program was built with other than the default
    /// ones.
    #[cfg(feature = "player")]
    #[arg(long, value_name = "LIST", requires = "watch")]
    features: Option<String>,
    /// Present the scene in a window, slide by slide, and write no file.
    #[cfg(feature = "slides")]
    #[arg(long, group = "window",
          conflicts_with_all = ["output", "save_last_frame", "format", "transparent"])]
    present: bool,
    /// The slide before which the presentation starts. The first one is the 1.
    #[cfg(feature = "slides")]
    #[arg(long, value_name = "NUMBER", requires = "present", conflicts_with = "preview",
          value_parser = clap::value_parser!(u32).range(1..))]
    slide: Option<u32>,
    /// The screen that the presentation fills. The first one is the 1. With a number that is
    /// too high, the error says which ones there are.
    #[cfg(feature = "slides")]
    #[arg(long, value_name = "NUMBER", requires = "present", conflicts_with = "preview",
          value_parser = clap::value_parser!(u32).range(1..))]
    screen: Option<u32>,
    /// Samples per pixel for fill edges: 1, 2, 4 or 8.
    #[arg(long, default_value_t = RenderOptions::from(&SceneConfig::default()).msaa)]
    msaa: u32,
    /// Print the scene names and exit.
    #[arg(short, long)]
    list: bool,
}

/// The variable with the directory for the files, for when there is no `--output-dir`.
const OUTPUT_DIR: &str = "FERNIM_OUTPUT_DIR";

/// The file of a scene without `-o`: `outputs/camera/zoom-1080p60.mp4` for a video of the
/// program `camera`, and `outputs/camera/zoom-1080p.png` for an image.
fn default_output(dir: &Path, program: &OsStr, scene: &str, c: &SceneConfig, ext: &str) -> PathBuf {
    let lines = c.width.min(c.height); // as a vertical video is called too
    let fps = match ext {
        "png" => String::new(),
        _ => c.fps.to_string(),
    };
    // `demo.exe` is `demo`, and nothing else is taken from the name
    let name = Path::new(program).file_name().unwrap_or_default();
    let exe = Path::new(name).extension().is_some_and(|e| e == "exe");
    let name = match Path::new(name).file_stem() {
        Some(stem) if exe => stem,
        _ => name,
    };
    dir.join(name).join(format!("{scene}-{lines}p{fps}.{ext}"))
}

#[cfg(feature = "player")]
fn seconds(text: &str) -> Result<f32, String> {
    match text.parse::<f32>() {
        Ok(time) if time.is_finite() && time >= 0.0 => Ok(time),
        _ => Err("it has to be a number of seconds, 0 or more".into()),
    }
}

/// Parses `args` (the first is the program name) and does what they ask.
///
/// `--help` and `--version` come back as `Err(RunError::Args(e))` with
/// `e.kind()` of `DisplayHelp` or `DisplayVersion`; [`run_scenes`]
/// (crate::run_scenes) prints those and exits 0.
///
/// `--watch` starts its windows with the arguments of the process, not with `args`.
///
/// # Panics
///
/// With `-p` or `--present`, if it is not called on the main thread, where some systems need their windows.
#[track_caller]
pub fn run_with_args<I, S>(scenes: &[SceneDef], args: I) -> Result<(), RunError>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let program = args.first().cloned().unwrap_or_default();
    let cli = Cli::try_parse_from(args).map_err(RunError::Args)?;
    if scenes.is_empty() {
        return Err(RunError::NoScenes);
    }
    let available = names(scenes).map_err(RunError::DuplicateScene)?;
    if cli.list {
        let mut out = std::io::stdout().lock();
        for n in &available {
            // A closed pipe (`| head`) is not an error worth reporting.
            if writeln!(out, "{n}").is_err() {
                break;
            }
        }
        return Ok(());
    }
    let def = match &cli.scene {
        Some(name) => {
            scenes
                .iter()
                .find(|d| d.name == name)
                .ok_or_else(|| RunError::UnknownScene {
                    name: name.clone(),
                    available,
                })?
        }
        None if scenes.len() == 1 => &scenes[0],
        None => return Err(RunError::AmbiguousScene { available }),
    };

    let mut config = SceneConfig::default();
    if let Some(q) = cli.quality {
        (config.width, config.height) = q.size();
    }
    if let Some(fps) = cli.fps {
        config.fps = fps;
    }
    let ext = match cli.format {
        _ if cli.save_last_frame => "png",
        Some(format) => format.extension(),
        None if cli.transparent => "mov",
        None => "mp4",
    };
    let is_gif = match &cli.output {
        Some(path) => path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gif")),
        None => ext == "gif",
    };
    if is_gif && cli.fps.is_none() {
        config.fps = GIF_FPS;
    }
    let dir = cli.output_dir.clone().or_else(|| {
        let dir = std::env::var_os(OUTPUT_DIR).filter(|dir| !dir.is_empty());
        dir.map(PathBuf::from)
    });
    let dir = dir.unwrap_or_else(|| PathBuf::from("outputs"));
    let in_dir = |ext| default_output(&dir, &program, def.name, &config, ext);
    #[cfg(feature = "player")]
    if cli.preview {
        let image = in_dir("png");
        let show = |link| preview(def, config, image, &cli, link);
        return in_window("preview", &cli, show);
    }
    #[cfg(feature = "slides")]
    if cli.present {
        let image = in_dir("png");
        let show = |link| present(def, config, image, &cli, link);
        return in_window("presentation", &cli, show);
    }
    let path = cli.output.clone().unwrap_or_else(|| in_dir(ext));
    let render = |source| RunError::Render {
        path: path.clone(),
        source,
    };

    let started = Instant::now();
    if !cli.save_last_frame {
        // Before the scene is built, which may take a while. What the scene prints, or its
        // panic, goes below this line; the bar waits, as it needs the number of frames.
        eprintln!(
            "{}  {}x{} · {} fps",
            def.name, config.width, config.height, config.fps
        );
    }
    let timeline = build_timeline(def, config);
    // Also before the bar: a driver may print warnings, which would leave a copy of it behind.
    let gpu = GpuContext::new().map_err(render)?;

    if cli.save_last_frame {
        let opts = RenderOptions {
            msaa: cli.msaa,
            background: cli.transparent.then_some(TRANSPARENT),
            ..RenderOptions::from(timeline.config())
        };
        fernim_render::render_png(&timeline, timeline.duration(), &gpu, opts, &path)
            .map_err(render)?;
    } else {
        let mut opts = VideoOptions::from(timeline.config());
        opts.render.msaa = cli.msaa;
        if cli.transparent {
            opts.render.background = Some(TRANSPARENT);
            opts.alpha = true;
        }
        let total = timeline.frame_count();
        let bar = Bar::stderr(total, started);
        let result = fernim_render::render_video(&timeline, &gpu, opts, &path, |p| bar.update(p));
        if let Err(e) = result {
            bar.fail();
            return Err(render(e));
        }
        bar.finish();
        eprintln!("{}", summary(total, started.elapsed()));
    }
    println!("wrote {}", path.display());
    let track = timeline.soundtrack();
    if !cli.save_last_frame && !track.spoken().is_empty() {
        let spoken = path.with_extension("srt");
        std::fs::write(&spoken, track.srt()).map_err(|source| RunError::Render {
            path: spoken.clone(),
            source: RenderError::Io {
                path: spoken.clone(),
                source,
            },
        })?;
        println!("wrote {}", spoken.display());
    }
    Ok(())
}

#[cfg(all(not(unix), feature = "player"))]
fn watch(_: Option<&str>) -> Result<(), WatchError> {
    Err(WatchError::UnsupportedSystem)
}

#[cfg(feature = "player")]
fn warn_if_slow(what: &str) {
    if cfg!(debug_assertions) {
        eprintln!("warning: the {what} may skip frames without --release");
    }
}

/// Calls `show`, which opens a window until it is closed. With `--watch`, this process builds and
/// starts others with the same command line for the windows, and only those call it.
#[cfg(feature = "player")]
fn in_window(
    what: &str,
    cli: &Cli,
    show: impl FnOnce(Option<link::Link>) -> Result<(), RunError>,
) -> Result<(), RunError> {
    let file = std::env::var_os(link::VARIABLE).filter(|_| cli.watch);
    if file.is_none() {
        warn_if_slow(what);
    }
    let link = match file.map(PathBuf::from) {
        None if cli.watch => return watch(cli.features.as_deref()).map_err(RunError::Watch),
        None => None,
        // before the scene is built, which may never end
        Some(path) => match link::Link::connect(&path) {
            Ok(link) => Some(link),
            Err(source) => return Err(RunError::Watch(WatchError::Io { path, source })),
        },
    };
    show(link)
}

/// Shows a scene in a window until it is closed.
#[cfg(feature = "player")]
fn preview(
    def: &SceneDef,
    config: SceneConfig,
    image: PathBuf,
    cli: &Cli,
    link: Option<link::Link>,
) -> Result<(), RunError> {
    let mut options = PreviewOptions::new(def.name);
    options.start = cli.at.unwrap_or(0.0);
    options.msaa = cli.msaa;
    options.image = image;
    let timeline = build_timeline(def, config);
    let shown = match link {
        Some(link) => link.preview(&timeline, options),
        None => fernim_player::preview(&timeline, options),
    };
    shown.map_err(RunError::Preview)
}

/// Presents the slides of a scene until the window is closed.
#[cfg(feature = "slides")]
fn present(
    def: &SceneDef,
    config: SceneConfig,
    image: PathBuf,
    cli: &Cli,
    link: Option<link::Link>,
) -> Result<(), RunError> {
    let mut options = PresentOptions::new(def.name);
    options.slide = cli.slide.map_or(1, |n| n as usize);
    options.screen = cli.screen.map(|n| n as usize);
    options.msaa = cli.msaa;
    options.image = image;
    let timeline = build_timeline(def, config);
    fernim_slides::present_with(&timeline, options, link).map_err(RunError::Present)
}

/// Runs the command line over `scenes`, using the process arguments.
///
/// Prints `error: ...` to stderr and exits with status 1 when something
/// fails. `--help` and `--version` print to stdout and exit 0; a wrong
/// command line is reported by clap itself and exits 2.
pub fn run_scenes(scenes: &[SceneDef]) {
    match run_with_args(scenes, std::env::args_os()) {
        Ok(()) => {}
        Err(RunError::Args(e)) => e.exit(),
        Err(e) => {
            eprintln!("error: {}", report(&e));
            std::process::exit(1);
        }
    }
}

/// `e` and each of its causes, joined with `: `, plus a hint when ffmpeg is
/// missing.
fn report(e: &RunError) -> String {
    let mut text = e.to_string();
    let mut cause = std::error::Error::source(e);
    while let Some(c) = cause {
        text.push_str(": ");
        text.push_str(&c.to_string());
        cause = c.source();
    }
    if let RunError::Render {
        source: RenderError::FfmpegNotFound,
        ..
    } = e
    {
        text.push_str(
            "\n  to get a picture without ffmpeg, use -s to save the last frame as a PNG",
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    fn disk_full() -> RunError {
        RunError::Render {
            path: PathBuf::from("out.mp4"),
            source: RenderError::Io {
                path: PathBuf::from("/tmp/.out.fernim-1-0.mp4"),
                source: std::io::Error::other("disk full"),
            },
        }
    }

    #[test]
    fn report_shows_every_cause_once() {
        assert_eq!(
            report(&disk_full()),
            "rendering out.mp4: I/O error on /tmp/.out.fernim-1-0.mp4: disk full"
        );
    }

    #[test]
    fn report_keeps_ffmpeg_stderr_and_hint() {
        let failed = RunError::Render {
            path: PathBuf::from("out.mp4"),
            source: RenderError::Ffmpeg {
                status: Some(1),
                stderr: "line one\nUnknown encoder 'libx264'".into(),
            },
        };
        assert_eq!(
            report(&failed),
            "rendering out.mp4: ffmpeg failed with exit code 1:\nline one\nUnknown encoder 'libx264'\n\
             fernim needs an ffmpeg built with libx264 on PATH"
        );
        let missing = RunError::Render {
            path: PathBuf::from("out.mp4"),
            source: RenderError::FfmpegNotFound,
        };
        let text = report(&missing);
        assert!(
            text.starts_with("rendering out.mp4: ffmpeg not found")
                && text.ends_with("use -s to save the last frame as a PNG"),
            "{text}"
        );
        assert_eq!(text.matches("ffmpeg not found").count(), 1, "{text}");
    }

    #[test]
    fn msaa_default_is_the_renderer_default() {
        let cli = Cli::try_parse_from(["fernim"]).unwrap();
        assert_eq!(cli.msaa, RenderOptions::from(&SceneConfig::default()).msaa);
    }

    #[test]
    fn each_program_scene_and_quality_has_its_file() {
        let of = |program: &str, width, height, fps, ext| {
            let config = SceneConfig {
                width,
                height,
                fps,
                ..SceneConfig::default()
            };
            let path = default_output(Path::new("o"), program.as_ref(), "zoom", &config, ext);
            path.to_str().unwrap().replace('\\', "/")
        };
        let camera = "target/debug/examples/camera";
        assert_eq!(
            of(camera, 1920, 1080, 60, "mp4"),
            "o/camera/zoom-1080p60.mp4"
        );
        assert_eq!(of(camera, 854, 480, 24, "mp4"), "o/camera/zoom-480p24.mp4");
        assert_eq!(of(camera, 3840, 2160, 60, "png"), "o/camera/zoom-2160p.png");
        assert_eq!(of("a.exe", 1080, 1920, 30, "mp4"), "o/a/zoom-1080p30.mp4");
        assert_eq!(of("v1.2", 1920, 1080, 60, "png"), "o/v1.2/zoom-1080p.png");
        assert_eq!(of("", 1920, 1080, 60, "png"), "o/zoom-1080p.png");
    }

    #[test]
    fn render_display_does_not_repeat_the_source() {
        let e = disk_full();
        assert_eq!(e.to_string(), "rendering out.mp4");
        assert!(e.source().is_some());
    }
}
