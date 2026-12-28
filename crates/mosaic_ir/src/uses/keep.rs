//! Which function values and views live longer than the operation that they are made for.
//!
//! Every place where a value can end up is a node, and an edge says that what is in one can get into the other. A value whose node
//! leads nowhere is only looked at or called.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};

use super::effect::{Table, implementations};
use crate::{
    Arm, CompUse, Expr, ExprKind, Func, FuncBody, FuncId, Iter, LocalId, Pattern, PatternVar,
    Place, PlaceRoot, PlaceStep, Program, Stmt, StmtKind, Ty, TyId,
    effects::components,
    intrinsics,
    visit::{Visitor, read},
};

/// What a function does with a value, or with a part of it, that it gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Keep {
    /// It is somewhere else afterwards.
    pub stores: bool,
    /// It is in the result.
    pub returns: bool,
    /// It is in what the function changes in place.
    pub in_self: bool,
}

impl Keep {
    const ALL: Self = Self {
        stores: true,
        returns: true,
        in_self: true,
    };
}

type Node = u32;
/// Somewhere that isn't known.
const AWAY: Node = 0;
/// The result of the function.
const RESULT: Node = 1;
const LOCALS: Node = 2;

/// Finds the types whose values can hold function values or views.
pub(super) fn holding(program: &Program) -> Vec<bool> {
    let mut holds = vec![false; program.types.len()];
    let mut is_done = false;
    while !is_done {
        is_done = true;
        for (id, ty) in program.types.iter() {
            let holding = |ty: &TyId| holds[ty.index()];
            let now = match ty {
                Ty::Func { .. } | Ty::View | Ty::Opaque(_) | Ty::Service(..) | Ty::Rendered(_) => {
                    true
                }
                Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => holding(t),
                Ty::Map(k, t) => holding(k) || holding(t),
                Ty::Tuple(ts) => ts.iter().any(holding),
                Ty::Struct(id, _) => {
                    let mut fields = program.structs[*id].fields.iter();
                    fields.any(|field| holding(&field.ty))
                }
                Ty::Enum(id, _) => {
                    let mut parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                    parts.any(|(_, ty)| holding(ty))
                }
                Ty::Refined(id) => holding(&program.refined[*id].base),
                _ => false,
            };
            if now && !holds[id.index()] {
                holds[id.index()] = true;
                is_done = false;
            }
        }
    }
    holds
}

/// Fills in [`Table::keeps`].
pub(super) fn all(table: &mut Table<'_>, edges: &[Vec<usize>]) {
    let program = table.program;
    let given = |f: &Func| (f.captures + f.params) as usize;
    table.keeps = (program.funcs.iter())
        .map(|f| vec![Keep::default(); given(f)])
        .collect();
    for group in components(edges, |to| *to) {
        loop {
            let mut has_changed = false;
            for i in &group {
                let id = FuncId(*i as u32);
                let f = &program.funcs[id];
                let holds = |i: usize| table.holds[f.locals.raw[i].ty.index()];
                if !(0..given(f)).any(holds) {
                    continue;
                }
                let keeps: Vec<Keep> = match &f.body {
                    FuncBody::Expr(body) => {
                        let mut flow =
                            Flow::new(table, f.locals.len(), f.inout_self.then_some(f.captures));
                        flow.give(body, Some(RESULT));
                        (0..given(f)).map(|i| flow.keep(i)).collect()
                    }
                    _ => (0..given(f)).map(|i| outside(table, f, i)).collect(),
                };
                if keeps != table.keeps[*i] {
                    table.keeps[*i] = keeps;
                    has_changed = true;
                }
            }
            if !has_changed {
                break;
            }
        }
    }
}

/// What a function that isn't written in Mosaic does with a parameter.
fn outside(table: &Table<'_>, f: &Func, i: usize) -> Keep {
    let is_pure = match &f.body {
        FuncBody::Intrinsic(name) => intrinsics::info(name.as_str()).pure,
        FuncBody::Extern(..) => f.is_pure,
        _ => false,
    };
    if !is_pure || f.is_async {
        return Keep::ALL;
    }
    Keep {
        stores: false,
        returns: table.holds[f.ret.index()],
        in_self: f.inout_self && i > 0,
    }
}

/// Where the values of one body go.
pub(super) struct Flow<'a, 'p> {
    table: &'a Table<'p>,
    edges: Vec<Vec<Node>>,
    /// Nodes from here on only lead to several others.
    joints: usize,
    /// The parameter that is changed in place.
    this: Option<Node>,
    /// Function values that are made here, and where they go.
    made: Vec<(*const Expr, Option<Node>)>,
    /// Locals whose values function values and views hold, and where those go.
    captured: Vec<(LocalId, Option<Node>)>,
}

impl<'a, 'p> Flow<'a, 'p> {
    pub fn new(table: &'a Table<'p>, locals: usize, this: Option<u32>) -> Self {
        let joints = LOCALS as usize + locals;
        Self {
            table,
            edges: vec![Vec::new(); joints],
            joints,
            this: this.map(|i| LOCALS + i),
            made: Vec::new(),
            captured: Vec::new(),
        }
    }

    /// Goes through a body. Gives the function values that are gone when what they are made for is done, and the locals whose
    /// values others still hold then.
    pub fn body(mut self, body: &Expr) -> (HashSet<*const Expr>, BitSet) {
        self.give(body, Some(RESULT));
        let stays =
            |to: &Option<Node>| to.is_some_and(|to| self.reach(to).iter().any(|n| n < self.joints));
        let captured = self.captured.iter().filter(|(_, to)| stays(to));
        let gone = self.made.iter().filter(|(_, to)| !stays(to));
        (
            gone.map(|(e, _)| *e).collect(),
            captured.map(|(id, _)| id.index()).collect(),
        )
    }

    fn reach(&self, from: Node) -> BitSet {
        let mut seen: BitSet = [from as usize].into_iter().collect();
        let mut open = vec![from];
        while let Some(node) = open.pop() {
            for to in &self.edges[node as usize] {
                if seen.insert(*to as usize) {
                    open.push(*to);
                }
            }
        }
        seen
    }

    fn keep(&self, i: usize) -> Keep {
        let from = LOCALS + i as u32;
        let reach = self.reach(from);
        let this = self.this.filter(|this| *this != from);
        Keep {
            stores: reach.contains(AWAY as usize),
            returns: reach.contains(RESULT as usize),
            in_self: this.is_some_and(|this| reach.contains(this as usize)),
        }
    }

    fn joint(&mut self, to: impl IntoIterator<Item = Node>) -> Node {
        self.edges.push(to.into_iter().collect());
        self.edges.len() as u32 - 1
    }

    /// The node for what a function does with a value. `this` is what the function changes in place.
    fn kept(&mut self, keep: Keep, to: Option<Node>, this: Option<Node>) -> Option<Node> {
        let stores = keep.stores.then_some(AWAY);
        let returns = to.filter(|_| keep.returns);
        let in_self = this.filter(|_| keep.in_self);
        let mut nodes = [stores, returns, in_self].into_iter().flatten().peekable();
        nodes.peek()?;
        Some(self.joint(nodes))
    }

    /// Goes through an expression whose value gets to a node, or is only looked at.
    fn give(&mut self, e: &Expr, to: Option<Node>) {
        let to = to.filter(|_| self.table.holds[e.ty.index()]);
        match &e.kind {
            ExprKind::Local(id) => {
                if let Some(to) = to {
                    self.edges[LOCALS as usize + id.index()].push(to);
                }
            }
            ExprKind::Field(of, _)
            | ExprKind::Some(of)
            | ExprKind::Convert(_, of)
            | ExprKind::CheckRefined(_, of)
            | ExprKind::Await(of)
            | ExprKind::Spawn(of) => self.give(of, to),
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts) => parts.iter().for_each(|part| self.give(part, to)),
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.give(key, to);
                    self.give(value, to);
                }
            }
            ExprKind::If(cond, a, b) => {
                self.give(cond, None);
                self.give(a, to);
                b.iter().for_each(|b| self.give(b, to));
            }
            ExprKind::Match(value, arms) => {
                let names = arms.iter().map(|arm| &arm.pattern);
                let node = self.names(names);
                self.give(value, node);
                for Arm { guard, body, .. } in arms {
                    guard.iter().for_each(|guard| self.give(guard, None));
                    self.give(body, to);
                }
            }
            ExprKind::Is(value, pattern) => {
                let node = self.names([&**pattern]);
                self.give(value, node);
            }
            ExprKind::Block(stmts, value) => {
                stmts.iter().for_each(|s| self.stmt(s));
                value.iter().for_each(|value| self.give(value, to));
            }
            ExprKind::Try { value, .. } => {
                let to = self.joint([RESULT].into_iter().chain(to));
                self.give(value, Some(to));
            }
            ExprKind::Call(func, _, args) => {
                let is_other = args.len() > self.table.program.funcs[*func].params as usize;
                let (instance, args) = args.split_at(usize::from(is_other));
                instance.iter().for_each(|e| self.give(e, None));
                self.args(&[*func], 0, args, to, None);
            }
            ExprKind::CallMut(func, _, place, args) => {
                self.positions(place);
                let this = root(place);
                if let PlaceRoot::Local(id) = place.root {
                    let keep = self.keep_of(*func, 0);
                    if let Some(node) = self.kept(keep, to, None) {
                        self.edges[LOCALS as usize + id.index()].push(node);
                    }
                }
                self.args(&[*func], 1, args, to, Some(this));
            }
            ExprKind::CallValue(callee, args) => {
                // A function value can give what it holds. What it holds isn't followed there, so that counts as the function
                // value itself.
                self.give(callee, to);
                args.iter().for_each(|arg| self.give(arg, Some(AWAY)));
            }
            ExprKind::CallService(service, method, args) => {
                let program = self.table.program;
                let funcs: Vec<FuncId> = implementations(program, *service, *method).collect();
                self.args(&funcs, 0, args, to, None);
            }
            // A work runs when this is long over.
            ExprKind::Emit(_, args)
            | ExprKind::Background(_, args)
            | ExprKind::CallTrait { values: args, .. } => {
                args.iter().for_each(|arg| self.give(arg, Some(AWAY)));
            }
            ExprKind::MakeService(_, props) => {
                props
                    .iter()
                    .for_each(|(_, value)| self.give(value, Some(AWAY)));
            }
            ExprKind::Closure(func, captures) => {
                self.made.push((e, to));
                for (i, capture) in captures.iter().enumerate() {
                    each_local(capture, &mut |id| self.captured.push((id, to)));
                    let keep = self.keep_of(*func, i);
                    // Who calls it isn't known here, so what it gives can get anywhere.
                    let is_away = keep.stores || keep.returns;
                    let node = self.joint(to.into_iter().chain(is_away.then_some(AWAY)));
                    self.give(capture, Some(node));
                }
            }
            ExprKind::ViewBlock(_) => self.made.push((e, to)),
            ExprKind::MakeView(usage) => self.views(usage),
            ExprKind::Render(render) => {
                let props = render.props.iter().map(|(_, e)| e);
                let services = render.services.iter().map(|(_, e)| e);
                let contexts = render.contexts.iter().map(|(_, e)| e);
                for e in props.chain(services).chain(contexts) {
                    self.give(e, Some(AWAY));
                }
            }
            _ => read::walk_expr(&mut Parts(self), e),
        }
    }

    fn keep_of(&self, func: FuncId, param: usize) -> Keep {
        let f = &self.table.program.funcs[func];
        if f.is_async {
            // It goes on when the call is done.
            return Keep::ALL;
        }
        self.table.keeps[func.index()]
            .get(param)
            .copied()
            .unwrap_or(Keep::ALL)
    }

    /// Arguments of a call of one of these functions, or of an unknown one.
    fn args(
        &mut self,
        funcs: &[FuncId],
        first: usize,
        args: &[Expr],
        to: Option<Node>,
        this: Option<Node>,
    ) {
        for (i, arg) in args.iter().enumerate() {
            let mut keep = if funcs.is_empty() {
                Keep::ALL
            } else {
                Keep::default()
            };
            for func in funcs {
                let one = self.keep_of(*func, first + i);
                keep.stores |= one.stores;
                keep.returns |= one.returns;
                keep.in_self |= one.in_self;
            }
            let node = self.kept(keep, to, this);
            self.give(arg, node);
        }
    }

    /// Everything in the views of an instance can be used at any time later.
    fn views(&mut self, usage: &CompUse) {
        struct Locals<'x, 'a, 'p>(&'x mut Flow<'a, 'p>);
        impl Visitor for Locals<'_, '_, '_> {
            fn local(&mut self, id: &LocalId) {
                self.0.edges[LOCALS as usize + id.index()].push(AWAY);
                self.0.captured.push((*id, Some(AWAY)));
            }
        }
        Locals(self).comp_use(usage);
    }

    fn positions(&mut self, place: &Place) {
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                self.give(e, None);
            }
        }
    }

    /// The node for a value that patterns take apart.
    fn names<'x>(&mut self, patterns: impl IntoIterator<Item = &'x Pattern>) -> Option<Node> {
        let mut found = Vec::new();
        for pattern in patterns {
            each_name(pattern, &mut |id| found.push(LOCALS + id.0));
        }
        (!found.is_empty()).then(|| self.joint(found))
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(id, e) => self.give(e, Some(LOCALS + id.0)),
            StmtKind::LetPattern(pattern, e, or_else) => {
                let node = self.names([pattern]);
                self.give(e, node);
                or_else.iter().for_each(|e| self.give(e, None));
            }
            StmtKind::Assign(place, e) | StmtKind::AssignOp(_, place, e) => {
                self.positions(place);
                self.give(e, Some(root(place)));
            }
            StmtKind::Return(value) => value.iter().for_each(|e| self.give(e, Some(RESULT))),
            StmtKind::For {
                pattern,
                iter: Iter::Value(value),
                body,
            } => {
                let node = self.names([pattern]);
                self.give(value, node);
                self.give(body, None);
            }
            _ => read::walk_stmt(&mut Parts(self), s),
        }
    }
}

/// The parts of something that only looks at them.
struct Parts<'x, 'a, 'p>(&'x mut Flow<'a, 'p>);

impl Visitor for Parts<'_, '_, '_> {
    fn expr(&mut self, e: &Expr) {
        self.0.give(e, None);
    }
}

fn root(place: &Place) -> Node {
    match place.root {
        PlaceRoot::Local(id) => LOCALS + id.0,
        PlaceRoot::Cell(_) => AWAY,
    }
}

/// Every local that a pattern sets.
pub(super) fn each_name(pattern: &Pattern, f: &mut dyn FnMut(LocalId)) {
    match pattern {
        Pattern::Bind(PatternVar::Local(id)) => f(*id),
        Pattern::Some(p) => each_name(p, f),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) | Pattern::Or(ps) => {
            ps.iter().for_each(|p| each_name(p, f));
        }
        _ => {}
    }
}

/// Every mention of a local in an expression.
pub(super) fn each_local(e: &Expr, f: &mut dyn FnMut(LocalId)) {
    struct Locals<'a>(&'a mut dyn FnMut(LocalId));
    impl Visitor for Locals<'_> {
        fn local(&mut self, id: &LocalId) {
            (self.0)(*id);
        }
    }
    Locals(f).expr(e);
}

/// Every local that is declared inside of an expression in order to make a number: something without an owner and without a place that it could point to.
pub(super) fn each_local_of_numbers(e: &Expr, table: &Table<'_>, f: &mut dyn FnMut(LocalId)) {
    struct Declared<'a, 'p> {
        table: &'a Table<'p>,
        is_number: bool,
        found: &'a mut dyn FnMut(LocalId),
    }
    impl Visitor for Declared<'_, '_> {
        fn expr(&mut self, e: &Expr) {
            let outer = self.is_number;
            self.is_number |= self.table.is_plain(e.ty);
            if self.is_number {
                match &e.kind {
                    ExprKind::Match(_, arms) => {
                        arms.iter()
                            .for_each(|arm| each_name(&arm.pattern, self.found));
                    }
                    ExprKind::Is(_, pattern) => each_name(pattern, self.found),
                    _ => {}
                }
            }
            read::walk_expr(self, e);
            self.is_number = outer;
        }

        fn stmt(&mut self, s: &Stmt) {
            if self.is_number {
                match &s.kind {
                    StmtKind::Let(id, _) => (self.found)(*id),
                    StmtKind::LetPattern(pattern, ..) | StmtKind::For { pattern, .. } => {
                        each_name(pattern, self.found);
                    }
                    _ => {}
                }
            }
            read::walk_stmt(self, s);
        }
    }
    let mut declared = Declared {
        table,
        is_number: false,
        found: f,
    };
    declared.expr(e);
}
