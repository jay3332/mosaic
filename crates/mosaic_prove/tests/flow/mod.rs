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
    let module = parse(source);
    let mut program = common::lower(&without_facts(source, &module));
    specs::add(&mut program, &module);
    program
}

/// Leaves out functions about components: only a `spec` can call them. Everything else stays in its place.
fn without_facts(source: &str, module: &ast::Module) -> String {
    let mut source = source.to_owned();
    for item in &module.items {
        let range = |span: mosaic_base::Span| span.start as usize..span.end as usize;
        if let ast::ItemKind::Func(func) = &item.kind
            && let Some(ty) = func.params.first().and_then(|param| param.ty.as_ref())
            && &source[range(ty.span)] == "Component"
        {
            let blank = " ".repeat(range(item.span).len());
            source.replace_range(range(item.span), &blank);
        }
    }
    source
}

fn parse(source: &str) -> ast::Module {
    let parsed = mosaic_syntax::parse(mosaic_base::FileId::default(), source);
    assert!(parsed.is_ok(), "{:?}", parsed.diagnostics);
    parsed.module
}
