//! Comparing the parser with the productions of the specification.

use std::fmt::Write;
use std::panic::catch_unwind;
use std::time::Instant;

use super::Options;
use super::run::{Tally, quietly};
use crate::compare::Finding;
use crate::compare::parts::panicked;
use crate::compare::syntax::agrees;
use crate::grammar::{Grammar, Writer, damaged, examples};
use crate::make;
use crate::rng::Rng;
use crate::shrink::{Limits, text as texts};

/// Tries many texts: some written from the productions, some that are programs with a little damage.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let grammar = Grammar::default();
    let writer = Writer::new(&grammar);
    let mut sources = examples();
    let small = make::Settings { size: 1, depth: 2, ..o.set };
    sources.extend((0..60).map(|seed| if seed % 2 == 0 { make::pure(seed, small) } else { make::interface(seed, small) }.source()));
    let mut tally = Tally::default();
    let (mut length, mut right) = (0, 0);
    let mut answers = String::new();
    let look = |text: &str| match catch_unwind(|| agrees(&grammar, text)) {
        Ok(result) => result.err(),
        Err(panic) => Some(panicked(&*panic)),
    };
    for seed in o.from..o.from + o.count {
        let mut rng = Rng::new(seed);
        let mut text = match rng.below(4) {
            0 => writer.text("Module", o.set.size as usize * 20, &mut rng),
            _ => rng.pick(&sources).clone(),
        };
        if rng.chance(90) {
            text = damaged(&text, &mut rng);
        }
        length += text.len();
        let own = grammar.accepts(&text);
        right += u64::from(own.is_ok());
        if let Some(folder) = &o.write {
            std::fs::write(format!("{folder}/{seed}.mos"), &text).map_err(|e| e.to_string())?;
            let wrong = own.err().map_or(String::new(), |wrong| {
                let before = &text[..wrong.at];
                let line = before.rfind('\n').map_or(0, |at| at + 1);
                format!(":{}:{}: {}", before.matches('\n').count() + 1, before[line..].chars().count() + 1, wrong.code)
            });
            _ = writeln!(answers, "{seed}.mos{wrong}");
        }
        if let Some(found) = look(&text) {
            let is_new = tally.is_new(&found.kind);
            let found = if o.shrink && is_new {
                let kind = found.kind.clone();
                quietly(|| {
                    let mut fails = |tries: &[String]| {
                        tries.iter().map(|text| look(text).is_some_and(|f| f.kind == kind)).collect()
                    };
                    let small = texts::shrink(&text, Limits::default(), &mut fails);
                    look(&small).unwrap_or(Finding { detail: small, ..found })
                })
            } else {
                found
            };
            tally.add(seed, found);
        }
    }
    if let Some(folder) = &o.write {
        // For comparing it with what `spec/check_grammar.py` says about the same files.
        std::fs::write(format!("{folder}/answers.txt"), answers).map_err(|e| e.to_string())?;
    }
    println!("{} texts in {:.1?}: {length} bytes, {right} of them programs", o.count, start.elapsed());
    tally.show(o, |_, _| {});
    Ok(tally.is_empty())
}
