//! Running many programs at once that were checked together: starting a compiler and a process for
//! each takes too long.

use std::rc::Rc;

use mosaic_base::{FileId, IndexVec, Symbol};
use mosaic_ir::locale::DEFAULT_LANGUAGE;
use mosaic_ir::{Const, Expr, ExprKind, Func, FuncBody, FuncId, Program, TypeTable};

use super::check::{Accepted, Checker};
use super::levels::Level;
use super::process::Ran;
use super::{Ending, Job, Outcome, report};

/// Why no program could be made.
pub(super) enum Unbuilt {
    /// It can't do yet what is in these files.
    NotYet(Vec<FileId>),
    /// It should have worked.
    Broken(String),
}

impl From<String> for Unbuilt {
    fn from(why: String) -> Self {
        Self::Broken(why)
    }
}

/// Something that makes one program out of functions, and runs them one after the other.
pub(super) trait Batch {
    /// Whether it can run such a program.
    fn takes(&self, job: &Job) -> bool {
        job.main.is_some()
    }

    /// The function in this file that does everything.
    fn main(&self, program: &Program, file: FileId, job: &Job) -> Option<FuncId> {
        let name = job.main.as_deref()?;
        let mut funcs = program.funcs.iter_enumerated();
        let found = funcs.find(|(_, f)| f.span.file == file && f.name.as_str() == name);
        found.map(|(id, _)| id)
    }

    /// Hears of programs that were checked together, before they are built.
    fn prepare(&mut self, _: &Accepted) {}

    /// Makes a program that can call each of these functions, which have no parameters.
    fn build(&mut self, program: &Rc<Program>, mains: &[FuncId]) -> Result<(), Unbuilt>;

    /// Runs them from this one on, of so many. It says `=== 3` before the function with that number.
    fn start(&mut self, from: usize, count: usize) -> Result<Ran, String>;

    /// Reads what one function did, up to the next. Nothing if it didn't come to an end.
    fn read<'t>(&self, text: &'t [u8]) -> (Option<Outcome>, &'t [u8]) {
        let end = (0..text.len())
            .find(|at| text[*at..].starts_with(b"=== ") && (*at == 0 || text[at - 1] == b'\n'))
            .unwrap_or(text.len());
        let (own, rest) = text.split_at(end);
        let own = String::from_utf8_lossy(own);
        let outcome = report::read(&own).unwrap_or_else(|why| Some(broken(why)));
        (outcome, rest)
    }
}

pub(super) fn broken(why: impl Into<String>) -> Outcome {
    Outcome {
        lines: Vec::new(),
        trees: Vec::new(),
        end: Ending::Broken(why.into()),
    }
}

/// Runs a program that wasn't checked yet.
pub(super) fn alone<B: super::Backend>(
    batch: &mut B,
    checker: impl Fn(&mut B) -> &mut Checker,
    job: &Job,
) -> Outcome {
    let accepted = match checker(batch).accepts(&[&job.source]).remove(0) {
        Ok(accepted) => accepted,
        Err(finding) => return broken(format!("{}\n{}", finding.kind, finding.detail)),
    };
    let outcome = batch.run_checked(&[(job, &accepted)]).remove(0);
    outcome.unwrap_or_else(|| broken("it can't run such a program"))
}

/// Which program it is, what to do, and its IR.
type Call<'a> = (usize, &'a Job, &'a Accepted);

/// Runs programs, optimized or as they are. Those that it can't run have no outcome.
pub(super) fn run(
    batch: &mut impl Batch,
    level: Option<Level>,
    calls: &[(&Job, &Accepted)],
) -> Vec<Option<Outcome>> {
    let mut out: Vec<Option<Outcome>> = vec![None; calls.len()];
    let mut groups: Vec<(&Accepted, Vec<Call<'_>>)> = Vec::new();
    for (i, (job, accepted)) in calls.iter().enumerate() {
        if !batch.takes(job) {
            continue;
        }
        let call = (i, *job, *accepted);
        let known = groups
            .iter_mut()
            .find(|(first, _)| Rc::ptr_eq(&first.levels, &accepted.levels));
        match known {
            Some((_, group)) => group.push(call),
            None => groups.push((accepted, vec![call])),
        }
    }
    for (first, group) in groups {
        let program = match level {
            Some(level) => first.levels.with_all(level),
            None => Ok(Rc::clone(first.levels.plain())),
        };
        let program = match program {
            Ok(program) => program,
            Err(finding) => {
                for (i, ..) in group {
                    out[i] = Some(broken(format!("{}\n{}", finding.kind, finding.detail)));
                }
                continue;
            }
        };
        let mut mains = Vec::new();
        for (i, job, accepted) in group {
            match batch.main(&program, accepted.file, job) {
                Some(main) => mains.push((i, main)),
                None => out[i] = Some(broken("the function that does everything is gone")),
            }
        }
        batch.prepare(first);
        go(batch, &speaking(program, &mut mains), &mains, &mut out);
    }
    out
}

/// A function that writes texts in a language has a parameter for it at the end. Each of these gets
/// another one that calls it with the program's own language, as a test does.
fn speaking(mut program: Rc<Program>, mains: &mut [(usize, FuncId)]) -> Rc<Program> {
    for (_, main) in mains {
        let func = &program.funcs[*main];
        if func.params == 0 {
            continue;
        }
        let (ty, span) = (func.locals.raw[func.captures as usize].ty, func.span);
        let own = program.languages.first();
        let own = own.map_or_else(|| Symbol::new(DEFAULT_LANGUAGE), |own| *own);
        let tag = Expr::new(ExprKind::Const(Const::Str(own)), TypeTable::STR, span);
        let locale = Expr::new(ExprKind::Struct(vec![tag]), ty, span);
        let call = ExprKind::Call(*main, Vec::new(), vec![locale]);
        let around = Func {
            params: 0,
            locals: IndexVec::new(),
            defaults: Vec::new(),
            body: FuncBody::Expr(Expr::new(call, func.ret, span)),
            ..func.clone()
        };
        *main = Rc::make_mut(&mut program).funcs.push(around);
    }
    program
}

fn go(
    batch: &mut impl Batch,
    program: &Rc<Program>,
    mains: &[(usize, FuncId)],
    out: &mut [Option<Outcome>],
) {
    if mains.is_empty() {
        return;
    }
    let funcs: Vec<FuncId> = mains.iter().map(|(_, func)| *func).collect();
    match batch.build(program, &funcs) {
        Ok(()) => {}
        Err(Unbuilt::NotYet(files)) => {
            let is_out = |func: FuncId| files.contains(&program.funcs[func].span.file);
            let rest: Vec<_> = (mains.iter().copied())
                .filter(|(_, func)| !is_out(*func))
                .collect();
            // If none of them is there, it is about something that all of them have.
            if rest.len() < mains.len() {
                go(batch, program, &rest, out);
            }
            return;
        }
        Err(Unbuilt::Broken(why)) => {
            if let [(only, _)] = mains {
                out[*only] = Some(broken(why));
            } else {
                // One of them is the reason.
                let (some, others) = mains.split_at(mains.len() / 2);
                go(batch, program, some, out);
                go(batch, program, others, out);
            }
            return;
        }
    }
    let mut next = 0;
    while next < mains.len() {
        let start = next;
        let ran = match batch.start(start, mains.len()) {
            Ok(ran) => ran,
            Err(why) => {
                for (i, _) in &mains[start..] {
                    out[*i] = Some(broken(why.clone()));
                }
                return;
            }
        };
        let mut text = ran.output.as_slice();
        while next < mains.len()
            && let Some(rest) = text.strip_prefix(b"=== ")
        {
            let after = rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
            let (outcome, rest) = batch.read(rest.get(after + 1..).unwrap_or_default());
            text = rest;
            let is_over = outcome.is_none();
            out[mains[next].0] = Some(outcome.unwrap_or_else(|| ended(&ran)));
            next += 1;
            if is_over {
                break;
            }
        }
        if next == start {
            // It hasn't even begun.
            out[mains[next].0] = Some(ended(&ran));
            next += 1;
        }
    }
}

/// What a process did in which a function didn't come to an end.
fn ended(ran: &Ran) -> Outcome {
    let Some(status) = ran.status else {
        return Outcome {
            end: Ending::TooLong,
            ..broken("")
        };
    };
    let errors: Vec<&str> = ran.errors.lines().take(40).collect();
    broken(format!(
        "the process ends with {status}\n{}",
        errors.join("\n")
    ))
}
