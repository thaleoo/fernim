use fernim_core::timeline::EvalError;
use std::fmt;
use std::path::PathBuf;

/// Everything that can go wrong while rendering.
///
/// `Display` describes only what failed at this level. When the cause is
/// another error ([`Eval`](RenderError::Eval), [`Io`](RenderError::Io)), it
/// is returned by [`source`](std::error::Error::source) and not repeated in
/// the message, so print the whole chain to show it.
///
/// ```
/// use fernim_render::RenderError;
///
/// let e = RenderError::InvalidSize { width: 0, height: 180, max: 8192 };
/// assert_eq!(e.to_string(), "invalid output size 0x180: each side must be between 1 and 8192");
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum RenderError {
    /// No GPU adapter (Vulkan, Metal, DX12 or GL) is available.
    NoAdapter,
    /// The adapter refused to create a device; wgpu's message.
    RequestDevice(String),
    /// The output size is 0 or larger than the device's
    /// `max_texture_dimension_2d`.
    InvalidSize {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
        /// Largest side the device accepts.
        max: u32,
    },
    /// The requested MSAA sample count is not 1, 2, 4 or 8, or the adapter
    /// cannot multisample the render targets with it.
    UnsupportedMsaa {
        /// Sample count that was asked for.
        requested: u32,
        /// Sample counts the adapter supports for the render targets, among
        /// 1, 2, 4 and 8.
        supported: Vec<u32>,
    },
    /// The GPU failed while rendering or reading the image back, or has not
    /// enough memory, or a frame is larger than the device's biggest buffer;
    /// the reason.
    Gpu(String),
    /// The code of the shader of an effect is not right; what is wrong and where. The lines are
    /// those of the code.
    Shader(String),
    /// The window cannot be drawn to; the reason.
    Surface(String),
    /// Evaluating the timeline at `time` failed.
    Eval {
        /// Time that was evaluated, in seconds.
        time: f32,
        /// The timeline's error.
        source: EvalError,
    },
    /// Reading or writing `path` failed.
    Io {
        /// File or directory involved.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The threads that evaluate the frames of a video could not start; the reason.
    Threads(String),
    /// The PNG encoder rejected the image; its message.
    Png(String),
    /// The `ffmpeg` executable is not on `PATH`.
    FfmpegNotFound,
    /// ffmpeg exited with an error, or stopped reading frames.
    Ffmpeg {
        /// Exit code, or `None` if a signal ended the process.
        status: Option<i32>,
        /// What ffmpeg printed to stderr (the last 64 KiB at most), with
        /// trailing whitespace removed.
        stderr: String,
    },
    /// The video size has an odd side; the chroma of H.264 and VP9 needs both
    /// sides even. A GIF and a `.mov` with transparency can have any size.
    OddVideoSize {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// The video should have transparency, and this kind of file has none.
    NoAlpha {
        /// The output file.
        path: PathBuf,
    },
    /// The timeline has no frames: its duration is 0, so there is nothing to
    /// put in a video.
    EmptyTimeline,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::NoAdapter => f.write_str("no GPU adapter found"),
            RenderError::RequestDevice(e) => write!(f, "could not create the GPU device: {e}"),
            RenderError::InvalidSize { width, height, max } => write!(
                f,
                "invalid output size {width}x{height}: each side must be between 1 and {max}"
            ),
            RenderError::UnsupportedMsaa {
                requested,
                supported,
            } => write!(
                f,
                "unsupported MSAA sample count {requested}: this adapter supports {supported:?}"
            ),
            RenderError::Gpu(e) => write!(f, "GPU error: {e}"),
            RenderError::Shader(e) => write!(f, "the shader of an effect is not right: {e}"),
            RenderError::Surface(e) => write!(f, "cannot draw to the window: {e}"),
            RenderError::Eval { time, .. } => {
                write!(f, "could not evaluate the scene at t = {time}")
            }
            RenderError::Io { path, .. } => write!(f, "I/O error on {}", path.display()),
            RenderError::Threads(e) => {
                write!(
                    f,
                    "could not start the threads that evaluate the frames: {e}"
                )
            }
            RenderError::Png(e) => write!(f, "PNG encoding failed: {e}"),
            RenderError::FfmpegNotFound => {
                f.write_str("ffmpeg not found: install it and make sure it is on PATH")
            }
            RenderError::Ffmpeg { status, stderr } => {
                match status {
                    Some(code) => write!(f, "ffmpeg failed with exit code {code}")?,
                    None => f.write_str("ffmpeg was killed by a signal")?,
                }
                if stderr.is_empty() {
                    f.write_str(" and printed nothing")
                } else {
                    write!(f, ":\n{stderr}")?;
                    let unknown = stderr.split("Unknown encoder '").nth(1);
                    if let Some((encoder, _)) = unknown.and_then(|rest| rest.split_once('\'')) {
                        write!(f, "\nfernim needs an ffmpeg built with {encoder} on PATH")?;
                    }
                    Ok(())
                }
            }
            RenderError::OddVideoSize { width, height } => write!(
                f,
                "video size {width}x{height} has an odd side: this kind of video needs even width and height"
            ),
            RenderError::NoAlpha { path } => write!(
                f,
                "a video with transparency has to be a .mov, a .webm or a .gif, not {}",
                path.display()
            ),
            RenderError::EmptyTimeline => {
                f.write_str("the timeline has no frames: its duration is 0")
            }
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RenderError::Eval { source, .. } => Some(source),
            RenderError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    /// Each variant with a source describes only its own layer; the cause
    /// comes from `source()`, so a printer walking the chain shows it once.
    #[test]
    fn display_does_not_repeat_the_source() {
        let io = RenderError::Io {
            path: PathBuf::from("out.mp4"),
            source: std::io::Error::other("disk full"),
        };
        assert!(!io.to_string().contains("disk full"), "{io}");
        assert!(io.to_string().contains("out.mp4"), "{io}");
        assert_eq!(io.source().unwrap().to_string(), "disk full");

        let threads = RenderError::Threads("no memory".into()).to_string();
        assert_eq!(
            threads,
            "could not start the threads that evaluate the frames: no memory"
        );

        let eval = RenderError::Eval {
            time: 1.5,
            source: EvalError::InvalidTime,
        };
        let cause = EvalError::InvalidTime.to_string();
        assert!(!eval.to_string().contains(&cause), "{eval}");
        assert!(eval.to_string().contains("1.5"), "{eval}");
        assert_eq!(eval.source().unwrap().to_string(), cause);
    }

    /// ffmpeg only says that it does not know the encoder.
    #[test]
    fn ffmpeg_without_libx264_gives_advice() {
        let message = |stderr: &str| {
            let stderr = stderr.to_string();
            let status = Some(8);
            RenderError::Ffmpeg { status, stderr }.to_string()
        };
        let stderr = "[vost#0:0 @ 0x55d0] Unknown encoder 'libx264'\n\
                      Error opening output files: Encoder not found";
        let text = message(stderr);
        assert!(text.contains(stderr), "{text}");
        let last = text.lines().last().unwrap();
        assert!(last.contains("ffmpeg built with libx264"), "{text}");
        assert_eq!(text.lines().count(), 4, "{text}");

        let vp9 = message("Unknown encoder 'libvpx-vp9'");
        assert!(vp9.ends_with("built with libvpx-vp9 on PATH"), "{vp9}");
        let other = message("[libx264 @ 0x55d0] Error setting option crf");
        assert!(!other.contains("built with"), "{other}");
    }
}
