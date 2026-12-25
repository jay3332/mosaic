//! The files that a program reads and writes.

use std::path::{Component, Path, PathBuf};
use std::{fs, io};

use mosaic_interp::platform::FileFailure;

use super::storage::write;

/// Something to do with a file.
#[derive(Clone, Debug)]
pub(super) enum Work {
    Read,
    Write(Vec<u8>),
    Remove,
    List,
}

/// What came out.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Done {
    Bytes(Result<Vec<u8>, FileFailure>),
    Nothing(Result<(), FileFailure>),
    Names(Result<Vec<String>, FileFailure>),
}

fn failure(error: &io::Error) -> FileFailure {
    match error.kind() {
        io::ErrorKind::NotFound => FileFailure::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => FileFailure::Denied,
        _ => FileFailure::Other(error.to_string()),
    }
}

/// Where a file is. A path without a start is one in the folder of the program.
fn place(folder: &Path, path: &str) -> Result<PathBuf, FileFailure> {
    if path.contains('\0') {
        return Err(FileFailure::NotFound);
    }
    Ok(folder.join("files").join(path))
}

fn list(path: &Path, is_root: bool) -> Result<Vec<String>, FileFailure> {
    let entries = match fs::read_dir(path) {
        // The folder of the program is there from the start.
        Err(error) if is_root && error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other.map_err(|error| failure(&error))?,
    };
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    let mut names = names
        .collect::<io::Result<Vec<_>>>()
        .map_err(|error| failure(&error))?;
    names.sort();
    Ok(names)
}

/// Does it. `folder` is that of the program.
pub(super) fn work(folder: &Path, path: &str, work: Work) -> Done {
    let place = place(folder, path);
    let of = |error: io::Error| failure(&error);
    match work {
        Work::Read => Done::Bytes(place.and_then(|place| fs::read(place).map_err(of))),
        Work::Write(bytes) => {
            Done::Nothing(place.and_then(|place| write(&place, &bytes).map_err(of)))
        }
        Work::Remove => Done::Nothing(place.and_then(|place| fs::remove_file(place).map_err(of))),
        Work::List => {
            let is_root = Path::new(path)
                .components()
                .all(|part| part == Component::CurDir);
            Done::Names(place.and_then(|place| list(&place, is_root)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    #[test]
    fn files_of_a_program() {
        let folder = TestFolder::new(&[("outside.txt", "there")]);
        let at = folder.path();
        let names =
            |names: &[&str]| Done::Names(Ok(names.iter().map(|n| (*n).to_owned()).collect()));
        assert_eq!(work(at, "", Work::List), names(&[]));
        assert_eq!(
            work(at, "a", Work::List),
            Done::Names(Err(FileFailure::NotFound))
        );
        assert_eq!(
            work(at, "a/b.txt", Work::Write(b"one".to_vec())),
            Done::Nothing(Ok(()))
        );
        assert_eq!(
            work(at, "a/b.txt", Work::Write(b"two".to_vec())),
            Done::Nothing(Ok(()))
        );
        assert_eq!(
            work(at, "a/b.txt", Work::Read),
            Done::Bytes(Ok(b"two".to_vec()))
        );
        assert_eq!(work(at, ".", Work::List), names(&["a"]));
        assert_eq!(work(at, "a", Work::List), names(&["b.txt"]));
        assert_eq!(work(at, "a/b.txt", Work::Remove), Done::Nothing(Ok(())));
        assert_eq!(
            work(at, "a/b.txt", Work::Read),
            Done::Bytes(Err(FileFailure::NotFound))
        );
        // The whole path of a file outside.
        let outside = folder.join("outside.txt");
        assert_eq!(
            work(at, outside.to_str().unwrap(), Work::Read),
            Done::Bytes(Ok(b"there".to_vec()))
        );
        assert_eq!(
            work(at, "a\0b", Work::Read),
            Done::Bytes(Err(FileFailure::NotFound))
        );
    }
}
