//! Checks files or folders, and shows what is found: `cargo run -p mosaic_check --example check -- [--ir] [path…]`.
//!
//! Without a path, only the standard library is checked. Each path is a project of its own.

use std::path::Path;
use std::time::Instant;

use mosaic_base::Diagnostic;
use mosaic_check::{Project, check, load};
use mosaic_ir::validate::{Stage, validate};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show_ir = args.iter().any(|a| a == "--ir");
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if paths.is_empty() {
        report("std", &Project::new(), show_ir);
    }
    for path in paths {
        let place = Path::new(path);
        if place.is_dir() {
            let start = Instant::now();
            let loaded = load(place);
            println!("{path}: loaded in {:.1?}", start.elapsed());
            show(&loaded.project, &loaded.diagnostics);
            report(path, &loaded.project, show_ir);
        } else {
            let text = std::fs::read_to_string(place).expect("the file can be read");
            report(path, &Project::single(path, text), show_ir);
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

fn report(name: &str, project: &Project, show_ir: bool) {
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
    }
}
