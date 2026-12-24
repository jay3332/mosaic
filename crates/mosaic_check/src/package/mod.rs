//! Packages: from a path to every file of a program.
//!
//! [`load`] finds the package around a file or folder, reads its `mosaic.toml`, chooses and fetches its dependencies,
//! and gives a [`Project`] with the texts of all modules. Chapter 7 of the specification has the rules; the parts are:
//!
//! - `toml`: the part of TOML that `mosaic.toml` and `mosaic.lock` need, with places for errors,
//! - `manifest`: what `mosaic.toml` says,
//! - `version`: versions and their tags,
//! - `resolve`: minimal version selection with major versions side by side,
//! - `git`: fetching versions into the cache,
//! - `lock`: `mosaic.lock`,
//! - `files`: the modules in a source root.
//!
//! Nothing is fetched while everything that is needed is in the cache and `mosaic.lock` agrees.

mod files;
mod git;
mod load;
mod lock;
mod manifest;
mod resolve;
mod sha256;
#[cfg(test)]
mod tests;
pub mod toml;
mod version;

pub use load::{Loaded, LoadedPackage, Loader, load};
pub use lock::{Lock, LockedVersion};
pub use manifest::{Dependency, Link, LinkSettings, Manifest, Source, read_manifest};
pub use version::Version;
