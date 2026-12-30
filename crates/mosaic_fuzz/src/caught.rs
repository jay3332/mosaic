//! Panics of what is tried: they don't end the run and don't fill the screen, but none is lost, and each says where it comes from.
//!
//! In a build that ends at a panic, nothing can be caught. There each is told before that.

use std::any::Any;
use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::thread::ThreadId;

use crate::compare::Finding;

/// How many panics are remembered. Only the newest are asked for.
const KEPT: usize = 64;

struct Seen {
    number: u64,
    thread: ThreadId,
    text: String,
    place: String,
}

static SEEN: Mutex<VecDeque<Seen>> = Mutex::new(VecDeque::new());
static NUMBER: AtomicU64 = AtomicU64::new(0);

/// Whether nothing else runs in this process, so that what is tried may be quiet on all threads.
static IS_ALONE: AtomicBool = AtomicBool::new(false);
/// How many calls of [`quietly`] there are now.
static QUIET: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The same for this thread.
    static QUIET_HERE: Cell<usize> = const { Cell::new(0) };
}

fn seen() -> MutexGuard<'static, VecDeque<Seen>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn text_of(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().cloned();
    text.or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string))
        .unwrap_or_default()
}

/// Remembers the place of every panic from now on. What doesn't happen in [`quietly`] is told as usual.
pub fn listen() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            note(info);
            let is_quiet = QUIET_HERE.get() > 0
                || IS_ALONE.load(Ordering::Relaxed) && QUIET.load(Ordering::Relaxed) > 0;
            if cfg!(panic = "abort") {
                eprintln!("{}", told(info));
            } else if !is_quiet || is_of_test(info) {
                usual(info);
            }
        }));
    });
}

/// The same for a process that does nothing else: there, threads of what is tried are quiet too.
pub(crate) fn listen_alone() {
    IS_ALONE.store(true, Ordering::Relaxed);
    listen();
}

/// What a test expects itself is no mistake of what it tries.
fn is_of_test(info: &PanicHookInfo<'_>) -> bool {
    let is_test =
        |file: &str| file.starts_with("crates/mosaic_fuzz/tests") || file.starts_with("tests");
    info.location().is_some_and(|at| is_test(at.file()))
}

fn place(info: &PanicHookInfo<'_>) -> String {
    let at = info.location();
    at.map_or("nobody knows where".into(), |at| {
        format!("{}:{}", at.file().replace('\\', "/"), at.line())
    })
}

fn told(info: &PanicHookInfo<'_>) -> String {
    // `hunt` takes the first line as the kind.
    format!("panic at {}\n{}", place(info), text_of(info.payload()))
}

fn note(info: &PanicHookInfo<'_>) {
    let mut seen = seen();
    if seen.len() == KEPT {
        seen.pop_front();
    }
    seen.push_back(Seen {
        number: NUMBER.fetch_add(1, Ordering::Relaxed),
        thread: std::thread::current().id(),
        text: text_of(info.payload()),
        place: place(info),
    });
}

/// Runs something whose panics are caught in it, without a message on the screen. One that isn't caught is told after all.
pub fn quietly<T>(run: impl FnOnce() -> T) -> T {
    struct Quiet(u64);
    impl Drop for Quiet {
        fn drop(&mut self) {
            QUIET_HERE.set(QUIET_HERE.get() - 1);
            QUIET.fetch_sub(1, Ordering::Relaxed);
            if std::thread::panicking() {
                let own = std::thread::current().id();
                let seen = seen();
                let last = (seen.iter().rev()).find(|s| s.thread == own && s.number >= self.0);
                if let Some(last) = last {
                    eprintln!("panic at {}\n{}", last.place, last.text);
                }
            }
        }
    }
    listen();
    QUIET_HERE.set(QUIET_HERE.get() + 1);
    QUIET.fetch_add(1, Ordering::Relaxed);
    let _quiet = Quiet(NUMBER.load(Ordering::Relaxed));
    run()
}

/// Runs something, and gives what is wrong if it panics.
pub fn caught<T>(run: impl FnOnce() -> T) -> Result<T, Finding> {
    quietly(|| catch_unwind(AssertUnwindSafe(run)).map_err(|panic| panicked(&*panic)))
}

/// What is wrong when a part panics. Numbers in the message can be others in each program, so the kind is only the place.
pub fn panicked(panic: &(dyn Any + Send)) -> Finding {
    let text = text_of(panic);
    let own = std::thread::current().id();
    let seen = seen();
    let mut same = seen.iter().rev().filter(|s| s.text == text);
    // A part can have threads of its own.
    let last = same.clone().find(|s| s.thread == own).or(same.next());
    let kind = match last {
        Some(last) => format!("panic at {}", last.place),
        None => format!("panic: {}", text.chars().take(60).collect::<String>()),
    };
    Finding { kind, detail: text }
}

/// A moment, for asking what has panicked since then.
#[derive(Clone, Copy, Debug)]
pub struct Moment(u64);

impl Moment {
    /// This moment.
    pub fn now() -> Self {
        listen();
        Self(NUMBER.load(Ordering::Relaxed))
    }

    /// The first panic since then on any thread, also one that something else has caught or that has only ended its thread.
    pub fn panic_since(self) -> Option<Finding> {
        let seen = seen();
        let first = seen.iter().find(|s| s.number >= self.0)?;
        Some(Finding {
            kind: format!("panic at {}", first.place),
            detail: first.text.clone(),
        })
    }
}

/// Looks at many things at once. If that panics, it looks at each alone. A panic that comes only when there are others is told for the first
/// of a group that is as small as possible.
pub fn each<T: Clone, R>(
    all: &[T],
    mut look: impl FnMut(&[T]) -> Vec<R>,
    broken: impl Fn(Finding) -> R,
    source: impl Fn(&T) -> String,
) -> Vec<R> {
    let together = match caught(|| look(all)) {
        Ok(found) => return found,
        Err(finding) => finding,
    };
    let with_sources = |finding: Finding, some: &[usize]| {
        let sources: Vec<String> = some.iter().map(|i| source(&all[*i])).collect();
        let sources = sources.join("\n--- next program\n");
        broken(Finding {
            detail: format!("{}\n{sources}", finding.detail),
            ..finding
        })
    };
    if all.len() == 1 {
        return vec![with_sources(together, &[0])];
    }
    let mut is_known = false;
    let mut found: Vec<R> = Vec::with_capacity(all.len());
    for (i, one) in all.iter().enumerate() {
        let alone = caught(|| look(std::slice::from_ref(one)).swap_remove(0));
        found.push(alone.unwrap_or_else(|finding| {
            is_known |= finding.kind == together.kind;
            with_sources(finding, &[i])
        }));
    }
    if !is_known {
        let group = smallest(all.len(), |some| {
            let some: Vec<T> = some.iter().map(|i| all[*i].clone()).collect();
            caught(|| look(&some)).is_err_and(|finding| finding.kind == together.kind)
        });
        let kind = format!("only with others: {}", together.kind);
        found[group[0]] = with_sources(Finding { kind, ..together }, &group);
    }
    found
}

/// Which of some things are needed so that something holds for them. It holds for all.
fn smallest(count: usize, mut holds: impl FnMut(&[usize]) -> bool) -> Vec<usize> {
    let mut left: Vec<usize> = (0..count).collect();
    let mut size = count.div_ceil(2);
    loop {
        let mut at = 0;
        while at < left.len() {
            let mut fewer = left.clone();
            fewer.drain(at..(at + size).min(left.len()));
            if !fewer.is_empty() && holds(&fewer) {
                left = fewer;
            } else {
                at += size;
            }
        }
        if size <= 1 {
            return left;
        }
        size = size.div_ceil(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_says_where_it_was() {
        let line = line!() + 1;
        let found = caught::<()>(|| panic!("{} is too much", 3)).unwrap_err();
        assert!(
            found
                .kind
                .ends_with(&format!("mosaic_fuzz/src/caught.rs:{line}")),
            "{}",
            found.kind
        );
        assert_eq!(found.detail, "3 is too much");
        // Also one of another thread, whether somebody waits for it or not.
        let moment = Moment::now();
        let thread = std::thread::spawn(|| quietly::<()>(|| panic!("in a thread of its own")));
        let found = caught(|| {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });
        assert!(
            found
                .unwrap_err()
                .kind
                .contains("mosaic_fuzz/src/caught.rs:")
        );
        assert!(moment.panic_since().is_some());
    }

    #[test]
    fn what_goes_wrong_only_together_is_told() {
        let look = |some: &[u32]| {
            assert!(!(some.contains(&2) && some.contains(&5)), "2 and 5");
            assert!(!some.contains(&7), "7");
            vec![String::new(); some.len()]
        };
        let ask = |all: &[u32]| each(all, look, |finding| finding.detail, |n| format!("({n})"));
        assert_eq!(ask(&[1, 2, 3]), ["", "", ""]);
        assert_eq!(ask(&[6, 7]), ["", "7\n(7)"]);
        assert_eq!(
            ask(&[1, 2, 3, 4, 5]),
            ["", "2 and 5\n(2)\n--- next program\n(5)", "", "", ""]
        );
    }
}
