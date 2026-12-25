//! Random programs as text, from `mosaic_fuzz`: what they print in Node is what that crate says, and what the interpreter does.
//!
//! `SEEDS=20000 FIRST_SEED=1000 cargo test -p mosaic_js --test fuzz` runs more of them.

mod common;

use std::rc::Rc;

use common::module::{from_env, module};
use common::run::{End, run};
use mosaic_base::Span;
use mosaic_fuzz::compare::check::{Accepted, Checker};
use mosaic_fuzz::compare::interp::Interpreter;
use mosaic_fuzz::compare::{Ending, Job, expected};
use mosaic_fuzz::make::{Case, Settings, pure};
use mosaic_ir::{FuncId, Program};
use mosaic_js::Options;
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::tree::{Expr as E, Func as F, Stmt as S};
use mosaic_js::js::write::Text;

/// A module that runs these functions.
fn script(program: &Program, mains: &[FuncId], options: &Options) -> Text {
    let facts = Facts::of(program, options);
    let mut g = Gen::new(&facts, options);
    let runs = mains.iter().map(|id| {
        let main = g.func_var(*id);
        // Those that use services want an owner, and others don't mind.
        let top = g.of_runtime("top");
        let call = E::call(main.into(), vec![top], Span::default());
        F::arrow(vec![], vec![S::expr(call)]).into()
    });
    let runs = runs.collect();
    module(g, Vec::new(), runs, options).unwrap_or_else(|e| panic!("{e}"))
}

/// The source without its test, which shows a component that calls the function that does everything.
fn without_test(case: &Case) -> String {
    let mut source = case.source();
    source.truncate(source.rfind("\ntest \"").expect("the last item is a test") + 1);
    source
}

/// The function of a program that does everything.
fn main_of(program: &Program, accepted: &Accepted, job: &Job) -> FuncId {
    let name = job
        .main
        .as_deref()
        .expect("programs without an interface have one");
    let mut funcs = program.funcs.iter_enumerated();
    let found = funcs.find(|(_, f)| f.span.file == accepted.file && f.name.as_str() == name);
    found.expect("it is used by the test").0
}

/// Seeds with their cases, which are modules of one program.
type Group<'a> = Vec<(u64, &'a Case, Accepted)>;

fn check(name: &str, options: &Options, fast: bool) {
    let (first, count) = (from_env("FIRST_SEED", 1), from_env("SEEDS", 200));
    let folder = common::folder(&format!("fuzz_{name}"));
    let seeds: Vec<u64> = (first..first + count).collect();
    let mut checker = Checker::default();
    let (mut lines, mut stops, mut refused, mut unknown) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for seeds in seeds.chunks(40) {
        let cases: Vec<Case> = seeds
            .iter()
            .map(|seed| pure(*seed, Settings::default()))
            .collect();
        let sources: Vec<String> = cases.iter().map(without_test).collect();
        let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
        let accepted = checker.accepts(&sources);
        let mut groups: Vec<(Rc<Program>, Group<'_>)> = Vec::new();
        for ((seed, case), accepted) in seeds.iter().zip(&cases).zip(accepted) {
            match accepted {
                Ok(accepted) => {
                    let program = if fast {
                        &accepted.fast
                    } else {
                        &accepted.program
                    };
                    match groups.iter_mut().find(|(p, _)| Rc::ptr_eq(p, program)) {
                        Some((_, group)) => group.push((*seed, case, accepted)),
                        None => {
                            groups
                                .push((Rc::clone(program), vec![(*seed, case, accepted.clone())]));
                        }
                    }
                }
                // That is somebody else's mistake.
                Err(_) => refused += 1,
            }
        }
        for (i, (program, group)) in groups.iter().enumerate() {
            let mains: Vec<FuncId> = (group.iter())
                .map(|(_, case, accepted)| main_of(program, accepted, &Job::new(case)))
                .collect();
            let text = script(program, &mains, options);
            let file = format!("s{}_{i}", seeds[0]);
            let found = run(&folder, &[(file.clone(), text)]);
            for ((seed, case, accepted), found) in group.iter().zip(&found[&file]) {
                let interp =
                    Interpreter::run_program(&accepted.program, accepted.file, &Job::new(case));
                // The two agree elsewhere. Where they don't, it isn't known who is right.
                let wanted = match expected(case) {
                    Some(wanted) if wanted.lines == interp.lines && wanted.end == interp.end => {
                        wanted
                    }
                    Some(_) => {
                        unknown += 1;
                        continue;
                    }
                    None => interp,
                };
                let end = match &found.end {
                    End::Value(_) => Ending::Fine,
                    End::Stop(message, _) => {
                        Ending::Stop(message.split(':').next().unwrap_or("").to_owned())
                    }
                };
                if wanted.end == Ending::TooLong {
                    unknown += 1;
                    continue;
                }
                lines += wanted.lines.len();
                stops += usize::from(wanted.end != Ending::Fine);
                if found.printed != wanted.lines || end != wanted.end {
                    let at = (found.printed.iter().zip(&wanted.lines)).take_while(|(a, b)| a == b);
                    let at = at.count();
                    let source = folder.join(format!("{seed}.mos"));
                    std::fs::write(source, without_test(case)).expect("a source");
                    wrong.push(format!(
                        "seed {seed} in {file}.mjs, line {at}: {:?} instead of {:?}; it {end} ({:?}) and should have {}",
                        found.printed.get(at),
                        wanted.lines.get(at),
                        found.end,
                        wanted.end
                    ));
                }
            }
        }
        if wrong.len() > 5 {
            break;
        }
        for (i, _) in groups.iter().enumerate() {
            if wrong.is_empty() {
                let _ = std::fs::remove_file(folder.join(format!("s{}_{i}.mjs", seeds[0])));
            }
        }
    }
    println!(
        "{name}: {lines} lines, {stops} stops, {refused} refused by the checker, {unknown} with an unknown result"
    );
    assert!(
        wrong.is_empty(),
        "in {}:\n{}",
        folder.display(),
        wrong.join("\n")
    );
    assert!(lines > 0);
}

#[test]
fn dev() {
    check("dev", &Options::dev(Default::default()), false);
}

#[test]
fn release() {
    check("release", &Options::release(Default::default()), true);
}
