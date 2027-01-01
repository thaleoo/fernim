use std::fmt;
use std::io;
use std::path::PathBuf;

/// Why a video could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum VideoError {
    /// `ffmpeg`, or the `ffprobe` that comes with it, is not on `PATH`.
    FfmpegNotFound,
    /// There is no video in the file, or it cannot be read.
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// The file could not be opened, or `ffmpeg` could not be started.
    Io {
        /// The file.
        path: PathBuf,
        /// What happened.
        source: io::Error,
    },
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VideoError::FfmpegNotFound => {
                f.write_str("ffmpeg not found; it has to be on PATH, with ffprobe, to read videos")
            }
            VideoError::Unreadable { path, message } => {
                let path = path.display();
                write!(f, "no video could be read from {path}: {message}")
            }
            VideoError::Io { path, .. } => write!(f, "cannot read {}", path.display()),
        }
    }
}

impl std::error::Error for VideoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            VideoError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
