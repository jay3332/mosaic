//! Asks the prover about both components of a pair.

use std::fmt;

use mosaic_check::{Project, check};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::prove::{Prover, SpecAnswer};

use super::{COMMON, Pair};
use crate::compare::Finding;
use crate::compare::check::with_imports;

/// What was found out about pairs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Count {
    /// How many statements there were.
    pub statements: u64,
    /// How many of them have an answer for the component with the value.
    pub answered: u64,
}

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            statements,
            answered,
        } = self;
        writeln!(f, "{answered} of {statements} statements have an answer")
    }
}

/// The text of a program with both components.
pub fn source(pair: &Pair) -> String {
    format!("{COMMON}\n{}\n{}", pair.given, pair.literal)
}

/// Compares the answers about a pair.
pub fn judge(pair: &Pair, count: &mut Count) -> Vec<Finding> {
    let mut project = Project::new();
    let package = project.add_package("app", "app/");
    let source = source(pair);
    let text = with_imports(&project, &source);
    project.add_file(package, "main.mos", text);
    let checked = check(&project);
    if let Some(wrong) = checked.diagnostics.iter().find(|found| found.is_error()) {
        let kind = format!("the program is wrong: {}", wrong.code);
        return vec![Finding::new(kind, format!("{}\n{source}", wrong.message))];
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = match mono_with(checked.program, &options) {
        Ok(program) => program,
        Err(wrong) => return vec![Finding::new("the program doesn't end", wrong.message)],
    };
    let prover = Prover::new(&program);
    let answers = ["Given", "Literal"].map(|name| {
        let mut comps = program.comps.iter_enumerated();
        let found = comps.find(|(_, comp)| comp.name == name);
        prover.spec(found.expect("both are in the program").0, 0)
    });
    let [given, literal] = match answers {
        [SpecAnswer::Answers(given), SpecAnswer::Answers(literal)] => [given, literal],
        [given, literal] => {
            let detail = format!("{given:?}\n{literal:?}\n{source}");
            return vec![Finding::new(format!("no answer for {}", pair.kind), detail)];
        }
    };
    let mut findings = Vec::new();
    for (given, literal) in given.iter().zip(&literal) {
        let (given, literal) = (&given.verdict, &literal.verdict);
        count.statements += 1;
        count.answered += u64::from(literal.name() != "unknown");
        // To know more about a value than about the same constant is a pity, but only for the constant.
        if given.name() != literal.name() && literal.name() != "unknown" {
            let kind = format!(
                "{} instead of {} for {}",
                given.name(),
                literal.name(),
                pair.kind
            );
            findings.push(Finding::new(kind, format!("{given}\n{source}")));
        }
    }
    findings
}
