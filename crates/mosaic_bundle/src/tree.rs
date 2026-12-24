//! Files as they will be in a package.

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

/// Scripts, and programs and libraries for Linux and macOS.
fn is_program(data: &[u8]) -> bool {
    match data {
        [b'#', b'!', ..] | [0x7f, b'E', b'L', b'F', ..] => true,
        [0xce | 0xcf, 0xfa, 0xed, 0xfe, ..] => true,
        // For several processors. Classes of Java begin like this too, and have a version here, which is above 44.
        [0xca, 0xfe, 0xba, 0xbe | 0xbf, 0, 0, 0, count, ..] => *count < 20,
        _ => false,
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

/// Removes a folder that an earlier run has made, which `mark` in it shows. Anything else stays, and is an error.
pub(crate) fn clear(folder: &Path, mark: &str) -> Result<(), Error> {
    if !folder.exists() {
        return Ok(());
    }
    if !folder.join(mark).exists() {
        let why = "is there already and isn't a package, so it is not replaced";
        return Err(Error::file(
            folder,
            std::io::Error::new(std::io::ErrorKind::AlreadyExists, why),
        ));
    }
    std::fs::remove_dir_all(folder).map_err(|e| Error::file(folder, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_their_content() {
        for program in [
            &b"#!/bin/sh\n"[..],
            b"\x7fELF\x02",
            b"\xcf\xfa\xed\xfe\x0c",
            b"\xca\xfe\xba\xbe\0\0\0\x02\x01",
        ] {
            assert!(is_program(program), "{program:?}");
        }
        for other in [
            &b""[..],
            b"#",
            b"# !",
            b"MZ",
            b"\xca\xfe\xba\xbe\0\0\0\x34\0",
        ] {
            assert!(!is_program(other), "{other:?}");
        }
    }
}
