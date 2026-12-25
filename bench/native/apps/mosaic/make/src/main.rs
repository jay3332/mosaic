//! Makes a native program: `make <file.mos> <program> <cache> [--optimize size] [--library libmosaic_rt.a]`.
//!
//! It is what `mosaic build` will do, with the same functions: check the source, translate it to C with `mosaic_c`, build the library of
//! `mosaic_rt` with Cargo, and link both.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, thread};

use mosaic_c::whole::{self, Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_ir::Optimize;
use mosaic_tools::{Answer, Style, View, Workspace};

/// Room for programs that are nested as deeply as the parser allows, as in `mosaic_cli`.
const STACK: usize = 128 << 20;

struct Wanted {
    source: PathBuf,
    program: PathBuf,
    cache: PathBuf,
    optimize: Optimize,
    library: Option<PathBuf>,
}

fn wanted() -> Result<Wanted, String> {
    let (mut paths, mut optimize, mut library) = (Vec::new(), Optimize::Balanced, None);
    let mut words = env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--optimize" => {
                optimize = match words.next().as_deref() {
                    Some("balanced") => Optimize::Balanced,
                    Some("speed") => Optimize::Speed,
                    Some("size") => Optimize::Size,
                    Some("memory") => Optimize::Memory,
                    _ => return Err("--optimize is balanced, speed, size or memory".into()),
                }
            }
            "--library" => library = words.next().map(PathBuf::from),
            _ => paths.push(PathBuf::from(word)),
        }
    }
    let [source, program, cache] = <[PathBuf; 3]>::try_from(paths).map_err(
        |_| "make <file.mos> <program> <cache> [--optimize size] [--library libmosaic_rt.a]",
    )?;
    Ok(Wanted {
        source,
        program,
        cache,
        optimize,
        library,
    })
}

fn make(wanted: &Wanted) -> Result<String, String> {
    let workspace = Workspace::open(&wanted.source).map_err(|e| e.text(Style::default()))?;
    let report = workspace.report(View::default());
    if !report.is_ok() {
        return Err(report.text(Style::default()));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../..");
    let library = match &wanted.library {
        Some(file) => Library::File(file),
        None => Library::Source(&root),
    };
    let options = Options::release(Target::host(), wanted.optimize);
    let whole = Whole {
        options: &options,
        component: None,
        fronts: &[Front::Window],
        library,
        extra: &[],
        link: &[],
        include: &[],
        folders: &[],
        cache: &wanted.cache,
        program: &wanted.program,
    };
    let program = workspace.checked().program.clone();
    let built = whole::build(program, workspace.sources(), &whole).map_err(|e| e.to_string())?;
    let size = wanted.program.metadata().map_or(0, |file| file.len());
    Ok(format!(
        "{}: {size} bytes, {} of {} C files compiled",
        wanted.program.display(),
        built.compiled,
        built.files
    ))
}

fn main() -> ExitCode {
    let work = thread::Builder::new()
        .stack_size(STACK)
        .spawn(|| wanted().and_then(|wanted| make(&wanted)));
    let done = work.expect("the system gives a thread").join();
    match done {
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
