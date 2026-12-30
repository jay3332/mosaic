//! How each system tells it.
//!
//! All have a `System` with the same functions, and a `Bell` that wakes it.

#[cfg_attr(any(target_os = "linux", target_os = "android"), path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(
    not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        windows
    )),
    path = "nothing.rs"
)]
mod own;

use std::fs::Metadata;
use std::path::Path;

pub(crate) use own::{Bell, System};

/// How many names a file has.
#[cfg(unix)]
pub(crate) fn names(_: &Path, about: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::nlink(about)
}

#[cfg(windows)]
pub(crate) fn names(file: &Path, _: &Metadata) -> u64 {
    own::names(file)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn names(_: &Path, _: &Metadata) -> u64 {
    1
}
