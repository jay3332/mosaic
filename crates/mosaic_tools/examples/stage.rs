//! Where the time goes between the start of a command and a tree.

use std::rc::Rc;
use std::time::Instant;

use mosaic_interp::Options;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Session, Setup};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_tools::{Loader, Project};

unsafe extern "C" {
    fn clock() -> i64;
}

fn cpu() -> f64 {
    // SAFETY: it only reads a counter.
    unsafe { clock() as f64 / 1000.0 }
}

fn main() {
    let start = Instant::now();
    let mut last = start;
    let mut last_cpu = 0.0;
    let mut lap = |what: &str| {
        let now = Instant::now();
        let here = cpu();
        eprintln!("{what:20} {:8.2} ms {:8.2} cpu", (now - last).as_secs_f64() * 1000.0, here - last_cpu);
        last = now;
        last_cpu = here;
    };
    lap("start");
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap();
    let component = args.next();
    let project = Project::new();
    lap("std sources");
    drop(project);
    let loaded = Loader::default().load(path.as_ref());
    lap("load");
    loaded.project.parse_all();
    lap("parse");
    let checked = if std::env::var("ALL").is_ok() { mosaic_check::check(&loaded.project) } else { mosaic_check::diagnose(&loaded.project) };
    lap("check");
    assert!(checked.is_ok(), "{:#?}", checked.diagnostics);
    let options = MonoOptions {
        exported: false, tests: false, explores: false, specs: false,
        roots: component.iter().map(|c| mosaic_base::Symbol::new(c)).collect(),
        keep_all: false,
    };
    let program = mono_with(checked.program, &options).unwrap();
    lap("mono");
    let program = if std::env::var("NOOPT").is_ok() { program } else { opt(program, &OptOptions { keep_unused: true, ..OptOptions::default() }) };
    lap("opt");
    eprintln!("{} comps {} funcs", program.comps.len(), program.funcs.len());
    let program = Rc::new(program);
    let fonts = mosaic_text::FontDb::bundled();
    lap("fonts");
    drop(fonts);
    let setup = Setup { component, ..Setup::default() };
    let mut session = Session::start(program, Box::new(Memory::default()), setup, Options::default()).unwrap();
    lap("session");
    if let Some(trap) = session.stopped() { eprintln!("{trap:?}"); }
    let tree = session.tree();
    lap("tree");
    let problems = session.problems(false);
    lap("problems");
    let picture = session.picture();
    lap("picture");
    let png = mosaic_paint::png::encode(&picture);
    lap("png");
    eprintln!("{:20} {:8.2} ms", "all", start.elapsed().as_secs_f64() * 1000.0);
    eprintln!("{:20} {:8.2} cpu", "all", cpu());
    print!("{tree}{}", mosaic_scene::Problem::list(&problems));
    drop(png);
}
