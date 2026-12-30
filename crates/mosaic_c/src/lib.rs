//! Turns the IR into C and builds it with the system's C compiler. See `docs/design/native.md`, and `README.md` of this crate for how it is divided.
//!
//! [`generate`] takes a program that went through [`mosaic_ir::mono`] and [`mosaic_ir::opt`], and gives C files that need the headers and the library
//! in `runtime`.

mod analysis;
mod background;
mod circles;
pub mod code;
mod context;
pub mod driver;
mod early;
mod exports;
mod file;
pub mod host;
pub mod items;
mod known;
mod lent;
mod maps;
mod names;
mod parallel;
pub mod services;
mod sorts;
pub mod target;
pub mod testing;
pub mod types;
pub mod views;
pub mod whole;

use std::borrow::Cow;

use mosaic_base::SourceMap;
use mosaic_ir::{FuncId, Program};

pub use code::Problem;
pub use code::externs::Library;
pub use code::externs::called::NO_CONTEXT;
pub use context::{Cx, Linked, Options, Param, Renderer};
pub use exports::Exports;
pub use file::{File, Pieces};
pub use host::{Host, NoHost};
pub use items::{Item, Needs, Op};
pub use sorts::STAY;
pub use target::Target;
pub use views::{Roots, java_package};
pub use whole::{Whole, build};

/// The C text of a program.
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// The files, in an order that stays the same.
    pub files: Vec<File>,
    /// Foreign libraries that the program calls, each with a file that has to be compiled too.
    pub libraries: Vec<Library>,
    /// What can't be translated. When there is anything here, the files aren't complete.
    pub problems: Vec<Problem>,
    /// What makes this a library, if it is one.
    pub header: Option<Header>,
    /// Why it is linked with the renderer for graphics cards. Without it, it isn't.
    pub card: Option<whole::Card>,
    /// Whether it has works that run on other threads, if the compiler can do that.
    pub threads: bool,
    /// Whether it has kernels that a graphics card can compute, and needs the part of the library for that.
    pub kernels: bool,
    /// Whether it shows things in space or reads models, and needs the part of the library for that.
    pub space: bool,
    /// The parts of the library that it needs to be heard, if it plays something.
    pub sound: Vec<&'static str>,
}

/// What other programs need of a library.
#[derive(Clone, Debug, Default)]
pub struct Header {
    /// The name of the library.
    pub name: String,
    /// The text of `music.h`.
    pub text: String,
    /// Every name that other programs can use.
    pub symbols: Vec<String>,
    /// Properties and events that these languages have nothing like. When there is anything here, there is no library.
    pub wrong: Vec<mosaic_base::Diagnostic>,
    /// What Java needs, if [`Exports::java`] asks for it.
    pub java: Option<Java>,
}

/// A library as programs in Java and Kotlin see it.
#[derive(Clone, Debug, Default)]
pub struct Java {
    /// The components, structs, enums and functions. They need the classes in `crates/mosaic_bundle/android/java/mosaic/library`.
    pub classes: Vec<Class>,
    /// The C between them and the library, for a file that begins with the header.
    pub glue: String,
    /// Two classes with one name.
    pub wrong: Vec<mosaic_base::Diagnostic>,
}

/// A class in Java.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class {
    /// Its name, without that of the package.
    pub name: String,
    /// The text of its file.
    pub text: String,
}

/// Translates the functions in [`Options::exports`], and everything that they need.
pub fn generate(program: &Program, sources: &SourceMap, options: &Options) -> Output {
    generate_with(program, sources, options, &NoHost, |_| {
        (options.exports.clone(), Vec::new())
    })
}

/// Translates a whole program: the components and functions that `roots` names, everything that they need, and `main` if it is an app.
pub fn generate_program(
    program: &Program,
    sources: &SourceMap,
    options: &Options,
    roots: Roots,
) -> Output {
    parallel::with_stack(|| {
        // A `mount` with `defer`s of its own is a task that stays until its instance is removed, even if it never waits.
        let stay: Vec<FuncId> = (program.comps.iter().flat_map(|comp| &comp.mounts).copied())
            .filter(|func| !program.funcs[*func].is_async)
            .filter(|func| !code::task::lasting(program, *func).is_empty())
            .collect();
        let mut program = early::lower(background::lower(
            entries(sorts::lower(Cow::Borrowed(program), sources)),
            options,
        ));
        for func in stay {
            program.to_mut().funcs[func].is_async = true;
        }
        let mut options = Cow::Borrowed(options);
        if let Some(exports) = &roots.exports {
            options.to_mut().reserved.extend(exports.reserved(&program));
        }
        let cx = Cx::new(&program, sources, &options);
        let mut funcs = options.exports.clone();
        funcs.extend(&roots.funcs);
        let items: Vec<Item> = roots.is_app.then_some(Item::App).into_iter().collect();
        let exports = roots.exports.clone();
        let views = views::Views::new(&cx, roots);
        let mut output = file::assemble(&cx, &views, &funcs, &items);
        output.header = exports.map(|exports| {
            let mut border = views::Border::of(&cx, &exports);
            let java = (exports.java.as_deref()).map(|package| border.java(package));
            let mut symbols = border.symbols();
            if let Some(java) = &java {
                border.wrong.extend(java.wrong.iter().cloned());
                // Java finds everything else through this one.
                symbols.push("JNI_OnLoad".to_owned());
            }
            Header {
                text: border.header(),
                symbols,
                wrong: border.wrong,
                java,
                name: exports.name.clone(),
            }
        });
        code::locale::add_languages(&cx, &mut output);
        output
    })
}

/// The same for programs with views, which `host` translates. `roots` gives the functions that are called from outside, and other pieces that have to
/// be there.
pub fn generate_with(
    program: &Program,
    sources: &SourceMap,
    options: &Options,
    host: &dyn Host,
    roots: impl FnOnce(&Cx) -> (Vec<FuncId>, Vec<Item>) + Send,
) -> Output {
    parallel::with_stack(|| {
        let program = early::lower(background::lower(
            entries(sorts::lower(Cow::Borrowed(program), sources)),
            options,
        ));
        let cx = Cx::new(&program, sources, options);
        let (funcs, items) = roots(&cx);
        let mut output = file::assemble(&cx, host, &funcs, &items);
        code::locale::add_languages(&cx, &mut output);
        output
    })
}

/// Lets values that are changed in a map leave it meanwhile, so they aren't copied.
fn entries(mut program: Cow<Program>) -> Cow<Program> {
    if mosaic_ir::entries::are_put(&program) {
        mosaic_ir::entries::take(program.to_mut());
    }
    program
}
