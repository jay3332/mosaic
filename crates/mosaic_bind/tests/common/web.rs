//! Runs programs of Mosaic that use the declarations of a package, with the package itself, in Node or in a page.
//!
//! The checker doesn't lower `extern` blocks yet. So a program gets ordinary functions and structs in their place, and what
//! calls the package is put into the IR afterwards.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use mosaic_base::Span;
use mosaic_bind::Bound;
use mosaic_bind::model::{ItemKind, Origin};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{Extern, ExternFunc, ExternId, FuncBody, Opaque, Program, Ty, TypeTable};
use mosaic_js::{Entry, Options, generate};

use super::with_bodies;

/// Makes the functions and the handles foreign again.
fn with_extern(program: &mut Program, bound: &Bound) {
    let Origin::Js { package, .. } = &bound.library.origin else {
        panic!("not for JavaScript")
    };
    let known: HashMap<String, _> = program
        .funcs
        .iter_enumerated()
        .map(|(id, func)| (func.name.to_string(), id))
        .collect();
    let mut funcs = Vec::new();
    let mut handles = HashMap::new();
    for item in bound.library.items() {
        match &item.kind {
            ItemKind::Func(it) => funcs.push(ExternFunc {
                func: known[&it.name],
                foreign: it.foreign.clone(),
                outs: Vec::new(),
            }),
            ItemKind::Handle(it) => {
                let mut structs = program.structs.iter_enumerated();
                let (id, _) = structs
                    .find(|(_, s)| s.name.as_str() == it.name)
                    .expect("the stand-in of a handle");
                let opaque = program.opaques.push(Opaque {
                    name: it.name.as_str().into(),
                    foreign: None,
                    close: it.close.as_ref().map(|name| known[name]),
                });
                handles.insert(Ty::Struct(id, Vec::new()), Ty::Opaque(opaque));
            }
            ItemKind::Struct(_) | ItemKind::Const(_) => {}
        }
    }
    let library = ExternId(program.externs.len() as u32);
    for (i, func) in funcs.iter().enumerate() {
        program.funcs[func.func].body = FuncBody::Extern(library, i as u32);
    }
    program.externs.push(Extern {
        lang: "js".into(),
        source: package.as_str().into(),
        options: Vec::new(),
        funcs,
        span: Span::default(),
    });
    // The same table with the same places, so that a list of the stand-ins becomes one of handles.
    let mut types = TypeTable::default();
    for (id, ty) in program.types.iter() {
        let new = types.intern(handles.get(ty).unwrap_or(ty).clone());
        assert_eq!(new, id, "each type has its place");
    }
    program.types = types;
}

/// A program as a module for JavaScript, which exports the functions of it that are called `run` or `run_…`. Released, since
/// that is what changes most. Says what the checker finds, if that is a mistake.
pub fn compile(bound: &Bound, name: &str, text: &str) -> Result<String, String> {
    let mut project = mosaic_check::Project::new();
    let package = project.add_package(name, "");
    project.add_file(
        package,
        &format!("{}.mos", bound.module),
        with_bodies(&bound.library),
    );
    let module = format!("use_{}", bound.module);
    project.add_file(package, &format!("{module}.mos"), text);
    let mut checked = mosaic_check::check(&project);
    let shown = |d| mosaic_base::render::text(project.sources(), d, false);
    // Names of JavaScript are only right in an `extern` block.
    let is_mistake = |d: &&mosaic_base::Diagnostic| d.is_error() && d.code != "naming.case";
    let mistakes = checked.diagnostics.iter().filter(is_mistake);
    let mistakes: Vec<String> = mistakes.map(shown).collect();
    if !mistakes.is_empty() {
        return Err(mistakes.join("\n"));
    }
    with_extern(&mut checked.program, bound);
    let keep = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    let passes = OptOptions {
        level: OptLevel::Release,
        keep_unused: true,
        ..Default::default()
    };
    let program = opt(program, &passes);
    let entries = (program.funcs.iter_enumerated())
        .map(|(id, func)| (id, func.name.to_string()))
        .filter(|(_, name)| name == "run" || name.starts_with("run_") && !name.contains('.'))
        .collect();
    let output = generate(&program, None, &Options::release(Entry::Functions(entries)))
        .map_err(|missing| format!("{missing:?}"))?;
    Ok(output.text("app.js").expect("a script").to_owned())
}

/// Runs each function of the program in Node, and gives their names with what they give, in the order of the names.
pub fn run(bound: &Bound, project: &Path, name: &str, text: &str) -> String {
    let app = format!("{name}.app.mjs");
    match compile(bound, name, text) {
        Ok(script) => std::fs::write(project.join(&app), script).unwrap(),
        Err(mistakes) => return mistakes,
    }
    let code = format!(
        "const app = await import('./{app}');\nfor (const name of Object.keys(app).sort()) {{\n  let end;\n  try {{ end = await app[name]() }} catch (e) {{ end = e.stack }}\n  console.log(name + ': ' + end);\n}}\n"
    );
    let file = project.join(format!("{name}.run.mjs"));
    std::fs::write(&file, code).unwrap();
    let output = Command::new("node")
        .arg(&file)
        .env("TZ", "UTC")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}
