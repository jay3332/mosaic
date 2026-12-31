//! What is known at each place, for refinement types.
//!
//! [`Flow`] holds the facts of the path that is being checked, and [`Reader`] says what they are about: it turns lowered
//! expressions into terms of [`crate::refine`]. Nothing of this runs in projects without refinement types.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    CellId, CellKind, Const, Conversion, Expr, ExprKind, FuncId, Iter, LocalId, Pattern,
    PatternVar, Place, PlaceRoot, PlaceStep, RefinedId, StmtKind, Ty, TyId, TypeTable, UnaryOp,
};

use super::assigned::Assigned;
use super::call::unit_word;
use super::changes::Changes;
use super::order::Proved;
use super::terms::{Reader, Subject};
use super::{Body, LocalName, VarId};
use crate::comps::{Change, InstanceKind};
use crate::consts::PendingProof;
use crate::hash::Map;
use crate::refine::{
    Around, Compare, Facts, Kind, Misfit, NewCount, Number, Part, Range, Stability, Term, Terms,
    Verdict, fits,
};

/// The facts at the place that is being checked.
pub(super) struct Flow {
    on: bool,
    facts: Facts,
    vars: Map<VarId, Term>,
    cells: Map<CellId, Term>,
    /// What was proved with these facts, for code that runs in another order than that in which it is checked.
    pub proved: Vec<Proved>,
}

impl Flow {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            facts: Facts::new(),
            vars: Map::default(),
            cells: Map::default(),
            proved: Vec::new(),
        }
    }

    /// Whether anything asks for facts.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The facts, to come back to them.
    pub fn fork(&self) -> Facts {
        self.facts.clone()
    }

    /// Goes on with other facts, and gives those that held so far.
    pub fn back(&mut self, facts: Facts) -> Facts {
        std::mem::replace(&mut self.facts, facts)
    }

    /// What a cell stands for, if anything asked for it.
    pub fn cell(&self, cell: CellId) -> Option<Term> {
        self.cells.get(&cell).copied()
    }

    /// Ends the facts about a part of a variable.
    pub fn forget(&mut self, terms: &Terms, part: &Part) {
        self.facts.forget(terms, part);
    }

    /// Goes on after branches that started with `before`. Only those whose end is reached are given.
    pub fn join(&mut self, before: Facts, branches: &[Facts]) {
        self.facts = before.join(branches);
    }
}

/// What `n += 1` stores: `n + 1`.
fn compound(statement: &str) -> Option<String> {
    let at = statement.find("= ")?;
    let (target, op) = statement[..at].split_at_checked(at.checked_sub(1)?)?;
    let target = target.trim_end();
    let is_place = |c: char| c.is_alphanumeric() || "_.?[]\"".contains(c);
    if !matches!(op, "+" | "-" | "*" | "/" | "%") || !target.chars().all(is_place) {
        return None;
    }
    let value = statement[at + 2..].trim();
    let value = if value.contains(' ') {
        format!("({value})")
    } else {
        value.to_string()
    };
    Some(format!("{target} {op} {value}"))
}

impl<'a> Body<'_, 'a> {
    fn reader(&mut self) -> Reader<'_, 'a> {
        let frame = self.frames.last_mut().expect("code is in a function");
        Reader {
            c: self.c,
            locals: &mut frame.terms,
            cells: &self.flow.cells,
        }
    }

    /// Gives a new variable a name in the facts.
    pub(super) fn track(&mut self, var: VarId) {
        if !self.flow.on {
            return;
        }
        let variable = &self.vars[var];
        if let Some(cell) = variable.cell {
            let (name, ty) = (variable.name, variable.ty);
            self.track_cell(cell, name, ty, Change::Derived);
            if let Some(term) = self.flow.cells.get(&cell) {
                self.flow.vars.insert(var, *term);
            }
            return;
        }
        let (name, ty, local, frame) = (variable.name, variable.ty, variable.local, variable.frame);
        let stability = if variable.kind.is_mutable() {
            Stability::Variable
        } else {
            Stability::Fixed
        };
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        let term = self.c.terms.declare(name, kind, stability, refinement);
        self.flow.vars.insert(var, term);
        self.frames[frame].terms.insert(local, term);
    }

    /// A variable of an outer function is used in an inner one, where `local` has its value.
    pub(super) fn track_copy(&mut self, var: VarId, frame: usize, local: LocalId) {
        if let Some(term) = self.flow.vars.get(&var) {
            self.frames[frame].terms.insert(local, *term);
        }
    }

    /// Gives a cell of the component a name in the facts.
    pub(super) fn track_cell(&mut self, cell: CellId, name: Symbol, ty: TyId, change: Change) {
        if !self.flow.on || self.flow.cells.contains_key(&cell) {
            return;
        }
        let stability = match change {
            Change::Derived => Stability::Derived,
            Change::Property => Stability::Given,
            Change::Assigned => Stability::State,
        };
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        let term = self.c.terms.declare(name, kind, stability, refinement);
        self.flow.cells.insert(cell, term);
        if change == Change::Derived
            && let Some(comp) = self.comp()
            && let Some(states) = self.c.states_read_by(comp, cell)
        {
            self.c.terms.made_of(term, states);
        }
    }

    /// The same for the cell by which a component follows a cell of a service: it stands for what functions outside of components read.
    pub(super) fn track_service_cell(&mut self, own: CellId, read: Expr) {
        if self.flow.on && !self.flow.cells.contains_key(&own) {
            let term = self.reader().term(&read);
            self.flow.cells.insert(own, term);
        }
    }

    /// Views see a variable of the code around them as this cell. It gets another value when that code runs again, as a property does. A handler
    /// that waits meanwhile sees the new one, although that code may show other views for it: so nothing but the type holds then.
    pub(super) fn track_shown(&mut self, var: VarId, cell: CellId) {
        let Some(around) = self.flow.vars.get(&var).copied() else {
            return;
        };
        let shown = match self.flow.cells.get(&cell) {
            Some(shown) => *shown,
            None => {
                let (name, ty) = (self.vars[var].name, self.vars[var].ty);
                let kind = self.c.kind_of(ty);
                let refinement = self.c.refinement_of(ty);
                let given = Stability::Given;
                let shown = self.c.terms.declare(name, kind, given, refinement);
                self.flow.cells.insert(cell, shown);
                shown
            }
        };
        let function = self.vars[var].frame;
        let facts = &mut self.flow.facts;
        facts.same(&mut self.c.terms, shown, around, function);
    }

    /// What a value stands for in facts, for as long as its locals are there.
    pub(super) fn term_of(&mut self, value: &Expr) -> Option<Term> {
        self.flow.on.then(|| self.reader().term(value))
    }

    /// A variable has this value.
    pub(super) fn same_term(&mut self, var: VarId, term: Option<Term>) {
        if let (Some(place), Some(term)) = (self.flow.vars.get(&var), term) {
            self.flow.facts.set(&mut self.c.terms, *place, term);
        }
    }

    /// What a value stands for that was worked out just now. If it has changed something that it has read, too, nothing is known.
    fn value_term(&mut self, value: &Expr) -> Term {
        let changes = self.changes_of(value);
        self.term_after(value, &changes)
    }

    /// What a value stands for after these changes, which it makes itself. A list that is written out has as many items as before.
    fn term_after(&mut self, value: &Expr, changes: &Changes) -> Term {
        let term = self.reader().term(value);
        if !self.rests_on(term, changes) {
            return term;
        }
        match &value.kind {
            ExprKind::List(items) => {
                let items: Vec<Term> = items
                    .iter()
                    .map(|item| self.term_after(item, changes))
                    .collect();
                self.reader().items(&items, value.ty)
            }
            _ => self.reader().fresh(value.ty),
        }
    }

    /// After `let x = value`.
    pub(super) fn has_value(&mut self, var: VarId, value: &Expr) {
        if !self.flow.on {
            return;
        }
        let term = self.value_term(value);
        if let Some(place) = self.flow.vars.get(&var) {
            self.flow.facts.set(&mut self.c.terms, *place, term);
        }
    }

    /// From here on, a condition has this value.
    pub(super) fn assume(&mut self, condition: &Expr, holds: bool) {
        if !self.flow.on || has_errors(condition) {
            return;
        }
        // The names that patterns in it bind have values too.
        if holds {
            self.bind_in(condition);
        }
        self.assume_halves(condition, holds);
    }

    /// The halves of `a && b` are worked out one after the other, and `b` may change what `a` is about.
    fn assume_halves(&mut self, condition: &Expr, holds: bool) {
        match (&condition.kind, holds) {
            (ExprKind::And(a, b), true) | (ExprKind::Or(a, b), false) => {
                self.assume_halves(a, holds);
                let changes = self.changes_of(b);
                self.end_changed(&changes);
                self.assume_halves(b, holds);
            }
            (ExprKind::Unary(UnaryOp::Not, of), _) => self.assume_halves(of, !holds),
            _ => {
                let term = self.value_term(condition);
                if holds {
                    self.flow.facts.assume(&mut self.c.terms, term);
                } else {
                    self.flow.facts.assume_not(&mut self.c.terms, term);
                }
            }
        }
    }

    fn bind_in(&mut self, condition: &Expr) {
        match &condition.kind {
            ExprKind::And(a, b) => {
                self.bind_in(a);
                self.bind_in(b);
            }
            ExprKind::Is(value, pattern) => self.matched(value, pattern, false),
            _ => {}
        }
    }

    /// From here on, a value matches a pattern.
    pub(super) fn matched(&mut self, value: &Expr, pattern: &Pattern, assume: bool) {
        if !self.flow.on || has_errors(value) {
            return;
        }
        let mut bound = Vec::new();
        let mut reader = self.reader();
        let subject = Subject {
            expr: Some(value),
            term: reader.term(value),
            ty: value.ty,
        };
        let condition = reader.pattern(subject, pattern, &mut bound);
        let changes = self.changes_of(value);
        bound.retain(|(_, term)| !self.rests_on(*term, &changes));
        for (var, term) in bound {
            let name = match var {
                PatternVar::Local(local) => self.frame().terms.get(&local).copied(),
                PatternVar::Cell(cell) => self.flow.cells.get(&cell).copied(),
            };
            if let Some(name) = name {
                self.flow.facts.set(&mut self.c.terms, name, term);
            }
        }
        if assume && !self.rests_on(condition, &changes) {
            self.flow.facts.assume(&mut self.c.terms, condition);
        }
    }

    /// `value` was not matched by `pattern`.
    pub(super) fn not_matched(&mut self, value: &Expr, pattern: &Pattern) {
        if !self.flow.on || has_errors(value) {
            return;
        }
        let kind = ExprKind::Is(Box::new(value.clone()), Box::new(pattern.clone()));
        self.assume(&Expr::new(kind, TypeTable::BOOL, value.span), false);
    }

    /// In the body of a `for`.
    pub(super) fn going_through(&mut self, iter: &Iter, pattern: &Pattern) {
        if !self.flow.on {
            return;
        }
        let (var, low, high, how) = match (iter, pattern) {
            (
                Iter::Range {
                    start,
                    end,
                    exclusive,
                },
                Pattern::Bind(var),
            ) => {
                let (mut low, high) = (self.value_term(start), self.value_term(end));
                let changes = self.changes_of(end);
                if self.rests_on(low, &changes) {
                    low = self.reader().fresh(start.ty);
                }
                let how = if *exclusive { Compare::Lt } else { Compare::Le };
                (*var, low, high, how)
            }
            (Iter::Value(items), Pattern::Tuple(parts)) => {
                let (ExprKind::Call(func, _, args), [Pattern::Bind(var), _]) =
                    (&items.kind, &parts[..])
                else {
                    return;
                };
                let name = self.c.func_name(*func);
                if !self.c.is_std_func(*func) || !name.as_str().ends_with(".enumerated") {
                    return;
                }
                let [list] = &args[..] else {
                    return;
                };
                // Making the list can change what it was made of.
                let list = self.value_term(list);
                let count = self.c.terms.count(list);
                (*var, self.c.terms.int(0), count, Compare::Lt)
            }
            _ => return,
        };
        let name = match var {
            PatternVar::Local(local) => self.frame().terms.get(&local).copied(),
            PatternVar::Cell(cell) => self.flow.cells.get(&cell).copied(),
        };
        let Some(name) = name else {
            return;
        };
        let terms = &mut self.c.terms;
        let above = terms.compare(Compare::Ge, name, low);
        let below = terms.compare(how, name, high);
        self.flow.facts.assume(terms, above);
        self.flow.facts.assume(terms, below);
    }

    /// A place got a new value, or one that nothing is known about.
    pub(super) fn assigned(&mut self, place: &Place, value: Option<&Expr>) {
        if !self.flow.on {
            return;
        }
        let value = value.map(|v| self.value_term(v));
        let reader = self.reader();
        let root = match place.root {
            PlaceRoot::Local(local) => reader.locals.get(&local).copied(),
            PlaceRoot::Cell(cell) => reader.cells.get(&cell).copied(),
        };
        match (root, value) {
            (Some(root), Some(value)) if place.path.is_empty() => {
                self.flow.facts.set(&mut self.c.terms, root, value);
            }
            _ => {
                if let Some(same) = self.item_changes(place) {
                    self.flow.facts.assume_count(&mut self.c.terms, same);
                }
            }
        }
    }

    /// A place that isn't a whole variable gets a value that nothing is known about. If it is in an item of a list, that list keeps its count:
    /// gives what says so.
    fn item_changes(&mut self, place: &Place) -> Option<NewCount> {
        let part = self.part_at(place)?;
        let fields = place.path.iter();
        let fields = fields.take_while(|step| matches!(step, PlaceStep::Field(_)));
        let fields = fields.count();
        if matches!(place.path.get(fields), Some(PlaceStep::Index(_)))
            && let Some(list) = self.list_at(place.root, &place.path[..fields])
        {
            let (terms, grows) = (&mut self.c.terms, false);
            let facts = &mut self.flow.facts;
            return facts.resize(terms, list, &part, grows, |_, count| Some(count));
        }
        self.flow.facts.forget(&self.c.terms, &part);
        None
    }

    /// The list that some fields of a variable lead to, as the reading of it is written in facts.
    fn list_at(&mut self, root: PlaceRoot, fields: &[PlaceStep]) -> Option<Term> {
        let (mut term, mut ty) = match root {
            PlaceRoot::Local(local) => {
                let frame = self.frames.last()?;
                (*frame.terms.get(&local)?, frame.locals[local].ty)
            }
            PlaceRoot::Cell(cell) => {
                let comp = self.comp()?;
                (
                    self.flow.cell(cell)?,
                    self.c.program.comps[comp].cells[cell].ty,
                )
            }
        };
        for step in fields {
            let PlaceStep::Field(i) = step else {
                return None;
            };
            let (name, of) = self.c.field_at(ty, *i)?;
            let (kind, refinement) = (self.c.kind_of(of), self.c.refinement_of(of));
            term = self.c.terms.unknown(name, &[term], kind, refinement);
            ty = of;
        }
        matches!(self.c.kind(self.c.underlying(ty)), Ty::List(_)).then_some(term)
    }

    /// A mutating function was called on a place. Of a list, the count is known afterwards if it was before, for the functions of the library
    /// that add or take out as many items as their arguments say.
    pub(super) fn mutated(&mut self, place: &Place, func: FuncId, values: &[Expr]) {
        if !self.flow.on {
            return;
        }
        let name = self.c.func_name(func);
        let list = match self.c.is_std_func(func) {
            true => self.list_at(place.root, &place.path),
            false => None,
        };
        let (Some(list), Some(part)) = (list, self.part_at(place)) else {
            self.assigned(place, None);
            return;
        };
        let (more, added) = match (name.as_str(), values) {
            ("List.swap" | "List.set_part", _) => (0, None),
            ("List.push", [_]) | ("List.insert", [_, _]) => (1, None),
            ("List.remove", [_]) | ("List.pop", []) => (-1, None),
            ("List.append", [items]) | ("List.insert_all", [items, _]) => {
                let term = self.value_term(items);
                let last = values.last().expect("there is an argument");
                let changes = self.changes_of(last);
                let is_known = !self.rests_on(term, &changes);
                (0, is_known.then_some(term))
            }
            _ => {
                self.flow.facts.forget(&self.c.terms, &part);
                return;
            }
        };
        let is_added = matches!(name.as_str(), "List.append" | "List.insert_all");
        let is_empty_too = name.as_str() == "List.pop";
        let grow = |terms: &mut Terms, count: Term| match added {
            Some(items) => Some(terms.count_with(count, items)),
            None if is_added => None,
            None => {
                let count = terms.count_and(count, more);
                let none = terms.int(0);
                Some(if is_empty_too {
                    terms.max(count, none)
                } else {
                    count
                })
            }
        };
        let (terms, grows) = (&mut self.c.terms, more != 0 || is_added);
        let facts = &mut self.flow.facts;
        if let Some(same) = facts.resize(terms, list, &part, grows, grow) {
            facts.assume_count(terms, same);
        }
        if more == 1 {
            facts.has_an_item(terms, list);
        }
    }

    /// After `x.part = e`: the same as [`Self::assigned`], with the expression that reads the place.
    pub(super) fn assigned_part(&mut self, place: &Place, read: &Expr, value: &Expr) {
        if !self.flow.on {
            return;
        }
        if place.path.is_empty() || place.path.iter().any(|s| matches!(s, PlaceStep::Key(_))) {
            self.assigned(place, Some(value));
            return;
        }
        let target = self.reader().term(read);
        let changes = self.changes_of(value);
        if self.moves_itself(place) || self.rests_on(target, &changes) {
            // The positions were worked out before the value.
            self.assigned(place, None);
            return;
        }
        let value = self.value_term(value);
        let same = self.item_changes(place);
        self.flow.facts.set(&mut self.c.terms, target, value);
        if let Some(same) = same {
            self.flow.facts.assume_count(&mut self.c.terms, same);
        }
    }

    /// Every state may have changed.
    pub(super) fn states_changed(&mut self) {
        if self.flow.on {
            self.flow.facts.effect(&self.c.terms);
        }
    }

    /// The code of a handler or lambda begins, in a function that was just entered. It runs later, when states can have other values.
    /// Variables keep theirs.
    pub(super) fn begins_later(&mut self) {
        if self.flow.on {
            let function = self.frames.len() - 1;
            self.flow.facts.begin(&self.c.terms, function);
        }
    }

    /// Only what is known about names that never get another value stays.
    pub(super) fn only_fixed(&mut self) {
        if self.flow.on {
            self.flow.facts.fixed(&self.c.terms);
        }
    }

    /// Checks the code of `exit`, which runs once more when the view leaves. The conditions around the view may no longer hold then. Only the names
    /// that a view binds keep their values.
    pub(super) fn when_leaving<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let Some(comp) = self.comp().filter(|_| self.flow.on) else {
            return f(self);
        };
        let cells = &self.c.program.comps[comp].cells;
        let bound = self.flow.cells.iter();
        let bound = bound
            .filter(|(cell, _)| matches!(cells[**cell].kind, CellKind::Bound | CellKind::Item));
        let bound: Vec<Term> = bound.map(|(_, term)| *term).collect();
        let before = self.flow.fork();
        let reported = self.c.diagnostics.len();
        self.flow.facts.later(&self.c.terms, &bound);
        let result = f(self);
        self.flow.back(before);
        for diagnostic in &mut self.c.diagnostics[reported..] {
            if diagnostic.code == "refine.unproved" {
                diagnostic.notes.push(
                    "the code of `exit` runs once more when the view leaves, and then the conditions around the view may no longer hold: ask for them in this code, as in `if … { … } else { … }`"
                        .into(),
                );
            }
        }
        result
    }

    /// What the start of a loop, or the end of a block with a `defer`, says about variables that code there assigns.
    pub(super) fn forget_assigned(&mut self, assigned: &Assigned) {
        if !self.flow.on {
            return;
        }
        let mut others = assigned.is_self;
        if assigned.is_self {
            self.forget_named(self.self_var, &[]);
        }
        for (name, fields) in &assigned.places {
            let found = name.and_then(|name| self.names.iter().rev().find(|(n, _)| *n == name));
            match (name, found) {
                (_, Some((_, LocalName::Var(var)))) => self.forget_named(Some(*var), fields),
                (_, Some(_)) => {}
                (None, None) => {
                    others = true;
                    self.forget_named(self.self_var, fields);
                }
                // A field of `self`, or a state.
                (Some(name), None) if self.is_own_name(*name) => {
                    others |= !self.forget_state(*name, fields);
                    let fields: Vec<Symbol> = [*name].into_iter().chain(fields.clone()).collect();
                    self.forget_named(self.self_var, &fields);
                }
                // The code there declares it itself.
                (Some(_), None) => {}
            }
        }
        if self.inside.is_some() && (others || assigned.waits || self.calls_may_change(assigned)) {
            self.flow.facts.effect(&self.c.terms);
        }
    }

    /// Whether something with a name belongs to the component or the value that the code is in.
    fn is_own_name(&self, name: Symbol) -> bool {
        let is_field = |var: VarId| match self.c.kind(self.vars[var].ty) {
            Ty::Struct(id, _) => {
                let mut fields = self.c.program.structs[*id].fields.iter();
                fields.any(|field| field.name == name)
            }
            // A new value for all of it has no name.
            _ => false,
        };
        self.self_var.is_some_and(is_field)
            || self.comp().is_some_and(|comp| {
                let of = &self.c.comps[comp];
                let mut consumed = of.consumed.iter();
                of.members.contains_key(&name) || consumed.any(|it| it.name.name == name)
            })
    }

    /// Ends the facts about a state, or a field of it, as the text of the program names it. False if there is no such state.
    fn forget_state(&mut self, name: Symbol, fields: &[Symbol]) -> bool {
        let Some(comp) = self.comp() else {
            return false;
        };
        let Some(InstanceKind::Cell(cell, _)) = (self.instance_name(name)).map(|it| it.kind) else {
            return false;
        };
        // Nothing is known about one that nobody has asked for.
        if let Some(term) = self.flow.cell(cell) {
            let ty = self.c.program.comps[comp].cells[cell].ty;
            match self.part_named(term, ty, fields) {
                Some(part) => self.flow.facts.forget(&self.c.terms, &part),
                None => return false,
            }
        }
        true
    }

    /// Ends the facts about a field of a variable, as the text of the program names it.
    fn forget_named(&mut self, var: Option<VarId>, fields: &[Symbol]) {
        let Some((var, term)) = var.and_then(|var| Some((var, *self.flow.vars.get(&var)?))) else {
            return;
        };
        let ty = self.vars[var].ty;
        if let Some(part) = self.part_named(term, ty, fields) {
            self.flow.facts.forget(&self.c.terms, &part);
        }
    }

    fn calls_may_change(&mut self, assigned: &Assigned) -> bool {
        if self.inside.is_none() {
            return false;
        }
        // What is before a dot stands among these names, too.
        assigned.calls.iter().any(|name| {
            if let Some((_, found)) = self.names.iter().rev().find(|(n, _)| n == name) {
                let LocalName::Var(var) = *found else {
                    return true;
                };
                let ty = self.vars[var].ty;
                return match self.c.kind(ty) {
                    Ty::Func { is_async, ret, .. } => *is_async || *ret == TypeTable::VOID,
                    _ => self.c.holds_function(ty),
                };
            }
            match self.instance_name(*name).map(|it| it.kind) {
                Some(InstanceKind::Func(func)) => {
                    self.c.look_whether_reads(func);
                    return self.c.call_changes(func);
                }
                Some(InstanceKind::Cell(cell, _)) => {
                    let Some(comp) = self.comp() else {
                        return true;
                    };
                    let ty = self.c.program.comps[comp].cells[cell].ty;
                    return self.c.holds_function(ty);
                }
                Some(InstanceKind::Event(..)) => return true,
                None if self.is_own_name(*name) => return true,
                None => {}
            }
            match self.c.lookup(self.env.module, *name).map(|e| e.def) {
                Some(crate::decl::Def::Func(func)) => self.c.may_change_state(func),
                _ => false,
            }
        })
    }

    // Proofs

    /// Reports a value whose fit into a refinement type can't be shown.
    pub(super) fn prove(&mut self, id: RefinedId, value: &Expr, span: Span) {
        if has_errors(value) {
            return;
        }
        let Some(refinement) = self.c.refinement(id) else {
            return;
        };
        let term = self.value_term(value);
        let Err(misfit) = fits(&mut self.c.terms, &self.flow.facts, term, refinement) else {
            if self.flow.on && !self.flow.facts.is_empty() {
                self.flow.proved.push(Proved {
                    id,
                    value: value.clone(),
                    span,
                    term,
                    facts: self.flow.facts.clone(),
                });
            }
            return;
        };
        let mut diagnostic = self.unproved(id, &misfit, value, span);
        let facts = &self.flow.facts;
        if misfit.verdict == Verdict::Sometimes
            && let Some(about) = facts.changed_by_loops(&mut self.c.terms, term, refinement)
        {
            diagnostic = diagnostic.note(only_in_first_round(&about));
        } else if misfit.verdict == Verdict::Sometimes
            && facts.fits_before(&mut self.c.terms, term, refinement)
        {
            // That says to ask in an `if`, and there is one already.
            if misfit.can_fit {
                diagnostic.notes.pop();
            }
            diagnostic = diagnostic.note(
                "a condition around this code shows it, but the code runs later, when that may no longer be so: ask once more in it, as in `if … { … }`",
            );
        }
        if is_constant(value) {
            let mut conditions = Vec::new();
            let mut at = Some(id);
            while let Some(id) = at {
                let refined = &self.c.program.refined[id];
                conditions.push(refined.condition);
                at = match self.c.kind(refined.base) {
                    Ty::Refined(base) => Some(*base),
                    _ => None,
                };
            }
            self.c.pending_proofs.push(PendingProof {
                conditions,
                value: value.clone(),
                otherwise: diagnostic,
                wrong: self.not_one(id, value),
            });
        } else {
            self.report(diagnostic);
        }
    }

    /// What to say about a constant for which the condition is false.
    fn not_one(&self, id: RefinedId, value: &Expr) -> String {
        let name = self.c.program.refined[id].name;
        let condition = self.c.condition_text(id);
        let text = self.c.text(value.span);
        let text = if text.contains('\n') {
            "this"
        } else {
            &format!("`{text}`")
        };
        format!("{text} isn't a `{name}`, which is only for `{condition}`")
    }

    /// Ends what the body of a loop changes, before it begins. What it gives goes to `end_loop` behind the loop.
    pub(super) fn begin_loop(&mut self, assigned: &Assigned) -> Around {
        let before = self.flow.fork();
        self.forget_assigned(assigned);
        self.flow.facts.begin_loop(before)
    }

    pub(super) fn end_loop(&mut self, around: Option<Around>) {
        if let Some(around) = around {
            self.flow.facts.end_loop(around);
        }
    }

    pub(super) fn unproved(
        &self,
        id: RefinedId,
        misfit: &Misfit,
        value: &Expr,
        span: Span,
    ) -> Diagnostic {
        let refined = &self.c.program.refined[id];
        let name = refined.name;
        let condition = self.c.condition_text(id);
        // `n += 1` stores `n + 1`.
        let written = self.c.text(span);
        let text = match &value.kind {
            // The span is that of its last word.
            ExprKind::Token(token) if !written.contains('.') => {
                let name = self.c.program.tokens[*token].name.as_str();
                // `kit/space.lg` is written without its package.
                name.rsplit('/').next().unwrap_or(name).to_string()
            }
            _ => compound(written).unwrap_or_else(|| written.to_string()),
        };
        let unit = self.unit_of(value.ty);
        let is_same = matches!(
            misfit.known,
            Some(range) if range.low.is_some() && range.low == range.high
        );
        let known = misfit
            .known
            .map(|range| self.without_type_limits(range, value.ty));
        let known = known.filter(|range| range.low.is_some() || range.high.is_some());
        let message = match (&known, misfit.verdict) {
            (Some(known), Verdict::Never) if is_same => {
                let sign = if misfit.is_minus_zero { "-" } else { "" };
                format!("{sign}{known}{unit} isn't a `{name}`, which is only for `{condition}`")
            }
            (Some(known), Verdict::Never) => {
                format!(
                    "this is never a `{name}`: it is {known}{unit}, and `{name}` is only for `{condition}`"
                )
            }
            (None, Verdict::Never) => {
                format!("this is never a `{name}`, which is only for `{condition}`")
            }
            (Some(known), _) => {
                // Only the end that is wrong, because the other one would lead elsewhere.
                let outside = misfit.allowed.and_then(|a| known.outside(&a, unit));
                let outside = outside.unwrap_or_else(|| format!("{known}{unit}"));
                format!("this can be {outside}, and `{name}` is only for `{condition}`")
            }
            _ => format!(
                "nothing here shows that this is a `{name}`, which is only for `{condition}`"
            ),
        };
        let mut diagnostic = Diagnostic::error("refine.unproved", span, message);
        let is_possible = |(term, _): &(Term, Number)| !self.c.terms.is_result(*term);
        if let (Some(wrong), Verdict::Sometimes) = (misfit.value, misfit.verdict)
            && misfit.example.iter().all(is_possible)
        {
            let when: Vec<String> = misfit
                .example
                .iter()
                .map(|(term, number)| format!("`{}` is {number}", self.c.terms.show(*term)))
                .filter(|w| !w.contains('…'))
                .collect();
            let note = if when.is_empty() || matches!(value.kind, ExprKind::Local(_)) {
                format!("for example, {wrong}{unit} doesn't fit")
            } else {
                format!(
                    "for example, it is {wrong}{unit} when {}",
                    when.join(" and ")
                )
            };
            diagnostic = diagnostic.note(note);
        } else if misfit.verdict == Verdict::Sometimes && matches!(value.kind, ExprKind::Binary(..))
        {
            let what = match self.c.kind(self.c.underlying(value.ty)) {
                Ty::Int(_) => Some("a product or quotient of two variables"),
                Ty::Float | Ty::Float32 | Ty::Dim(_) => Some("a computation with fractions"),
                _ => None,
            };
            if let Some(what) = what {
                diagnostic = diagnostic.note(format!(
                    "what {what} can give isn't worked out while compiling"
                ));
            }
        }
        if misfit.can_fit {
            let text = if text.contains('\n') { "…" } else { &text };
            let is_name = text.chars().all(|c| c.is_alphanumeric() || c == '_');
            diagnostic = diagnostic.note(match self.c.program.refined[id].count {
                // `int[2]` isn't a name that a member can stand behind.
                Some(count) if is_name => {
                    format!("an `if` with the condition shows it: `if {text}.count == {count} {{ … }}`")
                }
                Some(count) => format!(
                    "an `if` with the condition shows it: `let list = {text}`, and then `if list.count == {count} {{ … }}`"
                ),
                None => format!(
                    "an `if` with the condition shows it, and `{name}.from({text})` gives a `{name}?`, which is `none` for other values"
                ),
            });
        }
        diagnostic
    }

    /// A range without ends that only come from the type of the number: that `n + 1` is at least -2147483647 says nothing.
    fn without_type_limits(&self, mut range: Range, ty: TyId) -> Range {
        /// How far arithmetic with the numbers of a program moves the ends.
        const NEAR: i128 = 1 << 16;
        let Ty::Int(int) = *self.c.kind(self.c.underlying(ty)) else {
            return range;
        };
        let (least, greatest) = int.range();
        // In small types and at zero, the ends mean something.
        if greatest - least <= 4 * NEAR {
            return range;
        }
        if matches!(range.low, Some(Number::Whole(n)) if n != 0 && n < least + NEAR) {
            range.low = None;
        }
        if matches!(range.high, Some(Number::Whole(n)) if n > greatest - NEAR) {
            range.high = None;
        }
        range
    }

    /// The unit that numbers of a type are written with.
    fn unit_of(&self, ty: TyId) -> &'static str {
        match self.c.underlying(ty) {
            TypeTable::RATIO => "x",
            ty if matches!(self.c.kind(ty), Ty::Dim(_)) && ty != TypeTable::BYTES => {
                unit_word(ty).trim_start_matches('1')
            }
            TypeTable::BYTES => " bytes",
            _ => "",
        }
    }

    /// The least and greatest value of a refinement type, if everything between them is one. Otherwise why there are none.
    pub(super) fn limits(
        &mut self,
        id: RefinedId,
    ) -> Result<(Option<Const>, Option<Const>), &'static str> {
        const NO_RANGE: &str = "its condition isn't a range";
        let refinement = self.c.refinement(id).ok_or(NO_RANGE)?;
        let base = self.c.program.refined[id].base;
        let kind = self.c.kind_of(base);
        if !kind.is_number() {
            return Err(NO_RANGE);
        }
        let terms = &mut self.c.terms;
        let value = terms.fresh(kind, None);
        let Err(misfit) = fits(terms, &Facts::new(), value, refinement) else {
            return Ok((None, None));
        };
        let range = misfit.allowed.ok_or(NO_RANGE)?;
        if range.above_low && range.low.is_some() || range.below_high && range.high.is_some() {
            return Err(NO_RANGE);
        }
        let range = range
            .with_values(kind)
            .ok_or("no value fits its condition")?;
        let mut facts = Facts::new();
        for (how, limit) in [(Compare::Ge, range.low), (Compare::Le, range.high)] {
            if let Some(limit) = limit {
                let limit = match limit {
                    Number::Whole(n) => terms.whole(n, kind),
                    Number::Float(f) => {
                        let f = terms.float(f);
                        terms.convert(f, kind)
                    }
                };
                let condition = terms.compare(how, value, limit);
                facts.assume(terms, condition);
            }
        }
        if fits(terms, &facts, value, refinement).is_err() {
            return Err(NO_RANGE);
        }
        let constant = |limit: Option<Number>| {
            limit.map(|limit| match limit {
                Number::Whole(n) if kind == Kind::Char => Const::Char(
                    u32::try_from(n)
                        .ok()
                        .and_then(char::from_u32)
                        .unwrap_or('\0'),
                ),
                Number::Whole(n) => Const::Int(n),
                Number::Float(f) => Const::Float(f),
            })
        };
        Ok((constant(range.low), constant(range.high)))
    }
}

pub(super) fn is_never(e: &Expr) -> bool {
    e.ty == TypeTable::NEVER || matches!(e.kind, ExprKind::Convert(Conversion::FromNever, _))
}

/// Whether something in an expression was reported.
pub(crate) fn has_errors(e: &Expr) -> bool {
    let mut found = false;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        found |= matches!(e.kind, ExprKind::Error);
    });
    found
}

/// Whether an expression only has constants, pure operations on them, and names for parts of it.
pub(super) fn is_constant(e: &Expr) -> bool {
    let mut own = Vec::new();
    let mut used = Vec::new();
    let mut constant = true;
    mosaic_ir::visit::each_expr(e, &mut |e| match &e.kind {
        ExprKind::Local(local) => used.push(*local),
        ExprKind::Block(stmts, _) => {
            for stmt in stmts {
                match &stmt.kind {
                    StmtKind::Let(local, _) => own.push(*local),
                    _ => constant = false,
                }
            }
        }
        ExprKind::Cell(_)
        | ExprKind::Token(_)
        | ExprKind::ServiceCell(..)
        | ExprKind::CallService(..)
        | ExprKind::CallMut(..)
        | ExprKind::Emit(..)
        | ExprKind::Reload(_)
        | ExprKind::Await(_)
        | ExprKind::Spawn(_)
        | ExprKind::Try { .. }
        | ExprKind::Match(..)
        | ExprKind::Closure(..)
        | ExprKind::Background(..)
        | ExprKind::Error => constant = false,
        _ => {}
    });
    constant && used.iter().all(|l| own.contains(l))
}

/// Why something that was known in front of a loop isn't known in it.
pub(super) fn only_in_first_round(about: &str) -> String {
    format!(
        "the loop can change {about}, so what was known before the loop holds only in its first round"
    )
}
