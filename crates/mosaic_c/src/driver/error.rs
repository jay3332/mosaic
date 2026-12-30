//! What can go wrong, in words that say what to do.

use std::fmt;
use std::path::{Path, PathBuf};

use mosaic_base::Span;

use crate::target::Target;

/// Why there is no program.
#[derive(Clone, Debug)]
pub enum Error {
    /// There is no compiler for the target.
    NoCompiler {
        /// The target.
        target: Target,
        /// What was looked for.
        tried: Vec<String>,
        /// What to do, one way in each line.
        help: Vec<String>,
    },
    /// A foreign library, or something that is declared for it, isn't there or has another type.
    Library {
        /// `c`, `rust` or `swift`.
        lang: String,
        /// The header, crate, module or file.
        source: String,
        /// Where it is declared.
        span: Span,
        /// What the compiler says.
        message: String,
    },
    /// The program has a library in Rust, and Rust isn't there.
    NoRust {
        /// What to do.
        help: String,
    },
    /// The same for a library in Swift.
    NoSwift {
        /// The module or file.
        source: String,
        /// What to do.
        help: String,
    },
    /// The compiler doesn't accept a file that was made here: a defect of this crate, or of the compiler.
    Compile {
        /// The name of the file.
        file: String,
        /// What the compiler says.
        message: String,
    },
    /// The parts don't fit together, most often because a library isn't there.
    Link {
        /// What the linker says.
        message: String,
    },
    /// A file can't be read or written, or a command can't be run.
    File {
        /// Its path.
        path: PathBuf,
        /// What the system says.
        message: String,
    },
}

impl Error {
    pub(crate) fn file(path: &Path, error: &std::io::Error) -> Self {
        Self::File {
            path: path.to_owned(),
            message: error.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCompiler {
                target,
                tried,
                help,
            } => {
                write!(
                    f,
                    "there is no C compiler for {target}. Looked for {}.",
                    tried.join(", ")
                )?;
                help.iter().try_for_each(|line| write!(f, "\n- {line}"))
            }
            Self::Library {
                lang,
                source,
                message,
                ..
            } => {
                let what = match lang.as_str() {
                    "rust" => "crate",
                    "swift" => {
                        return write!(
                            f,
                            "Swift doesn't accept {source:?}, or what is declared here for it:\n{message}"
                        );
                    }
                    _ => "C library",
                };
                write!(
                    f,
                    "the {what} {source:?} isn't there, or doesn't have what is declared here:\n{message}"
                )
            }
            Self::NoRust { help } => write!(
                f,
                "the program uses a library in Rust, and Rust isn't installed. {help}"
            ),
            Self::NoSwift { source, help } => write!(
                f,
                "the program uses {source:?} in Swift, and Swift isn't installed. {help}"
            ),
            Self::Compile { file, message } => write!(
                f,
                "the C compiler doesn't accept {file}. This is a mistake in Mosaic, please report it:\n{message}"
            ),
            Self::Link { message } => {
                write!(f, "the program can't be linked:\n{message}")?;
                // `ld: cannot find -lsqlite3`, `ld.lld: error: unable to find library -lsqlite3`, `ld: library 'sqlite3' not found`
                let missing = message.lines().find_map(|line| {
                    let (_, rest) = line
                        .split_once("cannot find -l")
                        .or_else(|| line.split_once("unable to find library -l"))
                        .or_else(|| line.split_once("library '"))?;
                    Some(
                        rest.split([' ', ':', '\''])
                            .next()
                            .unwrap_or(rest)
                            .to_owned(),
                    )
                });
                match missing {
                    Some(name) => write!(
                        f,
                        "\nThe library {name:?} isn't installed. Install its package for developers, or say in `mosaic.toml` where it is, with `[link.{name}]` and `folders = […]`."
                    ),
                    None => Ok(()),
                }
            }
            Self::File { path, message } => write!(f, "{}: {message}", path.display()),
        }
    }
}

impl std::error::Error for Error {}
