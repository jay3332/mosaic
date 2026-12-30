//! Running the `test` blocks of a program that was translated for them: `mosaic/test.h` in the runtime of `mosaic_c`.
//!
//! Each test runs in a process of its own, because it starts with everything as it is at the start of a program, and because the first thing that
//! is wrong ends it. Everything follows `mosaic_interp/src/runtime/tests.rs`: the same turns in the same order.

mod tell;
mod time;
mod views;

// How tests find views and use them is the same for all ways to run a program, down to the messages.
#[allow(dead_code)]
#[path = "../../../mosaic_interp/src/testing/hands.rs"]
mod hands;
#[allow(dead_code)]
#[path = "../../../mosaic_interp/src/random.rs"]
mod random;
#[allow(dead_code)]
#[path = "../../../mosaic_interp/src/testing/text.rs"]
mod text;
#[allow(dead_code)]
#[path = "../../../mosaic_interp/src/testing/tree.rs"]
mod tree;

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::Write;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use mosaic_scene::{Input, NodeId};
use mosaic_secrets::{Ask, Told};
use mosaic_text::unicode::{Graphemes, Props};

use crate::abi::{App, Frame, slice};
use crate::core::{mos_begun, mos_end, mos_mounted, mos_settle, turn};
use crate::host::Program;
use crate::ops::{self, Answer, Arrival, Scheduled, Sharing, Ticket};
use crate::runtime::{Main, at_work, with};
use crate::services::{self, Wish};
use crate::turns;
use tree::{can_focus, describe, is_there};

/// An instance of a component of the program. Only its address is used.
pub(crate) type Inst = c_void;

/// `mos_at`: a place in the source.
pub(crate) type At = u32;

/// `mos_test`
#[repr(C)]
pub(crate) struct Test {
    name: *const c_char,
    at: At,
    run: unsafe extern "C" fn() -> *mut c_void,
}

/// `mos_tests`
#[repr(C)]
pub(crate) struct Tests {
    all: *const Test,
    count: u32,
    clock: u32,
    test_clock: *const c_void,
    clock_starts: Option<unsafe extern "C" fn(*const Inst) -> f64>,
    /// Only the core asks for it.
    clock_works: Option<unsafe extern "C" fn(*const Inst) -> f64>,
    test_random: *const c_void,
    random_seed: Option<unsafe extern "C" fn(*const Inst) -> i32>,
    language: *const c_char,
}

/// `mos_test_look`: facts about a window, or -1 for those that nobody gives.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Look {
    dark: i8,
    reduced_motion: i8,
    right_to_left: i8,
    can_hover: i8,
    motion: i8,
    theme: i16,
}

unsafe extern "C" {
    static mut mos_test_all: *const Tests;
    fn mos_test_is_settled() -> bool;
    fn mos_test_start(run: unsafe extern "C" fn() -> *mut c_void);
    fn mos_test_is_over() -> bool;
    fn mos_test_let_go() -> bool;
    fn mos_test_go_on() -> bool;
    fn mos_test_clock_of(window: *const Frame) -> *const Inst;
    fn mos_test_clock_for(window: *mut Frame) -> *const Inst;
    fn mos_test_leave();
    fn mos_test_work_on() -> bool;
    fn mos_stop(code: *const c_char, message: *const c_char, bytes: usize, at: At) -> !;
}

/// Why a test ends before its last line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    TestNotFound,
    TestGone,
    TestWaits,
    TestOutside,
    TurnEndless,
    Unsupported,
}

impl Code {
    const fn name(self) -> &'static CStr {
        match self {
            Self::TestNotFound => c"test.not_found",
            Self::TestGone => c"test.gone",
            Self::TestWaits => c"test.waits",
            Self::TestOutside => c"test.outside",
            Self::TurnEndless => c"turn.endless",
            Self::Unsupported => c"program.unsupported",
        }
    }
}

/// The same with a message for people.
#[derive(Debug)]
pub(crate) struct Trap {
    code: Code,
    message: String,
}

impl Trap {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Ends the test. The place is that of the test if there is no other.
    fn stop(&self, at: At) -> ! {
        let at = if at == 0 { state(|state| state.at) } else { at };
        // SAFETY: the program ends here, with a text that is as long as it says.
        unsafe {
            mos_stop(
                self.code.name().as_ptr(),
                self.message.as_ptr().cast(),
                self.message.len(),
                at,
            )
        }
    }
}

/// What the shared files know from the interpreter.
pub(crate) mod intrinsics {
    use super::{Graphemes, Props};

    /// The pieces of a text that people see as one character each.
    pub(crate) fn clusters(text: &str) -> impl Iterator<Item = &str> {
        let mut rest = text;
        std::iter::from_fn(move || {
            let mut rules = Graphemes::new();
            let mut starts =
                (rest.char_indices()).filter(|(_, ch)| rules.starts_cluster(Props::of(*ch)));
            starts.next()?;
            let end = starts.next().map_or(rest.len(), |(at, _)| at);
            let (cluster, after) = rest.split_at(end);
            rest = after;
            Some(cluster)
        })
    }
}

/// How many frames in a row a test may need, and how often things may go on at one time of its clock.
const FRAMES: u32 = 100;
const MOMENTS: u32 = 10_000;

/// A window that a test has rendered.
struct Shown {
    /// When its scene wants the next frame.
    next: Option<f64>,
    /// The turn after its last frame.
    seen: u32,
    /// Something was done to its scene since then.
    is_stale: bool,
    /// Motion takes time in it, by the clock that the test moves.
    is_moving: bool,
}

struct State {
    /// The place of the test.
    at: At,
    /// What windows have around them, unless a `render` says something else.
    look: Look,
    /// The window of each `TestView`, which is another one after a `restart`.
    views: Vec<usize>,
    windows: Vec<Shown>,
    /// What `mos_found` stands for: a window and a view in it.
    found: Vec<(usize, NodeId)>,
    clipboard: Option<String>,
    /// The picture on the clipboard. There is only this or a text.
    picture: Option<Vec<u8>>,
    /// What `secrets` keeps.
    secrets: std::collections::BTreeMap<String, String>,
    time: time::Clocks,
    /// A turn or a frame runs, so the code of the test doesn't.
    is_busy: bool,
    /// What has arrived and waits for others that were asked for before.
    arrived: Vec<Arrival>,
    /// Windows that fill the screen, or don't any more, when the answer arrives.
    filling: Vec<(Ticket, usize, bool)>,
}

static STATE: Main<RefCell<Option<State>>> = Main::new(RefCell::new(None));

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.borrow_mut().as_mut().expect("a test runs"))
}

/// Whether a test runs, which has nothing outside of it.
pub(crate) fn is_running() -> bool {
    STATE.borrow().is_some()
}

/// What becomes of a secret in a test, which has a place of its own.
pub(crate) fn secret(name: &str, ask: Ask) -> Told {
    state(|State { secrets, .. }| match ask {
        Ask::Get => secrets.get(name).cloned().map_or(Told::Nothing, Told::Text),
        Ask::Set(text) => {
            secrets.insert(name.to_owned(), text);
            Told::Done
        }
        Ask::Remove => {
            secrets.remove(name);
            Told::Done
        }
    })
}

/// The program wants something that isn't there in a test.
pub(crate) fn outside(message: String) -> ! {
    Trap::new(Code::TestOutside, message).stop(0)
}

/// Lets something run that isn't the code of the test.
fn busy<R>(f: impl FnOnce() -> R) -> R {
    let before = state(|state| std::mem::replace(&mut state.is_busy, true));
    let result = f();
    state(|state| state.is_busy = before);
    result
}

/// Whether the code of a test has changed nothing that the program has to follow. This asks what tasks of the program wait for with `until`, also
/// those that the test has spawned.
fn is_settled() -> bool {
    // SAFETY: only looks.
    busy(|| unsafe { mos_test_is_settled() })
}

/// The code of a test is about to do something with the program, which first follows what that code has changed.
fn leave_test() -> Result<(), Trap> {
    if state(|state| state.is_busy) {
        return Err(Trap::new(
            Code::Unsupported,
            "this can only be called by the code of a test itself",
        ));
    }
    if !is_settled() {
        // SAFETY: no turn runs.
        busy(|| unsafe { mos_settle() });
        crate::host::turn_is_over();
    }
    Ok(())
}

/// A test looks at the program, which first follows what the test has changed itself, such as the state of a service.
fn follow_test() -> Result<(), Trap> {
    if state(|state| state.is_busy) || is_settled() {
        return Ok(());
    }
    do_what_is_left().map(drop)
}

/// The same for what generated code looks at itself: the events that a view has heard.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_follow() {
    follow_test().unwrap_or_else(|trap| trap.stop(state(|state| state.at)));
}

fn endless<T>(message: &str) -> Result<T, Trap> {
    Err(Trap::new(Code::TurnEndless, message))
}

const ONE_AFTER_THE_OTHER: &str =
    "the program starts one operation after the other, without an end";

/// Lets the program go on until it has nothing to do. True if there was something.
fn do_what_is_left() -> Result<bool, Trap> {
    let (mut frames, mut answers) = (0, 0);
    loop {
        leave_test()?;
        if busy(give_answer) {
            answers += 1;
            frames = 0;
            if answers > MOMENTS {
                return endless(ONE_AFTER_THE_OTHER);
            }
            continue;
        }
        let count = state(|state| state.windows.len());
        let open: Vec<usize> = (0..count).filter(|window| needs_frame(*window)).collect();
        // Services can have a `mount` too.
        // SAFETY: no turn runs.
        if open.is_empty() && !busy(|| unsafe { mos_mounted() }) {
            // Works in the background arrive after everything else that is known at once.
            // SAFETY: as before.
            if busy(|| unsafe { mos_test_work_on() }) {
                crate::host::turn_is_over();
                answers += 1;
                frames = 0;
                if answers > MOMENTS {
                    return endless(ONE_AFTER_THE_OTHER);
                }
                continue;
            }
            return Ok(frames + answers > 0);
        }
        frames += 1;
        if frames > FRAMES {
            // SAFETY: it is a text that stays, or null.
            let begun = unsafe { mos_begun().as_ref().map(|text| CStr::from_ptr(text)) };
            let begun = begun.and_then(|text| text.to_str().ok());
            return endless(
                begun.unwrap_or("the program needs one frame after the other, without an end"),
            );
        }
        for window in open {
            let mut next = busy(|| turns::layout(window, time::of_window(window))).next;
            let scrolls = at_work(window, |scene| scene.scrolls_at_edge());
            if scrolls || state(|state| state.windows[window].is_moving) {
                // What moves gets its frames while time passes.
                next = at_work(window, |scene| {
                    scene.next_besides_motion(&Program { window })
                });
            }
            state(|state| {
                let shown = &mut state.windows[window];
                (shown.next, shown.seen, shown.is_stale) = (next, turn(), false);
            });
        }
    }
}

fn needs_frame(window: usize) -> bool {
    if !with(|rt| rt.windows[window].is_open()) {
        return false;
    }
    let next = state(|state| {
        let shown = &state.windows[window];
        if shown.is_stale || shown.seen != turn() {
            Some(f64::NEG_INFINITY)
        } else {
            shown.next
        }
    });
    next.is_some_and(|next| next <= time::of_window(window))
}

/// Gives the program the result of the operation that it has started before all others. False if it waits for none.
fn give_answer() -> bool {
    loop {
        answer_wishes();
        let first = state(|state| {
            state.arrived.extend(ops::arrivals());
            let arrived = &state.arrived;
            let has_come = |ticket| {
                (arrived.iter())
                    .any(|came| matches!(came, Arrival::Answer(other, _) if *other == ticket))
            };
            state.time.first_other(has_come)
        });
        let came = state(|state| {
            state.arrived.extend(ops::arrivals());
            let is_next = |arrival: &Arrival| match arrival {
                Arrival::Answer(ticket, _) | Arrival::Called(ticket, _) => first == Some(*ticket),
                _ => true,
            };
            let at = state.arrived.iter().position(is_next)?;
            Some(state.arrived.remove(at))
        });
        match came {
            Some(Arrival::Answer(ticket, answer)) => {
                let filling = state(|state| {
                    let mut all = state.filling.iter();
                    let at = all.position(|(other, ..)| *other == ticket)?;
                    Some(state.filling.remove(at))
                });
                if let Some((_, window, on)) = filling {
                    turns::input(window, Input::WindowFull(on));
                }
                ops::finish(ticket, answer);
            }
            Some(Arrival::Called(ticket, block)) => crate::foreign::finish(ticket, block),
            Some(Arrival::Picture(number, made)) => crate::images::came(number, made),
            #[cfg(any(feature = "picture", feature = "camera"))]
            Some(Arrival::Frame(..)) => {}
            Some(Arrival::StorageProblem) => turns::storage_problem(),
            #[cfg(feature = "desktop")]
            Some(Arrival::Drop(..) | Arrival::Paste(..)) => {}
            None if first.is_some() || with(|rt| rt.images.are_coming()) => {
                std::thread::sleep(Duration::from_micros(200));
                continue;
            }
            None => return false,
        }
        return true;
    }
}

/// There is a clipboard, and nobody who would choose a file or read a message.
fn answer_wishes() {
    for wish in services::wishes() {
        let (ticket, answer) = match wish {
            Wish::Title(..)
            | Wish::Window(_)
            | Wish::Close(_)
            | Wish::OpenUrl(_)
            | Wish::Tap(_)
            | Wish::Withdraw(_) => continue,
            Wish::Plan(ticket, _) => (ticket, Answer::Scheduled(Scheduled::Refused)),
            Wish::Message(message) => match message.answer(false, services::messages::REFUSED) {
                Some(answer) => answer,
                None => continue,
            },
            Wish::FullScreen { ticket, window, on } => {
                state(|state| state.filling.push((ticket, window, on)));
                (ticket, Answer::Done(true))
            }
            Wish::Copy { ticket, text } => {
                state(|state| {
                    state.clipboard = Some(text);
                    state.picture = None;
                });
                (ticket, Answer::Done(true))
            }
            Wish::CopyPicture { ticket, data } => {
                state(|state| {
                    state.clipboard = None;
                    state.picture = Some(data);
                });
                (ticket, Answer::Done(true))
            }
            Wish::PastePicture(ticket) => (
                ticket,
                Answer::Picture(state(|state| state.picture.clone())),
            ),
            Wish::Paste(ticket) => (ticket, Answer::Text(state(|state| state.clipboard.clone()))),
            Wish::Choose { ticket, .. } | Wish::Pick { ticket, .. } => {
                (ticket, Answer::Files(Vec::new()))
            }
            Wish::SaveAs { ticket, .. }
            | Wish::AskToNotify(ticket)
            | Wish::Notify { ticket, .. } => (ticket, Answer::Done(false)),
            Wish::Share { ticket, .. } => (ticket, Answer::Shared(Sharing::Cancelled)),
        };
        state(|state| state.arrived.push(Arrival::Answer(ticket, answer)));
    }
}

/// Runs the body of a test until its end.
fn run_body(test: &Test) -> Result<(), Trap> {
    // SAFETY: nothing of the program runs, and `test` is one of its tests.
    unsafe { mos_test_start(test.run) };
    // SAFETY: as before.
    while !unsafe { mos_test_is_over() } {
        // SAFETY: as before.
        if unsafe { mos_test_go_on() } || do_what_is_left()? || unsafe { mos_test_let_go() } {
            continue;
        }
        // SAFETY: as before.
        if !unsafe { mos_test_go_on() } {
            return Err(Trap::new(
                Code::TestWaits,
                "the test waits for something that never happens",
            ));
        }
    }
    // What its last lines have changed is followed as well.
    leave_test()
}

/// Runs one test in this process, which ends with it if something is wrong.
fn run(app: &'static App, tests: &'static Tests, test: &'static Test) {
    // SAFETY: the language is a text of the program.
    let language = unsafe { crate::abi::c_text(tests.language) };
    crate::front::begin_test(app, language.to_owned());
    // SAFETY: nobody else uses it now.
    unsafe { mos_test_all = tests };
    *STATE.borrow_mut() = Some(State {
        at: test.at,
        look: Look {
            dark: -1,
            reduced_motion: -1,
            right_to_left: -1,
            can_hover: -1,
            motion: -1,
            theme: -1,
        },
        views: Vec::new(),
        windows: Vec::new(),
        found: Vec::new(),
        clipboard: None,
        picture: None,
        secrets: Default::default(),
        time: time::Clocks::new(tests),
        is_busy: false,
        arrived: Vec::new(),
        filling: Vec::new(),
    });
    let folder = std::env::temp_dir().join(format!("mosaic-{}", std::process::id()));
    with(|rt| rt.data = Some(folder.clone()));
    if let Err(trap) = run_body(test) {
        trap.stop(0);
    }
    state(|state| state.is_busy = true);
    for window in (0..with(|rt| rt.windows.len())).rev() {
        crate::turns::close(window);
    }
    // SAFETY: as before.
    unsafe {
        mos_test_leave();
        mos_end();
    }
    ops::finish_line();
    crate::runtime::end();
    *STATE.borrow_mut() = None;
    // It is only there if the program has kept something.
    let _ = std::fs::remove_dir_all(folder);
}

/// Runs the tests of a program whose names contain one of the arguments, or all. With `--run` and a number, only this one, and here.
///
/// # Safety
/// `app` and `tests` describe the program and stay as they are, and there are as many arguments. Called once, by the main thread.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_main(
    app: *const App,
    tests: *const Tests,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    // SAFETY: the caller promises it.
    let (app, tests) = unsafe { (&*app, &*tests) };
    // SAFETY: as before.
    let (all, args) = unsafe {
        let args = slice(argv, argc as usize).iter().skip(1);
        (
            slice(tests.all, tests.count as usize),
            args.map(|arg| crate::abi::c_text(*arg))
                .collect::<Vec<&str>>(),
        )
    };
    // SAFETY: the names are texts of the program.
    let names: Vec<&str> = (all.iter())
        .map(|test| unsafe { crate::abi::c_text(test.name) })
        .collect();
    match args[..] {
        ["--run", number] => match number.parse().ok().and_then(|at: usize| all.get(at)) {
            Some(test) => run(app, tests, test),
            None => {
                eprintln!("there is no test {number}");
                return 2;
            }
        },
        ["--list"] => names.iter().for_each(|name| println!("{name}")),
        _ => {
            let is_wanted =
                |name: &str| args.is_empty() || args.iter().any(|arg| name.contains(arg));
            let wanted: Vec<_> = (0..names.len())
                .filter(|at| is_wanted(names[*at]))
                .collect();
            return run_all(&names, &wanted);
        }
    }
    0
}

/// Runs each test in a process of its own, several at the same time, and says in their order how they went.
fn run_all(names: &[&str], wanted: &[usize]) -> c_int {
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(why) => {
            eprintln!("this program doesn't know where it is: {why}");
            return 2;
        }
    };
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let (send, receive) = mpsc::channel();
    let mut failed = 0;
    std::thread::scope(|scope| {
        for _ in 0..threads.min(wanted.len()) {
            let (send, next, program) = (send.clone(), &next, &program);
            scope.spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(test) = wanted.get(at) else { return };
                    let mut command = Command::new(program);
                    let _ = send.send((at, command.args(["--run", &test.to_string()]).output()));
                }
            });
        }
        drop(send);
        let mut done: Vec<_> = wanted.iter().map(|_| None).collect();
        let mut told = 0;
        while let Ok((at, output)) = receive.recv() {
            done[at] = Some(output);
            while let Some(output) = done.get_mut(told).and_then(Option::take) {
                let name = names[wanted[told]];
                let (is_good, text) = match output {
                    Ok(output) => {
                        let mut text = output.stdout;
                        text.extend(output.stderr);
                        let ended = if output.status.code().is_some() {
                            String::new()
                        } else {
                            format!("{}\n", output.status)
                        };
                        let text = format!("{}{ended}", String::from_utf8_lossy(&text));
                        (output.status.success(), text)
                    }
                    Err(why) => (false, format!("it can't be started: {why}\n")),
                };
                told += 1;
                failed += u32::from(!is_good);
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{} {name}", if is_good { "ok    " } else { "FAILED" });
                if !is_good {
                    text.lines()
                        .for_each(|line| _ = writeln!(out, "    {line}"));
                }
            }
        }
    });
    let count = wanted.len();
    println!("{} of {count} tests passed", count - failed as usize);
    c_int::from(failed > 0)
}
