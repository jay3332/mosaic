//! What runs in the background gets everything that it reads handed over.
//!
//! The work of an [`ExprKind::Background`] has the values of the moment at which it was started, though it runs later and maybe on another core. So
//! at the end of [`crate::mono`], after [`crate::text`] has written down what the text says, every work becomes a function that captures what it
//! reads. After that nobody has to know about it: whoever runs a program evaluates the captures and calls a function.
//!
//! - **Cells, values of services and tokens** that the work names, also in the functions that it calls, are captured. Functions that read some
//!   get second versions: those that are called have them as further parameters, the last ones, and lambdas as further captures.
//! - **What a component computes** is handed on as a function, so that the work finds it out only if it needs it, and once. The work captures
//!   [what is known](ExprKind::Known) of the cell and everything that its code reads. If nothing is known, that code runs in the work.
//!   The function comes from [`ONCE`].
//! - **Functions of a component** that a work calls get second versions outside of it, also if they read nothing.
//!
//! A work writes nothing, waits for nothing and calls no service. The checker sees to that.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec, Span, Symbol};

use crate::{
    Arm, CellId, CellKind, CompId, Expr, ExprKind, Func, FuncBody, FuncId, Local, LocalId, Pattern,
    PatternVar, Program, ServiceId, Stmt, StmtKind, TokenId, Ty, TyId,
    visit::{Visitor, VisitorMut, read, write},
};

/// The intrinsic that makes of a function one that is worked out at most once: `once(work: () -> T) -> () -> T`.
pub const ONCE: &str = "func.once";

/// Hands over to every work what it reads. Doing it again changes nothing.
pub(crate) fn lift(program: &mut Program) {
    struct Works(BTreeSet<FuncId>);
    impl Visitor for Works {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Background(func, _) = &e.kind {
                self.0.insert(*func);
            }
            read::walk_expr(self, e);
        }
    }
    let mut works = Works(BTreeSet::new());
    read::walk_program(&mut works, program);
    let mut lift = Lift {
        program,
        reads: HashMap::new(),
        versions: HashMap::new(),
        once: HashMap::new(),
    };
    let mut done = HashMap::new();
    for work in works.0 {
        if let Some(new) = lift.work(work) {
            done.insert(work, new);
        }
    }
    if done.is_empty() {
        return;
    }
    struct Replace(HashMap<FuncId, Work>);
    impl VisitorMut for Replace {
        fn expr(&mut self, e: &mut Expr) {
            write::walk_expr(self, e);
            if let ExprKind::Background(func, captures) = &mut e.kind
                && let Some(new) = self.0.get(func)
            {
                *func = new.func;
                let span = e.span;
                let given = new
                    .takes
                    .iter()
                    .map(|(kind, ty)| Expr::new(kind.clone(), *ty, span));
                captures.extend(given);
            }
        }
    }
    write::walk_program(&mut Replace(done), program);
}

/// Whether a function reads nothing of the place where it is started, directly or in what it calls.
pub(crate) fn is_apart(program: &Program, func: FuncId) -> bool {
    let mut found = Found::default();
    let mut todo = vec![func];
    let mut seen = HashSet::from([func]);
    while let Some(id) = todo.pop() {
        if let FuncBody::Expr(body) = &program.funcs[id].body {
            found.expr(body);
        }
        if program.funcs[id].owner.is_some() {
            return false;
        }
        todo.extend(found.calls.drain(..).filter(|id| seen.insert(*id)));
    }
    found.reads.is_empty()
}

/// Something that code reads and that isn't its own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Read {
    Cell(CellId),
    Service(ServiceId, u32),
    Token(TokenId),
}

/// What code reads and calls itself.
#[derive(Default)]
struct Found {
    reads: BTreeSet<Read>,
    calls: Vec<FuncId>,
}

impl Visitor for Found {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(id) | ExprKind::Known(id) => {
                self.reads.insert(Read::Cell(*id));
            }
            ExprKind::ServiceCell(service, i) => {
                self.reads.insert(Read::Service(*service, *i));
            }
            ExprKind::Token(id) => {
                self.reads.insert(Read::Token(*id));
            }
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.calls.push(*func);
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
}

/// The new form of a work.
struct Work {
    func: FuncId,
    /// What it captures besides what it did, to be evaluated where it is started.
    takes: Vec<(ExprKind, TyId)>,
}

struct Lift<'p> {
    program: &'p mut Program,
    /// What functions read, with everything that they call.
    reads: HashMap<FuncId, BTreeSet<Read>>,
    /// Second versions of functions, and whether as a function value.
    versions: HashMap<(FuncId, bool), FuncId>,
    /// [`ONCE`], by the type of the result.
    once: HashMap<TyId, FuncId>,
}

impl Lift<'_> {
    /// Makes the new form of a work. Nothing if it can stay as it is.
    fn work(&mut self, func: FuncId) -> Option<Work> {
        if !self.is_bound(func) {
            return None;
        }
        let comp = self.program.funcs[func].owner.map(|(comp, _)| comp);
        let reads = self.reads_of(func);
        let computed = self.computed(comp, &reads);
        if computed.is_empty() {
            let takes = reads
                .iter()
                .map(|read| (kind_of(*read), self.type_of(comp, *read)));
            let takes = takes.collect();
            let func = self.version(func, true, comp);
            return Some(Work { func, takes });
        }
        Some(self.with_computed(func, comp?, &reads, &computed))
    }

    /// `[own…, reads…, known…] () => { let a = once(() => known_a ?? code of a); …; work() }`
    fn with_computed(
        &mut self,
        func: FuncId,
        comp: CompId,
        reads: &BTreeSet<Read>,
        computed: &[CellId],
    ) -> Work {
        let work = &self.program.funcs[func];
        let (name, span, ret) = (work.name, work.span, work.ret);
        let own = work.captures;
        let mut locals: IndexVec<LocalId, Local> =
            work.locals.raw[..own as usize].iter().cloned().collect();
        // Everything that isn't computed, also what only the code of a computed value reads.
        let mut plain = BTreeSet::new();
        let codes = computed.iter().map(|cell| self.code_reads(comp, *cell));
        for read in reads
            .iter()
            .copied()
            .chain(codes.flatten().collect::<Vec<_>>())
        {
            if !self.is_computed(Some(comp), read) {
                plain.insert(read);
            }
        }
        let mut slots = Slots::new();
        let mut takes = Vec::new();
        for read in plain {
            let ty = self.type_of(Some(comp), read);
            slots.insert(
                read,
                (
                    locals.push(local(name_of(self.program, comp, read), ty, span)),
                    ty,
                ),
            );
            takes.push((kind_of(read), ty));
        }
        let mut known = Vec::new();
        for cell in computed {
            let ty = self.program.comps[comp].cells[*cell].ty;
            let ty = self.program.types.intern(Ty::Optional(ty));
            let name = self.program.comps[comp].cells[*cell].name;
            known.push(Expr::new(
                ExprKind::Local(locals.push(local(name, ty, span))),
                ty,
                span,
            ));
            takes.push((ExprKind::Known(*cell), ty));
        }
        let captures = locals.len() as u32;
        let mut stmts = Vec::new();
        // Each comes after those that its code reads.
        for (cell, known) in computed.iter().zip(known) {
            let value = self.program.comps[comp].cells[*cell].ty;
            let ty = self.function_of(value);
            let code = self.code_as_func(comp, *cell);
            let mut given = vec![known];
            given.extend(handed(&self.code_reads(comp, *cell), &slots, span));
            let code = Expr::new(ExprKind::Closure(code, given), ty, span);
            let once = self.once(value, ty);
            let once = Expr::new(ExprKind::Call(once, Vec::new(), vec![code]), ty, span);
            let id = locals.push(local(self.program.comps[comp].cells[*cell].name, ty, span));
            slots.insert(Read::Cell(*cell), (id, ty));
            stmts.push(Stmt {
                kind: StmtKind::Let(id, once),
                span,
            });
        }
        let inner = self.version(func, true, Some(comp));
        let mut given: Vec<Expr> = (locals.iter_enumerated().take(own as usize))
            .map(|(id, local)| Expr::new(ExprKind::Local(id), local.ty, span))
            .collect();
        given.extend(handed(reads, &slots, span));
        let ty = self.function_of(ret);
        let inner = Expr::new(ExprKind::Closure(inner, given), ty, span);
        let call = Expr::new(ExprKind::CallValue(Box::new(inner), Vec::new()), ret, span);
        let body = Expr::new(ExprKind::Block(stmts, Some(Box::new(call))), ret, span);
        let func = self
            .program
            .funcs
            .push(new_func(name, span, locals, captures, ret, body));
        Work { func, takes }
    }

    /// The code of a computed cell as a lambda: it captures what is known of the cell, and what the code reads.
    fn code_as_func(&mut self, comp: CompId, cell: CellId) -> FuncId {
        let reads = self.code_reads(comp, cell);
        let (name, ty) = {
            let cell = &self.program.comps[comp].cells[cell];
            (cell.name, cell.ty)
        };
        let CellKind::Computed(code) = &self.program.comps[comp].cells[cell].kind else {
            unreachable!("only the code of what is computed is asked for");
        };
        let mut code = code.clone();
        let span = code.expr.span;
        let optional = self.program.types.intern(Ty::Optional(ty));
        let mut locals = IndexVec::from_iter([local(name, optional, span)]);
        let mut slots = Slots::new();
        for read in &reads {
            let ty = self.slot_type(Some(comp), *read);
            let name = name_of(self.program, comp, *read);
            slots.insert(*read, (locals.push(local(name, ty, span)), ty));
        }
        let captures = locals.len() as u32;
        write::VisitorMut::expr(
            &mut Shift {
                from: 0,
                by: captures,
            },
            &mut code.expr,
        );
        locals.raw.extend(code.locals.raw);
        self.rewrite(&mut code.expr, &slots, Some(comp));
        let found = locals.push(local(name, ty, span));
        let arm = |pattern, body| Arm {
            pattern,
            guard: None,
            body,
        };
        let bind = Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(found))));
        let arms = vec![
            arm(bind, Expr::new(ExprKind::Local(found), ty, span)),
            arm(Pattern::None, code.expr),
        ];
        let known = Expr::new(ExprKind::Local(LocalId(0)), optional, span);
        let body = Expr::new(ExprKind::Match(Box::new(known), arms), ty, span);
        (self.program.funcs).push(new_func(name, span, locals, captures, ty, body))
    }

    /// The version of a function that gets what it reads as further parameters, or as further captures if it is used as a value.
    fn version(&mut self, func: FuncId, is_value: bool, comp: Option<CompId>) -> FuncId {
        if !self.is_bound(func) {
            return func;
        }
        if let Some(known) = self.versions.get(&(func, is_value)) {
            return *known;
        }
        let new = self.program.funcs[func].clone();
        let new = self.program.funcs.push(new);
        // It is known before its body is looked at, which can call it again.
        self.versions.insert((func, is_value), new);
        let reads = self.reads_of(func);
        let mut slots = Slots::new();
        let mut at = {
            let func = &self.program.funcs[func];
            func.captures + if is_value { 0 } else { func.params }
        };
        let first = at;
        let mut more = Vec::new();
        for read in &reads {
            let ty = self.slot_type(comp, *read);
            let name = comp.map_or(Symbol::EMPTY, |comp| name_of(self.program, comp, *read));
            more.push(local(name, ty, self.program.funcs[func].span));
            slots.insert(*read, (LocalId(at), ty));
            at += 1;
        }
        let count = at - first;
        let mut body = std::mem::replace(&mut self.program.funcs[new].body, FuncBody::None);
        if let FuncBody::Expr(body) = &mut body {
            write::VisitorMut::expr(
                &mut Shift {
                    from: first,
                    by: count,
                },
                body,
            );
            self.rewrite(body, &slots, comp);
        }
        let of = &mut self.program.funcs[new];
        of.body = body;
        of.owner = None;
        of.locals.raw.splice(first as usize..first as usize, more);
        of.reads = BitSet::new();
        of.needs = Vec::new();
        if is_value {
            of.captures += count;
        } else {
            of.params += count;
            if !of.defaults.is_empty() {
                of.defaults.extend((0..count).map(|_| None));
            }
        }
        new
    }

    /// Lets code read its slots in place of cells, and call second versions.
    fn rewrite(&mut self, body: &mut Expr, slots: &Slots, comp: Option<CompId>) {
        struct Rewrite<'a, 'p> {
            lift: &'a mut Lift<'p>,
            slots: &'a Slots,
            comp: Option<CompId>,
        }
        impl Rewrite<'_, '_> {
            fn call(
                &mut self,
                func: &mut FuncId,
                is_value: bool,
                args: &mut Vec<Expr>,
                span: Span,
            ) {
                if self.lift.is_bound(*func) {
                    let reads = self.lift.reads_of(*func);
                    args.extend(handed(&reads, self.slots, span));
                    *func = self.lift.version(*func, is_value, self.comp);
                }
            }
        }
        impl VisitorMut for Rewrite<'_, '_> {
            fn expr(&mut self, e: &mut Expr) {
                write::walk_expr(self, e);
                let span = e.span;
                let read = match &mut e.kind {
                    ExprKind::Call(func, _, args) | ExprKind::CallMut(func, _, _, args) => {
                        return self.call(func, false, args, span);
                    }
                    ExprKind::Closure(func, captures) => {
                        return self.call(func, true, captures, span);
                    }
                    ExprKind::Cell(id) => Read::Cell(*id),
                    ExprKind::ServiceCell(service, i) => Read::Service(*service, *i),
                    ExprKind::Token(id) => Read::Token(*id),
                    _ => return,
                };
                let Some((slot, ty)) = self.slots.get(&read) else {
                    return;
                };
                e.kind = ExprKind::Local(*slot);
                if self.lift.is_computed(self.comp, read) {
                    let value = Expr::new(ExprKind::Local(*slot), *ty, span);
                    e.kind = ExprKind::CallValue(Box::new(value), Vec::new());
                }
            }
        }
        Rewrite {
            lift: self,
            slots,
            comp,
        }
        .expr(body);
    }

    /// Whether a function needs something of the instance or place where it is called.
    fn is_bound(&mut self, func: FuncId) -> bool {
        let of = &self.program.funcs[func];
        let has_code = matches!(of.body, FuncBody::Expr(_));
        has_code && (of.owner.is_some() || !self.reads_of(func).is_empty())
    }

    fn reads_of(&mut self, func: FuncId) -> BTreeSet<Read> {
        if let Some(known) = self.reads.get(&func) {
            return known.clone();
        }
        let mut found = Found::default();
        found.calls.push(func);
        let reads = self.follow(found);
        self.reads.insert(func, reads.clone());
        reads
    }

    fn follow(&self, mut found: Found) -> BTreeSet<Read> {
        let mut seen = HashSet::new();
        while let Some(id) = found.calls.pop() {
            if seen.insert(id)
                && let FuncBody::Expr(body) = &self.program.funcs[id].body
            {
                found.expr(body);
            }
        }
        found.reads
    }

    /// What the code of a computed cell reads. Other computed cells are among it, but not what they read.
    fn code_reads(&self, comp: CompId, cell: CellId) -> BTreeSet<Read> {
        let mut found = Found::default();
        if let CellKind::Computed(code) = &self.program.comps[comp].cells[cell].kind {
            found.expr(&code.expr);
        }
        self.follow(found)
    }

    fn is_computed(&self, comp: Option<CompId>, read: Read) -> bool {
        let (Some(comp), Read::Cell(cell)) = (comp, read) else {
            return false;
        };
        matches!(
            self.program.comps[comp].cells[cell].kind,
            CellKind::Computed(_)
        )
    }

    /// The computed cells among these and among what those read, each after the ones that it reads.
    fn computed(&self, comp: Option<CompId>, reads: &BTreeSet<Read>) -> Vec<CellId> {
        struct Order<'a, 'p> {
            lift: &'a Lift<'p>,
            comp: CompId,
            seen: BitSet,
            out: Vec<CellId>,
        }
        impl Order<'_, '_> {
            fn add(&mut self, reads: &BTreeSet<Read>) {
                for read in reads {
                    let Read::Cell(cell) = *read else { continue };
                    if self.lift.is_computed(Some(self.comp), *read)
                        && self.seen.insert(cell.index())
                    {
                        self.add(&self.lift.code_reads(self.comp, cell));
                        self.out.push(cell);
                    }
                }
            }
        }
        let Some(comp) = comp else { return Vec::new() };
        let mut order = Order {
            lift: self,
            comp,
            seen: BitSet::new(),
            out: Vec::new(),
        };
        order.add(reads);
        order.out
    }

    /// The type of the value itself.
    fn type_of(&self, comp: Option<CompId>, read: Read) -> TyId {
        match read {
            Read::Cell(cell) => {
                let comp = comp.expect("only code of a component reads cells");
                self.program.comps[comp].cells[cell].ty
            }
            Read::Service(service, i) => self.program.services[service].cells[i as usize].1,
            Read::Token(token) => self.program.tokens[token].ty,
        }
    }

    /// The type in which it is handed on.
    fn slot_type(&mut self, comp: Option<CompId>, read: Read) -> TyId {
        let ty = self.type_of(comp, read);
        if self.is_computed(comp, read) {
            self.function_of(ty)
        } else {
            ty
        }
    }

    /// `() -> T`
    fn function_of(&mut self, ret: TyId) -> TyId {
        self.program.types.intern(Ty::Func {
            is_async: false,
            params: Vec::new(),
            ret,
        })
    }

    /// [`ONCE`] for functions of the type `ty`, whose result is a `value`.
    fn once(&mut self, value: TyId, ty: TyId) -> FuncId {
        if let Some(known) = self.once.get(&value) {
            return *known;
        }
        let span = Span::default();
        let locals = IndexVec::from_iter([local(Symbol::EMPTY, ty, span)]);
        let func = self.program.funcs.push(Func {
            captures: 0,
            params: 1,
            body: FuncBody::Intrinsic(Symbol::new(ONCE)),
            ..new_func(Symbol::new("once"), span, locals, 0, ty, nothing(ty, span))
        });
        self.once.insert(value, func);
        func
    }
}

/// Where code finds what it reads, with the type of the slot.
type Slots = BTreeMap<Read, (LocalId, TyId)>;

/// Hands on what a function reads, in the order of its slots.
fn handed(reads: &BTreeSet<Read>, slots: &Slots, span: Span) -> Vec<Expr> {
    let slot = |read: &Read| {
        let (id, ty) = slots[read];
        Expr::new(ExprKind::Local(id), ty, span)
    };
    reads.iter().map(slot).collect()
}

fn kind_of(read: Read) -> ExprKind {
    match read {
        Read::Cell(id) => ExprKind::Cell(id),
        Read::Service(service, i) => ExprKind::ServiceCell(service, i),
        Read::Token(id) => ExprKind::Token(id),
    }
}

fn name_of(program: &Program, comp: CompId, read: Read) -> Symbol {
    match read {
        Read::Cell(id) => program.comps[comp].cells[id].name,
        Read::Service(service, i) => program.services[service].cells[i as usize].0,
        Read::Token(_) => Symbol::EMPTY,
    }
}

fn local(name: Symbol, ty: TyId, span: Span) -> Local {
    Local {
        name,
        ty,
        mutable: false,
        span,
    }
}

fn nothing(ty: TyId, span: Span) -> Expr {
    Expr::new(ExprKind::Error, ty, span)
}

fn new_func(
    name: Symbol,
    span: Span,
    locals: IndexVec<LocalId, Local>,
    captures: u32,
    ret: TyId,
    body: Expr,
) -> Func {
    Func {
        name,
        span,
        owner: None,
        generics: Vec::new(),
        locals,
        captures,
        params: 0,
        defaults: Vec::new(),
        inout_self: false,
        ret,
        is_async: false,
        body: FuncBody::Expr(body),
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: true,
    }
}

/// Makes room among the locals.
struct Shift {
    from: u32,
    by: u32,
}

impl VisitorMut for Shift {
    fn local(&mut self, id: &mut LocalId) {
        if id.0 >= self.from {
            id.0 += self.by;
        }
    }
}
