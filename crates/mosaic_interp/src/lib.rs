//! Runs programs, and so defines what they mean: the other ways to run them are compared with this one.
//!
//! It takes a [`Program`](mosaic_ir::Program) without generics, optimized or not, and shows it on scenes of `mosaic_scene`. A tool owns the
//! windows: it passes input and time on to the [`Runtime`], paints when a frame says so, and answers what the program asks of its
//! [`Platform`](platform::Platform).
//!
//! ```no_run
//! use std::rc::Rc;
//!
//! use mosaic_interp::{Options, Runtime, platform::Memory};
//! use mosaic_scene::{Input, Size};
//!
//! # fn next_input() -> Option<Input> { None }
//! # fn show(_: &mut mosaic_scene::Scene) {}
//! # fn run(program: mosaic_ir::Program) {
//! let mut runtime = Runtime::new(Rc::new(program), Box::new(Memory::default()), Options::default());
//! runtime.start(None, 0.0);
//! let size = Size::new(800.0, 600.0);
//! runtime.input(0, Input::Resize { size, scale: 2.0, insets: [0.0; 4] });
//! for time in 0.. {
//!     while let Some(input) = next_input() {
//!         runtime.input(0, input);
//!     }
//!     runtime.frame(0, f64::from(time) * 16.0);
//!     show(runtime.window_scene(0));
//!     if let Some(trap) = runtime.stopped() {
//!         println!("{trap}");
//!         break;
//!     }
//! }
//! # }
//! ```
//!
//! A tool that has no windows to show starts with a [`tools::Session`] instead. [`tools`] also runs tests, explores states, and records and
//! replays programs.
//!
//! # How it works
//!
//! `compile` turns each function and each piece of code in a view into instructions for a machine with registers when it first runs, and `exec`
//! runs them. `plan` prepares components: what each piece of their code reads, and with it what has to run again after a change. `runtime` has
//! everything that lives: windows, instances, blocks, services, tasks, turns and frames. `views` and `instance` are what it keeps about
//! them.
//!
//! A cell has the time of its last change, and code the time when it last ran. A change marks the instances that read the cell, and an update
//! goes only to what is marked, in the order of the tree. Code whose cells turn out to have the same values doesn't run.
//!
//! The rules are those of chapters 5, 6, 8 and 13 to 15 of the specification. `tests/model.rs` runs the scenarios of its executable model, and
//! `tests/random_programs.rs` compares programs that nobody has thought of.
#![forbid(unsafe_code)]

mod cells;
mod code;
mod compile;
mod context;
pub mod data;
pub mod drawing;
mod exec;
pub mod foreign;
pub mod instance;
pub mod intrinsics;
pub mod json;
pub mod kernel;
mod plan;
pub mod platform;
mod proofs;
mod random;
mod runtime;
mod stack;
mod task;
pub mod testing;
pub mod tools;
mod trap;
pub mod value;
mod views;

pub use context::Cx;
pub use runtime::{BeforeAct, Look, Options, Runtime, Translate, Warning, WindowInfo};
pub use trap::{Asked, Code, Given, Item, Items, Trap};
pub use value::{Closure, Fields, List, Map, Set, Value};

pub use mosaic_scene::Str;
