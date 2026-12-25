//! Prints the C that a whole program becomes: `app file.mos [develop]`.

use mosaic_c::{Options, Roots, Target};
use mosaic_check::Project;
use mosaic_ir::{CompKind, Component, Optimize, mono, opt};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a file");
    let is_develop = args.next().is_some_and(|arg| arg == "develop");
    let source = std::fs::read_to_string(&path).expect("a file that can be read");
    let name = path.rsplit('/').next().unwrap_or(&path);
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, name, source.as_str());
    let checked = mosaic_check::check(&project);
    for diagnostic in &checked.diagnostics {
        eprintln!("{}: {}", diagnostic.code, diagnostic.message);
    }
    if !checked.is_ok() {
        std::process::exit(1);
    }
    let mut program = checked.program;
    // Without an `app` the file shows its last component.
    let is_shown = |c: &&Component| {
        matches!(c.kind, CompKind::View) && c.generics.is_empty() && c.span.file == file
    };
    let is_complete = |c: &&Component| c.exported && c.props.iter().all(|p| p.default.is_some());
    let shown = || program.comps.iter().rev().filter(is_shown);
    let main = (shown().find(is_complete)).or_else(|| shown().next());
    let main = main.map(|c| c.path);
    let kept = mono::MonoOptions {
        roots: main.filter(|_| program.app.is_none()).into_iter().collect(),
        ..mono::MonoOptions::default()
    };
    program = mono::mono_with(program, &kept).unwrap_or_else(|e| panic!("{e:?}"));
    let (level, options) = if is_develop {
        (opt::OptOptions::default(), Options::develop(Target::host()))
    } else {
        (
            opt::OptOptions::release(Optimize::Balanced),
            Options::release(Target::host(), Optimize::Balanced),
        )
    };
    let program = opt::opt(program, &level);
    let mut roots = Roots::app_of(&program);
    if program.app.is_none() {
        roots.main = main.and_then(|main| {
            let mut comps = program.comps.iter_enumerated();
            comps.find(|(_, c)| c.path == main).map(|(id, _)| id)
        });
    }
    let output = mosaic_c::generate_program(&program, project.sources(), &options, roots);
    for file in &output.files {
        println!("{}", file.text);
    }
    for problem in output.problems {
        eprintln!("{problem:?}");
    }
}
