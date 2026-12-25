//! The system tells when files change, so that nobody has to look at them again and again.
//!
//! A [`Listener`] follows files, and folders with everything below them. [`Listener::wait`] sleeps until something may have happened to one of
//! them, and says where. It doesn't say what: whoever listens looks there, and what he finds is the truth. So a message too much does no harm.
//!
//! | | It is told by |
//! |---|---|
//! | Linux, Android | inotify, with a watch for each folder |
//! | macOS | FSEvents, with one stream for all |
//! | Windows | `ReadDirectoryChangesW`, once for each folder that was named |
//!
//! Not every change is told. On a network disk others can change files, and this computer hears nothing of it. A system may also allow fewer
//! watches than there are folders. [`Listener::hears_all`] says whether something of this is so. Then somebody has to look again and again as
//! well.

mod follow;
mod system;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use system::{Bell, System};

/// How long nothing must happen to one file after a program has closed it, or has given it its name. Version control goes from one file to the
/// next in less than a millisecond, and then more than one has changed.
const BRIEF: Duration = Duration::from_millis(5);

/// The same if it was told of more than one file, or if a program may still be writing.
const QUIET: Duration = Duration::from_millis(30);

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
    /// It was woken while it had something else to tell.
    is_woken: bool,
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
            is_woken: false,
        }
    }

    /// Follows these places from now on, and none of those before. What has happened until this returns may never be told, so whoever listens
    /// looks at everything after that.
    pub fn follow(&mut self, places: Vec<Place>) {
        self.system.follow(places);
    }

    /// Whether everything that happens in the places is told. This can become different while it waits, as when a folder comes that is on another
    /// disk.
    pub fn hears_all(&self) -> bool {
        self.system.hears_all()
    }

    /// Something that ends a wait.
    pub fn waker(&self) -> Waker {
        Waker(self.system.bell())
    }

    /// Sleeps until something may have happened, and then until it is over: editors and version control change many files at once. Gives
    /// nothing after `limit`, and when it is woken.
    pub fn wait(&mut self, limit: Option<Duration>) -> Heard {
        let start = Instant::now();
        let mut told = Told::default();
        // When it was told of something the last time.
        let mut last = None;
        loop {
            let rest = match (last, limit) {
                (Some(last), _) => Some(told.quiet().saturating_sub(Instant::elapsed(&last))),
                (None, Some(limit)) => Some(limit.saturating_sub(start.elapsed())),
                (None, None) => None,
            };
            if last.is_none() && std::mem::take(&mut self.is_woken) {
                return Heard::Nothing;
            }
            told.is_new = false;
            self.system.wait(rest, &mut told);
            self.is_woken |= std::mem::take(&mut told.is_woken);
            if told.is_new {
                last = Some(Instant::now());
            } else if rest.is_some_and(|rest| rest.is_zero()) {
                return told.heard();
            }
        }
    }
}

impl Default for Listener {
    fn default() -> Self {
        Self::new()
    }
}

/// What the system has told since the last wait.
#[derive(Debug, Default)]
struct Told {
    /// Where, and whether a program was done there with the last thing that was told.
    at: BTreeMap<PathBuf, bool>,
    /// What is gone. If it was a folder, what was in it is gone too, and if it was a file, it didn't count.
    perhaps: Vec<PathBuf>,
    is_anywhere: bool,
    /// Something was added.
    is_new: bool,
    /// Somebody has rung the bell.
    is_woken: bool,
}

impl Told {
    /// Something has happened at this place.
    fn add(&mut self, place: PathBuf, is_done: bool) {
        self.at.insert(place, is_done);
        self.is_new = true;
    }

    /// Something is gone, and nobody knows whether it was a folder.
    #[cfg(windows)]
    fn add_perhaps(&mut self, place: PathBuf) {
        self.perhaps.push(place);
        self.is_new = true;
    }

    /// Something has happened, and nobody knows where.
    fn add_all(&mut self) {
        self.is_anywhere = true;
        self.is_new = true;
    }

    /// How long nothing more must happen.
    fn quiet(&self) -> Duration {
        let is_one = !self.is_anywhere && self.at.len() == 1;
        if is_one && self.at.values().all(|is_done| *is_done) {
            BRIEF
        } else {
            QUIET
        }
    }

    fn heard(self) -> Heard {
        if self.is_anywhere {
            Heard::Anywhere
        } else if self.at.is_empty() && self.perhaps.is_empty() {
            Heard::Nothing
        } else {
            let mut all: Vec<PathBuf> = self.at.into_keys().chain(self.perhaps).collect();
            all.sort();
            all.dedup();
            Heard::At(all)
        }
    }
}

/// Whether a file is hidden, as its name says on Unix.
fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}
