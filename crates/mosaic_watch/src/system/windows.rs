//! `ReadDirectoryChangesW`, which follows a folder with or without everything below it. Its answers arrive at a port, where this waits.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Duration;
use std::{fs, mem};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ACTION_MODIFIED, FILE_ACTION_RENAMED_NEW_NAME, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, OPEN_EXISTING,
    ReadDirectoryChangesW,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
    PostQueuedCompletionStatus,
};

use crate::follow::{Follow, follow};
use crate::{Place, Told, is_hidden};

/// What is told of a file. When a program only reads it, nothing is.
const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME
    | FILE_NOTIFY_CHANGE_DIR_NAME
    | FILE_NOTIFY_CHANGE_SIZE
    | FILE_NOTIFY_CHANGE_LAST_WRITE;

/// Room for messages, in numbers of four bytes. A folder on another computer allows no more.
const ROOM: usize = (64 << 10) / 4;

/// What arrives when somebody rings, in the place of a folder's number.
const RUNG: usize = 0;

/// How long the end waits for the system to let go of the memory that it was given.
const PATIENCE: u32 = 1000;

/// The kinds of disks on which others can't change files without this computer: sticks, disks, and those in memory.
const LOCAL: [u32; 3] = [2, 3, 6];

#[derive(Debug)]
pub(crate) struct System {
    bell: Bell,
    places: Vec<Place>,
    /// By the numbers with which their answers arrive.
    folders: HashMap<usize, Folder>,
    /// Those that aren't followed any more, until the system has let go of their memory.
    leaving: HashMap<usize, Request>,
    /// Those from before, while folders are found again.
    before: HashMap<usize, Folder>,
    next: usize,
    hears_all: bool,
    /// How often the system has let it go on.
    #[cfg(test)]
    pub turns: usize,
}

/// A folder that is followed. While its handle is open, no folder above it can get another name.
#[derive(Debug)]
struct Folder {
    handle: HANDLE,
    path: PathBuf,
    is_deep: bool,
    request: Request,
    /// Everything in it counts, as if it were at these places.
    inside: Vec<Place>,
    /// The places that depend on single entries, by the names in small letters.
    entries: HashMap<OsString, Vec<Place>>,
    /// Folders in it that are on the way to a place, by their names in small letters.
    above: HashSet<OsString>,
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
            before: HashMap::new(),
            next: RUNG + 1,
            hears_all: false,
            #[cfg(test)]
            turns: 0,
        }
    }

    pub fn follow(&mut self, places: Vec<Place>) {
        self.places = places;
        self.follow_again();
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

    /// Finds all folders again. Those that are followed already stay so meanwhile, and nothing of them is lost.
    fn follow_again(&mut self) {
        self.before = mem::take(&mut self.folders);
        self.hears_all = self.bell.0.is_some();
        let places = mem::take(&mut self.places);
        for place in &places {
            follow(place, self);
        }
        self.places = places;
        for (number, folder) in mem::take(&mut self.before) {
            self.leave(number, folder);
        }
    }

    fn leave(&mut self, number: usize, folder: Folder) {
        // SAFETY: the handle is open until here. The memory stays until the answer to this has arrived.
        unsafe {
            CancelIoEx(folder.handle, null());
            CloseHandle(folder.handle);
        }
        self.leaving.insert(number, folder.request);
    }

    /// Another folder can be at this path now, and the handles would go on with the old ones.
    fn leave_all(&mut self, path: &Path) {
        let path = small(path.as_os_str());
        let is_it = |folder: &Folder| Path::new(&small(folder.path.as_os_str())).starts_with(&path);
        let old = self.folders.iter().filter(|(_, folder)| is_it(folder));
        let old: Vec<usize> = old.map(|(number, _)| *number).collect();
        for number in old {
            if let Some(folder) = self.folders.remove(&number) {
                self.leave(number, folder);
            }
        }
    }

    /// Follows a folder, or goes on with it.
    fn folder(&mut self, path: &Path, is_deep: bool) -> Option<&mut Folder> {
        let is_it = |folder: &Folder| folder.path == path && folder.is_deep == is_deep;
        let find = |all: &HashMap<usize, Folder>| {
            let mut all = all.iter();
            all.find_map(|(number, folder)| is_it(folder).then_some(*number))
        };
        if let Some(number) = find(&self.folders) {
            return self.folders.get_mut(&number);
        }
        let (number, folder) = match find(&self.before) {
            Some(number) => {
                let mut folder = self.before.remove(&number)?;
                folder.inside.clear();
                folder.entries.clear();
                folder.above.clear();
                (number, folder)
            }
            None => self.open(path, is_deep)?,
        };
        self.hears_all &= is_local(path);
        Some(self.folders.entry(number).or_insert(folder))
    }

    fn open(&mut self, path: &Path, is_deep: bool) -> Option<(usize, Folder)> {
        let port = self.bell.0.as_ref()?.0;
        let name = wide(path.as_os_str());
        // SAFETY: the name ends with a zero. Others may do with the folder what they want.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            // SAFETY: it only asks for the number of the error.
            let error = unsafe { GetLastError() };
            // The folder that it was in tells when it is gone.
            self.hears_all &= [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&error);
            return None;
        }
        let number = self.next;
        self.next += 1;
        let folder = Folder {
            handle,
            path: path.to_owned(),
            is_deep,
            request: Request(Box::into_raw(Box::new(Answer {
                overlapped: OVERLAPPED::default(),
                messages: [0; ROOM],
            }))),
            inside: Vec::new(),
            entries: HashMap::new(),
            above: HashSet::new(),
        };
        // SAFETY: both handles are open.
        let is_joined = !unsafe { CreateIoCompletionPort(handle, port, number, 0) }.is_null();
        if is_joined && folder.ask() {
            return Some((number, folder));
        }
        self.hears_all = false;
        // SAFETY: there is no request, so nobody else has the memory.
        unsafe {
            CloseHandle(handle);
            drop(Box::from_raw(folder.request.0));
        }
        None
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
        #[cfg(test)]
        {
            self.turns += 1;
        }
        if self.bell.0.is_none() {
            std::thread::sleep(Duration::from_millis(limit.into()));
        }
        let mut must_follow = false;
        while let Some(arrival) = next {
            must_follow |= self.take(&arrival, told);
            next = self.arrival(0);
        }
        if must_follow {
            self.follow_again();
        }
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
                // More has happened than there was room for.
                let mut must_follow = length == 0;
                if must_follow {
                    told.add_all();
                }
                let mut others = Vec::new();
                for (what, name) in messages {
                    must_follow |= folder.hear(what, &name, told, &mut others);
                }
                others.iter().for_each(|path| self.leave_all(path));
                return must_follow;
            }
        }
        // The folder was deleted.
        if let Some(folder) = self.folders.remove(&number) {
            // SAFETY: there is no request, so nobody else has the handle and the memory.
            unsafe {
                CloseHandle(folder.handle);
                drop(Box::from_raw(folder.request.0));
            }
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
        unsafe {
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
            ) != 0
        }
    }

    /// Understands one message. Gives whether folders have to be found again, and adds to `others` where there is another one or none now.
    fn hear(&self, what: u32, name: &OsStr, told: &mut Told, others: &mut Vec<PathBuf>) -> bool {
        let mut name = PathBuf::from(name);
        let mut path = self.path.join(&name);
        if has_short_name(&name) {
            // It is one of the names that a file has for old programs, and nobody knows it by that.
            let whole = |path: &Path| fs::canonicalize(path).ok();
            let long = whole(&path).zip(whole(&self.path));
            let long = long.and_then(|(path, top)| Some(path.strip_prefix(top).ok()?.to_owned()));
            let Some(long) = long else {
                told.add_all();
                return true;
            };
            path = self.path.join(&long);
            name = long;
        }
        let about = fs::symlink_metadata(&path).ok();
        let is_folder = about.as_ref().is_some_and(|about| about.is_dir());
        // What is in a folder tells by itself that it is different.
        if is_folder && what == FILE_ACTION_MODIFIED {
            return false;
        }
        let is_link = about.as_ref().is_some_and(|about| about.is_symlink());
        // Nobody tells when a file is closed. But then its size and time come.
        let is_done =
            about.is_some() && [FILE_ACTION_MODIFIED, FILE_ACTION_RENAMED_NEW_NAME].contains(&what);
        let own_name = small(name.as_os_str());
        let mut must_follow = self.above.contains(&own_name);
        if must_follow {
            told.add_all();
        }
        for place in self.entries.get(&own_name).into_iter().flatten() {
            told.add(place.path.clone(), is_done && !is_folder);
            must_follow |= about.is_none() || is_folder || is_link;
        }
        if must_follow {
            others.push(path.clone());
        }
        if name.iter().any(is_hidden) {
            return must_follow;
        }
        for place in &self.inside {
            let there = place.path.join(&name);
            if is_folder || (place.counts)(&there) {
                told.add(there, is_done && !is_folder);
                must_follow |= is_folder || is_link;
            } else if about.is_none() {
                // It was a folder, perhaps.
                told.add_perhaps(there);
            }
        }
        must_follow
    }
}

impl Follow for System {
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place) {
        if let (Some(around), Some(own)) = (folder.parent(), folder.file_name()) {
            // Those further above can't get another name while this one is open.
            let hears_all = self.hears_all;
            match self.folder(around, false) {
                Some(around) => _ = around.above.insert(small(own)),
                // Who can't read it can't change it either.
                None => self.hears_all = hears_all,
            }
        }
        if let Some(folder) = self.folder(folder, false) {
            let places = folder.entries.entry(small(name)).or_default();
            if !places.iter().any(|other| other.path == place.path) {
                places.push(place.clone());
            }
        }
    }

    fn above(&mut self, _: &Path) {}

    fn inside(&mut self, folder: &Path, place: &Place, is_top: bool) {
        if is_top
            && let Some(folder) = self.folder(folder, true)
            && !folder.inside.iter().any(|other| other.path == place.path)
        {
            folder.inside.push(place.clone());
        }
    }
}

/// The messages of an answer: what has happened, and the name of the file.
struct Messages<'a> {
    rest: Option<&'a [u32]>,
}

impl<'a> Messages<'a> {
    fn new(all: &'a [u32], length: usize) -> Self {
        Self {
            rest: Some(&all[..length.div_ceil(4).min(all.len())]),
        }
    }
}

impl Iterator for Messages<'_> {
    type Item = (u32, OsString);

    fn next(&mut self) -> Option<Self::Item> {
        let all = self.rest.take()?;
        // Where the next one begins, what has happened, and the length of the name, both in bytes.
        let &[next, what, length, ref name @ ..] = all else {
            return None;
        };
        if next > 0 {
            self.rest = all.get(next as usize / 4..);
        }
        let halves = name.iter().flat_map(|two| {
            let bytes = two.to_ne_bytes();
            [
                u16::from_ne_bytes([bytes[0], bytes[1]]),
                u16::from_ne_bytes([bytes[2], bytes[3]]),
            ]
        });
        let name: Vec<u16> = halves.take(length as usize / 2).collect();
        Some((what, OsString::from_wide(&name)))
    }
}

/// For the system: with a zero at the end.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Names that only differ in upper and lower case are the same.
fn small(name: &OsStr) -> OsString {
    name.to_string_lossy().to_lowercase().into()
}

/// Whether a name can be one that Windows has made for old programs, such as `MOSAIC~1.TOM`.
fn has_short_name(name: &Path) -> bool {
    let bytes = name.as_os_str().as_encoded_bytes();
    let mut pairs = bytes.windows(2);
    pairs.any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit())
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
    LOCAL.contains(&unsafe { GetDriveTypeW(root.as_ptr()) })
}
