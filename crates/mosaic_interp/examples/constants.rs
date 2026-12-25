//! How long the constants of a package take: `cargo run -p mosaic_interp --features check --example constants -- folder [level]`.
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use std::rc::Rc;
use std::time::Instant;

fn memory() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|l| l.starts_with("VmHWM"));
    line.unwrap_or("").to_owned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let loaded = mosaic_check::load(std::path::Path::new(&args[1]));
    let start = Instant::now();
    let checked = mosaic_check::check(&loaded.project);
    for d in checked.diagnostics.iter().filter(|d| d.is_error()) {
        println!(
            "{}",
            mosaic_base::render::text(loaded.project.sources(), d, false)
        );
    }
    println!("check {:.2?} {}", start.elapsed(), memory());
    let start = Instant::now();
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &options).expect("it ends");
    println!("mono {:.2?} {}", start.elapsed(), memory());
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let start = Instant::now();
        let options = OptOptions {
            level,
            keep_unused: true,
            ..Default::default()
        };
        let program = Rc::new(opt(program.clone(), &options));
        println!("opt {level:?} {:.2?} {}", start.elapsed(), memory());
        let start = Instant::now();
        let mut runtime = Runtime::new(
            program.clone(),
            Box::new(Memory::default()),
            Options::default(),
        );
        println!("new {:.2?}", start.elapsed());
        for name in ["count", "again"] {
            let found = program
                .funcs
                .iter_enumerated()
                .find(|(_, f)| f.name.as_str() == name);
            let Some((id, _)) = found else { continue };
            let start = Instant::now();
            let result = runtime.call(id, &mut []);
            println!("{name} {result:?} {:.2?} {}", start.elapsed(), memory());
        }
    }
}
