//! What the prover says about components.
//!
//! The components are in `cases/`. Behind each statement there is a comment with the answer that it should get.

#![allow(missing_docs)]

mod small;

use std::time::{Duration, Instant};

use mosaic_prove::answer::{Answer, Verdict};
use mosaic_prove::prove::{Prover, SpecAnswer};
use small::cases::{FILES, own_comps};

/// The statement and the answer that is written behind it.
fn expected<'a>(source: &'a str, answer: &Answer) -> (&'a str, &'a str) {
    line_at(source, answer.span.start as usize)
}

fn line_at(source: &str, at: usize) -> (&str, &str) {
    let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = source[start..].lines().next().unwrap_or_default();
    let (statement, comment) = line.rsplit_once("//").expect("an answer behind it");
    (statement.trim(), comment.trim())
}

#[test]
fn cases_get_the_expected_answers() {
    let only = std::env::var("MOSAIC_PROVE_ONLY").unwrap_or_default();
    let (mut right, mut all, mut wrong) = (0, 0, Vec::new());
    let mut slowest: Vec<(Duration, String)> = Vec::new();
    for (file, source) in FILES {
        let program = small::compile(source);
        let prover = Prover::new(&program);
        for comp in own_comps(&program) {
            let name = program.comps[comp].name;
            if !format!("{file}.{name}").contains(&only) {
                continue;
            }
            for index in 0..program.comps[comp].specs.len() {
                let start = Instant::now();
                let answer = prover.spec(comp, index);
                slowest.push((start.elapsed(), format!("{file}.{name}")));
                match answer {
                    SpecAnswer::Answers(answers) => {
                        for answer in &answers {
                            let (statement, expected) = expected(source, answer);
                            all += 1;
                            if answer.verdict.name() == expected {
                                right += 1;
                                if !only.is_empty() {
                                    println!("{statement}\n{}\n", answer.verdict);
                                }
                                continue;
                            }
                            wrong.push(format!(
                                "{name}: {statement}\nshould be {expected}: {}\n",
                                answer.verdict
                            ));
                        }
                    }
                    other => {
                        all += 1;
                        let span = program.comps[comp].specs[index].asserts[0].expr.span;
                        let (statement, expected) = line_at(source, span.start as usize);
                        if expected == "contradiction" && matches!(other, SpecAnswer::Contradiction)
                        {
                            right += 1;
                        } else {
                            wrong.push(format!("{name}: {statement}: {other:?}"));
                        }
                    }
                }
            }
        }
    }
    slowest.sort();
    let total: Duration = slowest.iter().map(|(time, _)| *time).sum();
    println!("{right} of {all} as expected, {total:?}");
    for (time, name) in slowest.iter().rev().take(5) {
        println!("  {name}: {time:?}");
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The example that a person gets is small and complete.
#[test]
fn an_example_says_what_is_needed() {
    let source = r#"
component Row2 {
  property title: string
  property other: string
  Row(gap: 8px) {
    Box(width: 100px, min_width: 100px, height: 10px)
    Text(title, overflow: .clip)
  }
  spec {
    given self.width >= 320px
    assert forall t in self.texts { t.width >= t.natural_width }
  }
}
"#;
    let program = small::compile(source);
    let prover = Prover::new(&program);
    let SpecAnswer::Answers(answers) = prover.spec(small::comp(&program, "Row2"), 0) else {
        panic!("no answers")
    };
    let Verdict::Refuted(example) = &answers[0].verdict else {
        panic!("{}", answers[0].verdict)
    };
    println!("{}", answers[0].verdict);
    let inputs: Vec<_> = example.inputs.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(inputs, ["self.width", "title", "width of \"a\""]);
}

#[test]
fn debug() {
    let Ok(path) = std::env::var("MOSAIC_PROVE_FILE") else { return };
    let source = std::fs::read_to_string(path).unwrap();
    let program = small::compile(&source);
    if std::env::var("MOSAIC_PROVE_IR").is_ok() {
        println!("{}", mosaic_ir::print::program(&program));
    }
    let prover = Prover::new(&program);
    for comp in own_comps(&program) {
        for index in 0..program.comps[comp].specs.len() {
            let mut case = prover.case(comp, &program.comps[comp].specs[index].givens, 1);
            if std::env::var("MOSAIC_PROVE_FACTS").is_ok() {
                for fact in case.machine.g.cx.solver.facts() {
                    println!("  fact {fact:?}");
                }
                for (i, node) in case.machine.g.nodes.iter().enumerate() {
                    println!("  node {i} {:?} {:?} {:?}", node.kind, node.parent, node.when);
                }
                println!("  core {:?}", case.machine.g.cx.solver.check().name());
            }
            match prover.spec(comp, index) {
                SpecAnswer::Answers(answers) => {
                    for a in answers {
                        println!("{}\n{}\n", &source[a.span.start as usize..a.span.end as usize], a.verdict);
                    }
                }
                other => println!("{other:?}"),
            }
        }
    }
}
trait Name { fn name(&self) -> &'static str; }
impl<T> Name for mosaic_solver::Outcome<T> {
    fn name(&self) -> &'static str {
        match self { mosaic_solver::Outcome::Sat(_) => "sat", mosaic_solver::Outcome::Unsat(_) => "unsat", _ => "unknown" }
    }
}
