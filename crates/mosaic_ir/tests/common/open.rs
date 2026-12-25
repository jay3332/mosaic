//! Functions of a small library, and which operations of a program have a check that a backend has to keep.
#![allow(dead_code)]

use mosaic_ir::{
    builder::*,
    proofs::Proofs,
    visit::{Visitor, read},
    *,
};

type T = TypeTable;

/// The functions that all of them use.
pub struct Library {
    pub ints: TyId,
    pub maybe: TyId,
    pub count: FuncId,
    pub at: FuncId,
    pub push: FuncId,
    pub remove: FuncId,
    pub min: FuncId,
    pub clamp: FuncId,
    pub is_empty: FuncId,
    pub pop: FuncId,
    pub index_of: FuncId,
}

impl Library {
    pub fn at(&self, f: &Body<'_>, list: Expr, index: Expr) -> Expr {
        f.call(self.at, vec![list, index])
    }
    pub fn count(&self, f: &Body<'_>, list: Expr) -> Expr {
        f.call(self.count, vec![list])
    }
}

pub fn library(b: &mut Builder) -> Library {
    let ints = b.list(T::INT);
    let maybe = b.optional(T::INT);
    let list = ("self", ints);
    let count = b.intrinsic("list.count", &[list], T::INT);
    let at = b.intrinsic("list.at", &[list, ("index", T::INT)], T::INT);
    let push = b.intrinsic("list.push", &[list, ("item", T::INT)], T::VOID);
    let remove = b.intrinsic("list.remove", &[list, ("at", T::INT)], T::INT);
    let two = [("a", T::INT), ("b", T::INT)];
    let least =
        |f: &mut Body<'_>, op| if_else(binary(op, f.param(0), f.param(1)), f.param(0), f.param(1));
    let min = b.func("min", &two, T::INT, |f| least(f, BinaryOp::Lt));
    let max = b.func("max", &two, T::INT, |f| least(f, BinaryOp::Gt));
    let clamp = b.func(
        "clamp",
        &[("x", T::INT), ("low", T::INT), ("high", T::INT)],
        T::INT,
        |f| {
            let top = f.call(min, vec![f.param(0), f.param(2)]);
            f.call(max, vec![top, f.param(1)])
        },
    );
    let is_empty = b.func("is_empty", &[list], T::BOOL, |f| {
        eq(f.call(count, vec![f.param(0)]), int(0))
    });
    let pop = b.declare("pop", &[list], maybe);
    for f in [push, remove, pop] {
        b.program.funcs[f].inout_self = true;
    }
    b.define(pop, |f| {
        let last = sub(f.call(count, vec![f.param(0)]), int(1));
        let gone = f.call_mut(remove, LocalId(0), vec![last]);
        let gone = f.some(gone);
        if_else(
            f.call(is_empty, vec![f.param(0)]),
            make(ExprKind::None, maybe),
            gone,
        )
    });
    let index_of = b.func("index_of", &[list, ("item", T::INT)], maybe, |f| {
        let i = f.name("i", T::INT);
        let found = eq(f.call(at, vec![f.param(0), f.get(i)]), f.param(1));
        let some = f.some(f.get(i));
        let end = f.call(count, vec![f.param(0)]);
        let find = if_only(found, steps(vec![ret(some)]));
        block(
            vec![for_range(i, int(0), end, vec![discard(find)])],
            make(ExprKind::None, maybe),
        )
    });
    Library {
        ints,
        maybe,
        count,
        at,
        push,
        remove,
        min,
        clamp,
        is_empty,
        pop,
        index_of,
    }
}

/// Every operation that may stop the program, as text, in the order of the code.
struct Open<'p> {
    program: &'p Program,
    proofs: &'p Proofs<'p>,
    comp: Option<CompId>,
    locals: &'p mosaic_base::IndexVec<LocalId, Local>,
    out: Vec<String>,
}

impl Visitor for Open<'_> {
    fn expr(&mut self, e: &Expr) {
        read::walk_expr(self, e);
        let is_call = matches!(&e.kind, ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..)
            if !matches!(self.program.funcs[*func].body, FuncBody::Intrinsic(_)));
        if !is_call && !self.proofs.is_safe(e) {
            self.out
                .push(print::expr(self.program, self.comp, self.locals, e));
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        read::walk_stmt(self, s);
        if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
            for step in &place.path {
                if let PlaceStep::Index(e) = step
                    && !self.proofs.is_index_safe(e)
                {
                    self.out.push(format!(
                        "[{}]",
                        print::expr(self.program, self.comp, self.locals, e)
                    ));
                }
            }
        }
        if matches!(s.kind, StmtKind::AssignOp(..)) && !self.proofs.is_update_safe(s) {
            self.out.push("update".into());
        }
    }
}

/// Those of a function.
pub fn open(program: &Program, proofs: &Proofs<'_>, func: FuncId) -> Vec<String> {
    let f = &program.funcs[func];
    let FuncBody::Expr(body) = &f.body else {
        panic!("no body")
    };
    let mut open = Open {
        program,
        proofs,
        comp: f.owner.map(|(comp, _)| comp),
        locals: &f.locals,
        out: Vec::new(),
    };
    open.expr(body);
    open.out
}

/// Those of a code in a component.
pub fn open_in(program: &Program, proofs: &Proofs<'_>, comp: CompId, code: &Code) -> Vec<String> {
    let mut open = Open {
        program,
        proofs,
        comp: Some(comp),
        locals: &code.locals,
        out: Vec::new(),
    };
    open.expr(&code.expr);
    open.out
}

pub fn at_least(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Ge, a, b)
}

pub fn both(a: Expr, b: Expr) -> Expr {
    make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL)
}

pub fn either(a: Expr, b: Expr) -> Expr {
    make(ExprKind::Or(Box::new(a), Box::new(b)), T::BOOL)
}

pub fn some(name: LocalId) -> Pattern {
    Pattern::Some(Box::new(bound(name)))
}

pub fn leave_if(cond: Expr, value: Expr) -> Stmt {
    discard(if_only(cond, steps(vec![ret(value)])))
}

/// `[0, 1, …]`
pub fn numbers(f: &mut Body<'_>, count: i32) -> Expr {
    f.list(T::INT, (0..count).map(int).collect())
}

/// `list[index] op= value`
pub fn update(list: LocalId, index: Expr, op: BinaryOp, value: Expr) -> Stmt {
    stmt(StmtKind::AssignOp(
        op,
        place_index(list, index, T::INT),
        value,
    ))
}
