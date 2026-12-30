//! `ReadDirectoryChangesW`, which follows a folder with or without everything below it. Its answers arrive at a port, where this waits.
//!
//! While a folder is open, none of those around it can get another name, also not by another program. So this opens as few as it can: if a project
//! has files and folders that matter, it follows the whole project, and leaves out what doesn't matter.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs, mem};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ACTION_MODIFIED, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
    GetFileInformationByHandle, GetVolumeInformationW, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
    PostQueuedCompletionStatus,
};

use crate::follow::{Follow, follow};
use crate::{Place, Told, is_hidden, small};

/// What is told of a file. When a program only reads it, nothing is.
const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME
    | FILE_NOTIFY_CHANGE_DIR_NAME
    | FILE_NOTIFY_CHANGE_SIZE
    | FILE_NOTIFY_CHANGE_LAST_WRITE;

/// Others may do with a folder or a file what they want while it is open here.
const SHARED: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// Room for messages, in numbers of four bytes. A folder on another computer allows no more.
const ROOM: usize = (64 << 10) / 4;

/// What arrives when somebody rings, in the place of a folder's number.
const RUNG: usize = 0;

/// How long the end waits for the system to let go of the memory that it was given.
const PATIENCE: u32 = 1000;

/// How often it begins anew when something changes while it looks for what to follow, and how often in a row the messages of a folder may fail.
const TRIES: usize = 5;

/// The kinds of disks on which others can't change files without this computer: sticks, disks, and those in memory.
const LOCAL: [u32; 3] = [2, 3, 6];

/// The kinds of file systems that Windows has itself. Those that a program provides, such as what a virtual machine shares with its host, also say
/// that they are disks, and files change there without a message.
const OWN: [&str; 5] = ["NTFS", "ReFS", "FAT", "FAT32", "exFAT"];

#[derive(Debug)]
pub(crate) struct System {
    bell: Bell,
    places: Vec<Place>,
    /// The open folders, by the numbers with which their answers arrive.
    folders: HashMap<usize, Folder>,
    /// Those that aren't followed any more, until the system has let go of their memory.
    leaving: HashMap<usize, Request>,
    next: usize,
    /// How often in a row the messages of a folder have failed.
    failures: HashMap<PathBuf, usize>,
    wanted: Wanted,
    hears_all: bool,
    /// How often the system has let it go on.
    #[cfg(test)]
    pub turns: usize,
    /// As a server that takes each request and answers it with an error.
    #[cfg(test)]
    pub refuses: bool,
}

/// What matters. The paths are those that `key` gives.
#[derive(Debug, Default)]
struct Wanted {
    /// The places that depend on single files or folders.
    entries: HashMap<PathBuf, Vec<Place>>,
    /// Folders on the way to a place.
    above: HashSet<PathBuf>,
    /// Folders in which everything counts, as if they were at these places.
    inside: HashMap<PathBuf, Vec<Place>>,
    /// The folders that tell all this, and whether what is below one matters as well.
    folders: Vec<(PathBuf, Depth)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Depth {
    /// It has a folder on the way to a place, and nothing else that matters.
    Around,
    /// Entries of it matter.
    Entries,
    /// Everything below it does.
    All,
}

/// A folder that is open.
#[derive(Debug)]
struct Folder {
    handle: HANDLE,
    path: PathBuf,
    is_deep: bool,
    request: Request,
    #[cfg(test)]
    refuses: bool,
}

/// Memory that the system writes into, until the answer has arrived.
#[derive(Debug)]
struct Request(*mut Answer);

#[repr(C)]
struct Answer {
    overlapped: OVERLAPPED,
    messages: [u32; ROOM],
}

/// The port where everything arrives.
#[derive(Clone, Debug)]
pub(crate) struct Bell(Option<Arc<Port>>);

#[derive(Debug)]
struct Port(HANDLE);

// SAFETY: a port can be used from all threads at once.
unsafe impl Send for Port {}
// SAFETY: as above.
unsafe impl Sync for Port {}
// SAFETY: handles and the memory of answers belong to no thread.
unsafe impl Send for System {}

impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: nobody uses it any more.
        unsafe { CloseHandle(self.0) };
    }
}

impl Bell {
    pub fn ring(&self) {
        if let Some(port) = &self.0 {
            // SAFETY: the port is open as long as this has it. The rest are only numbers.
            unsafe { PostQueuedCompletionStatus(port.0, 0, RUNG, null()) };
        }
    }
}

/// What has arrived at the port.
struct Arrival {
    number: usize,
    /// How many bytes of messages there are, or nothing if the request has failed.
    length: Option<u32>,
}

impl System {
    pub fn new() -> Self {
        // SAFETY: this makes a new port, and only takes numbers.
        let port = unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1) };
        Self {
            bell: Bell((!port.is_null()).then(|| Arc::new(Port(port)))),
            places: Vec::new(),
            folders: HashMap::new(),
            leaving: HashMap::new(),
            next: RUNG + 1,
            failures: HashMap::new(),
            wanted: Wanted::default(),
            hears_all: false,
            #[cfg(test)]
            turns: 0,
            #[cfg(test)]
            refuses: false,
        }
    }

    pub fn follow(&mut self, places: Vec<Place>) {
        self.places = places;
        self.failures.clear();
        self.follow_again(&mut Told::default());
    }

    pub fn hears_all(&self) -> bool {
        self.hears_all
    }

    pub fn bell(&self) -> Bell {
        self.bell.clone()
    }

    /// How many folders are followed, with those that the system hasn't let go yet.
    #[cfg(test)]
    pub fn folder_count(&self) -> usize {
        self.folders.len() + self.leaving.len()
    }

    /// Finds again which folders to follow. Those that are followed already stay so, and nothing of them is lost. If others are followed now,
    /// anything may have changed.
    fn follow_again(&mut self, told: &mut Told) {
        let mut is_same = false;
        for _ in 0..TRIES {
            self.hears_all = self.bell.0.is_some();
            self.wanted = Wanted::default();
            let places = mem::take(&mut self.places);
            for place in &places {
                follow(place, self);
            }
            self.places = places;
            let folders = as_few_as_possible(mem::take(&mut self.wanted.folders));
            let is_like = |folder: &Folder, needed: &Needed| {
                folder.path == needed.path && folder.is_deep == needed.is_deep
            };
            let is_wanted = |folder: &Folder| folders.iter().any(|needed| is_like(folder, needed));
            // Another folder can be at the path of an open one by now.
            let old = self.folders.iter();
            let old = old.filter(|(_, folder)| !is_wanted(folder) || !folder.is_still_there());
            let old: Vec<usize> = old.map(|(number, _)| *number).collect();
            is_same = old.is_empty();
            for needed in &folders {
                let mut all = self.folders.iter();
                if !all.any(|(number, folder)| is_like(folder, needed) && !old.contains(number)) {
                    is_same &= self.open(needed);
                }
            }
            for number in old {
                if let Some(folder) = self.folders.remove(&number) {
                    self.leave(number, folder);
                }
            }
            // Otherwise something may have changed before the new ones were open, and another turn finds that.
            if is_same {
                break;
            }
            told.add_all();
        }
        self.hears_all &= is_same;
    }

    fn leave(&mut self, number: usize, folder: Folder) {
        // SAFETY: the handle is open until here. The memory stays until the answer to this has arrived.
        unsafe {
            CancelIoEx(folder.handle, null());
            CloseHandle(folder.handle);
        }
        self.leaving.insert(number, folder.request);
    }

    /// Follows a folder that isn't open yet. Gives whether nothing is different by that: it can't be followed, and never will.
    fn open(&mut self, needed: &Needed) -> bool {
        let path = needed.path.as_path();
        let Some(port) = self.bell.0.as_ref().map(|port| port.0) else {
            return true;
        };
        if self.failures.get(path).is_some_and(|count| *count >= TRIES) {
            // Such as on another computer that doesn't know this kind of request, and only says so afterwards.
            self.hears_all = false;
            return true;
        }
        let name = wide(path);
        // SAFETY: the name ends with a zero.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_LIST_DIRECTORY,
                SHARED,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            // SAFETY: it only asks for the number of the error.
            let error = unsafe { GetLastError() };
            // If it has gone at this moment, another turn finds the folder that it was in. If that one isn't there either, the whole disk isn't,
            // and nobody tells when it is again.
            let is_gone = [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&error);
            // Who may not read what is around the folder of a project can still hear of everything in it.
            self.hears_all &= needed.is_around && error == ERROR_ACCESS_DENIED;
            return !is_gone;
        }
        let number = self.next;
        self.next += 1;
        let folder = Folder {
            handle,
            path: path.to_owned(),
            is_deep: needed.is_deep,
            request: Request(Box::into_raw(Box::new(Answer {
                overlapped: OVERLAPPED::default(),
                messages: [0; ROOM],
            }))),
            #[cfg(test)]
            refuses: self.refuses,
        };
        // SAFETY: both handles are open.
        let is_joined = !unsafe { CreateIoCompletionPort(handle, port, number, 0) }.is_null();
        if is_joined && folder.ask() {
            self.folders.insert(number, folder);
            return false;
        }
        self.hears_all = false;
        // SAFETY: there is no request, so nobody else has the memory.
        unsafe {
            CloseHandle(handle);
            drop(Box::from_raw(folder.request.0));
        }
        true
    }

    /// Takes what is at the port, or waits for it so many milliseconds.
    fn arrival(&self, limit: u32) -> Option<Arrival> {
        let port = self.bell.0.as_ref()?.0;
        let (mut length, mut number, mut request) = (0, 0, null_mut());
        // SAFETY: there is room for all answers.
        let is_right = unsafe {
            GetQueuedCompletionStatus(port, &mut length, &mut number, &mut request, limit)
        } != 0;
        // Without a request, the time was over.
        (is_right || !request.is_null()).then_some(Arrival {
            number,
            length: is_right.then_some(length),
        })
    }

    /// Waits until something was told or the bell rings, or until `limit` is over.
    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        // The largest number stands for no limit.
        let limit = limit.map_or(u32::MAX, |limit| {
            let limit = u32::try_from(limit.as_micros().div_ceil(1000));
            limit.unwrap_or(u32::MAX - 1).min(u32::MAX - 1)
        });
        let mut next = self.arrival(limit);
        let start = Instant::now();
        #[cfg(test)]
        {
            self.turns += 1;
        }
        if self.bell.0.is_none() {
            std::thread::sleep(Duration::from_millis(limit.into()));
        }
        let mut must_follow = false;
        // The rest of what has arrived, about once for each folder: while others go on, new messages can arrive without an end.
        let mut most = self.folders.len() + self.leaving.len();
        while let Some(arrival) = next {
            must_follow |= self.take(&arrival, told);
            next = (most > 0).then(|| self.arrival(0)).flatten();
            most = most.saturating_sub(1);
        }
        if must_follow {
            self.follow_again(told);
        }
        told.took = start.elapsed();
    }

    /// Understands an answer. Gives whether folders have to be found again.
    fn take(&mut self, arrival: &Arrival, told: &mut Told) -> bool {
        let number = arrival.number;
        if number == RUNG {
            told.is_woken = true;
            return false;
        }
        if let Some(request) = self.leaving.remove(&number) {
            // SAFETY: this was its last answer.
            drop(unsafe { Box::from_raw(request.0) });
            return false;
        }
        let Some(folder) = self.folders.get(&number) else {
            return false;
        };
        if let Some(length) = arrival.length {
            // SAFETY: the answer is there, so the system doesn't write until it is asked again.
            let messages = unsafe { &(*folder.request.0).messages };
            let messages: Vec<_> = Messages::new(messages, length as usize).collect();
            // Before anything else, because the system only remembers so many of them meanwhile.
            if folder.ask() {
                let path = folder.path.clone();
                self.failures.remove(&path);
                // More has happened than there was room for.
                let mut must_follow = length == 0;
                if must_follow {
                    told.add_all();
                }
                for (what, name) in messages {
                    must_follow |= self.wanted.hear(&path, what, name, told);
                }
                return must_follow;
            }
        }
        // Mostly the folder was deleted.
        if let Some(folder) = self.folders.remove(&number) {
            // SAFETY: there is no request, so nobody else has the handle and the memory.
            unsafe {
                CloseHandle(folder.handle);
                drop(Box::from_raw(folder.request.0));
            }
            *self.failures.entry(folder.path).or_default() += 1;
        }
        told.add_all();
        true
    }
}

impl Drop for System {
    fn drop(&mut self) {
        for (number, folder) in mem::take(&mut self.folders) {
            self.leave(number, folder);
        }
        // If one never comes, its memory stays the system's.
        while !self.leaving.is_empty()
            && let Some(arrival) = self.arrival(PATIENCE)
        {
            self.take(&arrival, &mut Told::default());
        }
    }
}

impl Folder {
    /// Asks for the next messages. What happens until then isn't lost.
    fn ask(&self) -> bool {
        // SAFETY: the memory is there until the answer has arrived, and nobody else reads or writes it meanwhile.
        let is_taken = unsafe {
            (*self.request.0).overlapped = OVERLAPPED::default();
            ReadDirectoryChangesW(
                self.handle,
                (&raw mut (*self.request.0).messages).cast(),
                (ROOM * 4) as u32,
                self.is_deep.into(),
                WHAT,
                null_mut(),
                &raw mut (*self.request.0).overlapped,
                None,
            )
        } != 0;
        #[cfg(test)]
        if self.refuses {
            // SAFETY: the handle is open.
            unsafe { CancelIoEx(self.handle, null()) };
        }
        is_taken
    }

    /// Whether this is what somebody finds at its path now.
    fn is_still_there(&self) -> bool {
        let there = open_to_ask(&self.path).and_then(|there| identity(there.as_raw_handle()));
        there.is_some() && there == identity(self.handle)
    }
}

impl Wanted {
    /// Understands one message of this folder. Gives whether folders have to be found again.
    fn hear(&self, folder: &Path, what: u32, name: OsString, told: &mut Told) -> bool {
        let is_short = has_short_name(Path::new(&name));
        let mut path = folder.join(name);
        if is_short {
            // It is one of the names that a file has for old programs, and nobody knows it by that.
            match fs::canonicalize(&path) {
                Ok(long) => path = long,
                // Nobody can say any more which one it was.
                Err(_) => {
                    told.add_all();
                    return true;
                }
            }
        }
        let own = key(&path);
        let entries = self.entries.get(&own);
        let mut inside = Vec::new();
        for (top, places) in own
            .ancestors()
            .skip(1)
            .filter_map(|at| Some((at, self.inside.get(at)?)))
        {
            // As the disk spells it, which only differs in the letters.
            let count = own.components().count() - top.components().count();
            let mut parts: Vec<_> = path.components().rev().take(count).collect();
            parts.reverse();
            let rest: PathBuf = parts.into_iter().collect();
            if !rest.iter().any(is_hidden) {
                inside.extend(
                    places
                        .iter()
                        .map(|place| (place.path.join(&rest), place.counts)),
                );
            }
        }
        let is_above = self.above.contains(&own);
        // Most of what happens in a project is somewhere else, such as in a folder for what is built.
        if entries.is_none() && inside.is_empty() && !is_above {
            return false;
        }
        let about = fs::symlink_metadata(&path).ok();
        let is_folder = about.as_ref().is_some_and(|about| about.is_dir());
        // What is in a folder tells by itself that it is different.
        if is_folder && what == FILE_ACTION_MODIFIED {
            return false;
        }
        let is_link = about.as_ref().is_some_and(|about| about.is_symlink());
        let mut must_follow = is_above;
        if is_above {
            told.add_all();
        }
        for place in entries.into_iter().flatten() {
            told.add(place.path.clone());
            must_follow |= about.is_none() || is_folder || is_link;
        }
        for (there, counts) in inside {
            if is_folder || counts(&there) {
                must_follow |= is_folder || is_link;
                told.add(there);
            } else if about.is_none() {
                // It was a folder, perhaps.
                told.add(there);
            }
        }
        must_follow
    }
}

/// A folder that has to be open.
#[derive(Debug)]
struct Needed {
    path: PathBuf,
    is_deep: bool,
    /// Only what happens to a folder in it matters.
    is_around: bool,
}

/// Leaves out the folders that others tell of.
fn as_few_as_possible(folders: Vec<(PathBuf, Depth)>) -> Vec<Needed> {
    let home = env::home_dir().map(|home| key(&home));
    // The disk, and what is around the folder of the user, have too much in them that is somebody else's.
    let may_be_deep = |path: &Path| {
        let own = key(path);
        path.parent().is_some() && !home.as_ref().is_some_and(|home| home.starts_with(own))
    };
    let mut deep = BTreeSet::new();
    for (path, depth) in &folders {
        let has_others = || {
            let mut others = folders.iter().filter(|(_, depth)| *depth != Depth::Around);
            others.any(|(other, _)| other != path && other.starts_with(path))
        };
        let is_whole = *depth == Depth::Entries && may_be_deep(path) && has_others();
        if *depth == Depth::All || is_whole {
            deep.insert(path.clone());
        }
    }
    let is_in = |path: &Path| path.ancestors().skip(1).any(|around| deep.contains(around));
    // Whether there is nothing else in it that matters.
    let mut few: BTreeMap<PathBuf, bool> = BTreeMap::new();
    for (path, depth) in folders {
        if !is_in(&path) {
            *few.entry(path).or_insert(true) &= depth == Depth::Around;
        }
    }
    let needed = few.into_iter().map(|(path, is_around)| Needed {
        is_deep: deep.contains(&path),
        path,
        is_around,
    });
    needed.collect()
}

impl System {
    /// This folder has to be where it is.
    fn above_and(&mut self, folder: &Path, depth: Depth) -> PathBuf {
        let folder = long(folder);
        if let Some(around) = folder.parent() {
            // Those further above can't get another name while this one is open.
            self.wanted.above.insert(key(&folder));
            self.wanted.folders.push((around.to_owned(), Depth::Around));
        }
        self.wanted.folders.push((folder.clone(), depth));
        self.hears_all &= is_local(&folder);
        folder
    }
}

impl Follow for System {
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place) {
        let folder = self.above_and(folder, Depth::Entries);
        let mut path = folder.join(name);
        if has_short_name(Path::new(name)) {
            match fs::symlink_metadata(&path) {
                Ok(about) if about.is_symlink() => {}
                Ok(_) => path = long(&path),
                // It can come by its long name, and nobody knows that yet.
                Err(_) => self.hears_all = false,
            }
        }
        let places = self.wanted.entries.entry(key(&path)).or_default();
        if !places.iter().any(|other| other.path == place.path) {
            places.push(place.clone());
        }
    }

    fn above(&mut self, _: &Path) {}

    fn inside(&mut self, folder: &Path, place: &Place, is_top: bool) {
        if is_top {
            let folder = self.above_and(folder, Depth::All);
            let places = self.wanted.inside.entry(key(&folder)).or_default();
            if !places.iter().any(|other| other.path == place.path) {
                places.push(place.clone());
            }
        }
    }
}

/// The messages of an answer: what has happened, and the name of the file.
struct Messages<'a> {
    rest: Option<&'a [u8]>,
}

impl<'a> Messages<'a> {
    fn new(all: &'a [u32; ROOM], length: usize) -> Self {
        // SAFETY: these are the same bytes, and a byte has no conditions.
        let bytes = unsafe { std::slice::from_raw_parts(all.as_ptr().cast(), size_of_val(all)) };
        Self {
            rest: bytes.get(..length),
        }
    }
}

impl Iterator for Messages<'_> {
    type Item = (u32, OsString);

    fn next(&mut self) -> Option<Self::Item> {
        let all = self.rest.take()?;
        let number = |at: usize| {
            let bytes = all.get(at..at + 4)?;
            Some(u32::from_ne_bytes(bytes.try_into().ok()?))
        };
        // Where the next one begins, what has happened, and the length of the name, both in bytes.
        let (next, what, length) = (number(0)?, number(4)?, number(8)?);
        if next > 0 {
            self.rest = all.get(next as usize..);
        }
        let name = all.get(12..12 + length as usize)?.chunks_exact(2);
        let name: Vec<u16> = name
            .map(|two| u16::from_ne_bytes([two[0], two[1]]))
            .collect();
        Some((what, OsString::from_wide(&name)))
    }
}

/// For the system: with a zero at the end, and in the form in which a path can be longer than 260 letters.
fn wide(path: &Path) -> Vec<u16> {
    let text = path.as_os_str();
    let (start, skipped) = match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => (r"\\?\", 0),
            // `\\computer\share`
            Prefix::UNC(..) => (r"\\?\UNC\", 2),
            _ => ("", 0),
        },
        _ => ("", 0),
    };
    let start = OsStr::new(start).encode_wide();
    start
        .chain(text.encode_wide().skip(skipped))
        .chain([0])
        .collect()
}

/// The path by which something is known here. Names that only differ in upper and lower case are the same, and so are the two forms of a path.
fn key(path: &Path) -> PathBuf {
    let text = small(path.as_os_str());
    match text.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) => match rest.strip_prefix(r"unc\") {
            Some(rest) => format!(r"\\{rest}").into(),
            None => rest.into(),
        },
        None => text.into(),
    }
}

/// The path with the whole names of folders that are given by their short ones. It has no links.
fn long(path: &Path) -> PathBuf {
    let is_short = has_short_name(path);
    let whole = is_short.then(|| fs::canonicalize(path).ok()).flatten();
    whole.unwrap_or_else(|| path.to_owned())
}

/// Whether a path can have a name that Windows has made for old programs, such as `MOSAIC~1.TOM`.
fn has_short_name(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut pairs = bytes.windows(2);
    pairs.any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit())
}

/// Opens a file or a folder only to ask about it.
fn open_to_ask(path: &Path) -> Option<File> {
    let mut how = File::options();
    let how = how.access_mode(0).share_mode(SHARED);
    how.custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path).ok()
}

/// What the system knows about something open.
fn ask(handle: HANDLE) -> Option<BY_HANDLE_FILE_INFORMATION> {
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: there is room for the answer, and a handle that isn't open would only give an error.
    let is_known = unsafe { GetFileInformationByHandle(handle, &mut about) } != 0;
    is_known.then_some(about)
}

/// The disk and the number on it. No other file or folder that is there at the same time has the same.
fn identity(handle: HANDLE) -> Option<(u32, u32, u32)> {
    let about = ask(handle)?;
    let (disk, high, low) = (
        about.dwVolumeSerialNumber,
        about.nFileIndexHigh,
        about.nFileIndexLow,
    );
    Some((disk, high, low))
}

/// How many names a file has.
pub(crate) fn names(file: &Path) -> u64 {
    let about = open_to_ask(file).and_then(|file| ask(file.as_raw_handle()));
    about.map_or(1, |about| about.nNumberOfLinks.into())
}

/// Whether nobody else can change files here.
fn is_local(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: the name ends with a zero.
    if !LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) }) {
        return false;
    }
    let mut kind = [0; 32];
    // SAFETY: the name ends with a zero, there is as much room as it says, and the other answers aren't wanted.
    let is_known = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            kind.as_mut_ptr(),
            kind.len() as u32,
        )
    } != 0;
    let length = kind.iter().position(|letter| *letter == 0);
    let kind = OsString::from_wide(&kind[..length.unwrap_or(0)]);
    // A disk that isn't there has no kind. Whoever opens a folder on it finds that out.
    !is_known || OWN.iter().any(|own| kind.eq_ignore_ascii_case(own))
}
