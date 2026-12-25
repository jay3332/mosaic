//! Work on several processors, with enough stack for programs that are very deep.
//!
//! Where memory is limited, the system can refuse a thread. Then the others do its work, so everything here also works with one thread.

use std::num::NonZero;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, Scope, available_parallelism, scope};

/// The stack for work on a whole program, in bytes. What goes through a program calls itself as deep as the program is.
///
/// The deepest expressions, statements and views that the parser allows take 2 MB. A chain of declarations has no limit, and takes up to 2 KB
/// for each of them: components that show the next one, structs in structs, cells that are computed from each other. Only what is used takes
/// memory, but limits of the system can count all of it.
pub const STACK: usize = 64 << 20;

/// The stack of threads that share the work on many parts of a program. There can be many of them, and where memory is limited, what they have
/// isn't left for anything else.
const SHARED: usize = 16 << 20;

/// Threads have this much without asking.
const USUAL: usize = 2 << 20;

/// More threads than this are hardly faster.
const MOST: usize = 8;

/// Runs `work` with enough stack for programs that are very deep, or with as much as the system gives.
pub fn with_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    if cfg!(target_family = "wasm") {
        // There are no threads, and the module says how large the one stack is.
        return work();
    }
    let work = Mutex::new(Some(work));
    scope(|scope| {
        let mut stack = STACK;
        while stack > USUAL {
            let thread = Builder::new().stack_size(stack);
            match thread.spawn_scoped(scope, || take(&work)()) {
                Ok(thread) => return thread.join().unwrap_or_else(|panic| resume_unwind(panic)),
                Err(_) => stack /= 4,
            }
        }
        take(&work)()
    })
}

/// Starts `work` on a thread of its own, with enough stack. What this gives waits for the result, or does the work itself if there is no thread.
pub fn beside<'s, R: Send + 's>(
    scope: &'s Scope<'s, '_>,
    work: impl FnOnce() -> R + Send + 's,
) -> impl FnOnce() -> R + 's {
    let work = Arc::new(Mutex::new(Some(work)));
    let own = Arc::clone(&work);
    let thread = Builder::new()
        .stack_size(STACK)
        .spawn_scoped(scope, move || take(&work)());
    move || match thread {
        Ok(thread) => thread.join().unwrap_or_else(|panic| resume_unwind(panic)),
        Err(_) => take(&own)(),
    }
}

/// Takes what is there to do. When a thread can't be started, what it should have done stays here.
fn take<F>(work: &Mutex<Option<F>>) -> F {
    let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
    work.expect("it is only done once")
}

/// What `work` gives for each number below `count`, on several processors when there are more than `few`.
pub fn for_each<R: Send>(count: usize, few: usize, work: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let threads = available_parallelism()
        .map_or(1, NonZero::get)
        .min(MOST)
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
    let mut results: Vec<(usize, R)> = scope(|scope| {
        let start = |_| {
            let thread = Builder::new().stack_size(SHARED);
            thread.spawn_scoped(scope, &some).ok()
        };
        let others: Vec<_> = (1..threads).map_while(start).collect();
        let mut done = some();
        for other in others {
            done.extend(other.join().unwrap_or_else(|panic| resume_unwind(panic)));
        }
        done
    });
    results.sort_unstable_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses each of them, and gives how many threads there were at most.
    fn everything_is_done_once_and_in_order() -> usize {
        let threads = Mutex::new(std::collections::HashSet::new());
        let triple = |i| {
            threads.lock().unwrap().insert(std::thread::current().id());
            // So long that no thread is done before the others have begun.
            std::thread::sleep(std::time::Duration::from_micros(200));
            i * 3
        };
        for count in [0, 1, 7, 8, 1000] {
            let expected: Vec<usize> = (0..count).map(|i| i * 3).collect();
            assert_eq!(for_each(count, 1, triple), expected);
            assert_eq!(for_each(count, 10_000, triple), expected);
        }
        let mut place = 1;
        let sum = scope(|scope| {
            let one = beside(scope, || {
                place += 1;
                place
            });
            let two = beside(scope, || 40);
            two() + one()
        });
        assert_eq!((sum, place), (42, 2));
        assert_eq!(with_stack(|| sum + 1), 43);
        threads.into_inner().unwrap().len()
    }

    #[test]
    fn work_is_shared() {
        let threads = everything_is_done_once_and_in_order();
        let processors = available_parallelism().map_or(1, NonZero::get);
        assert_eq!(threads > 1, processors > 1);
    }

    /// The test starts itself again with little memory, where the system refuses threads.
    #[cfg(target_os = "linux")]
    #[test]
    fn little_memory_is_enough() {
        const LIMIT: &str = "MOSAIC_TEST_LIMIT";
        let is_refused = |stack| Builder::new().stack_size(stack).spawn(|| ()).is_err();
        if let Ok(limit) = std::env::var(LIMIT) {
            everything_is_done_once_and_in_order();
            assert_eq!(is_refused(STACK), limit == "60000", "with {limit} KB");
            return;
        }
        // With the first there are some of the threads that share work, with the second all of them but not each of the large ones.
        for limit in ["60000", "150000"] {
            let ran = std::process::Command::new("sh")
                .args(["-c", "ulimit -d \"$0\" && exec \"$@\"", limit])
                .arg(std::env::current_exe().unwrap())
                .args(["--exact", "threads::tests::little_memory_is_enough"])
                .env(LIMIT, limit)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&ran.stdout);
            assert!(said.contains("1 passed"), "with {limit} KB: {ran:?}");
        }
    }

    #[test]
    fn a_panic_goes_on() {
        let panics = |work: fn()| std::panic::catch_unwind(work).is_err();
        assert!(panics(|| with_stack(|| panic!("this is a test"))));
        assert!(panics(|| scope(|scope| {
            beside(scope, || panic!("this is a test"))();
        })));
        assert!(panics(|| drop(for_each(100, 1, |i| assert!(i != 77)))));
    }
}
