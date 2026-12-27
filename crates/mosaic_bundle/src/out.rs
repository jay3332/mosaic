//! Puts what was made at its place in one step. When a run is stopped or the disk is full, what was there before is still whole.

use crate::Error;
use crate::tool::random;
use crate::tree::{Tree, make_program};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A name for something that isn't finished, in the folder where it will be.
pub(crate) fn part(folder: &Path) -> Result<PathBuf, Error> {
    Ok(folder.join(format!(".mosaic-{}.part", random()?)))
}

fn remove(path: &Path) {
    let once = || match path.is_dir() && !path.is_symlink() {
        true => std::fs::remove_dir_all(path),
        false => std::fs::remove_file(path),
    };
    for _ in 0..100 {
        _ = once();
        // On Windows, a scanner for viruses has new files open for a moment, and then they can't be removed. Those that can stay in their folder
        // until the last one closes them, so what was said about them doesn't say whether the folder is gone.
        let is_gone = matches!(path.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound);
        if is_gone || !cfg!(windows) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Runs that were stopped leave their parts. After a day, nobody is working on them any more.
pub(crate) fn clean(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_old = || {
            let time = entry.metadata().and_then(|m| m.modified()).ok()?;
            Some(time.elapsed().ok()? > Duration::from_secs(24 * 3600))
        };
        if name.starts_with(".mosaic-") && name.ends_with(".part") && is_old() == Some(true) {
            remove(&entry.path());
        }
    }
}

/// Writes a file, or replaces it. A link is replaced itself, and not what it leads to.
pub(crate) fn file(path: &Path, data: &[u8], is_program: bool) -> Result<(), Error> {
    let folder = path.parent().unwrap_or(Path::new(""));
    clean(folder);
    let part = part(folder)?;
    let written = std::fs::write(&part, data)
        .and_then(|()| make_program(&part, is_program))
        .and_then(|()| std::fs::rename(&part, path));
    written.map_err(|e| {
        remove(&part);
        Error::file(path, e)
    })
}

/// Writes a folder, or replaces it when `check` allows that.
pub(crate) fn folder(
    path: &Path,
    tree: &Tree,
    check: impl Fn(&Path) -> Result<(), Error>,
) -> Result<(), Error> {
    let folder = path.parent().unwrap_or(Path::new(""));
    clean(folder);
    let new = part(folder)?;
    let done = tree.write(&new).and_then(|()| put(path, &new, check));
    if done.is_err() {
        remove(&new);
    }
    done
}

fn put(path: &Path, new: &Path, check: impl Fn(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let mut left = Vec::new();
    let done = try_to_put(path, new, check, &mut left);
    for old in left {
        // If nothing new is there, what was there before may be all that somebody has.
        if done.is_ok() || std::fs::rename(&old, path).is_err() && path.exists() {
            remove(&old);
        }
    }
    done
}

/// `left` gets what was at the place and is now beside it: it couldn't go back, because another run had put something there and moved it
/// away again.
fn try_to_put(
    path: &Path,
    new: &Path,
    check: impl Fn(&Path) -> Result<(), Error>,
    left: &mut Vec<PathBuf>,
) -> Result<(), Error> {
    let mut tries = 0;
    loop {
        tries += 1;
        if let Err(error) = check(path) {
            // Another run may just have moved it.
            match path.exists() || tries == 100 {
                true => return Err(error),
                false => continue,
            }
        }
        let old = part(path.parent().unwrap_or(Path::new("")))?;
        let had_one = match std::fs::rename(path, &old) {
            Ok(()) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            // On Windows, nobody else may have something in it open.
            Err(_) if tries < 20 => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => return Err(Error::file(path, e)),
        };
        let done = std::fs::rename(new, path);
        // Back again, unless another run has put its own there.
        let is_back = had_one && done.is_err() && std::fs::rename(&old, path).is_ok();
        if had_one && !is_back {
            match done.is_ok() || path.exists() {
                true => remove(&old),
                false => left.push(old),
            }
        }
        match done {
            // Another run was faster. Its result can be gone again by now.
            Err(e)
                if tries < 100
                    && (path.exists()
                        || matches!(
                            e.kind(),
                            ErrorKind::AlreadyExists | ErrorKind::DirectoryNotEmpty
                        )) => {}
            done => return done.map_err(|e| Error::file(path, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Folder;

    fn names(folder: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_is_replaced_whole_or_not_at_all() {
        let folder = Folder::new().unwrap();
        let path = folder.path().join("x.deb");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("own"), b"1").unwrap();
        file(&path, b"new", false).unwrap_err();
        assert_eq!(names(folder.path()), ["x.deb"]);
        assert_eq!(names(&path), ["own"]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let (link, other) = (folder.path().join("link"), folder.path().join("other"));
            std::fs::write(&other, b"precious").unwrap();
            std::os::unix::fs::symlink(&other, &link).unwrap();
            for (is_program, mode) in [(true, 0o755), (false, 0o644)] {
                file(&link, b"new", is_program).unwrap();
                let found = std::fs::symlink_metadata(&link).unwrap();
                assert_eq!(found.permissions().mode() & 0o777, mode);
            }
            assert_eq!(std::fs::read(&other).unwrap(), b"precious");
            assert_eq!(names(folder.path()), ["link", "other", "x.deb"]);
        }
    }

    #[test]
    fn a_folder_is_replaced_whole_or_not_at_all() {
        let outer = Folder::new().unwrap();
        let path = outer.path().join("A.app");
        let tree = |name: &str| {
            let mut tree = Tree::default();
            tree.file("a/first", "1");
            tree.file(name, "2");
            tree
        };
        let all = |_: &Path| Ok(());
        folder(&path, &tree("b"), all).unwrap();
        assert_eq!(names(&path), ["a", "b"]);
        // No system has a name of this length.
        folder(&path, &tree(&"c".repeat(300)), all).unwrap_err();
        let no = |path: &Path| Err(Error::file(path, ErrorKind::AlreadyExists.into()));
        folder(&path, &tree("c"), no).unwrap_err();
        assert_eq!(names(&path), ["a", "b"]);
        folder(&path, &tree("c"), all).unwrap();
        assert_eq!(names(&path), ["a", "c"]);
        assert_eq!(names(outer.path()), ["A.app"]);
    }

    #[test]
    fn runs_at_the_same_time_do_not_disturb_each_other() {
        let outer = Folder::new().unwrap();
        let path = outer.path().join("A.app");
        let mut tree = Tree::default();
        for i in 0..20 {
            tree.file(format!("a/{i}"), "1");
        }
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..50 {
                        folder(&path, &tree, |_| Ok(())).unwrap();
                    }
                });
            }
        });
        assert_eq!(names(outer.path()), ["A.app"]);
        assert_eq!(names(&path.join("a")).len(), 20);
    }

    #[test]
    fn only_old_parts_are_removed() {
        let folder = Folder::new().unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(48 * 3600);
        for name in [".mosaic-1.part", ".mosaic-2.part", "own.part"] {
            let made = std::fs::File::create(folder.path().join(name)).unwrap();
            if name != ".mosaic-2.part" {
                made.set_modified(old).unwrap();
            }
        }
        file(&folder.path().join("x"), b"", false).unwrap();
        assert_eq!(names(folder.path()), [".mosaic-2.part", "own.part", "x"]);
    }
}
