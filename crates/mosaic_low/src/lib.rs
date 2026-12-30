//! The form between the IR and machine code: numbers in variables, memory with offsets, checks and owners written out. See
//! `docs/design/machine-code.md`.
//!
//! [`lower`] makes it out of a program, [`check`] looks for mistakes of the lowering, and [`Module`] can be printed. `mosaic_cranelift` turns
//! it into machine code.

mod check;
pub mod core;
pub mod form;
pub mod layout;
mod lower;
mod print;
mod stack;

pub use check::{Wrong, check};
pub use form::Module;
pub use lower::{Missing, lower};
pub use stack::with_stack;
