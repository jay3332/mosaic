//! Kernels in a row: `b.over(a.over(xs))` is one loop over `b(a(x))`, so no list is made in between.
//!
//! It is done for `a.over(…)` as an argument, and for a `let` with it that only the next statement reads. What stays the same is which stop comes
//! first. Without this, `a` goes through all items before `b` begins, so only one of the two may be able to stop, or to run without an end. And the
//! lists of each have to have the same count, which is said about `a` first.
//!
//! A kernel with versions of its own stays alone where they are used, because the new one has none. So does one that only the other of the two lets
//! a graphics card compute, or whose numbers may be off there.

use std::collections::HashMap;

use mosaic_base::{Idx, Symbol};

use crate::{
    Expr, ExprKind, Func, FuncBody, FuncId, Kernel, KernelId, LocalId, Program, Stmt, StmtKind, Ty,
    TypeTable,
    proofs::Proofs,
    stops,
    visit::{Visitor, VisitorMut, read, write},
};

/// Most parameters that a new kernel has.
const MOST_PARAMS: usize = 12;

/// Joins what can be joined. `versions` says that versions for lanes are used. False if there is nothing.
pub(super) fn join(program: &mut Program, versions: bool) -> bool {
    if program.kernels.is_empty() {
        return false;
    }
    let mut find = Find {
        program,
        found: false,
    };
    read::walk_program(&mut find, program);
    if !find.found {
        return false;
    }
    let proofs = Proofs::of(program);
    let kernels = program.kernels.iter();
    let stops = kernels
        .map(|kernel| stops::func_can_stop(program, kernel.reference, &|e| proofs.is_safe(e)));
    let stops: Vec<bool> = stops.collect();
    let mut rows = Rows {
        known: program.clone(),
        versions,
        stops,
        made: HashMap::default(),
        has_changed: false,
    };
    // New ones are put into the copy meanwhile, and nothing else there changes.
    let (funcs, kernels) = (program.funcs.len(), program.kernels.len());
    for func in program.funcs.iter_mut() {
        if let FuncBody::Expr(body) = &mut func.body {
            rows.lets(body, func.locals.len());
        }
    }
    write::walk_program(&mut rows, program);
    program.types = rows.known.types;
    for func in rows.known.funcs.iter().skip(funcs) {
        program.funcs.push(func.clone());
    }
    for kernel in rows.known.kernels.iter().skip(kernels) {
        program.kernels.push(kernel.clone());
    }
    rows.has_changed
}

/// Looks for two that could be in a row.
struct Find<'p> {
    program: &'p Program,
    found: bool,
}

impl Visitor for Find<'_> {
    fn expr(&mut self, e: &Expr) {
        if let Some((_, _, args)) = over(self.program, e) {
            // A local can be what the statement before has made.
            let can_be = |arg: &Expr| {
                matches!(arg.kind, ExprKind::Local(_)) || over(self.program, arg).is_some()
            };
            self.found |= args.iter().any(can_be);
        }
        if !self.found {
            read::walk_expr(self, e);
        }
    }
}

/// The function `f.over`, the kernel and what they are called with, if an expression is `f.over(…)`.
fn over<'e>(program: &Program, e: &'e Expr) -> Option<(FuncId, KernelId, &'e [Expr])> {
    let ExprKind::Call(id, _, args) = &e.kind else {
        return None;
    };
    let is_over = matches!(&program.funcs[*id].body, FuncBody::Intrinsic(name) if name.as_str() == "kernel.over");
    let (first, rest) = args.split_first().filter(|_| is_over)?;
    let ExprKind::Closure(func, _) = &first.kind else {
        return None;
    };
    match program.funcs[*func].body {
        FuncBody::Kernel(kernel) => Some((*id, kernel, rest)),
        _ => None,
    }
}

/// A name or a constant, whose place among others can't be noticed.
fn is_plain(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Local(_) | ExprKind::Const(_))
}

/// Two functions `over`, their kernels, and the parameter of the second one that gets the list of the first.
type Pair = (FuncId, FuncId, KernelId, KernelId, usize);

struct Rows {
    /// The program with everything that is new.
    known: Program,
    versions: bool,
    /// Whether a kernel can stop, by its number.
    stops: Vec<bool>,
    made: HashMap<Pair, (FuncId, KernelId)>,
    has_changed: bool,
}

impl Rows {
    /// Which parameters have a value for each item.
    fn lists(&self, over: FuncId, kernel: KernelId) -> Vec<bool> {
        let of = &self.known.funcs[self.known.kernels[kernel].func];
        let given = self.known.funcs[over].locals.iter().skip(1);
        (of.locals.iter().take(of.params as usize).zip(given))
            .map(|(one, given)| one.ty != given.ty)
            .collect()
    }

    fn may_join(&self, a: KernelId, b: KernelId) -> bool {
        let (one, two) = (&self.known.kernels[a], &self.known.kernels[b]);
        let has_versions = !one.impls.is_empty() || !two.impls.is_empty();
        let same_place = match (one.card, two.card) {
            (None, None) => true,
            (Some(one), Some(two)) => one.within.is_none() && two.within.is_none(),
            _ => false,
        };
        !(self.versions && has_versions)
            && same_place
            && !(self.stops[a.index()] && self.stops[b.index()])
    }

    /// One call for two, if `e` is `b.over(…)` with `a.over(…)` among its arguments.
    fn join(&mut self, e: &Expr) -> Option<Expr> {
        let (over_b, b, args) = over(&self.known, e)?;
        let lists_b = self.lists(over_b, b);
        for (at, arg) in args.iter().enumerate().filter(|(at, _)| lists_b[*at]) {
            let Some((over_a, a, of_a)) = over(&self.known, arg) else {
                continue;
            };
            let one = &self.known.funcs[self.known.kernels[a].func];
            let two = &self.known.funcs[self.known.kernels[b].func];
            let fits = one.ret == two.locals[LocalId::new(at)].ty
                && one.params + two.params <= MOST_PARAMS as u32 + 1;
            if !fits || !self.may_join(a, b) {
                continue;
            }
            // Later arguments come before all of `a` now, so nobody may notice when they are computed.
            if !args[at + 1..].iter().all(is_plain) {
                continue;
            }
            let lists_a = self.lists(over_a, a);
            let of_lists_a: Vec<_> = (of_a.iter().zip(&lists_a))
                .filter(|(_, is_list)| **is_list)
                .map(|(arg, _)| arg)
                .collect();
            let is_one_of_a = |arg: &Expr| {
                let ExprKind::Local(id) = arg.kind else {
                    return false;
                };
                of_lists_a
                    .iter()
                    .any(|of| matches!(of.kind, ExprKind::Local(other) if other == id))
            };
            let mut others = (0..args.len()).filter(|p| lists_b[*p] && *p != at);
            // The counts of the other lists are known to be right, if those of `a` are.
            let counts_of_a = others.clone().all(|p| p > at && is_one_of_a(&args[p]));
            let counts_of_b = of_lists_a.len() == 1 && !self.stops[a.index()];
            if !counts_of_a && !counts_of_b && others.next().is_some() {
                continue;
            }
            let (over, kernel) = self.made(over_a, over_b, a, b, at, (&lists_a, &lists_b));
            let func = self.known.kernels[kernel].func;
            let first = self.known.funcs[over].locals[LocalId::new(0)].ty;
            let span = e.span;
            let mut all = vec![Expr {
                kind: ExprKind::Closure(func, Vec::new()),
                ty: first,
                span,
            }];
            all.extend_from_slice(&args[..at]);
            all.extend_from_slice(of_a);
            all.extend_from_slice(&args[at + 1..]);
            return Some(Expr {
                kind: ExprKind::Call(over, Vec::new(), all),
                ty: e.ty,
                // Where wrong counts are said to be.
                span: if counts_of_a { arg.span } else { span },
            });
        }
        None
    }

    /// The kernel for `b(…, a(…), …)`, and its function `over`.
    fn made(
        &mut self,
        over_a: FuncId,
        over_b: FuncId,
        a: KernelId,
        b: KernelId,
        at: usize,
        (lists_a, lists_b): (&[bool], &[bool]),
    ) -> (FuncId, KernelId) {
        let key = (over_a, over_b, a, b, at);
        if let Some(made) = self.made.get(&key) {
            return *made;
        }
        let known = &mut self.known;
        let (one, two) = (known.kernels[a].clone(), known.kernels[b].clone());
        let locals = |known: &Program, id: FuncId| -> Vec<_> {
            let func = &known.funcs[id];
            func.locals.raw[..func.params as usize].to_vec()
        };
        let (of_a, of_b) = (locals(known, one.func), locals(known, two.func));
        let around = |a: Vec<_>, b: &[_]| {
            let mut all = b[..at].to_vec();
            all.extend(a);
            all.extend_from_slice(&b[at + 1..]);
            all
        };
        let params: Vec<crate::Local> = around(of_a.clone(), &of_b);
        let lists: Vec<bool> = [&lists_b[..at], lists_a, &lists_b[at + 1..]].concat();
        let count = params.len() as u32;
        let ret = known.funcs[two.func].ret;
        let span = known.funcs[two.func].span;
        let name = {
            let name = |id: FuncId| known.funcs[id].name.as_str();
            Symbol::new(&format!("{}_{}", name(one.func), name(two.func)))
        };

        // The reference calls both.
        let read = |p: usize| Expr {
            kind: ExprKind::Local(LocalId::new(p)),
            ty: params[p].ty,
            span: params[p].span,
        };
        let inner = Expr {
            kind: ExprKind::Call(
                one.reference,
                Vec::new(),
                (at..at + of_a.len()).map(read).collect(),
            ),
            ty: known.funcs[one.func].ret,
            span,
        };
        let mut args: Vec<Expr> = (0..at).map(read).collect();
        args.push(inner);
        args.extend((at + of_a.len()..params.len()).map(read));
        let body = Expr {
            kind: ExprKind::Call(two.reference, Vec::new(), args),
            ty: ret,
            span,
        };
        let like = |known: &Program, id: FuncId, locals: Vec<crate::Local>, body| Func {
            name,
            params: locals.len() as u32,
            defaults: vec![None; locals.len()],
            locals: locals.into_iter().collect(),
            body,
            ..known.funcs[id].clone()
        };
        let reference = like(known, two.reference, params.clone(), FuncBody::Expr(body));
        let reference = known.funcs.push(reference);
        let kernel = KernelId::new(known.kernels.len());
        let func = like(known, two.func, params.clone(), FuncBody::Kernel(kernel));
        let func = known.funcs.push(func);
        known.kernels.push(Kernel {
            func,
            reference,
            impls: Vec::new(),
            card: two.card,
            verify: two.verify,
            keep: None,
        });
        let func_ty = known.types.intern(Ty::Func {
            params: params.iter().map(|param| param.ty).collect(),
            ret,
            is_async: false,
        });
        let first = known.funcs[over_b].locals[LocalId::new(0)].clone();
        let mut all = vec![crate::Local {
            ty: func_ty,
            ..first
        }];
        for (param, is_list) in params.into_iter().zip(&lists) {
            let ty = match is_list {
                true => known.types.intern(Ty::List(param.ty)),
                false => param.ty,
            };
            all.push(crate::Local { ty, ..param });
        }
        debug_assert_eq!(all.len() as u32, count + 1);
        let body = known.funcs[over_b].body.clone();
        let over = Func {
            name: Symbol::new(&format!("{name}.over")),
            ..like(known, over_b, all, body)
        };
        let over = known.funcs.push(over);
        self.stops
            .push(self.stops[a.index()] || self.stops[b.index()]);
        self.made.insert(key, (over, kernel));
        (over, kernel)
    }

    /// Puts `a.over(…)` of a `let` into the statement behind it, if nothing else reads it and everything else there is a name or a constant.
    fn lets(&mut self, body: &mut Expr, locals: usize) {
        let mut reads = Reads(vec![0; locals]);
        reads.expr(body);
        Lets {
            known: &self.known,
            reads: &reads.0,
        }
        .expr(body);
    }
}

impl VisitorMut for Rows {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        while let Some(joined) = self.join(e) {
            *e = joined;
            self.has_changed = true;
        }
    }
}

/// How often each local is read or written.
struct Reads(Vec<u32>);

impl Visitor for Reads {
    fn local(&mut self, id: &LocalId) {
        self.0[id.index()] += 1;
    }
}

struct Lets<'a> {
    known: &'a Program,
    reads: &'a [u32],
}

impl Lets<'_> {
    /// Whether this is `a.over(…)` of names and constants, or of more of the same. Others could change what is read in front of it.
    fn can_move(&self, e: &Expr) -> bool {
        over(self.known, e)
            .is_some_and(|(_, _, args)| args.iter().all(|arg| is_plain(arg) || self.can_move(arg)))
    }

    /// The call `b.over(…)` that a statement or a block's value begins with, if one of its lists is this local.
    fn place_of<'e>(&self, e: &'e mut Expr, local: LocalId) -> Option<&'e mut Expr> {
        let (_, _, args) = over(self.known, e)?;
        if !args.iter().all(is_plain) {
            return None;
        }
        let at =
            (args.iter()).position(|arg| matches!(arg.kind, ExprKind::Local(id) if id == local))?;
        // The first argument of the call is the kernel.
        match &mut e.kind {
            ExprKind::Call(_, _, args) => args.get_mut(at + 1),
            _ => None,
        }
    }
}

impl VisitorMut for Lets<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let ExprKind::Block(stmts, last) = &mut e.kind else {
            return;
        };
        let mut i = 0;
        while i < stmts.len() {
            // Its own statement counts as one.
            let local = match &stmts[i].kind {
                StmtKind::Let(id, value) if self.reads[id.index()] == 2 && self.can_move(value) => {
                    *id
                }
                _ => {
                    i += 1;
                    continue;
                }
            };
            let (before, after) = stmts.split_at_mut(i + 1);
            let next = match after.first_mut().map(|s: &mut Stmt| &mut s.kind) {
                Some(
                    StmtKind::Let(_, value) | StmtKind::Expr(value) | StmtKind::Return(Some(value)),
                ) => Some(value),
                Some(_) => None,
                None => last.as_deref_mut(),
            };
            let place = next.and_then(|next| self.place_of(next, local));
            let Some(place) = place else {
                i += 1;
                continue;
            };
            let nothing = Expr {
                kind: ExprKind::Block(Vec::new(), None),
                ty: TypeTable::VOID,
                span: place.span,
            };
            if let StmtKind::Let(_, value) = &mut before[i].kind {
                *place = std::mem::replace(value, nothing);
            }
            stmts.remove(i);
            // The one in front of it may go into this one now.
            i = i.saturating_sub(1);
        }
    }
}
