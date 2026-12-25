//! Refinement types: every value that the checker lets through has to fit its type.
//!
//! `cargo test -p mosaic_fuzz --test facts` runs this. For more programs than there are here:
//! `cargo run --profile quick -p mosaic_fuzz -- run facts --count 20000 --shrink`, which makes a program small for each kind of mistake,
//! and `show facts 42` or `shrink facts 42` for a single one.
#![cfg(feature = "interp")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use mosaic_check::{Project, check};
use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::facts::judge::{Count, Judge, TOGETHER, shrunk};
use mosaic_fuzz::facts::{Ways, Written, program};
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};

/// How many random programs come upon each open mistake at least once. The test ends as soon as they have.
const MOST: u64 = 8192;

/// How many programs are shown for each kind of finding.
const SHOWN: usize = 3;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/facts")
}

/// Something that the checker still gets wrong.
struct Open {
    /// The number of the finding in `docs/work/findings/chapter-4.md`, or `-` if it has none.
    number: String,
    /// In `open.txt`, the way in which random programs come upon it, if they do.
    note: String,
    program: String,
}

/// The programs of a list, each of which has a head such as `=== 4.1 same_expression`.
fn listed(name: &str) -> Vec<Open> {
    let text = fs::read_to_string(folder().join(name)).expect("the list can be read");
    let entry = |part: &str| {
        let (head, program) = part.split_once('\n').expect("a program follows its number");
        let (number, note) = head.split_once(' ').unwrap_or((head, ""));
        let [number, note, program] = [number, note, program].map(str::to_string);
        Open {
            number,
            note,
            program,
        }
    };
    text.split("\n=== ").skip(1).map(entry).collect()
}

/// The ways to change something behind the checker's back for which something is open.
fn open_ways() -> BTreeSet<String> {
    let notes = listed("open.txt").into_iter().map(|open| open.note);
    notes.filter(|note| !note.is_empty()).collect()
}

#[test]
fn random_programs_have_no_wrong_value() {
    on_large_stack(|| {
        let mut ways = Ways::ALL;
        for way in open_ways() {
            assert!(ways.set(&way, false), "there is no way `{way}`");
        }
        let mut judge = Judge::default();
        let seeds: Vec<u64> = (0..1024).collect();
        let mut count = Count::default();
        // The programs with each kind of finding.
        let mut found: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
        for seeds in seeds.chunks(TOGETHER) {
            let programs: Vec<Written> = seeds.iter().map(|seed| program(*seed, ways)).collect();
            let judged = judge.judge(&programs);
            for ((seed, written), judged) in seeds.iter().zip(&programs).zip(judged) {
                count.add(written, &judged);
                for finding in judged.findings {
                    // The same mistake can also refuse what is right.
                    if !ways.arguments && finding.kind.ends_with("known: arguments") {
                        continue;
                    }
                    let of_kind = found.entry(finding.kind).or_default();
                    of_kind.push((*seed, finding.detail));
                }
            }
        }
        let mut wrong = String::new();
        for (kind, programs) in found {
            wrong += &format!("{} times: {kind}\n", programs.len());
            for (seed, detail) in programs.iter().take(SHOWN) {
                wrong += &format!("program {seed}: {detail}\n");
                let whole = program(*seed, ways).text;
                wrong += &format!("{}\n", shrunk(&whole).unwrap_or(whole));
            }
        }
        assert!(wrong.is_empty(), "{count}\n{wrong}");
        // What is refused tests little.
        assert!(count.accepted * 5 >= count.programs, "{count}");
    });
}

#[test]
fn what_is_open_still_goes_wrong() {
    on_large_stack(|| {
        let open = listed("open.txt");
        let programs: Vec<Written> = open.iter().map(|o| Written::of(&*o.program)).collect();
        for (open, judged) in open.iter().zip(Judge::default().judge(&programs)) {
            let is_wrong = |kind: &str| kind.starts_with("wrong value");
            let kinds: Vec<&str> = judged.findings.iter().map(|f| f.kind.as_str()).collect();
            assert!(
                judged.is_accepted && kinds.iter().any(|kind| is_wrong(kind)),
                "{} doesn't go wrong any more (accepted: {}, found: {kinds:?}). If it is corrected, take this program out of \
                 tests/facts/open.txt:\n{}",
                open.number,
                judged.is_accepted,
                open.program
            );
        }
    });
}

#[test]
fn what_is_refused_though_it_is_right_still_is() {
    on_large_stack(|| {
        let refused = listed("refused.txt");
        let programs: Vec<Written> = refused.iter().map(|o| Written::of(&*o.program)).collect();
        for (open, judged) in refused.iter().zip(Judge::default().judge(&programs)) {
            assert!(
                !judged.is_accepted && judged.findings.is_empty(),
                "{}: {}: accepted: {}, found: {:?}. If it is corrected, take this program out of tests/facts/refused.txt:\n{}",
                open.number,
                open.note,
                judged.is_accepted,
                judged.findings,
                open.program
            );
        }
    });
}

/// Random programs come upon every open mistake without knowing it, or they would test nothing once it is corrected.
#[test]
fn random_programs_find_what_is_open() {
    on_large_stack(|| {
        let mut ways = open_ways();
        let mut judge = Judge::default();
        let mut found = String::new();
        let mut count = Count::default();
        // Programs in which nothing has changed behind the checker's back find nothing here.
        let changes = |(_, written): &(u64, Written)| {
            let mut doubts = written.asks.iter().filter_map(|ask| ask.doubt);
            doubts.any(|ways| ways != Ways::NONE)
        };
        let programs = (0..MOST).map(|seed| (seed, program(seed, Ways::ALL)));
        let mut programs = programs.filter(changes).peekable();
        while programs.peek().is_some() && !ways.is_empty() {
            let (seeds, programs): (Vec<u64>, Vec<Written>) =
                programs.by_ref().take(TOGETHER).unzip();
            let judged = judge.judge(&programs);
            for ((seed, written), judged) in seeds.iter().zip(&programs).zip(judged) {
                count.add(written, &judged);
                for finding in judged.findings {
                    let way = finding.kind.strip_prefix("wrong value: ");
                    if way.is_some_and(|way| ways.remove(way)) {
                        found += &format!("program {seed}: {}\n{}\n", finding.kind, finding.detail);
                    }
                }
            }
        }
        assert!(
            ways.is_empty(),
            "{MOST} random programs don't find {ways:?}, only these:\n{found}{count}"
        );
    });
}

/// Programs as people write them, which a checker that believes less must still accept.
#[test]
fn right_programs_stay_accepted() {
    on_large_stack(|| {
        let mut files: Vec<PathBuf> = fs::read_dir(folder())
            .expect("the folder can be read")
            .map(|entry| entry.expect("the folder can be read").path())
            .filter(|path| path.extension().is_some_and(|end| end == "mos"))
            .collect();
        files.sort();
        assert!(!files.is_empty());
        let mut project = Project::new();
        let package = project.add_package("app", "app/");
        for path in &files {
            let text = fs::read_to_string(path).expect("the file can be read");
            let name = path.file_name().expect("a file has a name");
            project.add_file(package, &name.to_string_lossy(), text);
        }
        let checked = check(&project);
        let errors: Vec<String> = (checked.diagnostics.iter())
            .filter(|d| d.is_error())
            .map(|d| mosaic_base::render::text(project.sources(), d, false))
            .collect();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        let program = mosaic_ir::mono::mono(checked.program).expect("a right program is complete");
        let program = Rc::new(program);
        for (i, test) in program.tests.iter().enumerate() {
            let options = Options {
                checks_proofs: true,
                ..Options::default()
            };
            let platform = Box::new(Memory::default());
            if let Err(trap) = Runtime::new(Rc::clone(&program), platform, options).run_test(i) {
                panic!("{}: {}", test.name, trap.message());
            }
        }
    });
}
