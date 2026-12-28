//! Programs without an interface in C, built with the system's compilers.

use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use mosaic_base::{IndexVec, SourceMap, Symbol};
use mosaic_c::driver::{Build, Compiler, Links};
use mosaic_c::{File, Options, Target};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Optimize, Program, Ty, TypeTable};

use super::batch::{self, Batch, Unbuilt};
use super::check::{Accepted, Checker};
use super::levels::Level;
use super::process::{self, Folder};
use super::{Backend, Ending, Job, Outcome};

/// A way to build programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A release by clang that finds wrong use of memory and what C leaves undefined.
    Checked,
    /// A release by GCC.
    Release,
    /// What clang makes for people who write the program.
    Dev,
    /// A release by clang that does everything as a work in the background, on another thread.
    Apart,
}

impl Way {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Checked, Self::Release, Self::Dev, Self::Apart];

    /// What findings are called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Checked => "c",
            Self::Release => "c-gcc",
            Self::Dev => "c-dev",
            Self::Apart => "c-apart",
        }
    }

    fn options(self, mains: &[FuncId]) -> Options {
        let target = Target::host();
        let mut options = match self {
            Self::Dev => Options::develop(target),
            Self::Checked | Self::Release | Self::Apart => {
                Options::release(target, Optimize::Balanced)
            }
        };
        options.sanitize = self == Self::Checked;
        options.check_core = true;
        options.show_results = true;
        options.cut_all = self == Self::Apart;
        options.exports = mains.to_vec();
        options
    }
}

/// Runs what [`mosaic_c`] makes.
#[derive(Debug)]
pub struct C {
    way: Way,
    compiler: Compiler,
    folder: Folder,
    builds: u32,
    /// How many functions the program runs that was built.
    count: usize,
    checker: Checker,
}

impl C {
    /// Builds programs in this way.
    ///
    /// # Errors
    /// If the compiler isn't there.
    pub fn new(way: Way) -> Result<Self, String> {
        let command = if way == Way::Release { "gcc" } else { "clang" };
        let mut words = vec![command.to_owned()];
        if way == Way::Apart {
            // Several threads do every loop that can be cut, however short it is.
            words.push("-DMOS_CUT_ALL".to_owned());
        }
        let compiler =
            Compiler::at(words, Target::host()).ok_or_else(|| format!("there is no {command}"))?;
        let folder = Folder::new(&way.name().replace('-', "_"))?;
        for (name, text) in SCENE {
            folder.write(name, text)?;
        }
        Ok(Self {
            way,
            compiler,
            folder,
            builds: 0,
            count: 0,
            checker: Checker::default(),
        })
    }
}

/// How old what was compiled can become. Every program leaves some megabytes, and only the core is
/// used again.
const OLD: Duration = Duration::from_secs(600);

impl C {
    /// Takes away what was compiled long ago, now and then.
    fn clean(&mut self) {
        self.builds += 1;
        if !self.builds.is_multiple_of(20) {
            return;
        }
        let cache = std::fs::read_dir(self.folder.path().join("cache"));
        for file in cache.into_iter().flatten().flatten() {
            // What is used has a new time.
            let time = file.metadata().and_then(|m| m.modified()).ok();
            let age = time.and_then(|time| time.elapsed().ok());
            if age.is_some_and(|age| age > OLD) {
                _ = std::fs::remove_file(file.path());
            }
        }
    }
}

/// Runs the functions, and says what each does and which blocks nobody freed. The generator's own
/// tests use it too.
const RUNNER: &str = include_str!("../../../mosaic_c/tests/common/runner.c");

/// What a program needs of the other part of the runtime.
const ENGLISH: &str = include_str!("english.c");

/// A scene for the core, which has no shell here.
const SCENE: [(&str, &str); 4] = [
    (
        "fake_scene.c",
        include_str!("../../../mosaic_c/runtime/tests/fake_scene.c"),
    ),
    (
        "fake_scene.h",
        include_str!("../../../mosaic_c/runtime/tests/fake_scene.h"),
    ),
    (
        "fake_work.c",
        include_str!("../../../mosaic_c/runtime/tests/fake_work.c"),
    ),
    (
        "names.h",
        include_str!("../../../mosaic_c/runtime/tests/names.h"),
    ),
];

/// A program in which each of these functions runs in the background, in a new function that waits for it.
fn in_works(program: &Program, mains: &[FuncId]) -> (Program, Vec<FuncId>) {
    let mut program = program.clone();
    let task = program.types.intern(Ty::Task(TypeTable::VOID));
    let mains = (mains.iter())
        .map(|main| {
            let of = program.funcs[*main].clone();
            let work = Expr::new(ExprKind::Background(*main, Vec::new()), task, of.span);
            let body = Expr::new(ExprKind::Await(Box::new(work)), TypeTable::VOID, of.span);
            program.funcs.push(Func {
                name: Symbol::new(&format!("{}_apart", of.name)),
                locals: IndexVec::default(),
                is_async: true,
                is_pure: false,
                body: FuncBody::Expr(body),
                ..of
            })
        })
        .collect();
    (program, mains)
}

impl Batch for C {
    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt> {
        self.clean();
        self.count = mains.len();
        let mut apart = None;
        let (program, mains) = if self.way == Way::Apart {
            let (program, mains) = apart.insert(in_works(program, mains));
            (&*program, &mains[..])
        } else {
            (&**program, mains)
        };
        let options = self.way.options(mains);
        let output = mosaic_c::generate(program, &SourceMap::default(), &options);
        // Services, tasks and the like belong to a component, which the generator of views makes.
        let (later, others): (Vec<_>, Vec<_>) = (output.problems.iter())
            .partition(|problem| problem.text.contains("needs a component"));
        if let Some(problem) = others.first() {
            return Err(format!("it can't be translated: {}", problem.text).into());
        }
        if !later.is_empty() {
            return Err(Unbuilt::NotYet(later.iter().map(|p| p.span.file).collect()));
        }
        // The core without a shell: time goes on when all wait.
        let fake = self.folder.path().join(SCENE[0].0).display().to_string();
        let checked = if options.sanitize {
            "#define CHECKED\n"
        } else {
            ""
        };
        let runner = File {
            name: "runner.c".into(),
            text: format!("{checked}#define FAKE_SCENE {fake:?}\n{RUNNER}{ENGLISH}"),
        };
        let build = Build {
            options: &options,
            output: &output,
            extra: &[runner],
            link: &["-lm".to_owned()],
            links: &Links::NONE,
            cache: &self.folder.path().join("cache"),
            program: &self.folder.path().join("program"),
        };
        let built = build.run_with(&self.compiler);
        built.map(drop).map_err(|error| error.to_string().into())
    }

    fn start(&mut self, from: usize, _: usize) -> Result<process::Ran, String> {
        let mut program = Command::new(self.folder.path().join("program"));
        program
            .args([from.to_string(), self.count.to_string()])
            // Leaks are counted by the program itself: after a stop, nothing is freed.
            .env(
                "ASAN_OPTIONS",
                "detect_leaks=0:allocator_may_return_null=1:max_allocation_size_mb=256",
            )
            .env("UBSAN_OPTIONS", "print_stacktrace=1");
        process::run(&mut program, Duration::from_secs(120))
    }

    fn read<'t>(&self, text: &'t [u8]) -> (Option<Outcome>, &'t [u8]) {
        read(text)
    }
}

/// The rest of a line, and what follows it.
fn line(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text.iter().position(|b| *b == b'\n').unwrap_or(text.len());
    (&text[..end], text.get(end + 1..).unwrap_or_default())
}

/// Reads `> 3` and a text of that many bytes for each that was printed, and then `= 2` with a
/// value, maybe followed by `leak 1`, or `! int.overflow 12 …`.
fn read(mut text: &[u8]) -> (Option<Outcome>, &[u8]) {
    let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let mut lines = Vec::new();
    loop {
        let (first, rest) = line(text);
        let long = || {
            let length: usize = word(first.get(2..)?).parse().ok()?;
            Some((rest.get(..length)?, rest.get(length + 1..)?))
        };
        let (end, rest) = match first.first() {
            Some(b'>') => {
                let Some((printed, rest)) = long() else {
                    return (None, text);
                };
                lines.push(word(printed));
                text = rest;
                continue;
            }
            Some(b'=') => {
                let Some((_, rest)) = long() else {
                    return (None, text);
                };
                match rest.strip_prefix(b"leak ") {
                    Some(count) => {
                        let (count, rest) = line(count);
                        let why = format!("{} blocks aren't freed", word(count));
                        (Ending::Broken(why), rest)
                    }
                    None => (Ending::Fine, rest),
                }
            }
            Some(b'!') => {
                let code = word(first);
                let code = code.split(' ').nth(1).unwrap_or_default();
                (Ending::Stop(code.to_owned()), rest)
            }
            _ => return (None, text),
        };
        let outcome = Outcome {
            lines,
            trees: Vec::new(),
            end,
        };
        return (Some(outcome), rest);
    }
}

impl Backend for C {
    fn name(&self) -> &str {
        self.way.name()
    }

    fn run(&mut self, job: &Job) -> Outcome {
        batch::alone(self, |this| &mut this.checker, job)
    }

    fn wants_checked(&self) -> bool {
        true
    }

    fn run_checked(&mut self, calls: &[(&Job, &Accepted)]) -> Vec<Option<Outcome>> {
        let level = if self.way == Way::Dev {
            None
        } else {
            Some(Level::Balanced)
        };
        batch::run(self, level, calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_read() {
        let text = b"> 3\na\nb\n= 0\n\n=== 1\n! int.overflow 3 too large\n";
        let (outcome, rest) = read(text);
        let fine = Outcome {
            lines: vec!["a\nb".into()],
            trees: Vec::new(),
            end: Ending::Fine,
        };
        assert_eq!(outcome, Some(fine));
        assert!(rest.starts_with(b"=== 1\n"));
        let (outcome, rest) = read(&rest[6..]);
        let end = outcome.map(|o| o.end);
        assert_eq!(end, Some(Ending::Stop("int.overflow".into())));
        assert!(rest.is_empty());
        let (outcome, _) = read(b"= 2\nab\nleak 4\n");
        let end = outcome.map(|o| o.end);
        assert_eq!(end, Some(Ending::Broken("4 blocks aren't freed".into())));
        // The process broke in the middle.
        assert_eq!(read(b"> 5\nab").0, None);
    }
}
