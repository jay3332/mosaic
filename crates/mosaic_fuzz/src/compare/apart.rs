//! Programs that do everything as a work in the background.

use mosaic_base::{IndexVec, Symbol};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Program, Ty, TypeTable};

/// A program in which each of these functions runs in the background, in a new function that waits for it.
pub(super) fn in_works(program: &Program, mains: &[FuncId]) -> (Program, Vec<FuncId>) {
    let mut program = program.clone();
    let task = program.types.intern(Ty::Task(TypeTable::VOID));
    let mains = (mains.iter())
        .map(|main| {
            let of = program.funcs[*main].clone();
            let work = Expr::new(ExprKind::Background(*main, Vec::new()), task, of.span);
            let body = Expr::new(ExprKind::Await(Box::new(work)), TypeTable::VOID, of.span);
            program.funcs.push(Func {
                name: Symbol::new(&format!("{}_apart", of.name)),
                locals: IndexVec::default(),
                is_async: true,
                is_pure: false,
                body: FuncBody::Expr(body),
                ..of
            })
        })
        .collect();
    (program, mains)
}
