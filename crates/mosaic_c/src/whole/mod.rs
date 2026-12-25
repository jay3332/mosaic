//! From a checked program to one that runs: takes out what isn't used, improves it, translates it, and builds it with the library that has the
//! windows, texts and pictures.

mod library;

use std::path::{Path, PathBuf};
use std::{error, fmt};

use mosaic_base::{Diagnostic, SourceMap, Symbol};
use mosaic_ir::{CompId, Optimize, Program, mono, opt};

pub use library::{Front, Library};

use crate::context::Options;
use crate::driver::{self, Build, Built};
use crate::file::File;
use crate::target::System;
use crate::views::Roots;
use crate::{Output, Problem, generate_program};

/// The script of a page that runs a program for the web: `await start(canvas, fetch("app.wasm"))`.
pub const PAGE: &str = include_str!("../../../mosaic_rt/web/mosaic.js");

/// A program to build.
#[derive(Clone, Debug)]
pub struct Whole<'a> {
    /// Where it runs, and what is important for it.
    pub options: &'a Options,
    /// The path of the component that the window shows, such as `counter.Counter`. Without it a program shows the windows of its `app`, or the
    /// component called `App`.
    pub component: Option<Symbol>,
    /// Where it can be seen.
    pub fronts: &'a [Front],
    /// Where the library with the windows comes from.
    pub library: Library<'a>,
    /// More C files, such as `sources` of `[link.x]` in `mosaic.toml`.
    pub extra: &'a [File],
    /// More arguments for the linker.
    pub link: &'a [String],
    /// Folders with headers of C libraries.
    pub include: &'a [PathBuf],
    /// Folders with C libraries.
    pub folders: &'a [PathBuf],
    /// Where compiled files are kept, for all programs of a person.
    pub cache: &'a Path,
    /// The program that is made.
    pub program: &'a Path,
}

/// Why there is no program.
#[derive(Debug)]
pub enum Error {
    /// Something in the source.
    Program(Box<Diagnostic>),
    /// Something that can't be translated.
    Problems(Vec<Problem>),
    /// Nothing says what the window shows.
    NothingToShow,
    /// The library with the windows can't be built.
    Library {
        /// What was run.
        command: String,
        /// What it said.
        message: String,
    },
    /// A compiler, a linker or a file.
    Build(driver::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Program(diagnostic) => write!(f, "{}", diagnostic.message),
            Self::Problems(problems) => {
                for (i, problem) in problems.iter().enumerate() {
                    let end = if i == 0 { "" } else { "\n" };
                    write!(f, "{end}{}", problem.text)?;
                }
                Ok(())
            }
            Self::NothingToShow => {
                f.write_str("the program has no `app` and no component called `App`, so there is nothing that a window could show")
            }
            Self::Library { command, message } => {
                write!(f, "`{command}` didn't work:\n{message}")
            }
            Self::Build(error) => write!(f, "{error}"),
        }
    }
}

impl error::Error for Error {}

impl From<driver::Error> for Error {
    fn from(error: driver::Error) -> Self {
        Self::Build(error)
    }
}

/// Builds a program that the checker has accepted.
///
/// # Errors
///
/// When the compiler or the library isn't there, or the program has something that can't be translated.
pub fn build(program: Program, sources: &SourceMap, whole: &Whole) -> Result<Built, Error> {
    let output = translate(program, sources, whole.options, whole.component)?;
    link(&output, whole)
}

/// The C of a program that the checker has accepted.
///
/// # Errors
///
/// When the program has something that can't be translated.
pub fn translate(
    program: Program,
    sources: &SourceMap,
    options: &Options,
    component: Option<Symbol>,
) -> Result<Output, Error> {
    let (program, main) = ready(program, options, component)?;
    let mut roots = Roots::app_of(&program);
    roots.main = main.or(roots.main);
    if roots.main.is_none() && program.app.is_none() {
        return Err(Error::NothingToShow);
    }
    let output = generate_program(&program, sources, options, roots);
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    Ok(output)
}

/// Leaves what the program uses, improves it, and finds the component.
fn ready(
    program: Program,
    options: &Options,
    component: Option<Symbol>,
) -> Result<(Program, Option<CompId>), Error> {
    let kept = mono::MonoOptions {
        roots: component.into_iter().collect(),
        ..mono::MonoOptions::default()
    };
    let program = mono::mono_with(program, &kept).map_err(Error::Program)?;
    let level = if options.develop {
        opt::OptOptions::default()
    } else {
        opt::OptOptions::release(options.optimize)
    };
    let program = opt::opt(program, &level);
    let main = component.and_then(|path| {
        let mut comps = program.comps.iter_enumerated();
        comps.find(|(_, comp)| comp.path == path).map(|(id, _)| id)
    });
    Ok((program, main))
}

/// Compiles the C and links it with the library.
///
/// # Errors
///
/// When a compiler or the library isn't there, or the parts don't fit together.
pub fn link(output: &Output, whole: &Whole) -> Result<Built, Error> {
    let target = whole.options.target;
    let level = match whole.options.optimize {
        _ if whole.options.develop => Optimize::Balanced,
        level => level,
    };
    let library = whole
        .library
        .get(target, level, whole.fronts, whole.cache)?;
    let mut link = vec![library.to_string_lossy().into_owned()];
    link.extend_from_slice(whole.link);
    link.extend(
        library::needs(target.system)
            .iter()
            .map(|&arg| arg.to_owned()),
    );
    let options = Options {
        page: target.system == System::Wasm,
        ..whole.options.clone()
    };
    let built = Build {
        options: &options,
        output,
        extra: whole.extra,
        link: &link,
        include: whole.include,
        folders: whole.folders,
        cache: whole.cache,
        program: whole.program,
    };
    Ok(built.run()?)
}
