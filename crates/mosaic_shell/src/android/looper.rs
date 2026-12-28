//! Waking the main thread, at a time or from another thread: its looper also waits for descriptors.

use std::ffi::{c_int, c_void};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::shell::Error;

type Looper = *mut c_void;

const EVENT_INPUT: c_int = 1;
/// The looper calls a function instead of returning.
const POLL_CALLBACK: c_int = -2;

#[link(name = "android")]
unsafe extern "C" {
    fn ALooper_forThread() -> Looper;
    fn ALooper_addFd(
        looper: Looper,
        fd: c_int,
        ident: c_int,
        events: c_int,
        callback: Option<extern "C" fn(c_int, c_int, *mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> c_int;
    fn ALooper_removeFd(looper: Looper, fd: c_int) -> c_int;
}

/// Takes the number from an `eventfd` or `timerfd`, so that it no longer counts as readable.
fn read(fd: &OwnedFd) -> bool {
    let mut count = 0u64;
    // SAFETY: the descriptor is open, doesn't block, and gives eight bytes.
    unsafe { libc::read(fd.as_raw_fd(), (&raw mut count).cast(), 8) == 8 }
}

fn owned(fd: c_int, name: &str) -> Result<OwnedFd, Error> {
    if fd < 0 {
        return Err(Error::new(format!(
            "{name}: {}",
            std::io::Error::last_os_error()
        )));
    }
    // SAFETY: just opened, and nobody else has it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Reaches the main thread from others.
pub(crate) struct Wake {
    fd: OwnedFd,
    /// Whether the program asked for this call, not only the shell.
    program: AtomicBool,
    /// What other threads want to be done there.
    work: Mutex<Vec<Work>>,
}

type Work = Box<dyn FnOnce() + Send>;

impl Wake {
    pub(super) fn new() -> Result<Self, Error> {
        // SAFETY: plain arguments.
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        Ok(Self {
            fd: owned(fd, "eventfd")?,
            program: AtomicBool::new(false),
            work: Mutex::default(),
        })
    }

    /// Called from any thread.
    pub(crate) fn wake(&self) {
        if !self.program.swap(true, Ordering::AcqRel) {
            self.post();
        }
    }

    /// Makes the loop turn once, without telling the program.
    pub(super) fn post(&self) {
        let one = 1u64;
        // SAFETY: the descriptor is open and takes eight bytes. It is full only after a number of calls that nobody reaches.
        unsafe { libc::write(self.fd.as_raw_fd(), (&raw const one).cast(), 8) };
    }

    /// Does this on the main thread.
    pub(super) fn run(&self, work: impl FnOnce() + Send + 'static) {
        self.work().push(Box::new(work));
        self.post();
    }

    fn work(&self) -> MutexGuard<'_, Vec<Work>> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does what others want.
    pub(super) fn work_off(&self) {
        let work = std::mem::take(&mut *self.work());
        work.into_iter().for_each(|work| work());
    }

    /// Whether the program asked for it since the last call.
    pub(super) fn take(&self) -> bool {
        // Read first: what comes after that makes it readable again.
        read(&self.fd);
        self.program.swap(false, Ordering::AcqRel)
    }
}

/// Calls at a time.
pub(super) struct Timer(OwnedFd);

impl Timer {
    pub(super) fn new() -> Result<Self, Error> {
        // SAFETY: plain arguments.
        let fd = unsafe {
            libc::timerfd_create(
                libc::CLOCK_MONOTONIC,
                libc::TFD_CLOEXEC | libc::TFD_NONBLOCK,
            )
        };
        Ok(Self(owned(fd, "timerfd_create")?))
    }

    /// The time is in milliseconds on the clock of [`now`](super::now). None turns it off.
    pub(super) fn set(&self, time: Option<f64>) {
        // Zero means off. A time that has passed counts at once.
        let nanos = time.map_or(0, |t| (t * 1e6).clamp(1.0, 9e18) as i64);
        let none = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let spec = libc::itimerspec {
            it_interval: none,
            it_value: libc::timespec {
                tv_sec: (nanos / 1_000_000_000) as libc::time_t,
                tv_nsec: (nanos % 1_000_000_000) as libc::c_long,
            },
        };
        // SAFETY: the descriptor is open and the value is valid.
        unsafe {
            libc::timerfd_settime(
                self.0.as_raw_fd(),
                libc::TFD_TIMER_ABSTIME,
                &raw const spec,
                null_mut(),
            )
        };
    }

    /// Whether the time has come since the last call.
    pub(super) fn take(&self) -> bool {
        read(&self.0)
    }
}

/// A looper that listens to a descriptor. It has to end before the descriptor is closed.
pub(super) struct Watch {
    looper: Looper,
    fd: c_int,
}

impl Watch {
    fn new(
        fd: &OwnedFd,
        call: extern "C" fn(c_int, c_int, *mut c_void) -> c_int,
    ) -> Result<Self, Error> {
        let fd = fd.as_raw_fd();
        // SAFETY: the descriptor is open, and the function has the right type. The main thread has a looper that is there forever.
        let (looper, result) = unsafe {
            let looper = ALooper_forThread();
            if looper.is_null() {
                return Err(Error::new("not on the main thread"));
            }
            (
                looper,
                ALooper_addFd(
                    looper,
                    fd,
                    POLL_CALLBACK,
                    EVENT_INPUT,
                    Some(call),
                    null_mut(),
                ),
            )
        };
        if result == 1 {
            Ok(Self { looper, fd })
        } else {
            Err(Error::new("the looper refused"))
        }
    }

    /// Calls `turn` in the main thread after each use of these two.
    pub(super) fn both(
        wake: &Wake,
        timer: &Timer,
        turn: extern "C" fn(c_int, c_int, *mut c_void) -> c_int,
    ) -> Result<[Self; 2], Error> {
        Ok([Self::new(&wake.fd, turn)?, Self::new(&timer.0, turn)?])
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the looper is the one of the main thread, on which this is.
        unsafe { ALooper_removeFd(self.looper, self.fd) };
    }
}
