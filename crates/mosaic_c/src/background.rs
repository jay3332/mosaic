//! Work in the background becomes the call of an async function of the library that gets a function value, as `list.map_async` does. So the rest of the
//! generator has nothing else to know.

use std::borrow::Cow;
use std::collections::BTreeMap;

use mosaic_base::{BitSet, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Local, Program, Ty, TyId};

/// The function: `async func in_background<T>(work: () -> T) -> T`.
pub(crate) const WORK: &str = "in_background";

/// Changes a program that has works. What is [known](ExprKind::Known) of a cell is nothing: then the work finds it out itself.
pub(crate) fn lower(program: Cow<'_, Program>) -> Cow<'_, Program> {
    let mut found = Search(Vec::new());
    read::walk_program(&mut found, &program);
    if found.0.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    let mut funcs = BTreeMap::new();
    for e in found.0 {
        let Ty::Task(ret) = *program.types.get(e.ty) else {
            continue;
        };
        funcs.entry(e.ty).or_insert_with(|| {
            let work = program.types.intern(Ty::Func {
                is_async: false,
                params: Vec::new(),
                ret,
            });
            (program.funcs.push(function(&e, work, ret)), work, ret)
        });
    }
    write::walk_program(&mut Lower(funcs), &mut program);
    Cow::Owned(program)
}

fn function(e: &Expr, work: TyId, ret: TyId) -> Func {
    let param = Local {
        name: Symbol::new("work"),
        ty: work,
        mutable: false,
        span: e.span,
    };
    Func {
        name: Symbol::new(WORK),
        span: e.span,
        owner: None,
        generics: Vec::new(),
        locals: [param].into_iter().collect(),
        captures: 0,
        params: 1,
        defaults: vec![None],
        inout_self: false,
        ret,
        is_async: true,
        body: FuncBody::Intrinsic(Symbol::new(WORK)),
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: false,
    }
}

/// The works of a program, without what they capture.
struct Search(Vec<Expr>);

impl Visitor for Search {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Background(func, _) = e.kind {
            let kind = ExprKind::Background(func, Vec::new());
            self.0.push(Expr::new(kind, e.ty, e.span));
        }
        read::walk_expr(self, e);
    }
}

/// For each type of a task, the function, its parameter and its result.
struct Lower(BTreeMap<TyId, (FuncId, TyId, TyId)>);

impl VisitorMut for Lower {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        match &mut e.kind {
            ExprKind::Background(func, captures) => {
                let Some((call, ty, ret)) = self.0.get(&e.ty) else {
                    return;
                };
                let work = ExprKind::Closure(*func, std::mem::take(captures));
                let work = Expr::new(work, *ty, e.span);
                e.kind = ExprKind::Call(*call, vec![*ret], vec![work]);
            }
            ExprKind::Known(_) => e.kind = ExprKind::None,
            _ => {}
        }
    }
}
