//! Running the tests of a program: chapter 19 of the specification.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use mosaic_base::{FileId, SourceMap, Span};
use mosaic_ir::Program;
use mosaic_text::FontDb;

use crate::platform::Memory;
use crate::{Code, Options, Runtime, Trap, Warning};

/// Which tests to run, and how.
#[derive(Clone, Debug)]
pub struct TestOptions {
    /// Only tests whose name has this in it.
    pub filter: Option<String>,
    /// Only tests in these files. Empty for all.
    pub files: Vec<FileId>,
    /// How many run at the same time, or 0 for as many as the machine has cores.
    pub threads: usize,
    /// How long a test may take on the clock on the wall. Its own clock has nothing to do with this.
    pub time_limit: Duration,
    /// How many steps the code of a test may take, for a limit that doesn't depend on the machine.
    pub step_limit: Option<u64>,
    /// The folders of modules, for `matches_picture`.
    pub folders: HashMap<FileId, PathBuf>,
    /// Where the pictures of the program are, by the names that it has for them.
    pub assets: Arc<HashMap<String, PathBuf>>,
    /// Makes the fonts of windows.
    pub fonts: fn() -> FontDb,
}

impl Default for TestOptions {
    fn default() -> Self {
        Self {
            filter: None,
            files: Vec::new(),
            threads: 0,
            time_limit: Duration::from_secs(10),
            step_limit: None,
            folders: HashMap::new(),
            assets: Arc::default(),
            fonts: FontDb::bundled,
        }
    }
}

/// What came of the tests.
#[derive(Clone, Debug)]
pub struct Report {
    /// Every test that ran, in the order of the source.
    pub results: Vec<TestResult>,
    /// How many were left out by the filter.
    pub left_out: usize,
    /// How long all of it took.
    pub time: Duration,
}

/// What came of one test.
#[derive(Clone, Debug)]
pub struct TestResult {
    /// Its number in [`Program::tests`].
    pub test: usize,
    /// Its name.
    pub name: String,
    /// Where it is.
    pub span: Span,
    /// How long it took.
    pub time: Duration,
    /// How it ended.
    pub outcome: Outcome,
    /// What it printed.
    pub printed: Vec<String>,
    /// What is probably a mistake, though the test didn't fail for it.
    pub warnings: Vec<Warning>,
    /// Pictures that weren't there before, and were written now.
    pub new_pictures: Vec<PathBuf>,
}

/// How a test ended.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// As it should.
    Passed,
    /// Something was wrong.
    Failed(Box<Failure>),
}

/// Why a test failed.
#[derive(Clone, Debug)]
pub struct Failure {
    /// What stopped it, with the place and, for a comparison, [both sides](Trap::sides).
    pub trap: Trap,
    /// The source at that place.
    pub source: String,
    /// That place for people: `app.mos:12:3`.
    pub place: String,
    /// What was on the screen, for each `render` that the test has done.
    pub screens: Vec<String>,
    /// Pictures that are different from the approved ones: the new ones.
    pub pictures: Vec<PathBuf>,
}

impl Report {
    /// How many tests failed.
    pub fn failed(&self) -> usize {
        let is_failed = |result: &&TestResult| matches!(result.outcome, Outcome::Failed(_));
        self.results.iter().filter(is_failed).count()
    }

    /// The report for people: every failure with all there is to say about it, and a last line that counts.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for result in &self.results {
            if let Outcome::Failed(failure) = &result.outcome {
                let _ = writeln!(
                    out,
                    "failed: {}\n{}",
                    result.name,
                    failure.to_text(&result.printed)
                );
            }
        }
        let (all, failed) = (self.results.len(), self.failed());
        let _ = write!(out, "{} passed, {failed} failed", all - failed);
        if self.left_out > 0 {
            let _ = write!(out, ", {} left out", self.left_out);
        }
        let _ = writeln!(out, ", in {:.2} s", self.time.as_secs_f64());
        out
    }
}

impl Failure {
    /// Everything about the failure, a few lines.
    pub fn to_text(&self, printed: &[String]) -> String {
        let indented = |text: &str, by: usize| {
            let lines = text.lines().map(|line| format!("{:by$}{line}\n", ""));
            lines.collect::<String>()
        };
        let mut out = String::new();
        let _ = writeln!(out, "  {} {}", self.place, self.trap.code().name());
        match self.trap.sides() {
            Some([left, right]) => {
                let _ = writeln!(out, "  this isn't true: {}", self.source.trim());
                let _ = writeln!(out, "    left:  {left}\n    right: {right}");
            }
            None => {
                out += &indented(self.trap.message(), 2);
                if !self.source.is_empty() {
                    out += &indented(&self.source, 4);
                }
            }
        }
        if let Some(turn) = self.trap.turn() {
            let _ = writeln!(out, "  after: {turn}");
        }
        for picture in &self.pictures {
            let _ = writeln!(out, "  the new picture: {}", picture.display());
        }
        if !printed.is_empty() {
            let _ = writeln!(out, "  printed:");
            out += &indented(&printed.join("\n"), 4);
        }
        for screen in &self.screens {
            let _ = writeln!(out, "  on the screen:");
            out += &indented(screen, 4);
        }
        out
    }
}

/// A test that runs: since when, and how to stop it.
type Slot = Mutex<Option<(Instant, Arc<AtomicBool>)>>;

/// How much stack each thread has. Most of it is for the layout of views inside of each other.
const STACK: usize = 16 << 20;

/// What the threads that run tests share.
struct Shared {
    program: Program,
    sources: SourceMap,
    options: TestOptions,
    /// The tests to run.
    wanted: Vec<usize>,
    /// How many of them have been begun.
    begun: AtomicUsize,
    /// One for each thread.
    slots: Vec<Slot>,
}

/// The test that a thread runs, for [`give_up`].
struct Running {
    shared: Arc<Shared>,
    thread: usize,
    test: usize,
    since: Instant,
    sender: mpsc::Sender<TestResult>,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// Lets a thread run tests until none is left.
fn start(shared: Arc<Shared>, thread: usize, sender: mpsc::Sender<TestResult>) {
    let work = move || {
        // Nothing in a program can be used by two threads at once.
        let program = Rc::new(shared.program.clone());
        while let Some(&test) = shared
            .wanted
            .get(shared.begun.fetch_add(1, Ordering::Relaxed))
        {
            RUNNING.set(Some(Running {
                shared: shared.clone(),
                thread,
                test,
                since: Instant::now(),
                sender: sender.clone(),
            }));
            let result = run_one(&program, &shared, test, &shared.slots[thread]);
            RUNNING.set(None);
            if sender.send(result).is_err() {
                return;
            }
        }
    };
    std::thread::Builder::new()
        .name("tests".to_owned())
        .stack_size(STACK)
        .spawn(work)
        .expect("the system has threads");
}

/// For the hook for panics of a program that is built without unwinding, where a mistake in the interpreter would end all tests: only the test of
/// this thread has failed then. Another thread goes on with the rest, and this one stays here for ever. Does nothing if this thread runs no test.
pub fn give_up(why: &str) {
    let Some(running) = RUNNING.take() else {
        return;
    };
    let shared = running.shared;
    let mut result = begin(&shared.program, running.test);
    result.time = running.since.elapsed();
    result.fail(mistake(why), &shared.sources, Vec::new(), Vec::new());
    // Nobody hears of it if the command has ended meanwhile.
    let _ = running.sender.send(result);
    start(shared, running.thread, running.sender);
    loop {
        std::thread::park();
    }
}

/// Runs tests, each in a new runtime, and several at the same time. `on_done` hears of each as soon as it has ended, in any order.
pub fn run_tests(
    program: &Program,
    sources: &SourceMap,
    options: &TestOptions,
    on_done: &mut dyn FnMut(&TestResult),
) -> Report {
    let start = Instant::now();
    let wanted: Vec<usize> = program
        .tests
        .iter()
        .enumerate()
        .filter(|(_, test)| {
            let filter = options.filter.as_deref().unwrap_or_default();
            test.name.contains(filter)
                && (options.files.is_empty() || options.files.contains(&test.span.file))
        })
        .map(|(at, _)| at)
        .collect();
    let threads = match options.threads {
        0 => std::thread::available_parallelism().map_or(1, usize::from),
        threads => threads,
    };
    let slots: Vec<Slot> = (0..threads.min(wanted.len()))
        .map(|_| Mutex::new(None))
        .collect();
    let mut results = Vec::with_capacity(wanted.len());
    let shared = Arc::new(Shared {
        program: program.clone(),
        sources: sources.clone(),
        options: options.clone(),
        wanted,
        begun: AtomicUsize::new(0),
        slots,
    });
    let (sender, receiver) = mpsc::channel();
    for thread in 0..shared.slots.len() {
        start(shared.clone(), thread, sender.clone());
    }
    drop(sender);
    // This thread looks at the clock.
    let tick = options.time_limit.min(Duration::from_millis(100)) / 2;
    while results.len() < shared.wanted.len() {
        match receiver.recv_timeout(tick.max(Duration::from_millis(1))) {
            Ok(result) => {
                on_done(&result);
                results.push(result);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                for slot in &shared.slots {
                    if let Some((since, cancel)) = &*slot.lock().expect("nobody panics with it")
                        && since.elapsed() > options.time_limit
                    {
                        cancel.store(true, Ordering::Relaxed);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    results.sort_by_key(|result: &TestResult| {
        let span = result.span;
        (span.file.0, span.start, result.test)
    });
    Report {
        left_out: program.tests.len() - results.len(),
        results,
        time: start.elapsed(),
    }
}

/// A test that nothing is known about yet.
fn begin(program: &Program, index: usize) -> TestResult {
    let test = &program.tests[index];
    TestResult {
        test: index,
        name: test.name.clone(),
        span: test.span,
        time: Duration::ZERO,
        outcome: Outcome::Passed,
        printed: Vec::new(),
        warnings: Vec::new(),
        new_pictures: Vec::new(),
    }
}

/// What a test says if the interpreter has panicked.
fn mistake(why: &str) -> Trap {
    let message = format!("this is a mistake in the interpreter, not in the program: {why}");
    Trap::new(Code::Unsupported, message)
}

fn run_one(program: &Rc<Program>, shared: &Shared, index: usize, slot: &Slot) -> TestResult {
    let options = &shared.options;
    let (start, cancel) = (Instant::now(), Arc::new(AtomicBool::new(false)));
    let place = |running| *slot.lock().expect("nobody panics with it") = running;
    place(Some((start, cancel.clone())));
    let mut done = begin(program, index);
    let run = || {
        let mut platform = Memory::default();
        platform.folders.clone_from(&options.folders);
        platform.assets = options.assets.clone();
        let settings = Options {
            fonts: Rc::new(options.fonts),
            step_limit: options.step_limit,
            cancel,
            ..Options::default()
        };
        let mut runtime = Runtime::new(program.clone(), Box::new(platform), settings);
        let result = runtime.run_test(index);
        let screens = match &result {
            Ok(()) => Vec::new(),
            Err(_) => {
                let open: Vec<u32> = runtime.windows().collect();
                open.into_iter()
                    .map(|window| runtime.tree_of(window))
                    .collect()
            }
        };
        let platform: &mut dyn std::any::Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("it was made above");
        done.printed = std::mem::take(&mut memory.printed);
        done.new_pictures = std::mem::take(&mut memory.new_pictures);
        let pictures = std::mem::take(&mut memory.changed_pictures);
        done.warnings = runtime.warnings().to_vec();
        result.map_err(|trap| (trap, screens, pictures))
    };
    let result = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| {
        let why = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no reason given");
        Err((mistake(why), Vec::new(), Vec::new()))
    });
    place(None);
    done.time = start.elapsed();
    if let Err((mut trap, screens, pictures)) = result {
        if trap.code() == Code::Interrupted && done.time > options.time_limit {
            let message = format!(
                "the test takes longer than {} s",
                options.time_limit.as_secs_f64()
            );
            trap = trap.with_message(message);
        }
        done.fail(trap, &shared.sources, screens, pictures);
    }
    done
}

impl TestResult {
    fn fail(
        &mut self,
        trap: Trap,
        sources: &SourceMap,
        screens: Vec<String>,
        pictures: Vec<PathBuf>,
    ) {
        let span = trap.span().unwrap_or(self.span);
        let has_source = span != Span::default() && trap.span().is_some();
        self.outcome = Outcome::Failed(Box::new(Failure {
            source: match has_source {
                true => sources.slice(span).to_owned(),
                false => String::new(),
            },
            place: match span == Span::default() {
                true => String::new(),
                false => sources.locate(span),
            },
            trap,
            screens,
            pictures,
        }));
    }
}
