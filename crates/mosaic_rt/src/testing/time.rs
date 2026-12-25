//! `TestClock`, which only goes on when a test moves it, and `TestRandom`.

use std::collections::{HashMap, HashSet};
use std::ptr;

use mosaic_scene::Scene;

use super::hands::name;
use super::random::Random;
use super::{
    At, Code, Inst, MOMENTS, Tests, Trap, busy, do_what_is_left, endless, mos_test_clock_made,
    mos_test_clock_of, state,
};
use crate::abi::Op;
use crate::core::mos_finished;
use crate::ops::Ticket;
use crate::runtime::{at_work, with};

/// Time between two frames of a `TestClock`, in ms.
const TEST_FRAME: f64 = 16.0;

/// How long `settle` waits, in ms.
const SETTLES: f64 = 10_000.0;

/// A task that waits for a time.
struct Timer {
    clock: *const Inst,
    due: f64,
    ticket: Ticket,
    /// It gets the time from the call to the frame.
    is_frame: bool,
}

/// All clocks of a test, by the instances of `TestClock`, and what waits for them.
pub(super) struct Clocks {
    tests: &'static Tests,
    /// Where they were moved to. Before that, they are where their property says.
    now: HashMap<*const Inst, f64>,
    /// In the order in which they were started.
    timers: Vec<Timer>,
    random: HashMap<*const Inst, Random>,
}

impl Clocks {
    pub fn new(tests: &'static Tests) -> Self {
        Self {
            tests,
            now: HashMap::new(),
            timers: Vec::new(),
            random: HashMap::new(),
        }
    }

    /// The first operation that the program waits for and that has nothing to do with time.
    pub fn first_other(&mut self) -> Option<Ticket> {
        self.forget_dropped();
        let timed: HashSet<Ticket> = self.timers.iter().map(|timer| timer.ticket).collect();
        with(|rt| {
            let frames: HashSet<Ticket> = rt.ops.frames.iter().map(|wait| wait.ticket).collect();
            (rt.ops.all())
                .filter(|ticket| !timed.contains(ticket) && !frames.contains(ticket))
                .min()
        })
    }

    /// Nobody waits for some of them any more.
    fn forget_dropped(&mut self) {
        with(|rt| self.timers.retain(|timer| rt.ops.waits(timer.ticket)));
    }
}

fn time_of(clock: *const Inst) -> f64 {
    let known = state(|state| state.time.now.get(&clock).copied());
    known.unwrap_or_else(|| {
        let starts = state(|state| state.time.tests.clock_starts);
        // SAFETY: the clock is an instance of `TestClock`, for which this function was made.
        starts.map_or(0.0, |starts| unsafe { starts(clock) })
    })
}

/// The `TestClock` that a window goes by, once somebody needed it. Null if there is none.
fn clock_of(window: usize) -> *const Inst {
    let frame = with(|rt| rt.windows[window].frame);
    // SAFETY: the window is open.
    unsafe { mos_test_clock_of(frame) }
}

/// The same, made now if nobody needed it yet.
pub(super) fn made_for(window: usize) -> *const Inst {
    let frame = with(|rt| rt.windows[window].frame);
    // SAFETY: the window is open, and no turn runs.
    busy(|| unsafe { mos_test_clock_made(frame) })
}

/// The windows that go by a clock, have motion that takes time, and are what `is_wanted` says.
fn moving_by(clock: *const Inst, is_wanted: impl Fn(&Scene) -> bool) -> Vec<usize> {
    let moving: Vec<bool> =
        state(|state| state.windows.iter().map(|shown| shown.is_moving).collect());
    let windows = (0..moving.len()).filter(|window| moving[*window]);
    windows
        .filter(|window| clock_of(*window) == clock && at_work(*window, |scene| is_wanted(scene)))
        .collect()
}

fn need_frames(windows: &[usize]) {
    state(|state| {
        for window in windows {
            state.windows[*window].is_stale = true;
        }
    });
}

/// The time of the clock that a window has.
pub(super) fn of_window(window: usize) -> f64 {
    let clock = clock_of(window);
    if clock.is_null() {
        with(|rt| rt.time)
    } else {
        time_of(clock)
    }
}

/// When the next timer of a clock is due, or the next change in a window that goes by it.
fn next_moment(clock: *const Inst) -> Option<f64> {
    let (timer, windows) = state(|state| {
        state.time.forget_dropped();
        let own = state
            .time
            .timers
            .iter()
            .filter(|timer| timer.clock == clock);
        let timer = own
            .map(|timer| timer.due)
            .filter(|due| *due < f64::INFINITY);
        let windows: Vec<_> = state.windows.iter().map(|shown| shown.next).collect();
        (timer.reduce(f64::min), windows)
    });
    let frames = windows.into_iter().enumerate();
    let frames = frames.filter(|(window, next)| next.is_some() && clock_of(*window) == clock);
    frames
        .filter_map(|(_, next)| next)
        .chain(timer)
        .reduce(f64::min)
}

/// Lets the timers go on that are due by the clock. Each is a turn. Those that these turns add wait.
fn fire(clock: *const Inst) {
    let now = time_of(clock);
    let mut due: Vec<(f64, Ticket, bool)> = state(|state| {
        let own = state
            .time
            .timers
            .iter()
            .filter(|timer| timer.clock == clock && timer.due <= now);
        own.map(|timer| (timer.due, timer.ticket, timer.is_frame))
            .collect()
    });
    // Those that are due at the same time go on in the order in which they were started.
    due.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, ticket, is_frame) in due {
        let Some(op) = with(|rt| rt.ops.take(ticket)) else {
            continue;
        };
        let mut result = TEST_FRAME;
        let result = if is_frame {
            (&raw mut result).cast()
        } else {
            ptr::null_mut()
        };
        // SAFETY: the operation waits, and gets the type that it was started with.
        busy(|| unsafe { mos_finished(op, result) });
        crate::host::turn_is_over();
    }
}

fn wait(op: *mut Op, clock: *const Inst, ms: f64, is_frame: bool) {
    let due = time_of(clock) + ms.max(0.0);
    let ticket = with(|rt| rt.ops.add(op));
    state(|state| {
        state.time.timers.push(Timer {
            clock,
            due,
            ticket,
            is_frame,
        });
    });
}

fn advance(clock: *const Inst, by: f64) -> Result<(), Trap> {
    do_what_is_left()?;
    let start = time_of(clock);
    let target = start + by.max(0.0);
    let set = |time: f64| state(|state| _ = state.time.now.insert(clock, time));
    let mut moments = 0;
    loop {
        let now = time_of(clock);
        // While something moves, there is a frame every 16 ms.
        let moving = moving_by(clock, Scene::is_moving);
        let picture = (!moving.is_empty()).then(|| {
            let at = start + (((now - start) / TEST_FRAME).floor() + 1.0) * TEST_FRAME;
            if at > now { at } else { at + TEST_FRAME }
        });
        let next = next_moment(clock).into_iter().chain(picture);
        let Some(next) = next.reduce(f64::min).filter(|next| *next <= target) else {
            break;
        };
        if picture == Some(next) {
            need_frames(&moving);
        }
        moments = if next <= now { moments + 1 } else { 0 };
        if moments > MOMENTS {
            return endless("things that wait for no time come again and again");
        }
        set(next.max(now));
        fire(clock);
        do_what_is_left()?;
    }
    set(target);
    // What repeats has no frames on the way: where it is follows from the time alone.
    need_frames(&moving_by(clock, |_| true));
    do_what_is_left().map(drop)
}

/// Lets time pass for a window, in ms.
pub(super) fn pass_in(window: usize, by: f64) -> Result<(), Trap> {
    let clock = made_for(window);
    if clock.is_null() {
        return Err(Trap::new(
            Code::TestWaits,
            "no time can pass: the clock of this view isn't a `TestClock`",
        ));
    }
    advance(clock, by)
}

/// Lets time pass until nothing moves in a window but what repeats forever.
pub(super) fn settle_in(window: usize) -> Result<(), Trap> {
    do_what_is_left()?;
    let mut left = SETTLES;
    while at_work(window, |scene| scene.is_moving()) {
        if left <= 0.0 {
            let mut names = at_work(window, |scene| {
                let views = scene.moving_views();
                views.map(|view| name(scene, view)).collect::<Vec<_>>()
            });
            names.sort_unstable();
            names.dedup();
            let message = format!(
                "after {}s, something still moves: {}",
                SETTLES / 1000.0,
                names.join(", ")
            );
            return Err(Trap::new(Code::TestWaits, message));
        }
        pass_in(window, TEST_FRAME)?;
        left -= TEST_FRAME;
    }
    Ok(())
}

// The functions of `mosaic/test.h`. `clock` and `random` are instances of `TestClock` and `TestRandom`.

/// `clock.now()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_clock_now(clock: *const Inst) -> f64 {
    time_of(clock)
}

/// `clock.advance(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_clock_advance(clock: *const Inst, ms: f64, at: At) {
    if let Err(trap) = advance(clock, ms) {
        trap.stop(at);
    }
}

/// `clock.sleep(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_clock_sleep(op: *mut Op, clock: *const Inst, ms: f64) {
    wait(op, clock, ms, false);
}

/// `clock.frame()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_clock_frame(op: *mut Op, clock: *const Inst) {
    wait(op, clock, TEST_FRAME, true);
}

/// `random.float()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_random(random: *const Inst) -> f64 {
    let seed = state(|state| state.time.tests.random_seed);
    // SAFETY: the instance is one of `TestRandom`, for which this function was made.
    let seed = seed.map_or(1, |seed| unsafe { seed(random) });
    state(|state| {
        let numbers = state.time.random.entry(random);
        numbers.or_insert_with(|| Random::new(seed.into())).float()
    })
}
