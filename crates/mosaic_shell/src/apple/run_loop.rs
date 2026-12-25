//! Waking the main thread, at a time or from another thread.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use super::now;
use crate::reactor::{self, Item};

pub(super) type Ref = *mut c_void;

#[repr(C)]
pub(super) struct SourceContext {
    version: isize,
    info: Ref,
    retain: Ref,
    release: Ref,
    describe: Ref,
    equal: Ref,
    hash: Ref,
    schedule: Ref,
    cancel: Ref,
    perform: extern "C-unwind" fn(Ref),
}

impl SourceContext {
    pub(super) fn new(perform: extern "C-unwind" fn(Ref)) -> Self {
        Self {
            version: 0,
            info: null_mut(),
            retain: null_mut(),
            release: null_mut(),
            describe: null_mut(),
            equal: null_mut(),
            hash: null_mut(),
            schedule: null_mut(),
            cancel: null_mut(),
            perform,
        }
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C-unwind" {
    static kCFRunLoopCommonModes: Ref;
    #[cfg(target_os = "macos")]
    static kCFRunLoopDefaultMode: Ref;
    #[cfg(target_os = "macos")]
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, one: u8) -> i32;
    fn CFRunLoopGetMain() -> Ref;
    fn CFRunLoopWakeUp(run_loop: Ref);
    fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    fn CFRunLoopAddTimer(run_loop: Ref, timer: Ref, mode: Ref);
    fn CFRunLoopSourceCreate(allocator: Ref, order: isize, context: *mut SourceContext) -> Ref;
    fn CFRunLoopSourceSignal(source: Ref);
    fn CFRunLoopTimerCreate(
        allocator: Ref,
        fire: f64,
        interval: f64,
        flags: usize,
        order: isize,
        callout: extern "C-unwind" fn(Ref, Ref),
        context: Ref,
    ) -> Ref;
    fn CFRunLoopTimerSetNextFireDate(timer: Ref, fire: f64);
    fn CFAbsoluteTimeGetCurrent() -> f64;
}

/// Lets the main thread do what others have for it, for so many seconds or until one thing is done.
#[cfg(target_os = "macos")]
pub(super) fn wait(seconds: f64) {
    // SAFETY: a constant of the system, and numbers.
    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 1) };
}

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C-unwind" fn(*mut c_void),
    );
    #[cfg(target_os = "ios")]
    fn dispatch_time(when: u64, nanoseconds: i64) -> u64;
    #[cfg(target_os = "ios")]
    fn dispatch_after_f(
        when: u64,
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C-unwind" fn(*mut c_void),
    );
}

type Work = Box<dyn FnOnce() + Send>;

extern "C-unwind" fn run(context: *mut c_void) {
    // SAFETY: made below, and used only once.
    let work = unsafe { Box::from_raw(context.cast::<Work>()) };
    work();
}

/// Does something on the main thread, when it is free.
pub(super) fn on_main(work: impl FnOnce() + Send + 'static) {
    let work: Box<Work> = Box::new(Box::new(work));
    // SAFETY: the queue exists as long as the process, and the function takes what it gets.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(work).cast(), run) };
}

/// The same, after so many seconds.
#[cfg(target_os = "ios")]
pub(super) fn on_main_after(seconds: u32, work: impl FnOnce() + Send + 'static) {
    let work: Box<Work> = Box::new(Box::new(work));
    // SAFETY: as above.
    unsafe {
        let when = dispatch_time(0, i64::from(seconds) * 1_000_000_000);
        dispatch_after_f(
            when,
            &raw const _dispatch_main_q,
            Box::into_raw(work).cast(),
            run,
        );
    }
}

/// Reaches the main thread from others. There is one for the program.
pub(crate) struct Wake {
    source: Ref,
    /// Whether the program asked for this call, not only the shell.
    program: AtomicBool,
}

// SAFETY: run loops and their sources may be used from all threads.
unsafe impl Send for Wake {}
// SAFETY: as above.
unsafe impl Sync for Wake {}

impl Wake {
    /// `turn` is called on the main thread after each use. The source is never freed, because threads may outlive the program.
    pub(super) fn new(turn: extern "C-unwind" fn(Ref)) -> Self {
        let mut context = SourceContext::new(turn);
        // SAFETY: the context is copied, and the function has the right type.
        let source = unsafe {
            let source = CFRunLoopSourceCreate(null_mut(), 0, &raw mut context);
            // Also while a menu is open or a window is being resized.
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            source
        };
        Self {
            source,
            program: AtomicBool::new(false),
        }
    }

    pub(crate) fn wake(&self) {
        self.program.store(true, Ordering::Release);
        self.post();
    }

    /// Asks for a turn.
    pub(super) fn post(&self) {
        // SAFETY: the source lives as long as the process.
        unsafe {
            CFRunLoopSourceSignal(self.source);
            CFRunLoopWakeUp(CFRunLoopGetMain());
        }
    }

    /// The turn has come.
    pub(super) fn collect(&self) {
        if self.program.swap(false, Ordering::AcqRel) {
            reactor::queue(Item::Wake);
        }
    }
}

/// Wakes the program at a time.
pub(super) struct Timer(Ref);

/// In seconds: never, for a timer.
const NEVER: f64 = 1e10;

impl Timer {
    /// One that wakes the program.
    pub(super) fn new() -> Self {
        extern "C-unwind" fn fire(_: Ref, _: Ref) {
            reactor::post(Item::Wake);
        }
        Self::with(fire)
    }

    /// One that calls this function.
    pub(super) fn with(fire: extern "C-unwind" fn(Ref, Ref)) -> Self {
        // SAFETY: the function has the right type, and no context is allowed. It repeats, because one that doesn't can't be used again.
        unsafe {
            let timer = CFRunLoopTimerCreate(
                null_mut(),
                CFAbsoluteTimeGetCurrent() + NEVER,
                NEVER,
                0,
                0,
                fire,
                null_mut(),
            );
            CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
            Self(timer)
        }
    }

    pub(super) fn set(&self, time: Option<f64>) {
        let left = time.map_or(NEVER, |t| ((t - now()) / 1000.0).max(0.0));
        // SAFETY: the timer is valid.
        unsafe { CFRunLoopTimerSetNextFireDate(self.0, CFAbsoluteTimeGetCurrent() + left) };
    }
}
