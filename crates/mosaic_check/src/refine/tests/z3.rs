//! Random questions about whole `int`s, answered by Z3 through Python too.

use crate::left_out::left_out;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};

use super::random::{Maker, Random};
use super::*;
use crate::refine::term::{Arith, Node};

/// The value of a term in the language of Z3, and when it doesn't stop.
fn translate(terms: &Terms, term: Term) -> (String, String) {
    let kind = terms.kind(term);
    let part = |term: &Term| translate(terms, *term);
    let number = |value: i128| {
        if value < 0 {
            format!("(- {})", -value)
        } else {
            value.to_string()
        }
    };
    let ranged = |value: String, fine: String| {
        let (low, high) = kind.whole_range().unwrap();
        let fine = format!(
            "(and {fine} (<= {} {value}) (<= {value} {high}))",
            number(low)
        );
        (value, fine)
    };
    match terms.node(term) {
        Node::Bool(value) => (value.to_string(), "true".into()),
        Node::Whole(value) => (number(*value), "true".into()),
        Node::Name(_) => (terms.show(term), "true".into()),
        Node::Neg(a) => {
            let (a, fine) = part(a);
            ranged(format!("(- {a})"), fine)
        }
        Node::Arith(op, [a, b]) => {
            let ((a, fine_a), (b, fine_b)) = (part(a), part(b));
            let fine = format!("(and {fine_a} {fine_b})");
            // The division of Z3 rounds down, ours to 0.
            let quotient = format!("(ite (>= {a} 0) (div {a} {b}) (- (div (- {a}) {b})))");
            let value = match op {
                Arith::Add => format!("(+ {a} {b})"),
                Arith::Sub => format!("(- {a} {b})"),
                Arith::Mul => format!("(* {a} {b})"),
                Arith::Div => quotient,
                Arith::Rem => format!("(- {a} (* {b} {quotient}))"),
            };
            ranged(value, fine)
        }
        Node::Min([a, b]) | Node::Max([a, b]) => {
            let ((a, fine_a), (b, fine_b)) = (part(a), part(b));
            let how = if matches!(terms.node(term), Node::Min(_)) {
                "<="
            } else {
                ">="
            };
            (
                format!("(ite ({how} {a} {b}) {a} {b})"),
                format!("(and {fine_a} {fine_b})"),
            )
        }
        Node::Compare(how, [a, b]) => {
            let ((x, fine_a), (y, fine_b)) = (part(a), part(b));
            let value = if terms.kind(*a) == Kind::Bool {
                match how {
                    Compare::Eq => format!("(= {x} {y})"),
                    Compare::Ne => format!("(xor {x} {y})"),
                    Compare::Lt => format!("(and (not {x}) {y})"),
                    Compare::Le => format!("(=> {x} {y})"),
                    Compare::Gt => format!("(and {x} (not {y}))"),
                    Compare::Ge => format!("(=> {y} {x})"),
                }
            } else {
                match how {
                    Compare::Eq => format!("(= {x} {y})"),
                    Compare::Ne => format!("(not (= {x} {y}))"),
                    how => format!("({} {x} {y})", how.text()),
                }
            };
            (value, format!("(and {fine_a} {fine_b})"))
        }
        Node::Not(a) => {
            let (a, fine) = part(a);
            (format!("(not {a})"), fine)
        }
        Node::And([a, b]) => {
            let ((a, fine_a), (b, fine_b)) = (part(a), part(b));
            (
                format!("(and {a} {b})"),
                format!("(and {fine_a} (=> {a} {fine_b}))"),
            )
        }
        Node::Or([a, b]) => {
            let ((a, fine_a), (b, fine_b)) = (part(a), part(b));
            (
                format!("(or {a} {b})"),
                format!("(and {fine_a} (or {a} {fine_b}))"),
            )
        }
        Node::If([condition, then, other]) => {
            let ((c, fine_c), (a, fine_a), (b, fine_b)) =
                (part(condition), part(then), part(other));
            (
                format!("(ite {c} {a} {b})"),
                format!("(and {fine_c} (ite {c} {fine_a} {fine_b}))"),
            )
        }
        other => panic!("{other:?} isn't in these questions"),
    }
}

/// Reads questions separated by lines of `;;` from its input, and writes `unsat`, `sat` or `unknown` for each.
const SCRIPT: &str = "
import sys, z3
for question in sys.stdin.read().split(';;\\n'):
    solver = z3.Solver()
    solver.set('timeout', 20000)
    solver.from_string(question)
    print(solver.check())
";

/// The answers of Z3, or `None` where it isn't installed.
fn ask(questions: &str) -> Option<Vec<String>> {
    let mut child = Command::new("python3")
        .args(["-I", "-c", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Python ends early if there is no Z3.
    let written = child.stdin.take()?.write_all(questions.as_bytes());
    let output = child.wait_with_output().ok()?;
    if written.is_err() || !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.lines().map(str::to_owned).collect())
}

#[test]
fn answers_are_those_of_z3() {
    let mut random = Random(0x0123_4567_89ab_cdef);
    let mut questions = String::new();
    let mut answers = Vec::new();
    for _ in 0..600 {
        let mut at = Place::new();
        let names: Vec<Term> = ["a", "b", "c"].map(|name| at.name(name, INT)).to_vec();
        let mut maker = Maker {
            random: &mut random,
            terms: &mut at.terms,
            wholes: names,
            floats: Vec::new(),
            bools: Vec::new(),
            constants: vec![0, 1, 2, 7, 100, -1, -13, 60, 1_000_000, 2_147_483_647],
            kind: INT,
        };
        let mut facts = Vec::new();
        for _ in 0..1 + maker.random.below(5) {
            let condition = maker.truth(1);
            facts.push(condition);
            at.facts.assume(maker.terms, condition);
        }
        let goal = maker.truth(1);
        answers.push((follows(&mut at.terms, &at.facts, goal), at.terms.show(goal)));

        for name in ["a", "b", "c"] {
            writeln!(questions, "(declare-const {name} Int)").unwrap();
            writeln!(
                questions,
                "(assert (and (<= (- 2147483648) {name}) (<= {name} 2147483647)))"
            )
            .unwrap();
        }
        for fact in facts {
            let (value, fine) = translate(&at.terms, fact);
            writeln!(questions, "(assert (and {value} {fine}))").unwrap();
        }
        let (value, fine) = translate(&at.terms, goal);
        writeln!(questions, "(assert (not (and {value} {fine})))\n;;").unwrap();
    }
    questions.truncate(questions.len() - 3);
    let Some(theirs) = ask(&questions) else {
        left_out("python3 has no z3");
        return;
    };
    assert_eq!(theirs.len(), answers.len());
    let proved = answers.iter().filter(|(proved, _)| *proved).count();
    assert!((60..540).contains(&proved), "{proved} of 600 follow");
    for (at, ((ours, goal), theirs)) in answers.iter().zip(&theirs).enumerate() {
        match theirs.as_str() {
            "unsat" => assert!(ours, "question {at}: {goal} follows"),
            "sat" => assert!(!ours, "question {at}: {goal} doesn't follow"),
            _ => {}
        }
    }
}
