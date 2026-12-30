//! Texts by key that stay when the program has ended.
//!
//! They are one file to which changes are only added, so that a change takes one short write, whatever else is kept. Each record says how long
//! it is and has a checksum: after a crash in the middle of a write everything before it is still there. When most of the file is about texts
//! that aren't there any more, it is written anew.
//!
//! A text that there is no room for is dropped. If the app may not write at all, changes wait for a time when it may, and are there until the
//! program ends. Both are a [`Problem`], which the program sees as `storage.problem`.

#[cfg(not(target_family = "wasm"))]
use std::collections::BTreeMap;
#[cfg(not(target_family = "wasm"))]
use std::fs::{self, File, OpenOptions};
#[cfg(not(target_family = "wasm"))]
use std::io::{self, Write};
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

#[cfg(not(target_family = "wasm"))]
use super::watch::{self, State};
use crate::abi::{NO_CASE, Op, TextRef};
use crate::core::{borrow, give_new};
use crate::runtime::with;
#[cfg(not(target_family = "wasm"))]
use std::sync::{Mutex, PoisonError};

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

/// Why the last change couldn't be kept, as `mos_surroundings` has it: `StorageProblem?` of the program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Problem {
    #[default]
    None = NO_CASE,
    /// There is no room.
    Full = 0,
    /// The system doesn't allow it.
    Refused,
}

impl Problem {
    #[cfg(not(target_family = "wasm"))]
    fn of(why: &io::Error) -> Self {
        use io::ErrorKind::{FileTooLarge, QuotaExceeded, StorageFull};
        match why.kind() {
            StorageFull | QuotaExceeded | FileTooLarge => Self::Full,
            _ => Self::Refused,
        }
    }
}

/// The texts of this app.
#[cfg(not(target_family = "wasm"))]
#[derive(Default)]
pub(crate) struct Storage {
    all: BTreeMap<String, String>,
    /// Changes that aren't in the file, because the app may not write.
    waiting: BTreeMap<String, Option<String>>,
    /// Nothing if they are only kept while the program runs.
    path: Option<PathBuf>,
    problem: Problem,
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
            path,
            ..Self::default()
        };
        let Some(path) = storage.path.clone() else {
            return storage;
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(why) => {
                if why.kind() != io::ErrorKind::NotFound {
                    storage.warn("storage.failed", "the values can't be read", &why);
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
            storage.warn("storage.failed", "the values can't be written anew", &why);
        }
        storage
    }

    fn warn(&self, code: &str, what: &str, why: &io::Error) {
        let path = self.path.as_deref().map(Path::display);
        let of = path.map_or_else(String::new, |path| format!(", in {path}"));
        crate::stop::warn_here(code, &format!("{what}{of}: {why}"));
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
        super::disk::replace(path, &out, true).map(drop)
    }

    /// Those of these keys whose texts somebody else has changed. They are the new ones here then. A change that still waits isn't in the file, so
    /// it isn't compared.
    fn take_changes(&mut self, keys: &[String], bytes: &[u8]) -> Vec<String> {
        let mut new = Self::default();
        new.read(bytes);
        let mut changed = Vec::new();
        for key in keys.iter().filter(|key| !self.waiting.contains_key(*key)) {
            let text = new.all.remove(key);
            if self.all.get(key) != text.as_ref() {
                match text {
                    Some(text) => self.all.insert(key.clone(), text),
                    None => self.all.remove(key),
                };
                changed.push(key.clone());
            }
        }
        changed
    }

    /// Adds a record to the file for each change that waits.
    fn write_waiting(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "there is no folder for the files of the app",
            ));
        };
        let _lock = Self::lock(path)?;
        // Opened each time, because another program may have written the file anew.
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let mut out = Vec::new();
        let length = file.metadata()?.len();
        if length == 0 {
            out.extend(MAGIC);
        }
        for (key, text) in &self.waiting {
            record(&mut out, key, text.as_deref());
        }
        file.write_all(&out).inspect_err(|_| {
            // The disk can be full in the middle. What comes after a part of a record would never be read. Windows wants another handle for this.
            let whole = OpenOptions::new().write(true).open(path);
            let _ = whole.and_then(|file| file.set_len(length));
        })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.all.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, text: &str) -> Problem {
        if key.len() >= REMOVED as usize || text.len() >= REMOVED as usize {
            crate::stop::warn_here("storage.full", "a text of 4 GB doesn't fit");
            self.problem = Problem::Full;
            return self.problem;
        }
        self.change(key, Some(text))
    }

    pub fn remove(&mut self, key: &str) -> Problem {
        self.change(key, None)
    }

    fn change(&mut self, key: &str, text: Option<&str>) -> Problem {
        // Something that is there already can still show that writing works again.
        if self.problem == Problem::None && self.get(key) == text {
            return self.problem;
        }
        let earlier = self.waiting.insert(key.to_owned(), text.map(str::to_owned));
        let before = self.problem;
        self.problem = Problem::None;
        match self.write_waiting() {
            Ok(()) => self.waiting.clear(),
            Err(why) => {
                self.problem = Problem::of(&why);
                if self.problem == Problem::Full {
                    // What it was before waits as it did.
                    match earlier {
                        Some(text) => self.waiting.insert(key.to_owned(), text),
                        None => self.waiting.remove(key),
                    };
                    let what = format!("there is no room for {key:?}, which is dropped");
                    self.warn("storage.full", &what, &why);
                    return self.problem;
                }
                if before != self.problem {
                    let what = "nothing can be written, so changes last until the program ends";
                    self.warn("storage.refused", what, &why);
                }
            }
        }
        match text {
            Some(text) => self.all.insert(key.to_owned(), text.to_owned()),
            None => self.all.remove(key),
        };
        self.problem
    }
}

/// The one of the app, which is read the first time.
#[cfg(not(target_family = "wasm"))]
static STORAGE: Mutex<Option<Storage>> = Mutex::new(None);

#[cfg(not(target_family = "wasm"))]
fn with_storage<R>(f: impl FnOnce(&mut Storage) -> R) -> R {
    let mut storage = STORAGE.lock().unwrap_or_else(PoisonError::into_inner);
    f(storage.get_or_insert_with(|| {
        Storage::load(super::folder::of_app().map(|folder| folder.join("storage")))
    }))
}

/// Those of these keys whose texts somebody else has changed. `last` is how the file was the last time.
#[cfg(not(target_family = "wasm"))]
pub(super) fn changes(keys: &[String], last: &mut Option<(State, Vec<String>)>) -> Vec<String> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Some(path) = with_storage(|storage| storage.path.clone()) else {
        return Vec::new();
    };
    let now = Some((watch::state(&path), keys.to_vec()));
    if *last == now {
        return Vec::new();
    }
    let changed = with_storage(|storage| match fs::read(&path) {
        Ok(bytes) => storage.take_changes(keys, &bytes),
        Err(why) if why.kind() == io::ErrorKind::NotFound => storage.take_changes(keys, MAGIC),
        Err(_) => Vec::new(),
    });
    *last = now;
    changed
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
    fn set(&mut self, key: &str, text: &str) -> Problem {
        let problem = crate::front::web::storage_set(key, text);
        if problem == Problem::Full {
            let what = format!("the browser has no room for {key:?}, which is dropped");
            crate::stop::warn_here("storage.full", &what);
        }
        problem
    }
    fn remove(&mut self, key: &str) -> Problem {
        crate::front::web::storage_remove(key)
    }
}

#[cfg(target_family = "wasm")]
fn with_storage<R>(f: impl FnOnce(&mut Storage) -> R) -> R {
    f(&mut Storage::default())
}

/// Lets the program know if this is something else than the last time, in a turn after this one.
fn tell(problem: Problem) {
    if with(|rt| std::mem::replace(&mut rt.storage_problem, problem)) != problem {
        #[cfg(target_family = "wasm")]
        if problem == Problem::Refused {
            let what =
                "the browser keeps nothing for this page, so changes last as long as the page";
            crate::stop::warn_here("storage.refused", what);
        }
        crate::ops::arrive(crate::ops::Arrival::StorageProblem);
    }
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
    tell(with_storage(|storage| storage.set(key, value)));
}

/// `storage.remove`
///
/// # Safety
/// `key` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_storage_remove(key: TextRef) {
    // SAFETY: the caller promises it.
    let key = unsafe { borrow(key) };
    tell(with_storage(|storage| storage.remove(key)));
}

/// `storage.changed`
///
/// # Safety
/// `key` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_storage_changed(op: *mut Op, key: TextRef) {
    // SAFETY: the caller promises it.
    let key = unsafe { borrow(key) };
    #[cfg(not(target_family = "wasm"))]
    {
        // What the program knows is what is there now, if it hasn't asked before.
        with_storage(|_| ());
        watch::wait(op, watch::What::Text(key.to_owned()));
    }
    #[cfg(target_family = "wasm")]
    crate::front::web::storage_changed(op, key);
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn others_change_a_text() {
        let folder = Folder::new("storage-others");
        let (mut mine, mut other) = (folder.load(), folder.load());
        let keys = ["a", "b"].map(str::to_owned);
        let changes = |mine: &mut Storage| {
            let bytes = fs::read(folder.0.join("storage")).unwrap();
            mine.take_changes(&keys, &bytes)
        };
        mine.set("a", "mine");
        assert!(changes(&mut mine).is_empty());
        other.set("a", "other");
        other.set("c", "nobody waits for it");
        assert_eq!(changes(&mut mine), ["a"]);
        assert_eq!(mine.get("a"), Some("other"));
        assert!(changes(&mut mine).is_empty(), "it is told once");
        other.set("b", "1");
        other.remove("a");
        assert_eq!(changes(&mut mine), ["a", "b"]);
        assert_eq!((mine.get("a"), mine.get("b")), (None, Some("1")));
        // What is written last counts for everybody.
        other.set("b", "2");
        mine.set("b", "3");
        assert!(changes(&mut mine).is_empty());
        assert_eq!(folder.load().get("b"), Some("3"));
    }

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

    /// The file is something that has no room for anything.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_text_without_room_is_dropped() {
        let folder = Folder::new("storage-full");
        let (file, aside) = (folder.0.join("storage"), folder.0.join("aside"));
        let mut storage = folder.load();
        assert_eq!(storage.set("a", "1"), Problem::None);
        fs::rename(&file, &aside).unwrap();
        std::os::unix::fs::symlink("/dev/full", &file).unwrap();
        assert_eq!(storage.set("a", "2"), Problem::Full);
        assert_eq!(storage.set("b", "2"), Problem::Full);
        assert_eq!((storage.get("a"), storage.get("b")), (Some("1"), None));
        assert_eq!(storage.remove("a"), Problem::Full);
        assert_eq!(storage.get("a"), Some("1"));
        fs::remove_file(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        // The same text as before shows it, too.
        assert_eq!(storage.set("a", "1"), Problem::None);
        assert_eq!(storage.set("b", "3"), Problem::None);
        assert_eq!(folder.load().all, storage.all);
    }

    #[test]
    fn changes_wait_until_the_app_may_write() {
        let folder = Folder::new("storage-refused");
        let mut storage = folder.load();
        storage.set("a", "1");
        storage.set("b", "1");
        // Nobody can write to a folder as if it were a file, not even the administrator.
        let (file, aside) = (folder.0.join("storage"), folder.0.join("aside"));
        fs::rename(&file, &aside).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(storage.set("a", "2"), Problem::Refused);
        assert_eq!(storage.remove("b"), Problem::Refused);
        assert_eq!((storage.get("a"), storage.get("b")), (Some("2"), None));
        fs::remove_dir(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        assert_eq!(folder.load().get("a"), Some("1"));
        assert_eq!(storage.set("c", "3"), Problem::None);
        let again = folder.load();
        assert_eq!(again.all, storage.all);
        assert_eq!((again.get("a"), again.get("b")), (Some("2"), None));
        let mut nowhere = Storage::load(None);
        assert_eq!(nowhere.set("a", "1"), Problem::Refused);
        assert_eq!(nowhere.get("a"), Some("1"));
    }

    /// What waits is newer than what is in the file, whoever has written that.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_change_that_waits_stays() {
        let folder = Folder::new("storage-waits");
        let (file, aside) = (folder.0.join("storage"), folder.0.join("aside"));
        let mut storage = folder.load();
        storage.set("a", "1");
        fs::rename(&file, &aside).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(storage.set("a", "2"), Problem::Refused);
        let bytes = fs::read(&aside).unwrap();
        assert!(storage.take_changes(&["a".to_owned()], &bytes).is_empty());
        assert_eq!(storage.get("a"), Some("2"));
        // One for which there is no room afterwards doesn't take its place.
        fs::remove_dir(&file).unwrap();
        std::os::unix::fs::symlink("/dev/full", &file).unwrap();
        assert_eq!(storage.set("a", "3"), Problem::Full);
        assert_eq!(storage.get("a"), Some("2"));
        fs::remove_file(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        assert_eq!(storage.set("b", "1"), Problem::None);
        assert_eq!(folder.load().all, storage.all);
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

    /// This test starts itself again where no file may have more than 512 or 1024 bytes, so that a write ends in the middle.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_that_is_full() {
        const INSIDE: &str = "MOSAIC_TEST_FULL";
        if std::env::var_os(INSIDE).is_none() {
            let mut limited = std::process::Command::new("sh");
            limited.args([
                "-c",
                "trap '' XFSZ; ulimit -f 1; exec \"$0\" a_disk_that_is_full",
            ]);
            limited.arg(std::env::current_exe().unwrap());
            // Through a pipe, because the limit goes for the output, too, when that is a file.
            let done = limited.env(INSIDE, "1").output().unwrap();
            let said = String::from_utf8_lossy(&done.stdout);
            assert!(done.status.success(), "{said}");
            return;
        }
        let folder = Folder::new("storage-full");
        let mut storage = folder.load();
        storage.set("kept", "yes");
        storage.set("large", &"x".repeat(2000));
        assert_eq!(storage.get("large"), None);
        storage.set("later", "1");
        let again = folder.load();
        assert_eq!(
            (again.get("kept"), again.get("later")),
            (Some("yes"), Some("1"))
        );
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
