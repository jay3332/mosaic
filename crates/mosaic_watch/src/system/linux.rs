//! inotify, which follows single folders. So each folder below a place has a watch, and messages have the name of an entry in it.

use std::collections::HashMap;
use std::ffi::{CString, OsStr, OsString, c_int};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, mem};

use crate::follow::{Follow, follow};
use crate::{Place, Told, is_hidden};

/// What happens to the entries of a folder. Nothing of it happens when a file is only read.
const ENTRIES: u32 = libc::IN_MODIFY
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO;

/// What happens to a folder itself. When a folder above it gets another name, only that one is told.
const ITSELF: u32 = libc::IN_MOVE_SELF | libc::IN_DELETE_SELF;

/// Where every change is one of this computer, so that it is told: numbers of `statfs`. On network disks, FUSE and what a virtual machine shares
/// with its host, files also change without a message. A kind that nobody has thought of here counts as one of those.
const LOCAL: [u32; 9] = [
    0xEF53,      // ext2, ext3 and ext4
    0x9123_683E, // Btrfs
    0x5846_5342, // XFS
    0xF2F5_2010, // F2FS
    0x2FC1_2FC1, // ZFS
    0xCA45_1A4E, // bcachefs
    0xF15F,      // eCryptfs
    0x0102_1994, // tmpfs
    0x794C_7630, // overlayfs, as in containers
];

/// Errors for a folder that has another name by now, or is something else.
const GONE: [c_int; 3] = [libc::ENOENT, libc::ENOTDIR, libc::ELOOP];

/// How often it begins anew when folders get other names while it follows them.
const TRIES: usize = 5;

#[derive(Debug)]
pub(crate) struct System {
    /// Where messages arrive. Nothing if the system doesn't give one, because the user has too many of them already.
    queue: Option<OwnedFd>,
    bell: Bell,
    places: Vec<Place>,
    /// The folders by the numbers of their watches.
    folders: HashMap<c_int, Folder>,
    /// The numbers by the paths, with what each watch waits for.
    numbers: HashMap<PathBuf, (c_int, u32)>,
    hears_all: bool,
    /// A folder was gone before it could be followed.
    was_late: bool,
    /// How often the system has let it go on.
    #[cfg(test)]
    pub turns: usize,
    /// How many watches it may have.
    #[cfg(test)]
    pub most: usize,
}

/// A folder that is followed.
#[derive(Debug, Default)]
struct Folder {
    path: PathBuf,
    /// It is on the way to a place.
    is_above: bool,
    /// Everything in it counts, as if it were at these places.
    inside: Vec<Place>,
    /// The places that depend on single entries.
    entries: HashMap<OsString, Vec<Place>>,
}

/// A number that `poll` waits for.
#[derive(Clone, Debug)]
pub(crate) struct Bell(Option<Arc<OwnedFd>>);

impl Bell {
    fn new() -> Self {
        // SAFETY: it has no conditions, and the result is checked before it is used.
        let number = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        Self(owned(number).map(Arc::new))
    }

    pub fn ring(&self) {
        if let Some(bell) = &self.0 {
            let one = 1u64;
            // SAFETY: eight bytes can be read there. If it doesn't take them, it rings already.
            unsafe { libc::write(bell.as_raw_fd(), (&raw const one).cast(), 8) };
        }
    }

    /// Makes it silent again.
    fn hush(&self) {
        if let Some(bell) = &self.0 {
            let mut count = 0u64;
            // SAFETY: there is room for eight bytes, and it doesn't wait.
            unsafe { libc::read(bell.as_raw_fd(), (&raw mut count).cast(), 8) };
        }
    }
}

/// Closes a new descriptor at the end, if it is one.
fn owned(number: c_int) -> Option<OwnedFd> {
    // SAFETY: the system has just made it, and nobody else has it.
    (number >= 0).then(|| unsafe { OwnedFd::from_raw_fd(number) })
}

impl System {
    pub fn new() -> Self {
        // SAFETY: it has no conditions, and the result is checked before it is used.
        let queue = owned(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) });
        Self {
            queue,
            bell: Bell::new(),
            places: Vec::new(),
            folders: HashMap::new(),
            numbers: HashMap::new(),
            hears_all: false,
            was_late: false,
            #[cfg(test)]
            turns: 0,
            #[cfg(test)]
            most: usize::MAX,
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

    /// Finds all folders again. Those that are followed already stay so meanwhile, and nothing of them is lost.
    fn follow_again(&mut self) {
        let mut before = HashMap::new();
        for turn in 1..=TRIES {
            before.extend(self.folders.drain());
            self.numbers.clear();
            self.was_late = false;
            // Without a bell nobody could end a wait, so there must be a limit for it.
            self.hears_all = self.queue.is_some() && self.bell.0.is_some();
            let places = mem::take(&mut self.places);
            for place in &places {
                follow(place, self);
            }
            self.places = places;
            if !self.was_late {
                break;
            }
            self.hears_all &= turn < TRIES;
        }
        for number in before.into_keys() {
            if !self.folders.contains_key(&number) {
                self.give_up(number);
            }
        }
    }

    /// How many folders are followed, which the system has to say as well.
    #[cfg(test)]
    pub fn folder_count(&self) -> usize {
        let queue = self.queue.as_ref().expect("a queue").as_raw_fd();
        let about = fs::read_to_string(format!("/proc/self/fdinfo/{queue}")).expect("a file");
        let watches = about.lines().filter(|line| line.starts_with("inotify "));
        assert_eq!(watches.count(), self.folders.len());
        self.folders.len()
    }

    fn give_up(&self, number: c_int) {
        if let Some(queue) = &self.queue {
            // SAFETY: it only takes numbers. If the folder is gone, there is no such watch any more, and nothing happens.
            unsafe { libc::inotify_rm_watch(queue.as_raw_fd(), number as _) };
        }
    }

    /// Follows a folder, also for this. Otherwise it gives the number of the error.
    fn watch(&mut self, path: &Path, what: u32) -> Result<&mut Folder, c_int> {
        let known = self.numbers.get(path).copied();
        let number = match known {
            Some((number, all)) if all & what == what => number,
            _ => {
                let number = self.add(path, what)?;
                let all = known.map_or(0, |(_, all)| all) | what;
                self.numbers.insert(path.to_owned(), (number, all));
                number
            }
        };
        let folder = self.folders.entry(number).or_default();
        if folder.path.as_os_str().is_empty() {
            folder.path = path.to_owned();
        } else if folder.path != path {
            // One folder at two places, as with `mount --bind`. Messages only have the number, so nobody knows which path they are about.
            self.hears_all = false;
        }
        Ok(folder)
    }

    fn add(&mut self, path: &Path, what: u32) -> Result<c_int, c_int> {
        #[cfg(test)]
        if self.folders.len() >= self.most {
            self.hears_all = false;
            return Err(libc::ENOSPC);
        }
        let queue = self.queue.as_ref().ok_or(libc::EMFILE)?;
        let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| libc::EINVAL)?;
        let how =
            libc::IN_ONLYDIR | libc::IN_DONT_FOLLOW | libc::IN_EXCL_UNLINK | libc::IN_MASK_ADD;
        // SAFETY: the name ends with a zero, and is there until this returns.
        let number =
            unsafe { libc::inotify_add_watch(queue.as_raw_fd(), name.as_ptr(), what | how) };
        if number >= 0 {
            return Ok(number);
        }
        let error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        // Who can't read a folder can't find files in it either. When that changes, the folder above it tells.
        if !GONE.contains(&error) && ![libc::EACCES, libc::EPERM].contains(&error) {
            // As many as the user may have, or no memory.
            self.hears_all = false;
        }
        Err(error)
    }

    /// Reads all messages that are there.
    fn read(&mut self, told: &mut Told) {
        let Some(queue) = self.queue.as_ref().map(AsRawFd::as_raw_fd) else {
            return;
        };
        let mut must_follow = false;
        // As numbers of four bytes, because a message begins at a multiple of that.
        let mut buffer = [0u32; 4096];
        loop {
            // SAFETY: there is room for as many bytes as it says.
            let length =
                unsafe { libc::read(queue, buffer.as_mut_ptr().cast(), mem::size_of_val(&buffer)) };
            if length <= 0 {
                if length < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            // SAFETY: the system has filled so many bytes of it.
            let mut rest = unsafe {
                std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize)
            };
            while let Some((message, name, after)) = first(rest) {
                must_follow |= self.hear(message, name, told);
                rest = after;
            }
        }
        if must_follow {
            self.follow_again();
        }
    }

    /// Understands one message. Gives whether folders have to be found again.
    fn hear(&mut self, (number, what): (c_int, u32), name: &OsStr, told: &mut Told) -> bool {
        if what & libc::IN_Q_OVERFLOW != 0 {
            told.add_all();
            return true;
        }
        let Some(folder) = self.folders.get(&number) else {
            return false;
        };
        if what & libc::IN_IGNORED != 0 {
            // Its number is never given again.
            self.numbers.remove(&folder.path);
            self.folders.remove(&number);
            return false;
        }
        if what & (ITSELF | libc::IN_UNMOUNT) != 0 {
            let matters = folder.is_above || what & libc::IN_UNMOUNT != 0;
            if matters {
                told.add_all();
            }
            return matters;
        }
        if name.is_empty() {
            // About the folder itself, such as who may read it.
            return false;
        }
        let is_folder = what & libc::IN_ISDIR != 0;
        let is_there = what & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0;
        let is_done = what & (libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO) != 0;
        let mut matters = false;
        let mut tell = |path: PathBuf| {
            matters = true;
            // Others may read it now, which doesn't say whether somebody still writes.
            let is_done = is_done
                || what & libc::IN_ATTRIB != 0 && told.at.get(&path).copied().unwrap_or(true);
            told.add(path, is_done && !is_folder);
        };
        for place in folder.entries.get(name).into_iter().flatten() {
            tell(place.path.clone());
        }
        if !is_hidden(name) {
            for place in &folder.inside {
                let path = place.path.join(name);
                if is_folder || (place.counts)(&path) {
                    tell(path);
                }
            }
        }
        let is_link = || fs::symlink_metadata(folder.path.join(name)).is_ok_and(|d| d.is_symlink());
        matters && (is_folder || is_there && is_link())
    }

    /// Waits until something was told or the bell rings, or until `limit` is over.
    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        let of = |file: Option<c_int>| libc::pollfd {
            // Negative ones are left out.
            fd: file.unwrap_or(-1),
            events: libc::POLLIN,
            revents: 0,
        };
        let mut files = [
            of(self.queue.as_ref().map(AsRawFd::as_raw_fd)),
            of(self.bell.0.as_ref().map(|bell| bell.as_raw_fd())),
        ];
        let limit = limit.map_or(-1, |limit| {
            c_int::try_from(limit.as_micros().div_ceil(1000)).unwrap_or(c_int::MAX)
        });
        // SAFETY: there are as many as it says. If a signal ends it, nothing was told, and whoever has called it goes on waiting.
        unsafe { libc::poll(files.as_mut_ptr(), files.len() as _, limit) };
        #[cfg(test)]
        {
            self.turns += 1;
        }
        if files[1].revents != 0 {
            self.bell.hush();
            told.is_woken = true;
        }
        if files[0].revents != 0 {
            self.read(told);
        }
    }
}

impl Follow for System {
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place) {
        if let Ok(folder) = self.watch(folder, ENTRIES | ITSELF) {
            folder.is_above = true;
            let places = folder.entries.entry(name.to_owned()).or_default();
            if !places.iter().any(|other| other.path == place.path) {
                places.push(place.clone());
            }
        }
        self.hears_all &= is_local(folder);
    }

    fn above(&mut self, folder: &Path) {
        match self.watch(folder, ITSELF) {
            Ok(folder) => folder.is_above = true,
            // Nobody has told that. The folders around it are only followed for themselves.
            Err(error) if GONE.contains(&error) => self.was_late = true,
            // Who can't read it, as `/home` on some computers, can't give it another name either.
            Err(_) => {}
        }
    }

    fn inside(&mut self, folder: &Path, place: &Place, _: bool) {
        // If it is gone by now, the folder that it was in tells.
        if let Ok(folder) = self.watch(folder, ENTRIES)
            && !folder.inside.iter().any(|other| other.path == place.path)
        {
            folder.inside.push(place.clone());
        }
        self.hears_all &= is_local(folder);
    }
}

/// The first message, the name in it, and the rest.
fn first(bytes: &[u8]) -> Option<((c_int, u32), &OsStr, &[u8])> {
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4)?;
        Some(u32::from_ne_bytes(bytes.try_into().ok()?))
    };
    // Between them is a number that both messages of a move have.
    let (watch, what, length) = (number(0)?, number(4)?, number(12)?);
    let name = bytes.get(16..16 + length as usize)?;
    // It is filled with zeros.
    let end = name.iter().position(|byte| *byte == 0);
    let name = OsStr::from_bytes(&name[..end.unwrap_or(name.len())]);
    let rest = &bytes[16 + length as usize..];
    Some(((watch as c_int, what), name, rest))
}

/// Whether nobody else can change files here.
fn is_local(folder: &Path) -> bool {
    let Ok(name) = CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: zeros are a value of it.
    let mut about: libc::statfs = unsafe { mem::zeroed() };
    // SAFETY: the name ends with a zero, and there is room for the answer.
    let is_known = unsafe { libc::statfs(name.as_ptr(), &mut about) } == 0;
    // A folder that isn't there any more says nothing about the others.
    !is_known || LOCAL.contains(&(about.f_type as u32))
}
