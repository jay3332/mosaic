//! Temporary. `second_look tests <std> <file.mos> [filter]`, `second_look js <std> <file.mos> <folder>`, `second_look jstests <std> <file.mos> <folder>`
use mosaic_check::package::load;
use mosaic_check::{check, start};
use mosaic_interp::tools::{TestOptions, run_tests};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};
use std::path::Path;
use std::process::exit;

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(work).unwrap().join().unwrap();
}

fn work() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (what, library, path) = (args[0].as_str(), Path::new(&args[1]), args[2].as_str());
    let in_std = path.starts_with("std/");
    let mut project = load(if in_std { args[3].as_str() } else { path }).project;
    let known: Vec<_> = project.files().filter(|file| project.is_std(*file)).collect();
    for file in known {
        let path = project.sources().file(file).path.clone();
        let text = std::fs::read_to_string(library.join(path.strip_prefix("std/").unwrap_or(&path))).unwrap();
        project.set_file(file, text);
    }
    let mut checked = check(&project);
    if what == "js" {
        if let Err(d) = start(&project, &mut checked) { println!("{}", d.message); exit(1) }
    }
    let mut wrong = false;
    for d in checked.diagnostics.iter().filter(|d| d.is_error()) {
        println!("{}", mosaic_base::render::text(project.sources(), d, false));
        wrong = true;
    }
    if wrong { exit(1) }
    let tests = what != "js";
    let program = mono_with(checked.program, &MonoOptions { tests, ..MonoOptions::app() }).map_err(|e| e.message).unwrap();
    if what == "tests" {
        let files: Vec<_> = project.files().filter(|f| if in_std { project.sources().file(*f).path == path } else { !project.is_std(*f) }).collect();
        let options = TestOptions {
            filter: args.get(if in_std { 4 } else { 3 }).cloned(),
            files,
            threads: 2,
            time_limit: std::time::Duration::from_secs(120),
            ..TestOptions::default()
        };
        let report = run_tests(&program, project.sources(), &options, &mut |_| {});
        print!("{}", report.to_text());
        exit(i32::from(report.failed() > 0));
    }
    let program = opt(program, &OptOptions { level: OptLevel::Release, ..OptOptions::default() });
    let options = Options::release(if tests { Entry::Tests } else { Entry::App });
    let folder = Path::new(if in_std { &args[4] } else { &args[3] });
    match generate(&program, Some(project.sources()), &options) {
        Ok(output) => {
            for file in &output.files {
                let path = folder.join(&file.path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, &file.text).unwrap();
            }
            for (path, size) in output.manifest() { println!("{path}: {size}"); }
        }
        Err(missing) => {
            for m in &missing { println!("missing: {} at {:?}", m.what, m.at); }
            exit(1)
        }
    }
}
