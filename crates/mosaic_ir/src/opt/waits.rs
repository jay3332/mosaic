//! Keeps views and `watch`es waiting for the size of their instance. The text of the program decides whether they do (see [`crate::text`]), but
//! what names the size can be in a branch that never runs, which gets lost here.
//!
//! So before anything else, code that waits gets a statement in front that reads the size and does nothing with it. All passes leave
//! statements of this kind alone. In the end, they are taken out where the code still names the size.

use crate::{
    CellId, CellKind, Code, CompId, CompUse, Component, Expr, ExprKind, Program, Stmt, StmtKind,
    View, text,
    visit::{VisitorMut, write},
};

use super::{facts::Facts, shape::take};

/// Marks what waits.
pub(super) fn mark(program: &mut Program) {
    each_component(program, |program, id, code| {
        if let Some(size) = text::needs_size(program, id, &code.expr) {
            put(program, id, size, &mut code.expr);
        }
    });
}

/// Takes out the marks that aren't needed, and puts the others where nothing is hidden behind them.
pub(super) fn settle(program: &mut Program) {
    each_component(program, |program, id, code| {
        let cells = &program.comps[id].cells;
        let mut marks = TakeOut {
            is_mark: &|stmt| read_alone(stmt).is_some_and(|cell| is_size(&cells[cell].kind)),
            found: None,
        };
        marks.expr(&mut code.expr);
        if let Some(size) = marks.found
            && text::needs_size(program, id, &code.expr).is_none()
        {
            put(program, id, size, &mut code.expr);
        }
    });
}

/// Whether there is a mark in what is evaluated first.
pub(super) fn has_mark(facts: &Facts, comp: Option<CompId>, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Block(stmts, value) => {
            let mut stmts = stmts.iter();
            stmts.any(|s| matches!(&s.kind, StmtKind::Expr(e) if facts.is_mark(comp, e)))
                || value.as_ref().is_some_and(|e| has_mark(facts, comp, e))
        }
        ExprKind::Is(first, _) | ExprKind::And(first, _) => has_mark(facts, comp, first),
        ExprKind::Tuple(parts) => parts.first().is_some_and(|e| has_mark(facts, comp, e)),
        _ => false,
    }
}

pub(super) const fn is_size(kind: &CellKind) -> bool {
    matches!(kind, CellKind::SelfWidth | CellKind::SelfHeight)
}

fn read_alone(stmt: &Stmt) -> Option<CellId> {
    match &stmt.kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::Cell(cell),
            ..
        }) => Some(*cell),
        _ => None,
    }
}

/// Puts a mark into what is evaluated first. Patterns and the two ends of a range stay on the outside, because backends look for them there.
fn put(program: &Program, comp: CompId, size: CellId, e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Is(first, _) | ExprKind::And(first, _) => put(program, comp, size, first),
        ExprKind::Tuple(parts) if !parts.is_empty() => put(program, comp, size, &mut parts[0]),
        _ => {
            let (ty, span) = (e.ty, e.span);
            let read = Expr::new(
                ExprKind::Cell(size),
                program.comps[comp].cells[size].ty,
                span,
            );
            let stmt = Stmt {
                kind: StmtKind::Expr(read),
                span,
            };
            let value = Box::new(take(e));
            *e = Expr::new(ExprKind::Block(vec![stmt], Some(value)), ty, span);
        }
    }
}

struct TakeOut<'a> {
    is_mark: &'a dyn Fn(&Stmt) -> bool,
    found: Option<CellId>,
}

impl VisitorMut for TakeOut<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        if let ExprKind::Block(stmts, value) = &mut e.kind {
            stmts.retain(|stmt| {
                let mark = (self.is_mark)(stmt);
                if mark {
                    self.found = self.found.or(read_alone(stmt));
                }
                !mark
            });
            if stmts.is_empty()
                && let Some(value) = value.take()
            {
                *e = *value;
            }
        }
    }
}

/// Calls `f` for each code that has to wait if it needs the size, in components that use theirs. While it does, the component in the program is as
/// it was before.
fn each_component(program: &mut Program, mut f: impl FnMut(&Program, CompId, &mut Code)) {
    let ids: Vec<CompId> = (program.comps.iter_enumerated())
        .filter(|(_, comp)| comp.cells.iter().any(|cell| is_size(&cell.kind)))
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        let mut comp = program.comps[id].clone();
        each_code(&mut comp, &mut |code| f(program, id, code));
        program.comps[id] = comp;
    }
}

fn each_code(comp: &mut Component, f: &mut dyn FnMut(&mut Code)) {
    comp.watches
        .iter_mut()
        .for_each(|watch| f(&mut watch.value));
    for block in comp.blocks.iter_mut() {
        block.views.iter_mut().for_each(|view| of_view(view, f));
    }
}

fn of_view(view: &mut View, f: &mut dyn FnMut(&mut Code)) {
    match view {
        View::Node(node) => {
            if let Some(inner) = &mut node.comp {
                of_use(inner, f);
            }
            node.children.iter_mut().for_each(|child| of_view(child, f));
        }
        View::Comp(usage) => of_use(usage, f),
        View::If { cond: code, .. }
        | View::Slot { value: code, .. }
        | View::ProvideContext { value: code, .. } => f(code),
        View::Match { value, arms, .. } => {
            f(value);
            (arms.iter_mut()).for_each(|arm| arm.guard.iter_mut().for_each(&mut *f));
        }
        View::For { iter, key, .. } => {
            f(iter);
            key.iter_mut().for_each(f);
        }
        View::ProvideService { value, .. } => {
            value.props.iter_mut().for_each(|(_, code)| f(code));
        }
    }
}

fn of_use(usage: &mut CompUse, f: &mut dyn FnMut(&mut Code)) {
    usage.props.iter_mut().for_each(|(_, code)| f(code));
}
