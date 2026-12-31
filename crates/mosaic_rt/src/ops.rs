//! Operations that take time, and what other threads send to the main one.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use mosaic_abi::Spoken;

use crate::abi::{self, FileDone, FileError, FileResult, FileValue, Op, TextRef};
use crate::core::{Aside, give_bytes, give_list, give_new, mos_finished};
use crate::events::give_file;
use crate::nodes::Number;
use crate::runtime::with;
use crate::services::disk::{Entry, Problem as FileProblem};

/// Tells operations apart whose addresses are used again.
pub(crate) type Ticket = u64;

/// What was in a file.
#[derive(Debug)]
pub(crate) enum Content<T> {
    /// It is copied into a block of the program when it arrives.
    Copied(T),
    /// It is already in such a block: so many bytes.
    Bytes(Aside, usize),
    /// So many bytes and characters.
    Text(Aside, usize, usize),
}

/// Menus for the bar of the system.
#[derive(Clone, Debug)]
#[allow(dead_code)] // Not every system has one.
pub(crate) struct Menus {
    /// As `mosaic_shell` reads them.
    pub text: String,
    /// The view that they belong to.
    pub view: Number,
}

/// How sharing ended: the cases of the library's `ShareResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[allow(dead_code)] // Not every system has all of them.
pub(crate) enum Sharing {
    Shared,
    Copied,
    Cancelled,
}

/// Why the screen doesn't stay on: the cases of the library's `NotAwake`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[allow(dead_code)] // Not every system has all of them.
pub(crate) enum NotAwake {
    Unsupported,
    Refused,
}

/// Who shows a message at its time: the cases of the library's `Scheduled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[allow(dead_code)] // Not every system has all of them.
pub(crate) enum Scheduled {
    BySystem,
    WhileRunning,
    Refused,
}

/// What a server answered, with any status: the library of the program decides what that means.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Answered {
    pub status: i32,
    /// In lower case, each once.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address that answered.
    pub url: String,
    pub took: Duration,
}

/// Why there is no answer.
#[derive(Debug, PartialEq, Eq)]
#[allow(dead_code)] // Not every system can tell all of them apart.
pub(crate) enum HttpProblem {
    Offline,
    Timeout,
    Failed(String),
}

/// A result, as other threads can make it: nothing of the program.
#[derive(Debug)]
pub(crate) enum Answer {
    /// ms from the call to the frame.
    Frame(f64),
    /// Whether it was done.
    Done(bool),
    Shared(Sharing),
    NotAwake(NotAwake),
    Scheduled(Scheduled),
    /// What became of a text that was to be read aloud.
    Spoken(Spoken),
    /// Text of the clipboard.
    Text(Option<String>),
    /// The picture on the clipboard, as a PNG file.
    Picture(Option<Vec<u8>>),
    Http(Result<Answered, HttpProblem>),
    HttpPart(Result<Vec<u8>, HttpProblem>),
    FileText(Result<Content<String>, FileProblem>),
    FileBytes(Result<Content<Vec<u8>>, FileProblem>),
    FileEntry(Result<Entry, FileProblem>),
    FileEntries(Result<Vec<Entry>, FileProblem>),
    FileDone(Result<(), FileProblem>),
    /// Somebody else has changed what was waited for.
    Changed,
    /// Files, or a folder, that the user has chosen.
    Files(Vec<Entry>),
    /// Something of a service that only some programs have. The others don't need to know how it is given.
    Other(Give),
}

/// Gives the program a result with [`done`].
pub(crate) struct Give(pub Box<dyn FnOnce(*mut Op) + Send>);

impl std::fmt::Debug for Give {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Give")
    }
}

/// Something for the main thread.
pub(crate) enum Arrival {
    Answer(Ticket, Answer),
    /// A foreign function has given its result.
    Called(Ticket, crate::foreign::Block),
    /// A picture was decoded, or can't be.
    Picture(u32, crate::images::Made),
    /// A player or the camera has a new picture.
    #[cfg(any(feature = "picture", feature = "camera"))]
    Frame(i32, &'static crate::images::Film),
    /// Values can't be stored any more, or can be again.
    StorageProblem,
    /// Files, or a text, that were dropped here.
    #[cfg(any(feature = "desktop", target_family = "wasm"))]
    Drop(usize, mosaic_scene::Point, Vec<Entry>, Option<String>),
    /// Files that were pasted here.
    #[cfg(feature = "desktop")]
    Paste(usize, Vec<Entry>),
}

struct Inbox {
    arrivals: Vec<Arrival>,
    /// Makes the main thread look here.
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// For tests that look at what arrives, which is the same for all of them.
#[cfg(test)]
pub(crate) static ALONE: Mutex<()> = Mutex::new(());

static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    arrivals: Vec::new(),
    wake: None,
});

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What wakes the main thread when something arrives.
#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "command-line",
    feature = "embed"
))]
pub(crate) fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    inbox().wake = Some(Arc::new(wake));
}

/// Makes the main thread look whether there is something to do.
pub(crate) fn wake() {
    // Nobody has the inbox while others are told.
    let wake = inbox().wake.clone();
    if let Some(wake) = wake {
        wake();
    }
}

/// Gives something to the main thread. For all threads.
pub(crate) fn arrive(arrival: Arrival) {
    inbox().arrivals.push(arrival);
    wake();
}

/// Whether something has arrived.
pub(crate) fn has_arrivals() -> bool {
    !inbox().arrivals.is_empty()
}

/// Whether something else than the next picture of a video has arrived, for whoever waits until nothing happens any more.
#[cfg(feature = "headless")]
pub(crate) fn has_answers() -> bool {
    let is_other = |arrival: &Arrival| match arrival {
        #[cfg(any(feature = "picture", feature = "camera"))]
        Arrival::Frame(..) => false,
        _ => true,
    };
    inbox().arrivals.iter().any(is_other)
}

/// Takes what has arrived.
pub(crate) fn arrivals() -> Vec<Arrival> {
    std::mem::take(&mut inbox().arrivals)
}

/// Does some work on another thread. Where there are none, it is done at once.
pub(crate) fn work(name: &str, job: impl FnOnce() + Send + 'static) {
    // Enough for everything that is done there, on every system.
    work_with(name, 1 << 20, job);
}

/// The same with so many bytes for the stack. False when the system doesn't give a thread, and the job is lost.
pub(crate) fn work_with(name: &str, stack: usize, job: impl FnOnce() + Send + 'static) -> bool {
    #[cfg(not(target_family = "wasm"))]
    {
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(stack);
        let made = thread.spawn(job);
        if let Err(error) = &made {
            crate::stop::warn("platform.thread", &format!("no thread for {name}: {error}"));
        }
        made.is_ok()
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (name, stack);
        job();
        true
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// Jobs that another thread does one after the other. It ends when nothing is left.
struct Line {
    jobs: VecDeque<Job>,
    is_running: bool,
}

static LINE: Mutex<Line> = Mutex::new(Line {
    jobs: VecDeque::new(),
    is_running: false,
});

fn line() -> MutexGuard<'static, Line> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does some work on another thread, after everything that this was asked for before: of two writes to a file the second one has to win.
fn work_in_order(job: impl FnOnce() + Send + 'static) {
    let mut line = self::line();
    line.jobs.push_back(Box::new(job));
    if !std::mem::replace(&mut line.is_running, true) {
        drop(line);
        work("files", || {
            loop {
                let mut line = self::line();
                let Some(job) = line.jobs.pop_front() else {
                    line.is_running = false;
                    return;
                };
                drop(line);
                job();
            }
        });
    }
}

/// What the end of the program waits for besides, if it uses services that need it.
static AT_END: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

/// Has the end of the program wait until this is done. A library that another program opens again has more than one end, so a service may say it often.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn at_end(wait: fn()) {
    let mut all = AT_END.lock().unwrap_or_else(PoisonError::into_inner);
    if !all.iter().any(|other| ptr::fn_addr_eq(*other, wait)) {
        all.push(wait);
    }
}

/// Waits until everything that was asked for in order is done, so that the end of the program doesn't cut a file off.
pub(crate) fn finish_line() {
    let all = std::mem::take(&mut *AT_END.lock().unwrap_or_else(PoisonError::into_inner));
    for wait in all {
        wait();
    }
    #[cfg(not(target_family = "wasm"))]
    while line().is_running {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// Whether nobody waits for the result of an operation any more.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dropped(Arc<AtomicBool>);

impl Dropped {
    #[cfg(not(target_family = "wasm"))]
    pub fn is(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A call of `clock.frame()`. The next frame is the first one with a later time than the last frame before the call.
pub(crate) struct FrameWait {
    pub ticket: Ticket,
    /// The time of the call.
    pub since: f64,
    /// The time of the last frame before it.
    pub last: f64,
}

/// The operations that wait.
#[derive(Default)]
pub(crate) struct Ops {
    last: Ticket,
    tickets: HashMap<*mut Op, Ticket>,
    waiting: HashMap<Ticket, *mut Op>,
    /// The calls of `clock.frame()`.
    pub frames: Vec<FrameWait>,
    /// What waits for something that perhaps never comes, such as a message of a server.
    listening: Vec<Ticket>,
    /// The calls of `window.closing()` with the place of their window, the oldest first.
    closing: Vec<(Ticket, usize)>,
    /// The calls of `window.keep_awake()` with the place of their window.
    awake: Vec<(Ticket, usize)>,
    /// The calls of `window.menu_choice()` with the place of their window, and the menus.
    pub menus: Vec<(Ticket, usize, Menus)>,
    /// Work that is given up when nobody waits for it.
    costly: HashMap<Ticket, Dropped>,
    /// What ends when it is dropped, such as a voice.
    held: Vec<(Ticket, Box<dyn std::any::Any>)>,
}

impl Ops {
    /// Notes that the program waits.
    pub fn add(&mut self, op: *mut Op) -> Ticket {
        self.last += 1;
        self.tickets.insert(op, self.last);
        self.waiting.insert(self.last, op);
        self.last
    }

    /// Whether the program waits for something that needs no time of the clock, and that comes to an end.
    #[cfg(feature = "headless")]
    pub fn work_goes_on(&self) -> bool {
        let without_end =
            self.closing.len() + self.awake.len() + self.menus.len() + self.listening();
        self.waiting.len() > self.frames.len() + without_end
    }

    /// How much waits for something that others do, and that perhaps never comes.
    #[cfg(feature = "headless")]
    pub fn listening(&self) -> usize {
        self.listening.len() + crate::services::watch::waiting()
    }

    /// Whether this is something that perhaps never comes.
    #[cfg(feature = "test")]
    pub fn is_listening(&self, ticket: Ticket) -> bool {
        self.listening.contains(&ticket)
    }

    /// Notes that the program waits for something that perhaps never comes.
    pub fn add_listening(&mut self, op: *mut Op) -> Ticket {
        let ticket = self.add(op);
        self.listening.push(ticket);
        ticket
    }

    /// Keeps this as long as the program waits.
    pub fn hold(&mut self, ticket: Ticket, what: Box<dyn std::any::Any>) {
        self.held.push((ticket, what));
    }

    /// What the program waits for there perhaps never comes.
    #[cfg(not(target_family = "wasm"))]
    pub fn only_listens(&mut self, ticket: Ticket) {
        self.listening.push(ticket);
    }

    /// The program waits until somebody wants to close this window.
    pub fn add_closing(&mut self, op: *mut Op, window: usize) {
        let ticket = self.add(op);
        self.closing.push((ticket, window));
    }

    /// The program wants the screen to stay on as long as it waits here.
    pub fn add_awake(&mut self, op: *mut Op, window: usize) {
        let ticket = self.add(op);
        self.awake.push((ticket, window));
    }

    /// The places of the windows for which the screen stays on.
    #[cfg(any(feature = "desktop", target_family = "wasm"))]
    pub fn awake(&self) -> impl Iterator<Item = usize> {
        self.awake.iter().map(|(_, window)| *window)
    }

    /// Takes the calls of `window.keep_awake()`, to answer them.
    #[cfg(any(feature = "desktop", target_family = "wasm"))]
    pub fn take_awake(&mut self) -> Vec<Ticket> {
        let all = std::mem::take(&mut self.awake);
        all.into_iter().map(|(ticket, _)| ticket).collect()
    }

    /// The program waits until something is chosen in these menus.
    #[cfg(all(feature = "desktop", any(target_os = "macos", target_os = "ios")))]
    pub fn add_menus(&mut self, op: *mut Op, window: usize, menus: Menus) {
        let ticket = self.add(op);
        self.menus.push((ticket, window, menus));
    }

    /// Whether something waits until somebody wants to close a window.
    #[cfg(target_family = "wasm")]
    pub fn is_kept_open(&self) -> bool {
        !self.closing.is_empty()
    }

    /// Takes the calls of `window.closing()` in some of the windows, to answer them.
    #[cfg(any(
        feature = "desktop",
        feature = "terminal",
        feature = "headless",
        feature = "test"
    ))]
    pub fn take_closing(&mut self, is_meant: impl Fn(usize) -> bool) -> Vec<Ticket> {
        let all = std::mem::take(&mut self.closing);
        let (told, others): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|(_, window)| is_meant(*window));
        self.closing = others;
        told.into_iter().map(|(ticket, _)| ticket).collect()
    }

    /// The tickets of everything that the program waits for and that comes to an end, in no order.
    #[cfg(feature = "test")]
    pub fn all(&self) -> impl Iterator<Item = Ticket> {
        let without_end = |ticket: &Ticket| {
            let mut all = self.closing.iter().chain(&self.awake);
            all.any(|(other, _)| other == ticket)
        };
        let all = self.waiting.keys().copied();
        all.filter(move |ticket| !without_end(ticket))
    }

    /// Whether the program still waits for this.
    #[cfg(any(
        feature = "desktop",
        feature = "test",
        feature = "command-line",
        target_family = "wasm"
    ))]
    pub fn waits(&self, ticket: Ticket) -> bool {
        self.waiting.contains_key(&ticket)
    }

    pub fn take(&mut self, ticket: Ticket) -> Option<*mut Op> {
        let op = self.waiting.remove(&ticket)?;
        self.tickets.remove(&op);
        self.costly.remove(&ticket);
        self.held.retain(|(other, _)| *other != ticket);
        self.listening.retain(|other| *other != ticket);
        Some(op)
    }
}

/// Notes an answer that is known already. The program gets it when the turn is over.
pub(crate) fn answer_later(op: *mut Op, answer: Answer) {
    let ticket = with(|rt| rt.ops.add(op));
    arrive(Arrival::Answer(ticket, answer));
}

/// Starts an operation with files, after those before it.
pub(crate) fn start_in_order(op: *mut Op, job: impl FnOnce() -> Answer + Send + 'static) {
    let ticket = with(|rt| rt.ops.add(op));
    work_in_order(move || arrive(Arrival::Answer(ticket, job())));
}

/// Notes an operation for a thread that wants to know whether someone still waits.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn add_with_drop(op: *mut Op) -> (Ticket, Dropped) {
    let dropped = Dropped::default();
    let ticket = with(|rt| {
        let ticket = rt.ops.add(op);
        rt.ops.costly.insert(ticket, dropped.clone());
        ticket
    });
    (ticket, dropped)
}

/// Starts an operation on a thread of its own, which looks now and then whether someone still waits.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn start(
    op: *mut Op,
    name: &str,
    job: impl FnOnce(&Dropped) -> Answer + Send + 'static,
) {
    let (ticket, dropped) = add_with_drop(op);
    work(name, move || {
        let answer = job(&dropped);
        arrive(Arrival::Answer(ticket, answer));
    });
}

/// The program doesn't wait any more.
#[unsafe(no_mangle)]
pub extern "C" fn mos_op_dropped(op: *mut Op) {
    let ticket = with(|rt| {
        let ticket = rt.ops.tickets.remove(&op)?;
        rt.ops.waiting.remove(&ticket);
        rt.ops.frames.retain(|wait| wait.ticket != ticket);
        rt.ops.closing.retain(|(other, _)| *other != ticket);
        rt.ops.listening.retain(|other| *other != ticket);
        rt.ops.awake.retain(|(other, _)| *other != ticket);
        rt.ops.held.retain(|(other, _)| *other != ticket);
        rt.ops.menus.retain(|(other, ..)| *other != ticket);
        if let Some(dropped) = rt.ops.costly.remove(&ticket) {
            dropped.0.store(true, Ordering::Relaxed);
        }
        Some(ticket)
    });
    if let Some(ticket) = ticket {
        crate::foreign::cancel(ticket);
    }
}

fn file_error(problem: &FileProblem) -> FileError {
    let (tag, failed) = match problem {
        FileProblem::NotFound => (0, ptr::null_mut()),
        FileProblem::Denied => (1, ptr::null_mut()),
        FileProblem::Failed(why) => (2, give_new(why)),
        FileProblem::AlreadyExists => (3, ptr::null_mut()),
    };
    FileError { tag, failed }
}

fn file_result<T, U>(
    result: Result<T, FileProblem>,
    give: impl FnOnce(T) -> *mut U,
) -> FileResult<U> {
    match result {
        Ok(value) => FileResult {
            tag: 0,
            value: FileValue { ok: give(value) },
        },
        Err(problem) => FileResult {
            tag: 1,
            value: FileValue {
                error: file_error(&problem),
            },
        },
    }
}

fn http_error(problem: &HttpProblem) -> abi::HttpError {
    let nothing = abi::HttpErrorValue {
        failed: ptr::null_mut(),
    };
    let (tag, value) = match problem {
        HttpProblem::Offline => (0, nothing),
        HttpProblem::Timeout => (1, nothing),
        HttpProblem::Failed(why) => {
            let failed = give_new(why);
            (3, abi::HttpErrorValue { failed })
        }
    };
    abi::HttpError { tag, value }
}

fn http_result(result: &Result<Answered, HttpProblem>) -> abi::HttpResult {
    match result {
        Ok(answer) => abi::HttpResult {
            tag: 0,
            value: abi::HttpValue {
                ok: abi::Response {
                    status: answer.status,
                    headers: crate::core::give_dict(&answer.headers),
                    body: give_bytes(&answer.body),
                    url: give_new(&answer.url),
                    took: answer.took.as_secs_f64() * 1000.0,
                },
            },
        },
        Err(problem) => abi::HttpResult {
            tag: 1,
            value: abi::HttpValue {
                error: http_error(problem),
            },
        },
    }
}

fn http_part(result: &Result<Vec<u8>, HttpProblem>) -> abi::HttpPart {
    match result {
        Ok(bytes) => abi::HttpPart {
            tag: 0,
            value: abi::HttpPartValue {
                ok: give_bytes(bytes),
            },
        },
        Err(problem) => abi::HttpPart {
            tag: 1,
            value: abi::HttpPartValue {
                error: http_error(problem),
            },
        },
    }
}

/// A file as views get it.
pub(crate) fn dropped_file(file: &Entry) -> mosaic_scene::DropItem {
    mosaic_scene::DropItem::File(mosaic_scene::FileEntry {
        path: mosaic_scene::Str::new(&file.path),
        name: mosaic_scene::Str::new(&file.name),
        size: file.size,
        changed: file.changed,
        is_folder: file.is_folder,
    })
}

/// Files as a list for the program.
fn give_files(files: &[Entry]) -> *mut abi::List<abi::File> {
    give_list(files.iter().map(give_entry))
}

fn give_entry(file: &Entry) -> abi::File {
    give_file(
        &file.path,
        &file.name,
        file.size,
        file.changed,
        file.is_folder,
    )
}

/// Gives a result to an operation that waits. It must have the type that its function promises.
pub(crate) fn done<T>(op: *mut Op, mut result: T) {
    // The program owns what is in it from now on.
    let at = (&raw mut result).cast::<c_void>();
    // SAFETY: the operation waits, and `result` has the type that its function promises.
    unsafe { mos_finished(op, at) };
    std::mem::forget(result);
}

/// Gives the program the result of an operation, which is a turn. Nothing happens if it doesn't wait any more.
pub(crate) fn finish(ticket: Ticket, answer: Answer) {
    let Some(op) = with(|rt| rt.ops.take(ticket)) else {
        return;
    };
    match answer {
        Answer::Frame(ms) => done(op, ms),
        Answer::Done(yes) => done(op, yes),
        Answer::Shared(how) => done(op, how as u8),
        Answer::NotAwake(why) => done(op, why as u8),
        Answer::Scheduled(who) => done(op, who as u8),
        Answer::Spoken(how) => done(op, how as u8),
        Answer::Changed => done(op, ()),
        Answer::Text(text) => {
            let text: TextRef = text.as_deref().map_or(ptr::null_mut(), give_new);
            done(op, text);
        }
        Answer::Picture(data) => {
            let data = data.as_deref().map_or(ptr::null_mut(), give_bytes);
            done(op, data);
        }
        Answer::Http(result) => done(op, http_result(&result)),
        Answer::HttpPart(result) => done(op, http_part(&result)),
        Answer::FileText(result) => {
            done(
                op,
                file_result(result, |text| match text {
                    Content::Copied(text) => give_new(&text),
                    Content::Text(block, bytes, chars) => block.give_text(bytes, chars),
                    Content::Bytes(..) => unreachable!("nobody has looked whether it is text"),
                }),
            );
        }
        Answer::FileBytes(result) => done(
            op,
            file_result(result, |bytes| match bytes {
                Content::Copied(bytes) => give_bytes(&bytes),
                Content::Bytes(block, count) | Content::Text(block, count, _) => {
                    block.give_bytes(count)
                }
            }),
        ),
        Answer::FileEntry(result) => {
            let value = match &result {
                Ok(file) => abi::FileEntryValue {
                    ok: give_entry(file),
                },
                Err(problem) => abi::FileEntryValue {
                    error: file_error(problem),
                },
            };
            let tag = result.is_err().into();
            done(op, abi::FileEntry { tag, value });
        }
        Answer::FileEntries(result) => {
            done(op, file_result(result, |files| give_files(&files)));
        }
        Answer::FileDone(result) => {
            let nothing = FileError {
                tag: 0,
                failed: ptr::null_mut(),
            };
            done(
                op,
                FileDone {
                    tag: result.is_err().into(),
                    error: result.as_ref().map_or_else(file_error, |()| nothing),
                },
            );
        }
        Answer::Other(Give(give)) => give(op),
        Answer::Files(files) => done(op, give_files(&files)),
    }
    crate::host::turn_is_over();
}
