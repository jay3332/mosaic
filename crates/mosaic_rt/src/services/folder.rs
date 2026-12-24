//! Where the app keeps its things.

use std::fs::DirBuilder;
use std::io;
use std::path::{Path, PathBuf};

use crate::abi::c_text;
use crate::runtime::with;

/// The name of the app as a folder: nothing that could lead elsewhere.
fn folder_name(id: &str) -> String {
    let name: String = id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = name.trim_matches('.');
    if name.is_empty() {
        "mosaic-app".to_owned()
    } else {
        name.to_owned()
    }
}

/// The folder where the system wants the data of all apps of this user, or on phones of this one.
fn base() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    #[cfg(windows)]
    return var("APPDATA").map(PathBuf::from);
    #[cfg(target_vendor = "apple")]
    return var("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(target_os = "android")]
    return super::android::files_folder().or_else(|| var("HOME").map(PathBuf::from));
    #[cfg(target_family = "wasm")]
    return var("HOME").map(PathBuf::from);
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    {
        let own = var("XDG_DATA_HOME").map(PathBuf::from);
        own.filter(|path| path.is_absolute())
            .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    }
}

/// The folder of the app. It may not exist yet.
pub(crate) fn of_app() -> Option<PathBuf> {
    // SAFETY: the program has a C string there, or null.
    let (data, id) = with(|rt| (rt.data.clone(), unsafe { c_text(rt.app.id) }));
    data.or_else(|| std::env::var_os("MOSAIC_DATA").map(PathBuf::from))
        .or_else(|| Some(base()?.join(folder_name(id))))
}

/// Makes a folder of the app with all around it that isn't there yet. Other users of the computer can't look into new ones.
pub(crate) fn make(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside() {
        assert_eq!(folder_name("org.example.notes"), "org.example.notes");
        assert_eq!(folder_name("../../etc"), "_.._etc");
        assert_eq!(folder_name("a/b\\c:d"), "a_b_c_d");
        assert_eq!(folder_name(".."), "mosaic-app");
        assert_eq!(folder_name("Übung 1"), "Übung_1");
    }
}
