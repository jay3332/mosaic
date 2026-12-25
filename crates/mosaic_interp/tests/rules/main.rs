//! What a program has to do, in cases that go wrong easily. What is expected was derived from the design and the specification, not from what
//! the interpreter does.

#[path = "../common/mod.rs"]
mod common;

mod arithmetic;
mod deep;
mod lazy;
mod memory;
mod presses;
mod tasks;
mod turns;
