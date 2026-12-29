//! What the low form of a small program looks like, and that mistakes in it are found. Whether it does the right thing is tested where it
//! runs: in `mosaic_cranelift`.
//!
//! `MOSAIC_UPDATE=1` writes the expected text again.

use std::collections::HashMap;

use mosaic_base::Symbol;
use mosaic_c::{Cx, Options, Target};
use mosaic_check::Project;
use mosaic_ir::Optimize;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_low::form::{Module, Stmt, StmtKind};
use mosaic_low::{check, lower};

/// The example in `docs/design/machine-code.md`.
const TASKS: &str = r#"struct Todo { text: string  done: bool }

func add(todos: List<Todo>, text: string) -> List<Todo> {
  var out = todos
  out.push(Todo(text: "${out.count + 1}. $text", done: false))
  return out
}
"#;

fn low(source: &str, name: &str) -> Module {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "tasks.mos", source);
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:#?}", checked.diagnostics);
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("no endless types");
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Balanced)
    };
    let program = opt(program, &options);
    let mut funcs = program.funcs.iter_enumerated();
    let wanted = funcs.find(|(_, f)| f.name == name).expect("the function").0;
    let mut options = Options::develop(Target::host());
    options.exports = vec![wanted];
    let cx = Cx::new(&program, project.sources(), &options);
    let (module, missing) = lower(&cx, &[wanted]);
    assert!(missing.is_empty(), "{}", missing[0].what);
    module
}

#[test]
fn how_it_is_printed() {
    let printed = low(TASKS, "add").to_string();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tasks.low");
    if std::env::var_os("MOSAIC_UPDATE").is_some() {
        std::fs::write(path, &printed).expect("the file can be written");
    }
    let expected = std::fs::read_to_string(path).expect("the expected text");
    assert!(printed == expected, "it is now\n{printed}");
}

/// Calls `go` with each list of statements.
fn lists(stmts: &mut Vec<Stmt>, go: &mut dyn FnMut(&mut Vec<Stmt>)) {
    for stmt in stmts.iter_mut() {
        match &mut stmt.kind {
            StmtKind::If(_, a, b) | StmtKind::Loop { body: a, next: b } => {
                lists(a, go);
                lists(b, go);
            }
            StmtKind::Switch(_, _, cases, other) => {
                cases.iter_mut().for_each(|(_, body)| lists(body, go));
                lists(other, go);
            }
            StmtKind::Block(body) => lists(body, go),
            _ => {}
        }
    }
    go(stmts);
}

/// Without any one of its assignments and releases, a function is wrong, and `check` says so.
#[test]
fn mistakes_are_found() {
    // Variables that get a value several times have one all the same when one of these is missing.
    let mut set = HashMap::new();
    let mut module = low(TASKS, "add");
    assert!(check(&module).is_empty());
    for func in module.funcs.iter_mut() {
        let id = func.name;
        lists(&mut func.body, &mut |stmts| {
            for stmt in stmts {
                if let StmtKind::Set(var, _) = stmt.kind {
                    *set.entry((id, var)).or_insert(0) += 1;
                }
            }
        });
    }
    let matters = |id: Symbol, stmt: &Stmt| match stmt.kind {
        StmtKind::Set(var, _) => set[&(id, var)] == 1,
        _ => matches!(stmt.kind, StmtKind::Release { .. }),
    };
    let right = module.funcs.clone();
    for number in 0.. {
        module.funcs.clone_from(&right);
        let (mut seen, mut without) = (0, None);
        for func in module.funcs.iter_mut() {
            let id = func.name;
            lists(&mut func.body, &mut |stmts| {
                for i in 0..stmts.len() {
                    if without.is_none() && matters(id, &stmts[i]) {
                        seen += 1;
                        if seen > number {
                            without = Some(stmts.remove(i));
                            return;
                        }
                    }
                }
            });
        }
        let Some(without) = without else {
            assert!(number >= 20, "only {number} statements");
            return;
        };
        assert!(!check(&module).is_empty(), "without {without:?}");
    }
}
