//! What the prover says about components.
//!
//! The components are in `cases/`. Behind each statement there is a comment with the answer that it should get.

#![allow(missing_docs)]

mod small;

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use mosaic_ir::CompId;
use mosaic_prove::answer::{Answer, Shown, Verdict};
use mosaic_prove::prove::{Prover, SpecAnswer};
use small::cases::{FILES, own_comps};

/// The statement and the answer that is written behind it.
fn expected<'a>(source: &'a str, answer: &Answer) -> (&'a str, &'a str) {
    line_at(source, answer.span.start as usize)
}

fn line_at(source: &str, at: usize) -> (&str, &str) {
    let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = source[start..].lines().next().unwrap_or_default();
    let (statement, comment) = line.rsplit_once("//").unwrap_or((line, "said"));
    (statement.trim(), comment.trim())
}

/// The sources to look at: another file if `MOSAIC_PROVE_FILE` names one.
fn sources() -> Vec<(String, String)> {
    if let Some(path) = std::env::var_os("MOSAIC_PROVE_FILE") {
        let source = std::fs::read_to_string(path).expect("a file");
        return vec![("file".into(), source)];
    }
    let own = FILES.map(|(name, source)| (name.into(), source.into()));
    own.into()
}

/// How long this thread has been running. What else the machine does matters less for this than for the time.
fn at_work() -> Duration {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let known = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let nanos = known.and_then(|text| text.split(' ').next()?.parse().ok());
    nanos.map_or_else(|| START.elapsed(), Duration::from_nanos)
}

/// Says how long every statement takes.
fn each(source: &str, prover: &Prover<'_>, comp: CompId, index: usize) {
    let spec = &prover.program.comps[comp].specs[index];
    for statement in &spec.asserts {
        let (text, expected) = line_at(source, statement.expr.span.start as usize);
        println!("{}: {text}", prover.program.comps[comp].name);
        let start = at_work();
        let verdict = prover.statement(comp, &spec.givens, statement);
        let time = at_work() - start;
        println!("  {}, not {expected}, {time:?}", verdict.name());
        println!("{verdict}\n");
    }
}

#[test]
fn cases_get_the_expected_answers() {
    let only = std::env::var("MOSAIC_PROVE_ONLY").unwrap_or_default();
    let (mut right, mut all, mut wrong) = (0, 0, Vec::new());
    let mut slowest: Vec<(Duration, String)> = Vec::new();
    for (file, source) in &sources() {
        let program = small::compile(source);
        let prover = Prover::new(&program);
        for comp in own_comps(&program) {
            let name = program.comps[comp].name;
            if !format!("{file}.{name}").contains(&only) {
                continue;
            }
            for index in 0..program.comps[comp].specs.len() {
                if std::env::var_os("MOSAIC_PROVE_EACH").is_some() {
                    each(source, &prover, comp, index);
                    continue;
                }
                let start = at_work();
                let answer = prover.spec(comp, index);
                let time = at_work() - start;
                slowest.push((time, format!("{file}.{name}")));
                if !only.is_empty() {
                    println!("{file}.{name}, spec {index}: {time:?}\n");
                }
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
    // The text is one that a person could have written, and its width is the one that this text needs.
    let [width, title, needs] = &example.inputs[..] else {
        panic!("{:?}", example.inputs)
    };
    assert_eq!((&*width.path, &*title.path), ("self.width", "title"));
    let Shown::Text(text) = &title.value else {
        panic!("{:?}", title.value)
    };
    assert!(text.len() > 8 && text.contains(' '), "{text}");
    assert_eq!(needs.path, format!("width of {text:?}"));
}
