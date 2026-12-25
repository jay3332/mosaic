//! Work on several processors, with enough stack: the generator calls itself as deep as the program is.

use std::sync::atomic::{AtomicUsize, Ordering};

const STACK: usize = 512 << 20;

/// Runs `work` with enough stack for programs that are very deep.
pub fn with_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| beside(scope, work)())
}

/// Starts `work` on a thread of its own, with enough stack. What this gives waits for the result.
pub fn beside<'s, R: Send + 's>(
    scope: &'s std::thread::Scope<'s, '_>,
    work: impl FnOnce() -> R + Send + 's,
) -> impl FnOnce() -> R + 's {
    let thread = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn_scoped(scope, work)
        .expect("a thread");
    || match thread.join() {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// What `work` gives for each number below `count`. On several processors when there are more than `few`.
pub fn for_each<R: Send>(count: usize, few: usize, work: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(8)
        .min(count / few + 1);
    if threads == 1 {
        return (0..count).map(work).collect();
    }
    // Each takes some when it is done with the last ones, because they aren't equally long.
    let at_once = (count / (threads * 16)).max(1);
    let next = AtomicUsize::new(0);
    let some = || {
        let mut done = Vec::new();
        loop {
            let from = next.fetch_add(at_once, Ordering::Relaxed);
            if from >= count {
                return done;
            }
            done.extend((from..count.min(from + at_once)).map(|i| (i, work(i))));
        }
    };
    let mut results: Vec<(usize, R)> = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| beside(scope, &some)).collect();
        let mut done = some();
        others.into_iter().for_each(|other| done.extend(other()));
        done
    });
    results.sort_unstable_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, result)| result).collect()
}
