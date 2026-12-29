//! What an expression changes while it is worked out. The facts of [`super::proof`] are about the values that variables have
//! now, so what was read before such a change says nothing about them: in `n > 0 && take(&n) > 1`, the first half is about a
//! value that is gone.

use mosaic_base::Symbol;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellId, CompId, Conversion, Expr, ExprKind, FuncId, Place, PlaceRoot, PlaceStep, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::assigned::Assigned;
use crate::checker::Checker;
use crate::comps::{CellState, Change, InstanceKind};
use crate::decl::Owner;
use crate::hash::Set;
use crate::refine::{Part, Term};

/// What an expression may change.
#[derive(Default)]
pub(super) struct Changes {
    /// Variables, each with the fields that lead to what changes.
    places: Vec<(PlaceRoot, Vec<u32>)>,
    /// It calls or waits for something that may change every state.
    pub states: bool,
}

impl Changes {
    /// A new value for a variable, or for a part of it.
    fn to(root: PlaceRoot) -> Self {
        Self {
            places: vec![(root, Vec::new())],
            states: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty() && !self.states
    }

    /// Adds what another expression changes.
    pub fn add(&mut self, mut other: Self) {
        self.places.append(&mut other.places);
        self.states |= other.states;
    }
}

struct Finder<'c, 'a> {
    c: &'c Checker<'a>,
    found: Changes,
}

impl Visitor for Finder<'_, '_> {
    fn place(&mut self, place: &Place) {
        self.found.places.push((place.root, fields_of(place)));
        read::walk_place(self, place);
    }

    fn expr(&mut self, e: &Expr) {
        self.found.states |= match &e.kind {
            ExprKind::Call(func, _, args) => {
                self.c.call_changes(*func) || self.c.may_call_back(*func, args)
            }
            ExprKind::CallMut(func, ..) => self.c.call_changes(*func),
            ExprKind::CallTrait { of, method, .. } => {
                let func = self.c.program.traits[*of].methods[*method as usize];
                self.c.call_changes(func)
            }
            ExprKind::CallValue(f, _) => match self.c.kind(f.ty) {
                Ty::Func { is_async, ret, .. } => *is_async || *ret == TypeTable::VOID,
                _ => false,
            },
            // It may be given to a function that calls it.
            ExprKind::Closure(func, _) => self.c.changes_when_called(*func),
            ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Await(_)
            | ExprKind::Reload(_) => true,
            _ => false,
        };
        read::walk_expr(self, e);
    }
}

impl Checker<'_> {
    /// Whether a function of another language gets a function value here that can change states. A lambda says itself what it does. Of any other
    /// value, nobody knows it here.
    pub(super) fn may_call_back(&self, func: FuncId, args: &[Expr]) -> bool {
        self.asks_foreign(func)
            && args.iter().any(|arg| {
                !matches!(arg.kind, ExprKind::Closure(..)) && self.may_hold_function(arg.ty)
            })
    }

    /// Whether a call can change states. The head of a function of a component doesn't say it, but [`Self::look_whether_reads`] may have
    /// found that it only reads them.
    pub(crate) fn call_changes(&self, func: FuncId) -> bool {
        self.may_change_state(func) && !self.only_read.contains(&func)
    }

    /// Whether states can change when somebody calls this function value.
    pub(crate) fn changes_when_called(&self, func: FuncId) -> bool {
        match self.funcs[func].owner {
            Owner::Component(_) | Owner::Service(_) => self.call_changes(func),
            _ => self.changes_states(func),
        }
    }

    /// Finds out whether a function of a component only reads states, from its text and that of the functions that it uses: its own
    /// code may not have been checked yet.
    pub(super) fn look_whether_reads(&mut self, func: FuncId) {
        if self.may_change_state(func) {
            let mut seen = Vec::new();
            if self.only_reads(func, &mut seen) {
                // They use only each other, and nothing that changes a state.
                self.only_read.extend(seen);
            }
        }
    }

    /// `seen` has the functions on the way here and those that are done.
    fn only_reads(&mut self, func: FuncId, seen: &mut Vec<FuncId>) -> bool {
        if seen.contains(&func) || self.only_read.contains(&func) {
            return true;
        }
        seen.push(func);
        let info = &self.funcs[func];
        let (owner, sig) = (info.owner, info.sig.clone());
        let Some(ast) = info.source.func().filter(|_| info.needs.is_none()) else {
            return false;
        };
        let mut does = Assigned {
            with_lambdas: true,
            ..Assigned::default()
        };
        match &ast.body {
            Some(ast::FuncBody::Expr(e)) => does.expr(e, &self.mutating),
            Some(ast::FuncBody::Block(block)) => does.in_block(block, &self.mutating),
            None => return false,
        }
        if does.is_self || does.calls_value || does.waits || does.spawns || does.goes {
            return false;
        }
        let Owner::Component(comp) = owner else {
            return does.places.is_empty() && does.calls.is_empty();
        };
        // Nobody knows what a function does that comes from outside.
        let Some(sig) = sig else {
            return false;
        };
        if sig.params.iter().any(|param| self.holds_function(param.ty)) {
            return false;
        }
        let of = &self.comps[comp];
        // The type of a state can come from its code, which could need the one that is being checked.
        if of.cells.iter().any(|cell| cell.state == CellState::Open) {
            return false;
        }
        let is_consumed = |name| of.consumed.iter().any(|it| it.name.name == name);
        let is_own = |name| of.members.contains_key(&name);
        let is_other = |name| is_own(name) || is_consumed(name);
        // A place with another name is a variable of the function itself.
        if does
            .places
            .iter()
            .any(|(name, _)| name.is_none_or(is_other))
            || does.names.iter().any(|name| is_consumed(*name))
            || does.uses(&self.needing, is_own)
            // It only reads, but gives something else each time.
            || does.uses(&self.asking, is_own)
        {
            return false;
        }
        does.names.sort_unstable();
        does.names.dedup();
        does.names.iter().all(|name| {
            let of = &self.comps[comp];
            match of.members.get(name).map(|member| &member.kind) {
                None => true,
                Some(InstanceKind::Func(next)) => {
                    let next = *next;
                    self.only_reads(next, seen)
                }
                Some(InstanceKind::Event(..)) => false,
                // It may hold a function.
                Some(InstanceKind::Cell(cell, _)) => {
                    let cell = *cell;
                    let ty = self.cell_type(comp, cell, ast.name.span);
                    !self.holds_function(ty)
                }
            }
        })
    }

    /// The names in some code, also in its lambdas, or nothing if it calls something that nobody can look into.
    fn names_used_by(
        &self,
        comp: CompId,
        look: impl FnOnce(&mut Assigned, &Set<Symbol>),
    ) -> Option<Vec<Symbol>> {
        let mut does = Assigned {
            with_lambdas: true,
            ..Assigned::default()
        };
        look(&mut does, &self.mutating);
        let is_own = |name| self.comps[comp].members.contains_key(&name);
        let calls_outside = does.uses(&self.needing, is_own) || does.uses(&self.asking, is_own);
        (!does.calls_value && !calls_outside).then_some(does.names)
    }

    /// The names of the states that a computed value of a component is made of, or nothing if something else can lead to more of them. It may
    /// have a few names too many: a variable can have the name of a state.
    pub(super) fn states_read_by(&mut self, comp: CompId, cell: CellId) -> Option<Vec<Symbol>> {
        let mut states = Vec::new();
        let mut seen = Vec::new();
        let mut open = Vec::new();
        let of = &self.comps[comp];
        // The type of a state can come from its code, which could need the one that is being checked.
        if of.cells.iter().any(|cell| cell.state == CellState::Open) {
            return None;
        }
        let value = of.cells.get(cell)?.value?;
        open.extend(self.names_used_by(comp, |does, mutating| does.expr(value, mutating))?);
        while let Some(name) = open.pop() {
            if seen.contains(&name) {
                continue;
            }
            seen.push(name);
            let of = &self.comps[comp];
            if of.consumed.iter().any(|it| it.name.name == name) {
                return None;
            }
            match of.members.get(&name).map(|member| &member.kind) {
                None => {}
                Some(InstanceKind::Event(..)) => return None,
                Some(InstanceKind::Func(func)) => {
                    let info = &self.funcs[*func];
                    let sig = info.sig.clone()?;
                    let ast = info.source.func().filter(|_| info.needs.is_none())?;
                    if sig.params.iter().any(|param| self.holds_function(param.ty)) {
                        return None;
                    }
                    let body = ast.body.as_ref()?;
                    open.extend(self.names_used_by(comp, |does, mutating| match body {
                        ast::FuncBody::Expr(e) => does.expr(e, mutating),
                        ast::FuncBody::Block(block) => does.in_block(block, mutating),
                    })?);
                }
                Some(InstanceKind::Cell(cell, change)) => {
                    let (cell, change) = (*cell, *change);
                    if change == Change::Derived {
                        let value = of.cells.get(cell)?.value?;
                        open.extend(
                            self.names_used_by(comp, |does, mutating| does.expr(value, mutating))?,
                        );
                    }
                    let ty = self.cell_type(comp, cell, self.program.comps[comp].span);
                    // It may lead to any state.
                    if self.holds_function(ty) {
                        return None;
                    }
                    if change == Change::Assigned {
                        states.push(name);
                    }
                }
            }
        }
        Some(states)
    }

    /// How [`Terms`](crate::refine::Terms) write a field of a type, and the type that it was declared with.
    pub(super) fn field_at(&self, ty: TyId, i: u32) -> Option<(Symbol, TyId)> {
        match self.kind(ty) {
            Ty::Struct(id, _) => {
                let field = self.program.structs[*id].fields.get(i as usize)?;
                Some((Symbol::new(&format!(".{}", field.name)), field.ty))
            }
            Ty::Tuple(parts) => Some((Symbol::new(&format!(".{i}")), *parts.get(i as usize)?)),
            _ => None,
        }
    }
}

/// The fields that lead to a place, up to the first item of a list or map.
fn fields_of(place: &Place) -> Vec<u32> {
    let steps = place.path.iter().map_while(|step| match step {
        PlaceStep::Field(i) => Some(*i),
        PlaceStep::Index(_) | PlaceStep::Key(_) => None,
    });
    steps.collect()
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
        for part in self.changed_parts(changes) {
            self.flow.forget(&self.c.terms, &part);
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
        let changed = self.changed_parts(changes);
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

    pub(super) fn changed_parts(&self, changes: &Changes) -> Vec<Part> {
        let places = changes.places.iter();
        places
            .filter_map(|(root, fields)| self.part_of(*root, fields))
            .collect()
    }

    /// What a new value for a place changes.
    pub(super) fn part_at(&self, place: &Place) -> Option<Part> {
        self.part_of(place.root, &fields_of(place))
    }

    /// The field of a variable that some fields lead to. Nothing if nobody has asked for the variable.
    fn part_of(&self, root: PlaceRoot, fields: &[u32]) -> Option<Part> {
        let frame = self.frames.last()?;
        let (term, mut ty) = match root {
            PlaceRoot::Local(local) => (*frame.terms.get(&local)?, frame.locals[local].ty),
            PlaceRoot::Cell(cell) => {
                let ty = self
                    .comp()
                    .map(|comp| self.c.program.comps[comp].cells[cell].ty);
                (self.flow.cell(cell)?, ty.unwrap_or(TypeTable::ERROR))
            }
        };
        let mut part = self.c.terms.part(term)?;
        for i in fields {
            let Some((name, of)) = self.c.field_at(ty, *i) else {
                break;
            };
            part.field(name);
            ty = of;
        }
        Some(part)
    }

    /// The same for names, as the text of the program has them.
    pub(super) fn part_named(&self, root: Term, ty: TyId, names: &[Symbol]) -> Option<Part> {
        let (mut part, mut ty) = (self.c.terms.part(root)?, ty);
        for name in names {
            let Ty::Struct(id, _) = self.c.kind(ty) else {
                break;
            };
            let fields = &self.c.program.structs[*id].fields;
            let Some((name, of)) = (fields.iter().position(|field| field.name == *name))
                .and_then(|i| self.c.field_at(ty, i as u32))
            else {
                break;
            };
            part.field(name);
            ty = of;
        }
        Some(part)
    }
}
