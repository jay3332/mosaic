//! inotify, which follows single folders. So each folder below a place has a watch, and messages have the name of an entry in it.

use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsStr, OsString, c_int};
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fs, io, mem};

use crate::follow::{Follow, below, follow};
use crate::{Place, Told, is_hidden, small};

/// What happens to the entries of a folder. Nothing of it happens when a file is only read.
const ENTRIES: u32 = libc::IN_MODIFY
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO;

/// What happens to a folder itself. When a folder above it gets another name, only that one is told. That it is deleted is only told once no
/// program has it open any more, or as its current folder, so the folder around it has to tell that as well.
const ITSELF: u32 = libc::IN_MOVE_SELF | libc::IN_DELETE_SELF | libc::IN_ATTRIB;

/// How a folder on the way to a place goes, as the one around it tells it.
const GOES: u32 = libc::IN_DELETE | libc::IN_MOVED_FROM;

/// The kernel's list of what is mounted where. Nothing tells of a disk that takes the place of a folder, only this list.
const MOUNTS: &str = "/proc/self/mountinfo";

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

/// Errors for a folder that this user may not read.
const CLOSED: [c_int; 2] = [libc::EACCES, libc::EPERM];

/// How often it begins anew when folders get other names while it follows them.
const TRIES: usize = 5;

#[derive(Debug)]
pub(crate) struct System {
    /// Where messages arrive. Nothing if the system doesn't give one, because the user has too many of them already.
    queue: Option<OwnedFd>,
    bell: Bell,
    /// It can be waited for, and says when something is mounted or not any more.
    mounts: Option<File>,
    /// What it has said the last time.
    list: Vec<u8>,
    /// Single files that are mounted, as somebody does it for a container. Who writes one from outside does it in another folder.
    mounted: Vec<PathBuf>,
    places: Vec<Place>,
    /// The folders by the numbers of their watches.
    folders: HashMap<c_int, Folder>,
    /// The numbers by the paths, with what each watch waits for.
    numbers: HashMap<PathBuf, (c_int, u32)>,
    hears_all: bool,
    /// A folder was gone before it could be followed.
    was_late: bool,
    /// Folders that have come into those that are followed, or that can be read now, each with the place as which it is told.
    new: Vec<(PathBuf, Place)>,
    /// How often the system has let it go on, and how many messages it has had for that.
    #[cfg(test)]
    pub turns: usize,
    #[cfg(test)]
    pub messages: usize,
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
    /// The folders in it that are on the way to a place.
    above: HashSet<OsString>,
    /// Everything in it counts, as if it were at these places.
    inside: Vec<Place>,
    /// The places that depend on single entries, by the names in small letters.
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
        let mounts = File::open(MOUNTS).ok();
        // Only now, because what is mounted after that is told.
        let list = fs::read(MOUNTS).unwrap_or_default();
        Self {
            queue,
            bell: Bell::new(),
            mounts,
            mounted: mounted_files(&list),
            list,
            places: Vec::new(),
            folders: HashMap::new(),
            numbers: HashMap::new(),
            hears_all: false,
            was_late: false,
            new: Vec::new(),
            #[cfg(test)]
            turns: 0,
            #[cfg(test)]
            messages: 0,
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
            self.new.clear();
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
        self.look_for_mounted();
    }

    /// Follows the folders that have come, without looking at all others.
    fn follow_new(&mut self) {
        for (folder, place) in mem::take(&mut self.new) {
            below(folder, &place, self);
        }
        self.look_for_mounted();
    }

    /// Nobody tells here when somebody writes to one of these files by its name outside.
    fn look_for_mounted(&mut self) {
        let is_ours = |file: &PathBuf| {
            let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
                return false;
            };
            let number = self.numbers.get(folder).map(|(number, _)| number);
            let Some(folder) = number.and_then(|number| self.folders.get(number)) else {
                return false;
            };
            let mut inside = folder.inside.iter();
            folder.entries.contains_key(&small(name))
                || !is_hidden(name) && inside.any(|place| (place.counts)(&place.path.join(name)))
        };
        self.hears_all &= !self.mounted.iter().any(is_ours);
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
        if !GONE.contains(&error) && !CLOSED.contains(&error) {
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
                #[cfg(test)]
                {
                    self.messages += 1;
                }
                must_follow |= self.hear(message, name, told);
                rest = after;
            }
        }
        if !must_follow && !self.new.is_empty() {
            self.follow_new();
            must_follow = self.was_late;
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
        if name.is_empty() {
            // About the folder itself, such as that it has another name, or who may read it. Those that aren't above a place are told by the one
            // around them as well.
            let matters = folder.is_above || what & libc::IN_UNMOUNT != 0;
            if matters {
                told.add_all();
            }
            return matters;
        }
        if what & GOES != 0 && folder.above.contains(name) {
            told.add_all();
            return true;
        }
        let is_folder = what & libc::IN_ISDIR != 0;
        let is_new = what & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0;
        let is_link = is_new
            && !is_folder
            && fs::symlink_metadata(folder.path.join(name)).is_ok_and(|data| data.is_symlink());
        let is_open = what & (libc::IN_CREATE | libc::IN_MODIFY) != 0 && !is_folder && !is_link;
        let mut tell = |path: PathBuf| {
            // Others may read it now, which doesn't say whether somebody still writes.
            if is_open || what & libc::IN_ATTRIB != 0 && told.open.contains(&path) {
                told.add_open(path);
            } else {
                told.add(path);
            }
        };
        let mut must_follow = false;
        for place in folder.entries.get(&small(name)).into_iter().flatten() {
            tell(place.path.clone());
            must_follow |= is_folder || is_link;
        }
        if !is_hidden(name) {
            for place in &folder.inside {
                let path = place.path.join(name);
                if is_folder {
                    if what & (libc::IN_CREATE | libc::IN_ATTRIB) != 0 {
                        let there = Place {
                            path: path.clone(),
                            counts: place.counts,
                        };
                        self.new.push((folder.path.join(name), there));
                    } else {
                        must_follow = true;
                    }
                    tell(path);
                } else if (place.counts)(&path) {
                    tell(path);
                    must_follow |= is_link;
                }
            }
        }
        must_follow
    }

    /// Waits until something was told or the bell rings, or until `limit` is over.
    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        let of = |file: Option<c_int>, events| libc::pollfd {
            // Negative ones are left out.
            fd: file.unwrap_or(-1),
            events,
            revents: 0,
        };
        let queue = self.queue.as_ref().map(AsRawFd::as_raw_fd);
        let mounts = self.mounts.as_ref().map(AsRawFd::as_raw_fd);
        let mut files = [
            of(queue, libc::POLLIN),
            of(
                self.bell.0.as_ref().map(|bell| bell.as_raw_fd()),
                libc::POLLIN,
            ),
            // It can always be read. That it has changed is something else, which is told once.
            of(mounts, libc::POLLPRI),
        ];
        let limit = limit.map_or(-1, |limit| {
            c_int::try_from(limit.as_micros().div_ceil(1000)).unwrap_or(c_int::MAX)
        });
        // SAFETY: there are as many as it says. If a signal ends it, nothing was told, and whoever has called it goes on waiting.
        unsafe { libc::poll(files.as_mut_ptr(), files.len() as _, limit) };
        let start = Instant::now();
        #[cfg(test)]
        {
            self.turns += 1;
        }
        if files[1].revents != 0 {
            self.bell.hush();
            told.is_woken = true;
        }
        if files[2].revents != 0 {
            #[cfg(test)]
            {
                self.messages += 1;
            }
            let list = fs::read(MOUNTS).unwrap_or_default();
            if list == self.list {
                // A kernel that says it without a reason would never let this sleep.
                self.mounts = None;
            } else {
                self.mounted = mounted_files(&list);
                self.list = list;
                self.follow_again();
                told.add_all();
            }
        }
        if files[0].revents != 0 {
            self.read(told);
        }
        told.took = start.elapsed();
    }
}

impl Follow for System {
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place) {
        match self.watch(folder, ENTRIES | ITSELF) {
            Ok(folder) => {
                folder.is_above = true;
                let places = folder.entries.entry(small(name)).or_default();
                if !places.iter().any(|other| other.path == place.path) {
                    places.push(place.clone());
                }
            }
            // The folder around it tells that.
            Err(error) if GONE.contains(&error) => {}
            // Who may only go through a folder can still open a file in it whose name he knows.
            Err(_) => self.hears_all = false,
        }
        self.hears_all &= is_local(folder);
    }

    fn above(&mut self, folder: &Path) {
        if let (Some(around), Some(name)) = (folder.parent(), folder.file_name())
            // If it can't be read, the folder itself still tells most of it.
            && let Ok(around) = self.watch(around, GOES)
        {
            around.above.insert(name.to_owned());
        }
        match self.watch(folder, ITSELF) {
            Ok(folder) => folder.is_above = true,
            // Nobody has told that, if it was before the one around it was followed.
            Err(error) if GONE.contains(&error) => self.was_late = true,
            // Who can't read it, as `/home` on some computers, still hears from the one around it.
            Err(_) => {}
        }
    }

    fn inside(&mut self, folder: &Path, place: &Place, _: bool) {
        // If it is gone by now, the folder that it was in tells. That one also tells when this one can be read, if it can't be yet. Until then
        // nobody finds files in it.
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

/// The single files among what is mounted.
fn mounted_files(list: &[u8]) -> Vec<PathBuf> {
    let places = list
        .split(|byte| *byte == b'\n')
        // `36 35 98:0 /from /where rw …`
        .filter_map(|line| line.split(|byte| *byte == b' ').nth(4))
        .map(unescaped);
    let is_file = |path: &PathBuf| fs::symlink_metadata(path).is_ok_and(|data| data.is_file());
    places.filter(is_file).collect()
}

/// A path in the list of mounts, where some characters are written as `\040`.
fn unescaped(mut text: &[u8]) -> PathBuf {
    let mut path = Vec::with_capacity(text.len());
    while let Some((byte, rest)) = text.split_first() {
        let digit = |at: usize| rest.get(at).filter(|byte| (b'0'..b'8').contains(byte));
        if *byte == b'\\'
            && let (Some(a), Some(b), Some(c)) = (digit(0), digit(1), digit(2))
        {
            let number = |digit: &u8| u32::from(digit - b'0');
            path.push((number(a) * 64 + number(b) * 8 + number(c)) as u8);
            text = &rest[3..];
        } else {
            path.push(*byte);
            text = rest;
        }
    }
    OsString::from_vec(path).into()
}
