//! Loops.
//!
//! Rounds run one by one as long as it is known whether there is another one, or if there can only be a few. Otherwise the loop is replaced
//! by what holds in every round:
//!
//! 1. Everything that a round can change is unknown at the start of *some* round. The round runs once from there. What stops the program or
//!    leaves the loop in any round shows up here, because nothing says which round it is.
//! 2. From a fixed list of simple facts about the changed numbers those are kept that a round preserves ([`Candidate`]). The solver decides that.
//! 3. The same facts hold for the values at the end, which are unknown too, where the condition doesn't hold any more.
//!
//! Nothing here says that a loop ends. An answer holds for programs that get to the end.
//!
//! A loop that waits is different ([`super::tasks`]): when its function goes on, that is in some round, and the ones after it follow one by one.

use std::collections::BTreeSet;

use mosaic_ir::{
    CellId, Expr, ExprKind, Iter, LocalId, Pattern, PatternVar, Place, PlaceRoot, Program, Stmt,
    StmtKind, Ty, TyId, visit,
};
use mosaic_solver::{Formula, Relation, Term};

use super::{Frame, Loop, Machine, State};
use crate::math::{Range, is_false, is_true};
use crate::scope::Scope;
use crate::value::{List, Value};

/// A question to the solver takes about as long as this many expressions, even if there is nothing to consider.
const STEPS_OF_A_QUESTION: u64 = 250;

/// A place that a round can change.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Changed {
    Local(LocalId),
    Cell(CellId),
}

/// What a loop changes, as it is before the loop, at the start of some round, after that round, and at the end.
struct Followed<T> {
    first: T,
    some: T,
    after: T,
    last: T,
}

/// Something that may hold at the start of every round.
struct Candidate {
    /// At the start of some round.
    some: Formula,
    /// After that round.
    after: Formula,
    /// At the end.
    last: Formula,
}

/// What a loop goes through.
enum Rounds<'a> {
    While(&'a Expr),
    /// Numbers from the first to before the second.
    Numbers(Term, Term, &'a Pattern),
    /// Items of a list of this length, from this position on.
    Items {
        list: Value,
        from: Term,
        count: Term,
        pattern: &'a Pattern,
        ty: TyId,
    },
}

impl Rounds<'_> {
    /// The same loop without the first rounds.
    fn after(&self, rounds: &Term) -> Self {
        match self {
            Self::While(cond) => Self::While(cond),
            Self::Numbers(start, end, pattern) => {
                Self::Numbers(start + rounds, end.clone(), pattern)
            }
            Self::Items {
                list,
                from,
                count,
                pattern,
                ty,
            } => Self::Items {
                list: list.clone(),
                from: from + rounds,
                count: count.clone(),
                pattern,
                ty: *ty,
            },
        }
    }
}

impl Machine<'_> {
    pub(super) fn while_loop(&mut self, cond: &Expr, body: &Expr, frame: &mut Frame) {
        self.rounds(&Rounds::While(cond), body, frame);
    }

    pub(super) fn for_loop(
        &mut self,
        pattern: &Pattern,
        iter: &Iter,
        body: &Expr,
        frame: &mut Frame,
    ) {
        let rounds = match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let (start, end) = (self.expr(start, frame), self.expr(end, frame));
                if is_false(&self.path) {
                    return;
                }
                let (start, mut end) = (self.num(&start), self.num(&end));
                if !exclusive {
                    end += 1;
                }
                Rounds::Numbers(start, end, pattern)
            }
            Iter::Value(list) => {
                let value = self.expr(list, frame);
                if is_false(&self.path) {
                    return;
                }
                let ty = match self.base(list.ty) {
                    Ty::List(item) | Ty::Set(item) => *item,
                    _ => mosaic_ir::TypeTable::ERROR,
                };
                let count = self.count(&value);
                Rounds::Items {
                    list: value,
                    from: Term::zero(),
                    count,
                    pattern,
                    ty,
                }
            }
        };
        self.rounds(&rounds, body, frame);
    }

    fn rounds(&mut self, rounds: &Rounds<'_>, body: &Expr, frame: &mut Frame) {
        let may_wait = self.waits_inside(body)
            || matches!(rounds, Rounds::While(cond) if self.waits_inside(cond));
        if may_wait && self.effects.clone().is_past() {
            if self.arrives_inside(rounds, body, frame) {
                return;
            }
        } else if may_wait {
            // It ends where it waits first.
            self.one_by_one(rounds, body, frame);
            return;
        }
        if self.few(rounds, frame) {
            self.one_by_one(rounds, body, frame);
        } else {
            self.any_round(rounds, body, frame);
        }
    }

    /// Whether going through the rounds one by one ends soon.
    fn few(&mut self, rounds: &Rounds<'_>, frame: &mut Frame) -> bool {
        if self.limits.few_rounds.is_some() {
            return true;
        }
        let most = i64::from(self.limits.rounds);
        let range = match rounds {
            Rounds::Numbers(start, end, _) => self.g.cx.range(&(end - start)),
            Rounds::Items { from, count, .. } => self.g.cx.range(&(count - from)),
            Rounds::While(cond) => {
                // It is tried, unless the first condition compares something that has no limits.
                let before = self.state(frame);
                let (when, _) = self.isolated(|m| m.condition(cond, frame));
                self.restore(frame, before);
                return match &when {
                    Formula::Const(_) => true,
                    Formula::Linear(linear) => {
                        let range = self.g.cx.range(&linear.term);
                        let size = range.hi.zip(range.lo).map(|(hi, lo)| hi - lo);
                        size.is_some_and(|size| size <= most.into())
                    }
                    _ => false,
                };
            }
        };
        let constant = range.lo.is_some() && range.lo == range.hi;
        constant || range.hi.is_some_and(|hi| hi <= most.into())
    }

    /// Runs some round of a loop that lies in the past, to see whether the present begins there. If so, the rounds after it follow. Otherwise
    /// nothing has changed.
    fn arrives_inside(&mut self, rounds: &Rounds<'_>, body: &Expr, frame: &mut Frame) -> bool {
        let entered = self.path.clone();
        let first = self.state(frame);
        let returned = frame.returned.len();
        let issues = self.issues.len();
        let arrivals = self.arrivals;
        let changed = self.changed_by(rounds, body, frame);
        self.forget(&changed, &[], frame);
        self.effects.clone().time_passes(self);
        let why = self.g.cx.note("the number of rounds of a loop");
        let at = self.g.cx.loose_int(why, Range::from(0));
        let more = self.start_round(rounds, &at, frame);
        let mut exits: Vec<(Formula, State)> = Vec::new();
        if self.arrivals != arrivals && !is_true(&more) {
            exits.push((self.path.clone() & !&more, self.state(frame)));
        }
        self.path = self.path.clone() & more;
        self.bind_round(rounds, &at, frame);
        let around = self.round(body, frame);
        if self.arrivals == arrivals {
            self.issues.truncate(issues);
            frame.returned.truncate(returned);
            self.path = entered;
            self.restore(frame, first);
            return false;
        }
        exits.extend(around.broken);
        if !is_false(&self.path) {
            self.one_by_one(&rounds.after(&(at + 1)), body, frame);
            if !is_false(&self.path) {
                exits.push((self.path.clone(), self.state(frame)));
            }
        }
        self.leave_loop(exits, frame);
        true
    }

    fn one_by_one(&mut self, rounds: &Rounds<'_>, body: &Expr, frame: &mut Frame) {
        let entered = self.path.clone();
        let cuts = self.cuts.len();
        let returned = frame.returned.len();
        let mut exits: Vec<(Formula, State)> = Vec::new();
        let mut unsure = 0;
        for round in 0i64.. {
            let more = self.start_round(rounds, &round.into(), frame);
            let leaves = self.path.clone() & !&more;
            if !is_false(&leaves) {
                exits.push((leaves, self.state(frame)));
            }
            self.path = self.path.clone() & &more;
            if is_false(&self.path) {
                break;
            }
            unsure += u32::from(!is_true(&more));
            if self.limits.few_rounds.is_some_and(|most| unsure > most) {
                self.g.cx.fact(!&self.path);
                self.path = Formula::FALSE;
                break;
            }
            if unsure > self.limits.rounds || !self.step() {
                // Too many after all. The rest is any number of rounds.
                self.any_round(&rounds.after(&round.into()), body, frame);
                if !is_false(&self.path) {
                    exits.push((self.path.clone(), self.state(frame)));
                }
                break;
            }
            self.bind_round(rounds, &round.into(), frame);
            let ways_out = frame.returned.len();
            let around = self.round(body, frame);
            // `while true` ends in its body.
            let may_end = !around.broken.is_empty() || frame.returned.len() > ways_out;
            unsure += u32::from(is_true(&more) && may_end);
            exits.extend(around.broken);
            if is_false(&self.path) {
                break;
            }
        }
        self.leave_loop(exits, frame);
        let has_left = frame.returned.len() > returned || self.was_cut(cuts);
        if !has_left && !is_false(&self.path) {
            self.path = entered;
        }
    }

    /// Goes on after the loop, in whichever way it was left.
    fn leave_loop(&mut self, exits: Vec<(Formula, State)>, frame: &mut Frame) {
        let mut exits = exits.into_iter().rev();
        let Some((mut path, mut state)) = exits.next() else {
            self.path = Formula::FALSE;
            return;
        };
        for (when, other) in exits {
            state = self.join_states(&when, other, state);
            path = when | path;
        }
        self.path = path;
        self.restore(frame, state);
    }

    /// Whether there is a round with this number.
    fn start_round(&mut self, rounds: &Rounds<'_>, round: &Term, frame: &mut Frame) -> Formula {
        match rounds {
            Rounds::While(cond) => self.condition(cond, frame),
            Rounds::Numbers(start, end, _) => self.g.cx.lt(&(start + round), end),
            Rounds::Items { from, count, .. } => self.g.cx.lt(&(from + round), count),
        }
    }

    fn bind_round(&mut self, rounds: &Rounds<'_>, round: &Term, frame: &mut Frame) {
        match rounds {
            Rounds::While(_) => {}
            Rounds::Numbers(start, _, pattern) => {
                self.bind(pattern, &Value::Num(start + round), frame);
            }
            Rounds::Items {
                list,
                from,
                pattern,
                ty,
                ..
            } => {
                let item = self.item_at(list, &(from + round), *ty);
                self.bind(pattern, &item, frame);
            }
        }
    }

    /// Runs the body. Afterwards the state is that at the end of the round, also after `continue`.
    fn round(&mut self, body: &Expr, frame: &mut Frame) -> Loop {
        frame.loops.push(Loop::default());
        self.expr(body, frame);
        let mut around = frame.loops.pop().expect("pushed above");
        let skipped = std::mem::take(&mut around.skipped);
        for (when, state) in skipped {
            let now = self.state(frame);
            if is_false(&self.path) {
                self.path = when;
                self.restore(frame, state);
            } else {
                let joined = self.join_states(&when, state, now);
                self.path = self.path.clone() | when;
                self.restore(frame, joined);
            }
        }
        around
    }

    fn any_round(&mut self, rounds: &Rounds<'_>, body: &Expr, frame: &mut Frame) {
        self.skips_rounds = true;
        let entered = self.path.clone();
        let returned = frame.returned.len();
        let issues = self.issues.len();
        let cuts = self.cuts.len();
        let acts = self.acts;
        let changed = self.changed_by(rounds, body, frame);
        // Cells that function values change, which can't be seen in the code.
        let mut also: Vec<(Scope, CellId)> = Vec::new();
        let mut changes_services = false;
        // What came out of code that stopped isn't a value of its type, so nothing may be concluded from it.
        let alive = entered.clone() & self.unharmed();
        let first = self.state(frame);
        let first_when = self.condition_of(rounds, frame);

        // Some round, whose number is `at`.
        let why = self.g.cx.note("the number of rounds of a loop");
        let (at, some, some_when, around) = loop {
            // Facts of a try that is dropped stay. They are true of the first round, so each try has its own number.
            let at = self.g.cx.loose_int(why, Range::from(0));
            self.forget(&changed, &also, frame);
            if changes_services {
                self.services_change();
            }
            let before = self.touched.len();
            let times = self.times_of_services();
            let some = self.state(frame);
            let more = self.start_round(rounds, &at, frame);
            let some_when = more.clone();
            self.path = entered.clone() & more;
            self.bind_round(rounds, &at, frame);
            let around = self.round(body, frame);
            let own = frame.scope.clone();
            let is_known = |(scope, id): &(Scope, CellId)| {
                let same = |(s, i): &(Scope, CellId)| s.id() == scope.id() && i == id;
                let in_code = |own: &Scope| {
                    let cells = &self.program.comps[own.instance().comp].cells;
                    changed.contains(&Changed::Cell(*id))
                        && cells
                            .get(*id)
                            .is_some_and(|c| own.home(c.block).id() == scope.id())
                };
                also.iter().any(same) || own.as_ref().is_some_and(in_code)
            };
            let new = self.touched[before..].iter().filter(|cell| !is_known(cell));
            let new: Vec<_> = new.cloned().collect();
            let services_are_new = !changes_services && self.times_of_services() != times;
            if new.is_empty() && !services_are_new {
                break (at, some, some_when, around);
            }
            changes_services |= services_are_new;
            // Once more, where these are unknown at the start of a round too.
            also.extend(new);
            self.issues.truncate(issues);
            self.cuts.truncate(cuts);
            frame.returned.truncate(returned);
            self.path = entered.clone();
            self.restore(frame, first.clone());
        };
        let repeats = self.path.clone();
        let after = self.state(frame);
        let after_when = self.under(&Formula::TRUE, |m| m.condition_of(rounds, frame));

        // The end, after `rounds` rounds.
        self.path = entered.clone();
        self.restore(frame, first.clone());
        self.forget(&changed, &also, frame);
        if changes_services {
            self.services_change();
        }
        let last = self.state(frame);
        let count = match rounds {
            Rounds::While(_) => self.g.cx.loose_int(why, Range::from(0)),
            Rounds::Numbers(start, end, _) => self.g.cx.positive(end - start),
            Rounds::Items { from, count, .. } => self.g.cx.positive(count - from),
        };
        // Whether the condition can be evaluated at the end follows from what is known about the end, so it isn't a condition for that.
        let arrived = self.unharmed();
        let done = match rounds {
            Rounds::While(cond) => !self.condition(cond, frame),
            _ => Formula::TRUE,
        };
        // The condition may change something too.
        let end = self.state(frame);
        let no_rounds = match rounds {
            Rounds::While(_) => !first_when.clone(),
            _ => count.le(0),
        };

        let mut candidates = Vec::new();
        let mut same_without = vec![count.le(0)];
        for what in &changed {
            let states = [&first, &some, &after, &last];
            let Some(values) = self.followed(*what, states, frame.scope.as_ref()) else {
                continue;
            };
            if let Some(numbers) = self.each(&values, Self::number_in) {
                same_without.push(numbers.last.eq(&numbers.first));
                self.guess(&numbers, &at, &count, &repeats, &mut candidates);
            }
            if let Some(truths) = self.each(&values, |_, value| match value {
                Value::Bool(truth) => Some(truth.clone()),
                _ => None,
            }) {
                let (a, b) = (&truths.last, &truths.first);
                same_without.push(a.clone().implies(b.clone()) & b.clone().implies(a.clone()));
                guess_truth(&truths, &repeats, &mut candidates);
            }
        }
        if let (Rounds::While(_), Some([a, b, c])) =
            (rounds, terms_of([&first_when, &some_when, &after_when]))
        {
            // The compared value goes past its limit by less than one round.
            let last_when = !&done;
            if let Formula::Linear(end) = &last_when {
                let kept = |x: &Term| x.le(0) | x.le(&a);
                candidates.push(Candidate {
                    some: kept(&b),
                    after: kept(&c),
                    last: kept(&end.term),
                });
            }
        }
        self.keep_preserved(&repeats, &mut candidates);
        for candidate in &candidates {
            self.g.cx.fact_when(&alive, candidate.some.clone());
        }

        // It was left in that round, or it ended.
        let broken = Formula::or(around.broken.iter().map(|(when, _)| when.clone()));
        let left = Formula::or(
            frame.returned[returned..]
                .iter()
                .map(|(when, ..)| when.clone())
                .chain(self.cuts[cuts..].iter().map(|cut| cut.when.clone()))
                .chain([broken.clone()]),
        );
        let ended = entered.clone() & !&left;
        let arrived = ended.clone() & arrived;
        for candidate in candidates {
            self.g.cx.fact_when(&arrived, candidate.last);
        }
        let alive = ended.clone() & self.unharmed();
        self.g.cx.fact_when(&alive, done);
        let without = no_rounds.clone().implies(Formula::and(same_without));
        self.g
            .cx
            .fact_when(&alive, without & (no_rounds | count.ge(1)));
        self.path = ended;
        let mut exits = around.broken;
        if !is_false(&self.path) {
            exits.push((self.path.clone(), end));
        }
        self.leave_loop(exits, frame);
        let has_left = frame.returned.len() > returned || self.was_cut(cuts);
        if !has_left && !is_false(&self.path) {
            self.path = entered.clone();
        }
        if self.follows && self.acts != acts {
            // What the rounds did together isn't what one of them did.
            let after = std::mem::replace(&mut self.path, entered);
            self.outside_if(
                first_when,
                "a loop that calls services or starts tasks in rounds that aren't counted",
            );
            self.path = after;
        }
    }

    /// Nothing went wrong so far.
    fn unharmed(&mut self) -> Formula {
        self.steps += self.issues.len() as u64;
        !Formula::or(self.issues.iter().map(|issue| issue.when.clone()))
    }

    /// The condition of a `while` in the current state.
    fn condition_of(&mut self, rounds: &Rounds<'_>, frame: &mut Frame) -> Formula {
        match rounds {
            Rounds::While(cond) => {
                let before = self.state(frame);
                let path = self.path.clone();
                let (when, _) = self.isolated(|m| m.condition(cond, frame));
                self.path = path;
                self.restore(frame, before);
                when
            }
            _ => Formula::TRUE,
        }
    }

    /// The value of what a loop changes in four states.
    fn followed(
        &mut self,
        what: Changed,
        states: [&State; 4],
        scope: Option<&Scope>,
    ) -> Option<Followed<Value>> {
        let program = self.program;
        let value = |state: &State| match what {
            Changed::Local(id) => state.locals.get(id.0 as usize)?.clone(),
            Changed::Cell(id) => {
                let home = scope?.home(program.comps[scope?.instance().comp].cells[id].block);
                Some(match state.cells.get(&(home.id(), id)) {
                    Some((_, value)) => value.clone(),
                    None => self.start_of(&home, id),
                })
            }
        };
        let [first, some, after, last] = states.map(value);
        Some(Followed {
            first: self.settle(&first?),
            some: self.settle(&some?),
            after: self.settle(&after?),
            last: self.settle(&last?),
        })
    }

    fn each<T>(
        &mut self,
        values: &Followed<Value>,
        mut part: impl FnMut(&mut Self, &Value) -> Option<T>,
    ) -> Option<Followed<T>> {
        Some(Followed {
            first: part(self, &values.first)?,
            some: part(self, &values.some)?,
            after: part(self, &values.after)?,
            last: part(self, &values.last)?,
        })
    }

    /// A number that says something about a value.
    fn number_in(&mut self, value: &Value) -> Option<Term> {
        match value {
            Value::Num(term) => Some(term.clone()),
            Value::Str(text) => Some(self.texts.count(&mut self.g.cx, text)),
            Value::List(List::Known(items)) => Some((items.len() as i64).into()),
            Value::List(List::Unknown(list)) => Some(list.count.clone()),
            _ => None,
        }
    }

    /// Facts that many loops keep: a number only goes up or down, or it changes by the same amount in each round.
    fn guess(
        &mut self,
        n: &Followed<Term>,
        at: &Term,
        count: &Term,
        repeats: &Formula,
        all: &mut Vec<Candidate>,
    ) {
        let next = at + 1;
        let mut add = |f: &dyn Fn(&Term, &Term) -> Formula| {
            all.push(Candidate {
                some: f(&n.some, at),
                after: f(&n.after, &next),
                last: f(&n.last, count),
            });
        };
        let step = &n.after - &n.some;
        if let Some(step) = step.as_constant() {
            add(&|x, k| x.eq(&n.first + k * step.clone()));
            return;
        }
        if is_false(repeats) {
            return;
        }
        add(&|x, _| x.ge(&n.first));
        add(&|x, _| x.le(&n.first));
        add(&|x, k| x.le(&n.first + k));
        add(&|x, k| x.ge(&n.first + k));
    }

    /// Drops the candidates that a round doesn't preserve.
    fn keep_preserved(&mut self, repeats: &Formula, candidates: &mut Vec<Candidate>) {
        while !candidates.is_empty() {
            let known = Formula::and(candidates.iter().map(|c| c.some.clone())) & repeats;
            let before = candidates.len();
            self.steps += before as u64 * STEPS_OF_A_QUESTION;
            if self.steps >= self.limits.steps {
                candidates.clear();
                return;
            }
            let [usual, short] = self.limits.solver;
            let solver = &mut self.g.cx.solver;
            let taken = solver.steps_taken();
            candidates.retain(|c| {
                let goal = known.clone().implies(c.after.clone());
                solver.prove_near(&goal, short.min(usual)).is_some()
            });
            self.steps += solver.steps_taken() - taken;
            if candidates.len() == before {
                break;
            }
        }
    }

    /// Gives everything that a round can change an unknown value.
    fn forget(&mut self, changed: &BTreeSet<Changed>, also: &[(Scope, CellId)], frame: &mut Frame) {
        for (scope, id) in also {
            self.forget_cell(scope, *id);
        }
        for what in changed {
            match *what {
                Changed::Local(id) => {
                    let ty = frame.types.get(id.0 as usize).copied();
                    let ty = ty.unwrap_or(mosaic_ir::TypeTable::ERROR);
                    let new = self.any("a variable that a loop changes", ty);
                    frame.set(id, new);
                }
                Changed::Cell(id) => {
                    if let Some(scope) = frame.scope.clone() {
                        self.forget_cell(&scope, id);
                    }
                }
            }
        }
    }

    pub(crate) fn forget_cell(&mut self, scope: &Scope, id: CellId) {
        self.forget_cell_because(scope, id, "a cell that a loop changes");
    }

    /// A cell has any value from now on.
    pub(crate) fn forget_cell_because(&mut self, scope: &Scope, id: CellId, what: &str) {
        let ty = self.program.comps[scope.instance().comp].cells[id].ty;
        let value = self.any(what, ty);
        self.write_cell_quietly(scope, id, value);
    }

    /// What a round can change: found by looking at the code.
    fn changed_by(&self, rounds: &Rounds<'_>, body: &Expr, frame: &Frame) -> BTreeSet<Changed> {
        let mut finder = Finder {
            program: self.program,
            changed: BTreeSet::new(),
        };
        if let Rounds::While(cond) = rounds {
            visit::read::Visitor::expr(&mut finder, cond);
        }
        visit::read::Visitor::expr(&mut finder, body);
        let mut changed = finder.changed;
        // A local without a value is set in each round before it is read.
        changed.retain(|what| match what {
            Changed::Local(id) => matches!(frame.locals.get(id.0 as usize), Some(Some(_))),
            Changed::Cell(_) => true,
        });
        changed
    }
}

/// Many loops look for something: a `bool` changes at most once, in one direction.
fn guess_truth(n: &Followed<Formula>, repeats: &Formula, all: &mut Vec<Candidate>) {
    if is_false(repeats) {
        return;
    }
    let mut add = |f: &dyn Fn(&Formula) -> Formula| {
        all.push(Candidate {
            some: f(&n.some),
            after: f(&n.after),
            last: f(&n.last),
        });
    };
    add(&|x| x.clone().implies(n.first.clone()));
    add(&|x| n.first.clone().implies(x.clone()));
}

/// The compared terms, if all three are the same kind of comparison.
fn terms_of(all: [&Formula; 3]) -> Option<[Term; 3]> {
    let [Formula::Linear(a), Formula::Linear(b), Formula::Linear(c)] = all else {
        return None;
    };
    let same = a.relation == b.relation && b.relation == c.relation && a.relation != Relation::Eq;
    same.then(|| [a.term.clone(), b.term.clone(), c.term.clone()])
}

struct Finder<'p> {
    program: &'p Program,
    changed: BTreeSet<Changed>,
}

impl visit::read::Visitor for Finder<'_> {
    fn place(&mut self, place: &Place) {
        self.changed.insert(match place.root {
            PlaceRoot::Local(id) => Changed::Local(id),
            PlaceRoot::Cell(id) => Changed::Cell(id),
        });
        visit::read::walk_place(self, place);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => {
                self.changed.insert(Changed::Local(*id));
            }
            Pattern::Bind(PatternVar::Cell(id)) => {
                self.changed.insert(Changed::Cell(*id));
            }
            _ => {}
        }
        visit::read::walk_pattern(self, pattern);
    }

    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::Let(id, _) = &s.kind {
            self.changed.insert(Changed::Local(*id));
        }
        visit::read::walk_stmt(self, s);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) =
            &e.kind
        {
            let writes = self.program.funcs[*func].writes.iter();
            self.changed
                .extend(writes.map(|i| Changed::Cell(CellId(i as u32))));
        }
        visit::read::walk_expr(self, e);
    }
}
