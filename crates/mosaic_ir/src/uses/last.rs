//! Last uses, and which locals can point into others: a walk through a body from its end to its start.

use std::collections::{HashMap, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec};

use super::{
    Changes,
    effect::{Effect, Look, Table},
    keep::{each_local, each_name},
    origin::Origins,
};
use crate::{
    Arm, CompId, Expr, ExprKind, Iter, Local, LocalId, Place, PlaceRoot, PlaceStep, Stmt, StmtKind,
    TyId,
};

/// What is needed at the ends of ways that leave a block early.
#[derive(Clone, Default)]
struct Exits {
    /// `return`, `?`, and being cancelled while waiting.
    result: BitSet,
    breaks: BitSet,
    continues: BitSet,
}

/// What is known about the body.
pub(super) struct About<'a, 'p> {
    pub table: &'a Table<'p>,
    pub comp: Option<CompId>,
    pub locals: &'a IndexVec<LocalId, Local>,
    pub captures: u32,
    /// Captures and parameters.
    pub given: usize,
    /// The parameter that is changed in place.
    pub this: Option<LocalId>,
    pub names: &'a HashMap<LocalId, Effect>,
    pub origins: &'a Origins,
}

pub(super) struct Walk<'a, 'p> {
    about: About<'a, 'p>,
    /// Locals whose value is needed from here on.
    live: BitSet,
    /// How often each local was read by operands before this one, in all the operations around. A backend can have those reads
    /// still before it.
    held: IndexVec<LocalId, u32>,
    /// The same reads in a row, to take them back.
    in_flight: Vec<LocalId>,
    exits: Exits,
    /// Everything that the `defer`s change that run when the function is left from here.
    deferred: Changes,
    /// The answers are for good. When false, this only finds what is needed at the start of a loop.
    is_sure: bool,
    is_deferred: bool,
    /// Whether any local can borrow.
    can_borrow: bool,
    pub borrows: IndexVec<LocalId, bool>,
    pub last: HashSet<*const Expr>,
}

impl<'a, 'p> Walk<'a, 'p> {
    pub fn new(about: About<'a, 'p>) -> Self {
        let count = about.locals.len();
        let borrows: IndexVec<LocalId, bool> =
            about.origins.of.iter().map(Option::is_some).collect();
        Self {
            live: BitSet::new(),
            held: (0..count).map(|_| 0).collect(),
            in_flight: Vec::new(),
            exits: Exits::default(),
            deferred: Changes::default(),
            is_sure: true,
            is_deferred: false,
            can_borrow: borrows.iter().any(|b| *b),
            borrows,
            last: HashSet::new(),
            about,
        }
    }

    pub fn body(&mut self, e: &Expr) {
        self.exits.result = self.about.this.iter().map(|id| id.index()).collect();
        self.live = self.exits.result.clone();
        self.expr(e);
    }

    // Values

    fn is_plain(&self, ty: TyId) -> bool {
        self.about.table.is_plain(ty)
    }

    /// Whether the value of a local is used after this point, or by an operation around it.
    fn is_needed(&self, id: LocalId) -> bool {
        self.live.contains(id.index()) || self.held[id] > 0
    }

    fn read(&mut self, id: LocalId, e: &Expr) {
        if self.is_sure && !self.is_deferred && self.is_last(id) {
            self.last.insert(e);
        }
        self.live.insert(id.index());
    }

    /// Whether nobody needs the value of a local after this read. Locals with numbers in them that borrow from it get copies
    /// instead.
    fn is_last(&mut self, id: LocalId) -> bool {
        if id.0 < self.about.captures
            || self.live.contains(id.index())
            || self.held[id] > 0
            || self.about.origins.forever.contains(id.index())
        {
            return false;
        }
        let borrowers = &self.about.origins.borrowers[id];
        let needed = |y: &&LocalId| self.borrows[**y] && self.is_needed(**y);
        let is_plain = |y: &LocalId| self.is_plain(self.about.locals[*y].ty);
        if borrowers.iter().filter(needed).any(|y| !is_plain(y)) {
            return false;
        }
        for y in borrowers.iter().filter(needed).copied().collect::<Vec<_>>() {
            self.borrows[y] = false;
        }
        true
    }

    /// Something changes here. Whoever still points into it needs a value of its own.
    fn change(&mut self, changes: &Changes) {
        if !self.is_sure || !self.can_borrow {
            return;
        }
        let origins = self.about.origins;
        for id in changes.locals.iter() {
            for y in &origins.borrowers[LocalId(id as u32)] {
                if self.is_needed(*y) {
                    self.borrows[*y] = false;
                }
            }
        }
        if !changes.everything
            && !changes.waits
            && changes.cells.is_empty()
            && changes.services.is_empty()
        {
            return;
        }
        for y in &origins.from_cells {
            if self.borrows[*y] && self.is_needed(*y) && touches(changes, origins, *y) {
                self.borrows[*y] = false;
            }
        }
    }

    /// Remembers what a value was made from as long as other parts of the same operation are evaluated.
    fn hold(&mut self, e: &Expr) {
        if self.is_sure {
            each_local(e, &mut |id| {
                self.held[id] += 1;
                self.in_flight.push(id);
            });
        }
    }

    fn release(&mut self, to: usize) {
        for id in self.in_flight.drain(to..) {
            self.held[id] -= 1;
        }
    }

    /// Whether evaluating this neither changes anything nor gives away a value.
    fn is_trivial(&self, e: &Expr) -> bool {
        match e.kind {
            ExprKind::Const(_) => true,
            ExprKind::Local(_) => self.is_plain(e.ty),
            _ => false,
        }
    }

    /// Goes back through the parts of an operation. `act`: what it does itself after them.
    fn operands<'x>(
        &mut self,
        parts: impl IntoIterator<Item = &'x Expr>,
        act: impl FnOnce(&mut Self),
    ) {
        let mut marks: Vec<(&Expr, usize)> = Vec::new();
        for part in parts {
            marks.push((part, self.in_flight.len()));
            self.hold(part);
        }
        act(self);
        for (part, mark) in marks.into_iter().rev() {
            self.release(mark);
            self.expr(part);
        }
    }

    /// The same for a call. All arguments are there before the function begins, and a number doesn't point to what it was made from. So
    /// the reads in numbers are over by then: in `xs.push(xs.last ?? 0)`, those of the `self` of `last`. The `positions` of the place
    /// that is changed can be used once more after the call.
    fn arguments<'x>(
        &mut self,
        positions: impl IntoIterator<Item = &'x Expr>,
        args: impl IntoIterator<Item = &'x Expr>,
        act: impl FnOnce(&mut Self),
    ) {
        let args: Vec<&Expr> = args.into_iter().collect();
        let parts = positions.into_iter().chain(args.iter().copied());
        self.operands(parts, |walk| {
            let mut over = Vec::new();
            if walk.is_sure && walk.can_borrow {
                args.iter().for_each(|arg| walk.in_numbers(arg, &mut over));
            }
            over.iter().for_each(|id| walk.held[*id] -= 1);
            act(walk);
            over.iter().for_each(|id| walk.held[*id] += 1);
        });
    }

    /// The locals that are read for the numbers in a value.
    fn in_numbers(&self, e: &Expr, out: &mut Vec<LocalId>) {
        match &e.kind {
            _ if self.is_plain(e.ty) => each_local(e, &mut |id| out.push(id)),
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) | ExprKind::Variant(_, parts) => {
                parts.iter().for_each(|part| self.in_numbers(part, out));
            }
            _ => {}
        }
    }

    /// The same for an operation that changes nothing itself.
    fn parts(&mut self, parts: &[Expr]) {
        let is_easy = parts.iter().skip(1).all(|part| self.is_trivial(part));
        if is_easy {
            parts.iter().rev().for_each(|part| self.expr(part));
        } else {
            self.operands(parts, |_| {});
        }
    }

    /// What the operation at the top of `e` changes itself.
    fn act(&mut self, e: &Expr) {
        if !self.is_sure || !self.can_borrow {
            return;
        }
        let about = &self.about;
        let mut look =
            Look::new(about.table, about.comp, about.locals, about.given).with_names(about.names);
        look.node(e);
        let mut changes = about.table.seen(&look.effect, about.comp);
        changes.locals = look.changed;
        self.change(&changes);
    }

    // Expressions

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => self.read(*id, e),
            ExprKind::Const(_)
            | ExprKind::None
            | ExprKind::Cell(_)
            | ExprKind::Known(_)
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::ViewBlock(_)
            | ExprKind::SpecSelf
            | ExprKind::Error => {}
            ExprKind::Reload(_) => self.act(e),
            ExprKind::Unary(_, a)
            | ExprKind::Convert(_, a)
            | ExprKind::Field(a, _)
            | ExprKind::Some(a)
            | ExprKind::Spawn(a)
            | ExprKind::Json(_, a)
            | ExprKind::CheckRefined(_, a)
            | ExprKind::SpecAttr(a, _)
            | ExprKind::SpecStateIs(a, ..) => self.expr(a),
            // Long chains lean to the left, so holding all of that at every step would take long.
            ExprKind::Binary(_, a, b) if self.is_trivial(b) => {
                self.expr(b);
                self.expr(a);
            }
            ExprKind::Binary(_, a, b) => self.operands([&**a, &**b], |_| {}),
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts)
            | ExprKind::Concat(parts)
            | ExprKind::Closure(_, parts) => self.parts(parts),
            ExprKind::Map(entries) => {
                self.operands(entries.iter().flat_map(|(k, v)| [k, v]), |_| {});
            }
            ExprKind::Call(_, _, args)
            | ExprKind::Emit(_, args)
            | ExprKind::Background(_, args)
            | ExprKind::CallService(_, _, args)
            | ExprKind::CallTrait { values: args, .. } => {
                self.arguments([], args, |walk| walk.act(e))
            }
            ExprKind::CallValue(callee, args) => {
                self.arguments([&**callee], args, |walk| walk.act(e));
            }
            ExprKind::MakeService(_, props) => {
                self.operands(props.iter().map(|(_, value)| value), |walk| walk.act(e));
            }
            ExprKind::CallMut(_, _, place, args) => {
                self.arguments(positions(place), args, |walk| {
                    walk.act(e);
                    if let PlaceRoot::Local(id) = place.root {
                        walk.live.insert(id.index());
                    }
                });
            }
            ExprKind::Await(task) => {
                self.operands([&**task], |walk| {
                    // When the task is cancelled here, what is deferred runs.
                    walk.live.union_with(&walk.exits.result);
                    walk.act(e);
                });
            }
            ExprKind::Try { value, .. } => {
                self.operands([&**value], |walk| {
                    let deferred = std::mem::take(&mut walk.deferred);
                    walk.change(&deferred);
                    walk.deferred = deferred;
                    walk.live.union_with(&walk.exits.result);
                });
            }
            ExprKind::Panic(message) => {
                self.live.clear();
                self.expr(message);
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                let after = self.live.clone();
                self.expr(b);
                self.live.union_with(&after);
                self.expr(a);
            }
            ExprKind::If(cond, a, b) => {
                let after = self.live.clone();
                self.expr(a);
                let then = std::mem::replace(&mut self.live, after);
                b.iter().for_each(|b| self.expr(b));
                self.live.union_with(&then);
                self.expr(cond);
            }
            ExprKind::Match(value, arms) => self.arms(value, arms),
            ExprKind::Is(value, pattern) => {
                each_name(pattern, &mut |id| self.live.remove(id.index()));
                self.expr(value);
            }
            ExprKind::Block(stmts, value) => self.block(stmts, value.as_deref()),
            ExprKind::MakeView(_) => each_local(e, &mut |id| {
                self.live.insert(id.index());
            }),
            ExprKind::Render(_) | ExprKind::Quantifier(_) | ExprKind::SpecCall(..) => self.whole(e),
        }
    }

    /// Something in tests and specs that isn't looked at closely.
    fn whole(&mut self, e: &Expr) {
        let mark = self.in_flight.len();
        self.hold(e);
        if self.is_sure {
            let changes = self.about.changes(e);
            self.change(&changes);
        }
        self.release(mark);
        each_local(e, &mut |id| {
            self.live.insert(id.index());
        });
    }

    fn arms(&mut self, value: &Expr, arms: &[Arm]) {
        let after = self.live.clone();
        // What is needed when an arm doesn't match.
        let mut next = BitSet::new();
        for Arm {
            pattern,
            guard,
            body,
        } in arms.iter().rev()
        {
            self.live.clone_from(&after);
            self.expr(body);
            if let Some(guard) = guard {
                self.live.union_with(&next);
                let mark = self.in_flight.len();
                self.hold(value);
                self.expr(guard);
                self.release(mark);
            }
            each_name(pattern, &mut |id| self.live.remove(id.index()));
            next.union_with(&self.live);
        }
        self.live = next;
        self.expr(value);
    }

    fn block(&mut self, stmts: &[Stmt], value: Option<&Expr>) {
        let defers = || {
            stmts
                .iter()
                .filter(|s| matches!(s.kind, StmtKind::Defer(_)))
        };
        if defers().next().is_none() {
            value.iter().for_each(|value| self.expr(value));
            stmts.iter().rev().for_each(|s| self.stmt(s));
            return;
        }
        let was_deferred = std::mem::replace(&mut self.is_deferred, true);
        // What is needed on each way out, after each `defer`.
        let mut ways = vec![(self.exits.clone(), self.deferred.clone())];
        let mut here = Changes::default();
        for s in defers() {
            let StmtKind::Defer(e) = &s.kind else {
                continue;
            };
            self.expr(e);
            let after = std::mem::take(&mut self.live);
            let mut exits = self.exits.clone();
            for exit in [&mut exits.result, &mut exits.breaks, &mut exits.continues] {
                std::mem::swap(&mut self.live, exit);
                self.expr(e);
                std::mem::swap(&mut self.live, exit);
            }
            self.live = after;
            self.exits = exits;
            let changes = self.about.changes(e);
            here.add(&changes);
            self.deferred.add(&changes);
            ways.push((self.exits.clone(), self.deferred.clone()));
        }
        self.is_deferred = was_deferred;
        if let Some(value) = value {
            let mark = self.in_flight.len();
            self.hold(value);
            self.change(&here);
            self.release(mark);
            self.expr(value);
        }
        for s in stmts.iter().rev() {
            if matches!(s.kind, StmtKind::Defer(_)) {
                ways.pop();
                if let Some((exits, deferred)) = ways.last() {
                    self.exits = exits.clone();
                    self.deferred = deferred.clone();
                }
            } else {
                self.stmt(s);
            }
        }
    }

    // Statements

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(id, e) => {
                self.live.remove(id.index());
                if self.is_sure
                    && self.borrows[*id]
                    && let ExprKind::Local(from) = e.kind
                    && !self.is_plain(e.ty)
                    && !self.is_deferred
                    && self.is_last(from)
                {
                    // It gets the value for itself, as nobody else needs it.
                    self.borrows[*id] = false;
                }
                self.expr(e);
            }
            StmtKind::LetPattern(pattern, e, or_else) => {
                each_name(pattern, &mut |id| self.live.remove(id.index()));
                if let Some(or_else) = or_else {
                    let after = std::mem::take(&mut self.live);
                    self.expr(or_else);
                    self.live.union_with(&after);
                }
                self.expr(e);
            }
            StmtKind::Assign(place, e) => {
                self.operands(positions(place).chain([e]), |walk| walk.store(place));
            }
            StmtKind::AssignOp(_, place, e) => {
                let mark = self.in_flight.len();
                positions(place).for_each(|e| self.hold(e));
                let root = match place.root {
                    PlaceRoot::Local(id) => Some(id),
                    PlaceRoot::Cell(_) => None,
                };
                if let Some(id) = root.filter(|_| self.is_sure) {
                    self.held[id] += 1;
                    self.in_flight.push(id);
                }
                let value = self.in_flight.len();
                self.hold(e);
                self.store(place);
                self.release(value);
                self.expr(e);
                self.release(mark);
                root.iter().for_each(|id| {
                    self.live.insert(id.index());
                });
                self.operands(positions(place), |_| {});
            }
            StmtKind::Expr(e) | StmtKind::Expect(e) => self.expr(e),
            // Part of the block around it.
            StmtKind::Defer(_) => {}
            StmtKind::Return(value) => {
                self.live.clone_from(&self.exits.result);
                if let Some(value) = value {
                    self.operands([value], |walk| {
                        let deferred = std::mem::take(&mut walk.deferred);
                        walk.change(&deferred);
                        walk.deferred = deferred;
                    });
                }
            }
            StmtKind::Break => self.live.clone_from(&self.exits.breaks),
            StmtKind::Continue => self.live.clone_from(&self.exits.continues),
            StmtKind::While(cond, body) => self.rounds(|walk, after| {
                walk.expr(body);
                walk.live.union_with(after);
                walk.expr(cond);
            }),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let mark = self.in_flight.len();
                if let Iter::Value(value) = iter {
                    self.hold(value);
                }
                self.rounds(|walk, after| {
                    walk.expr(body);
                    each_name(pattern, &mut |id| walk.live.remove(id.index()));
                    walk.live.union_with(after);
                });
                self.release(mark);
                match iter {
                    Iter::Value(value) => self.expr(value),
                    Iter::Range { start, end, .. } => self.operands([start, end], |_| {}),
                }
            }
        }
    }

    /// Writes to a place. Its positions and the new value are being held.
    fn store(&mut self, place: &Place) {
        let mut changes = match place.root {
            PlaceRoot::Local(_) => Changes::default(),
            PlaceRoot::Cell(id) => {
                let effect = Effect {
                    cells: [id.index()].into_iter().collect(),
                    ..Effect::default()
                };
                self.about.table.seen(&effect, self.about.comp)
            }
        };
        if let PlaceRoot::Local(id) = place.root {
            changes.locals.insert(id.index());
        }
        self.change(&changes);
        if let PlaceRoot::Local(id) = place.root {
            if place.path.is_empty() {
                self.live.remove(id.index());
            } else {
                self.live.insert(id.index());
            }
        }
    }

    /// A loop: `round` goes back through one round, from what is needed after it to what is needed before it.
    fn rounds(&mut self, mut round: impl FnMut(&mut Self, &BitSet)) {
        let after = self.live.clone();
        let (breaks, continues) = (
            std::mem::replace(&mut self.exits.breaks, after.clone()),
            std::mem::replace(&mut self.exits.continues, after.clone()),
        );
        // What one round needs, any number of rounds need: going through it once more adds nothing.
        let was_sure = std::mem::replace(&mut self.is_sure, false);
        round(self, &after);
        self.is_sure = was_sure;
        if was_sure {
            let start = self.live.clone();
            self.exits.continues = start;
            round(self, &after);
        }
        self.exits.breaks = breaks;
        self.exits.continues = continues;
    }
}

impl About<'_, '_> {
    /// What evaluating a part of the body may change.
    pub fn changes(&self, e: &Expr) -> Changes {
        use crate::visit::Visitor;
        let mut look =
            Look::new(self.table, self.comp, self.locals, self.given).with_names(self.names);
        look.expr(e);
        let mut changes = self.table.seen(&look.effect, self.comp);
        changes.locals = look.changed;
        changes
    }
}

/// Whether something among the changes is where the value of a local comes from.
fn touches(changes: &Changes, origins: &Origins, id: LocalId) -> bool {
    let Some(origin) = &origins.of[id] else {
        return false;
    };
    origin.cells.iter().any(|cell| changes.cell(*cell))
        || !origin.services.is_empty() && (changes.everything || changes.waits)
        || origin
            .services
            .iter()
            .any(|service| changes.services.contains(service))
}

fn positions(place: &Place) -> impl Iterator<Item = &Expr> {
    place.path.iter().filter_map(|step| match step {
        PlaceStep::Index(e) | PlaceStep::Key(e) => Some(e),
        PlaceStep::Field(_) => None,
    })
}
