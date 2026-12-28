//! What an expression changes while it is worked out. The facts of [`super::proof`] are about the values that variables have
//! now, so what was read before such a change says nothing about them: in `n > 0 && take(&n) > 1`, the first half is about a
//! value that is gone.

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellId, Conversion, Expr, ExprKind, FuncId, LocalId, Place, PlaceRoot, PlaceStep, Ty, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::assigned::Assigned;
use crate::checker::Checker;
use crate::decl::Owner;
use crate::refine::Term;

/// What an expression may change.
#[derive(Default)]
pub(super) struct Changes {
    locals: Vec<LocalId>,
    cells: Vec<CellId>,
    /// It calls or waits for something that may change every state.
    pub states: bool,
}

impl Changes {
    /// A new value for a variable, or for a part of it.
    fn to(root: PlaceRoot) -> Self {
        let mut changes = Self::default();
        match root {
            PlaceRoot::Local(local) => changes.locals.push(local),
            PlaceRoot::Cell(cell) => changes.cells.push(cell),
        }
        changes
    }

    pub fn is_empty(&self) -> bool {
        self.locals.is_empty() && self.cells.is_empty() && !self.states
    }

    /// Adds what another expression changes.
    pub fn add(&mut self, mut other: Self) {
        self.locals.append(&mut other.locals);
        self.cells.append(&mut other.cells);
        self.states |= other.states;
    }
}

struct Finder<'c, 'a> {
    c: &'c Checker<'a>,
    found: Changes,
}

impl Finder<'_, '_> {
    /// Whether a call may change states. The head of a function of a component doesn't say it, but one that assigns and calls
    /// nothing only reads them.
    fn may_change(&self, func: FuncId) -> bool {
        if !self.c.may_change_state(func) {
            return false;
        }
        let info = &self.c.funcs[func];
        let Some(ast) = info.source.func().filter(|_| info.needs.is_none()) else {
            return true;
        };
        let mut does = Assigned::default();
        match &ast.body {
            Some(ast::FuncBody::Expr(e)) => does.expr(e, &self.c.mutating),
            Some(ast::FuncBody::Block(block)) => does.in_block(block, &self.c.mutating),
            None => return true,
        }
        let assigns = does.is_self || !does.names.is_empty();
        let calls = does.calls_value || !does.calls.is_empty();
        assigns || calls || does.waits || does.spawns || does.goes
    }

    /// Whether states may change when somebody calls this function value.
    fn may_change_when_called(&self, func: FuncId) -> bool {
        match self.c.funcs[func].owner {
            Owner::Component(_) | Owner::Service(_) => self.may_change(func),
            _ => self.c.changes_states(func),
        }
    }
}

impl Visitor for Finder<'_, '_> {
    fn place(&mut self, place: &Place) {
        match place.root {
            PlaceRoot::Local(local) => self.found.locals.push(local),
            PlaceRoot::Cell(cell) => self.found.cells.push(cell),
        }
        read::walk_place(self, place);
    }

    fn expr(&mut self, e: &Expr) {
        self.found.states |= match &e.kind {
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.may_change(*func),
            ExprKind::CallTrait { of, method, .. } => {
                let func = self.c.program.traits[*of].methods[*method as usize];
                self.may_change(func)
            }
            ExprKind::CallValue(f, _) => match self.c.kind(f.ty) {
                Ty::Func { is_async, ret, .. } => *is_async || *ret == TypeTable::VOID,
                _ => false,
            },
            // It may be given to a function that calls it.
            ExprKind::Closure(func, _) => self.may_change_when_called(*func),
            ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Await(_)
            | ExprKind::Reload(_) => true,
            _ => false,
        };
        read::walk_expr(self, e);
    }
}

/// Looks in a position for what is assigned with it.
struct PositionReads<'p, 'c, 'a> {
    c: &'c Checker<'a>,
    place: &'p Place,
    found: bool,
}

impl PositionReads<'_, '_, '_> {
    /// The fields that lead from the variable of the place to what an expression reads.
    fn fields(&self, mut e: &Expr) -> Option<Vec<u32>> {
        let mut fields = Vec::new();
        loop {
            match &e.kind {
                ExprKind::Field(of, i) => {
                    fields.push(*i);
                    e = of;
                }
                ExprKind::Convert(Conversion::Refine, of) => e = of,
                ExprKind::Local(local) if self.place.root == PlaceRoot::Local(*local) => break,
                ExprKind::Cell(cell) if self.place.root == PlaceRoot::Cell(*cell) => break,
                _ => return None,
            }
        }
        fields.reverse();
        Some(fields)
    }
}

impl Visitor for PositionReads<'_, '_, '_> {
    fn expr(&mut self, e: &Expr) {
        // A list has as many items as before when one of them is assigned.
        if let ExprKind::Call(func, _, args) = &e.kind
            && let [list] = &args[..]
            && self.c.arithmetic(*func) == Some("count")
            && let Some(fields) = self.fields(list)
            && matches!(self.place.path.get(fields.len()), Some(PlaceStep::Index(_)))
        {
            return;
        }
        if let Some(fields) = self.fields(e) {
            let mut steps = fields.iter().zip(&self.place.path);
            self.found |=
                steps.all(|(field, step)| !matches!(step, PlaceStep::Field(i) if i != field));
            return;
        }
        // Another one can be computed from it.
        self.found |= matches!(e.kind, ExprKind::Cell(_));
        read::walk_expr(self, e);
    }
}

impl Body<'_, '_> {
    /// Whether an assignment can change a position in its own place, as in `t[t[0]] = 1`.
    pub(super) fn moves_itself(&mut self, place: &Place) -> bool {
        let itself = Changes::to(place.root);
        let mut positions = place.path.iter().filter_map(|step| match step {
            PlaceStep::Index(position) => Some(position),
            _ => None,
        });
        positions.any(|position| {
            let mut reads = PositionReads {
                c: self.c,
                place,
                found: false,
            };
            reads.expr(position);
            reads.found && self.is_changed(position, &itself)
        })
    }

    pub(super) fn changes_of(&self, e: &Expr) -> Changes {
        let mut finder = Finder {
            c: self.c,
            found: Changes::default(),
        };
        finder.expr(e);
        finder.found
    }

    /// Ends the facts about what an expression has changed.
    pub(super) fn end_changed(&mut self, changes: &Changes) {
        for term in self.changed_terms(changes) {
            self.flow.forget(&self.c.terms, term);
        }
        if changes.states {
            self.states_changed();
        }
    }

    /// Whether a term is about something that an expression changes, so that nobody knows whether it means the value before that or
    /// the one after it.
    pub(super) fn rests_on(&self, term: Term, changes: &Changes) -> bool {
        if changes.is_empty() {
            return false;
        }
        let changed = self.changed_terms(changes);
        self.c.terms.is_about(term, &changed, changes.states)
    }

    /// Whether what an expression reads may have changed since.
    pub(super) fn is_changed(&mut self, e: &Expr, changes: &Changes) -> bool {
        if changes.is_empty() {
            return false;
        }
        let term = self.term_of(e);
        term.is_some_and(|term| self.rests_on(term, changes))
    }

    pub(super) fn changed_terms(&self, changes: &Changes) -> Vec<Term> {
        let terms = self.frames.last().map(|frame| &frame.terms);
        let locals = changes.locals.iter().filter_map(|l| terms?.get(l));
        let cells = changes.cells.iter().filter_map(|c| self.flow.cell(*c));
        locals.copied().chain(cells).collect()
    }
}
