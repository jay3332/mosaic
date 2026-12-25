//! Statements, loops, and places that are changed.

use std::rc::Rc;

use super::changed::Changed;
use super::eval::{Loop, Outcome, Walker, Ways};
use super::facts::{Delta, INF, Lin, Mark};
use super::join::Head;
use super::value::{Loose, MOST_ITEMS, Shape, Val};
use super::whole::Slot;
use crate::{
    BinaryOp, Expr, Iter, Pattern, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId,
    types_util::underlying,
};

/// Loops inside of so many others are gone through once, with nothing known about what they change. Each level takes three
/// rounds, so more of them would take too long.
const MOST_NESTED: usize = 3;

/// A loop for which so many rounds weren't enough gets a last one, like those. Three are the rule.
const MOST_ROUNDS: u32 = 10;

/// How a round of a loop starts and what it gives to the body.
enum Rounds<'p> {
    While(&'p Expr),
    /// Counts from a number up to and without another.
    Count {
        end: Lin,
        is_inclusive: bool,
        pattern: &'p Pattern,
        ty: TyId,
    },
    /// Goes through items.
    Items {
        count: Lin,
        item: Rc<Loose>,
        pattern: &'p Pattern,
        /// `None` for characters, and for entries of maps, about which nothing is known.
        ty: Option<TyId>,
    },
}

impl<'p> Walker<'p> {
    /// Runs a statement.
    pub fn step(&mut self, s: &'p Stmt) {
        if !self.state.is_reached {
            self.skip_step(s);
            return;
        }
        match &s.kind {
            StmtKind::Let(id, value) => {
                let value = self.eval(value);
                let var = self.var(*id);
                self.state.set(var, value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let known = self.eval(value);
                if !self.state.is_reached {
                    if let Some(e) = or_else {
                        self.skip(e);
                    }
                    return;
                }
                let (yes, no) = self.test(&known, value.ty, pattern);
                if let Some(or_else) = or_else {
                    match no {
                        Some((delta, _)) => {
                            let mark = self.state.mark();
                            self.state.apply(&delta);
                            self.eval(or_else);
                            self.state.undo(mark);
                            self.state.is_reached = true;
                        }
                        None => self.skip(or_else),
                    }
                }
                match yes {
                    Some((delta, known)) => {
                        self.state.apply(&delta);
                        self.narrow(value, &known);
                    }
                    None => self.state.is_reached = false,
                }
            }
            StmtKind::Assign(place, value) => {
                let at = self.positions(place);
                let value = self.eval(value);
                if self.state.is_reached {
                    self.follow(place, &at);
                    self.write(place, &at, value);
                }
            }
            StmtKind::AssignOp(op, place, value) => self.assign_op(s, *op, place, value),
            StmtKind::Expr(e) | StmtKind::Expect(e) => {
                self.eval(e);
            }
            StmtKind::Return(value) => {
                let ways = match value {
                    Some(value)
                        if matches!(
                            self.types.shape(value.ty),
                            Shape::Bool | Shape::Optional(_) | Shape::Enum(_)
                        ) =>
                    {
                        let ways = self.ways(value);
                        self.note_ways(value, &ways);
                        ways
                    }
                    Some(value) => {
                        let value = self.eval(value);
                        Ways::one(value)
                    }
                    None => Ways::one(Val::Any),
                };
                if self.state.is_reached {
                    self.leave(ways);
                }
            }
            StmtKind::Break | StmtKind::Continue => {
                let Some(top) = self.frame().loops.last() else {
                    return;
                };
                let (start, defers) = (top.start, top.defers);
                self.run_defers(defers);
                if self.state.is_reached {
                    let delta = self.state.since(start);
                    if let Some(top) = self.frame().loops.last_mut() {
                        if matches!(s.kind, StmtKind::Break) {
                            top.breaks.push((delta, Val::Any));
                        } else {
                            top.continues.push((delta, Val::Any));
                        }
                    }
                }
                self.state.is_reached = false;
            }
            StmtKind::While(cond, body) => self.rounds(None, &Rounds::While(cond), body),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => self.for_loop(pattern, iter, body),
            StmtKind::Defer(e) => self.frame().defers.push(e),
        }
    }

    /// Leaves the function with a value.
    pub fn leave(&mut self, ways: Ways) {
        let mark = self.state.mark();
        let (start, end) = (self.frame().start, self.frame().end);
        let mut out = Vec::new();
        for (delta, value) in ways.list {
            self.state.apply(&delta);
            self.run_defers(0);
            if self.state.is_reached {
                let mut delta = self.state.since(start);
                delta.vars.retain(|(var, _)| *var < end);
                out.push((delta, value));
            }
            self.state.undo(mark);
            self.state.is_reached = true;
        }
        self.frame().returns.append(&mut out);
        self.state.is_reached = false;
    }

    /// Runs what the open blocks run at their end, down to a number of them.
    pub fn run_defers(&mut self, down_to: usize) {
        let all = self.frame().defers.clone();
        for at in (down_to..all.len()).rev() {
            self.frame().defers.truncate(at);
            self.eval(all[at]);
        }
        self.frame().defers = all;
    }

    /// Other turns may have run, and the task may have been cancelled here.
    pub fn waited(&mut self) {
        self.forget_cells();
        if !self.frame().defers.is_empty() && self.state.is_reached {
            let mark = self.state.mark();
            self.run_defers(0);
            self.state.undo(mark);
            self.state.is_reached = true;
        }
    }

    /// Says that nothing in a statement is evaluated here.
    fn skip_step(&mut self, s: &'p Stmt) {
        if !self.is_recording {
            return;
        }
        let place = |walker: &mut Self, place: &'p Place| {
            for step in &place.path {
                if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                    walker.skip(e);
                }
            }
        };
        match &s.kind {
            StmtKind::Let(_, e)
            | StmtKind::Expr(e)
            | StmtKind::Expect(e)
            | StmtKind::Defer(e)
            | StmtKind::Return(Some(e)) => self.skip(e),
            StmtKind::LetPattern(_, e, or_else) => {
                self.skip(e);
                or_else.iter().for_each(|e| self.skip(e));
            }
            StmtKind::Assign(p, e) | StmtKind::AssignOp(_, p, e) => {
                place(self, p);
                self.skip(e);
            }
            StmtKind::While(cond, body) => {
                self.skip(cond);
                self.skip(body);
            }
            StmtKind::For { iter, body, .. } => {
                match iter {
                    Iter::Value(e) => self.skip(e),
                    Iter::Range { start, end, .. } => {
                        self.skip(start);
                        self.skip(end);
                    }
                }
                self.skip(body);
            }
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => {}
        }
    }

    // Places

    /// Evaluates the positions in a path.
    pub fn positions(&mut self, place: &'p Place) -> Vec<Option<Lin>> {
        let steps = place.path.iter().map(|step| match step {
            PlaceStep::Index(e) => {
                let value = self.eval(e);
                Some(self.number(&value, e.ty))
            }
            PlaceStep::Key(e) => {
                self.eval(e);
                None
            }
            PlaceStep::Field(_) => None,
        });
        steps.collect()
    }

    fn root(&mut self, place: &Place) -> (Val, TyId, u32) {
        match place.root {
            PlaceRoot::Local(id) => {
                let ty = self.frame().locals[id].ty;
                let var = self.var(id);
                let mut value = self.state.vars[var as usize].clone();
                if value == Val::Any {
                    value = self.unknown(ty);
                    self.state.set(var, value.clone());
                }
                (value, ty, var)
            }
            PlaceRoot::Cell(id) => {
                let Some(comp) = self.comp else {
                    return (Val::Any, place.ty, 0);
                };
                let value = self.read_cell(id);
                let ty = self.program().comps[comp].cells[id].ty;
                (value, ty, id.0)
            }
        }
    }

    /// Goes to a place, where positions out of range stop the program, and gives what is there.
    pub fn follow(&mut self, place: &'p Place, at: &[Option<Lin>]) -> Val {
        let (mut value, mut ty, var) = self.root(place);
        // Fields of a variable, up to the first position.
        let mut fields = 0;
        for (step, x) in place.path.iter().zip(at) {
            match step {
                PlaceStep::Field(index) => {
                    let part_ty = self.types.part_type(ty, *index).unwrap_or(place.ty);
                    let part = match &value {
                        Val::Parts(parts) => parts.get(*index as usize).cloned(),
                        _ => None,
                    };
                    value = part.filter(|part| *part != Val::Any).unwrap_or_else(|| {
                        let new = self.field(ty, *index);
                        if new != Val::Any {
                            self.remember(var, place, fields, new.clone());
                        }
                        new
                    });
                    ty = part_ty;
                    // After a position there are no more fields of the variable itself.
                    fields = fields.saturating_add(1);
                }
                PlaceStep::Index(e) => {
                    let (count, item) = self.count_of(&value);
                    let x = x.unwrap_or(Lin::constant(0));
                    let is_safe = self.is_inside(x, count);
                    if self.is_recording {
                        self.record.index(e, is_safe);
                    }
                    self.state.assume_within(x, 0, INF);
                    self.state.assume_le(x, count, -1);
                    ty = self.item_type(ty).unwrap_or(place.ty);
                    value = self.firm(&item, ty);
                    fields = usize::MAX;
                }
                PlaceStep::Key(_) => {
                    let types = self.program().types.get(underlying(self.program(), ty));
                    ty = if let Ty::Map(_, value) = types {
                        *value
                    } else {
                        place.ty
                    };
                    value = self.unknown(ty);
                    fields = usize::MAX;
                }
            }
        }
        if place
            .path
            .last()
            .is_some_and(|s| matches!(s, PlaceStep::Key(_)))
        {
            return self.unknown(place.ty);
        }
        value
    }

    /// Keeps what was made up for a field of a variable, so that the next time gives the same.
    fn remember(&mut self, var: u32, place: &Place, fields: usize, new: Val) {
        if fields == usize::MAX {
            return;
        }
        let (whole, ty) = match place.root {
            PlaceRoot::Local(id) => (
                self.state.vars[var as usize].clone(),
                self.frame().locals[id].ty,
            ),
            PlaceRoot::Cell(id) => {
                let Some(comp) = self.comp else { return };
                (
                    self.state.vars[var as usize].clone(),
                    self.program().comps[comp].cells[id].ty,
                )
            }
        };
        let steps: Vec<u32> = place.path[..=fields]
            .iter()
            .filter_map(|s| match s {
                PlaceStep::Field(i) => Some(*i),
                _ => None,
            })
            .collect();
        let whole = self.with_part(&whole, ty, &steps, new);
        self.state.set(var, whole);
    }

    fn with_part(&self, whole: &Val, ty: TyId, steps: &[u32], new: Val) -> Val {
        let [index, rest @ ..] = steps else {
            return new;
        };
        let mut parts = match whole {
            Val::Parts(parts) => parts.to_vec(),
            _ => vec![Val::Any; self.types.part_types(ty).len()],
        };
        let part_ty = self.types.part_type(ty, *index).unwrap_or(ty);
        if let Some(part) = parts.get_mut(*index as usize) {
            *part = self.with_part(part, part_ty, rest, new);
        }
        Val::Parts(parts.into())
    }

    fn is_inside(&self, x: Lin, count: Lin) -> bool {
        self.state.lo(x) >= 0 && self.state.gap(x, count) < 0
    }

    pub fn item_type(&self, ty: TyId) -> Option<TyId> {
        match self.types.shape(ty) {
            Shape::Items(item) => item,
            _ => None,
        }
    }

    /// Writes a place whose positions have been checked.
    pub fn write(&mut self, place: &'p Place, at: &[Option<Lin>], new: Val) {
        let (value, ty, var) = self.root(place);
        let value = self.stored(value, ty, &place.path, at, new);
        if let (PlaceRoot::Cell(id), Some(comp)) = (place.root, self.comp) {
            self.write_slot(Slot::Cell(comp, id), &value);
            self.changed_cell(id);
        }
        self.state.set(var, value);
    }

    /// A value with something new at the end of a path.
    fn stored(
        &mut self,
        value: Val,
        ty: TyId,
        path: &'p [PlaceStep],
        at: &[Option<Lin>],
        new: Val,
    ) -> Val {
        let [step, rest @ ..] = path else {
            return new;
        };
        match step {
            PlaceStep::Field(index) => {
                let mut parts = match value {
                    Val::Parts(parts) => parts.to_vec(),
                    _ => vec![Val::Any; self.types.part_types(ty).len()],
                };
                let part_ty = self.types.part_type(ty, *index).unwrap_or(ty);
                let part = parts.get(*index as usize).cloned().unwrap_or(Val::Any);
                let part = if part == Val::Any && !rest.is_empty() {
                    self.field(ty, *index)
                } else {
                    part
                };
                let part = self.stored(part, part_ty, rest, &at[1..], new);
                if let Shape::Struct(id) = self.types.shape(ty) {
                    self.write_slot(Slot::Field(id, *index), &part);
                }
                if let Some(old) = parts.get_mut(*index as usize) {
                    *old = part;
                }
                Val::Parts(parts.into())
            }
            PlaceStep::Index(_) => {
                let (count, item) = self.count_of(&value);
                let item_ty = self.item_type(ty).unwrap_or(ty);
                let one = if rest.is_empty() {
                    new
                } else {
                    let one = self.firm(&item, item_ty);
                    self.stored(one, item_ty, rest, &at[1..], new)
                };
                let one = self.state.loosen(&one);
                Val::Items {
                    count,
                    item: Rc::new(item.or(&one)),
                }
            }
            PlaceStep::Key(_) => {
                let (count, _) = self.count_of(&value);
                if !rest.is_empty() {
                    let types = self.program().types.get(underlying(self.program(), ty));
                    let one_ty = if let Ty::Map(_, value) = types {
                        *value
                    } else {
                        ty
                    };
                    let one = self.unknown(one_ty);
                    self.stored(one, one_ty, rest, &at[1..], new);
                }
                let more = self.state.fresh(1, MOST_ITEMS);
                self.state.assume_le(count, more, 0);
                self.state.assume_le(more, count, 1);
                self.items(more)
            }
        }
    }

    fn assign_op(&mut self, s: &'p Stmt, op: BinaryOp, place: &'p Place, value: &'p Expr) {
        let at = self.positions(place);
        if !self.state.is_reached {
            self.skip(value);
            return;
        }
        let old = self.follow(place, &at);
        let more = self.eval(value);
        if !self.state.is_reached {
            return;
        }
        let limit = self.types.int(place.ty);
        let new = if let (Some(limit), Some(_)) = (limit, self.types.int(value.ty)) {
            let (x, y) = (self.number(&old, place.ty), self.number(&more, value.ty));
            let (new, is_safe) = self.operate(op, x, y, place.ty);
            if self.is_recording && self.state.is_reached {
                let range = (self.state.lo(new), self.state.hi(new));
                self.record.update(s, is_safe, range, limit);
            }
            Val::Num(new)
        } else {
            if self.is_recording {
                self.record.update(s, limit.is_none(), (0, 0), (0, 0));
            }
            self.unknown(place.ty)
        };
        if self.state.is_reached {
            // The value may have changed what the place is in.
            if at.iter().any(Option::is_some) {
                self.follow(place, &at);
            }
            self.write(place, &at, new);
        }
    }

    // Loops

    fn for_loop(&mut self, pattern: &'p Pattern, iter: &'p Iter, body: &'p Expr) {
        let (start, rounds) = match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let (from, to) = (self.eval(start), self.eval(end));
                let from = self.number(&from, start.ty);
                let end_at = self.number(&to, end.ty);
                (
                    from,
                    Rounds::Count {
                        end: end_at,
                        is_inclusive: !exclusive,
                        pattern,
                        ty: start.ty,
                    },
                )
            }
            Iter::Value(value) => {
                let items = self.eval(value);
                let (count, item) = self.count_of(&items);
                let types = self
                    .program()
                    .types
                    .get(underlying(self.program(), value.ty));
                let ty = match types {
                    Ty::List(item) | Ty::Set(item) => Some(*item),
                    _ => None,
                };
                (
                    Lin::constant(0),
                    Rounds::Items {
                        count,
                        item,
                        pattern,
                        ty,
                    },
                )
            }
        };
        if self.state.is_reached {
            self.rounds(Some(start), &rounds, body);
        } else {
            self.skip(body);
        }
    }

    /// Goes through a loop until it is known what holds in every round, then once more for the record.
    fn rounds(&mut self, start: Option<Lin>, rounds: &Rounds<'p>, body: &'p Expr) {
        // What counts the rounds is a variable that the program doesn't see.
        let counter = self.state.vars.len() as u32;
        if let Some(start) = start {
            self.state.vars.push(Val::Num(start));
        }
        let limit = self.state.vars.len() as u32;
        let entry = self.state.mark();
        let returns = self.frame().returns.len();
        let is_recording = self.is_recording;
        let nested: usize = self.frames.iter().map(|f| f.loops.len()).sum();
        let cond = match rounds {
            Rounds::While(cond) => Some(*cond),
            _ => None,
        };
        let changed = self.changed_by(cond.into_iter().chain([body]));
        let mut head: Option<Head> = None;
        let mut is_last = nested >= MOST_NESTED || changed.is_nothing();
        if is_last {
            self.any_round(&changed, start, counter);
        }
        let mut round = 0;
        let mut exits = loop {
            round += 1;
            self.is_recording = is_recording && (is_last || round == 1);
            if let Some(head) = &head {
                self.state.start_round(head);
            }
            let defers = self.frame().defers.len();
            self.frame().loops.push(Loop {
                start: entry,
                breaks: Vec::new(),
                continues: Vec::new(),
                defers,
            });
            self.one_round(rounds, start.map(|_| counter), entry, body);
            let mut done = self.frame().loops.pop().expect("it was put there above");
            done.continues.extend(self.end_way(entry, Val::Any));
            if is_last {
                break done.breaks;
            }
            let ways = Ways {
                list: done.continues,
                parted: entry.symbols,
            };
            let Some((mut end, _)) = self.combine(ways) else {
                // It never comes around.
                if round == 1 {
                    break done.breaks;
                }
                is_last = true;
                continue;
            };
            if start.is_some() {
                self.count_on(&mut end, entry, counter);
            }
            end.vars.retain(|(var, _)| *var < limit);
            if round == 1 && end.vars.is_empty() {
                // Nothing is different in the next round.
                break done.breaks;
            }
            let nothing = (&Delta::default(), &Val::Any);
            let joined = self
                .state
                .join(entry.symbols, nothing, (&end, &Val::Any), head.as_ref());
            let (next, is_stable) = self.state.widen(head.as_ref(), &joined, round);
            if is_stable && !is_recording && head.as_ref() == Some(&next) {
                // This round already was what the last one would be.
                break done.breaks;
            }
            head = Some(next);
            is_last = is_stable;
            // Nothing of this round is needed any more.
            self.frame().returns.truncate(returns);
            self.state.forget_symbols(entry);
            if round == MOST_ROUNDS && !is_stable {
                head = None;
                is_last = true;
                self.any_round(&changed, start, counter);
            }
        };
        self.is_recording = is_recording;
        self.state.vars.truncate(counter as usize);
        for (delta, _) in &mut exits {
            delta.vars.retain(|(var, _)| *var < counter);
        }
        self.settle(Ways {
            list: exits,
            parted: entry.symbols,
        });
    }

    /// Makes the next round like every other, with any values for what changes in a loop.
    fn any_round(&mut self, changed: &Changed, start: Option<Lin>, counter: u32) {
        self.forget(changed);
        if let Some(start) = start {
            let now = self.state.fresh(self.state.lo(start), INF);
            self.state.assume_le(start, now, 0);
            self.state.set(counter, Val::Num(now));
        }
    }

    /// Adds one to what counts the rounds.
    fn count_on(&mut self, end: &mut Delta, entry: Mark, counter: u32) {
        self.state.apply(end);
        if let Val::Num(x) = self.state.vars[counter as usize]
            && let Some(next) = x.plus(1)
        {
            self.state.set(counter, Val::Num(next));
        }
        *end = self.state.take(entry);
    }

    fn one_round(
        &mut self,
        rounds: &Rounds<'p>,
        counter: Option<u32>,
        entry: Mark,
        body: &'p Expr,
    ) {
        let (yes, no): (Option<Delta>, Option<Delta>) = match rounds {
            Rounds::While(cond) => self.cond(cond),
            Rounds::Count {
                end: to,
                is_inclusive,
                ..
            } => self.is_before(counter, *to, *is_inclusive),
            Rounds::Items { count, .. } => self.is_before(counter, *count, false),
        };
        if let Some(no) = no {
            let inner = self.state.mark();
            self.state.apply(&no);
            let delta = self.state.since(entry);
            self.state.undo(inner);
            if let Some(top) = self.frame().loops.last_mut() {
                top.breaks.push((delta, Val::Any));
            }
        }
        let Some(yes) = yes else {
            self.skip(body);
            self.state.is_reached = false;
            return;
        };
        self.state.is_reached = true;
        self.state.apply(&yes);
        match rounds {
            Rounds::While(_) => {}
            Rounds::Count { pattern, ty, .. } => {
                let var = counter.expect("counting loops have a counter");
                let value = self.state.vars[var as usize].clone();
                self.bind_all(pattern, &value, *ty);
            }
            Rounds::Items {
                item,
                pattern,
                ty: Some(ty),
                ..
            } => {
                let value = self.firm(item, *ty);
                self.bind_all(pattern, &value, *ty);
            }
            Rounds::Items { pattern, .. } => self.bind_any(pattern),
        }
        self.eval(body);
    }

    /// Gives names to the parts of a value. The pattern always matches.
    pub fn bind_all(&mut self, pattern: &'p Pattern, value: &Val, ty: TyId) {
        if let (Some((delta, _)), _) = self.test(value, ty, pattern) {
            self.state.apply(&delta);
        }
    }

    /// Names in a pattern for a value about which nothing is known.
    pub fn bind_any(&mut self, pattern: &'p Pattern) {
        match pattern {
            Pattern::Bind(var) => self.bind(*var, &Val::Any),
            Pattern::Tuple(ps) | Pattern::Variant(_, ps) | Pattern::Or(ps) => {
                ps.iter().for_each(|p| self.bind_any(p));
            }
            Pattern::Some(p) => self.bind_any(p),
            _ => {}
        }
    }

    /// Whether the counter is before the end.
    fn is_before(
        &mut self,
        counter: Option<u32>,
        end: Lin,
        is_inclusive: bool,
    ) -> (Option<Delta>, Option<Delta>) {
        let Some(var) = counter else {
            return (None, None);
        };
        let Val::Num(x) = self.state.vars[var as usize] else {
            // More than could be followed: any number.
            return (Some(Delta::default()), Some(Delta::default()));
        };
        let less = i128::from(!is_inclusive);
        let mut both: [Option<Outcome>; 2] = [None, None];
        for (is_inside, out) in [true, false].into_iter().zip(&mut both) {
            let mark = self.state.mark();
            if is_inside {
                self.state.assume_le(x, end, -less);
            } else {
                self.state.assume_le(end, x, less - 1);
            }
            *out = self.end_way(mark, Val::Any);
        }
        let [yes, no] = both;
        self.state.is_reached = yes.is_some() || no.is_some();
        (yes.map(|way| way.0), no.map(|way| way.0))
    }
}
