//! Packages: what `mosaic.toml` says, versions from Git repositories, and `mosaic.lock`.
//!
//! Chapter 7 of the specification has the rules; the parts are:
//!
//! - `toml`: the part of TOML that `mosaic.toml` and `mosaic.lock` need, with places for errors,
//! - `manifest`: what `mosaic.toml` says,
//! - `version`: versions and their tags,
//! - `resolve`: minimal version selection with major versions side by side,
//! - `git`: fetching versions into the cache,
//! - `lock`: `mosaic.lock`.
#![forbid(unsafe_code)]

pub mod git;
mod lock;
mod manifest;
mod names;
pub mod resolve;
mod sha256;
#[cfg(test)]
mod tests;
pub mod toml;
mod version;

pub use lock::{Lock, LockedVersion};
pub use manifest::{Dependency, Link, LinkSettings, Manifest, Source, read_manifest};
pub use names::{is_module_name, is_package_name, snake_case};
pub use version::Version;
