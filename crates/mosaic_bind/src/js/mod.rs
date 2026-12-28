//! JavaScript: from a package to a library.

mod code;
mod comment;
mod cross;
mod decide;
#[cfg(test)]
mod dump;
mod held;
mod imports;
mod lexer;
mod package;
mod parse;
mod ship;
#[cfg(test)]
mod tests;
mod tree;
mod types;
mod world;

use std::thread;

pub(crate) use held::unsure;
pub use ship::{Import, Owner, Shipped, address, ship_js, with_addresses};

use crate::model::Library;
use crate::options::JsOptions;
use crate::problem::Problem;

/// The room for calls that are inside of each other. Types can have many levels, and everything has a limit, but the
/// thread of a caller can be a small one.
const STACK: usize = 64 << 20;

/// Reads the declarations of a package. Also gives what somebody should know who asked for it.
pub(crate) fn library(name: &str, options: &JsOptions) -> Result<(Library, Vec<Problem>), Problem> {
    thread::scope(|scope| {
        let thread = thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || read(name, options));
        let thread =
            thread.map_err(|error| Problem::new(format!("no thread can be started: {error}")))?;
        thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn read(name: &str, options: &JsOptions) -> Result<(Library, Vec<Problem>), Problem> {
    let finder = package::Finder::default();
    let package = finder.find(name, options)?;
    let room = world::Room::new();
    let world = world::World::new(&room, finder);
    let types = types::Types::new(&world);
    let path = package.types.path.display();
    let scope = world
        .package(name, &package.types)
        .ok_or_else(|| Problem::new(format!("`{path}` can't be read, or is far too large")))?;
    if world.exports(scope).is_empty() {
        return Err(Problem::new(format!("`{name}` exports nothing"))
            .hint(format!("Its declarations are in `{path}`.")));
    }
    let about = decide::About {
        name: options.called.as_deref().unwrap_or(name),
        version: package.version.as_deref().map(package::major),
        description: package.description,
        code: package.code.iter().filter_map(code::Code::new).collect(),
        options,
    };
    Ok(decide::library(&types, scope, &about))
}
