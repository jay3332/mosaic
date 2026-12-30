//! A folder with compiled files, named by a hash of everything that they depend on.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use super::error::Error;
use super::hash::Hash;

/// What nobody used for so long is removed.
const OLD: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// What was used only just now may belong to a build that goes on.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// How many bytes the files may have together. The programs are most of it: one for each change of the source.
const MOST: u64 = 1 << 30;
/// The file that says whether a build uses the folder.
pub(super) const USED: &str = "in_use";

pub(super) struct Cache {
    folder: PathBuf,
    /// Shared by all builds that use the folder, until they end. Only who has it alone may remove something: the others may have found a
    /// file and not used it yet. Some file systems have no locks, and there only the time protects what is used.
    users: Option<File>,
}

impl Cache {
    pub(super) fn open(folder: &Path) -> Result<Self, Error> {
        std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, &e))?;
        // Compilers run in other folders.
        let folder = std::path::absolute(folder).map_err(|e| Error::file(folder, &e))?;
        // Windows locks no file that is only open for something to be added.
        let mut options = File::options();
        options.read(true).append(true).create(true);
        let users = options.open(folder.join(USED));
        // This waits while another build removes something.
        let users = users.ok().filter(|file| file.lock_shared().is_ok());
        Ok(Self { folder, users })
    }

    pub(super) fn path(&self, key: Hash, suffix: &str) -> PathBuf {
        self.folder.join(format!("{}.{suffix}", key.name()))
    }

    /// A name that nobody else uses, also no other program at the same time.
    pub(super) fn temporary(&self, suffix: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        self.folder.join(format!(
            "new_{}_{}.{suffix}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    /// Removes what nobody used for a long time, and when the rest is too large, what wasn't used for the longest time. If another build
    /// goes on, it is left to that one. This is the end of what a build does with the folder.
    pub(super) fn clean(self) {
        if let Some(users) = &self.users {
            _ = users.unlock();
            if users.try_lock().is_err() {
                return;
            }
        }
        self.clean_to(MOST, FRESH);
    }

    fn clean_to(&self, most: u64, fresh: Duration) {
        let Ok(files) = std::fs::read_dir(&self.folder) else {
            return;
        };
        let now = SystemTime::now();
        let mut all: Vec<(Duration, u64, PathBuf)> = files
            .flatten()
            .filter_map(|file| {
                if file.file_name() == USED {
                    return None;
                }
                let data = file.metadata().ok()?;
                let age = now
                    .duration_since(data.modified().ok()?)
                    .unwrap_or_default();
                Some((age, data.len(), file.path()))
            })
            .collect();
        all.sort_by_key(|(age, ..)| std::cmp::Reverse(*age));
        let mut size: u64 = all.iter().map(|(_, size, _)| size).sum();
        for (age, bytes, path) in all {
            if age <= OLD && (size <= most || age <= fresh) {
                break;
            }
            let is_gone = if path.is_file() {
                std::fs::remove_file(&path).is_ok()
            } else {
                path.extension()
                    .is_some_and(|suffix| suffix == "rust" || suffix == "swift")
                    && std::fs::remove_dir_all(&path).is_ok()
            };
            size -= if is_gone { bytes } else { 0 };
        }
    }
}

/// Gives a finished file its name. Nobody ever sees a part of one.
pub(super) fn take(made: &Path, name: &Path) -> Result<(), Error> {
    let Err(error) = std::fs::rename(made, name) else {
        return Ok(());
    };
    // Windows doesn't replace a file that another program has open. The name says what it was made of, so that one is the same.
    if cfg!(windows) && name.is_file() {
        _ = std::fs::remove_file(made);
        return Ok(());
    }
    Err(Error::file(name, &error))
}

/// Says that a file is still used.
pub(super) fn touch(file: &Path) {
    if let Ok(file) = std::fs::File::options().append(true).open(file) {
        _ = file.set_modified(SystemTime::now());
    }
}

/// Says that a folder is still used.
pub(super) fn use_folder(folder: &Path) {
    // Its time is that of the last change of what is directly in it.
    let mark = folder.join("used");
    _ = std::fs::remove_file(&mark);
    _ = std::fs::write(mark, "");
}

/// Changes when a file does.
pub(super) fn stamp(file: &Path) -> String {
    match std::fs::metadata(file) {
        Ok(data) => format!(
            "{} {:?}",
            data.len(),
            data.modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        ),
        Err(_) => String::new(),
    }
}

/// Whether no file that an object was made from is newer. `needed` is what `-MF` writes: `x.o: x.c a.h b.h \`, and so on.
pub(super) fn is_current(object: &Path, needed: &Path, source: &str) -> bool {
    let time = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let (Some(made), Ok(text)) = (time(object), std::fs::read_to_string(needed)) else {
        return false;
    };
    let text = text
        .replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .replace("\\ ", "\u{1}");
    let Some((_, files)) = text.split_once(": ") else {
        return false;
    };
    // The source itself is gone: it is written for each run, and its text is a part of the name. It isn't always the first:
    // Clang of LLVM names a file of the SDK before it on macOS.
    files
        .split_whitespace()
        .map(|file| file.replace('\u{1}', " "))
        .filter(|file| file != source)
        .all(|file| time(Path::new(&file)).is_some_and(|t| t <= made))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_used_for_the_longest_time_goes_first() {
        let folder = std::env::temp_dir().join(format!("mosaic_c_clean_{}", std::process::id()));
        let cache = Cache::open(&folder).unwrap();
        let ages = [("a", 1), ("b", 60), ("c", 30), ("d", 40 * 24 * 60)];
        let write = || {
            for (name, minutes) in ages {
                std::fs::write(folder.join(name), [0; 1000]).unwrap();
                let file = std::fs::File::options()
                    .append(true)
                    .open(folder.join(name))
                    .unwrap();
                file.set_modified(SystemTime::now() - Duration::from_secs(60 * minutes))
                    .unwrap();
            }
        };
        let left = |most| {
            write();
            cache.clean_to(most, FRESH);
            ages.map(|(name, _)| name)
                .into_iter()
                .filter(|name| folder.join(name).exists())
                .collect::<String>()
        };
        assert_eq!(left(10_000), "abc");
        assert_eq!(left(2500), "ac");
        assert_eq!(left(0), "a");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn nothing_goes_while_another_build_uses_it() {
        let folder = std::env::temp_dir().join(format!("mosaic_c_users_{}", std::process::id()));
        let (one, other) = (Cache::open(&folder).unwrap(), Cache::open(&folder).unwrap());
        let old = folder.join("old");
        let file = File::create(&old).unwrap();
        file.set_modified(SystemTime::now() - OLD * 2).unwrap();
        one.clean();
        assert!(old.exists());
        other.clean();
        assert!(!old.exists());
        // The next one can use it again.
        Cache::open(&folder).unwrap().clean();
        assert!(folder.join(USED).exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_changed_header_is_noticed() {
        let folder = std::env::temp_dir().join(format!("mosaic_c_cache_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (object, needed, header) =
            (folder.join("x.o"), folder.join("x.d"), folder.join("a b.h"));
        let settings = folder.join("SDKSettings.json");
        std::fs::write(&header, "").unwrap();
        std::fs::write(&settings, "").unwrap();
        std::fs::write(
            &needed,
            format!(
                "x.o: {} \\\n x.c \\\n {}\n",
                settings.display(),
                header.display().to_string().replace(' ', "\\ ")
            ),
        )
        .unwrap();
        std::fs::write(&object, "").unwrap();
        touch(&object);
        assert!(is_current(&object, &needed, "x.c"));
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options()
            .append(true)
            .open(&header)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(!is_current(&object, &needed, "x.c"));
        std::fs::remove_file(&header).unwrap();
        assert!(!is_current(&object, &needed, "x.c"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
