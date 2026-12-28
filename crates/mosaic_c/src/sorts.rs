//! `List.sorted_with` is written in the language, so that everybody can read what it does. Here it becomes one call of a function of the core, which
//! compares the same items in the same order, but moves them instead of giving each a second owner on every way.

use std::borrow::Cow;

use mosaic_base::{BitSet, Symbol};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, LocalId, Program, Ty};

/// The function: `func sort(self: List<T>, order: (T, T) -> Order) -> List<T>`.
pub(crate) const SORT: &str = "list.sort";

/// Changes a program that sorts.
pub(crate) fn lower(program: Cow<'_, Program>) -> Cow<'_, Program> {
    let found: Vec<FuncId> = (program.funcs.iter_enumerated())
        .filter(|(_, f)| is_sort(&program, f))
        .map(|(id, _)| id)
        .collect();
    if found.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    for id in found {
        let mut f = program.funcs[id].clone();
        f.locals.raw.truncate(2);
        let sort = program.funcs.push(Func {
            name: Symbol::new("sort"),
            body: FuncBody::Intrinsic(Symbol::new(SORT)),
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            ..f.clone()
        });
        let args = [0, 1].map(|n| {
            let id = LocalId(n);
            Expr::new(ExprKind::Local(id), f.locals[id].ty, f.span)
        });
        let call = ExprKind::Call(sort, Vec::new(), args.into());
        f.body = FuncBody::Expr(Expr::new(call, f.ret, f.span));
        program.funcs[id] = f;
    }
    Cow::Owned(program)
}

fn is_sort(program: &Program, f: &Func) -> bool {
    if f.name.as_str().split('<').next() != Some("List.sorted_with")
        || !matches!(f.body, FuncBody::Expr(_))
        || (f.captures, f.params) != (0, 2)
    {
        return false;
    }
    let (list, order) = (f.locals[LocalId(0)].ty, f.locals[LocalId(1)].ty);
    // Nobody else can put functions into the file of the library.
    let is_library = program.funcs.iter().any(|other| {
        other.span.file == f.span.file
            && matches!(&other.body, FuncBody::Intrinsic(name) if mosaic_ir::intrinsics::normalized(name.as_str()).starts_with("list."))
    });
    is_library
        && f.ret == list
        && matches!(program.types.get(list), Ty::List(_))
        && matches!(program.types.get(order), Ty::Func { params, .. } if params.len() == 2)
}
