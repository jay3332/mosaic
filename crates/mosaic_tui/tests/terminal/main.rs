//! Whole screens, in a terminal that was written for this.

#![allow(dead_code)]

mod bytes;
mod emulator;
#[cfg(unix)]
mod ends;
mod fuzz;
mod input;
#[path = "../../examples/kit/mod.rs"]
mod kit;
mod looks;
mod picture;
mod random;
mod widths;
mod world;
