use std::fmt;

/// Why a [`Tex`](struct@crate::Tex) or [`Text`](struct@crate::Text) could not be built.
///
/// `Display` describes only this layer. There is no underlying error to
/// chain: Typst's diagnostic is already formatted into
/// [`Compile::message`](TextError::Compile).
///
/// ```
/// use fernim_text::{Tex, TextError};
///
/// let err = Tex::try_new("frac(a").unwrap_err();
/// assert!(matches!(err, TextError::Compile { .. }));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextError {
    /// Typst rejected the source: a syntax error, an unknown variable, a
    /// package import, and so on.
    Compile {
        /// Typst's diagnostics, formatted against the user's source: the
        /// message, `line:column`, and the source line with a `^` under the
        /// error. Several errors are separated by a blank line.
        message: String,
    },
    /// A font family is neither bundled nor installed on the system. Typst
    /// would silently fall back to another font; fernim refuses instead.
    UnknownFont(String),
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextError::Compile { message } => write!(f, "Typst compile error\n{message}"),
            TextError::UnknownFont(family) => write!(
                f,
                "unknown font family \"{family}\": it is not bundled and not installed"
            ),
        }
    }
}

impl std::error::Error for TextError {}
