//! Work that several threads do, until it is done or nobody wants it any more.

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How many threads are worth it: as many as the processor has, but not more than eight.
pub(crate) fn threads() -> usize {
    let all = std::thread::available_parallelism();
    all.map_or(1, NonZero::get).min(8)
}

/// Threads for a picture, and who says whether it is still wanted.
pub(crate) struct Work<'a> {
    threads: usize,
    stop: &'a (dyn Fn() -> bool + Sync),
    stopped: AtomicBool,
}

impl<'a> Work<'a> {
    pub fn new(threads: usize, stop: &'a (dyn Fn() -> bool + Sync)) -> Self {
        Self {
            threads,
            stop,
            stopped: AtomicBool::new(false),
        }
    }

    /// Asks whether to go on. After the first no, it is no for all threads.
    pub fn goes_on(&self) -> bool {
        if self.is_stopped() {
            return false;
        }
        let stop = (self.stop)();
        if stop {
            self.stopped.store(true, Ordering::Relaxed);
        }
        !stop
    }

    /// Whether something was left out.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Lets the threads do numbered jobs. Asks before each of them.
    pub fn share(&self, jobs: usize, job: impl Fn(usize) + Sync) {
        let next = AtomicUsize::new(0);
        let run = || {
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= jobs || !self.goes_on() {
                    break;
                }
                job(i);
            }
        };
        let more = self.threads.min(jobs).saturating_sub(1);
        if more == 0 {
            return run();
        }
        std::thread::scope(|scope| {
            for _ in 0..more {
                scope.spawn(run);
            }
            run();
        });
    }
}
