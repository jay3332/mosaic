//! Stops a program that doesn't come to an end, because whoever waits for it could do nothing else.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, thread};

/// How long a program may be busy when somebody wants it to end.
const LAST: Duration = Duration::from_secs(1);

/// How many times as long as its patience a watchdog waits for a program that gets hardly any time from a busy machine.
const SLOWEST: u32 = 4;

/// Looks from another thread how long the program has been busy, and sleeps while the program waits.
#[derive(Debug)]
pub struct Watchdog {
    shared: Arc<Shared>,
    begun: Instant,
    /// Wakes the thread, which ends when this is gone.
    wake: Sender<()>,
}

struct Shared {
    /// When the program began with something, in ms and never 0. 0 when it waits.
    since: AtomicU64,
    /// The thread has seen that the program waits, and sleeps until somebody wakes it.
    sleeps: AtomicBool,
    #[cfg(test)]
    looks: AtomicU64,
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
    /// Stops what takes longer than this. While other programs have the processor, a program can't get done with anything. So where the
    /// system says how long it has computed, that has to be as long too, unless the clock says `SLOWEST` times as much.
    pub fn new(patience: Duration) -> std::io::Result<Self> {
        Self::measured(patience, computed)
    }

    fn measured(patience: Duration, computed: fn() -> Option<Duration>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            since: AtomicU64::new(0),
            sleeps: AtomicBool::new(false),
            #[cfg(test)]
            looks: AtomicU64::new(0),
            cancel: Mutex::default(),
            is_over: Mutex::default(),
            was_ended: AtomicBool::new(false),
        });
        let begun = Instant::now();
        let (wake, woken) = channel();
        let of_thread = shared.clone();
        let look = move || {
            // What it is busy with, and how long it had computed when that was first seen.
            let mut seen = (0, None);
            loop {
                // Each side writes its own value before it reads the other one's, so one of them sees that there is something to do.
                of_thread.sleeps.store(true, Ordering::SeqCst);
                if of_thread.since.load(Ordering::SeqCst) == 0 && woken.recv().is_err() {
                    return;
                }
                of_thread.sleeps.store(false, Ordering::SeqCst);
                if woken.recv_timeout(patience / 20) == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
                #[cfg(test)]
                of_thread.looks.fetch_add(1, Ordering::Relaxed);
                let since = of_thread.since.load(Ordering::Acquire);
                let now = begun.elapsed().as_millis() as u64;
                let busy = Duration::from_millis(now.saturating_sub(since));
                if since != 0 && since != seen.0 {
                    seen = (since, computed());
                }
                if since == 0 || busy <= LAST.min(patience) {
                    continue;
                }
                let is_over = of_thread.is_over.lock();
                let is_over = is_over
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .is_some_and(|is_over| is_over());
                let is_too_long = || {
                    let work = computed()
                        .zip(seen.1)
                        .map(|(now, then)| now.saturating_sub(then));
                    // The first look comes a little after the beginning.
                    let is_work = work.is_none_or(|work| work + patience / 10 > patience);
                    busy > patience * SLOWEST || busy > patience && is_work
                };
                if is_over || is_too_long() {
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
            wake,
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
        self.shared.since.store(now.max(1), Ordering::SeqCst);
        if self.shared.sleeps.load(Ordering::SeqCst)
            && self.shared.sleeps.swap(false, Ordering::SeqCst)
        {
            // It only fails if the thread is gone, and then nobody has to be told.
            let _ = self.wake.send(());
        }
        let result = work();
        self.shared.since.store(0, Ordering::Release);
        result
    }
}

/// How long all threads of this process have computed, where Linux says it.
fn computed() -> Option<Duration> {
    let all = fs::read_to_string("/proc/self/stat").ok()?;
    // The name of the program comes before this, and can have spaces and brackets itself.
    let (_, fields) = all.rsplit_once(") ")?;
    let mut fields = fields.split(' ').skip(11);
    let mut ticks = || fields.next()?.parse::<u64>().ok();
    // For the program and for the system, in hundredths of a second.
    Some(Duration::from_millis((ticks()? + ticks()?) * 10))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_machine_gives_more_time() {
        let patience = Duration::from_millis(400);
        let time_to_stop = |computed: fn() -> Option<Duration>| {
            let dog = Watchdog::measured(patience, computed).unwrap();
            let cancel = dog.leash();
            let begun = Instant::now();
            dog.during(|| {
                while !cancel.load(Ordering::Relaxed) {
                    assert!(begun.elapsed() < Duration::from_secs(60));
                    thread::sleep(Duration::from_millis(5));
                }
            });
            begun.elapsed()
        };
        // Others have the processor all the time.
        assert!(time_to_stop(|| Some(Duration::ZERO)) >= patience * SLOWEST);
        // Nobody knows.
        assert!(time_to_stop(|| None) >= patience);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn knows_how_long_it_has_computed() {
        let before = computed().expect("Linux says it");
        let begun = Instant::now();
        while computed().unwrap() < before + Duration::from_millis(50) {
            assert!(begun.elapsed() < Duration::from_secs(60));
        }
    }

    #[test]
    fn sleeps_while_the_program_waits() {
        let dog = Watchdog::new(Duration::from_millis(200)).unwrap();
        let looks = || dog.shared.looks.load(Ordering::Relaxed);
        let begun = Instant::now();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(looks(), 0);
        for _ in 0..3 {
            let mut seen = looks();
            dog.during(|| {
                while looks() == seen {
                    assert!(begun.elapsed() < Duration::from_secs(60));
                    thread::sleep(Duration::from_millis(5));
                }
            });
            // It sees that the program waits again, and then nothing more.
            while seen != looks() {
                assert!(begun.elapsed() < Duration::from_secs(60));
                seen = looks();
                thread::sleep(Duration::from_millis(300));
            }
        }
    }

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
