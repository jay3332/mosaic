//! What a program waits for: times, frames and answers. For whoever wants to know whether it is done.

use std::rc::Rc;

use mosaic_base::{FileId, Span};

use super::Runtime;
use super::time::Wakes;
use crate::code::Chunk;
use crate::task::{Body, Pending, Task};

/// Something that a program waits for, and goes on by itself when it comes.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    /// What it is.
    pub what: Awaits,
    /// Where the code waits for it. After that come the calls that wait for this one, from the inside to the outside.
    pub places: Vec<Span>,
    /// The code never comes to its end, as in `while true { await clock.sleep(1s) }`. That of `http.subscribe` does if the server says so, but it is there
    /// to go on as long as the program does, and so is `location.follow`.
    pub is_endless: bool,
    /// Which instance it belongs to. No two have the same number at the same time.
    pub instance: usize,
}

/// See [`Open`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Awaits {
    /// `clock.sleep(1s)`, with the time at which it is over, in ms since the start. The next one has another number.
    Time {
        /// When.
        due: f64,
        /// When the wait began.
        since: f64,
        /// Which one it is.
        number: u64,
    },
    /// `clock.frame()`, called at this time.
    Frame(f64),
    /// An answer to what was asked for with this number.
    Answer(u64),
    /// The end of code that runs in the background.
    Work(u64),
    /// A change of something outside, which may never come. It was asked for with this number.
    Change(u64),
}

/// A task that waits for something outside of the program.
pub(super) struct Operation {
    pub task: Rc<Task>,
    /// It is told when something changes, and nobody knows whether that happens.
    pub listens: bool,
    /// It waits for what happens to a gamepad.
    pub hears_pads: bool,
}

/// So many calls wait for each other at most, as far as anybody is told.
const DEEPEST: usize = 64;

impl Runtime {
    /// Everything that code waits for. What a `TestClock` has to bring isn't here.
    pub(crate) fn awaited(&self) -> Vec<Open> {
        let timers = self.timers.of_platform().filter_map(|timer| {
            let Wakes::Task(task, _) = &timer.wakes else {
                // Works are below, and nobody waits for a run that was out of date for too long.
                return None;
            };
            let what = Awaits::Time {
                due: timer.due,
                since: timer.since,
                number: timer.number,
            };
            Some((what, task))
        });
        // They go on at once.
        let known = self.known.iter().map(|(number, task, _)| (number, task));
        let typed = self.typed.iter().map(|(number, task, ..)| (number, task));
        let known = known.chain(typed).map(|(number, task)| {
            let what = Awaits::Time {
                due: self.time,
                since: self.time,
                number: *number,
            };
            (what, task)
        });
        let frames = self.frame_waiters.iter().map(|task| {
            let since = match *task.pending.borrow() {
                Some(Pending::Frame { since, .. }) => since,
                _ => self.time,
            };
            (Awaits::Frame(since), task)
        });
        let operations = self.operations.iter().map(|(number, operation)| {
            let what = match operation.listens {
                true => Awaits::Change(*number),
                false => Awaits::Answer(*number),
            };
            (what, &operation.task)
        });
        let works = self.works.iter();
        let works = works.map(|(number, work)| (Awaits::Work(*number), work.task()));
        let all = known.chain(frames).chain(timers).chain(operations);
        let all = all.chain(works);
        let lasting = LASTING.map(|(service, name)| {
            let service = self.program.library_service(service);
            (service.map(|(_, service)| service.span.file), name)
        });
        all.map(|(what, task)| Open::of(what, task, &lasting))
            .collect()
    }
}

impl Open {
    fn of(what: Awaits, task: &Rc<Task>, lasting: &[(Option<FileId>, &str)]) -> Self {
        let owner = task.owner.as_ref();
        let mut open = Self {
            what,
            places: Vec::new(),
            is_endless: false,
            instance: owner.map_or(0, |owner| Rc::as_ptr(owner) as usize),
        };
        let mut next = Some(task.clone());
        for _ in 0..DEEPEST {
            let Some(task) = next.take() else { break };
            if let Body::Code(saved) = &*task.body.borrow() {
                let call = (saved.pc as usize).checked_sub(1);
                let place = call.and_then(|call| saved.chunk.spans.get(call));
                open.places.extend(place);
                // Nothing after it is ever done, however far out it is.
                open.is_endless |= !saved.chunk.can_end(saved.pc) || lasts(&saved.chunk, lasting);
            }
            next = task.awaiters.borrow().first().cloned();
        }
        open
    }
}

/// Functions of services that go on as long as whoever calls them wants, though they can end.
const LASTING: [(&str, &str); 2] = [("http", "subscribe"), ("location", "follow")];

/// Whether this is one of [`LASTING`], given with the files that the library has them in.
fn lasts(chunk: &Chunk, lasting: &[(Option<FileId>, &str)]) -> bool {
    lasting.iter().any(|(file, name)| {
        let is_there = |span: &Span| Some(span.file) == *file;
        // One of a service has its name before its own: `location.follow`.
        chunk.name.rsplit('.').next() == Some(*name) && chunk.spans.iter().any(is_there)
    })
}
