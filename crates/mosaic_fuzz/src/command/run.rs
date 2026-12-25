//! Writing right programs and comparing the parts with them.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use super::{Options, case, chosen};
use crate::compare::Finding;
use crate::compare::parts::{TOGETHER, panicked};
use crate::make::Case;

/// Findings of many programs, by kind: how many, and the first.
#[derive(Default)]
pub(super) struct Tally {
    found: BTreeMap<String, (u64, u64, String)>,
}

impl Tally {
    /// Counts a finding. The first of its kind is told at once, because a run can take hours.
    pub fn add(&mut self, seed: u64, finding: Finding) {
        if !self.found.contains_key(&finding.kind) {
            eprintln!("{seed}: {}", finding.kind);
        }
        self.found
            .entry(finding.kind)
            .or_insert((0, seed, finding.detail))
            .0 += 1;
    }

    /// Whether nothing of this kind was found yet.
    #[cfg(feature = "syntax")]
    pub fn is_new(&self, kind: &str) -> bool {
        !self.found.contains_key(kind)
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// Writes each kind with its first program, and calls the function for it.
    pub fn show(&self, o: &Options, mut each: impl FnMut(&str, u64)) {
        for (kind, (count, seed, detail)) in
            self.found.iter().filter(|(kind, _)| kind.contains(&o.kind))
        {
            let limit = if o.all { usize::MAX } else { 14 };
            let detail: String = detail
                .lines()
                .take(limit)
                .map(|l| format!("    {l}\n"))
                .collect();
            println!("{count} times, first with seed {seed}: {kind}\n{detail}");
            each(kind, *seed);
        }
    }
}

/// Runs something that may panic, without a message on the screen.
pub(super) fn quietly<T>(run: impl FnOnce() -> T) -> T {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = run();
    std::panic::set_hook(hook);
    result
}

/// Shows a small program for each kind of finding of a program.
fn show_shrunk(case: &Case, o: &Options) -> Result<(), String> {
    let mut parts = o.parts()?;
    quietly(|| {
        let mut look = |case: &Case| {
            let alone = AssertUnwindSafe(|| parts.compare(std::slice::from_ref(case)).remove(0));
            catch_unwind(alone).unwrap_or_else(|panic| vec![panicked(&*panic)])
        };
        for finding in look(case).iter().filter(|f| f.kind.contains(&o.kind)) {
            let start = Instant::now();
            let small = o.parts()?.shrink(case.clone(), &finding.kind);
            println!(
                "---- {} ({:.1?})\n{}",
                finding.kind,
                start.elapsed(),
                small.source()
            );
            #[cfg(feature = "interp")]
            if let (Some(folder), Some(right)) = (&o.save, crate::compare::expected(&small))
                && let Some(text) = crate::compare::corpus::Entry::written(&small.source(), &right)
            {
                let name: String = finding
                    .kind
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .take(60)
                    .collect();
                if let Err(error) =
                    std::fs::write(format!("{folder}/{}.mos", name.trim_matches('_')), text)
                {
                    println!("// it can't be saved: {error}");
                }
            }
            for finding in look(&small) {
                println!(
                    "// {}",
                    format!("{}\n{}", finding.kind, finding.detail).replace('\n', "\n// ")
                );
            }
        }
        Ok(())
    })
}

/// Makes one program small.
pub(super) fn shrink(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    show_shrunk(&case(kind, seed, o.set)?, o)
}

/// Shows one program.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (kind, seed) = chosen(o)?;
    let case = case(kind, seed, o.set)?;
    println!("{}", case.source());
    match &case.expected {
        Some((lines, end)) => {
            for line in lines {
                println!("// {}", line.replace('\n', "\n// "));
            }
            println!("// {end:?}");
        }
        None => println!("// nobody knows what it prints"),
    }
    for finding in o.parts()?.compare(&[case]).remove(0) {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

/// Writes many programs. Says whether all is well.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let kind = &o.words[1];
    case(kind, o.from, o.set)?;
    let start = Instant::now();
    let mut tally = Tally::default();
    let (mut lines, mut stops, mut known, mut length) = (0, 0, 0, 0);
    let mut parts = o.parts()?;
    let mut waiting: Vec<(u64, Case)> = Vec::new();
    for seed in o.from..o.from + o.count {
        match catch_unwind(|| case(kind, seed, o.set)) {
            Ok(case) => {
                let case = case?;
                if let Some((printed, end)) = &case.expected {
                    known += 1;
                    lines += printed.len();
                    stops += usize::from(*end != crate::machine::End::Fine);
                }
                length += case.source().len();
                waiting.push((seed, case));
            }
            Err(panic) => {
                let why = panicked(&*panic);
                tally.add(
                    seed,
                    Finding {
                        kind: format!("the generator: {}", why.kind),
                        ..why
                    },
                );
            }
        }
        if waiting.len() < TOGETHER && seed + 1 < o.from + o.count {
            continue;
        }
        let (seeds, cases): (Vec<u64>, Vec<Case>) = waiting.drain(..).unzip();
        let mut compare = |cases: &[Case]| {
            catch_unwind(AssertUnwindSafe(|| parts.compare(cases))).map_err(|p| panicked(&*p))
        };
        // What `extend` gives to types of the library is known in all modules, so what is wrong is
        // looked at again alone.
        let mut results = compare(&cases).unwrap_or_else(|panic| vec![vec![panic]; cases.len()]);
        if cases.len() > 1 {
            for (case, found) in cases
                .iter()
                .zip(&mut results)
                .filter(|(_, found)| !found.is_empty())
            {
                *found = compare(std::slice::from_ref(case))
                    .map_or_else(|panic| vec![panic], |mut found| found.remove(0));
            }
        }
        for (seed, all) in seeds.iter().zip(results) {
            all.into_iter()
                .for_each(|finding| tally.add(*seed, finding));
        }
    }
    println!(
        "{} programs in {:.1?}: {length} bytes, {known} with a known outcome, which print {lines} lines, {stops} stop",
        o.count,
        start.elapsed()
    );
    for (name, count) in parts.ran() {
        println!("{name} has run {count}");
    }
    let mut result = Ok(());
    tally.show(o, |kind, seed| {
        if o.shrink && !kind.starts_with("the generator") {
            let o = Options {
                kind: kind.into(),
                ..o.clone()
            };
            let shown = case(&o.words[1], seed, o.set).and_then(|case| show_shrunk(&case, &o));
            result = result.clone().and(shown);
        }
    });
    result.map(|()| tally.is_empty())
}
