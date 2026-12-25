//! Whole screens, in a terminal that was written for this.

#![allow(dead_code)]

mod areas;
mod attacks;
mod bytes;
mod contrast;
mod emulator;
#[cfg(unix)]
mod ends;
mod extremes;
mod frames;
mod fuzz;
mod input;
#[path = "../../examples/kit/mod.rs"]
mod kit;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
mod looks;
mod picture;
mod protocols;
mod random;
#[cfg(unix)]
mod real;
#[cfg(unix)]
mod rough;
#[cfg(unix)]
mod session;
mod widths;
mod world;

/// Whether pictures can be made.
const HAS_LETTERS: bool = cfg!(feature = "pictures");
