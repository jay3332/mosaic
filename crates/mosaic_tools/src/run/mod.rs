//! `mosaic run`: a program that runs while somebody writes it.
//!
//! The interpreter runs it. Whenever its files change, a thread checks and compiles them, and the program goes on with what came out of that,
//! with the state that it had. What is wrong with the files, or why the program has stopped, lies over its picture until it is corrected.
//!
//! - [`source`] makes programs from the files of a [`Workspace`](crate::Workspace).
//! - [`system`] is this computer for the program: its network, files, storage and clock.
//! - [`sheet`] shows what is wrong.
//! - [`watchdog`] stops a program that doesn't come to an end.
//! - [`terminal`] puts it all into this terminal.
//! - [`page`] shows it in a browser instead, with the generator for the web.

#[cfg(not(target_family = "wasm"))]
mod page;
mod sheet;
mod source;
pub mod system;
mod terminal;
mod watchdog;

#[cfg(not(target_family = "wasm"))]
pub use page::{Turn, in_browser};
pub use source::{Made, Trouble};
pub use terminal::{Ended, in_terminal};
