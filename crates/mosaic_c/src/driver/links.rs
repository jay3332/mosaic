//! C libraries of a program: where their headers and files are, as `[link.x]` in `mosaic.toml` says.

use std::path::{Path, PathBuf};

use super::compiler::Compiler;
use crate::target::System;

/// Where the C libraries of a program are.
#[derive(Clone, Default, Debug)]
pub struct Links {
    /// Folders with headers.
    pub include: Vec<PathBuf>,
    /// Folders with libraries.
    pub folders: Vec<PathBuf>,
    /// C files that become a part of the program.
    pub sources: Vec<PathBuf>,
    /// Libraries that the `sources` are: the linker doesn't look for them.
    pub compiled: Vec<String>,
    /// Libraries that become a part of the program, instead of being loaded when it starts.
    pub inside: Vec<String>,
}

/// What `mosaic.toml` says about one library, with what it adds for the target.
#[derive(Clone, Copy, Default, Debug)]
pub struct Link<'a> {
    /// The name after `link`.
    pub library: &'a str,
    /// `include`
    pub include: &'a [String],
    /// `folders`
    pub folders: &'a [String],
    /// `sources`
    pub sources: &'a [String],
    /// `static`
    pub is_static: Option<bool>,
}

impl Links {
    /// Nothing but what the system has.
    pub const NONE: Self = Self {
        include: Vec::new(),
        folders: Vec::new(),
        sources: Vec::new(),
        compiled: Vec::new(),
        inside: Vec::new(),
    };

    /// Adds a library of the package in this folder.
    pub fn add(&mut self, package: &Path, link: &Link) {
        let paths = |all: &[String]| -> Vec<PathBuf> {
            let paths = all.iter().map(|path| package.join(path));
            // Compilers run in other folders.
            paths
                .map(|path| std::path::absolute(&path).unwrap_or(path))
                .collect()
        };
        self.include.extend(paths(link.include));
        self.folders.extend(paths(link.folders));
        self.sources.extend(paths(link.sources));
        if !link.sources.is_empty() {
            self.compiled.push(link.library.to_owned());
        } else if link.is_static == Some(true) {
            self.inside.push(link.library.to_owned());
        }
    }

    /// The argument for the linker that adds a library. `None` when there is nothing to look for.
    pub(super) fn argument(&self, compiler: &Compiler, name: &str) -> Option<String> {
        if self.compiled.iter().any(|other| other == name) {
            return None;
        }
        if !self.inside.iter().any(|other| other == name) {
            return Some(compiler.link_library(name));
        }
        let file = compiler.archive(name);
        let mut there = self.folders.iter().map(|folder| folder.join(&file));
        if let Some(path) = there.find(|path| path.is_file()) {
            return Some(path.to_string_lossy().into_owned());
        }
        // Only these linkers know a way to ask for it among the libraries of the system.
        let has_way = matches!(
            compiler.target.system,
            System::Linux { .. } | System::Android | System::Windows { gnu: true }
        );
        Some(if has_way {
            format!("-l:{file}")
        } else {
            compiler.link_library(name)
        })
    }
}
