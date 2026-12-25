//! Finding and writing files of source.

use std::collections::hash_map::RandomState;
use std::env;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use mosaic_base::source::is_code;

use crate::workspace::one_path;

/// Every file with code in a folder and the folders in it, sorted. Hidden ones are left out, and `node_modules`.
///
/// Folders that can't be read are given with the reason.
pub fn modules_below(folder: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, io::Error)>) {
    let (mut files, mut problems) = (Vec::new(), Vec::new());
    let mut open = vec![folder.to_owned()];
    while let Some(folder) = open.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) => {
                problems.push((folder, error));
                continue;
            }
        };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let place = entry.path();
            // Links to folders could lead in a circle, so they aren't followed.
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if name.starts_with('.') || is_folder && name == "node_modules" {
                continue;
            }
            if is_folder {
                open.push(place);
            } else if is_code(&name) && place.is_file() {
                files.push(place);
            }
        }
    }
    files.sort();
    problems.sort_by(|a, b| a.0.cmp(&b.0));
    (files, problems)
}

/// A path as messages show it: seen from the current folder, if that isn't far away.
pub fn shown(place: &Path) -> String {
    // In the form that places have, which on Windows isn't the one that the system gives.
    let here = env::current_dir().map(|here| one_path(&here));
    shown_from(place, &here.unwrap_or_default())
}

fn shown_from(place: &Path, here: &Path) -> String {
    let same = place.components().zip(here.components());
    let common = same.take_while(|(a, b)| a == b).count();
    let up = here.components().count() - common;
    let has_common_folder = here
        .components()
        .take(common)
        .any(|part| matches!(part, Component::Normal(_)));
    let path = if place.is_absolute() && up <= 3 && (up == 0 || has_common_folder) {
        let mut path: PathBuf = std::iter::repeat_n("..", up).collect();
        path.extend(place.components().skip(common));
        path
    } else {
        // Without `./` in front.
        let parts = place.components().filter(|part| *part != Component::CurDir);
        parts.collect()
    };
    let path = if path.as_os_str().is_empty() {
        ".".into()
    } else {
        path.to_string_lossy()
    };
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

/// Replaces what is in a file, at once: other programs see the old text or the new one, and never a part of it, also when
/// the power goes out. Links and permissions stay.
///
/// Where no new file can be made next to it, which this needs, the file itself is written.
pub fn replace(place: &Path, text: &[u8]) -> io::Result<()> {
    // What a link leads to is replaced, and not the link.
    let place = fs::canonicalize(place)?;
    let before = fs::metadata(&place)?;
    if before.permissions().readonly() {
        // A new file could take its place all the same, but somebody doesn't want it to change.
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file can only be read",
        ));
    }
    let folder = place.parent().unwrap_or(&place);
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    let number = RandomState::new().build_hasher().finish();
    let new = folder.join(format!(".{name}.{number:x}.tmp"));
    let result = write_new(&new, text, &before).and_then(|()| fs::rename(&new, &place));
    match result {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(&new);
            fs::write(&place, text)
        }
    }
}

fn write_new(place: &Path, text: &[u8], like: &fs::Metadata) -> io::Result<()> {
    let mut file = File::options().write(true).create_new(true).open(place)?;
    file.write_all(text)?;
    fs::set_permissions(place, like.permissions())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // A program that runs as somebody else must not take the file away from its owner.
        let new = file.metadata()?;
        if (new.uid(), new.gid()) != (like.uid(), like.gid()) {
            std::os::unix::fs::fchown(&file, Some(like.uid()), Some(like.gid()))?;
        }
        if like.nlink() > 1 {
            return Err(io::Error::other("the file has other names"));
        }
    }
    file.sync_all()
}

/// The line break that a text uses: that of its first line.
pub fn line_break(text: &str) -> &'static str {
    match text.find('\n') {
        Some(at) if text[..at].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// Gives every line of a text the line break of Windows, if the file around it has them.
pub fn with_breaks(text: &str, line_break: &str) -> String {
    if line_break == "\n" || !text.contains('\n') {
        return text.to_owned();
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    lines.join(line_break)
}

/// Why a file can't be read or written, in words that people know.
pub fn describe(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "it isn't there".into(),
        io::ErrorKind::PermissionDenied => "it isn't allowed".into(),
        io::ErrorKind::ReadOnlyFilesystem => "the disk can only be read".into(),
        io::ErrorKind::StorageFull => "the disk is full".into(),
        _ => {
            let text = error.to_string();
            // `(os error 13)` helps nobody.
            match text.find(" (os error") {
                Some(at) => text[..at].to_lowercase(),
                None => text,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    #[test]
    fn finding_modules() {
        let folder = TestFolder::new(&[
            ("b.mos", ""),
            ("a/z.mos", ""),
            ("a/y.mosaic", ""),
            ("a/note.txt", ""),
            (".hidden/x.mos", ""),
            ("node_modules/x.mos", ""),
            ("c/mosaic.toml", ""),
            ("c/src/m.mos", ""),
        ]);
        let (files, problems) = modules_below(folder.path());
        let inside: Vec<_> = files
            .iter()
            .map(|f| f.strip_prefix(folder.path()).unwrap().to_str().unwrap())
            .map(|f| f.replace('\\', "/"))
            .collect();
        assert_eq!(inside, ["a/y.mosaic", "a/z.mos", "b.mos", "c/src/m.mos"]);
        assert!(problems.is_empty());
        let (_, problems) = modules_below(&folder.join("nowhere"));
        assert_eq!(problems.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn paths_for_people() {
        let shown = |place: &str, here: &str| shown_from(Path::new(place), Path::new(here));
        assert_eq!(
            shown("/home/ana/app/src/a.mos", "/home/ana/app"),
            "src/a.mos"
        );
        assert_eq!(shown("/home/ana/b/c.mos", "/home/ana/app"), "../b/c.mos");
        assert_eq!(shown("/home/ana/app", "/home/ana/app"), ".");
        assert_eq!(shown("/tmp/a.mos", "/home/ana"), "/tmp/a.mos");
        assert_eq!(shown("/tmp/a.mos", "/"), "tmp/a.mos");
        assert_eq!(shown("./a.mos", "/home/ana"), "a.mos");
        assert_eq!(shown("../a.mos", "/home/ana"), "../a.mos");
    }

    #[test]
    fn nothing_is_left_behind() {
        let folder = TestFolder::new(&[("a.mos", "old")]);
        replace(&folder.join("a.mos"), b"new").unwrap();
        assert_eq!(folder.read("a.mos"), "new");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        assert!(replace(&folder.join("b.mos"), b"new").is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let folder = TestFolder::new(&[("a.mos", "old"), ("c.mos", "old")]);
        let place = folder.join("a.mos");
        fs::set_permissions(&place, fs::Permissions::from_mode(0o751)).unwrap();
        symlink("a.mos", folder.join("b.mos")).unwrap();
        replace(&folder.join("b.mos"), b"new").unwrap();
        assert!(folder.join("b.mos").is_symlink());
        assert_eq!(folder.read("a.mos"), "new");
        assert_eq!(fs::metadata(&place).unwrap().mode() & 0o777, 0o751);

        // Another name of the same file must not come to have another text.
        fs::hard_link(folder.join("c.mos"), folder.join("d.mos")).unwrap();
        replace(&folder.join("c.mos"), b"new").unwrap();
        assert_eq!(folder.read("d.mos"), "new");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 4);

        fs::set_permissions(&place, fs::Permissions::from_mode(0o444)).unwrap();
        let error = replace(&place, b"newer").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(folder.read("a.mos"), "new");
    }

    #[test]
    fn breaks_of_lines() {
        assert_eq!(line_break("a\r\nb\n"), "\r\n");
        assert_eq!(line_break("a\nb\r\n"), "\n");
        assert_eq!(line_break("a"), "\n");
        assert_eq!(with_breaks("a\nb\r\nc", "\r\n"), "a\r\nb\r\nc");
        assert_eq!(with_breaks("a\nb", "\n"), "a\nb");
    }
}
