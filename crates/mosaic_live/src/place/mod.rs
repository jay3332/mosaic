//! Where the programs of a user wait for tools, and who may come: only the same user, and both sides look.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::patience::Patience;

#[cfg(not(any(unix, windows)))]
mod nowhere;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(not(any(unix, windows)))]
pub(crate) use nowhere::{Listener, Stream, connect, folders, listen, prepare, waiting};
#[cfg(unix)]
pub(crate) use unix::{Listener, Stream, connect, folders, listen, prepare, waiting};
#[cfg(windows)]
pub(crate) use windows::{Listener, Stream, connect, folders, listen, prepare, waiting};

/// The variable that says where programs wait for tools: in this folder, which has to be short. `off` is nowhere.
pub const VARIABLE: &str = "MOSAIC_LIVE";

/// The folders in which programs of this user can be, the best one first, and how long a tool waits for one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) patience: Patience,
}

impl Places {
    /// Where programs usually are, or what [`VARIABLE`] says. `None` if no program is to wait for tools.
    pub fn usual() -> Option<Self> {
        match std::env::var_os(VARIABLE) {
            Some(off) if off == "off" => None,
            Some(folder) if !folder.is_empty() => Some(Self::only(folder)),
            _ => Some(Self {
                folders: folders(),
                patience: Patience::usual(),
            }),
        }
    }

    /// Only in this folder, which nobody else may open. The first program makes it.
    pub fn only(folder: impl Into<PathBuf>) -> Self {
        Self {
            folders: vec![folder.into()],
            patience: Patience::usual(),
        }
    }

    /// Tools wait so long until a program begins with what they ask. The usual time is 3 seconds, or what [`PATIENCE`](crate::PATIENCE) says.
    #[must_use]
    pub fn patient(self, time: Duration) -> Self {
        Self {
            patience: Patience::of(time),
            ..self
        }
    }
}

/// Why nobody can be reached there.
#[derive(Debug)]
#[cfg_attr(
    not(any(unix, windows)),
    allow(dead_code, reason = "there is never anybody")
)]
pub(crate) enum Nobody {
    /// No program waits there.
    Gone,
    /// The one who waits there is another user.
    Stranger,
    /// Something else, such as a folder that a sandbox keeps closed.
    Failed(io::Error),
}
