//! What the optimizer has to know about code before it may leave it out, move it or repeat it.

use mosaic_base::{BitSet, Idx, IndexVec};

use crate::{
    BinaryOp, Expr, ExprKind, FuncBody, FuncId, Iter, LocalId, PlaceStep, Program, Stmt, StmtKind, Ty,
    TyId, UnaryOp, intrinsics,
    types_util::underlying,
    visit::{Visitor, read},
};

/// Facts about one function.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct FuncFacts {
    /// It has no effects, always ends, and never stops the program.
    pub droppable: bool,
    /// It has no effects.
    pub pure: bool,
    /// It can call itself, directly or not.
    pub recursive: bool,
    /// Number of expressions and statements.
    pub size: u32,
    /// How many places mention it.
    pub mentions: u32,
}

/// What [`Facts::check`] lets through.
#[derive(Clone, Copy)]
struct Rules {
    /// This is the body of a pure function, where changing locals and leaving early have no effect outside.
    whole: bool,
    /// It may stop the program, or never end.
    stops: bool,
}

/// Facts about every function of a program.
pub(super) struct Facts {
    pub funcs: IndexVec<FuncId, FuncFacts>,
    /// Functions, each after those it calls, as far as that is possible.
    pub order: Vec<FuncId>,
}

impl Facts {
    /// Needs up-to-date effects.
    pub fn new(program: &Program) -> Self {
        let mut facts = Self {
            funcs: IndexVec::new(),
            order: Vec::with_capacity(program.funcs.len()),
        };
        let mut calls: Vec<Vec<FuncId>> = Vec::with_capacity(program.funcs.len());
        for func in &program.funcs {
            let mut mentioned = Mentioned::default();
            if let FuncBody::Expr(body) = &func.body {
                mentioned.expr(body);
            }
            facts.funcs.push(FuncFacts {
                pure: func.is_pure && !func.is_async,
                size: mentioned.size,
                ..FuncFacts::default()
            });
            calls.push(mentioned.funcs);
        }
        let mut everywhere = Mentioned::default();
        read::walk_program(&mut everywhere, program);
        for id in everywhere.funcs {
            facts.funcs[id].mentions += 1;
        }
        facts.sort(&calls);
        for id in facts.order.clone() {
            facts.funcs[id].droppable = facts.func_droppable(program, id);
        }
        facts
    }

    /// Finds an order with callees first, and which functions are recursive.
    fn sort(&mut self, calls: &[Vec<FuncId>]) {
        /// Tarjan's algorithm, with a stack of its own since programs can be deep.
        const NEW: u32 = u32::MAX;
        let mut index = vec![NEW; calls.len()];
        let mut low = vec![0u32; calls.len()];
        let mut on_stack = BitSet::new();
        let mut stack = Vec::new();
        let mut next = 0;
        for root in 0..calls.len() {
            if index[root] != NEW {
                continue;
            }
            let mut work = vec![(root, 0)];
            while let Some((f, at)) = work.pop() {
                if at == 0 {
                    index[f] = next;
                    low[f] = next;
                    next += 1;
                    stack.push(f);
                    on_stack.insert(f);
                }
                if let Some(callee) = calls[f].get(at) {
                    let callee = callee.index();
                    work.push((f, at + 1));
                    if index[callee] == NEW {
                        work.push((callee, 0));
                    } else if on_stack.contains(callee) {
                        low[f] = low[f].min(index[callee]);
                    }
                    if callee == f {
                        self.funcs[FuncId::new(f)].recursive = true;
                    }
                    continue;
                }
                if low[f] == index[f] {
                    let start = stack.iter().rposition(|g| *g == f).unwrap_or(0);
                    let group = stack.split_off(start);
                    for g in &group {
                        on_stack.remove(*g);
                        let id = FuncId::new(*g);
                        self.funcs[id].recursive |= group.len() > 1;
                        self.order.push(id);
                    }
                }
                if let Some((caller, _)) = work.last() {
                    low[*caller] = low[*caller].min(low[f]);
                }
            }
        }
    }

    fn func_droppable(&self, program: &Program, id: FuncId) -> bool {
        let (facts, func) = (self.funcs[id], &program.funcs[id]);
        if !facts.pure || facts.recursive {
            return false;
        }
        match &func.body {
            FuncBody::Expr(body) => self.check(program, body, Rules { whole: true, stops: false }),
            FuncBody::Intrinsic(name) => {
                let info = intrinsics::info(name.as_str());
                info.pure && !info.stops
            }
            FuncBody::Kernel(id) => {
                let kernel = &program.kernels[*id];
                self.funcs[kernel.reference].droppable
            }
            _ => false,
        }
    }

    /// Whether leaving out this expression can't be noticed: it has no effects, ends, and never stops the program. Names it binds
    /// must not be used elsewhere.
    pub fn droppable(&self, program: &Program, e: &Expr) -> bool {
        self.check(program, e, Rules { whole: false, stops: false })
    }

    /// Whether evaluating this expression does nothing but give a value or stop the program.
    pub fn quiet(&self, program: &Program, e: &Expr) -> bool {
        self.check(program, e, Rules { whole: false, stops: true })
    }

    fn check(&self, program: &Program, e: &Expr, rules: Rules) -> bool {
        let Rules { whole, stops } = rules;
        let ends = |e: &Expr| self.check(program, e, rules);
        let calls = |f: FuncId| {
            let facts = self.funcs[f];
            if stops { facts.pure } else { facts.droppable }
        };
        let all = |es: &[Expr]| es.iter().all(ends);
        match &e.kind {
            ExprKind::Const(_)
            | ExprKind::Local(_)
            | ExprKind::Cell(_)
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::None
            | ExprKind::ServiceCell(..) => true,
            ExprKind::Unary(UnaryOp::Not, a) => ends(a),
            ExprKind::Unary(UnaryOp::Neg, a) => (stops || is_float(program, a.ty)) && ends(a),
            ExprKind::Binary(op, a, b) => {
                (stops || never_stops(program, *op, a.ty)) && ends(a) && ends(b)
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => ends(a) && ends(b),
            ExprKind::Convert(_, a)
            | ExprKind::Field(a, _)
            | ExprKind::Some(a)
            | ExprKind::Json(_, a) => ends(a),
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts)
            | ExprKind::Concat(parts)
            | ExprKind::Closure(_, parts) => all(parts),
            ExprKind::Map(entries) => entries.iter().all(|(k, v)| ends(k) && ends(v)),
            ExprKind::Call(f, _, args) => calls(*f) && all(args),
            ExprKind::Panic(a) => stops && ends(a),
            ExprKind::CallMut(f, _, place, args) => {
                // The function itself is pure; what it changes is a local of the body.
                whole && calls(*f) && !has_index(&place.path) && all(args)
            }
            ExprKind::Block(stmts, value) => {
                stmts.iter().all(|s| self.check_stmt(program, s, rules))
                    && value.as_ref().is_none_or(|v| ends(v))
            }
            ExprKind::If(cond, then, or_else) => {
                ends(cond) && ends(then) && or_else.as_ref().is_none_or(|e| ends(e))
            }
            ExprKind::Match(value, arms) => {
                ends(value)
                    && (arms.iter())
                        .all(|arm| arm.guard.as_ref().is_none_or(ends) && ends(&arm.body))
            }
            ExprKind::Is(value, _) => ends(value),
            ExprKind::Try { value, .. } => whole && ends(value),
            ExprKind::CheckRefined(id, a) => {
                calls(program.refined[*id].condition) && ends(a)
            }
            _ => false,
        }
    }

    fn check_stmt(&self, program: &Program, s: &Stmt, rules: Rules) -> bool {
        let whole = rules.whole;
        let ends = |e: &Expr| self.check(program, e, rules);
        match &s.kind {
            StmtKind::Let(_, e) | StmtKind::Expr(e) => ends(e),
            StmtKind::LetPattern(_, e, or_else) => {
                whole && ends(e) && or_else.as_ref().is_none_or(ends)
            }
            StmtKind::Assign(place, e) => whole && !has_index(&place.path) && ends(e),
            StmtKind::AssignOp(op, place, e) => {
                whole
                    && !has_index(&place.path)
                    && never_stops(program, *op, place.ty)
                    && ends(e)
            }
            StmtKind::Return(e) => whole && e.as_ref().is_none_or(ends),
            StmtKind::Break | StmtKind::Continue => whole,
            // Lists don't grow while they are gone through, so these end when their body does.
            StmtKind::For { iter, body, .. } => {
                whole
                    && ends(body)
                    && match iter {
                        Iter::Value(value) => ends(value),
                        Iter::Range { start, end, .. } => ends(start) && ends(end),
                    }
            }
            StmtKind::While(..) | StmtKind::Defer(_) | StmtKind::Expect(_) => false,
        }
    }
}

fn has_index(path: &[PlaceStep]) -> bool {
    path.iter().any(|step| !matches!(step, PlaceStep::Field(_)))
}

fn is_float(program: &Program, ty: TyId) -> bool {
    match program.types.get(underlying(program, ty)) {
        Ty::Float | Ty::Float32 => true,
        Ty::Dim(dim) => *dim != crate::Dim::Bytes,
        _ => false,
    }
}

/// Whether `a op b` with an `a` of this type never stops the program.
pub(super) fn never_stops(program: &Program, op: BinaryOp, ty: TyId) -> bool {
    use BinaryOp::*;
    matches!(op, Eq | Ne | Lt | Le | Gt | Ge | BitAnd | BitOr | BitXor) || is_float(program, ty)
}

/// Number of expressions and statements.
pub(super) fn size(e: &Expr) -> u32 {
    let mut mentioned = Mentioned::default();
    mentioned.expr(e);
    mentioned.size
}

/// Collects mentions of functions, and counts.
#[derive(Default)]
struct Mentioned {
    funcs: Vec<FuncId>,
    size: u32,
}

impl Visitor for Mentioned {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.funcs.push(*id);
    }
    fn refined_id(&mut self, _: &crate::RefinedId) {}
    fn expr(&mut self, e: &Expr) {
        self.size += 1;
        read::walk_expr(self, e);
    }
    fn stmt(&mut self, s: &Stmt) {
        self.size += 1;
        read::walk_stmt(self, s);
    }
}

/// How the locals of a body are used.
pub(super) struct Uses<'a> {
    pub locals: Vec<LocalUse>,
    /// Something in the body may change a cell, or do anything else that other code can see.
    pub changes: bool,
    /// The innermost part of the body that runs any number of times, or later than where it is written. Numbered from 1; 0 is the body.
    region: u32,
    regions: u32,
    facts: &'a Facts,
}

/// How one local is used.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct LocalUse {
    /// Times it is read, besides being changed in place.
    pub reads: u32,
    /// Of those, times that only a field or part is read.
    pub parts: u32,
    /// Times it is replaced as a whole.
    pub replaced: u32,
    /// Times it is changed in place, or in part, which also reads it.
    pub changed: u32,
    /// The innermost part of the body that may run repeatedly, where it is set.
    pub set_region: u32,
    /// And where it is read last.
    pub read_region: u32,
}

impl LocalUse {
    /// It keeps the value it was first given.
    pub const fn is_constant(&self) -> bool {
        self.replaced == 0 && self.changed == 0
    }
}

impl<'a> Uses<'a> {
    /// Looks at a body with this many locals.
    pub fn of(facts: &'a Facts, locals: usize, body: &Expr) -> Self {
        let mut uses = Self {
            locals: vec![LocalUse::default(); locals],
            changes: false,
            region: 0,
            regions: 0,
            facts,
        };
        uses.expr(body);
        uses
    }

    /// Looks at a part that is evaluated repeatedly, or later. Each gets a number of its own, so that two loops next to each other
    /// aren't taken for one.
    fn region(&mut self, f: impl FnOnce(&mut Self)) {
        let outside = self.region;
        self.regions += 1;
        self.region = self.regions;
        f(self);
        self.region = outside;
    }
}

impl Visitor for Uses<'_> {
    fn local(&mut self, id: &LocalId) {
        // Read or set; the callers that know better don't come here.
        self.locals[id.index()].set_region = self.region;
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.changes |= !self.facts.funcs[*id].pure;
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => {
                let local = &mut self.locals[id.index()];
                local.reads += 1;
                local.read_region = self.region;
            }
            ExprKind::Field(a, _) if matches!(a.kind, ExprKind::Local(_)) => {
                if let ExprKind::Local(id) = &a.kind {
                    self.locals[id.index()].parts += 1;
                }
                self.expr(a);
            }
            // Its codes run again whenever something changes.
            ExprKind::MakeView(_) => self.region(|uses| read::walk_expr(uses, e)),
            ExprKind::Quantifier(q) => {
                self.expr(&q.domain);
                self.region(|uses| {
                    q.names.iter().for_each(|name| uses.local(name));
                    if let Some(filter) = &q.filter {
                        uses.expr(filter);
                    }
                    uses.expr(&q.body);
                });
            }
            ExprKind::CallValue(..)
            | ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::MakeService(..)
            | ExprKind::Render(_)
            | ExprKind::CallTrait { .. } => {
                self.changes = true;
                read::walk_expr(self, e);
            }
            _ => read::walk_expr(self, e),
        }
    }

    fn place(&mut self, place: &crate::Place) {
        match place.root {
            crate::PlaceRoot::Local(id) => {
                let local = &mut self.locals[id.index()];
                local.changed += 1;
            }
            crate::PlaceRoot::Cell(_) => self.changes = true,
        }
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                self.expr(e);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Assign(place, value) => {
                self.place(place);
                if let (crate::PlaceRoot::Local(id), true) = (place.root, place.path.is_empty()) {
                    let local = &mut self.locals[id.index()];
                    local.changed -= 1;
                    local.replaced += 1;
                }
                self.expr(value);
            }
            StmtKind::While(cond, body) => self.region(|uses| {
                uses.expr(cond);
                uses.expr(body);
            }),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    Iter::Value(value) => self.expr(value),
                    Iter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                }
                self.region(|uses| {
                    uses.pattern(pattern);
                    uses.expr(body);
                });
            }
            // Runs later than where it is written.
            StmtKind::Defer(e) => self.region(|uses| uses.expr(e)),
            _ => read::walk_stmt(self, s),
        }
    }
}
