//! Video output: the frames of [`stream`] are piped to an `ffmpeg` child process.

use crate::error::RenderError;
use crate::gpu::GpuContext;
use crate::nv12::FrameFormat;
use crate::renderer::{RenderOptions, Renderer};
use crate::stream::{Stop, stream};
use fernim_core::scene::SceneConfig;
use fernim_core::sound::SAMPLE_RATE;
use fernim_core::timeline::Timeline;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;

/// x264 quality of [`VideoOptions::from`]. With [`SMALL_ARGS`] it is closer to the frames
/// than 18 with the `fast` preset.
const DEFAULT_CRF: u8 = 16;
/// Settings of x264 up to [`LARGE`]. The preset looks 10 frames ahead; with 30, a scene in
/// 1080p where everything moves is 0.4 dB closer to the frames, and as fast.
const SMALL_ARGS: [&str; 2] = ["-rc-lookahead", "30"];
/// Frames evaluated ahead by [`VideoOptions::from`].
const DEFAULT_BLOCK: usize = 32;
/// At most this many bytes of ffmpeg's stderr are kept (the last ones).
const STDERR_CAP: usize = 64 * 1024;
/// What the frames are, for ffmpeg to tag the stream and the container, so that players do
/// not have to guess. These go before the input: as options of the output, ffmpeg takes the
/// input for something else and converts it, through RGB.
///
/// The frames are sRGB-encoded, but the transfer tag is `bt709` rather than
/// `iec61966-2-1`: sRGB and BT.709 share primaries and white point, players
/// show `bt709` video on an sRGB display without a transfer conversion, and
/// many players and browsers do not recognize the sRGB tag at all.
const COLOR_TAGS: [&str; 8] = [
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
    "-color_range",
    "tv",
];
/// Frames with more pixels than this are encoded with [`LARGE_ARGS`].
const LARGE: u32 = 2560 * 1440;
/// Settings of x264 for frames so large that memory matters. In 4K with 12 threads ffmpeg
/// takes up to 1192 MiB with them, and 1490 looking 30 frames ahead. That alone would be 0.1 dB
/// farther from the frames than `fast` with a crf of 18; with the trellis it is not.
///
/// The threads share each frame, instead of taking one each. Looking 10 frames ahead,
/// ffmpeg took 729 MiB like this and 1961 without it, and was not slower. In 1080p it is, by
/// 8 %, and the video is larger.
const LARGE_ARGS: [&str; 6] = [
    "-rc-lookahead",
    "18",
    "-trellis",
    "1",
    "-x264-params",
    "sliced-threads=1",
];

/// Most frames per second of a GIF: the time of each frame is a whole number of hundredths, and
/// browsers show those of a single one much slower.
const GIF_FPS: u32 = 50;
/// The colors of a GIF, which are those of the whole of it, so that what does not move is not
/// written again.
const GIF_COLORS: &str = "paletteuse=dither=sierra2_4a:diff_mode=rectangle";

/// How the frames are encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    H264,
    Vp9 { alpha: bool },
    ProRes,
    Gif { alpha: bool },
}

impl Encoding {
    /// The one for a file with the extension of `path`.
    fn of(path: &Path, alpha: bool) -> Result<Encoding, RenderError> {
        let extension = path.extension().map(OsStr::to_ascii_lowercase);
        match extension.as_deref().and_then(OsStr::to_str) {
            Some("gif") => Ok(Encoding::Gif { alpha }),
            Some("webm") => Ok(Encoding::Vp9 { alpha }),
            Some("mov") if alpha => Ok(Encoding::ProRes),
            _ if alpha => Err(RenderError::NoAlpha { path: path.into() }),
            _ => Ok(Encoding::H264),
        }
    }

    fn pixels(self) -> FrameFormat {
        match self {
            Encoding::H264 | Encoding::Vp9 { alpha: false } => FrameFormat::Nv12,
            Encoding::ProRes | Encoding::Vp9 { .. } | Encoding::Gif { alpha: true } => {
                FrameFormat::Rgba
            }
            Encoding::Gif { alpha: false } => FrameFormat::Rgbx,
        }
    }

    /// The options for the sound that goes with it. Video editors want it as it is.
    fn sound(self) -> &'static [&'static str] {
        match self {
            Encoding::H264 | Encoding::Gif { .. } => &["-c:a", "aac", "-b:a", "192k"],
            Encoding::Vp9 { .. } => &["-c:a", "libopus", "-b:a", "160k"],
            Encoding::ProRes => &["-c:a", "pcm_s16le"],
        }
    }

    /// Whether each 2×2 pixels share their chroma.
    fn needs_even_sides(self) -> bool {
        matches!(self, Encoding::H264 | Encoding::Vp9 { .. })
    }
}

/// Settings of [`render_video`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoOptions {
    /// Frame size, background and MSAA. Width and height must be even, but for a GIF or a
    /// `.mov` with transparency.
    pub render: RenderOptions,
    /// Constant rate factor, 0 (best) to 51 (worst) in H.264, where 0 is lossless, and to 63 in
    /// VP9. A larger value makes ffmpeg fail with [`RenderError::Ffmpeg`]. A GIF and a `.mov`
    /// with transparency do not use it.
    pub crf: u8,
    /// Whether what is transparent in the frames is so in the video, which has to be a `.mov`, a
    /// `.webm` or a `.gif`. Otherwise it is over black. The background is another option:
    /// [`RenderOptions::background`].
    pub alpha: bool,
    /// How many frames can be in evaluation, in parallel, or evaluated and waiting to be
    /// rendered. Memory grows with it: each of them is held as triangles until its turn.
    /// 0 is treated as 1.
    pub block_size: usize,
}

impl From<&SceneConfig> for VideoOptions {
    /// The options of [`RenderOptions::from`], `crf` 16, without transparency and 32 frames ahead.
    fn from(c: &SceneConfig) -> Self {
        VideoOptions {
            render: RenderOptions::from(c),
            crf: DEFAULT_CRF,
            alpha: false,
            block_size: DEFAULT_BLOCK,
        }
    }
}

/// How far [`render_video`] has got: `done` of `total` frames have been
/// handed to ffmpeg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Frames written so far.
    pub done: usize,
    /// Frames in the video: the timeline's `frame_count()`.
    pub total: usize,
}

/// Renders every frame of `timeline` into a video at `path`.
///
/// The extension says how it is encoded:
///
/// | File | Video | With [`alpha`](VideoOptions::alpha) |
/// | --- | --- | --- |
/// | `.mp4`, and any other | H.264 | [`RenderError::NoAlpha`] |
/// | `.mov` | H.264 | ProRes 4444, for video editors |
/// | `.webm` | VP9 | VP9, for web pages |
/// | `.gif` | GIF, of up to 50 frames per second | each pixel is there or is not |
///
/// Frame `k` is `timeline.frame_at(timeline.frame_time(k))` for `k` in
/// `0..timeline.frame_count()`, at `timeline.fps()` frames per second. While
/// some frames are evaluated and tessellated, on as many threads as rayon
/// has, others are rendered on the GPU and another one is written to
/// ffmpeg's stdin, in order; `progress` is called after each written frame,
/// the last time with `done == total`, on the thread that called this. These
/// threads end before it returns. Counting them starts rayon's shared pool,
/// which stays.
///
/// A frame with the same triangles, images and background as the one before is not
/// rendered: ffmpeg gets that one again. Updaters run for every frame.
///
/// The memory in use does not depend on how long the video is: there are at
/// most `opts.block_size` frames that wait to be rendered, and after that a
/// few images, of 12 MB each in 4K.
///
/// An H.264 video is encoded by running
/// `ffmpeg -y -loglevel error -f rawvideo -pix_fmt nv12 -s WxH -r FPS -colorspace bt709
/// -color_primaries bt709 -color_trc bt709 -color_range tv -i pipe:0 -c:v libx264 -crf CRF
/// -preset veryfast -rc-lookahead 30 TMP`,
/// so `ffmpeg` must be on `PATH` and built with libx264, or with libvpx-vp9 for a `.webm`. Above 2560×1440 pixels, to take less
/// memory, the settings after the preset are `-rc-lookahead 18 -trellis 1 -x264-params
/// sliced-threads=1`. The result is H.264 4:2:0 in limited range, tagged as BT.709.
///
/// The GPU converts the colors, with the BT.709 matrix, and ffmpeg gets them as they go into
/// the video. Each 2×2 pixels share the mean of their chroma.
///
/// If something is heard in the scene, the video has it, as long as the frames: in AAC, in Opus in
/// a `.webm`, and without loss along with ProRes. A GIF has none. ffmpeg reads it from another
/// hidden file, of 23 MB for each minute.
///
/// Without [`alpha`](VideoOptions::alpha) every frame is composited over black:
/// a pixel of color `c` and alpha `a` comes out as `c·a` in linear light.
/// A transparent background is black, and a half-transparent fill on it is
/// half as bright in linear light.
///
/// A GIF has 256 colors, the same for all of it, and a pixel of it is seen if its alpha is at
/// least a half. To find them ffmpeg goes over the frames twice: next to `path` there is meanwhile
/// a hidden file with all of them, without loss, and it goes on for some time after the last call
/// to `progress`.
///
/// # Output file
///
/// ffmpeg writes to a hidden file next to `path`, named
/// `.<stem>.fernim-<pid>-<n>.<ext>` and passed as an absolute path. Only
/// when every frame is encoded and ffmpeg exits successfully is it renamed
/// over `path`, which replaces any previous file in one step. On an error,
/// and on a panic in `progress` or in an updater, ffmpeg is stopped and the
/// hidden file is removed; `path` is never touched, so a previous video
/// there survives a failed render.
///
/// # Errors
///
/// Checked before ffmpeg starts and before anything is created on disk:
/// [`RenderError::EmptyTimeline`] if there are no frames,
/// [`RenderError::NoAlpha`] if there should be transparency and `path` has none,
/// [`RenderError::OddVideoSize`] if a side is odd and cannot be, whatever
/// [`Renderer::new`] returns for the size and MSAA level, and
/// [`RenderError::Io`] if `path` is a directory or has no file name. Then:
/// [`RenderError::Io`] if the parent directory of `path` cannot be created
/// or the finished file cannot be renamed to `path`,
/// [`RenderError::Threads`] if the threads cannot be started,
/// [`RenderError::FfmpegNotFound`] if `ffmpeg` cannot be found,
/// [`RenderError::Eval`] or [`RenderError::Gpu`] if a frame fails, and
/// [`RenderError::Ffmpeg`] with ffmpeg's stderr if ffmpeg exits with an
/// error or stops reading frames.
///
/// The frames before the one that fails are written, and what is returned is
/// what is wrong with the first one that could not be, whatever happened to
/// later ones in the meantime. The same goes for a panic.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_render::{GpuContext, VideoOptions, render_video};
/// use std::path::Path;
///
/// let mut sc = Scene::new(SceneConfig { width: 640, height: 360, ..Default::default() });
/// let c = sc.add(Circle(1.0).fill(BLUE, 0.8));
/// sc.play(c.anim().shift(RIGHT * 2.0));
/// let tl = sc.finish();
///
/// let gpu = GpuContext::new()?;
/// render_video(&tl, &gpu, VideoOptions::from(tl.config()), Path::new("out/shift.mp4"), |p| {
///     eprint!("\r{}/{}", p.done, p.total);
/// })?;
/// # Ok::<(), fernim_render::RenderError>(())
/// ```
pub fn render_video(
    timeline: &Timeline,
    gpu: &GpuContext,
    opts: VideoOptions,
    path: &Path,
    progress: impl FnMut(Progress),
) -> Result<(), RenderError> {
    let total = timeline.frame_count();
    if total == 0 {
        return Err(RenderError::EmptyTimeline);
    }
    let (width, height) = (opts.render.width, opts.render.height);
    let encoding = Encoding::of(path, opts.alpha)?;
    if encoding.needs_even_sides() && (width % 2 != 0 || height % 2 != 0) {
        return Err(RenderError::OddVideoSize { width, height });
    }
    let mut renderer = Renderer::new(gpu, opts.render)?;
    if path.is_dir() {
        return Err(RenderError::Io {
            path: path.to_path_buf(),
            source: io::ErrorKind::IsADirectory.into(),
        });
    }
    let tmp = temp_path(path)?;
    if let Some(dir) = tmp.parent() {
        std::fs::create_dir_all(dir).map_err(|source| RenderError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    }

    // Declared before `ffmpeg`, so on an unwind ffmpeg is killed first and
    // cannot recreate the files after they are removed.
    let mut tmp = TempFile(Some(tmp));
    let gif = matches!(encoding, Encoding::Gif { .. }).then(|| GifFiles::next_to(tmp.path()));
    let input = Input {
        size: (width, height),
        fps: timeline.fps(),
        pixels: encoding.pixels(),
    };
    let track = timeline.soundtrack();
    let has_sound = gif.is_none() && !track.cues().is_empty();
    let sound = has_sound.then(|| TempFile(Some(tmp.path().with_extension("wav"))));
    let mut command = input.command();
    if let Some(sound) = &sound {
        let frames = total as f64 / f64::from(timeline.fps());
        let length = (frames * f64::from(SAMPLE_RATE)).round() as u64;
        let written = File::create(sound.path()).and_then(|f| track.write_wav(0, length, f));
        written.map_err(|source| RenderError::Io {
            path: sound.path().into(),
            source,
        })?;
        command.arg("-i").arg(sound.path());
        command.args(["-map", "0:v", "-map", "1:a"]);
        command.args(encoding.sound());
    }
    match &gif {
        Some(gif) => gif.collect(&mut command, input.fps),
        None => encode(&mut command, encoding, input.size, opts.crf, tmp.path()),
    }
    let mut ffmpeg = Ffmpeg::spawn(command)?;
    let ahead = opts.block_size.max(1);
    let mut filled = Vec::new();
    let write = |frame: &[u8]| {
        if encoding != (Encoding::Vp9 { alpha: true }) {
            return ffmpeg.write(frame);
        }
        filled.clear();
        filled.extend_from_slice(frame);
        fill_unseen(&mut filled, width as usize);
        ffmpeg.write(&filled)
    };
    match stream(
        timeline,
        &mut renderer,
        input.pixels,
        ahead,
        write,
        progress,
    ) {
        Ok(()) => ffmpeg.finish()?,
        Err(Stop::Write(e)) => return ffmpeg.after_write_error(e),
        Err(Stop::Render(e)) => {
            ffmpeg.abort();
            return Err(e);
        }
        // it goes on from here, as if there were no other threads: `ffmpeg` and the files are
        // dropped, in this order
        Err(Stop::Panic(payload)) => resume_unwind(payload),
    }
    if let Some(gif) = &gif {
        Ffmpeg::spawn(gif.join(tmp.path()))?.finish()?;
    }
    tmp.persist(path)
}

/// What ffmpeg gets through its stdin.
#[derive(Clone, Copy)]
struct Input {
    size: (u32, u32),
    fps: u32,
    pixels: FrameFormat,
}

impl Input {
    /// An ffmpeg that reads the frames, without its output.
    fn command(self) -> Command {
        let mut command = ffmpeg();
        let (width, height) = self.size;
        let nv12 = self.pixels == FrameFormat::Nv12;
        command
            .args(["-f", "rawvideo", "-pix_fmt"])
            .arg(if nv12 { "nv12" } else { "rgba" })
            .arg("-s")
            .arg(format!("{width}x{height}"))
            .arg("-r")
            .arg(self.fps.to_string());
        if nv12 {
            command.args(COLOR_TAGS);
        }
        command.args(["-i", "pipe:0"]);
        command
    }
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-y", "-loglevel", "error"]);
    command
}

/// Adds to `command` the encoder and the file. What is not NV12 is converted here.
fn encode(
    command: &mut Command,
    encoding: Encoding,
    (width, height): (u32, u32),
    crf: u8,
    out: &Path,
) {
    let from_rgb = |command: &mut Command| {
        let flags = "flags=area+accurate_rnd+full_chroma_int";
        let filter = format!("scale=out_color_matrix=bt709:out_range=tv:{flags}");
        command.arg("-vf").arg(filter).args(COLOR_TAGS);
    };
    match encoding {
        Encoding::ProRes => {
            from_rgb(command);
            // With a fixed quantizer it is five times as fast as looking for one, and each
            // thread takes a frame: in 4K, 700 MiB with four.
            command.args(["-c:v", "prores_ks", "-profile:v", "4444", "-qscale:v", "4"]);
            command.args(["-pix_fmt", "yuva444p10le", "-threads", "4"]);
        }
        Encoding::Vp9 { alpha } => {
            if alpha {
                from_rgb(command);
                command.args(["-pix_fmt", "yuva420p"]);
            }
            command.args(["-c:v", "libvpx-vp9", "-b:v", "0", "-crf"]);
            command.arg(crf.to_string());
            // Three times as fast as `good`, and as close to the frames. With frames ahead it
            // takes 200 MiB more in 4K.
            command.args(["-deadline", "realtime", "-cpu-used", "6"]);
            command.args(["-row-mt", "1", "-tile-columns", "2", "-threads", "8"]);
            command.args(["-lag-in-frames", "0", "-auto-alt-ref", "0"]);
        }
        Encoding::H264 | Encoding::Gif { .. } => {
            command.args(["-c:v", "libx264", "-crf"]);
            command.arg(crf.to_string());
            command.args(["-preset", "veryfast"]);
            command.args(if width * height > LARGE {
                &LARGE_ARGS[..]
            } else {
                &SMALL_ARGS
            });
        }
    }
    command.arg(out);
}

/// Gives each pixel of `rgba` that is not seen the mean color of those that are in its block of
/// 2×2. They share their chroma, which without this would be darker around everything.
fn fill_unseen(rgba: &mut [u8], width: usize) {
    for rows in rgba.chunks_exact_mut(2 * width * 4) {
        for x in (0..width * 4).step_by(8) {
            let block = [x, x + 4, x + width * 4, x + width * 4 + 4];
            let seen = block.iter().filter(|&&i| rows[i + 3] > 0).count();
            if seen == 0 || seen == 4 {
                continue;
            }
            // what is not seen is 0
            let mean = [0, 1, 2].map(|c| {
                let sum: usize = block.iter().map(|&i| usize::from(rows[i + c])).sum();
                (sum / seen) as u8
            });
            for i in block {
                if rows[i + 3] == 0 {
                    rows[i..i + 3].copy_from_slice(&mean);
                }
            }
        }
    }
}

/// The files that a GIF is made from, which are removed with this.
struct GifFiles {
    frames: TempFile,
    colors: TempFile,
}

impl GifFiles {
    /// With the name of `gif`, which is hidden, and another extension.
    fn next_to(gif: &Path) -> GifFiles {
        let file = |extension| TempFile(Some(gif.with_extension(extension)));
        GifFiles {
            frames: file("nut"),
            colors: file("png"),
        }
    }

    /// Adds to `command` both files as its outputs.
    fn collect(&self, command: &mut Command, fps: u32) {
        let slower = if fps > GIF_FPS {
            format!("fps={GIF_FPS},")
        } else {
            String::new()
        };
        command
            .arg("-filter_complex")
            .arg(format!(
                "[0:v]{slower}split[frames][all];[all]palettegen[colors]"
            ))
            .args(["-map", "[frames]", "-c:v", "ffv1", "-level", "3"])
            .args(["-pix_fmt", "bgra"])
            .arg(self.frames.path())
            .args(["-map", "[colors]"])
            .arg(self.colors.path());
    }

    /// Makes `gif` with them.
    fn join(&self, gif: &Path) -> Command {
        let mut command = ffmpeg();
        command.arg("-i").arg(self.frames.path());
        command.arg("-i").arg(self.colors.path());
        command.args(["-lavfi", GIF_COLORS]).arg(gif);
        command
    }
}

/// The hidden file ffmpeg writes to: `.<stem>.fernim-<pid>-<n>.<ext>` in the
/// directory of `path`, as an absolute path. Keeping the extension lets
/// ffmpeg pick the container; the leading `.` and the absolute path keep
/// ffmpeg from reading it as an option (`-x.mp4`) or a protocol
/// (`pipe:1`, `foo:bar.mp4`).
fn temp_path(path: &Path) -> Result<PathBuf, RenderError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let io_err = |source| RenderError::Io {
        path: path.to_path_buf(),
        source,
    };
    let abs = std::path::absolute(path).map_err(io_err)?;
    // from `path`, as Windows solves the `..` in the absolute one
    let (Some(dir), Some(stem)) = (abs.parent(), path.file_stem()) else {
        return Err(io_err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the output path has no file name",
        )));
    };
    let mut name = OsString::from(".");
    name.push(stem);
    name.push(format!(
        ".fernim-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    if let Some(ext) = abs.extension() {
        name.push(".");
        name.push(ext);
    }
    Ok(dir.join(name))
}

/// A file that is removed when dropped, unless [`persist`](TempFile::persist)
/// moved it into place.
struct TempFile(Option<PathBuf>);

impl TempFile {
    fn path(&self) -> &Path {
        self.0.as_deref().unwrap_or(Path::new(""))
    }

    /// Renames the file to `path`. On failure the file is removed on drop.
    fn persist(&mut self, path: &Path) -> Result<(), RenderError> {
        let Some(tmp) = &self.0 else { return Ok(()) };
        std::fs::rename(tmp, path).map_err(|source| RenderError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        self.0 = None;
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(tmp) = self.0.take() {
            // Best effort: ffmpeg may never have created it.
            let _ = std::fs::remove_file(tmp);
        }
    }
}

/// A running ffmpeg encoder and the thread draining its stderr.
///
/// Every way out ([`finish`](Ffmpeg::finish),
/// [`after_write_error`](Ffmpeg::after_write_error),
/// [`abort`](Ffmpeg::abort)) closes stdin first, so ffmpeg never waits for
/// input, then reaps the child and joins the stderr thread. If none of them
/// ran (a panic unwound past it), dropping kills and reaps ffmpeg instead:
/// closing stdin alone would let it finish a truncated file.
struct Ffmpeg {
    child: Child,
    reaped: bool,
    stdin: Option<ChildStdin>,
    stderr: Option<JoinHandle<String>>,
}

impl Ffmpeg {
    fn spawn(mut command: Command) -> Result<Ffmpeg, RenderError> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| match source.kind() {
                io::ErrorKind::NotFound => RenderError::FfmpegNotFound,
                _ => RenderError::Io {
                    path: PathBuf::from("ffmpeg"),
                    source,
                },
            })?;
        let stdin = child.stdin.take();
        let pipe = child.stderr.take();
        let mut ffmpeg = Ffmpeg {
            child,
            reaped: false,
            stdin,
            stderr: None,
        };
        if let Some(pipe) = pipe {
            // On error `ffmpeg` is dropped, which kills and reaps the child.
            let handle = std::thread::Builder::new()
                .name("ffmpeg-stderr".into())
                .spawn(move || drain(pipe))
                .map_err(|source| RenderError::Io {
                    path: PathBuf::from("ffmpeg"),
                    source,
                })?;
            ffmpeg.stderr = Some(handle);
        }
        Ok(ffmpeg)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.stdin {
            Some(stdin) => stdin.write_all(bytes),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    /// Closes stdin, waits for ffmpeg and joins the stderr thread.
    fn close(&mut self) -> (io::Result<ExitStatus>, String) {
        drop(self.stdin.take());
        let status = self.child.wait();
        self.reaped = true;
        let stderr = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        (status, stderr)
    }

    /// All frames are written: lets ffmpeg finish the file.
    fn finish(mut self) -> Result<(), RenderError> {
        match self.close() {
            (Ok(status), _) if status.success() => Ok(()),
            (Ok(status), stderr) => Err(RenderError::Ffmpeg {
                status: status.code(),
                stderr,
            }),
            (Err(source), _) => Err(RenderError::Io {
                path: PathBuf::from("ffmpeg"),
                source,
            }),
        }
    }

    /// A write to stdin failed, almost always because ffmpeg exited (broken
    /// pipe). Its exit status and stderr explain why.
    fn after_write_error(mut self, write: io::Error) -> Result<(), RenderError> {
        match self.close() {
            // ffmpeg is fine, so the pipe itself failed.
            (Ok(status), _) if status.success() => Err(RenderError::Io {
                path: PathBuf::from("ffmpeg"),
                source: io::Error::new(
                    write.kind(),
                    format!("writing frames to ffmpeg's stdin failed: {write}"),
                ),
            }),
            (Ok(status), stderr) => Err(RenderError::Ffmpeg {
                status: status.code(),
                stderr,
            }),
            (Err(source), _) => Err(RenderError::Io {
                path: PathBuf::from("ffmpeg"),
                source,
            }),
        }
    }

    /// A frame failed: kills ffmpeg so it does not finish a short video
    /// that looks complete, then reaps it.
    fn abort(mut self) {
        let _ = self.child.kill();
        let _ = self.close();
    }
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.close();
        }
    }
}

/// Reads `pipe` to the end, keeping the last [`STDERR_CAP`] bytes, as lossy
/// UTF-8 with trailing whitespace removed.
fn drain(mut pipe: impl Read) -> String {
    let mut kept = Vec::new();
    let mut truncated = false;
    let mut buf = [0u8; 8192];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                kept.extend_from_slice(&buf[..n]);
                if kept.len() > 2 * STDERR_CAP {
                    kept.drain(..kept.len() - STDERR_CAP);
                    truncated = true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if kept.len() > STDERR_CAP {
        kept.drain(..kept.len() - STDERR_CAP);
        truncated = true;
    }
    let text = String::from_utf8_lossy(&kept);
    let text = text.trim_end();
    if truncated {
        format!("[earlier output dropped]\n{text}")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
#[path = "../tests/common/ffmpeg.rs"]
mod ffmpeg;

#[cfg(test)]
mod tests {
    use super::*;

    fn x264(width: u32, height: u32, crf: u8, out: &Path) -> Ffmpeg {
        let size = (width, height);
        let input = Input {
            size,
            fps: 10,
            pixels: FrameFormat::Nv12,
        };
        let mut command = input.command();
        encode(&mut command, Encoding::H264, size, crf, out);
        Ffmpeg::spawn(command).unwrap()
    }

    #[test]
    fn the_extension_says_how_it_is_encoded() {
        let of = |path: &str, alpha| Encoding::of(Path::new(path), alpha);
        for path in ["a.mp4", "a.mkv", "a.mov", "a", "gif"] {
            assert_eq!(of(path, false).unwrap(), Encoding::H264, "{path}");
        }
        assert_eq!(of("a.MOV", true).unwrap(), Encoding::ProRes);
        for alpha in [false, true] {
            assert_eq!(of("a.webm", alpha).unwrap(), Encoding::Vp9 { alpha });
            assert_eq!(of("b/a.Gif", alpha).unwrap(), Encoding::Gif { alpha });
        }
        for path in ["a.mp4", "a.mkv", "a"] {
            let e = of(path, true).unwrap_err();
            assert!(matches!(&e, RenderError::NoAlpha { path: p } if p == Path::new(path)));
        }
    }

    #[test]
    fn what_is_not_seen_takes_the_color_of_its_block() {
        let (red, none, faint) = ([200, 0, 0, 255], [0; 4], [100, 40, 0, 1]);
        let mut rgba = [red, none, none, none, none, faint, none, none].concat();
        fill_unseen(&mut rgba, 4);
        let filled = [150, 20, 0, 0];
        assert_eq!(
            rgba,
            [red, filled, none, none, filled, faint, none, none].concat()
        );
    }

    #[test]
    fn default_options() {
        let options = VideoOptions::from(&SceneConfig::default());
        assert_eq!(options.crf, 16);
        assert_eq!(options.block_size, 32);
        assert!(!options.alpha);
    }

    /// x264 writes its settings in the video.
    #[test]
    fn large_frames_have_their_own_settings() {
        if !super::ffmpeg::has_x264() {
            return;
        }
        let small = ["rc_lookahead=30 ", "trellis=0 ", "sliced_threads=0 "];
        let large = ["rc_lookahead=18 ", "trellis=1 ", "sliced_threads=1 "];
        for (width, height, settings) in [(2560, 1440, small), (2562, 1440, large)] {
            let out = std::env::temp_dir().join(format!(
                "fernim-settings-{}-{width}.mp4",
                std::process::id()
            ));
            let file = TempFile(Some(out.clone()));
            let mut ffmpeg = x264(width, height, DEFAULT_CRF, &out);
            let gray = vec![128; (width * height * 3 / 2) as usize];
            ffmpeg.write(&gray).unwrap();
            ffmpeg.finish().unwrap();
            let video = std::fs::read(&out).unwrap();
            drop(file);
            for text in settings {
                let is_there = video.windows(text.len()).any(|w| w == text.as_bytes());
                assert!(is_there, "{width}x{height}: no {text}");
            }
        }
    }

    /// Without loss, the video has the bytes that were written: ffmpeg does not convert them,
    /// at any size.
    #[test]
    fn frames_reach_the_encoder_untouched() {
        if !super::ffmpeg::has_x264() {
            return;
        }
        // the large one has other settings
        for (width, height) in [(854, 480), (2562, 1442)] {
            let out = std::env::temp_dir().join(format!(
                "fernim-untouched-{}-{width}.mp4",
                std::process::id()
            ));
            let file = TempFile(Some(out.clone()));
            let mut ffmpeg = x264(width, height, 0, &out);
            // noise within the limited range, different in each frame
            let mut state = 1_u32;
            let noise = std::iter::repeat_with(|| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                16 + (state >> 24) as u8 % 220
            });
            let size = (width * height * 3 / 2) as usize;
            let sent: Vec<u8> = noise.take(3 * size).collect();
            for frame in sent.chunks(size) {
                ffmpeg.write(frame).unwrap();
            }
            ffmpeg.finish().unwrap();

            let decoded = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&out)
                .args(["-pix_fmt", "nv12", "-f", "rawvideo", "-"])
                .output()
                .unwrap();
            drop(file);
            assert!(decoded.status.success(), "{decoded:?}");
            assert_eq!(decoded.stdout.len(), sent.len());
            assert!(decoded.stdout == sent, "{width}x{height}: other bytes");
        }
    }

    #[test]
    fn drain_keeps_short_output() {
        assert_eq!(
            drain(&b"Error opening output file x.\n"[..]),
            "Error opening output file x."
        );
    }

    #[test]
    fn drain_keeps_only_the_tail() {
        let mut input = vec![b'a'; 3 * STDERR_CAP];
        input.extend_from_slice(b"last line\n");
        let out = drain(&input[..]);
        assert!(out.starts_with("[earlier output dropped]\n"));
        assert!(out.ends_with("last line"));
        assert!(out.len() <= STDERR_CAP + "[earlier output dropped]\n".len());
    }

    #[test]
    fn temp_path_is_an_absolute_hidden_sibling() {
        let t = temp_path(Path::new("-v.mp4")).unwrap();
        assert!(t.is_absolute(), "{}", t.display());
        assert_eq!(t.parent().unwrap(), std::env::current_dir().unwrap());
        let name = t.file_name().unwrap().to_str().unwrap();
        let prefix = format!(".-v.fernim-{}-", std::process::id());
        assert!(
            name.starts_with(&prefix) && name.ends_with(".mp4"),
            "{name}"
        );

        // A protocol-like name becomes a plain absolute file path.
        let u = temp_path(Path::new("pipe:1")).unwrap();
        assert!(u.is_absolute(), "{}", u.display());
        let name = u.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".pipe:1.fernim-"), "{name}");
        assert_ne!(
            temp_path(Path::new("a/b.mp4")).unwrap(),
            temp_path(Path::new("a/b.mp4")).unwrap()
        );
    }

    #[test]
    fn path_without_file_name_is_error() {
        assert!(matches!(
            temp_path(Path::new("a/..")),
            Err(RenderError::Io { .. })
        ));
    }
}
