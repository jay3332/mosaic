//! All parts of this build together, and what a finding needs to be made small.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
#[cfg(feature = "interp")]
use std::rc::Rc;

#[cfg(feature = "interp")]
use mosaic_ir::Program;

#[cfg(feature = "check")]
use super::check::{Accepted, Checker};
#[cfg(feature = "interp")]
use super::interp::Interpreter;
#[cfg(feature = "interp")]
use super::levels::Level;
use super::{Backend, Ending, Finding, Job, Outcome};
use crate::make::{Case, Watch};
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
    /// How many programs each of those has run.
    ran: Vec<u64>,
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

/// How many programs are checked at once.
pub const TOGETHER: usize = 32;

/// What was seen of a program.
struct Seen {
    found: Vec<Finding>,
    /// What it does, if anybody knows.
    right: Option<Outcome>,
}

/// What a backend does with each program.
fn all(backend: &mut dyn Backend, jobs: &[Job]) -> Vec<(usize, Option<Outcome>)> {
    (jobs.iter().enumerate())
        .map(|(i, job)| (i, Some(backend.run(job))))
        .collect()
}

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
            ran: Vec::new(),
            #[cfg(feature = "check")]
            checker: Checker::default(),
        }
    }

    /// These, and another backend.
    pub fn with(mut self, backend: impl Backend + 'static) -> Self {
        self.backends.push(Box::new(backend));
        self.ran.push(0);
        self
    }

    /// A name among those to use that nothing here has. It would compare nothing, without a word.
    pub fn unknown(&self) -> Option<&str> {
        let is_known = |name: &str| {
            #[cfg(feature = "interp")]
            if name == "interp"
                || name == "window"
                || (Level::ALL.iter()).any(|level| [level.name(), level.window()].contains(&name))
            {
                return true;
            }
            cfg!(feature = "syntax") && name == "syntax"
                || cfg!(feature = "check") && name == "check"
                || self.backends.iter().any(|b| b.name() == name)
        };
        let mut names = self.only.iter().map(String::as_str);
        names.find(|name| !is_known(name))
    }

    /// How many programs each backend that was added has run: it leaves out what it can't do yet.
    pub fn ran(&self) -> impl Iterator<Item = (&str, u64)> {
        (self.backends.iter().zip(&self.ran)).map(|(backend, count)| (backend.name(), *count))
    }

    fn has(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|p| p == name)
    }

    /// Whether anything needs programs that are checked.
    #[cfg(feature = "check")]
    fn needs_check(&self) -> bool {
        // Every other name is one of the interpreter with something, or of a backend.
        self.only.is_empty()
            || (self.only.iter())
                .any(|p| p != "syntax" && !self.backends.iter().any(|b| b.name() == p))
            || (self.backends.iter()).any(|b| b.wants_checked() && self.has(b.name()))
    }

    /// Compares programs with everything there is. Each has its own findings.
    ///
    /// What a backend does is compared with what this crate knows about the program, or else with
    /// what the interpreter does.
    ///
    /// The programs are checked together, which is much faster, and what `extend` gives to types of the library is known in all of
    /// them then. So what is wrong is looked at again alone.
    pub fn compare(&mut self, cases: &[Case]) -> Vec<Vec<Finding>> {
        let mut all = self.together(cases);
        if cases.len() > 1 {
            for (case, found) in cases.iter().zip(&mut all) {
                if !found.is_empty() {
                    *found = self.together(std::slice::from_ref(case)).remove(0);
                }
            }
        }
        all
    }

    fn together(&mut self, cases: &[Case]) -> Vec<Vec<Finding>> {
        let seen = self.look(cases).into_iter();
        seen.map(|seen| seen.found).collect()
    }

    fn look(&mut self, cases: &[Case]) -> Vec<Seen> {
        let jobs: Vec<Job> = cases.iter().map(Job::new).collect();
        self.look_at(&jobs, cases.iter().map(super::expected).collect())
    }

    /// Compares the program of a file with what it must do, if that is known. Gives also what is
    /// right: what the interpreter does if nothing is known.
    pub fn look_at_file(
        &mut self,
        job: Job,
        right: Option<Outcome>,
    ) -> (Option<Outcome>, Vec<Finding>) {
        let seen = self.look_at(&[job], vec![right]).remove(0);
        (seen.right, seen.found)
    }

    fn look_at(&mut self, jobs: &[Job], right: Vec<Option<Outcome>>) -> Vec<Seen> {
        #[cfg(feature = "interp")]
        let mut right = right;
        let mut found: Vec<Vec<Finding>> = vec![Vec::new(); jobs.len()];
        #[cfg(feature = "syntax")]
        if self.has("syntax") {
            for (job, found) in jobs.iter().zip(&mut found) {
                found.extend(super::syntax::accepts(&job.source).err());
            }
        }
        #[cfg(feature = "check")]
        let accepted: Vec<Option<Accepted>> = if self.needs_check() {
            let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
            let checked = self.checker.accepts(&sources).into_iter().enumerate();
            let each = checked.map(|(i, checked)| match checked {
                Ok(accepted) => {
                    #[cfg(feature = "interp")]
                    self.interpret(&jobs[i], &accepted, &mut right[i], &mut found[i]);
                    Some(accepted)
                }
                Err(finding) => {
                    found[i].push(finding);
                    None
                }
            });
            each.collect()
        } else {
            vec![None; jobs.len()]
        };
        for (backend, ran) in self.backends.iter_mut().zip(&mut self.ran) {
            if !self.only.is_empty() && !self.only.iter().any(|name| name == backend.name()) {
                continue;
            }
            #[cfg(feature = "check")]
            let outcomes = if backend.wants_checked() {
                let (at, checked): (Vec<usize>, Vec<_>) = (accepted.iter().enumerate())
                    .filter_map(|(i, accepted)| Some((i, (&jobs[i], accepted.as_ref()?))))
                    .unzip();
                let outcomes = backend.run_checked(&checked);
                at.into_iter().zip(outcomes).collect()
            } else {
                all(&mut **backend, jobs)
            };
            #[cfg(not(feature = "check"))]
            let outcomes = all(&mut **backend, jobs);
            for (i, outcome) in outcomes {
                let Some(outcome) = outcome.map(Outcome::with_seen_apart) else {
                    continue;
                };
                *ran += 1;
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
        (found.into_iter().zip(right))
            .map(|(found, right)| Seen { found, right })
            .collect()
    }

    /// Runs a program with the interpreter, as it is and in all levels of the optimizer, in its
    /// test and in windows. What it does as it is, is right if nothing else is known.
    #[cfg(feature = "interp")]
    fn interpret(
        &self,
        job: &Job,
        accepted: &Accepted,
        right: &mut Option<Outcome>,
        found: &mut Vec<Finding>,
    ) {
        let has_level = |level: &Level| self.has("opt") || self.has(level.name());
        let has_window = |level: &Level| self.has("window") || self.has(level.window());
        // The name of a backend alone doesn't ask for anything here.
        let is_wanted = self.only.is_empty()
            || (self.only.iter())
                .any(|p| p == "interp" || p.starts_with("opt") || p.starts_with("window"));
        if !is_wanted {
            return;
        }
        let run = |program: &Rc<Program>| {
            Interpreter::run_program(program, accepted.file, job).with_seen_apart()
        };
        let show = |program: &Rc<Program>| Interpreter::show_program(program, accepted.file, job);
        let plain = run(&accepted.program);
        if let Some(expected) = &*right {
            found.extend(super::compare(expected, "interp", &plain).err());
        } else if let Ending::Broken(why) = &plain.end {
            found.push(super::broken("interp", why));
        }
        for level in Level::ALL.into_iter().filter(has_level) {
            let fast = accepted.levels.get(level);
            let same = fast.and_then(|fast| super::compare(&plain, level.name(), &run(&fast)));
            found.extend(same.err());
        }
        // In windows it gets input as a shell gives it. The program prints the same, and the
        // optimizer changes nothing in the trees.
        let has_windows = self.has("window") || Level::ALL.iter().any(has_window);
        if has_windows && job.main.is_none() {
            let shown = show(&accepted.program);
            // What only a test can do isn't done in a window. There, motion takes no time.
            let is_other = job.source.contains("motion: true")
                || job.script.iter().any(|a| matches!(a, Action::Raw(_) | Action::Given(..)));
            if !is_other {
                // Its trees are others.
                found.extend(super::compare(&plain.without_trees(), "window", &shown).err());
            }
            for level in Level::ALL.into_iter().filter(has_window) {
                let fast = accepted.levels.get(level);
                let same =
                    fast.and_then(|fast| super::compare(&shown, level.window(), &show(&fast)));
                found.extend(same.err());
            }
        }
        // Nobody but the interpreter knows what is on the screen.
        let trees = plain.trees.clone();
        let right = right.get_or_insert(plain);
        if right.trees.is_empty() {
            right.trees = trees;
        }
    }

    /// Makes a program smaller for which there is a finding, so that there is still one of the same
    /// kind.
    pub fn shrink(&mut self, case: Case, kind: &str) -> Case {
        let part = kind.split(':').next().unwrap_or_default();
        let only: &[&str] = match part {
            "parse" | "format" => &["syntax"],
            "check" | "mono" => &["check"],
            "interp" => &[part],
            _ if part.starts_with("opt") || part.starts_with("window") => &[part],
            _ if !self.backends.iter().any(|b| b.name() == part) => &[],
            // Programs stay right while they become smaller, and something says what they do.
            _ if case.expected.is_some() && case.watch == Watch::Nothing => &["check", part],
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
            match catch_unwind(AssertUnwindSafe(|| self.together(&named))) {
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

/// Two forms of a program that mean the same.
#[cfg(feature = "check")]
#[derive(Clone, Debug)]
pub struct Pair {
    /// The program.
    pub old: Case,
    /// What was made of it.
    pub new: Case,
    /// What was done to it.
    pub way: &'static str,
}

#[cfg(feature = "check")]
impl Pair {
    /// What the old form does is known, and the new one has the same prediction, if there is one.
    pub fn new(old: Case, new: Case, way: &'static str) -> Self {
        let new = Case {
            expected: old.expected.clone(),
            ..new
        };
        Self { old, new, way }
    }
}

/// Compares the two forms of each program with everything there is, and with each other.
#[cfg(feature = "check")]
pub fn same(parts: &mut Parts, pairs: &[Pair]) -> Vec<Option<Finding>> {
    // Both forms have the same `extend`s, so they can't be checked together.
    let [old, new] = [
        |pair: &Pair| pair.old.clone(),
        |pair: &Pair| pair.new.clone(),
    ]
    .map(|form| parts.look(&pairs.iter().map(form).collect::<Vec<_>>()));
    let found = pairs
        .iter()
        .zip(old.into_iter().zip(new))
        .map(|(pair, (old, new))| {
            let known = |form: &str, found: Option<Finding>| {
                found.map(|f| {
                    Finding::new(
                        format!("changed, {}: {}", pair.way, f.kind),
                        format!("the {form} form\n{}", f.detail),
                    )
                })
            };
            // The first isn't about the change.
            known("old", old.found.into_iter().next())
                .or_else(|| known("new", new.found.into_iter().next()))
                .or_else(|| {
                    let (old, new) = (old.right?, new.right?);
                    known("new", super::compare(&old, "interp", &new).err())
                })
        });
    let found: Vec<Option<Finding>> = found.collect();
    if pairs.len() == 1 {
        return found;
    }
    // What `extend` gives to types of the library is known in all programs that are checked
    // together, so what is wrong is looked at again alone.
    (found.into_iter().zip(pairs))
        .map(|(found, pair)| found.and_then(|_| same(parts, std::slice::from_ref(pair)).remove(0)))
        .collect()
}

fn with_own_traits(case: &Case, number: usize) -> Case {
    let mut case = case.clone();
    let program = &mut case.program;
    let funcs = program
        .traits
        .iter()
        .flat_map(|t| &t.funcs)
        .chain(program.impls.iter().flat_map(|i| &i.funcs));
    let types = program.traits.iter().flat_map(|t| &t.types);
    let names: std::collections::BTreeSet<_> = funcs
        .map(|f| program.funcs[*f].name)
        .chain(types.map(|(id, _)| *id))
        .filter(|id| *id >= program.fixed)
        .collect();
    for id in names {
        let name = program.name(id);
        if matches!(name, "compare" | "describe") {
            continue;
        }
        // As names are written, or the checker warns about each program.
        let own = if name.starts_with(char::is_uppercase) {
            format!("{name}V{number}")
        } else {
            format!("{name}_v{number}")
        };
        program.names[id as usize] = own.into();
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
