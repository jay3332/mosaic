//! Waking the loop from other threads.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::shell::Error;

/// A pipe that makes `poll` return.
pub(crate) struct Wake {
    read: i32,
    write: i32,
    pending: AtomicBool,
}

impl Wake {
    pub(super) fn new() -> Result<Self, Error> {
        let mut fds = [0; 2];
        // SAFETY: `fds` has room for the two descriptors.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            let error = std::io::Error::last_os_error();
            return Err(Error::new(format!("pipe2: {error}")));
        }
        Ok(Self {
            read: fds[0],
            write: fds[1],
            pending: AtomicBool::new(false),
        })
    }

    pub(super) fn descriptor(&self) -> i32 {
        self.read
    }

    /// Where a byte makes the loop turn, for handlers of signals.
    pub(super) fn sender(&self) -> i32 {
        self.write
    }

    /// Called from any thread.
    pub(crate) fn wake(&self) {
        // One byte is enough until the loop has seen it.
        if !self.pending.swap(true, Ordering::AcqRel) {
            self.nudge();
        }
    }

    /// Makes the loop turn once, without telling the program. Called from any thread.
    pub(super) fn nudge(&self) {
        // SAFETY: the descriptor is open as long as `self`, and one byte is readable from the array.
        unsafe { libc::write(self.write, [1u8].as_ptr().cast(), 1) };
    }

    /// Whether it was used since the last call.
    pub(super) fn take(&self) -> bool {
        let mut bytes = [0u8; 8];
        // Always read, and first: a byte that arrives after `pending` was seen would otherwise stay in the pipe and keep the loop awake.
        // SAFETY: the descriptor is open and the buffer valid. The pipe doesn't block.
        unsafe { libc::read(self.read, bytes.as_mut_ptr().cast(), bytes.len()) };
        self.pending.swap(false, Ordering::AcqRel)
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        // SAFETY: both descriptors belong to this object and nobody uses it any more.
        unsafe {
            libc::close(self.read);
            libc::close(self.write);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn wakes_count_once_until_seen() {
        let wake = Arc::new(Wake::new().unwrap());
        assert!(!wake.take());
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let wake = wake.clone();
                std::thread::spawn(move || wake.wake())
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert!(wake.take());
        assert!(!wake.take());
        wake.wake();
        assert!(wake.take());
        wake.nudge();
        assert!(!wake.take());
    }
}
