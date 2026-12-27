//! What components can do over time.

mod flow;

use std::time::Instant;

use mosaic_ir::Program;
use mosaic_prove::answer::{Refutation, Verdict};
use mosaic_prove::prove::{Prover, SpecAnswer};
use mosaic_prove::states::{Graph, StepCause};

const CHECKOUT: &str = include_str!("flow/checkout.mos");
const CASES: &str = include_str!("flow/cases.mos");

/// The answers to all statements of the first `spec` of a component.
fn answers(program: &Program, name: &str) -> Vec<Verdict> {
    let comp = flow::comp(program, name);
    match Prover::new(program).spec(comp, 0) {
        SpecAnswer::Answers(answers) => answers.into_iter().map(|a| a.verdict).collect(),
        other => panic!("{other:?}"),
    }
}

fn graph(source: &str, name: &str) -> Graph {
    let program = flow::compile(source);
    let comp = flow::comp(&program, name);
    Prover::new(&program).states(comp, &program.comps[comp].specs[0].givens)
}

/// Replaces a part of `checkout.mos`.
fn with(changes: &[(&str, &str)]) -> String {
    let mut source = CHECKOUT.to_owned();
    for (old, new) in changes {
        assert!(source.contains(old), "{old}");
        source = source.replace(old, new);
    }
    source
}

/// The steps of the example against one statement of a changed checkout. The other statements must be proved.
#[track_caller]
fn refuted(changes: &[(&str, &str)], wrong: usize) -> Refutation {
    let program = flow::compile(&with(changes));
    let answers = answers(&program, "Checkout");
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
        .clone()
}

#[test]
fn a_checkout_is_proved() {
    let program = flow::compile(CHECKOUT);
    for answer in answers(&program, "Checkout") {
        assert!(answer.is_proved(), "{answer}");
    }
}

#[test]
fn a_checkout_without_another_try() {
    let button = "        Button(on click => pay()) { \"Try again\" }\n";
    let found = refuted(&[(button, "")], 0);
    assert_eq!(
        found.steps,
        [
            "click button \"Pay\"",
            "payments.charge answers .error(.offline)"
        ]
    );
}

#[test]
fn a_checkout_that_waits_for_ever_after_an_error() {
    let found = refuted(&[("step = .failed(e)", "step = .paying")], 0);
    assert_eq!(
        found.steps,
        [
            "click button \"Pay\"",
            "payments.charge answers .error(.offline)"
        ]
    );
}

#[test]
fn a_checkout_that_charges_from_the_wrong_state() {
    let done = "Button(on click => done(order)) { \"Done\" }";
    let again = "Button(on click => pay()) { \"Once more\" }";
    let found = refuted(&[(done, again)], 1);
    assert_eq!(
        found.steps,
        [
            "click button \"Pay\"",
            "payments.charge answers .ok(Order(number: \"a\"))",
            "click button \"Once more\"",
        ]
    );
}

/// The button stays while the bank is asked.
#[test]
fn a_checkout_that_charges_twice() {
    let button = "Button(on click => pay()) { \"Pay\" }";
    let row = "Row { \"Talking to your bank\" }";
    let found = refuted(&[(row, button)], 1);
    assert_eq!(
        found.steps,
        ["click button \"Pay\"", "click button \"Pay\""]
    );
}

/// The state is only changed when the answer is there. The two statements of the example don't notice, but one about two turns does.
#[test]
fn a_checkout_that_charges_twice_before_it_says_so() {
    let twice = "    assert forall t in self.transitions where t.calls(payments.charge) {
      forall u in self.transitions where u.calls(payments.charge) { u.from != t.to || u.from is failed }
    }
";
    let last = "      t.from is review || t.from is failed\n    }\n";
    let statement = (last, &*format!("{last}{twice}"));
    let program = flow::compile(&with(&[statement]));
    let answers = answers(&program, "Checkout");
    assert!(answers.iter().all(Verdict::is_proved), "{}", answers[2]);
    let late = [statement, ("    step = .paying\n", "")];
    let found = refuted(&late, 2);
    assert_eq!(
        found.steps,
        ["click button \"Pay\"", "click button \"Pay\""]
    );
}

/// The line of a statement, and the answer that is written behind it.
fn expected(source: &str, at: usize) -> (&str, &str) {
    let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = source[start..].lines().next().unwrap_or_default();
    line.rsplit_once("  // ").unwrap_or((line, "said"))
}

#[test]
fn cases_get_the_expected_answers() {
    let path = std::env::var("MOSAIC_PROVE_FILE");
    let other = path.map(|path| std::fs::read_to_string(path).expect("a file"));
    let source = other.as_deref().unwrap_or(CASES);
    let only = std::env::var("MOSAIC_PROVE_ONLY").unwrap_or_default();
    let program = flow::compile(source);
    let prover = Prover::new(&program);
    let (mut right, mut all, mut wrong) = (0, 0, Vec::new());
    for (id, comp) in program.comps.iter_enumerated() {
        if !comp.name.as_str().contains(&only) || comp.specs.is_empty() {
            continue;
        }
        let start = Instant::now();
        let SpecAnswer::Answers(answers) = prover.spec(id, 0) else {
            panic!("{}", comp.name)
        };
        println!("{}: {:?}", comp.name, start.elapsed());
        for answer in answers {
            let (statement, expected) = expected(source, answer.span.start as usize);
            all += 1;
            let is_right = answer.verdict.name() == expected.trim();
            right += u32::from(is_right);
            if !is_right || !only.is_empty() {
                let text = format!("{}: {}\n{}\n", comp.name, statement.trim(), answer.verdict);
                println!("{text}");
                if !is_right {
                    wrong.push(text);
                }
            }
        }
        if !only.is_empty() {
            println!("{}", prover.states(id, &comp.specs[0].givens).to_mermaid());
        }
    }
    println!("{right} of {all} as expected");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn a_graph_for_tools() {
    let graph = graph(CHECKOUT, "Checkout");
    assert!(graph.open.is_empty());
    let titles: Vec<_> = graph.states.iter().map(|state| state.title()).collect();
    assert_eq!(
        titles,
        [
            "step is .review",
            "step is .paying",
            "step is .paid",
            "step is .failed"
        ]
    );
    assert_eq!(graph.starts, [0]);
    let paying = &graph.states[1];
    assert_eq!(paying.waits.len(), 1);
    assert_eq!(paying.waits[0].what, "payments.charge");
    let find = |from: usize, to: usize| {
        let mut steps = graph.steps.iter();
        steps.find(move |step| (step.from, step.to) == (from, to))
    };
    let pay = find(0, 1).expect("paying");
    assert!(pay.certain);
    assert_eq!(pay.calls, ["payments.charge"]);
    assert!(pay.at_once.is_empty());
    assert!(
        matches!(&pay.cause, StepCause::Event { .. }),
        "{:?}",
        pay.cause
    );
    let early = find(0, 2).expect("an answer at once");
    assert_eq!(early.at_once, ["payments.charge"]);
    let declined = find(1, 3).expect("an answer");
    assert_eq!(declined.answers, [".error"]);
    assert_eq!(declined.cause, StepCause::Answer("payments.charge".into()));
    assert!(find(2, 0).is_none() && find(3, 0).is_none());
    let done = find(2, 2).expect("an event");
    assert_eq!(done.emits, ["done"]);

    let mermaid = graph.to_mermaid();
    assert!(mermaid.starts_with("stateDiagram-v2\n"), "{mermaid}");
    assert!(mermaid.contains("  [*] --> s0\n"), "{mermaid}");
    assert!(
        mermaid.contains("  s1 --> s2 : payments.charge answers .ok\n"),
        "{mermaid}"
    );
    let dot = graph.to_dot();
    assert!(dot.starts_with("digraph \"Checkout\" {\n"), "{dot}");
    assert!(
        dot.contains("  s1 -> s2 [label=\"payments.charge answers .ok\"];\n"),
        "{dot}"
    );
    let json = graph.to_json().to_string();
    assert!(json.contains("\"component\":\"Checkout\""), "{json}");
    assert!(json.contains("\"at_once\":[\"payments.charge\"]"), "{json}");
}

/// "Undo" calls a function that nobody follows, so there may be more states than those that were found. One that only computes hides nothing.
#[test]
fn a_function_that_is_kept_makes_the_graph_open() {
    let counter = |state: &str, keeps: &str, calls: &str| {
        let source = format!(
            "component Counter {{
  state count = 0
  state {state}
  Column {{
    Button(on click {{ if count < 9 {{ count += 1 }}; {keeps} }}) {{ \"Add\" }}
    Button(on click {{ {calls} }}) {{ \"Undo\" }}
  }}
  spec {{ assert count >= 0 }}
}}"
        );
        let open = graph(&source, "Counter").open;
        open.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let undo = "undo: () -> void = () => {}";
    let given = counter(undo, "undo = () => { count = -5 }", "undo()");
    assert_eq!(given.len(), 1, "{given:?}");
    assert!(
        given[0].contains("a function that is given away"),
        "{given:?}"
    );
    let next = "next: (int) -> int = n => n + 1";
    let computes = counter(
        next,
        "next = n => n + 2",
        "if next(count) >= 0 && next(count) <= 9 { count = next(count) }",
    );
    assert!(computes.is_empty(), "{computes:?}");
}

#[test]
#[ignore = "only shows something"]
fn show() {
    let path = std::env::var("MOSAIC_PROVE_FILE").expect("a file");
    let source = std::fs::read_to_string(path).unwrap();
    let program = flow::compile(&source);
    let prover = Prover::new(&program);
    for (id, comp) in program.comps.iter_enumerated() {
        for (index, spec) in comp.specs.iter().enumerate() {
            let start = Instant::now();
            let graph = prover.states(id, &spec.givens);
            println!("{}", graph.to_mermaid());
            let open: Vec<_> = graph.open.iter().map(ToString::to_string).collect();
            println!("open: {open:?}");
            let (states, steps) = (graph.states.len(), graph.steps.len());
            println!("{states} states, {steps} steps in {:?}", start.elapsed());
            let start = Instant::now();
            match prover.spec(id, index) {
                SpecAnswer::Answers(answers) => {
                    for answer in answers {
                        let span = answer.span;
                        let text = &source[span.start as usize..span.end as usize];
                        println!("{text}\n=> {}\n", answer.verdict);
                    }
                }
                other => println!("{other:?}"),
            }
            println!("answers in {:?}", start.elapsed());
        }
    }
}
