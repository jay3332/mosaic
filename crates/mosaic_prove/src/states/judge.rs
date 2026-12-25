//! What statements say about states and turns.
//!
//! A statement is evaluated once for all states, or once for each turn: the state before is the unknown one that the cells of the machine have
//! before any code has run, and the state after a turn is what its code makes of that. What can't be said about a state by itself, such as
//! where it can lead, becomes an [`Atom`]: a condition that is found out for every class.

use std::cell::RefCell;

use mosaic_ir::{
    BinaryOp, CellId, CellKind, Expr, ExprKind, FuncBody, FuncId, LocalId, Quantifier, TyId,
};
use mosaic_solver::Formula;

use super::follow::{Act, Follow};
use super::turns::{Cause, Turns, front_of};
use crate::boxes::NodeId;
use crate::exec::{Frame, IssueKind, Machine, Moment, Waits};
use crate::math::is_false;
use crate::scope::Scope;
use crate::spec::MoreFacts;
use crate::value::{Function, Time, Value};

/// The state that a statement is about, or the one before a turn.
pub(super) const BEFORE: u32 = 0;
/// The state after the turn that a statement is about.
pub(super) const AFTER: u32 = 1;
/// The states before and after a turn that the statement talks about inside.
const BEFORE_INNER: u32 = 2;
const AFTER_INNER: u32 = 3;

/// What a statement can say about a turn.
#[derive(Debug)]
struct TurnFacts {
    event: String,
    after: Moment,
    calls: Vec<(FuncId, Formula)>,
    is_start: bool,
}

/// Something about a state that needs the whole graph.
#[derive(Clone, Debug)]
pub(super) struct Atom {
    /// The variable that stands for it.
    pub holds: Formula,
    /// Which state it is about: [`BEFORE`] or [`AFTER`].
    pub at: u32,
    /// Which value makes the statement true, if only one does.
    pub good: Option<bool>,
    pub kind: AtomKind,
}

/// See [`Atom`].
#[derive(Clone, Debug)]
pub(super) enum AtomKind {
    /// There is a way to a state like this.
    Reaches(Formula),
    /// There is a next turn, with this number, that is like this.
    Next(Vec<(usize, Formula)>),
    /// It is a state like this.
    Is(Formula),
    /// It isn't known what it means.
    Unknown,
}

/// Answers what statements ask about states and turns.
#[derive(Debug)]
pub(super) struct Judge {
    scope: Scope,
    turns: Vec<TurnFacts>,
    now: RefCell<Now>,
}

#[derive(Debug, Default)]
struct Now {
    /// The cells of the states that names stand for.
    states: [Option<Moment>; 4],
    /// The turns that names stand for: that of the statement, and that of a statement inside.
    turns: [Option<usize>; 2],
    atoms: Vec<Atom>,
    /// A statement about turns inside of one about states is evaluated.
    is_inside: bool,
}

impl Judge {
    pub fn new(turns: &Turns<'_>) -> Self {
        let follow: &Follow = &turns.follow;
        let log = follow.0.borrow();
        let facts = turns.all.iter().map(|turn| TurnFacts {
            event: match turn.cause {
                Cause::Start | Cause::Mount => "mount".into(),
                Cause::Appear => "appear".into(),
                Cause::Event(_, event) => event.name().into(),
                Cause::GoOn(point) if log.points[point].waits == Waits::Time => "timer".into(),
                Cause::GoOn(_) | Cause::Answer => "result".into(),
                Cause::Outside => "change".into(),
            },
            after: turn.after.clone(),
            calls: turn
                .acts
                .iter()
                .filter_map(|done| match &done.act {
                    Act::Call(call) => Some((call.method, done.when.clone())),
                    _ => None,
                })
                .collect(),
            is_start: turn.cause == Cause::Start,
        });
        Self {
            scope: turns.case.scope.clone(),
            turns: facts.collect(),
            now: RefCell::default(),
        }
    }

    /// From here on, statements are about any state, or about this turn.
    pub fn look_at(&self, turn: Option<usize>) {
        *self.now.borrow_mut() = Now {
            states: [
                Some(Moment::default()),
                turn.map(|turn| self.turns[turn].after.clone()),
                None,
                None,
            ],
            turns: [turn, None],
            ..Now::default()
        };
    }

    /// What has to be found out about the last statement.
    pub fn take_atoms(&self) -> Vec<Atom> {
        std::mem::take(&mut self.now.borrow_mut().atoms)
    }

    fn atom(&self, m: &mut Machine<'_>, at: u32, kind: AtomKind) -> Formula {
        let what = match &kind {
            AtomKind::Reaches(_) => "whether there is always a way there",
            AtomKind::Next(_) => "which of the next steps are possible",
            AtomKind::Is(_) | AtomKind::Unknown => "what a later state is like",
        };
        let why = m.g.cx.note(what);
        let holds = m.g.cx.loose_truth(why);
        let is_inside = self.now.borrow().is_inside;
        self.now.borrow_mut().atoms.push(Atom {
            holds: holds.clone(),
            at,
            good: m.side(),
            kind: if is_inside { AtomKind::Unknown } else { kind },
        });
        holds
    }

    /// Evaluates something as if a name stood for the state before any turn.
    fn as_before<T>(
        &self,
        m: &mut Machine<'_>,
        state: u32,
        f: impl FnOnce(&mut Machine<'_>) -> T,
    ) -> T {
        let own = Some(Moment::default());
        let old = std::mem::replace(&mut self.now.borrow_mut().states[state as usize], own);
        let result = m.at_moment(&Moment::default(), f);
        self.now.borrow_mut().states[state as usize] = old;
        result
    }

    /// `s.handles(click)`, for the state before any turn.
    fn handles(&self, m: &mut Machine<'_>, event: &str) -> Formula {
        let mut any = Vec::new();
        for index in 0..m.scene.nodes.len() {
            let seen = &m.scene.nodes[index];
            let listens = seen.handlers.iter().any(|(e, ..)| e.name() == event);
            if listens {
                let node = NodeId(index as u32);
                let is_free = !&seen.disabled;
                any.push(m.g.there(node) & is_free & !front_of(m, node).possibly);
            }
        }
        Formula::or(any)
    }
}

/// The function of a service that `payments.charge` is, as a value.
fn method_of(m: &Machine<'_>, value: &Value) -> Option<FuncId> {
    let Value::Func(func) = value else {
        return None;
    };
    let Function::Closure(id, ..) = &**func else {
        return None;
    };
    let mut services = m.program.services.iter();
    if services.any(|service| service.methods.contains(id)) {
        return Some(*id);
    }
    // `cents => payments.charge(cents)` is the same function.
    let FuncBody::Expr(mut body) = m.program.funcs[*id].body.clone() else {
        return None;
    };
    loop {
        body = match body.kind {
            ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => *value,
            ExprKind::Await(value) => *value,
            ExprKind::CallService(service, method, _) => {
                return Some(m.program.services[service].methods[method as usize]);
            }
            _ => return None,
        };
    }
}

/// Whether a statement about turns is only about those that start in a state: `exists t in self.transitions { t.from == s && … }`.
fn is_tied(q: &Quantifier, turn: LocalId, frame: &Frame, state: u32) -> bool {
    let is_from = |e: &Expr| {
        matches!(&e.kind, ExprKind::SpecAttr(of, name)
            if name.as_str() == "from" && matches!(of.kind, ExprKind::Local(id) if id == turn))
    };
    let time_of = |id: LocalId| match frame.locals.get(id.0 as usize) {
        Some(Some(Value::Time(time))) => Some(*time),
        _ => None,
    };
    let is_state = |e: &Expr| match &e.kind {
        ExprKind::Local(id) => time_of(*id) == Some(Time::State(state)),
        ExprKind::SpecAttr(of, name) => {
            let end = if state == BEFORE { "from" } else { "to" };
            name.as_str() == end
                && matches!(of.kind, ExprKind::Local(id) if time_of(id) == Some(Time::Transition(0)))
        }
        _ => false,
    };
    let ties = |e: &Expr, op: BinaryOp| match &e.kind {
        ExprKind::Binary(found, a, b) => {
            *found == op && ((is_from(a) && is_state(b)) || (is_from(b) && is_state(a)))
        }
        _ => false,
    };
    fn any(e: &Expr, all: bool, ties: &dyn Fn(&Expr) -> bool) -> bool {
        ties(e)
            || match &e.kind {
                ExprKind::And(a, b) if all => any(a, all, ties) || any(b, all, ties),
                ExprKind::Or(a, b) if !all => any(a, all, ties) || any(b, all, ties),
                ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => any(value, all, ties),
                _ => false,
            }
    }
    let same = |e: &Expr| ties(e, BinaryOp::Eq);
    let other = |e: &Expr| ties(e, BinaryOp::Ne);
    let by_filter = q.filter.as_ref().is_some_and(|f| any(f, true, &same));
    by_filter
        || if q.exists {
            any(&q.body, true, &same)
        } else {
            any(&q.body, false, &other)
        }
}

impl MoreFacts for Judge {
    fn fact(&self, m: &mut Machine<'_>, of: &Value, name: &str, _: TyId) -> Option<Value> {
        let time = |time| Some(Value::Time(time));
        match (of, name) {
            (Value::Time(Time::States), "states") => time(Time::States),
            (Value::Time(Time::States), "transitions") => time(Time::Transitions),
            (Value::Time(Time::Transition(0)), "from") => time(Time::State(BEFORE)),
            (Value::Time(Time::Transition(_)), "from") => time(Time::State(BEFORE_INNER)),
            (Value::Time(Time::Transition(0)), "to") => time(Time::State(AFTER)),
            (Value::Time(Time::Transition(_)), "to") => time(Time::State(AFTER_INNER)),
            (Value::Time(Time::Transition(turn)), "event") => {
                let turn = self.now.borrow().turns[*turn as usize]?;
                Some(Value::string(&self.turns[turn].event))
            }
            (Value::Time(state @ Time::State(_)), name) => {
                let comp = &m.program.comps[self.scope.instance().comp];
                let mut cells = comp.cells.iter_enumerated();
                let (cell, _) = cells.find(|(_, c)| c.block.is_none() && c.name == name)?;
                self.cell_in(m, *state, cell)
            }
            _ => None,
        }
    }

    fn relation(
        &self,
        m: &mut Machine<'_>,
        of: &Value,
        name: &str,
        args: &[Value],
        _: TyId,
    ) -> Option<Value> {
        match (of, name, args) {
            (Value::Time(Time::Transition(turn)), "calls", [func]) => {
                let func = m.settle(func);
                let method = method_of(m, &func)?;
                let turn = self.now.borrow().turns[*turn as usize]?;
                let calls = self.turns[turn].calls.iter();
                let calls = calls.filter(|(id, _)| *id == method);
                Some(Value::Bool(Formula::or(calls.map(|(_, w)| w.clone()))))
            }
            (Value::Time(Time::State(state)), "handles", [event]) => {
                let event = m.text(event);
                let event = event.as_const()?.to_owned();
                let holds = self.as_before(m, *state, |m| self.handles(m, &event));
                Some(Value::Bool(match *state {
                    BEFORE | BEFORE_INNER => holds,
                    state => self.atom(m, state, AtomKind::Is(holds)),
                }))
            }
            _ => None,
        }
    }

    fn cell_in(&self, m: &mut Machine<'_>, state: Time, cell: CellId) -> Option<Value> {
        let Time::State(state) = state else {
            return None;
        };
        let moment = self.now.borrow().states[state as usize].clone()?;
        Some(m.at_moment(&moment, |m| m.cell(&self.scope, cell)))
    }

    /// States are the same if all cells that change have the same values in them.
    fn is_same_time(&self, m: &mut Machine<'_>, a: Time, b: Time) -> Option<Formula> {
        let (Time::State(_), Time::State(_)) = (a, b) else {
            return None;
        };
        let comp = &m.program.comps[self.scope.instance().comp];
        let mut all = Vec::new();
        for (id, cell) in comp.cells.iter_enumerated() {
            if matches!(cell.kind, CellKind::State(_) | CellKind::Async { .. }) {
                let (x, y) = (self.cell_in(m, a, id)?, self.cell_in(m, b, id)?);
                all.push(m.equal(&x, &y));
            }
        }
        Some(Formula::and(all))
    }

    fn reaches(
        &self,
        m: &mut Machine<'_>,
        state: Time,
        later: &Expr,
        frame: &mut Frame,
    ) -> Option<Formula> {
        let Time::State(state) = state else {
            return None;
        };
        let goal = self.as_before(m, state, |m| m.on_side(None, |m| m.condition(later, frame)));
        Some(self.atom(m, state, AtomKind::Reaches(goal)))
    }

    fn quantifier(
        &self,
        m: &mut Machine<'_>,
        q: &Quantifier,
        domain: Time,
        frame: &mut Frame,
    ) -> Option<Formula> {
        let [name] = q.names[..] else {
            return None;
        };
        if domain != Time::Transitions {
            return None;
        }
        let from = [BEFORE, AFTER]
            .into_iter()
            .find(|state| is_tied(q, name, frame, *state))?;
        let side = m.side();
        let mut found = Vec::new();
        let (states, turns, outer) = {
            // The state that the turn starts from is the unknown one now. If that is what another turn leads to, nothing is known of the
            // state before that one.
            let mut now = self.now.borrow_mut();
            let old = (now.states.clone(), now.turns, now.is_inside);
            now.is_inside = true;
            now.states[BEFORE_INNER as usize] = Some(Moment::default());
            if from == AFTER {
                now.states[BEFORE as usize] = None;
                now.states[AFTER as usize] = Some(Moment::default());
                now.turns[0] = None;
            }
            old
        };
        let issues = m.issues.len();
        for (index, turn) in self.turns.iter().enumerate() {
            if turn.is_start {
                continue;
            }
            {
                let mut now = self.now.borrow_mut();
                now.states[AFTER_INNER as usize] = Some(turn.after.clone());
                now.turns[1] = Some(index);
            }
            frame.set(name, Value::Time(Time::Transition(1)));
            let when = m.on_side(None, |m| {
                let mut when = match &q.filter {
                    Some(filter) => m.condition(filter, frame),
                    None => Formula::TRUE,
                };
                let body = m.under(&when, |m| m.condition(&q.body, frame));
                when = when & if q.exists { body } else { !body };
                when
            });
            if !is_false(&when) {
                found.push((index, when));
            }
        }
        {
            let mut now = self.now.borrow_mut();
            (now.states, now.turns, now.is_inside) = (states, turns, outer);
        }
        if m.issues[issues..]
            .iter()
            .any(|issue| matches!(issue.kind, IssueKind::Stop(_)))
        {
            // Its code could stop, but only for turns that are possible.
            m.issues.truncate(issues);
            return None;
        }
        // It stands for "there is a turn", also for `forall`: there is none that isn't like that.
        m.set_side(side.map(|side| side == q.exists));
        let exists = self.atom(m, from, AtomKind::Next(found));
        m.set_side(side);
        Some(if q.exists { exists } else { !exists })
    }
}
