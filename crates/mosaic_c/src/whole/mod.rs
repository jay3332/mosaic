//! From a checked program to one that runs: takes out what isn't used, improves it, translates it, and builds it with the library that has the
//! windows, texts and pictures.

mod library;

use std::path::Path;
use std::{error, fmt};

use mosaic_base::{Diagnostic, SourceMap, Span, Symbol};
use mosaic_ir::{App, CompId, Fidelity, Optimize, Program, ThemeId, Window, mono, opt};

pub use library::{Front, Library};

use crate::context::Options;
use crate::driver::{self, Build, Built, Links};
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
    /// The path of the component that the window shows, such as `counter.Counter`. Without it a program shows the windows of its `app`, which
    /// `mosaic_check::start` gives to those without one.
    pub component: Option<Symbol>,
    /// Where it can be seen.
    pub fronts: &'a [Front],
    /// Where the library with the windows comes from.
    pub library: Library<'a>,
    /// More C files.
    pub extra: &'a [File],
    /// More arguments for the linker.
    pub link: &'a [String],
    /// Where C libraries are: `[link.x]` in `mosaic.toml`.
    pub links: &'a Links,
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
    /// The component that the window shows needs something that nobody gives.
    NeedsValue {
        /// The component.
        component: Symbol,
        /// The property.
        property: Symbol,
    },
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
                f.write_str("the program has no `app` and no such component, so there is nothing that a window could show")
            }
            Self::NeedsValue {
                component,
                property,
            } => write!(f, "`{component}` needs a value for `{property}`"),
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
    let mut program = program;
    if options.tests {
        return translate_tests(program, sources, options);
    }
    if let Some(path) = component {
        let mut comps = program.comps.iter_enumerated();
        let (comp, shown) = comps
            .find(|(_, comp)| comp.path == path)
            .ok_or(Error::NothingToShow)?;
        if let Some(prop) = shown.props.iter().find(|p| p.default.is_none()) {
            return Err(Error::NeedsValue {
                component: shown.name,
                property: shown.cells[prop.cell].name,
            });
        }
        program.app = Some(app_of(&program, comp));
    }
    if program.app.is_none() {
        return Err(Error::NothingToShow);
    }
    let program = ready(program, options)?;
    let roots = Roots::app_of(&program);
    let output = generate_program(&program, sources, options, roots);
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    Ok(output)
}

/// The C of a program that runs the `test` blocks: each one in a process of its own, or only one of them with `--run` and its number.
fn translate_tests(
    mut program: Program,
    sources: &SourceMap,
    options: &Options,
) -> Result<Output, Error> {
    // Tests open their own windows, and get only what they give themselves. The themes and the routes are those of the program.
    let mut app = program.app.take().unwrap_or_else(|| usual_app(&program));
    app.windows.clear();
    app.provides.clear();
    program.app = Some(app);
    let only = mono::MonoOptions {
        tests: true,
        ..mono::MonoOptions::app()
    };
    let program = mono::mono_with(program, &only).map_err(Error::Program)?;
    let mut program = opt::opt(program, &level(options));
    let tests = crate::testing::prepare(&mut program);
    let output = generate_program(&program, sources, options, Roots::tests_of(tests));
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    Ok(output)
}

/// An app with one window that shows a component, with the themes that programs have usually. What the `app` of the program says stays.
pub fn app_of(program: &Program, comp: CompId) -> App {
    let shown = &program.comps[comp];
    let windows = vec![Window {
        name: shown.name,
        titles: Vec::new(),
        comp,
        args: Vec::new(),
    }];
    if let Some(app) = &program.app {
        return App {
            windows,
            ..app.clone()
        };
    }
    App {
        name: shown.name,
        id: shown.path.to_string(),
        title: shown.name.to_string(),
        windows,
        span: shown.span,
        ..usual_app(program)
    }
}

/// An app without windows, with the usual themes.
fn usual_app(program: &Program) -> App {
    let named = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes
            .find(|(_, theme)| theme.name == name)
            .map(|(id, _)| id)
    };
    let theme = named("Base").unwrap_or(ThemeId(0));
    App {
        name: Symbol::new("app"),
        id: "app".to_owned(),
        title: "app".to_owned(),
        titles: Vec::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme,
        dark_theme: named("BaseDark").unwrap_or(theme),
        terminal_theme: named("TerminalTheme").unwrap_or(theme),
        terminal_dark_theme: named("TerminalThemeDark").unwrap_or(theme),
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: Vec::new(),
        routes: Vec::new(),
        provides: Vec::new(),
        span: Span::default(),
    }
}

/// Leaves what the program uses, and improves it.
fn ready(program: Program, options: &Options) -> Result<Program, Error> {
    let program = mono::mono(program).map_err(Error::Program)?;
    Ok(opt::opt(program, &level(options)))
}

fn level(options: &Options) -> opt::OptOptions {
    if options.develop {
        opt::OptOptions::default()
    } else {
        opt::OptOptions::release(options.optimize)
    }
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
    let library = (whole.library).get(
        target,
        level,
        whole.fronts,
        whole.options.tests,
        whole.cache,
    )?;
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
        links: whole.links,
        cache: whole.cache,
        program: whole.program,
    };
    Ok(built.run()?)
}
