//! Programs with one mistake, and programs in two forms.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use super::run::{Tally, quietly};
use super::{Options, chosen};
use crate::change::changed;
use crate::compare::Finding;
use crate::compare::mistakes::mistakes;
use crate::compare::parts::{Pair, Parts, TOGETHER, panicked, same};
use crate::make::{Case, any};
use crate::mistake::{Finder, Mistake, Rule, mistake, rules};
use crate::shrink::Limits;

fn judged(all: &[Mistake]) -> Vec<Option<Finding>> {
    let one = |mistake: &Mistake| {
        let found = catch_unwind(AssertUnwindSafe(|| {
            mistakes(std::slice::from_ref(mistake)).remove(0)
        }));
        found.unwrap_or_else(|panic| {
            let why = panicked(&*panic);
            let source = mistake
                .wrong
                .iter()
                .map(|f| f.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            Some(Finding {
                kind: format!("mistake {}: {}", mistake.code, why.kind),
                detail: format!("{source}\n{}", why.detail),
            })
        })
    };
    // If the checker panics for one, all are looked at alone.
    catch_unwind(AssertUnwindSafe(|| mistakes(all)))
        .unwrap_or_else(|_| all.iter().map(one).collect())
}

/// Tries the texts of all rules without anything around them. Those that are open are only counted,
/// and named if they are kept by now.
pub(super) fn rules_alone(o: &Options) -> bool {
    let start = Instant::now();
    let code = o.words.get(1).map_or("", String::as_str);
    let (open, kept): (Vec<Rule>, Vec<Rule>) = (rules().into_iter())
        .filter(|r| r.finder == Finder::Checker && r.code.starts_with(code))
        .partition(|r| r.is_open);
    let found = |rules: &[Rule]| -> Vec<Option<Finding>> {
        let all: Vec<Mistake> = rules.iter().map(Rule::alone).collect();
        all.chunks(TOGETHER).flat_map(judged).collect()
    };
    let mut tally = Tally::default();
    quietly(|| {
        for (i, finding) in found(&kept).into_iter().enumerate() {
            finding.into_iter().for_each(|f| tally.add(i as u64, f));
        }
        for (rule, finding) in open.iter().zip(found(&open)) {
            if finding.is_none() {
                println!("{} is open, but the checker keeps it by now", rule.code);
            }
        }
    });
    println!(
        "{} rules in {:.1?}, and {} are open",
        kept.len(),
        start.elapsed(),
        open.len()
    );
    tally.show(o, |_, _| ());
    tally.is_empty()
}

/// Compares both forms of programs. If something panics for one, all are looked at alone.
fn compared(parts: &mut Parts, pairs: &[Pair]) -> Vec<Option<Finding>> {
    let mut look = |pairs: &[Pair]| {
        catch_unwind(AssertUnwindSafe(|| same(parts, pairs))).map_err(|p| panicked(&*p))
    };
    look(pairs).unwrap_or_else(|_| {
        let alone = pairs
            .iter()
            .map(|pair| match look(std::slice::from_ref(pair)) {
                Ok(mut found) => found.remove(0),
                Err(finding) => Some(finding),
            });
        alone.collect()
    })
}

/// A program and another form of it.
fn pair(old: Case, seed: u64) -> Option<Pair> {
    let (new, way) = changed(&old, seed)?;
    Some(Pair::new(old, new, way))
}

/// Many programs with mistakes, or in two forms.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let mut tally = Tally::default();
    let mut tried = 0;
    let all = rules();
    let mut parts = o.parts()?;
    let is_change = o.words[1] == "changed";
    let mut mistaken: Vec<(u64, Mistake)> = Vec::new();
    let mut pairs: Vec<(u64, Pair)> = Vec::new();
    quietly(|| {
        for seed in o.from..o.from + o.count {
            let made = catch_unwind(AssertUnwindSafe(|| {
                let case = any(seed, o.set);
                if is_change {
                    pairs.extend(pair(case, seed).map(|p| (seed, p)));
                } else {
                    mistaken.extend(mistake(&case, seed, &all).map(|m| (seed, m)));
                }
            }));
            if let Err(panic) = made {
                tally.add(seed, panicked(&*panic));
            }
            if mistaken.len() + pairs.len() < TOGETHER && seed + 1 < o.from + o.count {
                continue;
            }
            tried += mistaken.len() + pairs.len();
            let (seeds, found): (Vec<u64>, _) = if is_change {
                let (seeds, group): (_, Vec<Pair>) = pairs.drain(..).unzip();
                (seeds, compared(&mut parts, &group))
            } else {
                let (seeds, group): (_, Vec<Mistake>) = mistaken.drain(..).unzip();
                (seeds, judged(&group))
            };
            for (seed, finding) in seeds.into_iter().zip(found) {
                finding
                    .into_iter()
                    .for_each(|finding| tally.add(seed, finding));
            }
        }
    });
    println!("{tried} of {} programs in {:.1?}", o.count, start.elapsed());
    tally.show(o, |_, _| ());
    Ok(tally.is_empty())
}

/// Writes the program that the seed makes of a right one, and what is wrong about it.
fn shown(o: &Options, kind: &str, case: &Case, seed: u64) -> Result<Option<Finding>, String> {
    if kind == "changed" {
        let pair = pair(case.clone(), seed)
            .ok_or("this program can't be changed in the way that was chosen")?;
        let (old, new) = (pair.old.source(), pair.new.source());
        println!("{old}\n// changed: {}\n\n{new}", pair.way);
        return Ok(compared(&mut o.parts()?, &[pair]).remove(0));
    }
    let mistake = mistake(case, seed, &rules())
        .ok_or("this program has no place for the mistake that was chosen")?;
    for file in &mistake.wrong {
        println!(
            "// {}: {} at {:?}\n{}",
            file.path, mistake.code, file.marks, file.text
        );
    }
    Ok(judged(&[mistake]).remove(0))
}

/// Shows one of them with what is wrong about it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    if let Some(finding) = shown(o, kind, &any(seed, o.set), seed)? {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

/// Makes the right program small from which one of them was made, so that the same is wrong.
pub(super) fn shrink(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    let all = rules();
    let mut parts = o.parts()?;
    let mut look = |cases: &[Case]| -> Vec<Option<Finding>> {
        if kind == "changed" {
            let one = |case: &Case| match catch_unwind(|| pair(case.clone(), seed)) {
                Ok(pair) => compared(&mut parts, &[pair?]).remove(0),
                Err(panic) => Some(panicked(&*panic)),
            };
            return cases.iter().map(one).collect();
        }
        let made: Vec<Option<Mistake>> = cases
            .iter()
            .map(|case| catch_unwind(|| mistake(case, seed, &all)).ok().flatten())
            .collect();
        let mut found = judged(&made.iter().flatten().cloned().collect::<Vec<_>>()).into_iter();
        made.iter()
            .map(|made| made.as_ref().and_then(|_| found.next().flatten()))
            .collect()
    };
    let small = quietly(|| {
        let case = any(seed, o.set);
        let found = look(std::slice::from_ref(&case))
            .remove(0)
            .ok_or("nothing is wrong with this program")?;
        let mut fails = |cases: &[Case]| {
            look(cases)
                .iter()
                .map(|f| f.as_ref().is_some_and(|f| f.kind == found.kind))
                .collect()
        };
        Ok::<_, String>(crate::shrink::shrink(case, Limits::default(), &mut fails))
    })?;
    if let Some(finding) = shown(o, kind, &small, seed)? {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}
