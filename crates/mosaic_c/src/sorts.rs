//! `List.sorted_with` is written in the language, so that everybody can read what it does. Here it becomes one call of a function of the core, which
//! compares the same items in the same order, but moves them instead of giving each a second owner on every way.

use std::borrow::Cow;

use mosaic_base::{BitSet, SourceMap, Symbol};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, LocalId, Program, Ty};

use crate::maps::HashMap;

/// The function: `func sort(self: List<T>, order: (T, T) -> Order) -> List<T>`.
pub(crate) const SORT: &str = "list.sort";

/// What the optimizer has to leave as it is for that, see [`mosaic_ir::opt::OptOptions::stay`].
pub const STAY: [&str; 1] = ["List.sorted_with"];

/// Changes a program that sorts.
pub(crate) fn lower<'a>(program: Cow<'a, Program>, sources: &SourceMap) -> Cow<'a, Program> {
    // The library is there before all others, so this is its file, whatever theirs are called.
    let Some(library) = sources.find("std/core/collections.mos") else {
        return program;
    };
    let found: Vec<FuncId> = (program.funcs.iter_enumerated())
        .filter(|(_, f)| f.span.file == library && is_sort(&program, f))
        .map(|(id, _)| id)
        .collect();
    if found.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    let mut sorts = Sorts(HashMap::default());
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
        sorts.0.insert(id, sort);
    }
    // Where it is called with a function that is known there, the sort can be made for that one.
    for f in program.funcs.iter_mut() {
        sorts.func(f);
    }
    for comp in program.comps.iter_mut() {
        sorts.component(comp);
    }
    Cow::Owned(program)
}

struct Sorts(HashMap<FuncId, FuncId>);

impl VisitorMut for Sorts {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        if let ExprKind::Call(func, types, args) = &mut e.kind
            && let Some(sort) = self.0.get(func)
            && matches!(&args[..], [_, order] if matches!(order.kind, ExprKind::Closure(..)))
        {
            (*func, *types) = (*sort, Vec::new());
        }
    }
}

fn is_sort(program: &Program, f: &Func) -> bool {
    if f.name.as_str().split('<').next() != Some(STAY[0])
        || !matches!(f.body, FuncBody::Expr(_))
        || (f.captures, f.params) != (0, 2)
    {
        return false;
    }
    let (list, order) = (f.locals[LocalId(0)].ty, f.locals[LocalId(1)].ty);
    f.ret == list
        && matches!(program.types.get(list), Ty::List(_))
        && matches!(program.types.get(order), Ty::Func { params, .. } if params.len() == 2)
}
