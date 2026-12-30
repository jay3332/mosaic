//! Changes one file of a whole package, in the way that people change programs: arguments, members, statements and words are
//! left out, doubled, or stand in each other's place. The checker finds an answer for all of it, soon, and what it says fits.
//!
//! `ROUNDS=20000 SEED=7 cargo test --release -p mosaic_check --test random_packages` looks further, `ONLY=sqlime` in one package,
//! and `FIXES=1` applies each fix that is certain and tells how many of them don't help.

mod common;

use std::collections::BTreeMap;
use std::ops::Range;
use std::panic::AssertUnwindSafe;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::changes::{changed, difference, packages};
use common::dice::{Dice, number};
use common::sound;
use mosaic_base::{Diagnostic, FileId, Fix, FixStatus, Span};
use mosaic_check::{Project, check, load};

/// Checking a changed package never takes longer than this.
const LIMIT: Duration = Duration::from_secs(20);

/// What is wrong with the answer for a project.
fn examine(project: &Project) -> Result<Vec<Diagnostic>, String> {
    let start = Instant::now();
    let checked = check(project);
    let took = start.elapsed();
    if took > LIMIT {
        return Err(format!("it took {took:?}"));
    }
    let sources = project.sources();
    for d in &checked.diagnostics {
        let spans = std::iter::once(d.span)
            .chain(d.labels.iter().map(|l| l.span))
            .chain(d.fixes.iter().flat_map(|f| &f.edits).map(|e| e.span));
        for span in spans {
            let text = &sources.file(span.file).text;
            if text.get(span.start as usize..span.end as usize).is_none() {
                return Err(format!("{} has a place that doesn't exist", d.code));
            }
        }
        mosaic_base::render::text(sources, d, false);
    }
    if !checked.diagnostics.iter().any(Diagnostic::is_error) {
        let problems = sound(checked.program);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
    }
    Ok(checked.diagnostics)
}

/// The text of a file after a fix that only changes this file, and where what it wrote is then.
fn fixed(text: &str, file: FileId, fix: &Fix) -> Option<(String, Vec<Range<usize>>)> {
    let mut edits: Vec<_> = fix.edits.iter().collect();
    edits.sort_by_key(|e| (e.span.start, e.span.end));
    let (mut out, mut at, mut places) = (String::new(), 0, Vec::new());
    for edit in edits {
        let (start, end) = (edit.span.start as usize, edit.span.end as usize);
        if edit.span.file != file || start < at {
            return None;
        }
        out += &text[at..start];
        let new = out.len();
        out += &edit.text;
        places.push(new..out.len());
        at = end;
    }
    out += &text[at..];
    Some((out, places))
}

/// Whether a fix that is certain leaves its mistake, or makes a new one where it changed something.
fn helps(
    project: &mut Project,
    file: FileId,
    d: &Diagnostic,
    fix: &Fix,
    before: &[Diagnostic],
) -> Option<String> {
    let text = project.sources().file(file).text.to_string();
    let (new, places) = fixed(&text, file, fix)?;
    if new.contains('…') {
        return None;
    }
    project.set_file(file, new);
    let after = check(project).diagnostics;
    let count = |all: &[Diagnostic]| all.iter().filter(|other| other.code == d.code).count();
    let is_at = |span: &Span| {
        let (start, end) = (span.start as usize, span.end as usize);
        span.file == file && places.iter().any(|p| start < p.end && p.start < end)
    };
    let new = after
        .iter()
        .find(|a| a.is_error() && is_at(&a.span) && !before.iter().any(|b| b.code == a.code));
    let problem = if count(&after) >= count(before) {
        Some(format!("{} stays after `{}`", d.code, fix.title))
    } else {
        new.map(|new| {
            format!(
                "{} becomes {} (`{}`) by `{}`",
                d.code, new.code, new.message, fix.title
            )
        })
    };
    project.set_file(file, text);
    problem
}

#[test]
fn changes_in_packages() {
    let (rounds, seed) = (number("ROUNDS", 200), number("SEED", 1));
    let with_fixes = number("FIXES", 0) == 1;
    let packages = packages();
    assert!(!packages.is_empty());
    let failed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let fixes: Mutex<BTreeMap<String, (usize, String)>> = Mutex::new(BTreeMap::new());
    let slowest: Mutex<(Duration, String)> = Mutex::default();
    let threads = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (packages, failed, fixes, slowest) = (&packages, &failed, &fixes, &slowest);
            scope.spawn(move || {
                let mut last: Option<(usize, Project, Vec<FileId>)> = None;
                for round in (thread..rounds).step_by(threads as usize) {
                    let mut dice = Dice::new(seed << 32 | round);
                    // Loading takes longer than checking, so some rounds in a row are about the same package.
                    let number = (round / threads / 16 * threads + thread) as usize;
                    let number = Dice::new(seed << 32 | number as u64).below(packages.len());
                    if last.as_ref().is_none_or(|(n, ..)| *n != number) {
                        let project = load(&packages[number]).project;
                        let files = project.files().filter(|f| !project.is_std(*f)).collect();
                        last = Some((number, project, files));
                    }
                    let (_, project, own) = last.as_mut().expect("it is there now");
                    let of_std = dice.one_in(12);
                    let files: Vec<FileId> = match of_std {
                        true => project.files().filter(|f| project.is_std(*f)).collect(),
                        false => own.clone(),
                    };
                    let Some(file) = dice.pick(&files).copied() else {
                        continue;
                    };
                    let text = project.sources().file(file).text.to_string();
                    let new = changed(&text, &mut dice);
                    let path = project.sources().file(file).path.clone();
                    project.set_file(file, new.clone());
                    let start = Instant::now();
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| examine(project)));
                    let took = start.elapsed();
                    if took > slowest.lock().unwrap().0 {
                        *slowest.lock().unwrap() = (took, format!("round {round}, {path}"));
                    }
                    let problem = match result {
                        Ok(Ok(found)) => {
                            if with_fixes && !of_std && found.len() <= 6 {
                                for d in &found {
                                    let sure =
                                        d.fixes.iter().filter(|f| f.status == FixStatus::Certain);
                                    for fix in sure.filter(|_| d.span.file == file) {
                                        if let Some(problem) = helps(project, file, d, fix, &found)
                                        {
                                            let shown = mosaic_base::render::text(
                                                project.sources(),
                                                d,
                                                false,
                                            );
                                            let mut all = fixes.lock().unwrap();
                                            let entry = all.entry(problem).or_insert((0, shown));
                                            entry.0 += 1;
                                        }
                                    }
                                }
                            }
                            None
                        }
                        Ok(Err(problem)) => Some(problem),
                        Err(panic) => {
                            let text = panic.downcast_ref::<String>().cloned();
                            let text = text
                                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
                            Some(format!("panic: {}", text.unwrap_or_default()))
                        }
                    };
                    project.set_file(file, text.clone());
                    if let Some(problem) = problem {
                        let shown = difference(&text, &new);
                        let mut failed = failed.lock().unwrap();
                        failed.push(format!("== round {round}, {path}: {problem}\n{shown}"));
                    }
                }
            });
        }
    });
    let _ = std::panic::take_hook();
    let (took, of) = slowest.into_inner().unwrap();
    println!("the slowest took {took:?}: {of}");
    for (problem, (times, shown)) in fixes.into_inner().unwrap() {
        println!("{times} times: {problem}\n{shown}");
    }
    let failed = failed.into_inner().unwrap();
    assert!(
        failed.is_empty(),
        "{} failed\n{}",
        failed.len(),
        failed[..failed.len().min(8)].join("\n")
    );
}
