//! The command `mosaic-fuzz`.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Instant;

use crate::compare::{self, Ending, Finding};
use crate::make::{self, Case, Features, Settings};

const HELP: &str = "\
mosaic-fuzz show <pure|ui> <seed>      writes one program and what it does
mosaic-fuzz run <pure|ui>              writes many programs and compares the parts

  --from N --count N     the seeds
  --size N --depth N     how large programs are
  --mixing N --stops N   how many of 100 programs have a feature, or stop
  --only a,b --without c the features
  --parts syntax,check,interp
";

/// What the command line says.
struct Options {
    words: Vec<String>,
    from: u64,
    count: u64,
    set: Settings,
    parts: Vec<String>,
    all: bool,
}

fn options(args: Vec<String>) -> Result<Options, String> {
    let mut o = Options { words: Vec::new(), from: 0, count: 1000, set: Settings::default(), parts: Vec::new(), all: false };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            o.words.push(arg);
            continue;
        }
        if arg == "--all" {
            o.all = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        let number = || value.parse::<u32>().map_err(|_| format!("{value} isn't a number"));
        let mut features = |on: bool| {
            value.split(',').try_for_each(|name| {
                if o.set.allowed.set(name, on) { Ok(()) } else { Err(format!("there is no feature {name}: {:?}", Features::NAMES)) }
            })
        };
        match arg.as_str() {
            "--from" => o.from = value.parse().map_err(|_| format!("{value} isn't a number"))?,
            "--count" => o.count = value.parse().map_err(|_| format!("{value} isn't a number"))?,
            "--size" => o.set.size = number()?,
            "--depth" => o.set.depth = number()?,
            "--mixing" => o.set.mixing = number()?,
            "--stops" => o.set.stops = number()?,
            "--without" => features(false)?,
            "--only" => {
                o.set.allowed = Features::none();
                let mut features = |on: bool| value.split(',').all(|name| o.set.allowed.set(name, on));
                if !features(true) {
                    return Err(format!("not a feature: {value}"));
                }
            }
            "--parts" => o.parts = value.split(',').map(str::to_string).collect(),
            _ => return Err(format!("there is no option {arg}")),
        }
    }
    Ok(o)
}

fn case(kind: &str, seed: u64, set: Settings) -> Result<Case, String> {
    match kind {
        "pure" => Ok(make::pure(seed, set)),
        "ui" => Ok(make::interface(seed, set)),
        _ => Err(format!("there are no programs of the kind {kind}")),
    }
}

/// Compares everything that this build has on one program.
pub fn compare_all(case: &Case, parts: &[String]) -> Result<(), Finding> {
    let has = |name: &str| parts.is_empty() || parts.iter().any(|p| p == name);
    let job = compare::Job::new(case);
    #[cfg(feature = "syntax")]
    if has("syntax") {
        compare::syntax::accepts(&job.source)?;
    }
    #[cfg(feature = "check")]
    if has("check") || has("interp") {
        let checked = compare::check::accepts(&job.source)?;
        #[cfg(feature = "interp")]
        if has("interp") {
            let outcome = compare::interp::Interpreter::run_program(std::rc::Rc::new(checked.program));
            if let Some(expected) = compare::expected(case) {
                compare::compare(&expected, "interp", &outcome)?;
            } else if let Ending::Broken(why) = outcome.end {
                return Err(Finding::new("interp: broken", why));
            }
        }
        #[cfg(not(feature = "interp"))]
        drop(checked);
    }
    Ok(())
}

fn show(o: &Options) -> Result<(), String> {
    let kind = o.words.get(1).ok_or("which kind?")?;
    let seed = o.words.get(2).and_then(|s| s.parse().ok()).ok_or("which seed?")?;
    let case = case(kind, seed, o.set)?;
    println!("{}", case.source());
    match &case.expected {
        Some((lines, end)) => {
            for line in lines {
                println!("// {line}");
            }
            println!("// {end:?}");
        }
        None => println!("// nobody knows what it prints"),
    }
    if let Err(finding) = compare_all(&case, &o.parts) {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

fn run(o: &Options) -> Result<bool, String> {
    let kind = o.words.get(1).ok_or("which kind?")?;
    let start = Instant::now();
    let mut found: BTreeMap<String, (u64, u64, String)> = BTreeMap::new();
    let (mut lines, mut stops, mut known, mut length) = (0, 0, 0, 0);
    for seed in o.from..o.from + o.count {
        let made = std::panic::catch_unwind(|| case(kind, seed, o.set));
        let Ok(case) = made else {
            found.entry("the generator panicked".into()).or_insert((0, seed, String::new())).0 += 1;
            continue;
        };
        let case = case?;
        if let Some((printed, end)) = &case.expected {
            known += 1;
            lines += printed.len();
            stops += usize::from(*end != crate::machine::End::Fine);
        }
        length += case.source().len();
        let result = std::panic::catch_unwind(|| compare_all(&case, &o.parts));
        let finding = match result {
            Ok(Ok(())) => continue,
            Ok(Err(finding)) => finding,
            Err(panic) => {
                let text = panic.downcast_ref::<String>().cloned();
                let text = text.or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string)).unwrap_or_default();
                Finding { kind: format!("panic: {}", text.chars().take(60).collect::<String>()), detail: text }
            }
        };
        let entry = found.entry(finding.kind).or_insert((0, seed, finding.detail));
        entry.0 += 1;
    }
    let time = start.elapsed();
    println!(
        "{} programs in {time:.1?}: {length} bytes, {known} with a known outcome, which print {lines} lines, {stops} stop",
        o.count
    );
    for (kind, (count, seed, detail)) in &found {
        let detail: String = detail.lines().take(if o.all { 60 } else { 12 }).map(|l| format!("    {l}\n")).collect();
        println!("{count} times, first with seed {seed}: {kind}\n{detail}");
    }
    Ok(found.is_empty())
}

/// Runs the command with these arguments.
pub fn main(args: Vec<String>) -> ExitCode {
    let result = options(args).and_then(|o| match o.words.first().map(String::as_str) {
        Some("show") => show(&o).map(|()| true),
        Some("run") => run(&o),
        _ => Err(HELP.to_string()),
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
