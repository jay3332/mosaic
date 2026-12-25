//! Stops a program that doesn't come to an end, because whoever waits for it could do nothing else.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Looks from another thread how long the program has been busy.
#[derive(Debug)]
pub struct Watchdog {
    shared: Arc<Shared>,
    begun: Instant,
    /// The thread ends when this is gone.
    _is_needed: Sender<()>,
}

#[derive(Debug)]
struct Shared {
    /// When the program began with something, in ms and never 0. 0 when it waits.
    since: AtomicU64,
    /// What stops it.
    cancel: Mutex<Arc<AtomicBool>>,
}

impl Watchdog {
    /// Stops what takes longer than this.
    pub fn new(patience: Duration) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            since: AtomicU64::new(0),
            cancel: Mutex::default(),
        });
        let begun = Instant::now();
        let (needed, is_needed) = channel();
        let of_thread = shared.clone();
        let look = move || {
            while is_needed.recv_timeout(patience / 20) == Err(RecvTimeoutError::Timeout) {
                let since = of_thread.since.load(Ordering::Acquire);
                let now = begun.elapsed().as_millis() as u64;
                if since > 0 && now.saturating_sub(since) > patience.as_millis() as u64 {
                    let cancel = of_thread.cancel.lock();
                    cancel
                        .unwrap_or_else(|e| e.into_inner())
                        .store(true, Ordering::Relaxed);
                }
            }
        };
        thread::Builder::new().name("watchdog".into()).spawn(look)?;
        Ok(Self {
            shared,
            begun,
            _is_needed: needed,
        })
    }

    /// For a new program: what it has to be given, so that it can be stopped.
    pub fn leash(&self) -> Arc<AtomicBool> {
        let cancel = Arc::<AtomicBool>::default();
        *self.shared.cancel.lock().unwrap_or_else(|e| e.into_inner()) = cancel.clone();
        cancel
    }

    /// The program was stopped, and goes on with other code.
    pub fn forgive(&self) {
        let cancel = self.shared.cancel.lock();
        cancel
            .unwrap_or_else(|e| e.into_inner())
            .store(false, Ordering::Relaxed);
    }

    /// The program does something, which has to end.
    pub fn during<R>(&self, work: impl FnOnce() -> R) -> R {
        let now = self.begun.elapsed().as_millis() as u64;
        self.shared.since.store(now.max(1), Ordering::Release);
        let result = work();
        self.shared.since.store(0, Ordering::Release);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_only_what_is_too_long() {
        let dog = Watchdog::new(Duration::from_millis(400)).unwrap();
        let first = dog.leash();
        for _ in 0..10 {
            dog.during(|| thread::sleep(Duration::from_millis(60)));
        }
        thread::sleep(Duration::from_millis(500));
        assert!(!first.load(Ordering::Relaxed));
        let next = dog.leash();
        let begun = Instant::now();
        dog.during(|| {
            while !next.load(Ordering::Relaxed) {
                assert!(begun.elapsed() < Duration::from_secs(60));
                thread::sleep(Duration::from_millis(5));
            }
        });
        assert!(begun.elapsed() >= Duration::from_millis(400));
        assert!(!first.load(Ordering::Relaxed));
    }
}
