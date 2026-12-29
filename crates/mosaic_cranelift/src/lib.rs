//! Machine code out of the low form of a program, with Cranelift. See `docs/design/machine-code.md`.

mod func;
#[cfg(feature = "memory")]
mod memory;
#[cfg(feature = "programs")]
pub mod program;
mod write;

#[cfg(feature = "memory")]
pub use memory::{Code, in_memory};
pub use write::Error;
