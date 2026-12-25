//! Prints the C that a whole program becomes: `app file.mos [develop]`.

use mosaic_c::{Options, Roots, Target};
use mosaic_check::Project;
use mosaic_ir::{Optimize, mono, opt};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a file");
    let is_develop = args.next().is_some_and(|arg| arg == "develop");
    let source = std::fs::read_to_string(&path).expect("a file that can be read");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, path.as_str(), source.as_str());
    let checked = mosaic_check::check(&project);
    for diagnostic in &checked.diagnostics {
        eprintln!("{}: {}", diagnostic.code, diagnostic.message);
    }
    if !checked.is_ok() {
        std::process::exit(1);
    }
    let program = mono::mono(checked.program).unwrap_or_else(|e| panic!("{e:?}"));
    let (level, options) = if is_develop {
        (opt::OptOptions::default(), Options::develop(Target::host()))
    } else {
        (
            opt::OptOptions::release(Optimize::Balanced),
            Options::release(Target::host(), Optimize::Balanced),
        )
    };
    let program = opt::opt(program, &level);
    let roots = Roots::app_of(&program);
    let output = mosaic_c::generate_program(&program, project.sources(), &options, roots);
    for file in &output.files {
        println!("{}", file.text);
    }
    for problem in output.problems {
        eprintln!("{problem:?}");
    }
}
