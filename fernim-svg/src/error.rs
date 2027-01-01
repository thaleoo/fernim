use std::fmt;
use std::path::PathBuf;

/// Everything that can go wrong while loading an SVG.
///
/// `Display` describes only this layer; the underlying I/O error is returned
/// by [`source`](std::error::Error::source).
///
/// ```
/// use fernim_svg::{SvgError, SvgItem};
///
/// let err = SvgItem::from_str("<svg").unwrap_err();
/// assert!(matches!(err, SvgError::Parse(_)));
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum SvgError {
    /// Reading `path` failed.
    Io {
        /// File that could not be read.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The document is not a valid SVG; the parser's message.
    Parse(String),
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SvgError::Io { path, .. } => write!(f, "cannot read SVG file {}", path.display()),
            SvgError::Parse(msg) => write!(f, "invalid SVG: {msg}"),
        }
    }
}

impl std::error::Error for SvgError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SvgError::Io { source, .. } => Some(source),
            SvgError::Parse(_) => None,
        }
    }
}
