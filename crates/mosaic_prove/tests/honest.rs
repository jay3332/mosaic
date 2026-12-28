//! Programs about which the prover once said something that isn't true, compiled with the real library. Behind each statement in `honest/` there
//! is a comment with its answer.

#![allow(missing_docs)]

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::answer::Verdict;
use mosaic_prove::prove::{Prover, SpecAnswer};

const FILES: [(&str, &str); 4] = [
    ("all.mos", include_str!("honest/all.mos")),
    ("layouts.mos", include_str!("honest/layouts.mos")),
    ("named_theme.mos", include_str!("honest/named_theme.mos")),
    ("terminal.mos", include_str!("honest/terminal.mos")),
];

/// Each statement with the answer behind it and the one that it gets when the solver may take so many steps for a question.
fn answers(steps: Option<u64>) -> Vec<(String, String, Verdict)> {
    let mut all = Vec::new();
    for (file, source) in FILES {
        let project = Project::single(file, source);
        let checked = mosaic_check::check(&project);
        if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
            panic!(
                "{}",
                mosaic_base::render::text(project.sources(), found, false)
            );
        }
        let options = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let program = mono_with(checked.program, &options).expect("a program that ends");
        let mut prover = Prover::new(&program);
        if let Some(steps) = steps {
            prover.options.steps = steps;
        }
        let mut said = 0;
        for (id, comp) in program.comps.iter_enumerated() {
            if project.sources().file(comp.span.file).path != file {
                continue;
            }
            for index in 0..comp.specs.len() {
                // With few steps it may not even be known whether an input meets the conditions.
                let answers = match prover.spec(id, index) {
                    SpecAnswer::Answers(answers) => answers,
                    _ if steps.is_some() => continue,
                    other => panic!("{}: {other:?}", comp.name),
                };
                for answer in answers {
                    let rest = &source[answer.span.start as usize..];
                    let line = rest.lines().next().unwrap_or_default();
                    let (statement, expected) = line.rsplit_once("  // ").unwrap_or((line, "said"));
                    said += 1;
                    let statement = format!("{}: {statement}", comp.name);
                    all.push((statement, expected.to_string(), answer.verdict));
                }
            }
        }
        let count = source.matches("  // ").count();
        assert!(said == count || steps.is_some(), "statements of {file}");
    }
    all
}

#[test]
fn nothing_wrong_is_proved() {
    let mut wrong = Vec::new();
    for (statement, expected, verdict) in answers(None) {
        if verdict.name() != expected {
            wrong.push(format!("{statement}\nshould be {expected}: {verdict}\n"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// When the solver may take only one step, no question with all facts is decided. What is wrong is still found with a case that meets the
/// facts near it, and what holds is never said to be wrong.
#[test]
fn what_is_too_hard_is_refuted_only_by_a_run() {
    let (mut refuted, mut unknown) = (0, 0);
    let mut wrong = Vec::new();
    for (statement, expected, verdict) in answers(Some(1)) {
        match verdict.name() {
            "unknown" => unknown += usize::from(expected != "unknown"),
            name if name != expected => {
                wrong.push(format!("{statement}\nshould be {expected}: {verdict}\n"));
            }
            "refuted" => refuted += 1,
            _ => {}
        }
    }
    println!("{refuted} refuted, {unknown} unknown that would be known with more steps");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    assert!(refuted >= 5 && unknown >= 1, "{refuted}, {unknown}");
}
