//! The parts of Mosaic on a few hundred random programs. `mosaic-fuzz run` does the same with as
//! many as there is time for.
#![cfg(feature = "interp")]

use mosaic_fuzz::change::changed;
use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::compare::interp::Interpreter;
use mosaic_fuzz::compare::mistakes::mistakes;
use mosaic_fuzz::compare::parts::{Parts, TOGETHER, same};
use mosaic_fuzz::compare::syntax::{accepts, agrees};
use mosaic_fuzz::compare::{Backend, Ending, Job, Outcome};
use mosaic_fuzz::grammar::{Grammar, Texts};
use mosaic_fuzz::make::{Case, Settings, any, pure};
use mosaic_fuzz::mistake::{Finder, Mistake, Rule, rules};

/// Without the features in which there are mistakes that aren't corrected yet. They are in
/// `corpus/open`.
fn settings() -> Settings {
    let mut set = Settings::default();
    for name in ["counting", "unsigned_minus", "nested_none", "refinements"] {
        assert!(set.allowed.set(name, false));
    }
    set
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
    on_large_stack(|| {
        let mut parts = Parts::default();
        for from in (0..4).map(|i| i * TOGETHER as u64) {
            let cases: Vec<Case> = (from..from + TOGETHER as u64)
                .map(|seed| pure(seed, settings()))
                .collect();
            for (i, found) in parts.compare(&cases).iter().enumerate() {
                assert!(
                    found.is_empty(),
                    "program {}: {found:#?}\n{}",
                    from + i as u64,
                    cases[i].source()
                );
            }
        }
    });
}

#[test]
fn both_forms_of_a_program_do_the_same() {
    on_large_stack(|| {
        for seed in 0..24 {
            let old = pure(seed, settings());
            let Some((new, way)) = changed(&old, seed) else {
                continue;
            };
            if let Some(finding) = same(&old, &new, way) {
                panic!(
                    "program {seed}: {}\n{}\n{}",
                    finding.kind,
                    finding.detail,
                    new.source()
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
        let found: Vec<String> = (all.chunks(TOGETHER).flat_map(mistakes))
            .flatten()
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
        std::panic::set_hook(Box::new(|_| {}));
        let mut parts = Parts::new(vec!["check".into(), "wrong".into()]).with(Wrong::default());
        let cases: Vec<Case> = (0..8).map(|seed| pure(seed, settings())).collect();
        let found = parts.compare(&cases);
        let (i, finding) = (found.iter().enumerate())
            .find_map(|(i, found)| {
                Some((
                    i,
                    found
                        .iter()
                        .find(|f| f.kind == "wrong: prints something else")?
                        .clone(),
                ))
            })
            .expect("one of them prints `true`");
        let small = parts.shrink(cases[i].clone(), &finding.kind);
        let _ = std::panic::take_hook();
        assert!(small.source().len() < 300, "{}", small.source());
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
        let found = parts.compare(&[pure(0, settings())]).remove(0);
        let kinds: Vec<&str> = found.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["nothing: broken: it can't do `…` 0 times"]);
    });
}
