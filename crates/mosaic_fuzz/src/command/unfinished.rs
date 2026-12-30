//! Programs that aren't finished.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::run::Tally;
use super::{Options, chosen};
use crate::caught::{each, quietly};
use crate::compare::Finding;
use crate::compare::parts::TOGETHER;
use crate::shrink::{Limits, text};
use crate::unfinished::look::Looker;
use crate::unfinished::{USUAL, Unfinished, Written, read};

/// The programs in the paths behind some words, or in the usual folders.
fn programs(o: &Options, behind: usize) -> Result<Vec<Written>, String> {
    let mut paths: Vec<PathBuf> = o.words.iter().skip(behind).map(PathBuf::from).collect();
    if let Some(path) = paths.iter().find(|path| !path.exists()) {
        return Err(format!("there is no {}", path.display()));
    }
    if paths.is_empty() {
        paths.extend(USUAL.map(PathBuf::from));
    }
    let found = read(&paths).map_err(|error| error.to_string())?;
    if found.is_empty() {
        return Err("there are no programs here: name a folder, or go to the repository".into());
    }
    Ok(found)
}

fn looker(o: &Options) -> Result<Looker, String> {
    Looker::new(&o.parts, Duration::from_secs(o.within))
}

/// Looks at many. Says whether all is well.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let all = programs(o, 2)?;
    let mut looker = looker(o)?;
    let mut tally = Tally::default();
    let mut length = 0;
    let seeds: Vec<u64> = (o.from..o.from + o.count).collect();
    quietly(|| {
        for seeds in seeds.chunks(TOGETHER) {
            let made: Vec<Unfinished> = seeds.iter().map(|s| Unfinished::new(&all, *s)).collect();
            length += made.iter().map(|one| one.text.len()).sum::<usize>();
            for (seed, one) in seeds.iter().zip(&made) {
                o.write(&format!("{seed}.mos"), &one.text)?;
            }
            if looker.has("together") {
                let look = |some: &[&Unfinished]| {
                    let texts: Vec<&str> = some.iter().map(|one| one.text.as_str()).collect();
                    // Whatever isn't a panic is said about the first.
                    let mut found = vec![None; some.len()];
                    found[0] = looker.together(&texts);
                    found
                };
                let some: Vec<&Unfinished> = made.iter().collect();
                let found = each(&some, look, Some, |one| one.text.clone());
                for (seed, finding) in seeds.iter().zip(found) {
                    (finding.into_iter()).for_each(|finding| tally.add(*seed, finding));
                }
            }
            for (seed, one) in seeds.iter().zip(&made) {
                for finding in looker.alone(&one.text, &one.places(*seed)) {
                    let detail = format!(
                        "{}\n{}: {}\n{}",
                        finding.detail, one.name, one.way, one.text
                    );
                    tally.add(*seed, Finding { detail, ..finding });
                }
            }
        }
        Ok::<(), String>(())
    })?;
    println!(
        "{} unfinished programs of {} in {:.1?}: {length} bytes",
        o.count,
        all.len(),
        start.elapsed()
    );
    let mut result = Ok(());
    tally.show(o, |kind, seed| {
        if o.shrink {
            result = result.clone().and(small(o, &all, seed, kind));
        }
    });
    result.map(|()| tally.is_empty())
}

/// Shows one, and what is wrong with it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (_, seed) = chosen(o)?;
    let one = Unfinished::new(&programs(o, 3)?, seed);
    println!("// {}: {}\n{}", one.name, one.way, one.text);
    for finding in looks(&mut looker(o)?, &one.text, &one.places(seed)) {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

/// Makes one small, for each thing that is wrong with it.
pub(super) fn shrink(o: &Options) -> Result<(), String> {
    let (_, seed) = chosen(o)?;
    let all = programs(o, 3)?;
    let one = Unfinished::new(&all, seed);
    let found = looks(&mut looker(o)?, &one.text, &one.places(seed));
    let kinds = found.iter().map(|finding| finding.kind.as_str());
    kinds
        .filter(|kind| kind.contains(&o.kind))
        .try_for_each(|kind| small(o, &all, seed, kind))
}

/// Everything that is wrong with one text.
fn looks(looker: &mut Looker, text: &str, places: &[usize]) -> Vec<Finding> {
    let mut found = Vec::new();
    if looker.has("together") {
        let look = |_: &[&str]| vec![looker.together(&[text])];
        found.extend(each(&[text], look, Some, |_| String::new()).remove(0));
    }
    found.extend(looker.alone(text, places));
    found
}

fn small(o: &Options, all: &[Written], seed: u64, kind: &str) -> Result<(), String> {
    let one = Unfinished::new(all, seed);
    let mut looker = looker(o)?;
    let mut has = |text: &str| {
        // A smaller one has other places. So the editor asks everywhere, as far as that doesn't take too long.
        let step = text.len() / 40 + 1;
        let places = (0..=text.len()).step_by(step);
        let places: Vec<usize> = places.filter(|at| text.is_char_boundary(*at)).collect();
        quietly(|| looks(&mut looker, text, &places))
            .iter()
            .any(|f| f.kind == kind)
    };
    if !has(&one.text) {
        println!("---- {kind}\nnot alone, or not at other places");
        return Ok(());
    }
    let mut fails = |texts: &[String]| texts.iter().map(|text| has(text)).collect();
    let small = text::shrink(&one.text, Limits::default(), &mut fails);
    println!("---- {kind}\n{small}");
    Ok(())
}
