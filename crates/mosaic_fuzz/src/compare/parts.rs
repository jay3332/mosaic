//! All parts of this build together, and what a finding needs to be made small.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[cfg(feature = "interp")]
use super::check::Accepted;
#[cfg(feature = "check")]
use super::check::Checker;
#[cfg(feature = "interp")]
use super::interp::Interpreter;
use super::{Backend, Ending, Finding, Job, Outcome};
use crate::make::Case;
#[cfg(feature = "interp")]
use crate::ui::Action;

/// Everything that this build can compare programs with.
#[derive(Default)]
#[cfg_attr(
    not(feature = "syntax"),
    allow(
        dead_code,
        unused_mut,
        unused_variables,
        reason = "nothing is there to compare with"
    )
)]
pub struct Parts {
    /// The names of those to use, or all.
    only: Vec<String>,
    /// Those that were added.
    backends: Vec<Box<dyn Backend>>,
    #[cfg(feature = "check")]
    checker: Checker,
}

impl fmt::Debug for Parts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.backends.iter().map(|b| b.name()).collect();
        f.debug_struct("Parts")
            .field("only", &self.only)
            .field("backends", &names)
            .finish_non_exhaustive()
    }
}

/// Does in windows what a test does, with input as a shell gives it. The program prints the same,
/// and the optimizer changes nothing in the trees.
#[cfg(feature = "interp")]
fn windows(accepted: &Accepted, job: &Job, tested: &Outcome) -> Vec<Finding> {
    let show = |program| Interpreter::show_program(program, accepted.file, job);
    let plain = show(&accepted.program);
    let fast = show(&accepted.fast);
    let mut found = Vec::new();
    // What only a test can do isn't done in a window.
    if !job.script.iter().any(|a| matches!(a, Action::Raw(_))) {
        found.extend(super::compare(tested, "window", &plain).err());
    }
    found.extend(super::compare(&plain, "window-opt", &fast).err());
    found
}

/// How many programs are checked at once.
pub const TOGETHER: usize = 32;

#[cfg_attr(
    not(feature = "syntax"),
    allow(
        dead_code,
        unused_mut,
        unused_variables,
        reason = "nothing is there to compare with"
    )
)]
impl Parts {
    /// Those with these names, or all.
    pub fn new(only: Vec<String>) -> Self {
        Self {
            only,
            backends: Vec::new(),
            #[cfg(feature = "check")]
            checker: Checker::default(),
        }
    }

    /// These, and another backend.
    pub fn with(mut self, backend: impl Backend + 'static) -> Self {
        self.backends.push(Box::new(backend));
        self
    }

    fn has(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|p| p == name)
    }

    /// Compares programs with everything there is. Each has its own findings.
    ///
    /// What a backend does is compared with what this crate knows about the program, or else with
    /// what the interpreter does.
    pub fn compare(&mut self, cases: &[Case]) -> Vec<Vec<Finding>> {
        let jobs: Vec<Job> = cases.iter().map(Job::new).collect();
        let mut found: Vec<Vec<Finding>> = vec![Vec::new(); cases.len()];
        let mut right: Vec<Option<Outcome>> = cases.iter().map(super::expected).collect();
        #[cfg(feature = "syntax")]
        if self.has("syntax") {
            for (job, found) in jobs.iter().zip(&mut found) {
                found.extend(super::syntax::accepts(&job.source).err());
            }
        }
        #[cfg(feature = "check")]
        if ["check", "interp", "opt", "window"]
            .iter()
            .any(|name| self.has(name))
        {
            let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
            let checked = self.checker.accepts(&sources);
            for (i, checked) in checked.into_iter().enumerate() {
                match checked {
                    #[cfg(feature = "interp")]
                    Ok(accepted) if self.has("interp") || self.has("opt") || self.has("window") => {
                        let run =
                            |program| Interpreter::run_program(program, accepted.file, &jobs[i]);
                        let plain = run(&accepted.program);
                        if let Some(expected) = &right[i] {
                            found[i].extend(super::compare(expected, "interp", &plain).err());
                        } else if let Ending::Broken(why) = &plain.end {
                            found[i].push(super::broken("interp", why));
                        }
                        if self.has("opt") {
                            found[i]
                                .extend(super::compare(&plain, "opt", &run(&accepted.fast)).err());
                        }
                        if self.has("window") && jobs[i].main.is_none() {
                            found[i].extend(windows(&accepted, &jobs[i], &plain));
                        }
                        right[i].get_or_insert(plain);
                    }
                    checked => found[i].extend(checked.err()),
                }
            }
        }
        for backend in &mut self.backends {
            if !self.only.is_empty() && !self.only.iter().any(|name| name == backend.name()) {
                continue;
            }
            for (i, job) in jobs.iter().enumerate() {
                let outcome = backend.run(job);
                match &right[i] {
                    Some(right) if !matches!(right.end, Ending::Broken(_)) => {
                        found[i].extend(super::compare(right, backend.name(), &outcome).err());
                    }
                    _ => {
                        if let Ending::Broken(why) = &outcome.end {
                            found[i].push(super::broken(backend.name(), why));
                        }
                    }
                }
            }
        }
        found
    }

    /// Makes a program smaller for which there is a finding, so that there is still one of the same
    /// kind.
    pub fn shrink(&mut self, case: Case, kind: &str) -> Case {
        let part = kind.split(':').next().unwrap_or_default();
        let only: &[&str] = match part {
            "parse" | "format" => &["syntax"],
            "check" | "mono" => &["check"],
            "interp" | "opt" | "window" => &[part],
            "window-opt" => &["window"],
            _ if !self.backends.iter().any(|b| b.name() == part) => &[],
            // Programs stay right while they become smaller, and something says what they do.
            _ if case.expected.is_some() => &["check", part],
            _ => &["interp", part],
        };
        let only = only.iter().map(ToString::to_string).collect();
        let before = std::mem::replace(&mut self.only, only);
        let small = crate::shrink::shrink(case, crate::shrink::Limits::default(), &mut |cases| {
            // What traits give to types of the library is known everywhere, so in each program it
            // needs another name.
            let named: Vec<Case> = cases
                .iter()
                .enumerate()
                .map(|(i, case)| with_own_traits(case, i))
                .collect();
            let has = |found: &[Finding]| found.iter().any(|f| f.kind == kind);
            match catch_unwind(AssertUnwindSafe(|| self.compare(&named))) {
                Ok(found) => found.iter().map(|found| has(found)).collect(),
                Err(_) => (cases.iter())
                    .map(|case| {
                        let alone =
                            AssertUnwindSafe(|| self.compare(std::slice::from_ref(case)).remove(0));
                        catch_unwind(alone).map_or_else(
                            |panic| panicked(&*panic).kind == kind,
                            |found| has(&found),
                        )
                    })
                    .collect(),
            }
        });
        self.only = before;
        small
    }
}

/// Compares two forms of a program that mean the same.
#[cfg(feature = "check")]
pub fn same(old: &Case, new: &Case, way: &str) -> Option<Finding> {
    let mut parts = Parts::default();
    let found = |found: Option<Finding>, form: &str| {
        found.map(|f| {
            Finding::new(
                format!("changed, {way}: {}", f.kind),
                format!("the {form} form\n{}", f.detail),
            )
        })
    };
    // What the old form does is known, and the new one has the same prediction, if there is one.
    let new = Case {
        expected: old.expected.clone(),
        ..new.clone()
    };
    // Each is alone, because both have the same `extend`s.
    let first = parts
        .compare(std::slice::from_ref(old))
        .remove(0)
        .into_iter()
        .next();
    if first.is_some() {
        // This isn't about the change.
        return found(first, "old");
    }
    if let found @ Some(_) = found(
        parts
            .compare(std::slice::from_ref(&new))
            .remove(0)
            .into_iter()
            .next(),
        "new",
    ) {
        return found;
    }
    #[cfg(feature = "interp")]
    if old.expected.is_none() {
        let mut outcome = |case: &Case| {
            let accepted = parts
                .checker
                .accepts(&[case.source().as_str()])
                .remove(0)
                .ok()?;
            Some(super::interp::Interpreter::run_program(
                &accepted.program,
                accepted.file,
                &super::Job::new(case),
            ))
        };
        let (a, b) = (outcome(old)?, outcome(&new)?);
        return found(super::compare(&a, "interp", &b).err(), "new");
    }
    None
}

fn with_own_traits(case: &Case, number: usize) -> Case {
    let mut case = case.clone();
    let program = &mut case.program;
    let funcs = program
        .traits
        .iter()
        .flat_map(|t| &t.funcs)
        .chain(program.impls.iter().flat_map(|i| &i.funcs));
    let names: std::collections::BTreeSet<_> = funcs
        .map(|f| program.funcs[*f].name)
        .filter(|id| *id >= program.fixed)
        .collect();
    for id in names {
        if !matches!(program.name(id), "compare" | "describe") {
            program.names[id as usize] = format!("{}_v{number}", program.name(id)).into();
        }
    }
    case
}

/// What is wrong when a part panics.
pub fn panicked(panic: &(dyn std::any::Any + Send)) -> Finding {
    let text = panic.downcast_ref::<String>().cloned();
    let text = text
        .or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string))
        .unwrap_or_default();
    Finding {
        kind: format!("panic: {}", text.chars().take(60).collect::<String>()),
        detail: text,
    }
}
