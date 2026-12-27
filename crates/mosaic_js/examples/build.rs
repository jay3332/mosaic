//! Builds one file into a folder, to look at what the generator makes of it.
//!
//! `cargo run -p mosaic_js --example build -- <file.mos or folder of a package> <folder> [flags]`
//!
//! - `--dev`: a script for people. With `--opt` it is still the program of release builds.
//! - `--pages`: the first screen is in the HTML, which release builds have anyway.
//! - `--tests`: the tests instead of the app.
//! - `--ir`: prints the program as the generator gets it.

use std::error::Error;
use std::path::Path;

use mosaic_check::{check, load, start};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::print;
use mosaic_js::{Entry, Options, generate};

fn main() -> Result<(), Box<dyn Error>> {
    let (flags, paths): (Vec<_>, Vec<_>) = std::env::args()
        .skip(1)
        .partition(|arg| arg.starts_with("--"));
    let has = |flag: &str| flags.iter().any(|f| f == flag);
    let [file, rest @ ..] = &*paths else {
        return Err("which file?".into());
    };
    let project = load(file).project;
    let mut checked = check(&project);
    if !has("--tests") {
        start(&project, &mut checked).map_err(|d| d.message)?;
    }
    for d in checked.diagnostics.iter().filter(|d| d.is_error()) {
        eprintln!("{}", mosaic_base::render::text(project.sources(), d, false));
    }
    if !checked.is_ok() {
        return Err("the program has errors".into());
    }
    let options = MonoOptions {
        tests: has("--tests"),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &options).map_err(|e| e.message)?;
    let level = if has("--dev") && !has("--opt") {
        OptLevel::Dev
    } else {
        OptLevel::Release
    };
    let program = opt(
        program,
        &OptOptions {
            level,
            ..OptOptions::default()
        },
    );
    if has("--ir") {
        println!("{}", print::program(&program));
        return Ok(());
    }
    let entry = if has("--tests") {
        Entry::Tests
    } else {
        Entry::App
    };
    let mut options = if has("--dev") {
        Options::dev(entry)
    } else {
        Options::release(entry)
    };
    options.prerender |= has("--pages");
    match generate(&program, Some(project.sources()), &options) {
        Ok(output) => {
            let folder = Path::new(rest.first().ok_or("which folder?")?);
            for file in &output.files {
                let path = folder.join(&file.path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(path, &file.text)?;
            }
            for (path, size) in output.manifest() {
                println!("{path}: {size}");
            }
            for (place, asks) in &output.empty {
                println!("{place} is made in the browser: the program asks for {asks}");
            }
            for need in &output.needs {
                let at = project.sources().locate(need.at);
                println!("the script is there for {} {} at {at}", need.what, need.why);
            }
            Ok(())
        }
        Err(missing) => {
            for m in &missing {
                eprintln!("missing: {} at {:?}", m.what, m.at);
            }
            Err("the generator can't do that yet".into())
        }
    }
}
