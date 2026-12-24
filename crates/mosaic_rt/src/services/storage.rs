//! Texts by key that stay when the program has ended.
//!
//! They are one file to which changes are only added, so that a change takes one short write, whatever else is kept. Each record says how long
//! it is and has a checksum: after a crash in the middle of a write everything before it is still there. When most of the file is about texts
//! that aren't there any more, it is written anew.

#[cfg(not(target_family = "wasm"))]
use std::collections::BTreeMap;
#[cfg(not(target_family = "wasm"))]
use std::fs::{self, File, OpenOptions};
#[cfg(not(target_family = "wasm"))]
use std::io::{self, Write};
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

use crate::abi::TextRef;
use crate::core::{borrow, give_new};
#[cfg(not(target_family = "wasm"))]
use crate::runtime::with;

/// What a file of these begins with.
#[cfg(not(target_family = "wasm"))]
const MAGIC: &[u8; 8] = b"mosaic1\n";
/// In place of the length of a text: the key is gone.
#[cfg(not(target_family = "wasm"))]
const REMOVED: u32 = u32::MAX;
/// Bytes of a record before its key: checksum, length of the key, length of the text.
#[cfg(not(target_family = "wasm"))]
const HEAD: usize = 12;
/// Texts that are gone may take as much as those that are there, and this.
#[cfg(not(target_family = "wasm"))]
const WASTE: usize = 64 << 10;

/// The texts of this app.
#[cfg(not(target_family = "wasm"))]
#[derive(Default)]
pub(crate) struct Storage {
    all: BTreeMap<String, String>,
    /// Nothing if they are only kept while the program runs.
    path: Option<PathBuf>,
}

/// FNV-1a: it only has to find writes that were cut off.
#[cfg(not(target_family = "wasm"))]
fn checksum(parts: &[&[u8]]) -> u32 {
    let bytes = parts.iter().flat_map(|part| part.iter());
    bytes.fold(0x811c_9dc5, |sum, byte| {
        (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(not(target_family = "wasm"))]
fn record(out: &mut Vec<u8>, key: &str, text: Option<&str>) {
    let lengths = [
        key.len() as u32,
        text.map_or(REMOVED, |text| text.len() as u32),
    ];
    let lengths = lengths.map(u32::to_le_bytes);
    let body = [
        &lengths[0][..],
        &lengths[1],
        key.as_bytes(),
        text.unwrap_or("").as_bytes(),
    ];
    out.extend(checksum(&body).to_le_bytes());
    body.iter().for_each(|part| out.extend(*part));
}

/// Reads the record at the start of `bytes`, and gives the rest.
#[cfg(not(target_family = "wasm"))]
fn read_record(bytes: &[u8]) -> Option<(&str, Option<&str>, &[u8])> {
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let (sum, key, text) = (number(0)?, number(4)? as usize, number(8)?);
    let is_there = text != REMOVED;
    let length = if is_there { text as usize } else { 0 };
    let end = HEAD.checked_add(key)?.checked_add(length)?;
    let body = bytes.get(4..end)?;
    if checksum(&[body]) != sum {
        return None;
    }
    let (key, text) = body[HEAD - 4..].split_at(key);
    let text = std::str::from_utf8(text).ok()?;
    let key = std::str::from_utf8(key).ok()?;
    Some((key, is_there.then_some(text), &bytes[end..]))
}

#[cfg(not(target_family = "wasm"))]
impl Storage {
    /// Reads what is there.
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut storage = Self {
            all: BTreeMap::new(),
            path,
        };
        let Some(path) = storage.path.clone() else {
            return storage;
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(why) => {
                if why.kind() != io::ErrorKind::NotFound {
                    storage.warn("can't be read", &why);
                }
                return storage;
            }
        };
        let good = storage.read(&bytes);
        let live: usize = storage
            .all
            .iter()
            .map(|(key, text)| HEAD + key.len() + text.len())
            .sum();
        // What comes after a record that was cut off would never be read.
        if (good < bytes.len() || bytes.len() > 2 * live + WASTE)
            && let Err(why) = storage.write_anew(&path, bytes.len())
        {
            storage.warn("can't be written", &why);
        }
        storage
    }

    fn warn(&self, what: &str, why: &io::Error) {
        let path = self.path.as_deref().unwrap_or(Path::new(""));
        crate::stop::warn(
            "storage.failed",
            &format!("{} {what}: {why}", path.display()),
        );
    }

    /// Takes all records, and says how many bytes were right.
    fn read(&mut self, bytes: &[u8]) -> usize {
        let Some(mut rest) = bytes.strip_prefix(MAGIC) else {
            return 0;
        };
        while let Some((key, text, after)) = read_record(rest) {
            match text {
                Some(text) => self.all.insert(key.to_owned(), text.to_owned()),
                None => self.all.remove(key),
            };
            rest = after;
        }
        bytes.len() - rest.len()
    }

    /// Other programs with the same file wait while one writes.
    fn lock(path: &Path) -> io::Result<File> {
        if let Some(folder) = path.parent() {
            super::folder::make(folder)?;
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    /// Writes only what is there, unless someone else has changed the file since it was read.
    fn write_anew(&self, path: &Path, length: usize) -> io::Result<()> {
        let _lock = Self::lock(path)?;
        if fs::metadata(path)?.len() != length as u64 {
            return Ok(());
        }
        let mut out = MAGIC.to_vec();
        for (key, text) in &self.all {
            record(&mut out, key, Some(text));
        }
        super::files::replace(path, &out)
    }

    /// Adds a record to the file.
    fn note(&self, key: &str, text: Option<&str>) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let _lock = Self::lock(path)?;
        // Opened each time, because another program may have written the file anew.
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let mut out = Vec::with_capacity(MAGIC.len() + HEAD + key.len());
        if file.metadata()?.len() == 0 {
            out.extend(MAGIC);
        }
        record(&mut out, key, text);
        file.write_all(&out)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.all.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, text: &str) {
        if self.get(key) == Some(text) {
            return;
        }
        if key.len() >= REMOVED as usize || text.len() >= REMOVED as usize {
            return crate::stop::warn("storage.full", "a text of 4 GB doesn't fit");
        }
        match self.note(key, Some(text)) {
            Ok(()) => {
                self.all.insert(key.to_owned(), text.to_owned());
            }
            Err(why) => self.warn("can't be written", &why),
        }
    }

    pub fn remove(&mut self, key: &str) {
        if self.all.contains_key(key) {
            match self.note(key, None) {
                Ok(()) => {
                    self.all.remove(key);
                }
                Err(why) => self.warn("can't be written", &why),
            }
        }
    }
}

/// Uses the storage of the app, which is read the first time.
#[cfg(not(target_family = "wasm"))]
fn with_storage<R>(f: impl FnOnce(&mut Storage) -> R) -> R {
    if with(|rt| rt.storage.is_none()) {
        let storage = Storage::load(super::folder::of_app().map(|folder| folder.join("storage")));
        with(|rt| rt.storage = Some(storage));
    }
    with(|rt| f(rt.storage.get_or_insert_default()))
}

/// The one of the browser, with the text that was read last.
#[cfg(target_family = "wasm")]
#[derive(Default)]
struct Storage(String);

#[cfg(target_family = "wasm")]
impl Storage {
    fn get(&mut self, key: &str) -> Option<&str> {
        self.0 = crate::front::web::storage_get(key)?;
        Some(&self.0)
    }
    fn set(&mut self, key: &str, text: &str) {
        crate::front::web::storage_set(key, text);
    }
    fn remove(&mut self, key: &str) {
        crate::front::web::storage_remove(key);
    }
}

#[cfg(target_family = "wasm")]
fn with_storage<R>(f: impl FnOnce(&mut Storage) -> R) -> R {
    f(&mut Storage::default())
}

/// `storage.get`; null is `none`.
///
/// # Safety
/// `key` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_storage_get(key: TextRef) -> TextRef {
    // SAFETY: the caller promises it.
    let key = unsafe { borrow(key) };
    with_storage(|storage| storage.get(key).map_or(std::ptr::null_mut(), give_new))
}

/// `storage.set`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_storage_set(key: TextRef, value: TextRef) {
    // SAFETY: the caller promises it.
    let (key, value) = unsafe { (borrow(key), borrow(value)) };
    with_storage(|storage| storage.set(key, value));
}

/// `storage.remove`
///
/// # Safety
/// `key` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_storage_remove(key: TextRef) {
    // SAFETY: the caller promises it.
    let key = unsafe { borrow(key) };
    with_storage(|storage| storage.remove(key));
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("mosaic-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
        fn load(&self) -> Storage {
            Storage::load(Some(self.0.join("storage")))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn texts_are_there_the_next_time() {
        let folder = Folder::new("storage");
        let mut storage = folder.load();
        assert_eq!(storage.get("a"), None);
        storage.set("a", "1");
        storage.set("ключ", "значение\n🦀");
        storage.set("a", "");
        storage.set("b", "x");
        storage.remove("b");
        storage.remove("c");
        let mut again = folder.load();
        assert_eq!(again.all, storage.all);
        assert_eq!(again.get("a"), Some(""));
        assert_eq!(again.get("ключ"), Some("значение\n🦀"));
        // Both programs write now.
        storage.set("first", "1");
        again.set("second", "2");
        let third = folder.load();
        let both = (third.get("first"), third.get("second"));
        assert_eq!(both, (Some("1"), Some("2")));
    }

    #[test]
    fn a_write_that_was_cut_off() {
        let folder = Folder::new("storage-cut");
        let mut storage = folder.load();
        storage.set("kept", "yes");
        let path = folder.0.join("storage");
        let good = fs::read(&path).unwrap();
        storage.set("cut", "off");
        let all = fs::read(&path).unwrap();
        for end in good.len()..all.len() {
            fs::write(&path, &all[..end]).unwrap();
            let mut storage = folder.load();
            assert_eq!(
                (storage.get("kept"), storage.get("cut")),
                (Some("yes"), None)
            );
            storage.set("later", "1");
            assert_eq!(folder.load().get("later"), Some("1"), "{end}");
        }
        // A file of something else.
        fs::write(&path, b"not ours").unwrap();
        assert!(folder.load().all.is_empty());
    }

    #[test]
    fn what_is_gone_leaves_the_file() {
        let folder = Folder::new("storage-anew");
        let mut storage = folder.load();
        let text = "x".repeat(10_000);
        for n in 0..50 {
            storage.set("same", &format!("{n}{text}"));
        }
        let size = || fs::metadata(folder.0.join("storage")).unwrap().len();
        assert!(size() > 500_000);
        let storage = folder.load();
        assert!(size() < 11_000);
        assert_eq!(storage.get("same"), Some(format!("49{text}").as_str()));
        assert_eq!(folder.load().all, storage.all);
    }
}
