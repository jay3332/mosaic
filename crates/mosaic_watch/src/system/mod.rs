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

pub(crate) use own::{Bell, System};
