//! `examples/checkout.mos` with the library it uses, compiled by the checker. That one leaves every `spec` out, so [`specs`] adds them.

#[path = "flow/specs.rs"]
mod specs;

use std::time::{Duration, Instant};

use mosaic_check::Project;
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::answer::Verdict;
use mosaic_prove::prove::{Prover, SpecAnswer};

const SOURCE: &str = include_str!("../../../examples/checkout.mos");

/// Compiles a source, which must have no mistakes.
fn compile(source: &str) -> Program {
    let project = Project::single("checkout.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let mut program = mono_with(checked.program, &options).expect("a program that ends");
    let parsed = mosaic_syntax::parse(mosaic_base::FileId::default(), source);
    specs::add(&mut program, &parsed.module);
    program
}

/// The answers to its statements, and how long that took.
fn answers(source: &str) -> (Vec<Verdict>, Duration) {
    let program = compile(source);
    let comp = specs::comp(&program, "Checkout");
    let prover = Prover::new(&program);
    let start = Instant::now();
    match prover.spec(comp, 0) {
        SpecAnswer::Answers(answers) => {
            let answers = answers.into_iter().map(|answer| answer.verdict);
            (answers.collect(), start.elapsed())
        }
        other => panic!("{other:?}"),
    }
}

/// The steps of the example against one of its statements after a change. The other one must be proved.
#[track_caller]
fn refuted(old: &str, new: &str, wrong: usize) -> Vec<String> {
    assert_eq!(SOURCE.matches(old).count(), 1, "{old}");
    let (answers, time) = answers(&SOURCE.replace(old, new));
    println!("{time:?}");
    for (index, answer) in answers.iter().enumerate() {
        assert_eq!(
            answer.is_proved(),
            index != wrong,
            "statement {index}: {answer}"
        );
    }
    let refutation = answers[wrong].refutation();
    refutation
        .unwrap_or_else(|| panic!("{}", answers[wrong]))
        .steps
        .clone()
}

#[test]
fn it_is_proved() {
    let (answers, time) = answers(SOURCE);
    println!("{time:?}");
    assert_eq!(answers.len(), 2);
    for answer in answers {
        assert!(answer.is_proved(), "{answer}");
    }
    let program = compile(SOURCE);
    let comp = specs::comp(&program, "Checkout");
    let graph = Prover::new(&program).states(comp, &program.comps[comp].specs[0].givens);
    println!("{}", graph.to_mermaid());
    assert!(graph.open.is_empty());
    assert_eq!(graph.states.len(), 4);
}

#[test]
fn without_another_try() {
    let note = "ErrorNote(message: e.message, on retry => pay())";
    let steps = refuted(note, "Text(e.message)", 0);
    assert_eq!(
        steps,
        [
            "click button \"Pay\"",
            "payments.charge answers .error(.offline)"
        ]
    );
}

#[test]
fn a_dead_end_after_an_error() {
    let steps = refuted("step = .failed(e)", "step = .paying", 0);
    assert_eq!(
        steps,
        [
            "click button \"Pay\"",
            "payments.charge answers .error(.offline)"
        ]
    );
}

#[test]
fn charging_from_the_wrong_state() {
    let steps = refuted(
        "Button(on click => done(order))",
        "Button(on click => pay())",
        1,
    );
    let [pay, answer, done] = &steps[..] else {
        panic!("{steps:?}");
    };
    assert_eq!(
        [&**pay, done],
        ["click button \"Pay\"", "click button \"Done\""]
    );
    // The number can be any text.
    assert!(
        answer.starts_with("payments.charge answers .ok(Order(number: "),
        "{answer}"
    );
}

#[test]
fn paying_twice() {
    // The button stays while the bank is asked.
    let steps = refuted(
        "        \"Talking to your bank…\"\n",
        "        \"Talking to your bank…\"\n        Button(on click => pay()) { \"Pay\" }\n",
        1,
    );
    assert_eq!(steps, ["click button \"Pay\"", "click button \"Pay\""]);
}
