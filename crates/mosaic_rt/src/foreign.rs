//! Async functions of foreign libraries: each call runs on a thread of its own, after all earlier ones that have the same handle.

use std::collections::{BTreeMap, VecDeque};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::abi::Op;
use crate::ops::{Arrival, Ticket, arrive};
use crate::runtime::with;

/// `mos_work`
#[repr(C)]
pub struct Work {
    run: unsafe extern "C" fn(*mut Work),
    done: unsafe extern "C" fn(*mut Work, *mut Op),
    lines: *const u64,
    line_count: u32,
    cancel: Option<unsafe extern "C" fn(*mut Work)>,
}

/// The block of a call, which the program gave away until it has arrived again.
#[derive(Clone, Copy)]
pub(crate) struct Block(*mut Work);
// SAFETY: one thread after the other has it: the one that runs it, and then the main one.
unsafe impl Send for Block {}

struct Call {
    number: u64,
    /// Of its handles, each once.
    lines: Vec<u64>,
    block: Block,
    ticket: Ticket,
    /// Whether the function runs, or has run.
    has_begun: bool,
    /// It was cancelled before that, so it never begins.
    is_over: bool,
}

struct Calls {
    last: u64,
    /// The calls of each line that haven't ended, in the order in which they were started. The first one can run.
    lines: BTreeMap<u64, VecDeque<u64>>,
    /// Those that can't run yet, in the same order.
    waiting: Vec<Call>,
    /// Those that run, or are about to, or have run and are in their lines still.
    running: BTreeMap<u64, Call>,
}

static CALLS: Mutex<Calls> = Mutex::new(Calls {
    last: 0,
    lines: BTreeMap::new(),
    waiting: Vec::new(),
    running: BTreeMap::new(),
});
/// A call has ended.
static ENDED: Condvar = Condvar::new();

fn calls() -> MutexGuard<'static, Calls> {
    CALLS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Calls {
    fn is_first(&self, call: &Call) -> bool {
        call.lines
            .iter()
            .all(|line| self.lines.get(line).and_then(VecDeque::front) == Some(&call.number))
    }

    /// Takes a call out of its lines, and those out that can run now.
    fn end(&mut self, call: &Call) -> Vec<Call> {
        for line in &call.lines {
            if let Some(numbers) = self.lines.get_mut(line) {
                numbers.pop_front();
                if numbers.is_empty() {
                    self.lines.remove(line);
                }
            }
        }
        let (ready, waiting) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|call| self.is_first(call));
        self.waiting = waiting;
        ready
    }
}

/// Tells the core where the stack of this new thread ends, for functions of the program that call each other.
fn know_the_stack() {
    // SAFETY: this is the first call of the thread.
    unsafe { crate::core::mos_thread_begins(crate::stop::stack_end_of(FOREIGN_STACK)) };
}

/// Runs a call on another thread, or here if the system gives no more threads.
fn begin(call: Call) {
    let number = call.number;
    calls().running.insert(number, call);
    let is_there = crate::ops::work_with("foreign", FOREIGN_STACK, move || {
        know_the_stack();
        run(number);
    });
    if !is_there {
        run(number);
    }
}

/// Runs a call, and then begins with those that waited for it.
fn run(number: u64) {
    let mut all = calls();
    let Some(call) = all.running.get_mut(&number) else {
        return;
    };
    call.has_begun = true;
    let (Block(work), is_over) = (call.block, call.is_over);
    drop(all);
    if !is_over {
        // SAFETY: the program gave this block, and nothing else changes it until it arrives.
        unsafe { ((*work).run)(work) };
    }
    let mut all = calls();
    let Some(call) = all.running.remove(&number) else {
        return;
    };
    let ready = all.end(&call);
    drop(all);
    ENDED.notify_all();
    arrive(Arrival::Called(call.ticket, call.block));
    ready.into_iter().for_each(begin);
}

/// As much as a main thread usually has: nobody knows what a library needs.
const FOREIGN_STACK: usize = 8 << 20;

/// Starts a call.
///
/// # Safety
/// The program calls this with an operation that is new, and a block that it doesn't touch until `done`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_work_start(op: *mut Op, work: *mut Work) {
    let ticket = with(|rt| rt.ops.add(op));
    // SAFETY: the block says how many there are.
    let mut lines = unsafe {
        match (*work).line_count {
            0 => Vec::new(),
            count => std::slice::from_raw_parts((*work).lines, count as usize).to_vec(),
        }
    };
    lines.sort_unstable();
    lines.dedup();
    let mut calls = calls();
    calls.last += 1;
    let call = Call {
        number: calls.last,
        lines,
        block: Block(work),
        ticket,
        has_begun: false,
        is_over: false,
    };
    for line in &call.lines {
        calls.lines.entry(*line).or_default().push_back(call.number);
    }
    if calls.is_first(&call) {
        drop(calls);
        begin(call);
    } else {
        calls.waiting.push(call);
    }
}

/// Nobody waits for a call any more. If the program knows how to end it, it does so now, and one that hasn't begun never will. The lock is
/// held all the time, so the call doesn't arrive meanwhile, and the handles are still open.
pub(crate) fn cancel(ticket: Ticket) {
    let mut all = calls();
    let Calls {
        waiting, running, ..
    } = &mut *all;
    let mut known = waiting.iter_mut().chain(running.values_mut());
    let Some(call) = known.find(|call| call.ticket == ticket) else {
        return;
    };
    let Block(work) = call.block;
    // SAFETY: the block belongs to the call until it arrives, and nobody changes this field after its start.
    let Some(cancel) = (unsafe { (*work).cancel }) else {
        return;
    };
    if call.has_begun {
        // SAFETY: the program gave this function for a call that runs on another thread.
        unsafe { cancel(work) };
    } else {
        call.is_over = true;
    }
}

/// `mos_help`: something that several threads do together, in pieces.
#[repr(C)]
pub struct Help {
    run: unsafe extern "C" fn(*mut Help) -> bool,
}

struct Shared {
    help: *mut Help,
    /// How many threads may still come.
    room: u32,
    /// How many are there.
    inside: u32,
    /// The thread that began it waits for them.
    is_over: bool,
}
// SAFETY: it is made for several threads, and stays until `mos_help_end` has seen all of them leave.
unsafe impl Send for Shared {}

/// Works of the program that wait for a thread, what threads can help with, and how many threads there are.
struct Works {
    waiting: VecDeque<(Ticket, Block)>,
    helps: Vec<Shared>,
    threads: usize,
    /// Threads that have nothing to do, or are about to begin. They stay for a moment, because the next pieces often come soon.
    idle: usize,
}

/// How long.
const PATIENCE: Duration = Duration::from_millis(50);
/// There is something for those that have nothing to do.
static MORE: Condvar = Condvar::new();
/// A thread doesn't help any more.
static HELPED: Condvar = Condvar::new();
/// How many works wait.
static WAITING: AtomicUsize = AtomicUsize::new(0);

static WORKS: Mutex<Works> = Mutex::new(Works {
    waiting: VecDeque::new(),
    helps: Vec::new(),
    threads: 0,
    idle: 0,
});

fn works() -> MutexGuard<'static, Works> {
    WORKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many works run at once: one processor is left for the window.
fn most_works() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| {
        let all = std::thread::available_parallelism().map_or(1, usize::from);
        (all - 1).clamp(2, 64)
    })
}

/// Does what waits, one after the other, and then helps others, until nothing is left. `stays`: and waits for a moment then.
fn do_works(stays: bool) {
    let mut all = works();
    loop {
        if let Some((ticket, Block(work))) = all.waiting.pop_front() {
            WAITING.store(all.waiting.len(), Ordering::Relaxed);
            drop(all);
            // SAFETY: the program gave this block, and nothing else uses it until it arrives.
            unsafe { ((*work).run)(work) };
            arrive(Arrival::Called(ticket, Block(work)));
            all = works();
            continue;
        }
        if let Some(shared) = all.helps.iter_mut().find(|shared| shared.room > 0) {
            shared.room -= 1;
            shared.inside += 1;
            let help = shared.help;
            drop(all);
            // SAFETY: it stays until nobody is inside.
            let is_done = unsafe { ((*help).run)(help) };
            all = works();
            if let Some(shared) = all.helps.iter_mut().find(|shared| shared.help == help) {
                shared.inside -= 1;
                // A thread that goes for a work can come back, unless it is over.
                shared.room = if is_done || shared.is_over {
                    0
                } else {
                    shared.room + 1
                };
            }
            HELPED.notify_all();
            continue;
        }
        if stays {
            all.idle += 1;
            let (back, time) =
                (MORE.wait_timeout(all, PATIENCE)).unwrap_or_else(PoisonError::into_inner);
            all = back;
            all.idle -= 1;
            let is_empty =
                all.waiting.is_empty() && all.helps.iter().all(|shared| shared.room == 0);
            if !(time.timed_out() && is_empty) {
                continue;
            }
        }
        all.threads -= 1;
        return;
    }
}

/// Lets threads come for everything that is there: those that have nothing to do, and new ones. False when there is none at all.
fn call_threads(mut all: MutexGuard<'static, Works>) -> bool {
    let rooms = all.helps.iter().map(|shared| shared.room as usize);
    let count = all.waiting.len() + rooms.sum::<usize>();
    let idle = all.idle.min(count);
    let new = (count - idle).min(most_works().saturating_sub(all.threads));
    all.threads += new;
    all.idle += new;
    let mut is_there = all.threads > new;
    drop(all);
    (0..idle).for_each(|_| MORE.notify_one());
    for _ in 0..new {
        let begun = crate::ops::work_with("background", FOREIGN_STACK, || {
            crate::stop::behind_the_window();
            know_the_stack();
            works().idle -= 1;
            do_works(true);
        });
        if begun {
            is_there = true;
        } else {
            let mut all = works();
            all.threads -= 1;
            all.idle -= 1;
        }
    }
    is_there
}

/// Starts a work of the program itself. They begin in their order.
///
/// # Safety
/// As for [`mos_work_start`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_background_start(op: *mut Op, work: *mut Work) {
    let ticket = with(|rt| rt.ops.add(op));
    let mut all = works();
    all.waiting.push_back((ticket, Block(work)));
    WAITING.store(all.waiting.len(), Ordering::Relaxed);
    if !call_threads(all) {
        works().threads += 1;
        do_works(false);
    }
}

/// Lets up to `most` threads help. Works that wait come first.
///
/// # Safety
/// The block stays as it is until [`mos_help_end`] returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_help_start(help: *mut Help, most: u32) {
    let mut all = works();
    all.helps.push(Shared {
        help,
        room: most,
        inside: 0,
        is_over: false,
    });
    call_threads(all);
}

/// Waits until nobody helps any more.
#[unsafe(no_mangle)]
pub extern "C" fn mos_help_end(help: *mut Help) {
    let mut all = works();
    while let Some(at) = all.helps.iter().position(|shared| shared.help == help) {
        if all.helps[at].inside == 0 {
            all.helps.remove(at);
            return;
        }
        (all.helps[at].room, all.helps[at].is_over) = (0, true);
        all = HELPED.wait(all).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Whether no work waits for a thread.
#[unsafe(no_mangle)]
pub extern "C" fn mos_help_stays() -> bool {
    WAITING.load(Ordering::Relaxed) == 0
}

/// The time in nanoseconds, from any start.
#[unsafe(no_mangle)]
pub extern "C" fn mos_help_time() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Waits for all calls of a line, or of all lines for 0.
#[unsafe(no_mangle)]
pub extern "C" fn mos_work_wait(line: u64) {
    let mut calls = calls();
    while calls.lines.contains_key(&line) || line == 0 && !calls.lines.is_empty() {
        calls = ENDED.wait(calls).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Tells the program something from another thread: its `done` is called later.
///
/// # Safety
/// Nobody touches the block until then.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_work_post(work: *mut Work) {
    arrive(Arrival::Called(NOBODY, Block(work)));
}

/// No operation has this ticket.
const NOBODY: Ticket = 0;

/// Lets the program take what a call gave, which is a turn if somebody still waits for it.
pub(crate) fn finish(ticket: Ticket, Block(work): Block) {
    let op = with(|rt| rt.ops.take(ticket)).unwrap_or(ptr::null_mut());
    // SAFETY: the call has ended, so the block belongs to the program again.
    unsafe { ((*work).done)(work, op) };
    crate::host::turn_is_over();
}
