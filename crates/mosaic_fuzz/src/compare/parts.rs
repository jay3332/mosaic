//! All parts of this build together, and what a finding needs to be made small.

use super::Finding;
#[cfg(feature = "check")]
use super::check::Checker;
use crate::make::Case;

/// Everything that this build can compare programs with.
#[derive(Debug, Default)]
#[cfg_attr(not(feature = "syntax"), allow(dead_code, unused_mut, unused_variables, reason = "nothing is there to compare with"))]
pub struct Parts {
    /// The names of those to use, or all.
    only: Vec<String>,
    #[cfg(feature = "check")]
    checker: Checker,
}

/// How many programs are checked at once.
pub const TOGETHER: usize = 32;

#[cfg_attr(not(feature = "syntax"), allow(dead_code, unused_mut, unused_variables, reason = "nothing is there to compare with"))]
impl Parts {
    /// Those with these names, or all.
    pub fn new(only: Vec<String>) -> Self {
        Self {
            only,
            #[cfg(feature = "check")]
            checker: Checker::default(),
        }
    }

    fn has(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|p| p == name)
    }

    /// Compares programs with everything there is. Each has its own findings.
    pub fn compare(&mut self, cases: &[Case]) -> Vec<Vec<Finding>> {
        let jobs: Vec<super::Job> = cases.iter().map(super::Job::new).collect();
        let mut found: Vec<Vec<Finding>> = vec![Vec::new(); cases.len()];
        #[cfg(feature = "syntax")]
        if self.has("syntax") {
            for (job, found) in jobs.iter().zip(&mut found) {
                found.extend(super::syntax::accepts(&job.source).err());
            }
        }
        #[cfg(feature = "check")]
        if self.has("check") || self.has("interp") || self.has("opt") {
            let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
            let checked = self.checker.accepts(&sources);
            for (i, checked) in checked.into_iter().enumerate() {
                match checked {
                    #[cfg(feature = "interp")]
                    Ok(accepted) if self.has("interp") || self.has("opt") => {
                        let run = |program| super::interp::Interpreter::run_program(program, accepted.file, &jobs[i]);
                        let plain = run(&accepted.program);
                        if let Some(expected) = super::expected(&cases[i]) {
                            found[i].extend(super::compare(&expected, "interp", &plain).err());
                        } else if let super::Ending::Broken(why) = &plain.end {
                            found[i].push(super::broken("interp", why));
                        }
                        if self.has("opt") {
                            found[i].extend(super::compare(&plain, "opt", &run(&accepted.fast)).err());
                        }
                    }
                    checked => found[i].extend(checked.err()),
                }
            }
        }
        found
    }
}

/// Compares two forms of a program that mean the same.
#[cfg(feature = "check")]
pub fn same(old: &Case, new: &Case, way: &str) -> Option<Finding> {
    let mut parts = Parts::default();
    let found = |found: Option<Finding>, form: &str| {
        found.map(|f| Finding::new(format!("changed, {way}: {}", f.kind), format!("the {form} form\n{}", f.detail)))
    };
    // What the old form does is known, and the new one has the same prediction, if there is one.
    let new = Case { expected: old.expected.clone(), ..new.clone() };
    // Each is alone, because both have the same `extend`s.
    let first = parts.compare(std::slice::from_ref(old)).remove(0).into_iter().next();
    if first.is_some() {
        // This isn't about the change.
        return found(first, "old");
    }
    if let found @ Some(_) = found(parts.compare(std::slice::from_ref(&new)).remove(0).into_iter().next(), "new") {
        return found;
    }
    #[cfg(feature = "interp")]
    if old.expected.is_none() {
        let mut outcome = |case: &Case| {
            let accepted = parts.checker.accepts(&[case.source().as_str()]).remove(0).ok()?;
            Some(super::interp::Interpreter::run_program(&accepted.program, accepted.file, &super::Job::new(case)))
        };
        let (a, b) = (outcome(old)?, outcome(&new)?);
        return found(super::compare(&a, "interp", &b).err(), "new");
    }
    None
}

/// Makes a program smaller for which there is a finding, so that there is still one of the same kind.
pub fn shrunk(case: Case, kind: &str, parts: &[String]) -> Case {
    let only = match kind.split(':').next() {
        Some("parse" | "format") => vec!["syntax".to_string()],
        Some("check" | "mono") => vec!["check".to_string()],
        Some(name @ ("interp" | "opt")) => vec![name.to_string()],
        _ => parts.to_vec(),
    };
    let mut parts = Parts::new(only);
    crate::shrink::shrink(case, crate::shrink::Limits::default(), &mut |cases| {
        // What traits give to types of the library is known everywhere, so in each program it needs another name.
        let named: Vec<Case> = cases.iter().enumerate().map(|(i, case)| with_own_traits(case, i)).collect();
        let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parts.compare(&named)));
        match found {
            Ok(found) => found.iter().map(|all| all.iter().any(|f| f.kind == kind)).collect(),
            Err(_) => (cases.iter())
                .map(|case| {
                    let alone = std::panic::AssertUnwindSafe(|| parts.compare(std::slice::from_ref(case)));
                    match std::panic::catch_unwind(alone) {
                        Ok(found) => found[0].iter().any(|f| f.kind == kind),
                        Err(panic) => panicked(&*panic).kind == kind,
                    }
                })
                .collect(),
        }
    })
}

fn with_own_traits(case: &Case, number: usize) -> Case {
    let mut case = case.clone();
    let program = &mut case.program;
    let funcs = program.traits.iter().flat_map(|t| &t.funcs).chain(program.impls.iter().flat_map(|i| &i.funcs));
    let names: std::collections::BTreeSet<_> = funcs.map(|f| program.funcs[*f].name).filter(|id| *id >= program.fixed).collect();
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
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string)).unwrap_or_default();
    Finding { kind: format!("panic: {}", text.chars().take(60).collect::<String>()), detail: text }
}

