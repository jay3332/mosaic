//! Work that several threads do, until it is done or nobody wants it any more.

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How many threads are worth it: as many as the processor has, but not more than eight.
pub(crate) fn threads() -> usize {
    let all = std::thread::available_parallelism();
    all.map_or(1, NonZero::get).min(8)
}

/// After so many steps a thread asks again whether to go on. A step is about as much as shading one pixel, so this takes a
/// millisecond or two, and ten where there are many lights.
const OFTEN: usize = 1 << 12;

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
    fn goes_on(&self) -> bool {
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

    /// For what one thread does.
    pub fn steps(&self) -> Steps<'_> {
        Steps {
            work: self,
            left: OFTEN,
        }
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
                // If the system gives no more threads, those that are there do everything.
                let thread = std::thread::Builder::new().spawn_scoped(scope, run);
                if thread.is_err() {
                    break;
                }
            }
            run();
        });
    }
}

/// Counts what one thread does, so that it often asks whether to go on, whatever it does.
pub(crate) struct Steps<'a> {
    work: &'a Work<'a>,
    left: usize,
}

impl Steps<'_> {
    /// Counts what comes next, and says whether to do it.
    pub fn go_on(&mut self, steps: usize) -> bool {
        if steps < self.left {
            self.left -= steps;
            return true;
        }
        self.left = OFTEN;
        self.work.goes_on()
    }
}
