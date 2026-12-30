//! The command `mosaic-fuzz`.

#[cfg(feature = "interp")]
mod facts;
#[cfg(feature = "prove")]
mod fits;
#[cfg(feature = "prove")]
mod givens;
#[cfg(feature = "syntax")]
mod grammar;
mod hunt;
mod run;
mod single;
#[cfg(feature = "check")]
mod unfinished;
#[cfg(feature = "check")]
mod variants;

use std::process::ExitCode;

use crate::caught;
#[cfg(feature = "c")]
use crate::compare::c::{C, Way};
#[cfg(feature = "js")]
use crate::compare::js::JavaScript;
#[cfg(all(feature = "c", feature = "interp"))]
use crate::compare::native::{self, Native};
use crate::compare::outside::Outside;
#[cfg(feature = "js")]
use crate::compare::page::Page;
use crate::compare::parts::Parts;
use crate::facts::Ways;
use crate::make::{self, Case, Features, Settings};

const HELP: &str = "\
mosaic-fuzz show <kind> <seed>      writes one program and what it does
mosaic-fuzz run <kind>              writes many programs and compares the parts
mosaic-fuzz hunt <kind>             does what run does in many processes, for hours
mosaic-fuzz shrink <kind> <seed>    makes a program small for which something is wrong
mosaic-fuzz rules [code]            tries all programs with one mistake, each alone
mosaic-fuzz try <file> [function]   shows what all parts say about a file
mosaic-fuzz corpus [folder]         runs the programs that once showed a mistake
mosaic-fuzz fits <path> [name]      asks the prover whether components fit, and shows how long each answer takes
mosaic-fuzz reduce <file> <command> makes a file small while the command, which gets a path, ends with 0

Kinds: pure      a function that uses all of the language without interfaces
       nested    the same with optionals of optionals, such as int??, which no other kind has
       ui        components, with a script of what is done with them
       mistakes  both, with one mistake
       changed   both, in two forms that mean the same
       grammar   texts from the productions, and programs with damage
       facts     values that must fit refinement types, after something may have changed them
       givens    components with a value that a spec knows and with the same constant, for the prover
       unfinished [path ...]  programs that somebody has written, with something that is missing, as while they are
                 written: the checker, the formatter, the fixes and the server for editors must answer, and soon. Without
                 paths, it takes those of the repository around the current folder. Parts: together format check editor

  --write folder         run also writes each program to a file there, with its seed as the name. For grammar, answers.txt says
                         which are right, for spec/check_grammar.py. Not for mistakes and changed

  --from N --count N     the seeds
  --size N --depth N     how large programs are
  --mixing N --stops N   how many of 100 programs have a feature, or stop
  --only a,b --without c the features, or for facts the ways to change something
  --parts a,b            what they are compared with, instead of the first five: syntax check interp opt window;
                         opt-dev, opt-speed, opt-size, window-opt-size and so on for one level of the optimizer;
                         js js-dev js-apart and c c-gcc c-dev c-apart, if they are built in, for programs without an interface;
                         page page-dev, built in with js, for programs with one, and page-chromium with Playwright;
                         native native-dev native-gcc native-speed native-size native-memory native-arm, built in with c, for all, with the
                         real windows, texts and pictures. Give interp too: what is on the screen is compared with it
  --backend name=command  also runs programs with a command: it gets the path of a file, runs the test in it, and writes
                         what it does as the README says. Can be given more than once
  --shrink               makes the first program of each kind of finding small
  --kind text            shows or shrinks only what has this in its kind
  --all                  shows more of each finding
  --steps N              how hard fits tries: 2000000 without it
  --save folder          writes programs that were made small as files for the corpus

  --jobs N               how many processes hunt has at a time, instead of one for each core
  --chunk N              how many programs each of them gets, instead of 500
  --within N             how many seconds the check of an unfinished program may take, instead of 5
  --memory N             how many gigabytes each may ask for, where the system can limit that. Not for the part c, whose
                         checks need much room for addresses
";

/// What the command line says.
#[derive(Clone)]
struct Options {
    words: Vec<String>,
    from: u64,
    count: u64,
    set: Settings,
    ways: Ways,
    parts: Vec<String>,
    backends: Vec<(String, Vec<String>)>,
    all: bool,
    steps: Option<u64>,
    shrink: bool,
    kind: String,
    write: Option<String>,
    save: Option<String>,
    jobs: usize,
    chunk: u64,
    memory: Option<u64>,
    within: u64,
    /// The options that the processes of `hunt` get as they are.
    passed: Vec<String>,
}

impl Options {
    /// Writes a program to the folder of `--write`, if there is one.
    fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let Some(folder) = &self.write else {
            return Ok(());
        };
        let place = std::path::Path::new(folder).join(name);
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&place, text))
            .map_err(|error| format!("{} can't be written: {error}", place.display()))
    }

    /// What programs are compared with. Generators and their compilers only join if they are asked
    /// for by their names, because they take much longer than all others.
    fn parts(&self) -> Result<Parts, String> {
        #[cfg_attr(
            not(any(feature = "js", feature = "c")),
            allow(unused_mut, reason = "this build has no generators")
        )]
        let mut parts = Parts::new(self.parts.clone());
        #[cfg(feature = "js")]
        if self.parts.iter().any(|p| p == JavaScript::APART) {
            parts = parts.with(JavaScript::apart()?);
        }
        #[cfg(feature = "js")]
        if self.parts.iter().any(|p| p == Page::CHROMIUM) {
            parts = parts.with(Page::in_chromium()?);
        }
        #[cfg(feature = "js")]
        for is_dev in [false, true] {
            if self.parts.iter().any(|p| p == JavaScript::name(is_dev)) {
                parts = parts.with(JavaScript::new(is_dev)?);
            }
            if self.parts.iter().any(|p| p == Page::name(is_dev)) {
                parts = parts.with(Page::new(is_dev)?);
            }
        }
        #[cfg(feature = "c")]
        for way in Way::ALL {
            if self.parts.iter().any(|p| p == way.name()) {
                parts = parts.with(C::new(way)?);
            }
        }
        #[cfg(all(feature = "c", feature = "interp"))]
        for way in native::Way::ALL {
            if self.parts.iter().any(|p| p == way.name) {
                parts = parts.with(Native::new(way)?);
            }
        }
        let parts = (self.backends.iter()).fold(parts, |parts, (name, command)| {
            parts.with(Outside::new(name, command.clone(), &std::env::temp_dir()))
        });
        match parts.unknown() {
            Some(name) => Err(format!("this build has no part {name}")),
            None => Ok(parts),
        }
    }
}

fn options(args: Vec<String>) -> Result<Options, String> {
    let mut o = Options {
        words: Vec::new(),
        from: 0,
        count: 1000,
        set: Settings::default(),
        ways: Ways::ALL,
        parts: Vec::new(),
        backends: Vec::new(),
        all: false,
        steps: None,
        shrink: false,
        kind: String::new(),
        write: None,
        save: None,
        jobs: std::thread::available_parallelism().map_or(1, usize::from),
        chunk: 500,
        memory: None,
        within: 5,
        passed: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            o.words.push(arg);
            continue;
        }
        if arg == "--all" || arg == "--shrink" {
            o.passed.push(arg.clone());
            *(if arg == "--all" {
                &mut o.all
            } else {
                &mut o.shrink
            }) = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        if !["--from", "--count", "--jobs", "--chunk", "--memory"].contains(&arg.as_str()) {
            o.passed.extend([arg.clone(), value.clone()]);
        }
        let long = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{value} isn't a number"))
        };
        let number = || {
            value
                .parse::<u32>()
                .map_err(|_| format!("{value} isn't a number"))
        };
        let mut features = |on: bool| {
            value.split(',').try_for_each(|name| {
                let is_known = o.set.allowed.set(name, on) || o.ways.set(name, on);
                if is_known {
                    Ok(())
                } else {
                    Err(format!(
                        "there is no feature {name}, only {} {}",
                        Features::NAMES.join(" "),
                        Ways::NAMES.join(" ")
                    ))
                }
            })
        };
        match arg.as_str() {
            "--from" => o.from = long()?,
            "--steps" => o.steps = Some(long()?),
            "--count" => o.count = long()?,
            "--jobs" => o.jobs = number()?.max(1) as usize,
            "--chunk" => o.chunk = long()?.max(1),
            "--memory" => o.memory = Some(long()?),
            "--within" => o.within = long()?.max(1),
            "--size" => o.set.size = number()?,
            "--depth" => o.set.depth = number()?,
            "--mixing" => o.set.mixing = number()?,
            "--stops" => o.set.stops = number()?,
            "--without" => features(false)?,
            "--only" => {
                o.set.allowed = Features::none();
                o.ways = Ways::NONE;
                value.split(',').try_for_each(|name| {
                    if o.set.allowed.set(name, true) || o.ways.set(name, true) {
                        Ok(())
                    } else {
                        Err(format!("there is no feature {name}"))
                    }
                })?;
            }
            "--kind" => o.kind = value,
            "--save" => o.save = Some(value),
            "--write" => o.write = Some(value),
            "--parts" => o.parts = value.split(',').map(str::to_string).collect(),
            "--backend" => {
                let (name, command) = value
                    .split_once('=')
                    .ok_or("a backend is a name, `=` and a command")?;
                o.backends.push((
                    name.to_string(),
                    command.split_whitespace().map(str::to_string).collect(),
                ));
            }
            _ => return Err(format!("there is no option {arg}")),
        }
    }
    #[cfg(feature = "js")]
    {
        // The stand-in for a browser doesn't lay out, and Chromium gets the same programs.
        let is_page = |part: &String| part.starts_with("page");
        o.set.measures = !o.parts.iter().any(is_page);
    }
    let is_native = |part: &String| part.starts_with("native");
    o.set.watched = o.parts.iter().any(is_native);
    Ok(o)
}

/// The kind and the seed of the program that is meant.
fn chosen(o: &Options) -> Result<(&str, u64), String> {
    let kind = o.words.get(1).ok_or("which kind?")?;
    let seed = o
        .words
        .get(2)
        .and_then(|s| s.parse().ok())
        .ok_or("which seed?")?;
    Ok((kind, seed))
}

fn case(kind: &str, seed: u64, set: Settings) -> Result<Case, String> {
    match kind {
        "pure" => Ok(make::pure(seed, set)),
        "nested" if !set.allowed.optionals => Err("nested needs the feature optionals".to_string()),
        "nested" => Ok(make::pure(
            seed,
            Settings {
                nested: true,
                ..set
            },
        )),
        "ui" => Ok(make::interface(seed, set)),
        _ => Err(format!("there are no programs of the kind {kind} here")),
    }
}

/// Runs the command with these arguments.
pub fn main(args: Vec<String>) -> ExitCode {
    caught::listen_alone();
    on_large_stack(|| answer(args))
}

/// Runs something on a thread whose stack is large enough for the deepest calls of a program, also
/// in builds that aren't optimized.
pub fn on_large_stack<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new()
        // Frames are several times smaller in optimized builds, and hunts there have little memory left for it.
        .stack_size(if cfg!(debug_assertions) {
            1 << 30
        } else {
            256 << 20
        })
        .spawn(run)
        .expect("a thread can start");
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn answer(args: Vec<String>) -> ExitCode {
    let result = options(args).and_then(|o| {
        let what = [o.words.first(), o.words.get(1)].map(|w| w.map_or("", String::as_str));
        let writes = matches!(what, ["run", kind] if !["mistakes", "changed"].contains(&kind));
        if o.write.is_some() && !writes {
            return Err(format!(
                "`{} {}` has nothing for `--write`",
                what[0], what[1]
            ));
        }
        match what {
            #[cfg(feature = "check")]
            ["rules", _] => Ok(variants::rules_alone(&o)),
            #[cfg(feature = "check")]
            ["run", "mistakes" | "changed"] => variants::run(&o),
            #[cfg(feature = "check")]
            ["show", "mistakes" | "changed"] => variants::show(&o).map(|()| true),
            #[cfg(feature = "check")]
            ["shrink", "mistakes" | "changed"] => variants::shrink(&o).map(|()| true),
            #[cfg(feature = "check")]
            ["run", "unfinished"] => unfinished::run(&o),
            #[cfg(feature = "check")]
            ["show", "unfinished"] => unfinished::show(&o).map(|()| true),
            #[cfg(feature = "check")]
            ["shrink", "unfinished"] => unfinished::shrink(&o).map(|()| true),
            #[cfg(feature = "syntax")]
            ["run", "grammar"] => grammar::run(&o),
            #[cfg(feature = "interp")]
            ["run", "facts"] => facts::run(&o),
            #[cfg(feature = "interp")]
            ["show", "facts"] => facts::show(&o).map(|()| true),
            #[cfg(feature = "interp")]
            ["shrink", "facts"] => facts::shrink(&o).map(|()| true),
            #[cfg(feature = "prove")]
            ["run", "givens"] => givens::run(&o),
            #[cfg(feature = "prove")]
            ["show", "givens"] => givens::show(&o).map(|()| true),
            #[cfg(feature = "prove")]
            ["fits", _] => fits::fits(&o),
            #[cfg(feature = "interp")]
            ["try", _] => single::try_file(&o),
            #[cfg(feature = "interp")]
            ["corpus", _] => single::corpus(&o),
            ["reduce", _] => single::reduce(&o),
            ["show", _] => run::show(&o).map(|()| true),
            ["shrink", _] => run::shrink(&o).map(|()| true),
            ["run", _] => run::run(&o),
            ["hunt", kind] if !kind.is_empty() => hunt::hunt(&o),
            _ => Err(HELP.to_string()),
        }
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(all(test, feature = "interp"))]
mod tests {
    use super::*;

    #[test]
    fn write_leaves_the_programs_of_each_kind() {
        let folder = std::env::temp_dir().join(format!("mosaic-fuzz-write-{}", std::process::id()));
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus");
        for words in [
            "run pure",
            "run ui",
            "run grammar",
            "run facts",
            &format!("run unfinished {corpus} --parts format"),
            "run changed",
        ] {
            let place = folder.display().to_string();
            let args = words.split(' ').map(str::to_owned);
            let more = ["--from", "5", "--count", "2", "--write", &place];
            let args: Vec<String> = args.chain(more.map(str::to_owned)).collect();
            let code = on_large_stack(|| answer(args));
            let written = |name: &str| {
                std::fs::read_to_string(folder.join(name)).is_ok_and(|text| !text.is_empty())
            };
            let found = ["5.mos", "6.mos", "7.mos", "answers.txt"].map(written);
            if words == "run changed" {
                assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(2)));
                assert!(!folder.exists());
                continue;
            }
            assert_eq!(
                found,
                [true, true, false, words == "run grammar"],
                "{words}"
            );
            std::fs::remove_dir_all(&folder).expect("the folder is there");
        }
    }
}
