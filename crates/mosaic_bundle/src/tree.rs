//! Files as they will be in a package.

use crate::program::{Elf, u32_at};
use crate::{Error, Part};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) enum Node {
    File { data: Vec<u8>, is_program: bool },
    Link(String),
}

/// Files by their paths, with `/` between the parts. Folders follow from them.
#[derive(Default)]
pub(crate) struct Tree(pub BTreeMap<String, Node>);

impl Tree {
    pub fn file(&mut self, path: impl Into<String>, data: impl Into<Vec<u8>>) {
        let data = data.into();
        let is_program = false;
        self.0.insert(path.into(), Node::File { data, is_program });
    }

    pub fn program(&mut self, path: impl Into<String>, data: impl Into<Vec<u8>>) {
        let data = data.into();
        let is_program = true;
        self.0.insert(path.into(), Node::File { data, is_program });
    }

    /// A file that the app brings, which can be a program too. Its content says so, because Windows has no other mark for it.
    pub fn given(&mut self, path: impl Into<String>, data: Vec<u8>) {
        let is_program = is_program(&data);
        self.0.insert(path.into(), Node::File { data, is_program });
    }

    pub fn link(&mut self, path: impl Into<String>, to: impl Into<String>) {
        self.0.insert(path.into(), Node::Link(to.into()));
    }

    pub fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<Part> = self
            .0
            .iter()
            .filter_map(|(name, node)| match node {
                Node::File { data, .. } => Some(Part {
                    name: name.clone(),
                    size: data.len() as u64,
                }),
                Node::Link(_) => None,
            })
            .collect();
        parts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        parts
    }

    /// All folders, each after the one that it is in.
    pub fn folders(&self) -> Vec<String> {
        let mut folders = std::collections::BTreeSet::new();
        for path in self.0.keys() {
            folders.extend(path.match_indices('/').map(|(i, _)| path[..i].to_owned()));
        }
        folders.into_iter().collect()
    }

    /// Writes everything below a folder, which must not exist yet. What the user allows for new files doesn't count, because others get this.
    pub fn write(&self, to: &Path) -> Result<(), Error> {
        let folders = self.folders();
        for path in std::iter::once(to.to_owned()).chain(folders.iter().map(|f| to.join(f))) {
            std::fs::create_dir(&path)
                .and_then(|()| make_program(&path, true))
                .map_err(|e| Error::file(&path, e))?;
        }
        for (name, node) in &self.0 {
            let path = to.join(name);
            match node {
                Node::File { data, is_program } => {
                    std::fs::write(&path, data)
                        .and_then(|()| make_program(&path, *is_program))
                        .map_err(|e| Error::file(&path, e))?;
                }
                // Only disk images and packages have links, and those aren't written like this.
                Node::Link(_) => {}
            }
        }
        Ok(())
    }
}

/// Scripts, and programs for Linux and macOS. Libraries of Linux and macOS begin in the same way, and aren't run.
fn is_program(data: &[u8]) -> bool {
    let is_mach_o = |data: &[u8]| {
        matches!(data, [0xce | 0xcf, 0xfa, 0xed, 0xfe, ..]) && u32_at(data, 12) == Some(2)
    };
    match data {
        [b'#', b'!', ..] => true,
        [0x7f, b'E', b'L', b'F', ..] => Elf::new(data).is_some_and(|e| e.is_program()),
        // For several processors. Classes of Java begin like this too, and don't lead to a program.
        [0xca, 0xfe, 0xba, 0xbe, ..] => {
            let first = u32_at(data, 16).map(|at| at.swap_bytes() as usize);
            first.and_then(|at| data.get(at..)).is_some_and(is_mach_o)
        }
        _ => is_mach_o(data),
    }
}

/// Gives a file the rights that it has in packages. Folders have those of programs.
#[cfg(unix)]
pub(crate) fn make_program(path: &Path, is_program: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if is_program { 0o755 } else { 0o644 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
pub(crate) fn make_program(_: &Path, _: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_their_content() {
        let elf = |kind: u8, entry: u8, starter: &str| {
            let sample = crate::program::sample::Sample {
                starter,
                ..Default::default()
            };
            let mut data = sample.file();
            (data[16], data[24]) = (kind, entry);
            data
        };
        let mach_o = |kind: u8| {
            let mut data = vec![0; 32];
            data[..4].copy_from_slice(b"\xcf\xfa\xed\xfe");
            data[12] = kind;
            data
        };
        let universal = |kind: u8| {
            let mut data = b"\xca\xfe\xba\xbe\0\0\0\x01\x01\0\0\x0c\0\0\0\0\0\0\0\x1c".to_vec();
            data.resize(28, 0);
            data.extend(mach_o(kind));
            data
        };
        for (i, program) in [
            b"#!/bin/sh\n".to_vec(),
            elf(2, 1, ""),
            elf(3, 0, "/lib64/ld-linux-x86-64.so.2"),
            // Static, for any place in memory.
            elf(3, 1, ""),
            mach_o(2),
            universal(2),
        ]
        .iter()
        .enumerate()
        {
            assert!(is_program(program), "{i}");
        }
        for (i, other) in [
            Vec::new(),
            b"# !".to_vec(),
            b"MZ".to_vec(),
            elf(3, 0, ""),
            mach_o(6),
            universal(6),
            b"\xca\xfe\xba\xbe\0\0\0\x34\0\x10\x0a\0\x02\0\x03\x07\0\x04\x0c\0".to_vec(),
        ]
        .iter()
        .enumerate()
        {
            assert!(!is_program(other), "{i}");
        }
    }
}
