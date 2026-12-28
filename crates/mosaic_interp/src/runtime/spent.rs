//! How many steps the code of a program takes, and where: for tools. Nothing is counted before somebody asks for it.
//!
//! A step is a call or one more round of a loop. What is in between is as long as it is written, so steps say how much work something is, and
//! they are the same each time. The time is measured as well, because functions of the library can do a lot in one step.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mosaic_base::Span;
use mosaic_ir::FuncId;

use super::Runtime;
use crate::code::Chunk;
use crate::stack::Frame;

/// Whether a place is in the program itself. The steps of the library belong to the place that has called it.
pub type IsOwn = Rc<dyn Fn(Span) -> bool>;

/// What some code took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Took {
    /// Calls and rounds of loops.
    pub steps: u64,
    /// How long it was on this computer.
    pub time: Duration,
}

/// What the code of a program took.
#[derive(Clone, Debug, Default)]
pub struct Spent {
    /// All of it.
    pub all: Took,
    /// By the place of the call or the loop, each in its function. The most steps come first.
    pub places: Vec<(String, Span, Took)>,
    /// By function, each with everything that it calls, and the place where its code begins. The most steps come first.
    pub functions: Vec<(String, Span, Took)>,
}

/// Where the program is.
struct Point {
    /// The function and the place.
    at: (u32, Span),
    /// The functions that are active, each once.
    inside: Vec<u32>,
    since: Instant,
}

/// Counts steps.
pub(crate) struct Counter {
    is_own: IsOwn,
    /// The functions so far, and which one a piece of code is. The code is kept, so that no other one gets its address.
    functions: Vec<(Rc<Chunk>, Took)>,
    numbers: HashMap<*const Chunk, u32>,
    places: HashMap<(u32, Span), Took>,
    /// Where the step was taken that lasts.
    now: Option<Point>,
    /// The same for the code around the functions of the library that have called code.
    around: Vec<Option<Point>>,
}

impl Counter {
    pub(crate) fn new(is_own: IsOwn) -> Self {
        Self {
            is_own,
            functions: Vec::new(),
            numbers: HashMap::new(),
            places: HashMap::new(),
            now: None,
            around: Vec::new(),
        }
    }

    /// For the same program after a change.
    pub(crate) fn is_own(&self) -> IsOwn {
        self.is_own.clone()
    }

    fn number(&mut self, chunk: &Rc<Chunk>) -> u32 {
        *self.numbers.entry(Rc::as_ptr(chunk)).or_insert_with(|| {
            self.functions.push((chunk.clone(), Took::default()));
            self.functions.len() as u32 - 1
        })
    }

    /// The step before is over.
    fn end(&mut self) {
        let Some(point) = self.now.take() else {
            return;
        };
        let time = point.since.elapsed();
        self.places.entry(point.at).or_default().time += time;
        for function in point.inside {
            self.functions[function as usize].1.time += time;
        }
    }

    /// A step begins at a place in the last frame, which calls something or goes on with a loop.
    fn step(&mut self, frames: &[Frame], place: Option<Span>, calls: Option<&Rc<Chunk>>) {
        self.end();
        let last = frames.len() - 1;
        let place_of = |i: usize, frame: &Frame| {
            let place = place.filter(|_| i == last);
            place.unwrap_or_else(|| {
                let pc = (frame.pc as usize).saturating_sub(1);
                frame.chunk.spans.get(pc).copied().unwrap_or_default()
            })
        };
        let places = frames.iter().enumerate().rev();
        let mut places = places.map(|(i, frame)| (frame, place_of(i, frame)));
        let own = places.find(|(_, place)| (self.is_own)(*place));
        let (frame, place) = own.unwrap_or_else(|| (&frames[last], place_of(last, &frames[last])));
        let at = (self.number(&frame.chunk), place);
        self.places.entry(at).or_default().steps += 1;
        let mut inside: Vec<u32> = Vec::with_capacity(frames.len() + 1);
        for chunk in frames.iter().map(|frame| &frame.chunk).chain(calls) {
            inside.push(self.number(chunk));
        }
        inside.sort_unstable();
        inside.dedup();
        for function in &inside {
            self.functions[*function as usize].1.steps += 1;
        }
        self.now = Some(Point {
            at,
            inside,
            since: Instant::now(),
        });
    }
}

impl Runtime {
    /// Whoever runs the program calls code, or a function of the library does.
    pub(crate) fn count_entry(&mut self) {
        if let Some(counter) = &mut self.counter {
            let before = counter.now.take();
            counter.around.push(before);
            counter.step(&self.stack.frames, None, None);
        }
    }

    /// That code is over.
    pub(crate) fn count_exit(&mut self) {
        if let Some(counter) = &mut self.counter {
            counter.end();
            counter.now = counter.around.pop().flatten();
        }
    }

    /// A step at a place of the last frame.
    pub(crate) fn count_step(&mut self, place: Span, calls: Option<FuncId>) {
        // Before its first call, a function isn't compiled yet.
        let calls = calls.and_then(|func| self.compiled(func).ok());
        if let Some(counter) = &mut self.counter {
            counter.step(&self.stack.frames, Some(place), calls.as_ref());
        }
    }

    /// What the code took since the last call or the start, if [`Options::counts`](super::Options::counts) is there.
    pub fn take_spent(&mut self) -> Spent {
        let Some(counter) = &mut self.counter else {
            return Spent::default();
        };
        counter.end();
        let begins = |chunk: &Chunk| chunk.spans.first().copied().unwrap_or_default();
        let mut spent = Spent::default();
        for ((function, place), took) in counter.places.drain() {
            spent.all.steps += took.steps;
            spent.all.time += took.time;
            let name = &counter.functions[function as usize].0.name;
            add(&mut spent.places, name, place, took);
        }
        for (chunk, took) in counter.functions.drain(..) {
            add(&mut spent.functions, &chunk.name, begins(&chunk), took);
        }
        counter.numbers.clear();
        for list in [&mut spent.places, &mut spent.functions] {
            list.sort_by(|(a_name, a, a_took), (b_name, b, b_took)| {
                let steps = b_took.steps.cmp(&a_took.steps);
                let place = |span: &Span| (span.file, span.start, span.end);
                steps
                    .then_with(|| place(a).cmp(&place(b)))
                    .then_with(|| a_name.cmp(b_name))
            });
        }
        spent
    }
}

/// Generic code is there once for each type that it is for. For people it is one function.
fn add(list: &mut Vec<(String, Span, Took)>, name: &str, place: Span, took: Took) {
    let known = list
        .iter_mut()
        .find(|(of, at, _)| of == name && *at == place);
    match known {
        Some((_, _, sum)) => {
            sum.steps += took.steps;
            sum.time += took.time;
        }
        None => list.push((name.to_owned(), place, took)),
    }
}
