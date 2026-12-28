//! Programs whose functions become foreign ones.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_base::{SourceMap, Span};
use mosaic_c::File;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Extern, ExternFunc, ExternId, FuncBody, FuncId, Optimize, Program};

use super::interp::expected;
use super::{End, Ran, difference, run_with, ways};

/// A program that is right, without type parameters.
pub fn checked(source: &str) -> Program {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{errors:#?}");
    mono_with(
        checked.program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types")
}

/// Makes functions of the program foreign: by name, with the expression in the other language if it isn't the name.
pub fn attach(program: &mut Program, lang: &str, source: &str, all: &[(&str, &str)]) {
    let id = ExternId(program.externs.len() as u32);
    let mut funcs = Vec::new();
    for (index, (name, foreign)) in all.iter().enumerate() {
        let func = program
            .funcs
            .iter_enumerated()
            .find(|(_, f)| f.name.as_str() == *name)
            .unwrap_or_else(|| panic!("no {name}"))
            .0;
        program.funcs[func].body = FuncBody::Extern(id, index as u32);
        program.funcs[func].is_pure = false;
        funcs.push(ExternFunc {
            func,
            foreign: (!foreign.is_empty()).then(|| (*foreign).to_owned()),
            outs: Vec::new(),
            memory: Vec::new(),
            keeps: Vec::new(),
            is_const: false,
        });
    }
    program.externs.push(Extern {
        lang: lang.into(),
        source: source.into(),
        options: Vec::new(),
        funcs,
        span: Span::default(),
    });
}

/// All functions without parameters whose names start with `case`, without the lambdas in them.
pub fn cases(program: &Program) -> Vec<FuncId> {
    program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| {
            let name = f.name.as_str();
            name.starts_with("case") && !name.contains(".lambda") && f.params + f.captures == 0
        })
        .map(|(id, _)| id)
        .collect()
}

/// A program with foreign functions, its cases, and what they do with the bodies that these functions have in Mosaic.
pub fn attached(
    text: &str,
    lang: &str,
    source: &str,
    all: &[(&str, &str)],
) -> (Program, Vec<FuncId>, Vec<Ran>) {
    let program = checked(text);
    let right = expected(&Rc::new(program.clone()), &cases(&program))
        .into_iter()
        .map(|ran| ran.expect("it ends"))
        .collect();
    let mut program = program;
    attach(&mut program, lang, source, all);
    let program = opt(
        program,
        &OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Speed)
        },
    );
    let cases = cases(&program);
    (program, cases, right)
}

/// A folder with a file, and sources whose module is in it.
pub fn folder(name: &str, file: &str, text: &str) -> (PathBuf, SourceMap) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join(file), text).expect("written");
    let mut sources = SourceMap::default();
    sources.add(folder.join("main.mos").to_string_lossy(), "");
    (folder, sources)
}

/// Runs functions with the first `count` ways, and compares what they do.
pub fn compare(
    program: &Program,
    sources: &SourceMap,
    cases: &[FuncId],
    right: &[Ran],
    more: &[File],
    count: usize,
) {
    for way in ways(count) {
        let ran = run_with(program, sources, cases, &way, &[f64::INFINITY], more, &[])
            .unwrap_or_else(|e| panic!("{}: {e}", way.name))
            .remove(0);
        for ((ran, right), case) in ran.into_iter().zip(right).zip(cases) {
            let ran = match ran.end {
                End::Stop { code, message, .. } => Ran {
                    end: End::Stop {
                        code,
                        message,
                        line: 0,
                    },
                    printed: ran.printed,
                },
                _ => ran,
            };
            assert!(
                ran == *right,
                "{}, {}: {}",
                way.name,
                program.funcs[*case].name,
                difference(&ran, right)
            );
        }
    }
}

/// A stop, as [`compare`] wants it.
pub fn stop(code: &str, message: &str) -> End {
    End::Stop {
        code: code.into(),
        line: 0,
        message: message.into(),
    }
}
