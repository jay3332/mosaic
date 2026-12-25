//! Checks files or folders, and shows what is found: `cargo run -p mosaic_check --example check -- [--ir] [--opt] [--std] [path…]`.
//!
//! Without a path, only the standard library is checked. Each path is a project of its own. `--std` reads the library
//! from the folder `std` instead of using the one that was built in. `--opt` shows the program that is left after `mono` and
//! `opt`.

use std::path::Path;
use std::time::Instant;

use mosaic_base::Diagnostic;
use mosaic_check::{Project, check, load};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show_ir = args.iter().any(|a| a == "--ir");
    let show_opt = args.iter().any(|a| a == "--opt");
    let read_std = args.iter().any(|a| a == "--std");
    let report = |name: &str, mut project: Project| {
        if read_std {
            update_std(&mut project);
        }
        report(name, &project, show_ir, show_opt);
    };
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if paths.is_empty() {
        report("std", Project::new());
    }
    for path in paths {
        let place = Path::new(path);
        if place.is_dir() {
            let start = Instant::now();
            let loaded = load(place);
            println!("{path}: loaded in {:.1?}", start.elapsed());
            show(&loaded.project, &loaded.diagnostics);
            report(path, loaded.project);
        } else {
            let text = std::fs::read_to_string(place).expect("the file can be read");
            report(path, Project::single(path, text));
        }
    }
}

/// Replaces the files of the library by those in the folder `std`.
fn update_std(project: &mut Project) {
    let files: Vec<_> = project.files().filter(|f| project.is_std(*f)).collect();
    for file in files {
        let path = project.sources().file(file).path.clone();
        if let Ok(text) = std::fs::read_to_string(&path) {
            project.set_file(file, text);
        }
    }
}

fn show(project: &Project, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        print!(
            "{}",
            mosaic_base::render::text(project.sources(), diagnostic, false)
        );
    }
}

fn report(name: &str, project: &Project, show_ir: bool, show_opt: bool) {
    let start = Instant::now();
    let checked = check(project);
    let time = start.elapsed();
    show(project, &checked.diagnostics);
    let errors = checked.diagnostics.iter().filter(|d| d.is_error()).count();
    let warnings = checked.diagnostics.len() - errors;
    let files = project.sources().iter();
    let own = files.filter(|(id, _)| !project.is_std(*id));
    let lines: usize = own.map(|(_, file)| file.line_count()).sum();
    println!("{name}: {lines} lines, {errors} errors, {warnings} warnings, {time:.1?}");
    if show_ir {
        println!("{}", mosaic_ir::print::program(&checked.program));
    }
    if errors == 0 {
        for error in validate(&checked.program, Stage::Checked).iter().take(20) {
            println!("  invalid: {error}");
        }
        let options = MonoOptions {
            keep_all: !show_opt,
            ..Default::default()
        };
        match mono_with(checked.program, &options) {
            Ok(program) => {
                for error in validate(&program, Stage::Mono).iter().take(20) {
                    println!("  invalid copies: {error}");
                }
                let program = opt(program, &OptOptions::default());
                for error in validate(&program, Stage::Mono).iter().take(20) {
                    println!("  invalid after opt: {error}");
                }
                if show_opt {
                    println!("{}", mosaic_ir::print::program(&program));
                }
            }
            Err(error) => println!("  no copies: {}", error.message),
        }
    }
}
