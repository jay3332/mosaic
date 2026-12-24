//! Takes out locals and statements that nothing needs, and puts values that are used once where they are used.

use mosaic_base::{Idx, IndexVec};

use super::Cx;
use super::facts::Uses;
use super::shape::{block, has_defer, has_only_operands, operands, take};
use crate::{
    Expr, ExprKind, Iter, Local, LocalId, Pattern, PatternVar, Place, PlaceRoot, PlaceStep, Stmt, StmtKind,
    TyId,
    visit::{Visitor, VisitorMut, read, write},
};

/// How many expressions to look through for the place where a local is read.
const FARTHEST: u32 = 400;

/// Cleans up a body. Its first `given` locals are set by whoever runs it, and are kept.
pub(super) fn run(cx: &Cx<'_>, locals: &mut IndexVec<LocalId, Local>, given: usize, e: &mut Expr) {
    // Each round can make more unused.
    for _ in 0..8 {
        let mut pass = Clean {
            cx,
            uses: Uses::of(cx.facts, locals.len(), e),
            changed: false,
        };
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
        self.cx.facts.droppable(self.cx.program, e)
    }

    /// Whether the value stays the same until the end of the body, wherever it is evaluated.
    fn stable(&self, e: &Expr) -> bool {
        struct Stable<'a>(&'a Uses<'a>, bool);
        impl Visitor for Stable<'_> {
            fn local(&mut self, id: &LocalId) {
                self.1 &= self.0.locals[id.index()].is_constant();
            }
            fn cell(&mut self, _: &crate::CellId) {
                self.1 &= !self.0.changes;
            }
            fn func_id(&mut self, _: &crate::FuncId, _: Option<&Vec<TyId>>) {
                // It may read cells.
                self.1 &= !self.0.changes;
            }
            fn expr(&mut self, e: &Expr) {
                self.1 &= !matches!(e.kind, ExprKind::ServiceCell(..)) || !self.0.changes;
                // A name can only be given once, and in one place.
                self.1 &= !matches!(e.kind, ExprKind::Block(..) | ExprKind::Match(..) | ExprKind::Is(..));
                if self.1 {
                    read::walk_expr(self, e);
                }
            }
        }
        let mut stable = Stable(&self.uses, true);
        stable.expr(e);
        stable.1
    }

    /// Puts `value` where `id` is read, if that is the first thing that happens in `e`.
    fn first_read(&self, e: &mut Expr, id: LocalId, value: &mut Option<Expr>) -> Next {
        match &e.kind {
            ExprKind::Local(other) if *other == id => {
                if let Some(value) = value.take() {
                    *e = value;
                }
                return Next::Found;
            }
            ExprKind::Local(other) if self.uses.locals[other.index()].is_constant() => return Next::Inert,
            ExprKind::Const(_) | ExprKind::None | ExprKind::Global(_) | ExprKind::Token(_) => {
                return Next::Inert;
            }
            ExprKind::Cell(_) if !self.uses.changes => return Next::Inert,
            ExprKind::Block(stmts, value_) => {
                // Blocks come apart where they can, so this one starts with something that stays.
                let first = stmts.first_mut();
                return match (first, value_) {
                    (Some(first), _) => match self.first_read_in(first, id, value) {
                        Next::Found => Next::Found,
                        _ => Next::Stop,
                    },
                    (None, Some(e)) => self.first_read(e, id, value),
                    (None, None) => Next::Inert,
                };
            }
            _ => {}
        }
        let mut any = false;
        for operand in operands(e) {
            any = true;
            match self.first_read(operand, id, value) {
                Next::Inert => {}
                other => return other,
            }
        }
        if any && has_only_operands(e) && self.droppable(e) && self.stable(e) {
            Next::Inert
        } else {
            Next::Stop
        }
    }

    fn first_read_in(&self, s: &mut Stmt, id: LocalId, value: &mut Option<Expr>) -> Next {
        let plain = |place: &Place| place.path.iter().all(|s| matches!(s, PlaceStep::Field(_)));
        match &mut s.kind {
            StmtKind::Let(_, e)
            | StmtKind::Expr(e)
            | StmtKind::Return(Some(e))
            | StmtKind::LetPattern(_, e, _) => self.first_read(e, id, value),
            StmtKind::For { iter, .. } => match iter {
                Iter::Value(e) => self.first_read(e, id, value),
                Iter::Range { start, end, .. } => match self.first_read(start, id, value) {
                    Next::Inert => self.first_read(end, id, value),
                    other => other,
                },
            },
            StmtKind::Assign(place, e) if plain(place) => self.first_read(e, id, value),
            // The place is read before the value is evaluated, which nobody notices when that changes nothing.
            StmtKind::AssignOp(_, place, e)
                if plain(place)
                    && value.as_ref().is_some_and(|v| self.cx.facts.quiet(self.cx.program, v)) =>
            {
                self.first_read(e, id, value)
            }
            _ => Next::Stop,
        }
    }

    /// Puts the value of a local where it is read, if it is read once and that makes no difference.
    fn forward(&mut self, id: LocalId, value: Expr, stmts: &mut [Stmt], end: &mut Option<Box<Expr>>) -> Option<Expr> {
        let uses = self.uses.locals[id.index()];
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
            (Some(next), _) => self.first_read_in(next, id, &mut value),
            (None, Some(end)) => self.first_read(end, id, &mut value),
            (None, None) => Next::Stop,
        };
        value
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
            if let StmtKind::Expr(value) = &s.kind
                && self.droppable(value)
            {
                self.changed = true;
                continue;
            }
            kept.push(s);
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
