//! The core of the runtime, which is a part of this program and is written into the cache.

use std::path::{Path, PathBuf};

use super::cache::Cache;
use super::error::Error;
use super::hash::Hash;

macro_rules! files {
    ($($name:literal)*) => {
        &[$(($name, include_str!(concat!("../../runtime/", $name)))),*]
    };
}

const FILES: &[(&str, &str)] = files! {
    "include/mosaic.h"
    "include/mosaic/abi.h"
    "include/mosaic/base.h"
    "include/mosaic/card.h"
    "include/mosaic/fn.h"
    "include/mosaic/foreign.h"
    "include/mosaic/inst.h"
    "include/mosaic/java.h"
    "include/mosaic/json.h"
    "include/mosaic/lanes.h"
    "include/mosaic/lanes_n.h"
    "include/mosaic/library.h"
    "include/mosaic/list.h"
    "include/mosaic/map.h"
    "include/mosaic/num.h"
    "include/mosaic/program.h"
    "include/mosaic/str.h"
    "include/mosaic/task.h"
    "include/mosaic/test.h"
    "include/mosaic/view.h"
    "include/mosaic/work.h"
    "src/base.c"
    "src/circles.c"
    "src/each.c"
    "src/foreign.c"
    "src/inst.c"
    "src/json.c"
    "src/library.c"
    "src/list.c"
    "src/map.c"
    "src/moment.c"
    "src/num.c"
    "src/own.h"
    "src/pools.h"
    "src/route.c"
    "src/str.c"
    "src/task.c"
    "src/test.c"
    "src/work.c"
};

/// What a page needs that no system gives there.
const WEB: &[(&str, &str)] = &[
    (
        "web/math.h",
        include_str!("../../../mosaic_rt/web/include/math.h"),
    ),
    (
        "web/stdlib.h",
        include_str!("../../../mosaic_rt/web/include/stdlib.h"),
    ),
    (
        "web/string.h",
        include_str!("../../../mosaic_rt/web/include/string.h"),
    ),
    (
        "web/link.txt",
        include_str!("../../../mosaic_rt/web/link.txt"),
    ),
];

/// All files of the core, by their paths.
pub(super) fn files() -> impl Iterator<Item = (&'static str, &'static str)> {
    FILES.iter().copied()
}

/// The C files of the core.
pub(super) fn sources() -> impl Iterator<Item = &'static str> {
    FILES
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("src/"))
        .filter(|name| name.ends_with(".c"))
}

/// Whether a file of the core is there as it should be.
fn is_there(folder: &Path, (name, text): (&str, &str)) -> bool {
    std::fs::metadata(folder.join(name)).is_ok_and(|file| file.len() == text.len() as u64)
}

/// Writes files of the core into a folder.
fn write<'f>(
    folder: &Path,
    files: impl IntoIterator<Item = &'f (&'f str, &'f str)>,
) -> Result<(), Error> {
    for (name, text) in files {
        let path = folder.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::file(parent, &e))?;
        }
        std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
    }
    Ok(())
}

/// Writes the core, if this version of it isn't there, and gives its folder.
pub(super) fn unpack(cache: &Cache) -> Result<PathBuf, Error> {
    let all = || FILES.iter().chain(WEB);
    let key = Hash::new().all(all().flat_map(|(name, text)| [name.as_bytes(), text.as_bytes()]));
    let folder = cache.path(key, "core");
    // What cleans up old files may leave the folder, or some of its files.
    let gone: Vec<_> = all().filter(|file| !is_there(&folder, **file)).collect();
    if gone.is_empty() {
        return Ok(folder);
    }
    let made = cache.temporary("core");
    write(&made, all())?;
    let mut result = std::fs::rename(&made, &folder);
    if result.is_err() && folder.exists() {
        // Another program may have made it just now, and may be reading files that are there already.
        result = (gone.into_iter())
            .filter(|file| !is_there(&folder, **file))
            .try_for_each(|(name, _)| {
                let path = folder.join(name);
                path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
                std::fs::rename(made.join(name), path)
            });
    }
    _ = std::fs::remove_dir_all(&made);
    result.map_err(|e| Error::file(&folder, &e))?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_cleaned_away_is_written_again() {
        let place = std::env::temp_dir().join(format!("mosaic_core_{}", std::process::id()));
        let cache = Cache::open(&place).unwrap();
        let folder = unpack(&cache).unwrap();
        let is_whole = || FILES.iter().chain(WEB).all(|file| is_there(&folder, *file));
        assert!(is_whole());
        // One file, one that is cut short, all files of a folder, and everything but the folder itself.
        std::fs::remove_file(folder.join("include/mosaic/program.h")).unwrap();
        std::fs::write(folder.join("src/str.c"), "").unwrap();
        assert_eq!(unpack(&cache).unwrap(), folder);
        assert!(is_whole());
        std::fs::remove_dir_all(folder.join("include")).unwrap();
        assert_eq!(unpack(&cache).unwrap(), folder);
        assert!(is_whole());
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(unpack(&cache).unwrap(), folder);
        assert!(is_whole());
        // Nothing else stays behind but the file that says who uses the folder.
        let files = std::fs::read_dir(&place).unwrap().flatten();
        let others = files.filter(|file| file.file_name() != super::super::cache::USED);
        assert_eq!(others.count(), 1);
        std::fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn every_file_of_the_core_is_listed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime");
        let mut there = Vec::new();
        for folder in ["include", "include/mosaic", "src"] {
            for file in std::fs::read_dir(root.join(folder)).unwrap().flatten() {
                if file.path().is_file() {
                    there.push(format!("{folder}/{}", file.file_name().to_str().unwrap()));
                }
            }
        }
        there.sort();
        let mut listed: Vec<_> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
        listed.sort();
        assert_eq!(there, listed);
    }
}
