//! Makes a native program from a package: `make <package> <program> <cache> [--release]`, and says how long each part took.
//!
//! These are the functions that `mosaic build` will call: check the source, translate it to C with `mosaic_c`, compile the C files that
//! changed, and link them with the library of `mosaic_rt`, which stays in the cache once it is built.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use std::{env, thread};

use mosaic_c::driver::Links;
use mosaic_c::whole::{self, Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_ir::Optimize;
use mosaic_tools::{Answer, Style, View, Workspace};

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
const STACK: usize = 128 << 20;

fn make() -> Result<String, String> {
    let (flags, paths): (Vec<_>, Vec<_>) =
        env::args().skip(1).partition(|arg| arg.starts_with("--"));
    let [source, program, cache] = <[String; 3]>::try_from(paths)
        .map_err(|_| "make <package> <program> <cache> [--release]")?
        .map(PathBuf::from);
    let began = Instant::now();
    let workspace = Workspace::open(&source).map_err(|e| e.text(Style::default()))?;
    let report = workspace.report(View::default());
    if !report.is_ok() {
        return Err(report.text(Style::default()));
    }
    let checked = began.elapsed();
    let options = if flags.iter().any(|flag| flag == "--release") {
        Options::release(Target::host(), Optimize::Balanced)
    } else {
        Options::develop(Target::host())
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let tree = workspace.checked().program.clone();
    let output =
        whole::translate(tree, workspace.sources(), &options, None).map_err(|e| e.to_string())?;
    let translated = began.elapsed();
    let whole = Whole {
        options: &options,
        component: None,
        fronts: &[Front::Window],
        library: Library::Source(&root),
        extra: &[],
        link: &[],
        links: &Links::default(),
        cache: &cache,
        program: &program,
    };
    let built = whole::link(&output, &whole).map_err(|e| e.to_string())?;
    let size = program.metadata().map_or(0, |file| file.len());
    Ok(format!(
        "checked after {} ms, translated after {} ms, ready after {} ms: {size} bytes, {} of {} C files compiled",
        checked.as_millis(),
        translated.as_millis(),
        began.elapsed().as_millis(),
        built.compiled,
        built.files,
    ))
}

fn main() -> ExitCode {
    let work = thread::Builder::new().stack_size(STACK).spawn(make);
    match work.expect("the system gives a thread").join() {
        Ok(Ok(said)) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Ok(Err(why)) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
        Err(_) => ExitCode::FAILURE,
    }
}
