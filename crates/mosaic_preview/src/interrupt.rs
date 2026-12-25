//! Ctrl+C in the terminal, while the program is in a window: it ends as if somebody had closed the window, with everything that it still wants to
//! do then. The second time ends the command at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether somebody wants the program to end. `ring` is called when that begins.
pub fn listen(ring: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let is_over = Arc::new(AtomicBool::new(false));
    let there = is_over.clone();
    follow(move || {
        there.store(true, Ordering::Release);
        ring();
    });
    is_over
}

#[cfg(unix)]
fn follow(tell: impl FnOnce() + Send + 'static) {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::FromRawFd;
    use std::sync::atomic::AtomicI32;

    /// The end of a pipe that a signal can write to.
    static TO_THREAD: AtomicI32 = AtomicI32::new(-1);

    extern "C" fn arrived(_: libc::c_int) {
        // SAFETY: a signal may call `write`, and the pipe stays open.
        unsafe {
            libc::write(TO_THREAD.load(Ordering::Relaxed), b"!".as_ptr().cast(), 1);
        }
    }

    let mut ends = [0; 2];
    // SAFETY: `pipe` writes two numbers. If it can't, Ctrl+C does what it always does.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return;
    }
    for end in ends {
        // SAFETY: programs that are started from here don't get it.
        unsafe { libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    TO_THREAD.store(ends[1], Ordering::Relaxed);
    // SAFETY: this end belongs to nobody else.
    let mut from_signal = unsafe { File::from_raw_fd(ends[0]) };
    std::thread::spawn(move || {
        if from_signal.read_exact(&mut [0]).is_ok() {
            tell();
        }
    });
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: `arrived` does nothing that a signal may not do. A signal that somebody wants to be ignored, as `nohup` does, stays ignored.
        unsafe {
            let mut before: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &raw mut before);
            if before.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = arrived as extern "C" fn(libc::c_int) as libc::sighandler_t;
            // The next one does what it always does.
            action.sa_flags = libc::SA_RESETHAND | libc::SA_RESTART;
            libc::sigaction(signal, &raw const action, std::ptr::null_mut());
        }
    }
}

/// Windows ends the command at once.
#[cfg(not(unix))]
fn follow(_: impl FnOnce() + Send + 'static) {}
