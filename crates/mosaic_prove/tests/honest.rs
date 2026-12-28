//! Programs about which the prover once said something that isn't true, compiled with the real library. Behind each statement in `honest/` there
//! is a comment with its answer.

#![allow(missing_docs)]

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::prove::{Prover, SpecAnswer};

const FILES: [(&str, &str); 4] = [
    ("all.mos", include_str!("honest/all.mos")),
    ("layouts.mos", include_str!("honest/layouts.mos")),
    ("named_theme.mos", include_str!("honest/named_theme.mos")),
    ("terminal.mos", include_str!("honest/terminal.mos")),
];

#[test]
fn nothing_wrong_is_proved() {
    let mut wrong = Vec::new();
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
        let prover = Prover::new(&program);
        let mut said = 0;
        for (id, comp) in program.comps.iter_enumerated() {
            if project.sources().file(comp.span.file).path != file {
                continue;
            }
            for index in 0..comp.specs.len() {
                let SpecAnswer::Answers(answers) = prover.spec(id, index) else {
                    panic!("{}: {:?}", comp.name, prover.spec(id, index));
                };
                for answer in answers {
                    let rest = &source[answer.span.start as usize..];
                    let line = rest.lines().next().unwrap_or_default();
                    let (statement, expected) = line.rsplit_once("  // ").unwrap_or((line, "said"));
                    said += 1;
                    if answer.verdict.name() != expected {
                        let verdict = &answer.verdict;
                        wrong.push(format!(
                            "{}: {statement}\nshould be {expected}: {verdict}\n",
                            comp.name
                        ));
                    }
                }
            }
        }
        assert_eq!(
            said,
            source.matches("  // ").count(),
            "statements of {file}"
        );
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
