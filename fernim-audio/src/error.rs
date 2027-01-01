use std::fmt;
use std::io;
use std::path::PathBuf;

/// Why a sound could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum AudioError {
    /// `ffmpeg` is not on `PATH`.
    FfmpegNotFound,
    /// `ffmpeg` could not read the file; what it said.
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What `ffmpeg` said.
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

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::FfmpegNotFound => {
                f.write_str("ffmpeg not found; it has to be on PATH to read sounds")
            }
            AudioError::Unreadable { path, message } => {
                write!(
                    f,
                    "no sound could be read from {}: {message}",
                    path.display()
                )
            }
            AudioError::Io { path, .. } => write!(f, "cannot read {}", path.display()),
        }
    }
}

impl std::error::Error for AudioError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AudioError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
