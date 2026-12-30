//! Machine code does the same as the interpreter, for the programs that the other backends are measured with.
//!
//! What can't be compiled yet is counted, and each test says how many functions it compared at least. That number only goes up.
//!
//! `MOSAIC_SEED`, `MOSAIC_PROGRAMS` and `MOSAIC_CASES` ask for other and more programs and arguments, and `MOSAIC_ONLY` for functions with
//! this in their name. `MOSAIC_LOW` names a file for the low form of the last program that ran.

// The file of the runtime below knows features that aren't here.
#![allow(unexpected_cfgs)]

// The runtime's own functions about languages, letters and colours, without the rest of it.
#[allow(dead_code)]
#[path = "../../../mosaic_rt/src/abi.rs"]
mod abi;
/// The interface names it, and nobody draws here.
mod canvas {
    pub enum Canvas {}
}
#[path = "../../../mosaic_rt/src/locale.rs"]
mod locale;
#[path = "../../../mosaic_rt/src/look.rs"]
mod look;

mod common;
mod core;
mod deep;
mod edges;
#[path = "../../../mosaic_ir/tests/common/mod.rs"]
mod ir;
mod languages;
#[cfg(target_os = "linux")]
mod large;
mod owned;
mod programs;
mod small;
#[cfg(target_os = "linux")]
mod speed;
