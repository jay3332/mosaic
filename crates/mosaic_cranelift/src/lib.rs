//! Machine code out of the low form of a program, with Cranelift. See `docs/design/machine-code.md`.

mod func;
mod memory;

pub use memory::{Code, Error, in_memory};
