//! What can be wrong with what comes from outside.

use std::fmt;

/// Why something couldn't be used.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Error {
    /// It breaks the rules of its format, or its parts don't fit together.
    Damaged(&'static str),
    /// It is right, but uses something that isn't supported.
    Unsupported(String),
    /// It would take too much memory.
    TooLarge(&'static str),
    /// A file that it names couldn't be read.
    Missing(String),
    /// The graphics device refused something.
    Device(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (text, detail) = match self {
            Self::Damaged(what) => ("damaged: ", *what),
            Self::Unsupported(what) => ("not supported: ", what.as_str()),
            Self::TooLarge(what) => ("too large: ", *what),
            Self::Missing(what) => ("can't be read: ", what.as_str()),
            Self::Device(what) => ("the graphics device says: ", what.as_str()),
        };
        f.write_str(text)?;
        f.write_str(detail)
    }
}

impl std::error::Error for Error {}
