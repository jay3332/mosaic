//! Refinement types: every value that the checker lets through has to fit its type.
//!
//! `cargo test -p mosaic_fuzz --test facts` runs this. For more programs than there are here:
//! `cargo run --profile quick -p mosaic_fuzz -- run facts --count 20000 --shrink`, which makes a program small for each kind of mistake,
//! and `show facts 42` or `shrink facts 42` for a single one.
#![cfg(feature = "interp")]

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use mosaic_check::{Project, check};
use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::facts::judge::{Judge, TOGETHER, shrunk};
use mosaic_fuzz::facts::{Ways, Written, program};
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/facts")
}

/// Something that the checker still gets wrong.
struct Open {
    /// The number of the finding in `docs/work/findings/chapter-4.md`.
    number: String,
    /// The way in which random programs come upon it.
    way: String,
    program: String,
}

fn open() -> Vec<Open> {
    let text = fs::read_to_string(folder().join("open.txt")).expect("the list can be read");
    let entry = |part: &str| {
        let (head, program) = part.split_once('\n').expect("a program follows its number");
        let (number, way) = head.split_once(' ').expect("a way follows the number");
        Open {
            number: number.to_string(),
            way: way.to_string(),
            program: program.to_string(),
        }
    };
    text.split("\n=== ").skip(1).map(entry).collect()
}

/// All ways to change something behind the checker's back, without those for which something is open.
fn ways() -> Ways {
    let mut ways = Ways::ALL;
    for entry in open() {
        let is_one = ways.set(&entry.way, false);
        assert!(is_one, "there is no way `{}`: {}", entry.way, entry.number);
    }
    ways
}

#[test]
fn random_programs_have_no_wrong_value() {
    on_large_stack(|| {
        let ways = ways();
        let mut judge = Judge::default();
        let seeds: Vec<u64> = (0..768).collect();
        let mut accepted = 0;
        for seeds in seeds.chunks(TOGETHER) {
            let programs: Vec<Written> = seeds.iter().map(|seed| program(*seed, ways)).collect();
            for (i, judged) in judge.judge(&programs).into_iter().enumerate() {
                accepted += usize::from(judged.is_accepted);
                let Some(finding) = judged.findings.first() else {
                    continue;
                };
                let (seed, text) = (seeds[i], &programs[i].text);
                let small = shrunk(text).unwrap_or_default();
                panic!(
                    "program {seed}: {}\n{}\n{text}\nThe same mistake in short:\n{small}",
                    finding.kind, finding.detail
                );
            }
        }
        // What is refused tests nothing.
        assert!(
            accepted * 5 >= seeds.len(),
            "only {accepted} of {} programs are accepted",
            seeds.len()
        );
    });
}

#[test]
fn what_is_open_still_goes_wrong() {
    on_large_stack(|| {
        let open = open();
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
