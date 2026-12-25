//! Stops a program that doesn't come to an end, because whoever waits for it could do nothing else.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a program may be busy when somebody wants it to end.
const LAST: Duration = Duration::from_secs(1);

/// Looks from another thread how long the program has been busy.
#[derive(Debug)]
pub struct Watchdog {
    shared: Arc<Shared>,
    begun: Instant,
    /// The thread ends when this is gone.
    _is_needed: Sender<()>,
}

struct Shared {
    /// When the program began with something, in ms and never 0. 0 when it waits.
    since: AtomicU64,
    /// What stops it.
    cancel: Mutex<Arc<AtomicBool>>,
    /// Says whether somebody wants it to end.
    is_over: Mutex<Option<Box<dyn Fn() -> bool + Send>>>,
    /// It was stopped because somebody wanted that.
    was_ended: AtomicBool,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

impl Watchdog {
    /// Stops what takes longer than this.
    pub fn new(patience: Duration) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            since: AtomicU64::new(0),
            cancel: Mutex::default(),
            is_over: Mutex::default(),
            was_ended: AtomicBool::new(false),
        });
        let begun = Instant::now();
        let (needed, is_needed) = channel();
        let of_thread = shared.clone();
        let look = move || {
            while is_needed.recv_timeout(patience / 20) == Err(RecvTimeoutError::Timeout) {
                let since = of_thread.since.load(Ordering::Acquire);
                let now = begun.elapsed().as_millis() as u64;
                let busy = Duration::from_millis(now.saturating_sub(since));
                if since == 0 || busy <= LAST.min(patience) {
                    continue;
                }
                let is_over = of_thread.is_over.lock();
                let is_over = is_over
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .is_some_and(|is_over| is_over());
                if is_over || busy > patience {
                    of_thread.was_ended.store(is_over, Ordering::Relaxed);
                    let cancel = of_thread.cancel.lock();
                    cancel
                        .unwrap_or_else(PoisonError::into_inner)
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

    /// What says whether somebody wants the program to end, as with Ctrl+C. A program that is busy with something can't hear of it by itself, so it
    /// is stopped then. It is asked on another thread, and only when the program has been busy for more than a second.
    pub fn listen(&self, is_over: impl Fn() -> bool + Send + 'static) {
        let mut here = self
            .shared
            .is_over
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *here = Some(Box::new(is_over));
    }

    /// Whether it has stopped a program because somebody wanted it to end, and not because it took too long.
    pub fn was_ended(&self) -> bool {
        self.shared.was_ended.load(Ordering::Relaxed)
    }

    /// For a new program: what it has to be given, so that it can be stopped.
    pub fn leash(&self) -> Arc<AtomicBool> {
        let cancel = Arc::<AtomicBool>::default();
        *self
            .shared
            .cancel
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = cancel.clone();
        cancel
    }

    /// The program was stopped, and goes on with other code.
    pub fn forgive(&self) {
        let cancel = self.shared.cancel.lock();
        cancel
            .unwrap_or_else(PoisonError::into_inner)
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
    #[test]
    fn stops_what_somebody_wants_to_end() {
        let dog = Watchdog::new(Duration::from_secs(20)).unwrap();
        let cancel = dog.leash();
        let wants = Arc::new(AtomicBool::new(true));
        let there = wants.clone();
        dog.listen(move || there.load(Ordering::Relaxed));
        // What is done soon ends by itself.
        dog.during(|| thread::sleep(Duration::from_millis(300)));
        thread::sleep(Duration::from_millis(1200));
        assert!(!cancel.load(Ordering::Relaxed) && !dog.was_ended());
        let begun = Instant::now();
        dog.during(|| {
            while !cancel.load(Ordering::Relaxed) {
                assert!(begun.elapsed() < Duration::from_secs(15));
                thread::sleep(Duration::from_millis(5));
            }
        });
        assert!(dog.was_ended());
    }
}
