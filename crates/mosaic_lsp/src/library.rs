//! Documents of the standard library, which is a part of the program and not on the disk.

use std::fs;
use std::path::{Path, PathBuf};

use crate::uri;

/// How the client gets to see files of the library.
#[derive(Clone, Debug)]
pub enum Library {
    /// It asks for their texts by address.
    Asked,
    /// They are written to this folder, where nobody should change them.
    Written(PathBuf),
}

impl Library {
    /// Files in the folder that the system has for such things. The version keeps different libraries apart.
    pub fn in_cache(cache: &Path, version: &str) -> Self {
        let folder = cache.join(format!("std-{version}"));
        // Links in the path would give one file two addresses.
        let _ = fs::create_dir_all(&folder);
        Self::Written(fs::canonicalize(&folder).unwrap_or(folder))
    }

    /// The address of a file, which is shown as `std/ui/button.mos`. Files that can't be written have none.
    pub fn uri(&self, shown: &str, text: &str) -> Option<String> {
        match self {
            Self::Asked => Some(uri::of_std(shown)),
            Self::Written(folder) => {
                let inside = shown.strip_prefix("std/").unwrap_or(shown);
                let place = inside
                    .split('/')
                    .fold(folder.clone(), |f, part| f.join(part));
                write(&place, text).then(|| uri::of_path(&place))
            }
        }
    }

    /// The shown path of a file of the library, for its address.
    pub fn shown(&self, uri: &str) -> Option<String> {
        if let Some(shown) = uri::to_std(uri) {
            return Some(shown);
        }
        let Self::Written(folder) = self else {
            return None;
        };
        let place = uri::to_path(uri)?;
        let inside = place.strip_prefix(folder).ok()?;
        let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
        Some(format!("std/{}", parts.join("/")))
    }
}

/// Makes sure that a file has a text, and says whether it has.
fn write(place: &Path, text: &str) -> bool {
    if fs::read(place).is_ok_and(|old| old == text.as_bytes()) {
        return true;
    }
    let Some(folder) = place.parent() else {
        return false;
    };
    // Another server can do the same at this moment, so nobody may see half a file.
    let new = place.with_extension(format!("{}.tmp", std::process::id()));
    let done = fs::create_dir_all(folder)
        .and_then(|()| fs::write(&new, text))
        .and_then(|()| {
            let mut rights = fs::metadata(&new)?.permissions();
            rights.set_readonly(true);
            fs::set_permissions(&new, rights)
        })
        .and_then(|()| fs::rename(&new, place));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done.is_ok()
}
