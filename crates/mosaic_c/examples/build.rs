//! Builds a whole program:
//!
//! ```text
//! build FILE|FOLDER [PROGRAM] [--target aarch64-linux] [--front window|terminal|hidden]… [--optimize develop|balanced|speed|size|memory]
//!       [--component NAME] [--library libmosaic_rt.a] [--cache FOLDER] [--sanitize] [--tests] [-WHATEVER THE LINKER NEEDS]
//! ```
//!
//! Without a program it prints the C. With `--tests` it is a program that runs the `test` blocks.

use std::path::{Path, PathBuf};
use std::process::exit;

use mosaic_c::driver::{Link, Links};
use mosaic_c::whole::{self, Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_ir::Optimize;

fn fail(why: impl std::fmt::Display) -> ! {
    eprintln!("{why}");
    exit(1)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut paths, mut fronts, mut link) = (Vec::new(), Vec::new(), Vec::new());
    let (mut target, mut level) = (Target::host(), Some(Optimize::Balanced));
    let (mut component, mut library, mut sanitize, mut tests) = (None, None, false, false);
    let mut cache = std::env::temp_dir().join("mosaic-cache");
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .unwrap_or_else(|| fail(format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--target" => {
                let name = value();
                target =
                    Target::parse(&name).unwrap_or_else(|| fail(format!("{name} isn't a target")));
            }
            "--front" => fronts.push(match value().as_str() {
                "window" => Front::Window,
                "terminal" => Front::Terminal,
                "hidden" => Front::Hidden,
                other => fail(format!("{other} isn't a front")),
            }),
            "--optimize" => {
                level = match value().as_str() {
                    "develop" => None,
                    "balanced" => Some(Optimize::Balanced),
                    "speed" => Some(Optimize::Speed),
                    "size" => Some(Optimize::Size),
                    "memory" => Some(Optimize::Memory),
                    other => fail(format!("{other} isn't a level")),
                }
            }
            "--component" => component = Some(value()),
            "--library" => library = Some(PathBuf::from(value())),
            "--cache" => cache = PathBuf::from(value()),
            "--sanitize" => sanitize = true,
            "--tests" => tests = true,
            _ if arg.starts_with('-') => link.push(arg),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let Some(path) = paths.first() else {
        fail("a file, or a folder with a mosaic.toml")
    };
    let loaded = mosaic_check::load(path);
    let sources = loaded.project.sources();
    let mut checked = mosaic_check::check(&loaded.project);
    let mut is_wrong = false;
    for diagnostic in loaded.diagnostics.iter().chain(&checked.diagnostics) {
        if diagnostic.severity == mosaic_base::Severity::Error {
            is_wrong = true;
            eprint!("{}", mosaic_base::render::text(sources, diagnostic, false));
        }
    }
    if is_wrong {
        exit(1);
    }
    let component = component.map(|name| {
        checked.program.app = None;
        let mut comps = checked.program.comps.iter();
        let found = comps.find(|c| c.name == name.as_str());
        found
            .unwrap_or_else(|| fail(format!("there is no component {name}")))
            .path
    });
    if component.is_none()
        && !tests
        && let Err(diagnostic) = mosaic_check::start(&loaded.project, &mut checked)
    {
        fail(mosaic_base::render::text(sources, &diagnostic, false));
    }
    let options = Options {
        sanitize,
        tests,
        ..level.map_or_else(
            || Options::develop(target),
            |level| Options::release(target, level),
        )
    };
    let Some(program) = paths.get(1) else {
        match whole::translate(checked.program, sources, &options, component) {
            Ok(output) => output
                .files
                .iter()
                .for_each(|file| println!("{}", file.text)),
            Err(error) => fail(error),
        }
        return;
    };
    let mut links = Links::default();
    for package in &loaded.packages {
        for of in &package.links {
            let settings = of.for_target(target.system.name());
            links.add(
                Path::new(&package.folder),
                &Link {
                    library: &of.library,
                    include: &settings.include,
                    folders: &settings.folders,
                    sources: &settings.sources,
                    is_static: settings.is_static,
                },
            );
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let whole = Whole {
        options: &options,
        component,
        fronts: if fronts.is_empty() {
            &[Front::Window]
        } else {
            &fronts
        },
        library: library
            .as_deref()
            .map_or(Library::Source(&root), Library::File),
        extra: &[],
        link: &link,
        links: &links,
        cache: &cache,
        program,
    };
    match whole::build(checked.program, sources, &whole) {
        Ok(built) => eprintln!("{} of {} files compiled", built.compiled, built.files),
        Err(error) => fail(error),
    }
}
