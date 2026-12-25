//! `files.changed` and `storage.changed`: what somebody else does to a file or a text of the storage.
//!
//! One thread looks at everything that is waited for, a few times in a second. Systems can also tell of changes, but each in another way, not
//! for every disk, and with more to do for a file that another one takes the place of, which is how most programs write.
//!
//! The program is told when something differs from what it knows, which is what it has read or written itself. So nothing is lost that happens
//! between two calls, and what it writes doesn't come back to it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::abi::Op;
use crate::ops::{Answer, Arrival, Dropped, Ticket, arrive};

/// How long it doesn't look.
const PAUSE: Duration = Duration::from_millis(250);
/// So many files are remembered that nobody waits for.
const FILES: usize = 4096;

/// What tells one state of a file from another, or nothing if there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    written: Option<SystemTime>,
    length: u64,
    /// The one that takes its place is another file, even with the same time and length.
    number: u64,
}

pub(crate) type State = Option<Stamp>;

/// How a file is now.
pub(crate) fn state(path: &Path) -> State {
    std::fs::metadata(path).ok().map(|about| stamp(&about))
}

pub(crate) fn stamp(about: &std::fs::Metadata) -> Stamp {
    #[cfg(unix)]
    let number = std::os::unix::fs::MetadataExt::ino(about);
    #[cfg(not(unix))]
    let number = 0;
    Stamp {
        written: about.modified().ok(),
        length: about.len(),
        number,
    }
}

/// What is waited for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum What {
    File(PathBuf),
    /// A text of the storage.
    Text(String),
}

struct Waiting {
    what: What,
    ticket: Ticket,
    dropped: Dropped,
}

struct Watch {
    /// How files were when the program read or wrote them.
    known: BTreeMap<PathBuf, State>,
    /// Files that the program writes at this moment.
    own: Vec<PathBuf>,
    waiting: Vec<Waiting>,
    is_looking: bool,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch {
    known: BTreeMap::new(),
    own: Vec::new(),
    waiting: Vec::new(),
    is_looking: false,
});

fn watch() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Watch {
    /// Tells everybody who waits for it.
    fn tell(&mut self, changed: &What) {
        self.waiting.retain(|waiting| {
            let is_it = waiting.what == *changed;
            if is_it {
                arrive(Arrival::Answer(waiting.ticket, Answer::Changed));
            }
            !is_it
        });
    }

    fn know(&mut self, path: &Path, state: State) {
        if self.known.len() >= FILES && !self.known.contains_key(path) {
            let waiting = &self.waiting;
            let is_waited_for = |path: &PathBuf| {
                let mut all = waiting.iter();
                all.any(|w| matches!(&w.what, What::File(other) if other == path))
            };
            self.known.retain(|path, _| is_waited_for(path));
        }
        self.known.insert(path.to_owned(), state);
    }
}

/// How many changes are waited for, which perhaps never come.
#[cfg(feature = "headless")]
pub(crate) fn waiting() -> usize {
    let watch = watch();
    watch.waiting.iter().filter(|w| !w.dropped.is()).count()
}

/// The program has read a file, which was like this before.
pub(crate) fn has_read(path: &Path, state: State) {
    let mut watch = watch();
    // Others may have changed it since, and somebody may wait for just that.
    if watch.known.get(path).is_some_and(|known| *known != state) {
        watch.tell(&What::File(path.to_owned()));
    }
    watch.know(path, state);
}

/// Writes a file as the program itself. `write` gives how the file is then.
pub(crate) fn write<E>(path: &Path, write: impl FnOnce() -> Result<State, E>) -> Result<(), E> {
    watch().own.push(path.to_owned());
    let state = write();
    let mut watch = watch();
    if let Some(at) = watch.own.iter().position(|own| own == path) {
        watch.own.swap_remove(at);
    }
    watch.know(path, state?);
    Ok(())
}

/// Answers the operation when somebody else has changed this.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn wait(op: *mut Op, what: What) {
    let (ticket, dropped) = crate::ops::add_with_drop(op);
    wait_with(ticket, dropped, what);
}

/// The same without a program.
#[cfg(test)]
pub(crate) fn wait_as(ticket: Ticket, what: What) {
    wait_with(ticket, Dropped::default(), what);
}

#[cfg(not(target_family = "wasm"))]
fn wait_with(ticket: Ticket, dropped: Dropped, what: What) {
    // Before the lock: a slow disk only holds up who asks for it.
    let now = match &what {
        What::File(path) => state(path),
        What::Text(_) => None,
    };
    let mut watch = watch();
    if let What::File(path) = &what
        && !watch.known.contains_key(path)
    {
        watch.know(path, now);
    }
    watch.waiting.push(Waiting {
        what,
        ticket,
        dropped,
    });
    if !std::mem::replace(&mut watch.is_looking, true) {
        watch.is_looking = crate::ops::work_with("changes", 256 << 10, look);
    }
}

/// A page has no files.
#[cfg(target_family = "wasm")]
pub(crate) fn wait(op: *mut Op, _: What) {
    crate::runtime::with(|rt| rt.ops.add(op));
}

/// Looks until nobody waits any more.
#[cfg(not(target_family = "wasm"))]
fn look() {
    let mut storage = None;
    loop {
        let (files, keys) = {
            let mut watch = watch();
            watch.waiting.retain(|waiting| !waiting.dropped.is());
            if watch.waiting.is_empty() {
                watch.is_looking = false;
                return;
            }
            let (mut files, mut keys) = (Vec::new(), Vec::new());
            for waiting in &watch.waiting {
                match &waiting.what {
                    What::File(path) => files.push(path.clone()),
                    What::Text(key) => keys.push(key.clone()),
                }
            }
            (files, keys)
        };
        for path in files {
            let is_known = |watch: &Watch, state| {
                watch.known.get(&path) == Some(&state) || watch.own.contains(&path)
            };
            let now = state(&path);
            if is_known(&watch(), now) {
                continue;
            }
            let mut watch = watch();
            // The program may have written it since.
            let now = state(&path);
            if !is_known(&watch, now) {
                watch.tell(&What::File(path.clone()));
                watch.know(&path, now);
            }
        }
        for key in super::storage::changes(&keys, &mut storage) {
            watch().tell(&What::Text(key));
        }
        std::thread::sleep(PAUSE);
    }
}
