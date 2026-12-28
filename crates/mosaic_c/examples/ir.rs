//! Prints the IR of a file as the generator gets it: `cargo run --example ir -- file.mos [release]`.
use mosaic_ir::{Optimize, mono, opt, print};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a file");
    let release = args.next().is_some_and(|a| a == "release");
    let source = std::fs::read_to_string(&path).expect("the file");
    let mut project = mosaic_check::Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source.as_str());
    let checked = mosaic_check::check(&project);
    for d in &checked.diagnostics {
        eprintln!("{}: {}", d.code, d.message);
    }
    let options = mono::MonoOptions {
        keep_all: true,
        ..mono::MonoOptions::default()
    };
    let program = mono::mono_with(checked.program, &options).unwrap_or_else(|e| panic!("{e:?}"));
    let options = if release {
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
    println!("{}", print::program(&program));
}
