//! The parts of Mosaic on a few hundred random programs. `mosaic-fuzz run` does the same with as
//! many as there is time for.
#![cfg(feature = "interp")]

use mosaic_fuzz::change::changed;
use mosaic_fuzz::command::{be_quiet, on_large_stack};
use mosaic_fuzz::compare::corpus::{folder, programs};
use mosaic_fuzz::compare::interp::Interpreter;
use mosaic_fuzz::compare::mistakes::mistakes;
use mosaic_fuzz::compare::parts::{Pair, Parts, TOGETHER, same};
use mosaic_fuzz::compare::syntax::{accepts, agrees};
use mosaic_fuzz::compare::{Backend, Ending, Job, Outcome};
use mosaic_fuzz::grammar::{Grammar, Texts};
use mosaic_fuzz::make::{Case, Features, Settings, any, interface, pure};
use mosaic_fuzz::mistake::{Finder, Mistake, Rule, rules};

/// What the programs of `corpus/open` still show, except for what any mistake of a backend shows.
/// Random programs and the tables of mistakes can come upon it too.
fn known() -> Vec<String> {
    let open = folder().join("open");
    // Git has no folder without files, so there is none when nothing is open.
    if !open.is_dir() {
        return Vec::new();
    }
    let open = programs(&open).expect("the files can be read");
    let mut parts = Parts::default();
    let mut kinds: Vec<String> = open
        .iter()
        .flat_map(|(_, entry)| entry.findings(&mut parts))
        .map(|finding| finding.kind)
        .filter(|kind| {
            kind.starts_with("check: ")
                || kind.starts_with("mistake ")
                || kind.contains("invalid IR")
        })
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// Compares programs, and stops at the first finding that isn't known.
fn compare(count: u64, make: impl Fn(u64) -> Case) {
    compare_with(Parts::default(), count, make);
}

fn compare_with(mut parts: Parts, count: u64, make: impl Fn(u64) -> Case) {
    let known = known();
    let seeds: Vec<u64> = (0..count).collect();
    for seeds in seeds.chunks(TOGETHER) {
        let cases: Vec<Case> = seeds.iter().map(|seed| make(*seed)).collect();
        for (i, found) in parts.compare(&cases).iter().enumerate() {
            if let Some(finding) = found.iter().find(|f| !known.contains(&f.kind)) {
                panic!(
                    "program {}: {}\n{}\n{}",
                    seeds[i],
                    finding.kind,
                    finding.detail,
                    cases[i].source()
                );
            }
        }
    }
}

#[test]
fn the_parser_agrees_with_the_grammar() {
    on_large_stack(|| {
        let grammar = Grammar::default();
        let texts = Texts::new(&grammar, Settings::default());
        for seed in 0..600 {
            let text = texts.text(seed);
            if let Err(finding) = agrees(&grammar, &text) {
                panic!("text {seed}: {}\n{}\n{text}", finding.kind, finding.detail);
            }
        }
    });
}

#[test]
fn right_programs_are_parsed_and_formatted() {
    on_large_stack(|| {
        for seed in 0..300 {
            let case = any(seed, Settings::default());
            if let Err(finding) = accepts(&case.source()) {
                panic!("program {seed}: {}\n{}", finding.kind, finding.detail);
            }
        }
    });
}

#[test]
fn programs_do_what_is_known_about_them() {
    on_large_stack(|| compare(128, |seed| pure(seed, Settings::default())));
}

#[test]
fn interfaces_do_what_is_known_about_them() {
    on_large_stack(|| compare(96, |seed| interface(seed, Settings::default())));
}

/// In Node, with the stand-in for a browser that `mosaic_js` has. It doesn't lay out, so the programs don't ask for sizes.
#[cfg(feature = "js")]
#[test]
fn interfaces_do_the_same_as_pages() {
    use mosaic_fuzz::compare::page::Page;
    let mut settings = Settings {
        measures: false,
        ..Settings::default()
    };
    // Arrow keys do nothing for a slider in a page yet. `mosaic-fuzz run ui --parts interp,page` finds that.
    settings.allowed.scenes = false;
    // Pages don't have work in the background yet, so the program leaves it out for them too.
    settings.allowed.works = false;
    on_large_stack(move || {
        let mut parts = Parts::default();
        for is_dev in [false, true] {
            parts = parts.with(Page::new(is_dev).expect("Node.js is there"));
        }
        compare_with(parts, 48, |seed| interface(seed, settings));
    });
}

#[test]
fn optionals_of_optionals_do_what_is_known_about_them() {
    let settings = Settings {
        nested: true,
        ..Settings::default()
    };
    on_large_stack(move || compare(48, |seed| pure(seed, settings)));
}

/// Half of the programs have nothing else that could hide a mistake.
#[test]
fn traits_with_types_do_what_is_known_about_them() {
    on_large_stack(|| {
        let mut alone = Settings {
            allowed: Features::none(),
            mixing: 100,
            ..Settings::default()
        };
        alone.allowed.members = true;
        let all = Settings {
            mixing: 100,
            ..Settings::default()
        };
        compare(64, |seed| pure(seed, if seed < 32 { alone } else { all }));
    });
}

#[test]
fn both_forms_of_a_program_do_the_same() {
    on_large_stack(|| {
        let known = known();
        let mut parts = Parts::default();
        let pair = |seed| {
            let old = any(seed, Settings::default());
            let (new, way) = changed(&old, seed)?;
            Some((seed, Pair::new(old, new, way)))
        };
        let (seeds, pairs): (Vec<u64>, Vec<Pair>) = (0..48).filter_map(pair).unzip();
        for ((seed, pair), found) in seeds.iter().zip(&pairs).zip(same(&mut parts, &pairs)) {
            if let Some(finding) = found.filter(|f| !known.contains(&f.kind)) {
                let new = pair.new.source();
                panic!(
                    "program {seed}: {}\n{}\n{new}",
                    finding.kind, finding.detail
                );
            }
        }
    });
}

/// The tables of mistakes and the checker agree: each code is said, at its place, and nothing else.
#[test]
fn every_mistake_of_the_tables_is_found() {
    on_large_stack(|| {
        let kept: Vec<Rule> = (rules().into_iter())
            .filter(|rule| rule.finder == Finder::Checker && !rule.is_open)
            .collect();
        let all: Vec<Mistake> = kept.iter().map(Rule::alone).collect();
        let known = known();
        let found: Vec<String> = (all.chunks(TOGETHER).flat_map(mistakes))
            .flatten()
            .filter(|finding| !known.contains(&finding.kind))
            .map(|finding| format!("{}\n{}", finding.kind, finding.detail))
            .collect();
        assert!(found.is_empty(), "{}", found.join("\n\n"));
    });
}

/// The interpreter with a mistake.
#[derive(Default)]
struct Wrong(Interpreter);

impl Backend for Wrong {
    fn name(&self) -> &str {
        "wrong"
    }

    fn run(&mut self, job: &Job) -> Outcome {
        let mut outcome = self.0.run(job);
        for line in &mut outcome.lines {
            *line = line.replace("true", "True");
        }
        outcome
    }
}

#[test]
fn a_mistake_of_a_backend_is_found_and_made_small() {
    on_large_stack(|| {
        be_quiet();
        let mut parts = Parts::new(vec!["check".into(), "wrong".into()]).with(Wrong::default());
        let cases: Vec<Case> = (0..8).map(|seed| pure(seed, Settings::default())).collect();
        let found = parts.compare(&cases);
        // The shortest one: the number of attempts to make it smaller has a limit.
        let (i, finding) = (found.iter().enumerate())
            .filter_map(|(i, found)| {
                let mut found = found.iter();
                Some((i, found.find(|f| f.kind == "wrong: prints something else")?))
            })
            .min_by_key(|(i, _)| cases[*i].source().len())
            .expect("one of them prints `true`");
        let small = parts.shrink(cases[i].clone(), &finding.kind);
        assert!(small.source().len() < 400, "{}", small.source());
        let (lines, _) = small.expected.expect("it is known what it does");
        assert!(lines.iter().any(|line| line.contains("true")), "{lines:?}");
    });
}

#[test]
fn a_backend_that_fails_is_found() {
    struct Nothing;
    impl Backend for Nothing {
        fn name(&self) -> &str {
            "nothing"
        }
        fn run(&mut self, _: &Job) -> Outcome {
            Outcome {
                lines: Vec::new(),
                trees: Vec::new(),
                end: Ending::Broken("it can't do `this` 3 times".into()),
            }
        }
    }
    on_large_stack(|| {
        let mut parts = Parts::new(vec!["nothing".into()]).with(Nothing);
        let found = parts.compare(&[pure(0, Settings::default())]).remove(0);
        let kinds: Vec<&str> = found.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["nothing: broken: it can't do `…` 0 times"]);
    });
}

/// Programs without an interface, as a generator and its compilers make them. The checker and the
/// interpreter are asked too, so that a difference is one of the generator.
#[cfg(any(feature = "js", feature = "c"))]
fn generated<B: Backend + 'static>(make: impl FnOnce() -> B + Send + 'static) {
    on_large_stack(move || {
        let backend = make();
        let only = ["check", "interp", backend.name()].map(str::to_owned);
        let mut parts = Parts::new(only.into()).with(backend);
        let cases: Vec<Case> = (0..32)
            .map(|seed| pure(seed, Settings::default()))
            .collect();
        let mut wrong = String::new();
        for (seed, found) in parts.compare(&cases).iter().enumerate() {
            for finding in found {
                wrong.push_str(&format!("{seed}: {}\n{}\n", finding.kind, finding.detail));
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    });
}

#[cfg(feature = "js")]
#[test]
fn programs_do_the_same_in_javascript() {
    use mosaic_fuzz::compare::js::JavaScript;
    for is_dev in [false, true] {
        generated(move || JavaScript::new(is_dev).expect("there is room for its files"));
    }
    generated(|| JavaScript::apart().expect("there is room for its files"));
}

#[cfg(feature = "c")]
#[test]
fn programs_do_the_same_in_c() {
    use mosaic_fuzz::compare::c::{C, Way};
    for way in Way::ALL {
        generated(move || C::new(way).expect("the compilers are there"));
    }
}

/// Every view after each step, at rest and while it moves, and all pixels at the start and at the end. The library is built from its
/// source if `MOSAIC_TEST_LIBRARY` doesn't name a finished one.
#[cfg(feature = "c")]
#[test]
fn interfaces_do_the_same_as_native_programs() {
    use mosaic_fuzz::compare::native::{Native, Way};
    let mut settings = Settings {
        watched: true,
        ..Settings::default()
    };
    settings.allowed.works = false;
    on_large_stack(move || {
        let native = Native::new(Way::ALL[0]).expect("clang is there");
        let only = ["check", "interp", "native"].map(str::to_owned);
        compare_with(Parts::new(only.into()).with(native), 64, |seed| {
            interface(seed, settings)
        });
    });
}

#[test]
fn a_part_that_is_not_there_is_named() {
    let parts = |names: &[&str]| Parts::new(names.iter().map(|name| (*name).to_owned()).collect());
    assert_eq!(parts(&["interp", "bogus"]).unknown(), Some("bogus"));
    let all = [
        "syntax",
        "check",
        "interp",
        "opt",
        "window",
        "opt-size",
        "window-opt-size",
    ];
    assert_eq!(parts(&all).unknown(), None);
    assert_eq!(parts(&[]).unknown(), None);
}
