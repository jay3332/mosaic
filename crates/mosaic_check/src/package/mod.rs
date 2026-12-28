//! Packages: from a path to every file of a program.
//!
//! [`load`] finds the package around a file or folder, reads its `mosaic.toml`, chooses and fetches its dependencies,
//! and gives a [`Project`](crate::Project) with the texts of all modules. `mosaic_package` does most of it; here are
//!
//! - `load`: the packages together,
//! - `files`: the modules in a source root.

mod files;
mod load;
#[cfg(test)]
mod tests;

pub use load::{LANGUAGES, Loaded, LoadedPackage, Loader, load};
pub use mosaic_package::{
    Dependency, Link, LinkSettings, Lock, LockedVersion, Manifest, Publish, Source, Standards,
    Version, Wcag, read_manifest,
};
