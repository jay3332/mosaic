//! Runs functions as C, for all tests of the generator.
#![allow(dead_code, reason = "each test uses another part")]

pub mod foreign;
pub mod interp;
pub mod parts;
pub mod show;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use mosaic_base::SourceMap;
use mosaic_c::driver::{Build, Compiler, Links};
use mosaic_c::{File, Options, Target};
use mosaic_ir::{FuncId, Optimize, Program};

/// How a function ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum End {
    /// With this value.
    Value(String),
    /// With a stop: its code, line and message.
    Stop {
        code: String,
        line: u32,
        message: String,
    },
    /// The program broke.
    Broken(String),
}

/// What a function did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    pub printed: Vec<String>,
    pub end: End,
}

impl Ran {
    /// Without what implementations may say differently: the line of a stop, and its message unless the program wrote it.
    pub fn comparable(self) -> Self {
        match self.end {
            End::Stop { code, message, .. } => {
                let message = if code == "program.panic" {
                    message
                } else {
                    String::new()
                };
                Self {
                    end: End::Stop {
                        code,
                        line: 0,
                        message,
                    },
                    ..self
                }
            }
            _ => self,
        }
    }
}

/// A compiler with flags.
#[derive(Clone, Debug)]
pub struct Way {
    pub name: &'static str,
    pub command: &'static str,
    pub optimize: Optimize,
    pub sanitize: bool,
    pub develop: bool,
}

/// All ways that the tests go.
pub const WAYS: &[Way] = &[
    Way {
        name: "clang checked",
        command: "clang",
        optimize: Optimize::Balanced,
        sanitize: true,
        develop: false,
    },
    Way {
        name: "gcc checked",
        command: "gcc",
        optimize: Optimize::Balanced,
        sanitize: true,
        develop: false,
    },
    Way {
        name: "clang -O2",
        command: "clang",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: false,
    },
    Way {
        name: "gcc -O2",
        command: "gcc",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: false,
    },
    Way {
        name: "clang -Oz",
        command: "clang",
        optimize: Optimize::Size,
        sanitize: false,
        develop: false,
    },
    Way {
        name: "gcc -Oz",
        command: "gcc",
        optimize: Optimize::Size,
        sanitize: false,
        develop: false,
    },
    Way {
        name: "clang develop",
        command: "clang",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: true,
    },
    // What compilers get that have neither overflow builtins nor vectors, such as that of MSVC.
    Way {
        name: "clang without builtins",
        command: "clang -DMOS_NO_BUILTINS",
        optimize: Optimize::Balanced,
        sanitize: true,
        develop: false,
    },
    // Lanes are different there. The programs run in an emulator.
    Way {
        name: "gcc for arm64",
        command: "aarch64-linux-gnu-gcc",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: false,
    },
];

/// With the sanitizer that finds races. It needs more memory than some computers give a program.
pub const RACES: Way = Way {
    name: "clang with threads checked",
    command: "clang -fsanitize=thread -DCHECKED",
    optimize: Optimize::Balanced,
    sanitize: false,
    develop: false,
};

/// Loops of works are cut wherever they can be, however short they are.
pub const PIECES: [Way; 2] = [
    Way {
        name: "gcc with everything in pieces",
        command: "gcc -DMOS_CUT_ALL",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: false,
    },
    Way {
        name: "clang with everything in pieces and threads checked",
        command: "clang -fsanitize=thread -DCHECKED -DMOS_CUT_ALL",
        optimize: Optimize::Balanced,
        sanitize: false,
        develop: false,
    },
];

impl Way {
    fn is_for_arm(&self) -> bool {
        self.command.starts_with("aarch64")
    }

    fn target(&self) -> Target {
        if self.is_for_arm() {
            Target::parse("aarch64-linux-gnu").expect("a target")
        } else {
            Target::host()
        }
    }

    /// Whether this computer has the emulator, and the compiler for it.
    fn is_there(&self) -> bool {
        let has = |command: &str| Command::new(command).arg("--version").output().is_ok();
        !self.is_for_arm() || has(self.command) && has(EMULATOR)
    }
}

const EMULATOR: &str = "qemu-aarch64";

/// The ways that `MOSAIC_WAYS` names, such as `clang checked,gcc -O2`, or `count` of all.
pub fn ways(count: usize) -> Vec<Way> {
    let names = std::env::var("MOSAIC_WAYS").ok();
    let all = WAYS.iter().enumerate().filter(|(i, way)| match &names {
        Some(names) => names.split(',').any(|name| name == way.name),
        None => *i < count,
    });
    all.map(|(_, way)| way)
        .filter(|way| way.is_there())
        .cloned()
        .collect()
}

/// A number from the environment, for longer runs.
pub fn setting(name: &str, otherwise: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(otherwise)
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mosaic_c")
}

/// Takes away what was compiled long ago, now and then: every random program leaves some megabytes.
fn clean_cache(cache: &Path) {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    if !RUNS.fetch_add(1, Ordering::Relaxed).is_multiple_of(40) {
        return;
    }
    for entry in std::fs::read_dir(cache).into_iter().flatten().flatten() {
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|time| time.elapsed().ok());
        // What is used has a new time, and a program that another test builds now isn't old.
        if age.is_some_and(|age| age > Duration::from_secs(20 * 60)) {
            let path = entry.path();
            _ = if path.extension().is_some_and(|e| e == "rust") {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };
        }
    }
}

/// The C files of functions without parameters.
pub fn generate(
    program: &Program,
    sources: &SourceMap,
    funcs: &[FuncId],
    way: &Way,
) -> (Options, mosaic_c::Output) {
    let target = way.target();
    let mut options = if way.develop {
        Options::develop(target)
    } else {
        Options::release(target, way.optimize)
    };
    options.sanitize = way.sanitize;
    options.check_core = true;
    options.show_results = true;
    options.cut_all = way.command.contains("MOS_CUT_ALL");
    options.exports = funcs.to_vec();
    let output = mosaic_c::generate(program, sources, &options);
    (options, output)
}

/// Runs functions without parameters. `Err` says why there is no program.
pub fn run(
    program: &Program,
    sources: &SourceMap,
    funcs: &[FuncId],
    way: &Way,
) -> Result<Vec<Ran>, String> {
    run_until(program, sources, funcs, way, &[f64::INFINITY]).map(|mut all| all.remove(0))
}

/// Runs them once for each of these times in ms, when they are cancelled if they are async and still wait.
pub fn run_until(
    program: &Program,
    sources: &SourceMap,
    funcs: &[FuncId],
    way: &Way,
    times: &[f64],
) -> Result<Vec<Vec<Ran>>, String> {
    run_with(program, sources, funcs, way, times, &[], &[])
}

/// The library with the functions that write texts in languages, which is in Rust. Made once by each test program.
fn languages() -> Result<&'static [String], String> {
    static LINK: OnceLock<Result<Vec<String>, String>> = OnceLock::new();
    let make = || {
        let target = folder().join("languages");
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["rustc", "-p", "mosaic_rt", "--lib"])
            .args(["--crate-type", "staticlib"])
            .args(["--no-default-features", "--features", "locale"])
            .arg("--target-dir")
            .arg(&target);
        let done = cargo.output().map_err(|error| error.to_string())?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned());
        }
        let library = target.join("debug").join("libmosaic_rt.a");
        let system = ["-lpthread", "-ldl"].map(str::to_owned);
        Ok([library.display().to_string()]
            .into_iter()
            .chain(system)
            .collect())
    };
    LINK.get_or_init(make).as_deref().map_err(Clone::clone)
}

/// Whether a program calls one of these functions: `mosaic.h` has them all behind one comment.
fn has_languages(output: &mosaic_c::Output) -> bool {
    static NAMES: OnceLock<Vec<&str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let header = include_str!("../../runtime/include/mosaic.h");
        let from = header
            .split_once("// Texts in the language")
            .map_or("", |(_, rest)| rest);
        let lines = from.lines().skip(1).take_while(|line| !line.is_empty());
        lines
            .filter(|line| !line.starts_with("//"))
            .filter_map(|line| line.split_once('(')?.0.rsplit(' ').next())
            .collect()
    });
    assert!(names.len() > 20, "{names:?}");
    let has = |text: &str| names.iter().any(|name| text.contains(&format!("{name}(")));
    output.files.iter().any(|file| has(&file.text))
}

/// The same with other C files, and folders with headers.
pub fn run_with(
    program: &Program,
    sources: &SourceMap,
    funcs: &[FuncId],
    way: &Way,
    times: &[f64],
    more: &[File],
    include: &[PathBuf],
) -> Result<Vec<Vec<Ran>>, String> {
    let (options, output) = generate(program, sources, funcs, way);
    if let Some(problem) = output.problems.first() {
        return Err(format!(
            "{} problems, the first: {} at {:?}",
            output.problems.len(),
            problem.text,
            problem.span
        ));
    }
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/tests/fake_scene.c");
    let checked = if way.sanitize {
        "#define CHECKED\n"
    } else {
        ""
    };
    let text = format!(
        "{checked}#define FAKE_SCENE {:?}\n{}",
        fake.display().to_string(),
        include_str!("runner.c")
    );
    let mut extra = vec![File {
        name: "runner.c".into(),
        text,
    }];
    extra.extend_from_slice(more);
    let compiler = Compiler::at(
        way.command.split(' ').map(str::to_owned).collect(),
        options.target,
    )
    .ok_or("no such compiler")?;
    let name =
        format!("{}_{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], "");
    let path = folder().join("programs").join(name);
    let cache = folder().join("cache");
    clean_cache(&cache);
    let mut link = Vec::new();
    if has_languages(&output) {
        link.extend_from_slice(languages()?);
    }
    link.push("-lm".to_owned());
    if way.is_for_arm() {
        link.push("-static".into());
    }
    let build = Build {
        options: &options,
        output: &output,
        extra: &extra,
        link: &link,
        links: &Links {
            include: include.to_vec(),
            ..Links::default()
        },
        cache: &cache,
        program: &path,
    };
    build
        .run_with(&compiler)
        .map_err(|error| keep(&output, &error.to_string()))?;
    let ran: Vec<Vec<Ran>> = times
        .iter()
        .map(|time| run_program(way, &path, funcs.len(), *time))
        .collect();
    if std::env::var_os("MOSAIC_KEEP").is_some()
        || ran
            .iter()
            .flatten()
            .any(|r| matches!(r.end, End::Broken(_)))
    {
        keep(&output, "");
    }
    _ = std::fs::remove_file(&path);
    Ok(ran)
}

/// Where a test keeps what it failed with.
fn failed() -> PathBuf {
    let to = folder()
        .join("failed")
        .join(std::thread::current().name().unwrap_or("test"));
    _ = std::fs::create_dir_all(&to);
    to
}

/// Keeps the C files of a failure, and says where.
fn keep(output: &mosaic_c::Output, message: &str) -> String {
    let to = failed();
    for file in &output.files {
        _ = std::fs::write(to.join(&file.name), &file.text);
    }
    let short: String = message.lines().take(40).collect::<Vec<_>>().join("\n");
    format!("{short}\nThe files are in {}", to.display())
}

/// Keeps the program of a failure too.
pub fn keep_source(source: &str) -> String {
    let to = failed().join("program.mos");
    _ = std::fs::write(&to, source);
    to.display().to_string()
}

/// Where two begin to be different.
pub fn difference(ran: &Ran, right: &Ran) -> String {
    let line = ran
        .printed
        .iter()
        .zip(&right.printed)
        .position(|(a, b)| a != b)
        .unwrap_or(ran.printed.len().min(right.printed.len()));
    match (ran.printed.get(line), right.printed.get(line)) {
        (None, None) => format!("gives {:?}\nnot   {:?}", ran.end, right.end),
        (a, b) => format!(
            "line {line} is {a:?}\nnot       {b:?}\nends with {:?} and {:?}",
            ran.end, right.end
        ),
    }
}

/// Starts a program that was just written. A process that another thread starts at that moment has the file open for writing too, until it becomes
/// another program, and until then the system refuses to run it.
pub fn when_nobody_writes_it<T>(run: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut run = run;
    for _ in 0..200 {
        match run() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            done => return done,
        }
    }
    run()
}

fn run_program(way: &Way, path: &Path, count: usize, cancel_at: f64) -> Vec<Ran> {
    let mut all = Vec::new();
    while all.len() < count {
        let mut command = Command::new(path);
        if way.is_for_arm() {
            command = Command::new(EMULATOR);
            command.arg(path);
        }
        command
            .args([
                all.len().to_string(),
                count.to_string(),
                cancel_at.to_string(),
            ])
            // Leaks are counted by the program itself: after a stop, nothing is freed.
            .env(
                "ASAN_OPTIONS",
                "detect_leaks=0:allocator_may_return_null=1:max_allocation_size_mb=256",
            )
            .env("UBSAN_OPTIONS", "print_stacktrace=1")
            .env("TSAN_OPTIONS", "allocator_may_return_null=1");
        let done = when_nobody_writes_it(|| command.output()).expect("the program runs");
        let mut text = done.stdout.as_slice();
        let start = all.len();
        while let Some(rest) = text.strip_prefix(b"=== ") {
            text = after_line(rest).1;
            let (ran, rest) = read(text);
            text = rest;
            match ran {
                Some(ran) => all.push(ran),
                None => {
                    let errors = String::from_utf8_lossy(&done.stderr);
                    let errors: String = errors.lines().take(30).collect::<Vec<_>>().join("\n");
                    all.push(Ran {
                        printed: Vec::new(),
                        end: End::Broken(format!("{}\n{errors}", done.status)),
                    });
                    break;
                }
            }
        }
        assert!(
            all.len() > start,
            "the program says nothing: {} {}",
            done.status,
            String::from_utf8_lossy(&done.stderr)
        );
    }
    all
}

fn after_line(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text.iter().position(|b| *b == b'\n').unwrap_or(text.len());
    (&text[..end], text.get(end + 1..).unwrap_or(&[]))
}

/// Reads what one function did.
fn read(mut text: &[u8]) -> (Option<Ran>, &[u8]) {
    let mut printed = Vec::new();
    loop {
        let (line, rest) = after_line(text);
        let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        // A text with its length in the line before.
        let long = |line: &[u8]| {
            let length: usize = word(&line[2..]).parse().unwrap_or(0);
            (
                word(&rest[..length.min(rest.len())]),
                rest.get(length + 1..).unwrap_or(&[]),
            )
        };
        match line.first() {
            Some(b'>') => {
                let (value, after) = long(line);
                printed.push(value);
                text = after;
            }
            Some(b'=') if line.starts_with(b"= ") => {
                let (value, after) = long(line);
                if let Some(rest) = after.strip_prefix(b"leak ") {
                    let (count, after) = after_line(rest);
                    return (
                        Some(Ran {
                            printed,
                            end: End::Broken(format!(
                                "{} blocks were not freed, the value is {value}",
                                word(count)
                            )),
                        }),
                        after,
                    );
                }
                return (
                    Some(Ran {
                        printed,
                        end: End::Value(value),
                    }),
                    after,
                );
            }
            Some(b'!') => {
                let line = word(line);
                let mut parts = line[2..].splitn(3, ' ').map(str::to_owned);
                let (code, at, message) = (parts.next(), parts.next(), parts.next());
                let line = at.and_then(|at| at.parse().ok()).unwrap_or(0);
                return (
                    Some(Ran {
                        printed,
                        end: End::Stop {
                            code: code.unwrap_or_default(),
                            line,
                            message: message.unwrap_or_default(),
                        },
                    }),
                    rest,
                );
            }
            _ => return (None, text),
        }
    }
}
