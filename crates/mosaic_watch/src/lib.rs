//! The system tells when files change, so that nobody has to look at them again and again.
//!
//! A [`Listener`] follows files, and folders with everything below them. [`Listener::wait`] sleeps until something may have happened to one of
//! them, and says where. It doesn't say what: whoever listens looks there, and what he finds is the truth. So a message too much does no harm.
//!
//! | | It is told by |
//! |---|---|
//! | Linux, Android | inotify, with a watch for each folder, and the kernel's list of what is mounted |
//! | macOS | FSEvents, with one stream for all, and kqueue for the folders on the way to them |
//! | Windows | `ReadDirectoryChangesW`, for as few folders as possible |
//!
//! Not every change is told. On a network disk others can change files, and this computer hears nothing of it. A system may also allow fewer
//! watches than there are folders. [`Listener::hears_all`] says whether something of this is so. Then somebody has to look again and again as
//! well.
//!
//! Some things are told late or never, and it can't say so: macOS and Windows may only tell of a file when the program that writes it closes it,
//! and what somebody writes through memory isn't told anywhere. So whoever must not miss a change also looks when nothing is told, but rarely.

// Where the system tells nothing, most of this isn't needed.
#![cfg_attr(
    not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        windows
    )),
    allow(dead_code)
)]

mod follow;
mod system;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{mem, thread};

use system::{Bell, System};

/// While messages come without an end, this many times as long as it took to understand the last ones, no others are read. They gather meanwhile,
/// and many of them take hardly longer than one.
const REST: u32 = 4;

/// The shortest and the longest such rest.
const SHORTEST: Duration = Duration::from_millis(5);
const LONGEST: Duration = Duration::from_millis(250);

/// A file, or a folder with everything below it. It doesn't have to be there yet.
#[derive(Clone, Debug)]
pub struct Place {
    /// Where it is. This is also how it is told of, whatever links are on the way.
    pub path: PathBuf,
    /// Which files count, if this is a folder. Those that are hidden never do, nor what is in hidden folders.
    pub counts: fn(&Path) -> bool,
}

/// What [`Listener::wait`] gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Heard {
    /// The time is over, or somebody has woken the listener.
    Nothing,
    /// Something may have happened to these files, and to everything below those that are folders. Sorted.
    At(Vec<PathBuf>),
    /// Something may have happened to any file.
    Anywhere,
}

/// Hears from the system what happens to files.
#[derive(Debug)]
pub struct Listener {
    system: System,
    told: Told,
    /// It was woken while it had something else to tell.
    is_woken: bool,
    /// Before this, it lets messages gather.
    next: Instant,
}

/// Ends the wait of a [`Listener`] from any thread: the one that goes on, or otherwise the next one.
#[derive(Clone, Debug)]
pub struct Waker(Bell);

impl Waker {
    /// Ends the wait.
    pub fn wake(&self) {
        self.0.ring();
    }
}

impl Listener {
    /// Follows nothing yet.
    pub fn new() -> Self {
        Self {
            system: System::new(),
            told: Told::default(),
            is_woken: false,
            next: Instant::now(),
        }
    }

    /// Follows these places from now on, and none of those before. What has happened until this returns may never be told, so whoever listens
    /// looks at everything after that.
    pub fn follow(&mut self, places: Vec<Place>) {
        self.system.follow(places);
    }

    /// Whether everything that happens in the places is told, as far as this knows. This can become different while it waits, as when a folder
    /// comes that is on another disk.
    pub fn hears_all(&self) -> bool {
        self.system.hears_all()
    }

    /// Whether a program has begun to write this file and hasn't closed it yet, as far as the system says that. Windows says nothing of it.
    pub fn is_open(&self, file: &Path) -> bool {
        self.told.open.contains(file)
    }

    /// Something that ends a wait.
    pub fn waker(&self) -> Waker {
        Waker(self.system.bell())
    }

    /// Sleeps until something may have happened, and gives nothing after `limit`, and when it is woken. A change of many files comes in parts, and
    /// one of a single file can, too: so whoever listens also waits until nothing comes any more.
    pub fn wait(&mut self, limit: Option<Duration>) -> Heard {
        let start = Instant::now();
        let left = || limit.map(|limit| limit.saturating_sub(start.elapsed()));
        loop {
            if mem::take(&mut self.is_woken) {
                return Heard::Nothing;
            }
            let rest = self.next.saturating_duration_since(Instant::now());
            let rest = left().map_or(rest, |left| left.min(rest));
            if !rest.is_zero() {
                thread::sleep(rest);
            }
            let left = left();
            self.system.wait(left, &mut self.told);
            self.is_woken = mem::take(&mut self.told.is_woken);
            // Also after messages about something else, such as what a build writes beside the places.
            self.next = Instant::now() + (self.told.took * REST).clamp(SHORTEST, LONGEST);
            if mem::take(&mut self.told.is_new) {
                return self.told.heard();
            }
            if left.is_some_and(|left| left.is_zero()) {
                return Heard::Nothing;
            }
        }
    }
}

impl Default for Listener {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a file has more names than this one (hard links). Nobody tells of it when it is written by another one.
pub fn has_other_names(file: &Path, about: &Metadata) -> bool {
    system::names(file, about) > 1
}

/// What the system has told since the last wait.
#[derive(Debug, Default)]
struct Told {
    at: BTreeSet<PathBuf>,
    is_anywhere: bool,
    /// Something was added.
    is_new: bool,
    /// Somebody has rung the bell.
    is_woken: bool,
    /// How long it took to understand the messages.
    took: Duration,
    /// Files that a program has begun to write. They stay here until it has closed them.
    open: BTreeSet<PathBuf>,
}

impl Told {
    /// Something has happened at this place.
    fn add(&mut self, place: PathBuf) {
        self.open.retain(|file| !file.starts_with(&place));
        self.at.insert(place);
        self.is_new = true;
    }

    /// The same for a file that a program still writes.
    #[cfg(not(windows))]
    fn add_open(&mut self, file: PathBuf) {
        self.open.insert(file.clone());
        self.at.insert(file);
        self.is_new = true;
    }

    /// Something has happened, and nobody knows where.
    fn add_all(&mut self) {
        self.open.clear();
        self.is_anywhere = true;
        self.is_new = true;
    }

    fn heard(&mut self) -> Heard {
        let at = mem::take(&mut self.at);
        if mem::take(&mut self.is_anywhere) {
            Heard::Anywhere
        } else {
            Heard::At(at.into_iter().collect())
        }
    }
}

/// Whether a file is hidden, as its name says on Unix.
fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Names that only differ in upper and lower case are the same on some disks. Where they aren't, this only means a message too much.
#[cfg(any(target_os = "linux", target_os = "android", windows))]
fn small(name: &std::ffi::OsStr) -> std::ffi::OsString {
    name.to_string_lossy().to_lowercase().into()
}
