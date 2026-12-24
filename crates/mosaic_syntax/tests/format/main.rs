//! The formatter keeps the meaning and the comments of every program, gives the same result when it is applied
//! again, and writes what `tests/golden/format.txt` shows.

#[path = "../common/mod.rs"]
mod common;

mod check;
mod corpus;
mod generate;
mod random;
mod range;
mod size;
mod style;
