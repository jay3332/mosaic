//! Turns the IR into C and builds it with the system's C compiler. See `docs/design/native.md`, and `README.md` of this crate for how it is divided.
//!
//! [`generate`] takes a program that went through [`mosaic_ir::mono`] and [`mosaic_ir::opt`], and gives C files that need the headers and the library
//! in `runtime`.

mod analysis;
mod circles;
pub mod code;
mod context;
pub mod driver;
mod file;
pub mod host;
pub mod items;
mod known;
mod maps;
mod names;
mod parallel;
pub mod services;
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
pub use context::{Cx, Options, Param};
pub use file::{File, Pieces};
pub use host::{Host, NoHost};
pub use items::{Item, Needs, Op};
pub use target::Target;
pub use views::Roots;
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
        let mut program = Cow::Borrowed(program);
        for func in stay {
            program.to_mut().funcs[func].is_async = true;
        }
        let cx = Cx::new(&program, sources, options);
        let mut funcs = options.exports.clone();
        funcs.extend(&roots.funcs);
        let items: Vec<Item> = roots.is_app.then_some(Item::App).into_iter().collect();
        let views = views::Views::new(&cx, roots);
        let mut output = file::assemble(&cx, &views, &funcs, &items);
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
        let cx = Cx::new(program, sources, options);
        let (funcs, items) = roots(&cx);
        let mut output = file::assemble(&cx, host, &funcs, &items);
        code::locale::add_languages(&cx, &mut output);
        output
    })
}
