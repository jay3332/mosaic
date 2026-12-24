//! Whole files, read and written on another thread, one after the other.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::abi::{List, Op, TextRef};
use crate::core::borrow;
use crate::ops::{Answer, FileProblem, start_in_order};

impl From<io::Error> for FileProblem {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::Denied,
            _ => Self::Failed(error.to_string()),
        }
    }
}

/// Writes a file in one step: whoever reads it finds the old content or the new one, also after a crash.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // A link stays one, and so do the permissions of the file that it leads to.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}-{number}.new", std::process::id()));
    let new = path.with_file_name(name);
    let write = || {
        let mut file = fs::File::create(&new)?;
        file.write_all(bytes)?;
        if let Ok(old) = fs::metadata(path) {
            // Where that isn't allowed, a file with the usual ones is better than none.
            let _ = file.set_permissions(old.permissions());
        }
        file.sync_all()
    };
    write()
        .and_then(|()| fs::rename(&new, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
}

/// Where a file is. A path without a start is one in the folder of the app.
fn place(path: &str) -> Result<PathBuf, FileProblem> {
    if path.contains('\0') {
        return Err(FileProblem::NotFound);
    }
    let path = Path::new(path);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let folder = super::folder::of_app().ok_or(FileProblem::NotFound)?;
    Ok(folder.join("files").join(path))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), FileProblem> {
    if let Some(folder) = path.parent() {
        super::folder::make(folder)?;
    }
    Ok(replace(path, bytes)?)
}

fn list(path: &Path, is_root: bool) -> Result<Vec<String>, FileProblem> {
    let entries = match fs::read_dir(path) {
        // The folder of the app is there from the start.
        Err(error) if is_root && error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let mut names = Vec::new();
    for entry in entries {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

/// A picture that comes with the program, or a file of the app.
pub(crate) fn read_asset(path: &str) -> Result<Vec<u8>, String> {
    if Path::new(path).is_absolute() {
        return fs::read(path).map_err(|error| error.to_string());
    }
    let beside = std::env::current_exe().ok();
    let beside = beside.as_deref().and_then(Path::parent);
    // Bundles on macOS have it in a folder of their own.
    let folders = ["", "assets", "../Resources"].map(|name| beside.map(|folder| folder.join(name)));
    let mut all = folders.into_iter().flatten().chain([PathBuf::new()]);
    all.find_map(|folder| fs::read(folder.join(path)).ok())
        .ok_or_else(|| "there is no such file".to_owned())
}

/// Files that the user has chosen, with their names.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn read_all(paths: &[PathBuf]) -> Vec<(String, Vec<u8>)> {
    let read = |path: &PathBuf| match fs::read(path) {
        Ok(data) => {
            let name = path.file_name().unwrap_or_default();
            Some((name.to_string_lossy().into_owned(), data))
        }
        Err(why) => {
            let message = format!("{} can't be read: {why}", path.display());
            crate::stop::warn("files.failed", &message);
            None
        }
    };
    paths.iter().filter_map(read).collect()
}

/// `files.read`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_read(op: *mut Op, path: TextRef) {
    // SAFETY: the caller promises it.
    let path = place(unsafe { borrow(path) });
    start_in_order(op, move || {
        let read = || {
            let bytes = fs::read(path?)?;
            String::from_utf8(bytes)
                .map_err(|_| FileProblem::Failed("The file isn't text in UTF-8".to_owned()))
        };
        Answer::FileText(read())
    });
}

/// `files.read_bytes`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_read_bytes(op: *mut Op, path: TextRef) {
    // SAFETY: the caller promises it.
    let path = place(unsafe { borrow(path) });
    start_in_order(op, move || {
        let read = || Ok(fs::read(path?)?);
        Answer::FileBytes(read())
    });
}

fn start_write(op: *mut Op, path: &str, bytes: Vec<u8>) {
    let path = place(path);
    start_in_order(op, move || {
        Answer::FileDone(path.and_then(|path| write(&path, &bytes)))
    });
}

/// `files.write`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_write(op: *mut Op, path: TextRef, text: TextRef) {
    // SAFETY: the caller promises it.
    let (path, text) = unsafe { (borrow(path), borrow(text)) };
    start_write(op, path, text.as_bytes().to_vec());
}

/// `files.write_bytes`
///
/// # Safety
/// `path` is a string of the program, and `data` a list of its bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_write_bytes(op: *mut Op, path: TextRef, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let (path, data) = unsafe { (borrow(path), List::items(data)) };
    start_write(op, path, data.to_vec());
}

/// `files.remove`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_remove(op: *mut Op, path: TextRef) {
    // SAFETY: the caller promises it.
    let path = place(unsafe { borrow(path) });
    start_in_order(op, move || {
        let remove = || Ok(fs::remove_file(path?)?);
        Answer::FileDone(remove())
    });
}

/// `files.list`
///
/// # Safety
/// `folder` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_list(op: *mut Op, folder: TextRef) {
    // SAFETY: the caller promises it.
    let folder = unsafe { borrow(folder) };
    let is_root = Path::new(folder)
        .components()
        .all(|part| part == std::path::Component::CurDir);
    let path = place(folder);
    start_in_order(op, move || {
        Answer::FileNames(path.and_then(|path| list(&path, is_root)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_in_one_step() {
        let folder = std::env::temp_dir().join(format!("mosaic-files-{}", std::process::id()));
        let path = folder.join("deep/er/note.txt");
        assert_eq!(list(&folder, true), Ok(Vec::new()));
        assert_eq!(list(&folder, false), Err(FileProblem::NotFound));
        write(&path, b"one").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let link = folder.join("link");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            write(&link, b"two").unwrap();
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(fs::read(&path).unwrap(), b"two");
        }
        write(&path, b"three").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert_eq!(list(path.parent().unwrap(), false).unwrap(), ["note.txt"]);
        // It can't take the place of a folder, and leaves nothing behind.
        assert!(write(&folder.join("deep"), b"x").is_err());
        assert_eq!(list(&folder.join("deep"), false).unwrap(), ["er"]);
        fs::remove_dir_all(folder).unwrap();
    }
}
