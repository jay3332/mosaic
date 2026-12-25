//! The core of the runtime, which is a part of this program and is written into the cache.

use std::path::PathBuf;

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
    "include/mosaic/fn.h"
    "include/mosaic/foreign.h"
    "include/mosaic/inst.h"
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
    "src/pools.h"
    "src/route.c"
    "src/str.c"
    "src/task.c"
    "src/test.c"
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

/// The C files of the core.
pub(super) fn sources() -> impl Iterator<Item = &'static str> {
    FILES
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("src/"))
        .filter(|name| name.ends_with(".c"))
}

/// Writes the core, if this version of it isn't there, and gives its folder.
pub(super) fn unpack(cache: &Cache) -> Result<PathBuf, Error> {
    let key = Hash::new()
        .all((FILES.iter().chain(WEB)).flat_map(|(name, text)| [name.as_bytes(), text.as_bytes()]));
    let folder = cache.path(key, "core");
    // Whoever tidies up caches can take files and leave the folder, so this asks for each of them.
    let missing = || {
        let names = FILES.iter().chain(WEB).map(|(name, _)| *name);
        names.filter(|name| !folder.join(name).is_file())
    };
    if missing().next().is_none() {
        return Ok(folder);
    }
    let made = cache.temporary("core");
    for (name, text) in FILES.iter().chain(WEB) {
        let path = made.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::file(parent, &e))?;
        }
        std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
    }
    if let Err(error) = std::fs::rename(&made, &folder) {
        // The folder is there: another program made it just now, or it lacks files.
        for name in missing() {
            let path = folder.join(name);
            _ = path.parent().map(std::fs::create_dir_all);
            _ = std::fs::rename(made.join(name), path);
        }
        _ = std::fs::remove_dir_all(&made);
        if missing().next().is_some() {
            return Err(Error::file(&folder, &error));
        }
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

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
