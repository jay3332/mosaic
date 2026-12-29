//! Files, read and changed on another thread, one after the other.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::disk::{self, Entry, beside};
use super::watch;
use crate::abi::{List, Op, TextRef};
use crate::core::{Aside, MOST, borrow};
use crate::ops::{Answer, Content, start_in_order};
use crate::runtime::with;
use crate::services::disk::Problem as FileProblem;

/// Writes a file in one step: whoever reads it finds the old content or the new one, also after a crash.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<fs::Metadata> {
    // A link stays one, and so do the permissions of the file that it leads to.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let new = beside(path);
    let write = || {
        let mut file = fs::File::create(&new)?;
        file.write_all(bytes)?;
        if let Ok(old) = fs::metadata(path) {
            // Where that isn't allowed, a file with the usual ones is better than none.
            let _ = file.set_permissions(old.permissions());
        }
        file.sync_all()?;
        file.metadata()
    };
    write()
        .and_then(|about| fs::rename(&new, path).map(|()| about))
        .inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
}

/// Writes a file that isn't there yet, also in one step. Of several programs that try it at the same time, one succeeds.
fn create(path: &Path, bytes: &[u8]) -> io::Result<fs::Metadata> {
    let fill = |mut file: fs::File| {
        file.write_all(bytes)?;
        file.sync_all()?;
        file.metadata()
    };
    let new = beside(path);
    let made = fs::File::create(&new).and_then(fill);
    // A second name for the same file is only given when nobody has it.
    let linked = made.and_then(|about| fs::hard_link(&new, path).map(|()| about));
    let _ = fs::remove_file(&new);
    match linked {
        // Some disks have no second names. There, others can see the file while it is written.
        Err(why) if why.kind() != io::ErrorKind::AlreadyExists => {
            let file = fs::File::create_new(path)?;
            fill(file).inspect_err(|_| {
                let _ = fs::remove_file(path);
            })
        }
        other => other,
    }
}

/// Where a file is. A path without a start is one in the folder of the app, and for a program of the command line where somebody is.
fn place(path: &str) -> Result<PathBuf, FileProblem> {
    if path.contains('\0') {
        return Err(FileProblem::NotFound);
    }
    let path = Path::new(path);
    #[cfg(target_family = "wasm")]
    if page::has(path) {
        return Ok(path.to_owned());
    }
    if path.is_absolute() || crate::front::is_line() {
        // Without a word it is that folder itself.
        let here = path.as_os_str().is_empty();
        return Ok(if here {
            ".".into()
        } else {
            disk::real(path.to_owned())
        });
    }
    let folder = super::folder::of_app().ok_or(FileProblem::NotFound)?;
    Ok(disk::real(folder.join("files").join(path)))
}

/// Those in the folder of the app are for nobody else.
fn make_folder() -> disk::Make {
    if crate::front::is_line() {
        |folder| fs::create_dir_all(folder)
    } else {
        super::folder::make
    }
}

/// The time that files get which are changed in a test: that of its clock.
fn time_of_test() -> Option<f64> {
    let is_test = with(|rt| rt.fake.is_some());
    is_test.then(super::clock::mos_clock_now)
}

/// How a file is that the program has just changed.
fn changed(path: &Path, about: &fs::Metadata, time: Option<f64>) -> watch::State {
    let Some(time) = time else {
        return Some(watch::stamp(about));
    };
    disk::set_time(path, time);
    watch::state(path)
}

fn write(path: &Path, bytes: &[u8], overwrite: bool, time: Option<f64>) -> Result<(), FileProblem> {
    disk::make_above(path, make_folder())?;
    watch::write(path, || {
        let written = if overwrite {
            replace(path, bytes)?
        } else {
            create(path, bytes)?
        };
        Ok(changed(path, &written, time))
    })
}

/// Reads a whole file, and remembers how it was. A large one goes straight into a block that `aside` gives for as many bytes.
fn read(path: &Path, aside: fn(usize) -> Option<Aside>) -> io::Result<Content<Vec<u8>>> {
    #[cfg(target_family = "wasm")]
    if let Some(data) = page::data(path) {
        return Ok(Content::Copied(data));
    }
    let before = watch::state(path);
    let bytes = fs::File::open(path).and_then(|file| read_open(file, aside));
    watch::has_read(path, before);
    bytes
}

/// Reads until the place is full or the file is over, and gives the count.
fn fill(file: &mut fs::File, place: &mut [u8]) -> io::Result<usize> {
    let mut count = 0;
    while count < place.len() {
        match file.read(&mut place[count..]) {
            Ok(0) => break,
            Ok(more) => count += more,
            Err(why) if why.kind() == io::ErrorKind::Interrupted => {}
            Err(why) => return Err(why),
        }
    }
    Ok(count)
}

fn read_open(
    mut file: fs::File,
    aside: fn(usize) -> Option<Aside>,
) -> io::Result<Content<Vec<u8>>> {
    let too_large = || io::Error::other("The file is larger than 2 GB");
    // Some that aren't on a disk say 0, and any can change meanwhile.
    let expected = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
    if expected > MOST {
        return Err(too_large());
    }
    let mut start = Vec::new();
    if let Some(mut block) = aside(expected) {
        let count = fill(&mut file, block.place(expected))?;
        let mut next = [0];
        let more = fill(&mut file, &mut next)?;
        if count == expected && more == 0 {
            return Ok(Content::Bytes(block, count));
        }
        // It became shorter or longer.
        start.extend_from_slice(&block.place(expected)[..count]);
        start.extend_from_slice(&next[..more]);
    } else {
        start.try_reserve_exact(expected)?;
    }
    let room = MOST + 1 - start.len();
    file.take(room as u64).read_to_end(&mut start)?;
    if start.len() > MOST {
        return Err(too_large());
    }
    Ok(Content::Copied(start))
}

/// The same for one that is text.
fn read_text(path: &Path) -> Result<Content<String>, FileProblem> {
    let no_text = || FileProblem::Failed("The file isn't text in UTF-8".to_owned());
    match read(path, Aside::text)? {
        Content::Copied(bytes) => String::from_utf8(bytes)
            .map(Content::Copied)
            .map_err(|_| no_text()),
        Content::Bytes(mut block, count) => {
            let text = std::str::from_utf8(block.place(count)).map_err(|_| no_text())?;
            let chars = text.chars().count();
            Ok(Content::Text(block, count, chars))
        }
        Content::Text(..) => unreachable!("only this function makes one"),
    }
}

/// A picture that comes with the program, or a file of the app.
pub(crate) fn read_asset(path: &str) -> Result<Vec<u8>, String> {
    if Path::new(path).is_absolute() {
        return fs::read(path).map_err(|error| error.to_string());
    }
    #[cfg(target_os = "android")]
    if let Some(bytes) = super::android::read_asset(path) {
        return Ok(bytes);
    }
    let beside = std::env::current_exe().ok();
    let beside = beside.as_deref().and_then(Path::parent);
    // Bundles on macOS have it in a folder of their own.
    let folders = ["", "assets", "../Resources"].map(|name| beside.map(|folder| folder.join(name)));
    let mut all = folders.into_iter().flatten().chain([PathBuf::new()]);
    all.find_map(|folder| fs::read(folder.join(path)).ok())
        .ok_or_else(|| "there is no such file".to_owned())
}

/// Files, or a folder, that the user has chosen.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn chosen(paths: &[PathBuf]) -> Vec<Entry> {
    let look = |path: &PathBuf| match disk::entry(path, &disk::shown(path)) {
        Ok(file) => Some(file),
        Err(why) => {
            let message = format!("{} can't be used: {why:?}", path.display());
            crate::stop::warn("files.failed", &message);
            None
        }
    };
    paths.iter().filter_map(look).collect()
}

/// Where the user wants a file to be. It may be there already.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn chosen_place(path: &Path) -> Entry {
    let shown = disk::shown(path);
    disk::entry(path, &shown).unwrap_or_else(|_| {
        let name = Path::new(&shown).file_name().unwrap_or_default();
        Entry {
            name: name.to_string_lossy().into_owned(),
            path: shown,
            size: 0,
            changed: None,
            is_folder: false,
        }
    })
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
        Answer::FileText(path.and_then(|path| read_text(&path)))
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
        let read = || Ok(read(&path?, Aside::bytes)?);
        Answer::FileBytes(read())
    });
}

fn start_write(op: *mut Op, path: &str, bytes: Vec<u8>, overwrite: bool) {
    let (path, time) = (place(path), time_of_test());
    start_in_order(op, move || {
        Answer::FileDone(path.and_then(|path| write(&path, &bytes, overwrite, time)))
    });
}

/// `files.write`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_write(
    op: *mut Op,
    path: TextRef,
    text: TextRef,
    overwrite: bool,
) {
    // SAFETY: the caller promises it.
    let (path, text) = unsafe { (borrow(path), borrow(text)) };
    start_write(op, path, text.as_bytes().to_vec(), overwrite);
}

/// `files.write_bytes`
///
/// # Safety
/// `path` is a string of the program, and `data` a list of its bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_write_bytes(
    op: *mut Op,
    path: TextRef,
    data: *const List<u8>,
    overwrite: bool,
) {
    // SAFETY: the caller promises it.
    let (path, data) = unsafe { (borrow(path), List::items(data)) };
    start_write(op, path, data.to_vec(), overwrite);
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
        let remove = || {
            let path = path?;
            watch::write(&path, || Ok(fs::remove_file(&path).map(|()| None)?))
        };
        Answer::FileDone(remove())
    });
}

/// Files that somebody has given to a page. They are in memory, under paths that are made up.
#[cfg(target_family = "wasm")]
pub(crate) mod page {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use super::Entry;

    static GIVEN: Mutex<BTreeMap<PathBuf, (Entry, Vec<u8>)>> = Mutex::new(BTreeMap::new());

    fn at<T>(path: &Path, get: impl FnOnce(&(Entry, Vec<u8>)) -> T) -> Option<T> {
        GIVEN.lock().ok()?.get(path).map(get)
    }

    pub(crate) fn give(name: String, data: Vec<u8>) -> Entry {
        let mut given = GIVEN.lock().expect("a page has one thread");
        let file = Entry {
            path: format!("chosen/{}/{name}", given.len() + 1),
            name,
            size: data.len() as u64,
            changed: None,
            is_folder: false,
        };
        given.insert(PathBuf::from(&file.path), (file.clone(), data));
        file
    }

    pub(super) fn has(path: &Path) -> bool {
        at(path, |_| ()).is_some()
    }

    pub(super) fn entry(path: &Path) -> Option<Entry> {
        at(path, |given| given.0.clone())
    }

    pub(super) fn data(path: &Path) -> Option<Vec<u8>> {
        at(path, |given| given.1.clone())
    }
}

fn part(path: &Path, from: i64, to: i64, whole_lines: bool) -> Result<Vec<u8>, FileProblem> {
    #[cfg(target_family = "wasm")]
    if let Some(data) = page::data(path) {
        let size = data.len() as u64;
        return disk::part_of(&mut io::Cursor::new(data), size, from, to, whole_lines);
    }
    disk::part(path, from, to, whole_lines)
}

fn entry(at: &Path, path: &str) -> Result<Entry, FileProblem> {
    #[cfg(target_family = "wasm")]
    if let Some(file) = page::entry(at) {
        return Ok(file);
    }
    disk::entry(at, path)
}

/// `files.read_part`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_part(
    op: *mut Op,
    path: TextRef,
    from: i64,
    to: i64,
    whole_lines: bool,
) {
    // SAFETY: the caller promises it.
    let path = place(unsafe { borrow(path) });
    start_in_order(op, move || {
        let read = || {
            let bytes = part(&path?, from, to, whole_lines)?;
            // A large part gets its block here, and not on the main thread.
            Ok(match Aside::bytes(bytes.len()) {
                Some(mut block) => {
                    block.place(bytes.len()).copy_from_slice(&bytes);
                    Content::Bytes(block, bytes.len())
                }
                None => Content::Copied(bytes),
            })
        };
        Answer::FileBytes(read())
    });
}

/// `files.append`
///
/// # Safety
/// `path` is a string of the program, and `data` a list of its bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_append(op: *mut Op, path: TextRef, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let (path, data) = unsafe { (place(borrow(path)), List::items(data).to_vec()) };
    let (make, time) = (make_folder(), time_of_test());
    start_in_order(op, move || {
        let append = || {
            let path = path?;
            watch::write(&path, || {
                let written = disk::append(&path, &data, make)?;
                Ok(changed(&path, &written, time))
            })
        };
        Answer::FileDone(append())
    });
}

/// `files.entry`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_entry(op: *mut Op, path: TextRef) {
    // SAFETY: the caller promises it.
    let path = unsafe { borrow(path) }.to_owned();
    let (at, is_test) = (place(&path), time_of_test().is_some());
    start_in_order(op, move || {
        let entry = at.and_then(|at| entry(&at, &path));
        Answer::FileEntry(entry.map(|file| as_in_test(file, is_test)))
    });
}

/// `files.entries`
///
/// # Safety
/// `folder` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_entries(op: *mut Op, folder: TextRef) {
    // SAFETY: the caller promises it.
    let folder = unsafe { borrow(folder) }.to_owned();
    let (at, is_test) = (place(&folder), time_of_test().is_some());
    start_in_order(op, move || {
        let entries = at.and_then(|at| disk::entries(&at, &folder));
        Answer::FileEntries(entries.map(|files| {
            let files = files.into_iter();
            files.map(|file| as_in_test(file, is_test)).collect()
        }))
    });
}

/// In a test, a folder has no time, because the disk gives it that of the real clock.
fn as_in_test(file: Entry, is_test: bool) -> Entry {
    let changed = file.changed.filter(|_| !(is_test && file.is_folder));
    Entry { changed, ..file }
}

/// `files.make_folder`, `files.move` and `files.copy`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_change(op: *mut Op, what: i32, from: TextRef, to: TextRef) {
    // SAFETY: the caller promises it.
    let (from, to) = unsafe { (place(borrow(from)), place(borrow(to))) };
    let (make, time) = (make_folder(), time_of_test());
    start_in_order(op, move || {
        let change = || {
            let (from, to) = (from?, to?);
            match what {
                0 => disk::make_folder(&from, make),
                1 => watch::change(&[from.clone(), to.clone()], || {
                    disk::rename(&from, &to, make)
                }),
                _ => watch::change(std::slice::from_ref(&to), || {
                    disk::copy(&from, &to, make)?;
                    date(&to, time);
                    Ok(())
                }),
            }
        };
        Answer::FileDone(change())
    });
}

/// Gives everything at a path the time of a test.
fn date(path: &Path, time: Option<f64>) {
    let Some(time) = time else {
        return;
    };
    let mut left = vec![path.to_owned()];
    while let Some(path) = left.pop() {
        if let Ok(inside) = fs::read_dir(&path) {
            left.extend(inside.flatten().map(|entry| entry.path()));
        }
        disk::set_time(&path, time);
    }
}

/// `files.changed`
///
/// # Safety
/// `path` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_changed(
    op: *mut Op,
    path: TextRef,
    is_known: bool,
    size: i64,
    time: f64,
) {
    // SAFETY: the caller promises it.
    let path = place(unsafe { borrow(path) });
    // What can't be a file never changes.
    let path = path.unwrap_or_default();
    let what = if is_known {
        let time = time.is_finite().then_some(time);
        watch::What::Since(path, (size.max(0).cast_unsigned(), time))
    } else {
        watch::What::File(path)
    };
    watch::wait(op, what);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names in a folder.
    fn list(folder: &Path) -> Vec<String> {
        let all = disk::entries(folder, "x").unwrap();
        all.into_iter().map(|file| file.name).collect()
    }

    #[test]
    fn a_file_is_replaced_in_one_step() {
        let folder = std::env::temp_dir().join(format!("mosaic-files-{}", std::process::id()));
        let path = folder.join("deep/er/note.txt");
        write(&path, b"one", true, None).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let link = folder.join("link");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            write(&link, b"two", true, None).unwrap();
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(fs::read(&path).unwrap(), b"two");
        }
        write(&path, b"three", true, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert_eq!(list(path.parent().unwrap()), ["note.txt"]);
        // It can't take the place of a folder, and leaves nothing behind.
        assert!(write(&folder.join("deep"), b"x", true, None).is_err());
        let count = || fs::read_dir(&folder).unwrap().count();
        let before = count();
        // The longest name that there is.
        let long = "я".repeat(127);
        write(&folder.join(&long), b"x", true, None).unwrap();
        fs::remove_file(folder.join(&long)).unwrap();
        write(&folder.join(&long), b"x", false, None).unwrap();
        fs::remove_file(folder.join(&long)).unwrap();
        assert_eq!(count(), before);
        // What a program has left behind that was stopped in the middle is no file of the app.
        fs::write(beside(&folder.join("deep/er")), b"x").unwrap();
        assert_eq!(list(&folder.join("deep")), ["er"]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn others_change_a_file() {
        use crate::ops::{Answer, Arrival};
        use std::time::{Duration, Instant};
        let _alone = crate::ops::ALONE.lock();
        let folder = std::env::temp_dir().join(format!("mosaic-changed-{}", std::process::id()));
        let path = folder.join("note.txt");
        let wait = || watch::wait_as(7, watch::What::File(path.clone()));
        // How long it takes until it is told, if it is.
        let told = |at_most: u64| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(at_most) {
                let mut all = crate::ops::arrivals();
                if let Some(Arrival::Answer(ticket, Answer::Changed)) = all.pop() {
                    assert!(ticket == 7 && all.is_empty());
                    return true;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            false
        };
        const SOON: u64 = 20_000;
        const LONG: u64 = 700;
        write(&path, b"mine", true, None).unwrap();
        wait();
        write(&path, b"mine again", true, None).unwrap();
        assert!(
            matches!(read(&path, Aside::bytes), Ok(Content::Copied(read)) if read == b"mine again")
        );
        assert!(!told(LONG), "what the program writes itself is no change");
        fs::write(&path, b"by others").unwrap();
        assert!(told(SOON));
        // It is told once, and what comes before the next call isn't lost.
        wait();
        assert!(!told(LONG));
        replace(&path, b"BY OTHERS").unwrap();
        assert!(told(SOON));
        read(&path, Aside::bytes).unwrap();
        fs::write(&path, b"between two calls").unwrap();
        wait();
        assert!(told(SOON));
        fs::remove_file(&path).unwrap();
        wait();
        assert!(told(SOON), "it is gone");
        wait();
        fs::write(&path, b"").unwrap();
        assert!(told(SOON), "it is there again");
        // Another part of the program reads the new file before anybody looks.
        wait();
        fs::write(&path, b"new").unwrap();
        read(&path, Aside::bytes).unwrap();
        assert!(told(SOON));
        write(&path, b"mine", false, None).unwrap_err();
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_one_makes_a_new_file() {
        let folder = std::env::temp_dir().join(format!("mosaic-new-{}", std::process::id()));
        let path = folder.join("deep/note.txt");
        let all: Vec<_> = std::thread::scope(|scope| {
            let write = |n: u8| write(&path, &[n; 1000], false, None);
            let threads: Vec<_> = (0..16).map(|n| scope.spawn(move || write(n))).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let first = all.iter().position(Result::is_ok).unwrap();
        let there = Err(FileProblem::AlreadyExists);
        assert_eq!(all.iter().filter(|r| **r == there).count(), 15);
        assert_eq!(fs::read(&path).unwrap(), [first as u8; 1000]);
        assert_eq!(list(&folder.join("deep")), ["note.txt"]);
        assert_eq!(write(&folder.join("deep"), b"x", false, None), there);
        // A file where a folder should be is something else.
        let inside = write(&path.join("x"), b"x", false, None);
        assert!(matches!(inside, Err(FileProblem::Failed(_))), "{inside:?}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn large_files_are_read_into_their_block() {
        let folder = std::env::temp_dir().join(format!("mosaic-large-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("large");
        for count in [0, 10, (64 << 10) - 1, 64 << 10, 300_001] {
            let text: String = "aé€𝄞".chars().cycle().take(count).collect();
            fs::write(&path, &text).unwrap();
            let is_large = text.len() >= 64 << 10;
            match read(&path, Aside::bytes).unwrap() {
                Content::Copied(bytes) => assert!(!is_large && bytes == text.as_bytes()),
                Content::Bytes(block, count) => {
                    assert!(is_large);
                    let list = block.give_bytes(count);
                    // SAFETY: the list is new, and has one owner.
                    unsafe {
                        assert_eq!(List::items(list), text.as_bytes());
                        let room = (*list).room as usize;
                        crate::core::mos_free(list.cast(), size_of::<List<u8>>() + room);
                    }
                }
                Content::Text(..) => unreachable!(),
            }
            match read_text(&path).unwrap() {
                Content::Copied(read) => assert!(!is_large && read == text),
                Content::Text(block, bytes, chars) => {
                    assert!(is_large && chars == count);
                    // SAFETY: the text is new, and this is its owner.
                    unsafe {
                        let given = block.give_text(bytes, chars);
                        assert_eq!(borrow(given), text);
                        crate::core::mos_free(given.cast(), crate::core::text_size(bytes as u32));
                    }
                }
                Content::Bytes(..) => unreachable!(),
            }
        }
        // Wrong bytes at the end.
        let mut bytes = vec![b'a'; 100_000];
        bytes.push(0xC3);
        fs::write(&path, &bytes).unwrap();
        assert!(matches!(read_text(&path), Err(FileProblem::Failed(_))));
        // A list can't have as many, and nobody reads them first.
        let file = fs::File::create(&path).unwrap();
        if file.set_len(5 << 30).is_ok() {
            let why = read(&path, Aside::bytes).unwrap_err();
            assert_eq!(why.to_string(), "The file is larger than 2 GB");
            assert_eq!(chosen(std::slice::from_ref(&path))[0].size, 5 << 30);
        }
        #[cfg(target_os = "linux")]
        {
            // It says that it is empty.
            let Content::Copied(maps) = read(Path::new("/proc/self/maps"), Aside::bytes).unwrap()
            else {
                unreachable!()
            };
            assert!(!maps.is_empty());
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
