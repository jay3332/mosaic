//! What a program has while somebody writes it, for `mosaic run`. The command itself, with the window and the terminal, is `mosaic_preview`.
//!
//! - [`system`] is this computer for the program: its network, files, storage and clock.
//! - [`watchdog`] stops a program that doesn't come to an end.
//! - `page` shows a program in a browser, with the generator for the web.

#[cfg(not(target_family = "wasm"))]
mod page;
pub mod system;
pub mod watchdog;

#[cfg(not(target_family = "wasm"))]
pub use page::{Turn, in_browser};
