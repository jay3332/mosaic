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

/// A right program for a seed, with an interface or without.
fn base(seed: u64, set: Settings) -> Case {
    if seed.is_multiple_of(2) { make::pure(seed, set) } else { make::interface(seed, set) }
}

/// A program with one mistake for a seed. Nothing if the mistake that was chosen has no place in the program.
fn mistake(seed: u64, set: Settings, all: &[Rule]) -> Option<Mistake> {
    let case = base(seed, set);
    let mut rng = Rng::new(seed ^ 0x6d69_7374);
    if rng.chance(35) {
        return rng.pick(&BREAKS).change(&case, &mut rng);
    }
    let rule = rng.pick(all);
    if rule.finder == Finder::Checker { rule.within(&case, &mut rng) } else { None }
}

/// Two forms of a program for a seed, and how the second was made.
fn changed(seed: u64, set: Settings) -> Option<(Case, Case, &'static str)> {
    let case = base(seed, set);
    let mut rng = Rng::new(seed ^ 0x6368_616e);
    let way = *rng.pick(&WAYS);
    way.change(&case, &mut rng).map(|new| (case, new, way.name()))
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
                    let (old, new, way) = changed(seed, o.set)?;
                    tried += 1;
                    return same(&old, &new, way);
                }
                waiting.extend(mistake(seed, o.set, &all).map(|m| (seed, m)));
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

/// Shows one of them with what is wrong about it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    let finding = if kind == "changed" {
        let (old, new, way) = changed(seed, o.set).ok_or("this program can't be changed in the way that was chosen")?;
        println!("{}\n// changed: {way}\n\n{}", old.source(), new.source());
        same(&old, &new, way)
    } else {
        let mistake = mistake(seed, o.set, &rules()).ok_or("this program has no place for the mistake that was chosen")?;
        for file in &mistake.wrong {
            println!("// {}: {} at {:?}\n{}", file.path, mistake.code, file.marks, file.text);
        }
        judged(&[mistake]).remove(0)
    };
    if let Some(finding) = finding {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}
