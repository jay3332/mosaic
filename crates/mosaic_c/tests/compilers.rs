//! Other compilers accept the C too, without a warning: that of all functions of the library, of the examples and of the small programs.

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::parts::in_components;
use mosaic_base::Idx;
use mosaic_c::{Options, Target};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncBody, FuncId, Optimize, Ty};

const HERE: &str = env!("CARGO_MANIFEST_DIR");

/// Compilers with their arguments, the target that the C is for, and whether the program is one for development.
const COMPILERS: &[(&str, &[&str], &str, bool)] = &[
    ("clang", &["-fsyntax-only"], "x86_64-linux-gnu", false),
    (
        "clang",
        &["-fsyntax-only", "-DMOS_DEVELOP"],
        "x86_64-linux-gnu",
        true,
    ),
    // Some warnings of GCC come from its optimizer. It writes to the standard output, because it deletes the file for its output when there is a
    // mistake, and `/dev/null` with it if it may.
    ("gcc", &["-O2", "-S", "-o", "-"], "x86_64-linux-gnu", false),
    // The dialect and the predefined names of Visual C++, whose library is in `tests/msvc` as far as it is needed. It says nothing about
    // functions that aren't used.
    (
        "clang",
        &[
            "--target=x86_64-pc-windows-msvc",
            "-U__clang__",
            "-fsyntax-only",
            "-Imsvc",
            "-Wno-unused-function",
        ],
        "x86_64-windows-msvc",
        false,
    ),
    (
        "x86_64-w64-mingw32-gcc",
        &["-O1", "-S", "-o", "-"],
        "x86_64-windows-gnu",
        false,
    ),
];

fn sources() -> Vec<PathBuf> {
    let mut all = vec![Path::new(HERE).join("tests/of_std.mos")];
    for folder in ["tests/golden", "../../examples"] {
        let files = std::fs::read_dir(Path::new(HERE).join(folder))
            .expect("a folder")
            .flatten()
            .map(|e| e.path());
        all.extend(files.filter(|p| p.extension().is_some_and(|e| e == "mos")));
    }
    // To look into something: only the files with these names, as in `tests/programs`.
    if let Ok(only) = std::env::var("PROGRAMS") {
        all.retain(|p| {
            p.file_stem()
                .is_some_and(|name| only.split(',').any(|o| *o == *name))
        });
    }
    all.sort();
    all
}

#[test]
fn no_compiler_warns() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("compilers");
    let mut wrong = Vec::new();
    let mut count = 0;
    for path in sources() {
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let file = project.add_file(
            app,
            "main.mos",
            std::fs::read_to_string(&path).expect("a file"),
        );
        let checked = mosaic_check::check(&project);
        if !checked.is_ok() {
            continue;
        }
        let general = mono_with(
            checked.program,
            &MonoOptions {
                keep_all: true,
                ..MonoOptions::default()
            },
        )
        .expect("no endless types");
        let name = path.file_stem().and_then(|n| n.to_str()).expect("a name");
        for (at, (compiler, args, target, is_develop)) in COMPILERS.iter().enumerate() {
            if Command::new(compiler).arg("--version").output().is_err() {
                left_out(format_args!("{compiler} isn't here"));
                continue;
            }
            let of = if *is_develop {
                OptOptions::default()
            } else {
                OptOptions::release(Optimize::Speed)
            };
            let program = opt(
                general.clone(),
                &OptOptions {
                    keep_unused: true,
                    stay: &mosaic_c::STAY,
                    ..of
                },
            );
            let target = Target::parse(target).expect("a target");
            let mut options = if *is_develop {
                Options::develop(target)
            } else {
                Options::release(target, Optimize::Speed)
            };
            let in_components = in_components(&program, &[]);
            // What sees the layer behind an effect only runs as a shader.
            let sees_layer = |id: FuncId| {
                let func = &program.funcs[id];
                let mut params = func.locals.raw.iter().take(func.params as usize);
                params.any(|local| match program.types.get(local.ty) {
                    Ty::Opaque(id) => program.opaques[*id].name.as_str() == "Layer",
                    _ => false,
                })
            };
            // All of the library is compiled once, with the functions that use it.
            let is_wanted = |id: FuncId| name == "std" || program.funcs[id].span.file == file;
            let has_c = |id: FuncId| {
                is_wanted(id)
                    && !in_components[id.index()]
                    && !sees_layer(id)
                    && program.funcs[id].captures == 0
                    && program.funcs[id].owner.is_none()
                    && !matches!(program.funcs[id].body, FuncBody::None)
            };
            options.exports = program.funcs.indices().filter(|id| has_c(*id)).collect();
            let output = mosaic_c::generate(&program, project.sources(), &options);
            if let Some(first) = output.problems.first() {
                wrong.push(format!("{name}: {first:?}"));
            }
            let to = folder.join(format!("{name}_{at}"));
            std::fs::create_dir_all(&to).expect("a folder");
            for file in &output.files {
                std::fs::write(to.join(&file.name), &file.text).expect("can be written");
                if !file.name.ends_with(".c") {
                    continue;
                }
                let args = args.iter().map(|arg| {
                    if *arg == "-Imsvc" {
                        format!("-I{HERE}/tests/msvc")
                    } else {
                        (*arg).to_owned()
                    }
                });
                let done = Command::new(compiler)
                    .args([
                        "-std=c11",
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                        &format!("-I{HERE}/runtime/include"),
                    ])
                    .args(args)
                    .arg(to.join(&file.name))
                    .output()
                    .expect("the compiler runs");
                count += 1;
                if !done.status.success() {
                    let text = String::from_utf8_lossy(&done.stderr).into_owned();
                    // Each with the line that it is about.
                    let lines: Vec<&str> = text.lines().collect();
                    let first = (0..lines.len()).filter(|at| lines[*at].contains("error: "));
                    let first: Vec<&str> = first
                        .flat_map(|at| lines[at..].iter().take(2).copied())
                        .take(10)
                        .collect();
                    wrong.push(format!(
                        "{compiler} {at}, {}: {} errors\n{}",
                        to.join(&file.name).display(),
                        text.matches("error: ").count(),
                        first.join("\n")
                    ));
                }
            }
        }
    }
    assert!(count > 0 && wrong.is_empty(), "{}", wrong.join("\n"));
    _ = std::fs::remove_dir_all(&folder);
}
