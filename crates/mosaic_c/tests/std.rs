//! Every function of the library and the examples that can be called with plain values does the same in C as in the interpreter, for many arguments.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use common::interp::expected;
use common::show::{Rng, random};
use common::{End, run, setting, ways};
use mosaic_base::IndexVec;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Optimize, Ty, effects};

/// Names what the test can't compare: what the stand-in for the library in C doesn't do right.
fn is_faked(name: &str) -> bool {
    ["Color.", "oklch", "Theme."].iter().any(|start| name.starts_with(start))
}

#[test]
fn functions_of_the_library_and_the_examples() {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/std.mos")).expect("the file");
    project.add_file(app, "main.mos", source.as_str());
    let checked = mosaic_check::check(&project);
    let errors: Vec<_> = checked.diagnostics.iter().map(|d| format!("{}: {}", d.code, d.message)).collect();
    assert!(checked.is_ok(), "{errors:#?}");
    let program = mono_with(checked.program, &MonoOptions { keep_all: true, ..MonoOptions::default() }).expect("no endless types");
    let mut program = opt(program, &OptOptions { keep_unused: true, ..OptOptions::release(Optimize::Balanced) });
    let summaries = effects::analyze(&program);
    let is_plain = |id: FuncId, f: &Func| {
        !f.is_async && f.owner.is_none() && f.captures == 0 && !f.inout_self && f.needs.is_empty() && summaries.func(id).is_pure() && !matches!(f.body, FuncBody::None | FuncBody::Extern(..))
    };
    let only = std::env::var("MOSAIC_ONLY").unwrap_or_default();
    let funcs: Vec<FuncId> = program
        .funcs
        .iter_enumerated()
        .filter(|(id, f)| is_plain(*id, f) && !is_faked(f.name.as_str()) && f.name.as_str().contains(&only) && !matches!(program.types.get(f.ret), Ty::Func { .. } | Ty::Never))
        .map(|(id, _)| id)
        .collect();
    let many = setting("MOSAIC_CASES", 12);
    let mut rng = Rng(setting("MOSAIC_SEED", 1) as u64);
    let mut cases = Vec::new();
    let mut names = Vec::new();
    for func in funcs {
        let f = program.funcs[func].clone();
        let count = if f.params == 0 { 1 } else { many };
        for _ in 0..count {
            let args: Option<Vec<Expr>> = f.locals.raw[..f.params as usize].iter().map(|l| random(&mut rng, &program, l.ty, 0)).collect();
            let Some(args) = args else { break };
            let body = Expr::new(ExprKind::Call(func, Vec::new(), args), f.ret, f.span);
            let case = Func { name: format!("case{}", cases.len()).as_str().into(), params: 0, locals: IndexVec::new(), defaults: Vec::new(), body: FuncBody::Expr(body), ..f.clone() };
            cases.push(program.funcs.push(case));
            names.push(f.name.to_string());
        }
    }
    let program = Rc::new(program);
    // What takes too long isn't compared.
    let finished: Vec<_> = expected(&program, &cases).into_iter().zip(cases.iter().zip(&names)).filter_map(|(right, (case, name))| Some((right?, *case, name))).collect();
    let cases: Vec<FuncId> = finished.iter().map(|f| f.1).collect();
    let functions: BTreeSet<&String> = finished.iter().map(|f| f.2).collect();
    println!("{} calls of {} functions, {} of them stop", cases.len(), functions.len(), finished.iter().filter(|f| matches!(f.0.end, End::Stop { .. })).count());
    for way in ways(2) {
        let ran = run(&program, project.sources(), &cases, &way).unwrap_or_else(|error| panic!("{}: {error}", way.name));
        let mut wrong: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (ran, (right, case, name)) in ran.into_iter().zip(&finished) {
            let ran = ran.comparable();
            if ran != *right {
                let FuncBody::Expr(body) = &program.funcs[*case].body else { continue };
                wrong.entry(name).or_default().push(format!("{}\n  gives {ran:?}\n  not   {right:?}", mosaic_ir::print::expr(&program, None, &program.funcs[*case].locals, body)));
            }
        }
        let text: Vec<String> = wrong.iter().map(|(name, all)| format!("{name}: {} wrong, for example {}", all.len(), all[0])).collect();
        assert!(text.is_empty(), "{}: {} functions are wrong\n{}", way.name, text.len(), text.join("\n"));
    }
}
