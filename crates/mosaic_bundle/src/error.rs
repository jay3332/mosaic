//! Why a package could not be made.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Why a package could not be made. No message contains a password, or what a file with a key says.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The description of the app has something in it that the package can't hold.
    Invalid {
        /// The field of [`App`](crate::App).
        field: &'static str,
        /// What is wrong with it.
        why: String,
    },
    /// No program was given for the system of this kind of package.
    NoProgram(crate::System),
    /// A program can't be used.
    Program {
        /// Its file.
        path: PathBuf,
        /// What is wrong with it.
        why: String,
    },
    /// Something that isn't part of Mosaic is needed and isn't there.
    Missing {
        /// Its name.
        tool: String,
        /// The command that installs it on this system, or what to do when there is none.
        install: String,
    },
    /// Another program ran and failed.
    Tool {
        /// Its name.
        tool: String,
        /// The first lines of what it said.
        message: String,
    },
    /// The key or the certificate for signing can't be used.
    Key(String),
    /// A file can't be read or written.
    File(PathBuf, io::Error),
}

impl Error {
    pub(crate) fn file(path: &Path, error: io::Error) -> Error {
        Error::File(path.to_owned(), error)
    }

    pub(crate) fn invalid(field: &'static str, why: impl Into<String>) -> Error {
        let why = why.into();
        Error::Invalid { field, why }
    }

    pub(crate) fn program(path: &Path, why: impl Into<String>) -> Error {
        let (path, why) = (path.to_owned(), why.into());
        Error::Program { path, why }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid { field, why } => write!(f, "`{field}` of the app {why}"),
            Error::NoProgram(system) => write!(f, "there is no program for {system}"),
            Error::Program { path, why } => write!(f, "{} {why}", path.display()),
            Error::Missing { tool, install } => write!(f, "{tool} is missing. {install}"),
            Error::Tool { tool, message } => write!(f, "{tool} failed: {message}"),
            Error::Key(why) => write!(f, "the key for signing {why}"),
            Error::File(path, error) => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::File(_, error) => Some(error),
            _ => None,
        }
    }
}
