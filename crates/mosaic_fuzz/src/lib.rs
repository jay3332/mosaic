//! Random Mosaic programs, for testing all other parts against each other.

#![forbid(unsafe_code)]

pub mod ast;
pub mod belong;
pub mod caught;
pub mod change;
pub mod closed;
pub mod command;
pub mod compare;
pub mod eval;
pub mod facts;
pub mod givens;
pub mod grammar;
pub mod machine;
pub mod make;
pub mod mistake;
pub mod print;
pub mod program;
pub mod rng;
pub mod shrink;
pub mod ui;
#[cfg(feature = "check")]
pub mod unfinished;
pub mod value;
pub mod walk;
