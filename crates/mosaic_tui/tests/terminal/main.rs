//! Whole screens, in a terminal that was written for this.

#![allow(dead_code)]

mod emulator;
#[path = "../../examples/kit/mod.rs"]
mod kit;
#[cfg(unix)]
mod ends;
mod fuzz;
mod input;
mod looks;
mod picture;
mod random;
mod widths;
mod world;
