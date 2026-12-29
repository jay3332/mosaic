//! Prints the C that a file becomes: `c file.mos [release] [name]…`. With names, only these functions and what they need.

use mosaic_c::{Options, Target};
use mosaic_check::Project;
use mosaic_ir::{Optimize, mono, opt};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a file");
    let mut names: Vec<String> = args.collect();
    let is_release = names.iter().any(|n| n == "release");
    names.retain(|n| n != "release");
    let source = std::fs::read_to_string(&path).expect("a file that can be read");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", source.as_str());
    let checked = mosaic_check::check(&project);
    for diagnostic in &checked.diagnostics {
        eprintln!("{}: {}", diagnostic.code, diagnostic.message);
    }
    if !checked.is_ok() {
        std::process::exit(1);
    }
    let program = mono::mono_with(
        checked.program,
        &mono::MonoOptions {
            keep_all: true,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let options = if is_release {
        opt::OptOptions::release(Optimize::Balanced)
    } else {
        opt::OptOptions::default()
    };
    let program = opt::opt(
        program,
        &opt::OptOptions {
            keep_unused: true,
            stay: &mosaic_c::STAY,
            ..options
        },
    );
    let roots: Vec<_> = program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| {
            f.span.file == file
                && f.captures == 0
                && (names.is_empty() || names.iter().any(|n| n == f.name.as_str()))
        })
        .map(|(id, _)| id)
        .collect();
    let mut options = if is_release {
        Options::release(Target::host(), Optimize::Balanced)
    } else {
        Options::develop(Target::host())
    };
    options.exports = roots;
    let output = mosaic_c::generate(&program, project.sources(), &options);
    for file in output
        .files
        .iter()
        .chain(output.libraries.iter().map(|l| &l.file))
    {
        println!("// ===== {}\n{}", file.name, file.text);
    }
    for problem in output.problems {
        eprintln!("{problem:?}");
    }
}
