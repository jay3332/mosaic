//! Packages: what `mosaic.toml` says, versions from Git repositories, and `mosaic.lock`.
//!
//! [`Resolver::packages`] reads the `mosaic.toml` of a package, chooses and fetches its dependencies, and gives all packages
//! of the program with the folders where they are. Chapter 7 of the specification has the rules; the parts are:
//!
//! - `toml`: the part of TOML that `mosaic.toml` and `mosaic.lock` need, with places for errors,
//! - `manifest`: what `mosaic.toml` says,
//! - `version`: versions and their tags,
//! - `resolve`: minimal version selection with major versions side by side,
//! - `graph`: the packages together,
//! - `change`: adding, removing and updating dependencies,
//! - `edit`: what that does with the text of `mosaic.toml`,
//! - `files`: reading and writing `mosaic.toml` and `mosaic.lock`,
//! - `store`: the folder where versions are kept, for all projects of a user,
//! - `git`: getting them from repositories,
//! - `process`: running `git` with limits,
//! - `tree`: which files a version has, and which repositories can't be used,
//! - `lock`: `mosaic.lock`,
//! - `list`: the list where packages are found by name,
//! - `site`: such a list as files on any server, with the packages,
//! - `publish`: writing those files,
//! - `archive`: the files of a version as one of them,
//! - `web`: fetching them.
//!
//! Nothing is fetched while everything that is needed is in the store and `mosaic.lock` agrees.
#![forbid(unsafe_code)]

mod archive;
mod change;
mod edit;
mod files;
mod git;
mod graph;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;
mod list;
mod lock;
mod manifest;
mod names;
mod problem;
mod process;
pub mod publish;
mod resolve;
pub mod sha256;
mod site;
mod store;
#[cfg(test)]
mod tests;
pub mod toml;
pub mod toml_places;
mod tree;
mod version;
mod web;

pub use change::{Change, Changed, NotChanged, Place};
pub use git::Moved;
pub use graph::{Here, Origin, Package, Packages, Resolver, Sources, canonical};
pub use list::{List, Listed, default_files, default_list};
pub use lock::{Lock, LockedVersion};
pub use manifest::{
    AssetFolder, CATEGORIES, Dependency, EDITIONS, Link, LinkSettings, Manifest, PERMISSIONS,
    Publish, RENDERERS, Source, Standards, Wcag, allow_foreign, read_manifest, read_size,
};
pub use names::{is_module_name, is_package_name, snake_case};
pub use problem::Problem;
pub use store::{Files, Needed, Store, default_cache, same_repository};
pub use version::Version;
