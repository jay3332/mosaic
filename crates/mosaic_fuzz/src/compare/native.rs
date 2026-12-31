//! Programs with an interface as native programs that run their test: views, layout, texts and pictures by the real library.
//!
//! The test of each program runs in a process of its own, as when somebody tests what they write. A program with [`Watch`](crate::make::Watch)
//! says after each step what is on the screen, and is compared with the interpreter in that too.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use mosaic_base::{FileId, SourceMap};
use mosaic_c::driver::{Compiler, Links};
use mosaic_c::whole::{self, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_ir::{FuncId, Optimize, Program};
use mosaic_paint::png;

use super::batch::{self, Batch, Unbuilt};
use super::check::{Accepted, Checker};
use super::process::{self, Folder};
use super::{Backend, Ending, Job, Outcome, report};

/// A way to build programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    /// What findings are called.
    pub name: &'static str,
    compiler: &'static str,
    optimize: Optimize,
    is_dev: bool,
    /// Finds wrong use of memory and what C leaves undefined. The core counts its blocks in every way.
    is_checked: bool,
    /// For ARM, in an emulator.
    is_arm: bool,
}

const RELEASE: Way = Way {
    name: "native",
    compiler: "clang",
    optimize: Optimize::Balanced,
    is_dev: false,
    is_checked: true,
    is_arm: false,
};

impl Way {
    /// All of them.
    pub const ALL: [Self; 7] = [
        RELEASE,
        Self {
            name: "native-dev",
            is_dev: true,
            ..RELEASE
        },
        Self {
            name: "native-gcc",
            compiler: "gcc",
            is_checked: false,
            ..RELEASE
        },
        Self {
            name: "native-speed",
            optimize: Optimize::Speed,
            is_checked: false,
            ..RELEASE
        },
        Self {
            name: "native-size",
            optimize: Optimize::Size,
            is_checked: false,
            ..RELEASE
        },
        Self {
            name: "native-memory",
            optimize: Optimize::Memory,
            is_checked: false,
            ..RELEASE
        },
        Self {
            name: "native-arm",
            is_checked: false,
            is_arm: true,
            ..RELEASE
        },
    ];

    fn options(self) -> Options {
        let arm = || Target::parse("aarch64-unknown-linux-gnu").expect("it is known");
        let target = if self.is_arm { arm() } else { Target::host() };
        let options = if self.is_dev {
            Options::develop(target)
        } else {
            Options::release(target, self.optimize)
        };
        Options {
            sanitize: self.is_checked,
            check_core: true,
            tests: true,
            ..options
        }
    }

    /// A finished library for the way: `MOSAIC_TEST_LIBRARY`, and `MOSAIC_TEST_LIBRARY_ARM` for ARM.
    fn library(self) -> Option<PathBuf> {
        let name = if self.is_arm {
            "MOSAIC_TEST_LIBRARY_ARM"
        } else {
            "MOSAIC_TEST_LIBRARY"
        };
        std::env::var_os(name).map(PathBuf::from)
    }
}

/// Runs the tests of what [`mosaic_c`] makes.
#[derive(Debug)]
pub struct Native {
    way: Way,
    compiler: Compiler,
    folder: Folder,
    /// What was compiled, and the library. It stays, and all processes share it.
    cache: PathBuf,
    library: Option<PathBuf>,
    builds: u32,
    checker: Checker,
    sources: Rc<SourceMap>,
}

/// The folder of all of Mosaic.
fn root() -> &'static Path {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.ancestors().nth(2).expect("the workspace")
}

/// How long one test may take.
const LIMIT: Duration = Duration::from_secs(60);
/// How old what was compiled can become. Every program leaves some megabytes, and only the core is used again.
const OLD: Duration = Duration::from_secs(1200);

impl Native {
    /// Builds programs in this way.
    ///
    /// # Errors
    /// If the compiler isn't there.
    pub fn new(way: Way) -> Result<Self, String> {
        let target = way.options().target;
        let compiler = Compiler::at(vec![way.compiler.to_owned()], target)
            .ok_or_else(|| format!("there is no {} for {target}", way.compiler))?;
        let target_folder = std::env::var_os("CARGO_TARGET_DIR")
            .map_or_else(|| root().join("target"), PathBuf::from);
        Ok(Self {
            way,
            compiler,
            folder: Folder::new(&way.name.replace('-', "_"))?,
            cache: target_folder.join("fuzz"),
            library: way.library(),
            builds: 0,
            checker: Checker::default(),
            sources: Rc::default(),
        })
    }

    /// Takes away what was compiled long ago, now and then.
    fn clean(&mut self) {
        self.builds += 1;
        if !self.builds.is_multiple_of(20) {
            return;
        }
        let now = SystemTime::now();
        for file in std::fs::read_dir(&self.cache)
            .into_iter()
            .flatten()
            .flatten()
        {
            let is_library = file
                .path()
                .extension()
                .is_some_and(|e| e == "a" || e == "lock");
            // What is used has a new time.
            let time = file.metadata().and_then(|m| m.modified()).ok();
            let age = time.and_then(|time| now.duration_since(time).ok());
            if !is_library && age.is_some_and(|age| age > OLD) {
                _ = std::fs::remove_file(file.path());
            }
        }
    }
}

/// Runs one test of the program that was built in `place`, in a folder of its own, which gets its pictures.
fn run_test(place: &Path, is_arm: bool, test: usize) -> Result<Outcome, String> {
    let folder = place.join(format!("test{test}"));
    let pictures = folder.join("app");
    std::fs::create_dir_all(&pictures).map_err(|e| e.to_string())?;
    let program = place.join("program");
    let mut command = if is_arm {
        let mut command = Command::new("qemu-aarch64");
        command.args(["-L", "/usr/aarch64-linux-gnu"]).arg(program);
        command
    } else {
        Command::new(program)
    };
    command
        .args(["--run", &test.to_string()])
        .current_dir(&folder)
        .env(
            "ASAN_OPTIONS",
            "allocator_may_return_null=1:max_allocation_size_mb=256",
        )
        .env("UBSAN_OPTIONS", "print_stacktrace=1");
    let ran = process::run(&mut command, LIMIT)?;
    let mut outcome = outcome(&ran);
    for name in ["first", "last"] {
        let picture = std::fs::read(pictures.join(format!("{name}.png")));
        let picture = picture.ok().and_then(|file| png::decode(&file).ok());
        // Before what the test says about the screen, as the interpreter has it.
        (outcome.trees).extend(picture.map(|picture| super::all_pixels(name, &picture)));
    }
    _ = std::fs::remove_dir_all(&folder);
    Ok(outcome)
}

/// What a process did that has run one test.
fn outcome(ran: &process::Ran) -> Outcome {
    let printed = String::from_utf8_lossy(&ran.output);
    // Lines in one text look like several texts.
    let mut lines: Vec<String> = printed.split('\n').map(str::to_owned).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Outcome {
        lines,
        trees: Vec::new(),
        end: ending(ran),
    }
}

fn ending(ran: &process::Ran) -> Ending {
    let Some(status) = ran.status else {
        return Ending::TooLong;
    };
    // A picture that nothing shows is still a value. Only native programs say already then that nothing can show it.
    // And in development, a list can have the same key twice, which is told but wrong only for whoever wrote it.
    let is_wrong = |line: &&str| {
        !["image.broken: ", "view.duplicate_key: "]
            .iter()
            .any(|told| line.starts_with(told))
    };
    let errors: Vec<&str> = ran.errors.lines().filter(is_wrong).collect();
    let broken = |why: &str| {
        let first: Vec<&str> = errors.iter().take(40).copied().collect();
        Ending::Broken(format!("{why}\n{}", first.join("\n")))
    };
    // What a checker of memory says is the first that counts.
    let told = |word: &str| errors.iter().find_map(|line| line.split_once(word));
    let stop = errors
        .iter()
        .find_map(|line| line.strip_prefix("stopped: "));
    let wrong = told("runtime error: ").or_else(|| told("Sanitizer: "));
    // A value that could stop the program was tried before. What it held then stays until the end, as the README of the runtime says.
    let is_known = |what: &str| stop.is_some() && what.starts_with("detected memory leaks");
    if let Some((_, what)) = wrong.filter(|(_, what)| !is_known(what)) {
        // Without addresses, so that all of one kind are together.
        let what = what.split(" 0x").next().unwrap_or(what);
        return broken(what.split(" on ").next().unwrap_or(what));
    }
    match stop.and_then(|stop| stop.split_once(':')) {
        Some((code, _)) => Ending::Stop(code.to_owned()),
        None if status.success() && errors.is_empty() => Ending::Fine,
        None if status.success() => broken(errors[0]),
        None => broken(&format!("the process ends with {status}")),
    }
}

impl Batch for Native {
    fn takes(&self, job: &Job) -> bool {
        job.source.lines().any(|line| line.starts_with("test "))
    }

    fn main(&self, program: &Program, file: FileId, _: &Job) -> Option<FuncId> {
        let test = program.tests.iter().find(|test| test.span.file == file)?;
        Some(test.func)
    }

    fn prepare(&mut self, accepted: &Accepted) {
        self.sources = Rc::clone(&accepted.sources);
    }

    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt> {
        self.clean();
        let mut program = Program::clone(program);
        program.tests.retain(|test| mains.contains(&test.func));
        (program.tests).sort_by_key(|test| mains.iter().position(|main| *main == test.func));
        let options = self.way.options();
        let output = whole::translate(program, &self.sources, &options, None)
            .map_err(|error| format!("it can't be translated: {error}"))?;
        let whole = Whole {
            options: &options,
            component: None,
            fronts: &[],
            library: match &self.library {
                Some(file) => Library::File(file),
                None => Library::Source(root()),
            },
            extra: &[],
            link: &[],
            links: &Links::NONE,
            cache: &self.cache,
            program: &self.folder.path().join("program"),
        };
        if std::env::var_os("MOSAIC_KEEP").is_some() {
            for file in &output.files {
                self.folder.write(&file.name, &file.text)?;
            }
        }
        let built = whole::link_with(&output, &whole, &self.compiler);
        built.map(drop).map_err(|error| error.to_string().into())
    }

    /// Runs several at the same time, each in a process, and writes what they did one after the other.
    fn start(&mut self, from: usize, count: usize) -> Result<process::Ran, String> {
        let next = AtomicUsize::new(from);
        let done = Mutex::new(vec![String::new(); count - from]);
        let (place, is_arm) = (self.folder.path(), self.way.is_arm);
        std::thread::scope(|scope| {
            for _ in 0..2.min(count - from) {
                scope.spawn(|| {
                    loop {
                        let test = next.fetch_add(1, Ordering::Relaxed);
                        if test >= count {
                            break;
                        }
                        let outcome = run_test(place, is_arm, test).unwrap_or_else(batch::broken);
                        let text = format!("=== {test}\n{}", report::written(&outcome));
                        done.lock().expect("nobody panics with it")[test - from] = text;
                    }
                });
            }
        });
        Ok(process::Ran {
            output: done
                .into_inner()
                .expect("nobody panics with it")
                .concat()
                .into(),
            errors: String::new(),
            status: Some(std::process::ExitStatus::default()),
        })
    }
}

impl Backend for Native {
    fn name(&self) -> &str {
        self.way.name
    }

    fn run(&mut self, job: &Job) -> Outcome {
        batch::alone(self, |this| &mut this.checker, job)
    }

    fn wants_checked(&self) -> bool {
        true
    }

    fn run_checked(&mut self, calls: &[(&Job, &Accepted)]) -> Vec<Option<Outcome>> {
        // The generator improves the program itself, as for people.
        batch::run(self, None, calls)
    }
}
