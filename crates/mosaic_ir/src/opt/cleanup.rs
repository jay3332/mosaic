//! Takes out locals and statements that nothing needs, and puts values that are used once where they are used.

use mosaic_base::{Idx, IndexVec};

use super::Cx;
use super::facts::{Uses, never_stops};
use super::shape::{binds, block, each_operand, has_defer, has_only_operands, take};
use crate::{
    Expr, ExprKind, Iter, Local, LocalId, Pattern, PatternVar, Place, PlaceRoot, PlaceStep, Stmt,
    StmtKind, TyId, UnaryOp,
    effects::is_service,
    visit::{Visitor, VisitorMut, read, write},
};

/// How many expressions to look through for the place where a local is read.
const FARTHEST: u32 = 400;

/// How deep inside an expression a local is replaced by its value. A long row of values, each of them for the next one, would otherwise become an
/// expression that is as deep as the row is long, and everything that goes through it needs as much stack.
const DEEPEST: u32 = 64;

/// Cleans up a body. Its first `given` locals are set by whoever runs it, and are kept. The last value of `result` is needed after the
/// body has run.
pub(super) fn run(
    cx: &Cx<'_>,
    locals: &mut IndexVec<LocalId, Local>,
    given: usize,
    result: Option<LocalId>,
    e: &mut Expr,
) {
    // Each round can make more unused.
    for _ in 0..8 {
        let mut pass = Clean {
            cx,
            uses: Uses::of(cx.facts, locals.len(), e),
            changed: false,
        };
        if let Some(id) = result {
            pass.uses.locals[id.index()].reads += 1;
        }
        pass.expr(e);
        if !pass.changed {
            break;
        }
    }
    compact(cx, locals, given, e);
}

struct Clean<'a> {
    cx: &'a Cx<'a>,
    /// From before this round. Changes only ever make a local used less.
    uses: Uses<'a>,
    changed: bool,
}

/// What was found where a local might be read next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    /// It was read, and has been replaced.
    Found,
    /// Nothing that matters is evaluated.
    Inert,
    /// Something else happens first.
    Stop,
}

impl Clean<'_> {
    fn droppable(&self, e: &Expr) -> bool {
        self.cx.droppable(e)
    }

    /// Whether the value stays the same until the end of the body, wherever it is evaluated.
    fn stable(&self, e: &Expr) -> bool {
        struct Stable<'a>(&'a Uses<'a>, bool, &'a crate::Program);
        impl Visitor for Stable<'_> {
            fn local(&mut self, id: &LocalId) {
                self.1 &= self.0.locals[id.index()].is_constant();
            }
            fn cell(&mut self, _: &crate::CellId) {
                self.1 &= !self.0.changes;
            }
            fn func_id(&mut self, id: &crate::FuncId, _: Option<&Vec<TyId>>) {
                let func = &self.2.funcs[*id];
                self.1 &= !self.0.changes || (func.reads.is_empty() && func.needs.is_empty());
            }
            fn expr(&mut self, e: &Expr) {
                let elsewhere = match &e.kind {
                    ExprKind::ServiceCell(..) => true,
                    ExprKind::Field(of, _) => is_service(self.2, of.ty),
                    _ => false,
                };
                self.1 &= !elsewhere || !self.0.changes;
                if self.1 {
                    read::walk_expr(self, e);
                }
            }
        }
        let mut stable = Stable(&self.uses, true, self.cx.program);
        stable.expr(e);
        stable.1
    }

    /// Puts `value` where `id` is read, if that is the first thing that happens in `e`, which is `deep` levels inside the whole.
    fn first_read(&self, e: &mut Expr, id: LocalId, value: &mut Option<Expr>, deep: u32) -> Next {
        if deep > DEEPEST {
            return Next::Stop;
        }
        match &e.kind {
            ExprKind::Local(other) if *other == id => {
                if let Some(value) = value.take() {
                    *e = value;
                }
                return Next::Found;
            }
            ExprKind::Local(other) if self.uses.locals[other.index()].is_constant() => {
                return Next::Inert;
            }
            ExprKind::Const(_) | ExprKind::None | ExprKind::Token(_) => return Next::Inert,
            ExprKind::Global(_) if self.droppable(e) => return Next::Inert,
            ExprKind::Cell(_) if !self.uses.changes && self.droppable(e) => return Next::Inert,
            ExprKind::Block(..) => {
                let ExprKind::Block(stmts, end) = &mut e.kind else {
                    return Next::Stop;
                };
                // Blocks come apart where they can, so this one starts with something that stays.
                let first = stmts.first_mut();
                return match (first, end) {
                    (Some(first), _) => match self.first_read_in(first, id, value, deep + 1) {
                        Next::Found => Next::Found,
                        _ => Next::Stop,
                    },
                    (None, Some(e)) => self.first_read(e, id, value, deep + 1),
                    (None, None) => Next::Inert,
                };
            }
            _ => {}
        }
        let (mut any, mut found) = (false, Next::Inert);
        each_operand(e, |operand| {
            any = true;
            found = self.first_read(operand, id, value, deep + 1);
            found == Next::Inert
        });
        if found != Next::Inert {
            return found;
        }
        if any && has_only_operands(e) && self.droppable(e) && self.stable(e) {
            Next::Inert
        } else {
            Next::Stop
        }
    }

    fn first_read_in(
        &self,
        s: &mut Stmt,
        id: LocalId,
        value: &mut Option<Expr>,
        deep: u32,
    ) -> Next {
        let plain = |place: &Place| place.path.iter().all(|s| matches!(s, PlaceStep::Field(_)));
        match &mut s.kind {
            StmtKind::Let(_, e)
            | StmtKind::Expr(e)
            | StmtKind::Return(Some(e))
            | StmtKind::LetPattern(_, e, _) => self.first_read(e, id, value, deep),
            StmtKind::For { iter, .. } => match iter {
                Iter::Value(e) => self.first_read(e, id, value, deep),
                Iter::Range { start, end, .. } => match self.first_read(start, id, value, deep) {
                    Next::Inert => self.first_read(end, id, value, deep),
                    other => other,
                },
            },
            StmtKind::Assign(place, e) if plain(place) => self.first_read(e, id, value, deep),
            // The place is read before the value is evaluated, which nobody notices when that changes nothing.
            StmtKind::AssignOp(_, place, e)
                if plain(place)
                    && value
                        .as_ref()
                        .is_some_and(|v| self.cx.facts.quiet(self.cx.program, v)) =>
            {
                self.first_read(e, id, value, deep)
            }
            _ => Next::Stop,
        }
    }

    /// Whether a local isn't changed by what follows. Doesn't look far.
    fn stays(&self, id: LocalId, stmts: &[Stmt], end: &Option<Box<Expr>>) -> bool {
        struct Changed {
            id: LocalId,
            left: u32,
        }
        impl Changed {
            fn found(&mut self) {
                self.left = 0;
            }
        }
        impl Visitor for Changed {
            fn place(&mut self, place: &Place) {
                if matches!(place.root, PlaceRoot::Local(id) if id == self.id) {
                    self.found();
                }
                read::walk_place(self, place);
            }
            fn expr(&mut self, e: &Expr) {
                if self.left > 0 {
                    self.left -= 1;
                    read::walk_expr(self, e);
                }
            }
        }
        if self.uses.locals[id.index()].is_constant() {
            return true;
        }
        let mut changed = Changed { id, left: FARTHEST };
        stmts.iter().for_each(|s| changed.stmt(s));
        if let Some(end) = end {
            changed.expr(end);
        }
        changed.left > 0
    }

    /// Puts the value of a local where it is read, if it is read once and that makes no difference.
    fn forward(
        &mut self,
        id: LocalId,
        value: Expr,
        stmts: &mut [Stmt],
        end: &mut Option<Box<Expr>>,
    ) -> Option<Expr> {
        let uses = self.uses.locals[id.index()];
        if let ExprKind::Local(other) = value.kind
            && uses.is_constant()
            && self.stays(other, stmts, end)
        {
            let mut rename = Rename(id, other);
            stmts.iter_mut().for_each(|s| rename.stmt(s));
            if let Some(end) = end {
                rename.expr(end);
            }
            // Its own reads now are reads of the other one.
            let other = &mut self.uses.locals[other.index()];
            other.reads += uses.reads - 1;
            other.parts += uses.parts;
            other.read_region = uses.read_region;
            return None;
        }
        if !uses.is_constant() || uses.reads != 1 || uses.read_region != uses.set_region {
            return Some(value);
        }
        if self.droppable(&value) && self.stable(&value) {
            let mut put = Put {
                id,
                value: Some(value),
                left: FARTHEST,
            };
            // Statements are kept last to first.
            for s in stmts.iter_mut().rev() {
                put.stmt(s);
            }
            if let Some(end) = end {
                put.expr(end);
            }
            return put.value;
        }
        let mut value = Some(value);
        match (stmts.last_mut(), end) {
            (Some(next), _) => self.first_read_in(next, id, &mut value, 0),
            (None, Some(end)) => self.first_read(end, id, &mut value, 0),
            (None, None) => Next::Stop,
        };
        value
    }
}

impl Clean<'_> {
    /// Adds what has to be left of an expression whose value nobody wants to statements that are kept last to first.
    fn unused(&mut self, mut e: Expr, kept: &mut Vec<Stmt>) {
        if self.droppable(&e) {
            self.changed = true;
            return;
        }
        let only_operands = match &e.kind {
            ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::List(_)
            | ExprKind::Some(_)
            | ExprKind::Convert(..)
            | ExprKind::Concat(_)
            | ExprKind::Closure(..)
            | ExprKind::Unary(UnaryOp::Not, _) => true,
            // Reading a cell of a service can stop the program.
            ExprKind::Field(of, _) => !is_service(self.cx.program, of.ty),
            ExprKind::Is(_, p) => !binds(p),
            ExprKind::Binary(op, a, _) => never_stops(self.cx.program, *op, a.ty),
            ExprKind::If(_, then, or_else) => {
                self.droppable(then) && or_else.as_ref().is_none_or(|e| self.droppable(e))
            }
            _ => false,
        };
        if only_operands {
            self.changed = true;
            let mut parts = Vec::new();
            each_operand(&mut e, |part| {
                parts.push(take(part));
                true
            });
            for part in parts.into_iter().rev() {
                self.unused(part, kept);
            }
            return;
        }
        kept.push(Stmt {
            span: e.span,
            kind: StmtKind::Expr(e),
        });
    }
}

impl VisitorMut for Clean<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let (ty, span) = (e.ty, e.span);
        let ExprKind::Block(stmts, end) = &mut e.kind else {
            return;
        };
        // From the last statement to the first, so that `kept` has what follows, last to first.
        let mut kept: Vec<Stmt> = Vec::with_capacity(stmts.len());
        while let Some(mut s) = stmts.pop() {
            match s.kind {
                StmtKind::Let(id, value) => {
                    let uses = self.uses.locals[id.index()];
                    if uses.reads == 0 && uses.changed == 0 {
                        self.changed = true;
                        s.kind = StmtKind::Expr(value);
                    } else {
                        match self.forward(id, value, &mut kept, end) {
                            Some(value) => s.kind = StmtKind::Let(id, value),
                            None => {
                                self.changed = true;
                                continue;
                            }
                        }
                    }
                }
                StmtKind::Assign(place, value) => {
                    let unused = |id: LocalId| {
                        let uses = self.uses.locals[id.index()];
                        uses.reads == 0 && uses.changed == 0
                    };
                    match place.root {
                        PlaceRoot::Local(id) if place.path.is_empty() && unused(id) => {
                            self.changed = true;
                            s.kind = StmtKind::Expr(value);
                        }
                        _ => s.kind = StmtKind::Assign(place, value),
                    }
                }
                _ => {}
            }
            match s.kind {
                StmtKind::Expr(value) => self.unused(value, &mut kept),
                StmtKind::Defer(value) if self.droppable(&value) => self.changed = true,
                StmtKind::For { iter, body, .. } if self.droppable(&body) => {
                    self.changed = true;
                    match iter {
                        Iter::Value(value) => self.unused(value, &mut kept),
                        Iter::Range { start, end, .. } => {
                            self.unused(end, &mut kept);
                            self.unused(start, &mut kept);
                        }
                    }
                }
                _ => kept.push(s),
            }
        }
        kept.reverse();
        let end = end.take().map(|e| *e);
        *e = if has_defer(&kept) {
            Expr::new(ExprKind::Block(kept, end.map(Box::new)), ty, span)
        } else {
            block(kept, end, ty, span)
        };
    }
}

/// Puts a value where a local is read.
struct Put {
    id: LocalId,
    value: Option<Expr>,
    left: u32,
}

impl VisitorMut for Put {
    fn expr(&mut self, e: &mut Expr) {
        if self.value.is_none() || self.left == 0 {
            return;
        }
        self.left -= 1;
        if matches!(e.kind, ExprKind::Local(id) if id == self.id) {
            if let Some(value) = self.value.take() {
                *e = value;
            }
            return;
        }
        write::walk_expr(self, e);
    }
}

/// Reads another local instead.
struct Rename(LocalId, LocalId);

impl VisitorMut for Rename {
    fn local(&mut self, id: &mut LocalId) {
        if *id == self.0 {
            *id = self.1;
        }
    }
}

/// Renumbers the locals that are left, and drops names of patterns that nothing reads.
fn compact(cx: &Cx<'_>, locals: &mut IndexVec<LocalId, Local>, given: usize, e: &mut Expr) {
    struct Names<'a>(&'a Uses<'a>);
    impl VisitorMut for Names<'_> {
        fn pattern(&mut self, p: &mut Pattern) {
            write::walk_pattern(self, p);
            if let Pattern::Bind(PatternVar::Local(id)) = p {
                let uses = self.0.locals[id.index()];
                if uses.reads == 0 && uses.is_constant() {
                    *p = Pattern::Any;
                }
            }
        }
    }
    let uses = Uses::of(cx.facts, locals.len(), e);
    Names(&uses).expr(e);
    for (i, local) in locals.iter_mut().enumerate() {
        if i >= given {
            local.mutable &= !uses.locals[i].is_constant();
        }
    }

    struct Seen(Vec<bool>);
    impl Visitor for Seen {
        fn local(&mut self, id: &LocalId) {
            self.0[id.index()] = true;
        }
    }
    let mut seen = Seen((0..locals.len()).map(|i| i < given).collect());
    seen.expr(e);
    if seen.0.iter().all(|s| *s) {
        return;
    }

    struct Renumber(Vec<LocalId>);
    impl VisitorMut for Renumber {
        fn local(&mut self, id: &mut LocalId) {
            *id = self.0[id.index()];
        }
    }
    let mut next = 0;
    let new = seen.0.iter().map(|seen| {
        let id = LocalId(next);
        next += u32::from(*seen);
        id
    });
    Renumber(new.collect()).expr(e);
    let mut i = 0;
    locals.raw.retain(|_| {
        i += 1;
        seen.0[i - 1]
    });
}
