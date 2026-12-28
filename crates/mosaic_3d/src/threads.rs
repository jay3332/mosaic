//! Work that several threads do.

use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many threads are worth it: as many as the processor has, but not more than eight.
pub(crate) fn threads() -> usize {
    let all = std::thread::available_parallelism();
    all.map_or(1, NonZero::get).min(8)
}

/// Lets several threads do numbered jobs.
pub(crate) fn share(jobs: usize, threads: usize, work: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    let run = || {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= jobs {
                break;
            }
            work(i);
        }
    };
    let more = threads.min(jobs).saturating_sub(1);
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
