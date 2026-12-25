//! What is proved about components that work in the background.

use mosaic_base::render;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::prove::{Prover, SpecAnswer};

const SOURCE: &str = include_str!("background.mos");

/// Every statement has its answer behind it, as `// proved`.
#[test]
fn statements_get_the_expected_answers() {
    let project = Project::single("background.mos", SOURCE);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.first() {
        panic!("{}", render::text(project.sources(), found, false));
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let (mut count, mut wrong) = (0, Vec::new());
    for (id, comp) in program.comps.iter_enumerated() {
        let is_own = SOURCE.contains(&format!("component {} ", comp.name));
        if !is_own || comp.specs.is_empty() {
            continue;
        }
        let SpecAnswer::Answers(answers) = prover.spec(id, 0) else {
            panic!("{}", comp.name)
        };
        for answer in answers {
            let line = SOURCE[answer.span.start as usize..].lines().next();
            let (statement, expected) = line
                .and_then(|line| line.split_once("// "))
                .expect("an answer behind each statement");
            count += 1;
            if answer.verdict.name() != expected.trim() {
                wrong.push(format!("{}: {statement}\n{}", comp.name, answer.verdict));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert_eq!(count, SOURCE.matches("assert ").count());
}
