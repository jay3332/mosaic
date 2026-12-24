//! Compiles components with a `spec` that do something: with tasks, services, watches and events.
//!
//! The declarations are compiled by the small compiler of the interpreter's tests. That one leaves every `spec` out, so [`specs`] adds them.
#![allow(dead_code)]

#[path = "../../../mosaic_interp/tests/common/mod.rs"]
mod common;
mod specs;

use mosaic_ir::Program;
use mosaic_syntax::ast;

pub use specs::comp;

/// Compiles a source. Panics if it has a mistake or uses something that isn't supported.
pub fn compile(source: &str) -> Program {
    let mut program = common::lower(source);
    specs::add(&mut program, &parse(source));
    program
}

fn parse(source: &str) -> ast::Module {
    let parsed = mosaic_syntax::parse(mosaic_base::FileId::default(), source);
    assert!(parsed.is_ok(), "{:?}", parsed.diagnostics);
    parsed.module
}
