//! Programs for the command line: `app { run = main }`. They have the arguments, the streams and the code of their process, and show nothing.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_char, c_int};
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::abi::{App, Op};
use crate::ops::{self, Answer, Ticket};
use crate::runtime::{self, Main, with};
use crate::services::{self, Wish};
use crate::streams::{self, Input, Output};
use crate::turns;

/// ms from one picture to the next, for what waits for one although there are none.
const FRAME: f64 = 1000.0 / 60.0;

static OUTPUT: Main<RefCell<Option<Output>>> = Main::new(RefCell::new(None));
static WORDS: Main<RefCell<Vec<String>>> = Main::new(RefCell::new(Vec::new()));
/// What the program has ended with.
static CODE: Main<Cell<Option<u8>>> = Main::new(Cell::new(None));

/// The name that the program was called by, and its arguments.
///
/// # Safety
/// They are those of `main`.
pub(super) unsafe fn given(count: c_int, arguments: *const *const c_char) -> Vec<String> {
    #[cfg(windows)]
    let mut words: Vec<String> = {
        // Those of `main` have the letters of an old alphabet.
        let _ = (count, arguments);
        std::env::args_os()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    };
    #[cfg(not(windows))]
    let mut words: Vec<String> = (0..usize::try_from(count).unwrap_or(0))
        // SAFETY: there are `count` of them, and each is a C string.
        .map(|at| unsafe { std::ffi::CStr::from_ptr(*arguments.add(at)) })
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    if let Some(name) = words.first_mut() {
        let path = Path::new(name.as_str());
        let short = if cfg!(windows) {
            path.file_stem()
        } else {
            path.file_name()
        };
        if let Some(short) = short.map(|short| short.to_string_lossy().into_owned()) {
            *name = short;
        }
    }
    words
}

/// The same, once the program runs.
pub(crate) fn words() -> Vec<String> {
    WORDS.borrow().clone()
}

/// Writes to the output, or complains.
pub(crate) fn put(text: &str, is_complaint: bool) {
    let mut output = OUTPUT.borrow_mut();
    output
        .get_or_insert_with(Output::new)
        .put(text, is_complaint);
}

/// Writes what waits.
pub(super) fn flush() {
    if let Some(output) = &mut *OUTPUT.borrow_mut() {
        output.flush();
    }
}

/// The program is done when this turn is over.
pub(crate) fn finish(code: u8) {
    if CODE.get().is_none() {
        CODE.set(Some(code));
    }
}

/// The input, which one thread at a time reads, one part for each.
static INPUT: Mutex<Option<Input>> = Mutex::new(None);

/// What was read and given to nobody yet. The end is a part, too.
static UNREAD: Mutex<Option<Option<String>>> = Mutex::new(None);

struct Reading {
    /// Who waits for a part, the first one first.
    waiting: VecDeque<Ticket>,
    is_under_way: bool,
}

static READING: Main<RefCell<Reading>> = Main::new(RefCell::new(Reading {
    waiting: VecDeque::new(),
    is_under_way: false,
}));

fn unread() -> MutexGuard<'static, Option<Option<String>>> {
    UNREAD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads the next part of the input for an operation.
pub(crate) fn chunk(op: *mut Op) {
    let ticket = with(|rt| rt.ops.add(op));
    READING.borrow_mut().waiting.push_back(ticket);
    // It may be there already.
    ops::wake();
}

/// Gives what was read to those who wait for it, and reads on for the others.
fn read() {
    loop {
        let first = {
            let mut reading = READING.borrow_mut();
            // Some of them may not wait any more. What was read for them is for the next one.
            with(|rt| reading.waiting.retain(|ticket| rt.ops.waits(*ticket)));
            let Some(first) = reading.waiting.front().copied() else {
                return;
            };
            let Some(part) = unread().take() else {
                if !std::mem::replace(&mut reading.is_under_way, true) {
                    ops::work("input", || {
                        let mut input = INPUT.lock().unwrap_or_else(PoisonError::into_inner);
                        let part = input.get_or_insert_default().next();
                        *unread() = Some(part);
                        ops::wake();
                    });
                }
                return;
            };
            reading.is_under_way = false;
            reading.waiting.pop_front();
            (first, part)
        };
        ops::finish(first.0, &Answer::Text(first.1));
    }
}

/// Runs the program until it has given its code, or somebody ends it. Gives the code of the process.
pub(super) fn run(app: &'static App, given: Vec<String>) -> c_int {
    *WORDS.borrow_mut() = given;
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64() * 1000.0;
    let (sender, wakes) = channel();
    let sender = Mutex::new(sender);
    ops::set_waker(move || {
        let sender = sender.lock().unwrap_or_else(PoisonError::into_inner);
        sender.send(()).unwrap_or_default();
    });
    streams::listen(ops::wake);
    super::begin(app, mosaic_tui::language());
    turns::open_unseen();
    let code = loop {
        turns::pass_time(now());
        turns::arrivals();
        read();
        turns::timers();
        let next_frame = with(|rt| rt.last_frame) + FRAME;
        if turns::waits_for_frame() && next_frame <= with(|rt| rt.time) {
            turns::frames();
        }
        wishes();
        if let Some(code) = streams::ended_by().or(CODE.get()) {
            break code;
        }
        // Nothing waits in here while the program does.
        flush();
        if streams::ended_by().is_some() || ops::has_arrivals() {
            continue;
        }
        let frame = turns::waits_for_frame().then_some(next_frame);
        match turns::timer_at().into_iter().chain(frame).reduce(f64::min) {
            Some(at) => {
                let ms = (at - now()).clamp(0.0, 3_600_000.0);
                let _ = wakes.recv_timeout(Duration::from_secs_f64(ms / 1000.0));
            }
            // The sender is there as long as the process.
            None => wakes.recv().unwrap_or_default(),
        }
    };
    // What it does with `defer` may still write.
    turns::end();
    wishes();
    flush();
    runtime::end();
    streams::ended_by().unwrap_or(code).into()
}

/// There is no window that could do what windows do.
fn wishes() {
    loop {
        // An answer can lead to the next one.
        let all = services::wishes();
        if all.is_empty() {
            return;
        }
        for wish in all {
            if let Wish::OpenUrl(url) = &wish {
                mosaic_tui::open_url(url);
            }
            services::refuse(&wish);
        }
    }
}
