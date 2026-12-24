//! Runs programs, and so defines what they mean: the other ways to run them are compared with this one.
#![forbid(unsafe_code)]

mod cells;
mod code;
mod compile;
mod context;
pub mod drawing;
mod exec;
pub mod foreign;
pub mod instance;
pub mod intrinsics;
pub mod json;
pub mod platform;
pub mod kernel;
mod plan;
mod random;
mod runtime;
mod stack;
mod task;
pub mod testing;
mod trap;
pub mod value;
mod views;

pub use context::Cx;
pub use runtime::{Look, Options, Runtime, Warning, WindowInfo};
pub use trap::{Code, Trap};
pub use value::{Closure, Fields, List, Map, Set, Value};

pub use mosaic_scene::Str;
