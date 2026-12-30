//! From a checked program to one that runs: takes out what isn't used, improves it, translates it, and builds it with the library that has the
//! windows, texts and pictures.

mod card;
mod device;
mod library;
mod line;
mod sound;

pub use sound::{plays_from_elsewhere, plays_in_background};

use std::path::{Path, PathBuf};
use std::{error, fmt};

use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, SourceMap, Span, Symbol};
use mosaic_ir::{App, CompId, Fidelity, Optimize, Program, Window, intrinsics, mono, opt};

pub use card::Card;
pub use device::{ForDevice, translate_for_device};
pub use library::{Front, Library, made, stamps, stamps_in};
pub use line::Line;

use crate::context::{Linked, Options, Renderer};
use crate::driver::{self, Build, Built, Compiler, Links};
use crate::file::File;
use crate::target::System;
use crate::views::Roots;
use crate::{Exports, Output, Problem, generate_program};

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
    /// The program needs the renderer for graphics cards, and [`Library::Ready`] has none.
    NoRenderer,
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
            Self::NoRenderer => {
                f.write_str("this program needs the renderer for graphics cards, which this Mosaic doesn't have")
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
    let system = whole.options.target.system.name();
    let platform = match whole.fronts {
        [Front::Window | Front::Line | Front::Asks] => Some(system),
        [Front::Terminal] => Some("terminal"),
        // It turns out when it runs, or a test compares it with something else.
        _ => None,
    };
    let platform = platform.map(Symbol::new);
    let has_window = whole.fronts.contains(&Front::Window);
    let output = translate_for(
        program,
        sources,
        whole.options,
        whole.component,
        platform,
        has_window,
    )?;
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
    translate_for(program, sources, options, component, None, false)
}

/// The same for one platform, if it is known: then what only others need is left out. Only programs with a window are painted with a card.
fn translate_for(
    program: Program,
    sources: &SourceMap,
    options: &Options,
    component: Option<Symbol>,
    platform: Option<Symbol>,
    has_window: bool,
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
    if let Some(func) = program.app.as_ref().and_then(|app| app.on_stop) {
        return Err(Error::Problems(vec![Problem {
            span: program.funcs[func].span,
            text: "`on stop` doesn't work in native programs yet".into(),
        }]));
    }
    let (program, decoders) = ready(program, options, platform)?;
    let mut options = options.clone();
    let card = has_window.then(|| Card::of(&program, &options)).flatten();
    if has_window && card.is_none() {
        // A finished library may have the renderer for cards all the same.
        options.renderer = Renderer::Software;
    }
    options.kernels = true;
    let roots = Roots::app_of(&program);
    let output = written(&program, sources, &options, roots);
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    let sound = sound::features(&output.files, decoders);
    Ok(Output {
        card,
        sound,
        ..output
    })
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
    app.on_stop = None;
    program.app = Some(app);
    let only = mono::MonoOptions {
        tests: true,
        ..mono::MonoOptions::app()
    };
    let step = progress::begin(What::Optimizing);
    let program = mono::mono_with(program, &only).map_err(Error::Program)?;
    let mut program = improved(program, options);
    drop(step);
    let tests = crate::testing::prepare(&mut program);
    let output = written(&program, sources, options, Roots::tests_of(tests));
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    Ok(output)
}

/// An app with one window that shows a component, with the themes that programs have usually. What the `app` of the program says stays, except for its last moment.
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
            on_stop: None,
            is_command: false,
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
    let usual = program.usual;
    App {
        name: Symbol::new("app"),
        id: "app".to_owned(),
        title: "app".to_owned(),
        titles: Vec::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme: usual.light,
        dark_theme: usual.dark,
        terminal_theme: usual.terminal,
        terminal_dark_theme: usual.terminal_dark,
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: None,
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: Vec::new(),
        contexts: Vec::new(),
        routes: Vec::new(),
        files: Vec::new(),
        own_answer: None,
        site: None,
        schemes: Vec::new(),
        file_types: Vec::new(),
        once: None,
        reasons: Vec::new(),
        provides: Vec::new(),
        on_stop: None,
        is_command: false,
        span: Span::default(),
    }
}

/// The C of a library with these components and functions of a program that the checker has accepted, and its header.
///
/// # Errors
///
/// When the program has something that can't be translated, or an export has something that C has nothing like.
pub fn translate_library(
    program: Program,
    sources: &SourceMap,
    options: &Options,
    exports: &Exports,
) -> Result<Output, Error> {
    if let Some(wrong) = exports.same_names(&program) {
        return Err(Error::Program(Box::new(wrong)));
    }
    let mut program = program;
    // The theme and the services are those of the program. Whoever has an instance is what is around it.
    let mut app = program.app.take().unwrap_or_else(|| usual_app(&program));
    app.windows.clear();
    app.routes.clear();
    app.on_stop = None;
    program.app = Some(app);
    crate::exports::keep(&mut program, &exports.funcs);
    let paths: Vec<Symbol> = exports
        .comps
        .iter()
        .map(|comp| program.comps[*comp].path)
        .collect();
    let only = mono::MonoOptions {
        tests: true,
        roots: paths.clone(),
        ..mono::MonoOptions::app()
    };
    let step = progress::begin(What::Optimizing);
    let program = mono::mono_with(program, &only).map_err(Error::Program)?;
    let decoders = sound::decoders(&program);
    let mut program = improved(program, options);
    drop(step);
    let find = |path: &Symbol| {
        program
            .comps
            .iter_enumerated()
            .find(|(_, comp)| comp.path == *path)
    };
    let comps = paths.iter().filter_map(find).map(|(id, _)| id).collect();
    let exports = Exports {
        name: exports.name.clone(),
        comps,
        funcs: crate::exports::take(&mut program),
        has_windows: exports.has_windows,
        java: exports.java.clone(),
    };
    let mut output = written(&program, sources, options, Roots::library_of(exports));
    output.sound = sound::features(&output.files, decoders);
    if let Some(wrong) = output
        .header
        .as_ref()
        .and_then(|header| header.wrong.first())
    {
        return Err(Error::Program(Box::new(wrong.clone())));
    }
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    Ok(output)
}

/// Builds a library for programs in C and everything that can call C. [`Options::library`] says of which kind, and [`Whole::program`] where it goes. The
/// header stands beside it, with the name of the library.
///
/// # Errors
///
/// As [`translate_library`] and [`link`].
pub fn build_library(
    program: Program,
    sources: &SourceMap,
    whole: &Whole,
    exports: &Exports,
) -> Result<Built, Error> {
    let exports = Exports {
        has_windows: whole.fronts.contains(&Front::Window),
        ..exports.clone()
    };
    let output = translate_library(program, sources, whole.options, &exports)?;
    let header = output.header.as_ref();
    let mut extra = whole.extra.to_vec();
    if let Some(header) = header
        && let Some(java) = &header.java
    {
        extra.push(File {
            name: "java.c".to_owned(),
            text: format!("{}{}", header.text, java.glue),
        });
    }
    let whole = &Whole {
        extra: &extra,
        ..whole.clone()
    };
    let mut built = link(&output, whole)?;
    if let Some(header) = header {
        let has = library::Has {
            sound: &output.sound,
            ..library::Has::default()
        };
        let path = whole.program.with_file_name(format!("{}.h", header.name));
        built.needs = library::needs(whole.options.target.system, has)
            .map(str::to_owned)
            .collect();
        let text = match whole.options.library {
            Some(Linked::Static) => {
                format!(
                    "// A program that has it inside is linked with this too: {}\n{}",
                    built.needs.join(" "),
                    header.text
                )
            }
            _ => header.text.clone(),
        };
        std::fs::write(&path, text).map_err(|e| driver::Error::file(&path, &e))?;
        built.classes = (header.java.iter())
            .flat_map(|java| java.classes.clone())
            .collect();
    }
    Ok(built)
}

/// Writes the C.
fn written(program: &Program, sources: &SourceMap, options: &Options, roots: Roots) -> Output {
    let step = progress::begin(What::Generating);
    let output = generate_program(program, sources, options, roots);
    step.reads(output.files.len(), 0);
    output
}

/// The library for a program that is linked without a C compiler: without anything for graphics cards.
///
/// # Errors
///
/// When it isn't there and can't be built.
pub fn library(whole: &Whole) -> Result<PathBuf, Error> {
    let Options {
        target, optimize, ..
    } = *whole.options;
    let (fronts, cache) = (whole.fronts, whole.cache);
    (whole.library).get(
        target,
        optimize,
        fronts,
        library::Has::default(),
        whole.options,
        cache,
    )
}

/// Leaves what the program uses, and improves it. Also gives the decoders for its recordings, which can't be seen afterwards.
fn ready(
    program: Program,
    options: &Options,
    platform: Option<Symbol>,
) -> Result<(Program, Vec<&'static str>), Error> {
    // Who doesn't say the platform compares programs, and may look at everything that is exported.
    let only = match platform {
        Some(_) => mono::MonoOptions {
            target: platform,
            ..mono::MonoOptions::app()
        },
        None => mono::MonoOptions::default(),
    };
    let _step = progress::begin(What::Optimizing);
    let program = mono::mono_with(program, &only).map_err(Error::Program)?;
    let decoders = sound::decoders(&program);
    Ok((improved(program, options), decoders))
}

/// Runs the optimizer, after the functions that the C library has are left to it. That of MinGW rounds `fma` twice (its bug 848), and
/// WebAssembly has no instruction for it.
fn improved(mut program: Program, options: &Options) -> Program {
    let system = options.target.system;
    if !matches!(system, System::Wasm | System::Windows { gnu: true }) {
        intrinsics::leave_to_machine(&mut program);
    }
    opt::opt(program, &level(options))
}

fn level(options: &Options) -> opt::OptOptions {
    opt::OptOptions {
        // The program finds its pictures by their names.
        address_of: Some(str::to_owned),
        stay: &crate::STAY,
        sizes: opt::Sizes::Each,
        ..if options.develop {
            opt::OptOptions::default()
        } else {
            opt::OptOptions::release(options.optimize)
        }
    }
}

/// Compiles the C and links it with the library.
///
/// # Errors
///
/// When a compiler or the library isn't there, or the parts don't fit together.
pub fn link(output: &Output, whole: &Whole) -> Result<Built, Error> {
    link_with(output, whole, &Compiler::find(whole.options.target)?)
}

/// The same with this compiler.
///
/// # Errors
///
/// As [`link`].
pub fn link_with(output: &Output, whole: &Whole, compiler: &Compiler) -> Result<Built, Error> {
    let target = whole.options.target;
    let level = match whole.options.optimize {
        _ if whole.options.develop => Optimize::Balanced,
        level => level,
    };
    let has = library::Has {
        card: output.card.is_some(),
        kernels: output.kernels,
        space: output.space,
        sound: &output.sound,
    };
    let library =
        (whole.library).get(target, level, whole.fronts, has, whole.options, whole.cache)?;
    let mut link = vec![library.to_string_lossy().into_owned()];
    link.extend_from_slice(whole.link);
    link.extend(library::needs(target.system, has).map(str::to_owned));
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
    Ok(built.run_with(compiler)?)
}
