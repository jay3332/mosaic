//! Kernels with `impl gpu` on a graphics card: the functions of `mosaic/card.h`.
//!
//! A thread of its own has the card. The threads of works ask it, and wait. It is only opened once kernels have run on the processor for as long as
//! that takes, and a kernel only goes there if that is faster: both ways are measured. Whatever goes wrong there, the processor computes it again.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use mosaic_compute::{self as compute, Compute, Place, Shader};

/// `mos_card_kernel`
#[repr(C)]
pub struct Kernel {
    code: *const c_void,
    size: u32,
    within: u32,
    floats: u64,
    name: *const c_char,
    result: u8,
    args: u8,
}

/// `mos_card_arg`
#[repr(C)]
pub struct Arg {
    words: *const u32,
    count: u32,
    size: u8,
    kind: u8,
    id: u64,
}

const EACH: u8 = 0;
const SAME: u8 = 1;

/// How long opening a card takes, in nanoseconds: 160 to 260 ms with the driver of NVIDIA.
const OPENING: u64 = 200_000_000;
/// What a call costs on the card however few items there are.
const FIXED: f64 = 150_000.0;
/// Calls that are over sooner on the processor never go to the card for a try.
const SHORT: f64 = 1_000_000.0;
/// So long a kernel runs on the processor before a try, in nanoseconds. The first run on the card also prepares it.
const FIRST_TRY: f64 = 20_000_000.0;
/// How often the thread of a work looks whether anybody still waits for it.
const LOOK: Duration = Duration::from_millis(2);
/// How long the end of the program waits for the card.
const LAST: Duration = Duration::from_secs(3);

/// Who computes: `MOSAIC_KERNELS`, for tests.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Whoever is faster.
    Auto,
    Processor,
    /// Also a card that is only software.
    Card,
    /// The card, and all items are compared, in a program that is being developed.
    Both,
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("MOSAIC_KERNELS").as_deref() {
        Ok("processor") => Mode::Processor,
        Ok("card") => Mode::Card,
        Ok("both") => Mode::Both,
        _ => Mode::Auto,
    })
}

const CLOSED: u8 = 0;
const IS_OPENING: u8 = 1;
const READY: u8 = 2;
/// There is no card, or the program ends.
const NONE: u8 = 3;

static STATE: AtomicU8 = AtomicU8::new(CLOSED);
/// The program ends.
static ENDS: AtomicBool = AtomicBool::new(false);
/// How long kernels that could have been on a card have run on the processor.
static SPENT: AtomicU64 = AtomicU64::new(0);
/// Somebody waits for the card. Others don't, but compute on the processor.
static IS_BUSY: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<Sender<Message>>> = Mutex::new(None);

enum Message {
    Over(Request),
    /// Nobody needs the list with this number on the card any more.
    Forget(u64),
    Close(Sender<()>),
}

/// What a thread waits for.
struct Request {
    kernel: *const Kernel,
    args: *const Arg,
    count: u32,
    out: *mut u32,
    /// The number of the result, or 0.
    id: u64,
    is_left: Arc<AtomicBool>,
    done: Sender<bool>,
}

// SAFETY: whoever sends it waits until it is dropped, and does nothing with these places meanwhile.
unsafe impl Send for Request {}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How fast a kernel is.
#[derive(Clone, Copy, Default, Debug)]
struct Cost {
    /// An item on the processor, in nanoseconds. 0 as long as nobody knows.
    each: f64,
    /// How long the last call on the card took, and for how many items.
    card: Option<(f64, u32)>,
    /// How long it ran on the processor since the last try.
    spent: f64,
    /// How long it has to for the next one.
    patience: f64,
    /// How often the card couldn't do it, one time after the other.
    failed: u32,
}

impl Cost {
    fn took(&mut self, count: u32, ns: f64) {
        self.each = ns / f64::from(count.max(1));
        self.spent += ns;
    }

    fn on_card(&mut self, count: u32, ns: f64) {
        let is_faster = ns < self.each * f64::from(count);
        self.patience = match (self.card, is_faster) {
            (_, true) => FIRST_TRY,
            // It was prepared in this time too, so the next try comes soon.
            (None, false) => FIRST_TRY * 2.0,
            (Some(_), false) => self.patience * 4.0,
        };
        self.card = Some((ns, count));
        self.spent = 0.0;
        self.failed = 0;
    }

    fn wants_card(&self, count: u32) -> bool {
        let here = self.each * f64::from(count);
        if here < FIXED || self.failed >= 2 {
            return false;
        }
        let Some((ns, items)) = self.card else {
            return here >= SHORT && self.spent >= FIRST_TRY;
        };
        let rest = (ns - FIXED).max(0.0) * f64::from(count) / f64::from(items.max(1));
        FIXED + rest < here || here >= SHORT && self.spent >= self.patience
    }
}

static COSTS: Mutex<Vec<(usize, Cost)>> = Mutex::new(Vec::new());

fn with_cost<T>(kernel: *const Kernel, change: impl FnOnce(&mut Cost) -> T) -> T {
    let mut all = lock(&COSTS);
    let key = kernel as usize;
    let at = all.iter().position(|(of, _)| *of == key);
    let at = at.unwrap_or_else(|| {
        all.push((key, Cost::default()));
        all.len() - 1
    });
    change(&mut all[at].1)
}

thread_local! {
    /// When this thread began with what the card should do.
    static BEGAN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Lets the thread begin, if nobody has.
fn open() {
    let was = STATE.compare_exchange(CLOSED, IS_OPENING, Ordering::AcqRel, Ordering::Acquire);
    if was.is_err() {
        return;
    }
    let (send, receive) = channel();
    *lock(&THREAD) = Some(send);
    at_exit();
    let thread = std::thread::Builder::new().name("kernels".into());
    if thread.spawn(move || run(&receive)).is_err() {
        STATE.store(NONE, Ordering::Release);
    }
}

/// `mos_card_wants`
///
/// # Safety
/// `kernel` is a constant of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_card_wants(kernel: *const Kernel, count: u32) -> bool {
    let wants = match mode() {
        Mode::Processor => false,
        Mode::Card | Mode::Both => {
            open();
            while STATE.load(Ordering::Acquire) == IS_OPENING {
                std::thread::sleep(Duration::from_millis(1));
            }
            STATE.load(Ordering::Acquire) == READY
        }
        Mode::Auto => match STATE.load(Ordering::Acquire) {
            CLOSED if SPENT.load(Ordering::Relaxed) >= OPENING => {
                open();
                false
            }
            READY => {
                !IS_BUSY.load(Ordering::Relaxed) && with_cost(kernel, |cost| cost.wants_card(count))
            }
            _ => false,
        },
    };
    BEGAN.set(wants.then(Instant::now));
    wants
}

/// `mos_card_took`
///
/// # Safety
/// `kernel` is a constant of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_card_took(kernel: *const Kernel, count: u32, ns: u64) {
    if ns as f64 >= SHORT {
        SPENT.fetch_add(ns, Ordering::Relaxed);
    }
    with_cost(kernel, |cost| cost.took(count, ns as f64));
}

/// `mos_card_over`
///
/// # Safety
/// `kernel` is a constant of the program, `args` has as many as it says, each with as many words as it says, and `out` has room for the results.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_card_over(
    kernel: *const Kernel,
    args: *const Arg,
    count: u32,
    out: *mut u32,
    id: u64,
    is_left: extern "C" fn() -> bool,
) -> bool {
    if IS_BUSY.swap(true, Ordering::AcqRel) && mode() == Mode::Auto {
        return false;
    }
    let left = Arc::new(AtomicBool::new(false));
    let (done, answer) = channel();
    let request = Request {
        kernel,
        args,
        count,
        out,
        id,
        is_left: left.clone(),
        done,
    };
    let sent = lock(&THREAD)
        .as_ref()
        .map(|thread| thread.send(Message::Over(request)));
    let mut is_done = false;
    if let Some(Ok(())) = sent {
        // Also when nobody waits for the work any more: the places belong to the other thread until it says so.
        is_done = loop {
            match answer.recv_timeout(LOOK) {
                Ok(is_done) => break is_done,
                Err(RecvTimeoutError::Timeout) => {
                    if is_left() {
                        left.store(true, Ordering::Relaxed);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break false,
            }
        };
    }
    IS_BUSY.store(false, Ordering::Release);
    let began = BEGAN.take();
    if !left.load(Ordering::Relaxed) {
        let ns = began.map_or(0.0, |began| began.elapsed().as_nanos() as f64);
        with_cost(kernel, |cost| match is_done {
            true => cost.on_card(count, ns),
            false => cost.failed += 1,
        });
    }
    is_done
}

/// `mos_card_id`
#[unsafe(no_mangle)]
pub extern "C" fn mos_card_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// `mos_card_forget`
#[unsafe(no_mangle)]
pub extern "C" fn mos_card_forget(id: u64) {
    if let Some(thread) = &*lock(&THREAD) {
        _ = thread.send(Message::Forget(id));
    }
}

/// `mos_card_checks`
#[unsafe(no_mangle)]
pub extern "C" fn mos_card_checks(count: u32) -> u32 {
    if mode() == Mode::Both {
        count
    } else {
        count.min(1000)
    }
}

/// `mos_card_differs`
///
/// # Safety
/// Both have the results of so many items.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_card_differs(
    kernel: *const Kernel,
    made: *const u32,
    right: *const u32,
    count: u32,
) -> u32 {
    // SAFETY: the caller promises it.
    let (kernel, made, right) = unsafe {
        let kernel = &*kernel;
        let words = count as usize * usize::from(kernel.result);
        (
            kernel,
            std::slice::from_raw_parts(made, words),
            std::slice::from_raw_parts(right, words),
        )
    };
    let words = usize::from(kernel.result).max(1);
    let mut pairs = made.iter().zip(right).enumerate();
    let found = pairs.find(|(i, (made, right))| {
        let is_float = kernel.floats >> (i % words) & 1 == 1;
        match is_float {
            true => !is_near(**made, **right, kernel.within),
            false => made != right,
        }
    });
    found.map_or(u32::MAX, |(i, _)| i as u32)
}

/// Whether two `float32` are at most so many steps apart.
fn is_near(a: u32, b: u32, within: u32) -> bool {
    if f32::from_bits(a).is_nan() || f32::from_bits(b).is_nan() {
        return f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan();
    }
    // In the order of the numbers, with both zeros in one place.
    let place = |bits: u32| {
        let size = i64::from(bits & 0x7FFF_FFFF);
        if bits >> 31 == 1 { -size } else { size }
    };
    place(a).abs_diff(place(b)) <= u64::from(within)
}

/// The thread that has the card.
fn run(messages: &Receiver<Message>) {
    let mut all = compute();
    all.only(Some(Place::Card));
    while all.is_looking() && !ENDS.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(1));
    }
    let is_there = !ENDS.load(Ordering::Relaxed) && all.card_name().is_some();
    if is_there {
        // The last who asks is the first to be called, and the driver may have asked too while it was opened.
        at_exit();
    }
    STATE.store(if is_there { READY } else { NONE }, Ordering::Release);
    if !is_there && mode() != Mode::Auto {
        eprintln!("kernels: there is no card {:?}", all.reports());
    }
    let mut kernels = HashMap::new();
    // What works still have, by its number.
    let mut lists = HashMap::new();
    while let Ok(message) = messages.recv() {
        match message {
            Message::Over(request) => {
                let is_done =
                    is_there && over(&mut all, &mut kernels, &mut lists, &request).is_some();
                if !is_done && mode() != Mode::Auto {
                    not_there(&request, &all.reports());
                }
                _ = request.done.send(is_done);
            }
            Message::Forget(id) => _ = lists.remove(&id),
            Message::Close(done) => {
                drop(lists);
                drop(kernels);
                drop(all);
                _ = done.send(());
                return;
            }
        }
    }
}

/// Tests ask for the card, and see here that the processor has computed it. The result doesn't tell.
fn not_there(request: &Request, reports: &[String]) {
    // SAFETY: it is a constant of the program, and so is its name.
    let name = unsafe { std::ffi::CStr::from_ptr((*request.kernel).name) };
    let name = name.to_string_lossy();
    eprintln!("kernels: `{name}` isn't done by the card {reports:?}");
}

fn compute() -> Compute {
    #[cfg(not(target_vendor = "apple"))]
    if mode() != Mode::Auto {
        return Compute::with_vulkan(|_| true);
    }
    Compute::new()
}

/// Computes on the card, and writes the results where they belong. Nothing if it can't, the kernel stops, or nobody waits any more.
fn over(
    all: &mut Compute,
    kernels: &mut HashMap<usize, Rc<compute::Kernel>>,
    lists: &mut HashMap<u64, compute::Data>,
    request: &Request,
) -> Option<()> {
    // SAFETY: whoever sent it promises this, and waits.
    let (kernel, args) = unsafe {
        let kernel = &*request.kernel;
        let args = std::slice::from_raw_parts(request.args, kernel.args.into());
        (kernel, args)
    };
    let program = kernels
        .entry(request.kernel as usize)
        // SAFETY: it is a constant of the program.
        .or_insert_with(|| unsafe { program(kernel, args) })
        .clone();
    let args = args.iter().map(|arg| {
        if let Some(known) = lists.get(&arg.id) {
            return match arg.kind {
                EACH => compute::Arg::Each(known.clone()),
                _ => compute::Arg::Whole(known.clone()),
            };
        }
        let words = arg.count as usize * usize::from(arg.size);
        // SAFETY: as above. An empty list has no place.
        let words: Rc<[u32]> = match words {
            0 => Rc::new([]),
            words => unsafe { std::slice::from_raw_parts(arg.words, words) }.into(),
        };
        if arg.kind == SAME {
            return compute::Arg::Same(words);
        }
        let list = all.list(arg.size.into(), words);
        if arg.id != 0 {
            lists.insert(arg.id, list.clone());
        }
        match arg.kind {
            EACH => compute::Arg::Each(list),
            _ => compute::Arg::Whole(list),
        }
    });
    let args = args.collect();
    let mut job = all.over(&program, args).ok()?;
    let waits = Waits::new(request);
    let data = loop {
        if let Some(data) = all.poll(&mut job).ok()? {
            break data;
        }
        waits.go_on()?;
    };
    let words = loop {
        if let Some(words) = all.poll_read(&data).ok()? {
            break words;
        }
        waits.go_on()?;
    };
    if words.len() != request.count as usize * usize::from(kernel.result) {
        return None;
    }
    // SAFETY: there is room for that many.
    unsafe {
        words
            .as_ptr()
            .copy_to_nonoverlapping(request.out, words.len())
    };
    if request.id != 0 {
        lists.insert(request.id, data);
    }
    Some(())
}

/// # Safety
/// All of it is a constant of the program.
unsafe fn program(kernel: &Kernel, args: &[Arg]) -> Rc<compute::Kernel> {
    let lists = args.iter().filter(|arg| arg.kind != SAME);
    let mut shader = Shader {
        lists: lists.map(|arg| arg.size.into()).collect::<Vec<_>>().into(),
        exact: kernel.within == 0,
        ..Shader::none(kernel.result.into())
    };
    let size = kernel.size as usize;
    // SAFETY: the caller promises it.
    unsafe {
        if cfg!(target_vendor = "apple") {
            let text: &'static [u8] = std::slice::from_raw_parts(kernel.code.cast(), size);
            shader.metal = String::from_utf8_lossy(text);
        } else {
            let words: &'static [u32] = std::slice::from_raw_parts(kernel.code.cast(), size / 4);
            shader.spirv = words.into();
        }
    }
    // The program has the function for processors, and runs it when there is no result.
    if kernel.within == 0 {
        compute::Kernel::new(shader, |items, _, _| Err((items.start, 0)))
    } else {
        compute::Kernel::nearly(shader, |items, _, _| Err((items.start, 0)))
    }
}

/// Waits for the card, at first awake.
struct Waits<'r> {
    request: &'r Request,
    began: Instant,
}

impl<'r> Waits<'r> {
    fn new(request: &'r Request) -> Self {
        Self {
            request,
            began: Instant::now(),
        }
    }

    /// Nothing if nobody waits any more.
    fn go_on(&self) -> Option<()> {
        if self.request.is_left.load(Ordering::Relaxed) || ENDS.load(Ordering::Relaxed) {
            return None;
        }
        let waited = self.began.elapsed();
        if waited < Duration::from_micros(50) {
            std::hint::spin_loop();
        } else {
            let rest = (waited / 16).clamp(Duration::from_micros(20), Duration::from_millis(1));
            std::thread::sleep(rest);
        }
        Some(())
    }
}

/// Lets the end of the program close the card first, also if a library in C ends it: drivers don't like it if they are used then. That isn't enough
/// while the card is being opened: the driver may have asked for the same later than this, and is called first. So [`close`] is also called by all ends
/// that are known.
fn at_exit() {
    unsafe extern "C" {
        fn atexit(call: extern "C" fn()) -> i32;
    }
    // SAFETY: `close` can be called at any time, and more than once.
    unsafe { atexit(close) };
}

/// Closes the card, or waits until it is open and closes it then. The program ends.
pub(crate) extern "C" fn close() {
    ENDS.store(true, Ordering::Relaxed);
    let Some(thread) = lock(&THREAD).take() else {
        return;
    };
    STATE.store(NONE, Ordering::Release);
    let (done, answer) = channel();
    if thread.send(Message::Close(done)).is_ok() {
        _ = answer.recv_timeout(LAST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_are_near() {
        let near = |a: f32, b: f32, within| is_near(a.to_bits(), b.to_bits(), within);
        let next = f32::from_bits(1.0f32.to_bits() + 1);
        assert!(near(1.0, next, 1) && !near(1.0, next, 0));
        assert!(near(0.0, -0.0, 0) && near(f32::NAN, -f32::NAN, 1));
        assert!(!near(f32::NAN, 1.0, u32::MAX) && !near(1.0, -1.0, 9));
        let least = f32::from_bits(1);
        assert!(near(least, -least, 2) && !near(least, -least, 1));
    }

    #[test]
    fn who_is_faster_computes() {
        let mut cost = Cost::default();
        assert!(!cost.wants_card(1_000_000), "the processor comes first");
        cost.took(1_000_000, 10e6);
        assert!(!cost.wants_card(1_000_000));
        cost.took(1_000_000, 10e6);
        assert!(cost.wants_card(1_000_000));
        // Preparing took long.
        cost.on_card(1_000_000, 40e6);
        assert!(!cost.wants_card(1_000_000));
        for _ in 0..4 {
            cost.took(1_000_000, 10e6);
        }
        assert!(cost.wants_card(1_000_000), "another try");
        cost.on_card(1_000_000, 2e6);
        assert!(cost.wants_card(1_000_000) && cost.wants_card(100_000));
        assert!(!cost.wants_card(1_000), "too few");
        cost.failed = 2;
        assert!(!cost.wants_card(1_000_000));
    }
}
