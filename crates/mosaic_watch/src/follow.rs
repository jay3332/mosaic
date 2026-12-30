//! Which folders have to be followed so that every change of a place is told.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::{Place, is_hidden};

/// More links than this on the way to a file lead in a circle. Linux has the same limit.
const LINKS: usize = 40;

/// What follows the folders. It hears of each before anything in it is looked at, so nothing is lost in between.
pub(crate) trait Follow {
    /// The entry with this name matters, whether it is there or not: it is `place`, or a link or a missing folder on the way to it.
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place);
    /// This folder is on the way to a place, which is somewhere else if the folder gets another name.
    fn above(&mut self, folder: &Path);
    /// Everything in this folder matters, which is told as if the folder were at `place`. Folders below it come in calls of their own.
    fn inside(&mut self, folder: &Path, place: &Place, is_top: bool);
}

/// Follows everything that a place depends on.
pub(crate) fn follow(place: &Place, by: &mut impl Follow) {
    let whole = std::path::absolute(&place.path).unwrap_or_else(|_| place.path.clone());
    let (root, rest) = split(&whole);
    if let Some(folder) = lead(root, rest, place, by) {
        below(folder, place, by);
    }
}

/// The root of a path, and the names after it, the first one last.
fn split(path: &Path) -> (PathBuf, Vec<OsString>) {
    let mut root = PathBuf::new();
    let mut names = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => root.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::Normal(_) => names.push(part.as_os_str().to_owned()),
        }
    }
    names.reverse();
    (root, names)
}

/// What is at a path, without following a link.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Nothing,
    File,
    Folder,
    Link,
}

fn kind(path: &Path) -> Kind {
    match fs::symlink_metadata(path) {
        Err(_) => Kind::Nothing,
        Ok(data) if data.is_symlink() => Kind::Link,
        Ok(data) if data.is_dir() => Kind::Folder,
        Ok(_) => Kind::File,
    }
}

/// Goes from a folder without links along these names, the last one first. Gives the folder that is at the end, if there is one.
fn lead(
    mut folder: PathBuf,
    mut rest: Vec<OsString>,
    place: &Place,
    by: &mut impl Follow,
) -> Option<PathBuf> {
    let mut links = 0;
    while let Some(name) = rest.pop() {
        if name == ".." {
            folder.pop();
            continue;
        }
        let path = folder.join(&name);
        if !rest.is_empty() && kind(&path) == Kind::Folder {
            by.above(&path);
            folder = path;
            continue;
        }
        by.entry(&folder, &name, place);
        // Only now, because before that nobody would have told what happens to it.
        match kind(&path) {
            Kind::Folder => {
                by.above(&path);
                folder = path;
            }
            Kind::Link => {
                links += 1;
                let target = fs::read_link(&path).ok().filter(|_| links <= LINKS)?;
                let (root, names) = split(&target);
                if target.has_root() {
                    folder.push(root);
                }
                rest.extend(names);
            }
            Kind::File | Kind::Nothing => return None,
        }
    }
    Some(folder)
}

/// Follows everything below a folder. Links to files are followed, and links to folders aren't, because they could lead in a circle.
pub(crate) fn below(folder: PathBuf, place: &Place, by: &mut impl Follow) {
    let mut open = vec![(folder, place.clone())];
    let mut is_top = true;
    while let Some((folder, place)) = open.pop() {
        by.inside(&folder, &place, std::mem::take(&mut is_top));
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if is_hidden(&name) || kind.is_file() {
                continue;
            }
            let there = Place {
                path: place.path.join(&name),
                counts: place.counts,
            };
            if kind.is_dir() {
                open.push((folder.join(name), there));
            } else if kind.is_symlink() && (there.counts)(&there.path) {
                lead(folder.clone(), vec![name], &there, by);
            }
        }
    }
}
