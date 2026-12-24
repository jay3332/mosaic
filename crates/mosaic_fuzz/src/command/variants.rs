//! Programs with one mistake, and programs in two forms.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use super::run::{Tally, quietly};
use super::{Options, chosen};
use crate::change::WAYS;
use crate::compare::Finding;
use crate::compare::mistakes::mistakes;
use crate::compare::parts::{TOGETHER, panicked, same};
use crate::make::{self, Case, Settings};
use crate::mistake::changes::BREAKS;
use crate::mistake::{Finder, Mistake, Rule, rules};
use crate::rng::Rng;
use crate::shrink::Limits;

/// A right program for a seed, with an interface or without.
fn base(seed: u64, set: Settings) -> Case {
    if seed.is_multiple_of(2) { make::pure(seed, set) } else { make::interface(seed, set) }
}

/// The program with one mistake, which the seed chooses. Nothing if it has no place for it.
fn mistake(case: &Case, seed: u64, all: &[Rule]) -> Option<Mistake> {
    let mut rng = Rng::new(seed ^ 0x6d69_7374);
    if rng.chance(35) {
        return rng.pick(&BREAKS).change(case, &mut rng);
    }
    let rule = rng.pick(all);
    if rule.finder == Finder::Checker { rule.within(case, &mut rng) } else { None }
}

/// Another form of a program, and how it was made. The seed chooses the way.
fn changed(case: &Case, seed: u64) -> Option<(Case, &'static str)> {
    let mut rng = Rng::new(seed ^ 0x6368_616e);
    let way = *rng.pick(&WAYS);
    way.change(case, &mut rng).map(|new| (new, way.name()))
}

fn judged(all: &[Mistake]) -> Vec<Option<Finding>> {
    let one = |mistake: &Mistake| {
        let found = catch_unwind(AssertUnwindSafe(|| mistakes(std::slice::from_ref(mistake)).remove(0)));
        found.unwrap_or_else(|panic| {
            let why = panicked(&*panic);
            let source = mistake.wrong.iter().map(|f| f.text.as_str()).collect::<Vec<_>>().join("\n");
            Some(Finding { kind: format!("mistake {}: {}", mistake.code, why.kind), detail: format!("{source}\n{}", why.detail) })
        })
    };
    // If the checker panics for one, all are looked at alone.
    catch_unwind(AssertUnwindSafe(|| mistakes(all))).unwrap_or_else(|_| all.iter().map(one).collect())
}

/// Tries the texts of all rules without anything around them.
pub(super) fn rules_alone(o: &Options) -> bool {
    let start = Instant::now();
    let code = o.words.get(1).map_or("", String::as_str);
    let all: Vec<Mistake> =
        rules().iter().filter(|r| r.finder == Finder::Checker && r.code.starts_with(code)).map(Rule::alone).collect();
    let mut tally = Tally::default();
    quietly(|| {
        for (i, group) in all.chunks(TOGETHER).enumerate() {
            for (j, finding) in judged(group).into_iter().enumerate() {
                if let Some(finding) = finding {
                    tally.add((i * TOGETHER + j) as u64, finding);
                }
            }
        }
    });
    println!("{} rules in {:.1?}", all.len(), start.elapsed());
    tally.show(o, |_, _| ());
    tally.is_empty()
}

/// Many programs with mistakes, or in two forms.
pub(super) fn run(o: &Options) -> bool {
    let start = Instant::now();
    let mut tally = Tally::default();
    let mut tried = 0;
    let all = rules();
    let mut waiting: Vec<(u64, Mistake)> = Vec::new();
    quietly(|| {
        for seed in o.from..o.from + o.count {
            let result = catch_unwind(AssertUnwindSafe(|| {
                if o.words[1] == "changed" {
                    let old = base(seed, o.set);
                    let (new, way) = changed(&old, seed)?;
                    tried += 1;
                    return same(&old, &new, way);
                }
                waiting.extend(mistake(&base(seed, o.set), seed, &all).map(|m| (seed, m)));
                None
            }));
            if let Some(finding) = result.unwrap_or_else(|panic| Some(panicked(&*panic))) {
                tally.add(seed, finding);
            }
            if waiting.len() < TOGETHER && seed + 1 < o.from + o.count {
                continue;
            }
            let (seeds, group): (Vec<u64>, Vec<Mistake>) = waiting.drain(..).unzip();
            tried += group.len();
            for (seed, finding) in seeds.into_iter().zip(judged(&group)) {
                finding.into_iter().for_each(|finding| tally.add(seed, finding));
            }
        }
    });
    println!("{tried} of {} programs in {:.1?}", o.count, start.elapsed());
    tally.show(o, |_, _| ());
    tally.is_empty()
}

/// Writes the program that the seed makes of a right one, and what is wrong about it.
fn shown(kind: &str, case: &Case, seed: u64) -> Result<Option<Finding>, String> {
    if kind == "changed" {
        let (new, way) = changed(case, seed).ok_or("this program can't be changed in the way that was chosen")?;
        println!("{}\n// changed: {way}\n\n{}", case.source(), new.source());
        return Ok(same(case, &new, way));
    }
    let mistake = mistake(case, seed, &rules()).ok_or("this program has no place for the mistake that was chosen")?;
    for file in &mistake.wrong {
        println!("// {}: {} at {:?}\n{}", file.path, mistake.code, file.marks, file.text);
    }
    Ok(judged(&[mistake]).remove(0))
}

/// Shows one of them with what is wrong about it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    if let Some(finding) = shown(kind, &base(seed, o.set), seed)? {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

/// Makes the right program small from which one of them was made, so that the same is wrong.
pub(super) fn shrink(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    let all = rules();
    let look = |cases: &[Case]| -> Vec<Option<Finding>> {
        if kind == "changed" {
            let one = |case: &Case| changed(case, seed).and_then(|(new, way)| same(case, &new, way));
            return cases.iter().map(|case| catch_unwind(|| one(case)).unwrap_or_else(|panic| Some(panicked(&*panic)))).collect();
        }
        let made: Vec<Option<Mistake>> =
            cases.iter().map(|case| catch_unwind(|| mistake(case, seed, &all)).ok().flatten()).collect();
        let mut found = judged(&made.iter().flatten().cloned().collect::<Vec<_>>()).into_iter();
        made.iter().map(|made| made.as_ref().and_then(|_| found.next().flatten())).collect()
    };
    let small = quietly(|| {
        let case = base(seed, o.set);
        let found = look(std::slice::from_ref(&case)).remove(0).ok_or("nothing is wrong with this program")?;
        let mut fails =
            |cases: &[Case]| look(cases).iter().map(|f| f.as_ref().is_some_and(|f| f.kind == found.kind)).collect();
        Ok::<_, String>(crate::shrink::shrink(case, Limits::default(), &mut fails))
    })?;
    if let Some(finding) = shown(kind, &small, seed)? {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}
