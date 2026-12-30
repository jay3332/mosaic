//! The pictures of one video, each at its time.
//!
//! The sound leads: a thread decodes one picture ahead, waits until the sound is there, and leaves out what comes too late. It only works while somebody
//! sees the video. What it has made lies in a place with room for one, so whoever shows it never gets behind.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::convert::turn;
use super::{Frames, MOST_PIXELS, Picture};
use crate::source::Source;
use crate::threads;

/// How long the thread sleeps at most while the video plays. The place of the sound moves in steps, and its speed can change.
const LOOK: Duration = Duration::from_millis(10);
/// A picture that comes later than this isn't shown if there is a newer one.
const LATE: Duration = Duration::from_millis(40);
/// If the sound is ahead by so much, decoding everything up to there would take longer than a jump.
const FAR: Duration = Duration::from_secs(2);

/// What the thread is told, and what it gives.
#[derive(Default)]
struct State {
    is_over: bool,
    is_seen: bool,
    /// Whether the sound goes on.
    runs: bool,
    /// Counts the jumps.
    jumps: u32,
    /// Counts whatever the thread has to look at again.
    changes: u32,
    size: Option<(u32, u32)>,
    was_shown: bool,
    ready: Option<Picture>,
    /// Memory of pictures that nobody needs any more.
    spare: Vec<Vec<u32>>,
    /// The thread waits: it has seen so many changes, and the next picture is for this time.
    waits: Option<(u32, Duration)>,
    /// The thread has ended.
    has_ended: bool,
}

struct Shared {
    state: Mutex<State>,
    news: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The pictures of a recording. Its thread ends when it is dropped.
pub(crate) struct Reel(Arc<Shared>);

/// Where the sound is now.
pub(crate) type Place = Box<dyn Fn() -> Duration + Send>;

/// What a reel says: its size, once it is known, and that there is a new picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Said {
    Size,
    Picture,
}

impl Reel {
    /// Opens it on a thread, and finds out how large it is. A recording without pictures ends there.
    pub fn new(source: Source, place: Place, tell: Box<dyn Fn(Said) + Send>) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            news: Condvar::new(),
        });
        let theirs = Arc::clone(&shared);
        let run = move || {
            let frames = source.open().ok().and_then(|input| super::open(input).ok());
            if let Some(frames) = frames {
                show(frames, &theirs, &place, &tell);
            }
            theirs.lock().has_ended = true;
        };
        // Without a thread there is no picture, and the sound goes on.
        threads::begin("video", Box::new(run));
        Self(shared)
    }

    fn change(&self, f: impl FnOnce(&mut State)) {
        let mut state = self.0.lock();
        f(&mut state);
        state.changes += 1;
        self.0.news.notify_all();
    }

    /// Whether somebody sees it.
    pub fn set_seen(&self, is_seen: bool) {
        self.change(|state| {
            // Whoever sees it again wants the one of now, also while it stands still.
            if is_seen && !state.is_seen && state.was_shown {
                state.jumps += 1;
            }
            state.is_seen = is_seen;
        });
    }

    /// Whether the sound goes on.
    pub fn run(&self, runs: bool) {
        self.change(|state| state.runs = runs);
    }

    /// The sound is at another place.
    pub fn jump(&self) {
        self.change(|state| state.jumps += 1);
    }

    /// How large it is, once that is known.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.0.lock().size
    }

    /// The newest picture, if there is one since the last call.
    pub fn take(&self) -> Option<Picture> {
        let mut state = self.0.lock();
        let ready = state.ready.take();
        state.was_shown |= ready.is_some();
        ready
    }

    /// Whether another picture is about to come for this place of the sound. For tests, whose sound can be faster than any thread.
    pub fn is_late(&self, place: Duration) -> bool {
        let state = self.0.lock();
        let has_all = |(changes, next)| changes == state.changes && next > place;
        state.is_seen
            && !state.has_ended
            && (state.ready.is_some() || !state.waits.is_some_and(has_all))
    }

    /// Memory that can be used for another picture.
    pub fn give_back(&self, pixels: Vec<u32>) {
        let mut state = self.0.lock();
        if state.spare.len() < 2 {
            state.spare.push(pixels);
        }
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.change(|state| state.is_over = true);
    }
}

/// The next picture that was decoded.
#[derive(Default)]
struct Next {
    time: Duration,
    size: (usize, usize),
    pixels: Vec<u32>,
    /// Whether `pixels` has it. One that comes too late has only its time.
    is_whole: bool,
}

fn show(mut frames: Box<dyn Frames>, shared: &Shared, place: &Place, tell: &dyn Fn(Said)) {
    let quarters = frames.quarters();
    let (mut next, mut turned) = (Next::default(), Vec::new());
    let mut is_known = false;
    // A picture before this one isn't shown: what comes between a jump and its goal.
    let mut goal = Duration::ZERO;
    let mut jumps = 0;
    // The first one after a jump is shown at once. It may begin a bit later than the sound.
    let mut is_first = true;
    loop {
        let from = next.time;
        next.is_whole = false;
        let more = frames.next(&mut |time, planes| {
            next.time = time;
            next.size = (planes.width, planes.height);
            if planes.width.saturating_mul(planes.height) > MOST_PIXELS {
                return;
            }
            let is_late = time + LATE < goal.max(if is_known { place() } else { goal });
            next.is_whole = !is_late && planes.write(&mut next.pixels);
        });
        let is_there = matches!(more, Ok(true));
        if !is_known {
            if !is_there || next.size.0 * next.size.1 > MOST_PIXELS {
                return;
            }
            is_known = true;
            let (width, height) = next.size;
            let size = if quarters % 2 == 1 {
                (height, width)
            } else {
                (width, height)
            };
            shared.lock().size = Some((size.0 as u32, size.1 as u32));
            tell(Said::Size);
        }
        if next.is_whole && !quarters.is_multiple_of(4) {
            next.size = turn(&mut next.pixels, next.size, quarters, false, &mut turned);
        }
        // Wait until it is time for it.
        let mut state = shared.lock();
        let to = loop {
            if state.is_over {
                return;
            }
            let now = place();
            if jumps != state.jumps {
                jumps = state.jumps;
                break Some(now);
            }
            let next_time = if is_there { next.time } else { Duration::MAX };
            state.waits = Some((state.changes, next_time));
            if state.is_seen {
                if is_there && (next.time <= now || is_first && next.is_whole) {
                    // Too far behind, such as after some time in which nobody saw it.
                    if now > next.time + FAR && next.time > from {
                        break Some(now);
                    }
                    break None;
                }
                if is_there && state.runs {
                    let early = (next.time - now).min(LOOK);
                    state = wait(shared, state, Some(early));
                    continue;
                }
            }
            state = wait(shared, state, None);
        };
        if let Some(to) = to {
            drop(state);
            goal = to;
            if frames.seek(to).is_err() {
                return;
            }
            next.time = Duration::ZERO;
            is_first = true;
            continue;
        }
        if next.is_whole {
            let fresh = state.spare.pop().unwrap_or_default();
            let (width, height) = next.size;
            let was_taken = state.ready.is_none();
            let old = state.ready.replace(Picture {
                width: width as u32,
                height: height as u32,
                pixels: std::mem::replace(&mut next.pixels, fresh),
            });
            if let Some(old) = old {
                state.spare.push(old.pixels);
            }
            drop(state);
            is_first = false;
            if was_taken {
                tell(Said::Picture);
            }
        }
    }
}

fn wait<'a>(
    shared: &'a Shared,
    state: MutexGuard<'a, State>,
    most: Option<Duration>,
) -> MutexGuard<'a, State> {
    let changes = state.changes;
    let is_same = |state: &mut State| state.changes == changes;
    match most {
        None => (shared.news.wait_while(state, is_same)).unwrap_or_else(PoisonError::into_inner),
        Some(most) => {
            let waited = shared.news.wait_timeout_while(state, most, is_same);
            waited.unwrap_or_else(PoisonError::into_inner).0
        }
    }
}
