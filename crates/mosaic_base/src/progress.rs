//! What a command is doing at the moment, and how long each of its steps took.
//!
//! The parts of the compiler say here what they begin and what they have finished. Whoever wants to know makes a [`Progress`] and
//! [follows](Progress::follow) it on a thread. If nobody does, nothing is measured, and not even the clock is asked, which a browser
//! doesn't have.
//!
//! It belongs to a thread instead of being handed on as an argument, because most functions between the one that wants to know and the one that
//! does the work have nothing to do with it. Several builds in one process, as in tests, don't see each other.
//!
//! ```
//! use mosaic_base::progress::{self, Progress, What};
//!
//! let progress = Progress::new();
//! {
//!     let _following = progress.follow();
//!     let _part = progress::part("linux");
//!     let step = progress::begin(What::Compiling);
//!     step.expect(2);
//!     step.done();
//!     step.done();
//! }
//! let parts = progress.parts();
//! assert_eq!((parts[0].name, parts[0].steps[0].done), ("linux", 2));
//! ```

use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

thread_local! {
    static HERE: RefCell<Option<Arc<Progress>>> = const { RefCell::new(None) };
}

/// Something that takes long enough to say how long it took.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// The files of the packages.
    Reading,
    /// Packages from repositories.
    Fetching,
    /// Parsing and everything that `mosaic check` finds.
    Checking,
    /// Leaving out what isn't used, and improving the rest.
    Optimizing,
    /// Writing C or JavaScript.
    Generating,
    /// The library that every native program is linked with.
    Runtime,
    /// The C compiler.
    Compiling,
    /// Cargo, for libraries in Rust that a program calls.
    CompilingRust,
    /// The compiler of Swift, for the same.
    CompilingSwift,
    /// The linker.
    Linking,
    /// Fonts, pictures and other files that a program takes along.
    Assets,
    /// Installers and other packages.
    Packing,
    /// Running tests.
    Testing,
    /// Deciding about statements in a `spec`.
    Proving,
    /// Running a program to look at it.
    Trying,
    /// Running two versions of a program.
    Comparing,
}

impl What {
    /// What people and programs read: `optimizing`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Fetching => "fetching packages",
            Self::Checking => "checking",
            Self::Optimizing => "optimizing",
            Self::Generating => "generating",
            Self::Runtime => "compiling the runtime",
            Self::Compiling => "compiling C",
            Self::CompilingRust => "compiling Rust",
            Self::CompilingSwift => "compiling Swift",
            Self::Linking => "linking",
            Self::Assets => "fonts and files",
            Self::Packing => "packing",
            Self::Testing => "testing",
            Self::Proving => "proving",
            Self::Trying => "trying",
            Self::Comparing => "comparing",
        }
    }

    /// What is counted in it, if anything is.
    pub fn unit(self) -> &'static str {
        match self {
            Self::Testing => "test",
            Self::Proving => "part",
            Self::Trying => "state",
            Self::Comparing => "declaration",
            Self::Packing => "package",
            _ => "file",
        }
    }
}

/// How far a part is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Something else comes before it.
    Waiting,
    /// It is being done.
    Running,
    /// It is over.
    Done,
}

/// Something with steps of its own, such as a target of a build. The one without a name has the steps that belong to none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// `linux`
    pub name: &'static str,
    /// How far it is.
    pub state: State,
    /// How long it has taken so far, with what is no step.
    pub time: Duration,
    /// Its steps, in the order in which they began. What is done several times, such as compiling for two processors, is one.
    pub steps: Vec<Taken>,
}

/// A step as it is at a moment.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Taken {
    /// What is done.
    pub what: What,
    /// Whether it is being done.
    pub is_running: bool,
    /// How long it has taken so far, without the steps inside of it.
    pub time: Duration,
    /// How many of its [units](What::unit) are finished.
    pub done: usize,
    /// How many there are. 0 if nobody knows.
    pub total: usize,
    /// How many of those that are finished were in the cache.
    pub kept: usize,
    /// How many lines were read, if that says something.
    pub lines: usize,
    /// What exactly is done at the moment, such as `AppImage`.
    pub detail: Cow<'static, str>,
}

#[derive(Debug, Default)]
struct Counts {
    done: AtomicUsize,
    total: AtomicUsize,
    kept: AtomicUsize,
    lines: AtomicUsize,
}

#[derive(Debug)]
struct OneStep {
    what: What,
    time: Duration,
    detail: Cow<'static, str>,
    counts: Arc<Counts>,
}

#[derive(Debug)]
struct OnePart {
    name: &'static str,
    state: State,
    time: Duration,
    steps: Vec<OneStep>,
}

#[derive(Debug)]
struct Inner {
    parts: Vec<OnePart>,
    /// The part that is being done.
    part: usize,
    /// The steps that have begun and not ended, by part and place. The time belongs to the last one.
    open: Vec<(usize, usize)>,
    /// Up to when the time was given to somebody.
    since: Instant,
}

impl Inner {
    /// Gives the time that has passed to what was done in it.
    fn pass(&mut self, now: Instant) {
        let time = now.saturating_duration_since(self.since);
        self.since = now;
        self.parts[self.part].time += time;
        if let Some((part, step)) = self.open.last() {
            self.parts[*part].steps[*step].time += time;
        }
    }
}

type Say = Box<dyn Fn(&str) + Send + Sync>;

/// Knows the steps of a command.
pub struct Progress {
    inner: Mutex<Inner>,
    /// Who shows it says what else there is to say, so that both don't mix.
    say: OnceLock<Say>,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("inner", &self.inner)
            .finish_non_exhaustive()
    }
}

impl Progress {
    /// Nothing has begun.
    pub fn new() -> Arc<Self> {
        let all = OnePart {
            name: "",
            state: State::Running,
            time: Duration::ZERO,
            steps: Vec::new(),
        };
        Arc::new(Self {
            inner: Mutex::new(Inner {
                parts: vec![all],
                part: 0,
                open: Vec::new(),
                since: Instant::now(),
            }),
            say: OnceLock::new(),
        })
    }

    /// What this thread does counts here from now on, until the answer is dropped.
    pub fn follow(self: &Arc<Self>) -> Following {
        Following(HERE.replace(Some(self.clone())))
    }

    /// Takes over what [`say`] is told.
    pub fn on_say(&self, say: impl Fn(&str) + Send + Sync + 'static) {
        let _ = self.say.set(Box::new(say));
    }

    /// The parts as they are now, without the nameless one if it has no steps.
    pub fn parts(&self) -> Vec<Part> {
        let mut inner = self.lock();
        inner.pass(Instant::now());
        let open = inner.open.last().copied();
        let parts = inner.parts.iter().enumerate();
        let parts = parts.filter(|(_, part)| !part.name.is_empty() || !part.steps.is_empty());
        let parts = parts.map(|(at, part)| {
            let steps = part.steps.iter().enumerate().map(|(nth, step)| {
                let count = |count: &AtomicUsize| count.load(Ordering::Relaxed);
                Taken {
                    what: step.what,
                    is_running: open == Some((at, nth)),
                    time: step.time,
                    done: count(&step.counts.done),
                    total: count(&step.counts.total),
                    kept: count(&step.counts.kept),
                    lines: count(&step.counts.lines),
                    detail: step.detail.clone(),
                }
            });
            Part {
                name: part.name,
                state: part.state,
                time: part.time,
                steps: steps.collect(),
            }
        });
        parts.collect()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Nothing in here is half done after a panic.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.lock();
        inner.pass(Instant::now());
        change(&mut inner);
    }
}

/// Ends what [`Progress::follow`] has begun.
#[must_use = "it ends when this is dropped"]
#[derive(Debug)]
pub struct Following(Option<Arc<Progress>>);

impl Drop for Following {
    fn drop(&mut self) {
        HERE.set(self.0.take());
    }
}

/// Who wants to know what this thread does.
pub fn here() -> Option<Arc<Progress>> {
    HERE.with_borrow(Clone::clone)
}

/// Says which parts there will be, so that people see what is left.
pub fn plan(names: &[&'static str]) {
    let Some(progress) = here() else { return };
    progress.change(|inner| {
        for name in names {
            find(&mut inner.parts, name);
        }
    });
}

fn find(parts: &mut Vec<OnePart>, name: &'static str) -> usize {
    if let Some(at) = parts.iter().position(|part| part.name == name) {
        return at;
    }
    parts.push(OnePart {
        name,
        state: State::Waiting,
        time: Duration::ZERO,
        steps: Vec::new(),
    });
    parts.len() - 1
}

/// Begins a part. The steps belong to it until the answer is dropped.
pub fn part(name: &'static str) -> InPart {
    let progress = here();
    if let Some(progress) = &progress {
        progress.change(|inner| {
            inner.part = find(&mut inner.parts, name);
            inner.parts[inner.part].state = State::Running;
        });
    }
    InPart(progress)
}

/// Ends what [`part`] has begun.
#[must_use = "it ends when this is dropped"]
#[derive(Debug)]
pub struct InPart(Option<Arc<Progress>>);

impl Drop for InPart {
    fn drop(&mut self) {
        if let Some(progress) = &self.0 {
            progress.change(|inner| {
                inner.parts[inner.part].state = State::Done;
                inner.part = 0;
            });
        }
    }
}

/// Begins a step. It ends when the answer is dropped. One inside of another takes the time for itself.
pub fn begin(what: What) -> Step {
    let step = here().map(|progress| {
        let mut counts = Arc::default();
        progress.change(|inner| {
            let part = inner.part;
            let steps = &mut inner.parts[part].steps;
            let known = steps.iter().position(|step| step.what == what);
            let at = known.unwrap_or_else(|| {
                steps.push(OneStep {
                    what,
                    time: Duration::ZERO,
                    detail: Cow::Borrowed(""),
                    counts: Arc::default(),
                });
                steps.len() - 1
            });
            counts = steps[at].counts.clone();
            inner.open.push((part, at));
        });
        (progress, counts)
    });
    Step(step)
}

/// A step that is being done. Other threads that help with it can count, too.
#[must_use = "it ends when this is dropped"]
#[derive(Debug)]
pub struct Step(Option<(Arc<Progress>, Arc<Counts>)>);

impl Step {
    fn add(&self, to: impl Fn(&Counts) -> &AtomicUsize, count: usize) {
        if let Some((_, counts)) = &self.0 {
            to(counts).fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Whether somebody wants to know, for numbers that take work.
    pub fn is_followed(&self) -> bool {
        self.0.is_some()
    }

    /// There are so many more units to do.
    pub fn expect(&self, count: usize) {
        self.add(|counts| &counts.total, count);
    }

    /// One unit is finished.
    pub fn done(&self) {
        self.add(|counts| &counts.done, 1);
    }

    /// One unit was in the cache.
    pub fn kept(&self) {
        self.add(|counts| &counts.kept, 1);
        self.done();
    }

    /// So many files with so many lines are looked at, all of them at once.
    pub fn reads(&self, files: usize, lines: usize) {
        self.add(|counts| &counts.done, files);
        self.add(|counts| &counts.lines, lines);
    }

    /// What exactly is done now.
    pub fn now(&self, detail: impl Into<Cow<'static, str>>) {
        if let Some((progress, _)) = &self.0 {
            let detail = detail.into();
            progress.change(|inner| {
                if let Some((part, step)) = inner.open.last().copied() {
                    inner.parts[part].steps[step].detail = detail;
                }
            });
        }
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        if let Some((progress, _)) = &self.0 {
            progress.change(|inner| {
                inner.open.pop();
            });
        }
    }
}

/// Tells people something on standard error, in a line of its own.
pub fn say(line: &str) {
    match here().as_deref().and_then(|progress| progress.say.get()) {
        Some(say) => say(line),
        None => eprintln!("{line}"),
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn time_belongs_to_the_innermost_step() {
        let progress = Progress::new();
        let wait = || thread::sleep(Duration::from_millis(20));
        {
            let _following = progress.follow();
            plan(&["web", "linux"]);
            let _part = part("web");
            let outer = begin(What::Generating);
            {
                let _inner = begin(What::Optimizing);
                wait();
            }
            outer.expect(3);
            thread::scope(|scope| {
                scope.spawn(|| outer.done());
                scope.spawn(|| outer.kept());
            });
            let parts = progress.parts();
            assert_eq!(parts[0].state, State::Running);
            assert!(parts[0].steps[0].is_running && !parts[0].steps[1].is_running);
        }
        let parts = progress.parts();
        assert_eq!(parts.len(), 2, "{parts:?}");
        let web = &parts[0];
        assert_eq!((web.name, web.state), ("web", State::Done));
        assert_eq!(parts[1].state, State::Waiting);
        let [generating, optimizing] = &web.steps[..] else {
            panic!("{web:?}");
        };
        let counts = (generating.done, generating.total, generating.kept);
        assert_eq!(counts, (2, 3, 1));
        assert!(optimizing.time >= Duration::from_millis(20), "{web:?}");
        assert!(generating.time < optimizing.time, "{web:?}");
        assert!(web.time >= generating.time + optimizing.time, "{web:?}");
        // What comes after it counts nowhere.
        wait();
        assert_eq!(progress.parts()[0].time, web.time);
    }

    #[test]
    fn the_same_step_again_is_one() {
        let progress = Progress::new();
        let _following = progress.follow();
        for detail in ["deb", "AppImage"] {
            let step = begin(What::Packing);
            step.now(detail);
            step.done();
        }
        let parts = progress.parts();
        assert_eq!(parts[0].steps.len(), 1);
        assert_eq!(
            (parts[0].steps[0].done, &*parts[0].steps[0].detail),
            (2, "AppImage")
        );
    }

    #[test]
    fn nobody_wants_to_know() {
        let step = begin(What::Linking);
        step.done();
        assert!(!step.is_followed() && here().is_none());
        let progress = Progress::new();
        drop(progress.follow());
        assert!(here().is_none());
    }
}
