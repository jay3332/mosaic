//! Decides statements about states and turns.

use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{Code, Expr, ExprKind, FuncBody, LocalId, Program, Quantifier, Ty, UnaryOp};
use mosaic_solver::{Formula, Outcome, Rational};

use super::certain::Goal;
use super::follow::{Code as Any, finds};
use super::graph::Explored;
use super::judge::{AFTER, Atom, AtomKind, BEFORE, Judge};
use super::turns::Cause;
use crate::answer::{Reason, Why};
use crate::exec::{Frame, Issue, IssueKind};
use crate::math::is_false;
use crate::value::{Time, Value};

/// How deep functions are looked into for statements about states.
const DEEPEST: usize = 16;

/// The most reasons that are kept.
const MOST_REASONS: usize = 4;

/// Whether a statement holds.
#[derive(Debug)]
pub(super) enum Truth {
    Yes,
    No,
    /// The graph alone doesn't say.
    Maybe(Maybe),
}

/// What is known about a statement that the graph doesn't decide.
#[derive(Default, Debug)]
pub(super) struct Maybe {
    pub reasons: Vec<Reason>,
    /// Places in the graph. A run that gets to one of them decides the statement.
    pub spots: Vec<Spot>,
    /// What such a run says about it.
    pub shows: bool,
}

/// A place in the graph where something about a state or a turn holds.
#[derive(Clone, Debug)]
pub(super) struct Spot {
    /// The class of the state, or of the state before the turn.
    pub class: usize,
    pub turn: Option<usize>,
    /// What holds there.
    pub holds: Formula,
    /// What is known there about the graph.
    pub known: Vec<Formula>,
    /// How the turn ends, if that matters.
    pub outcome: Option<usize>,
    /// The statement is wrong because something can come next.
    pub next: Option<Next>,
    /// What the statement calls the state or turn.
    pub name: Option<Symbol>,
    /// The quantifier that this is about.
    pub span: Span,
    /// What it says about each.
    pub body: Span,
}

impl Spot {
    /// Any state of a class.
    pub fn of(class: usize, statement: &Expr) -> Self {
        Self {
            class,
            turn: None,
            holds: Formula::TRUE,
            known: Vec::new(),
            outcome: None,
            next: None,
            name: None,
            span: statement.span,
            body: statement.span,
        }
    }
}

/// What can come next, for sure.
#[derive(Clone, Debug)]
pub(super) struct Next {
    /// The class of the state that it starts from.
    pub class: usize,
    /// One of these turns, each with what has to hold.
    pub turns: Vec<(usize, Formula)>,
}

/// What is known about an atom in every class.
struct Known {
    atom: Atom,
    surely: Vec<bool>,
    perhaps: Vec<bool>,
}

/// A part of a statement about each state, or about each turn like one.
struct About<'s> {
    turn: Option<usize>,
    holds: &'s Formula,
    /// The model doesn't follow the code of the statement.
    outside: &'s Formula,
    known: &'s [Known],
    /// What the statement calls it.
    name: Option<Symbol>,
    span: Span,
    body: Span,
}

impl About<'_> {
    fn at(
        &self,
        class: usize,
        holds: Formula,
        known: Vec<Formula>,
        outcome: Option<usize>,
    ) -> Spot {
        Spot {
            class,
            turn: self.turn,
            holds,
            known,
            outcome,
            next: None,
            name: self.name,
            span: self.span,
            body: self.body,
        }
    }

    /// What can surely come after the state, or after the turn, and shouldn't.
    fn next(&self, class: usize) -> Option<Next> {
        let last = if self.turn.is_some() { AFTER } else { BEFORE };
        let mut known = self.known.iter();
        known.find_map(|known| match &known.atom.kind {
            AtomKind::Next(turns)
                if known.atom.at == last
                    && known.surely[class]
                    && known.atom.good == Some(false) =>
            {
                let turns = turns.clone();
                Some(Next { class, turns })
            }
            _ => None,
        })
    }
}

/// Decides statements with a graph.
pub(super) struct Decider<'a, 'p> {
    pub explored: &'a mut Explored<'p>,
    judge: Rc<Judge>,
    slack: Rational,
    /// What the locals of the statement are called, and those of functions that it calls, innermost last.
    names: Vec<Vec<Symbol>>,
}

/// Whether code looks at the component as it is now. A statement about all states has no such state, and it isn't one of them either.
fn looks_at_now(program: &Program, code: &Expr) -> bool {
    finds(program, Any::Expr(code), &|_, e| match &e.kind {
        ExprKind::Cell(_) | ExprKind::ServiceCell(..) | ExprKind::Token(_) => true,
        ExprKind::SpecAttr(of, name) => {
            matches!(of.kind, ExprKind::SpecSelf) && !is_time(name.as_str())
        }
        ExprKind::SpecCall(of, ..) => matches!(of.kind, ExprKind::SpecSelf),
        _ => false,
    })
}

fn is_time(fact: &str) -> bool {
    matches!(fact, "states" | "transitions")
}

/// Whether a statement is about states or turns.
pub(crate) fn is_about_states(program: &Program, code: &Expr) -> bool {
    finds(program, Any::Expr(code), &|_, e| {
        matches!(&e.kind, ExprKind::SpecStateIs(..))
            || matches!(&e.kind, ExprKind::SpecAttr(_, name) if is_time(name.as_str()))
    })
}

impl<'a, 'p> Decider<'a, 'p> {
    pub fn new(explored: &'a mut Explored<'p>, slack: Rational) -> Self {
        let judge = Rc::new(Judge::new(&explored.turns));
        let m = explored.m();
        m.forget_written();
        m.more_facts = Some(judge.clone());
        Self {
            explored,
            judge,
            slack,
            names: Vec::new(),
        }
    }

    /// Decides a statement.
    pub fn statement(&mut self, statement: &Code) -> Truth {
        let scope = self.explored.turns.case.scope.clone();
        let mut frame = Frame::new(&statement.locals, Some(scope));
        self.names = vec![statement.locals.iter().map(|local| local.name).collect()];
        self.truth(&statement.expr, &mut frame, 0)
    }

    fn truth(&mut self, e: &Expr, frame: &mut Frame, depth: usize) -> Truth {
        let program = self.explored.m().program;
        if depth > DEEPEST || !is_about_states(program, e) {
            return self.plain(e, frame);
        }
        match &e.kind {
            ExprKind::And(a, b) => {
                let a = self.truth(a, frame, depth + 1);
                if matches!(a, Truth::No) {
                    return a;
                }
                both(a, self.truth(b, frame, depth + 1))
            }
            ExprKind::Or(a, b) => {
                let a = self.truth(a, frame, depth + 1);
                if matches!(a, Truth::Yes) {
                    return a;
                }
                not(both(not(a), not(self.truth(b, frame, depth + 1))))
            }
            ExprKind::Unary(UnaryOp::Not, a) => not(self.truth(a, frame, depth + 1)),
            ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => {
                self.truth(value, frame, depth + 1)
            }
            ExprKind::Call(func, _, args) => {
                let func = &program.funcs[*func];
                let FuncBody::Expr(body) = &func.body else {
                    return self.plain(e, frame);
                };
                if args.iter().any(|arg| looks_at_now(program, arg)) {
                    return Truth::about_now(e.span);
                }
                let mut inner = Frame::new(&func.locals, frame.scope.clone());
                for (index, arg) in args.iter().enumerate() {
                    let value = match self.is_component(arg) {
                        // `self` is only asked for its states.
                        true => Value::Time(Time::States),
                        false => self.explored.m().expr(arg, frame),
                    };
                    inner.set(LocalId(index as u32), value);
                }
                self.names
                    .push(func.locals.iter().map(|local| local.name).collect());
                let truth = self.truth(body, &mut inner, depth + 1);
                self.names.pop();
                truth
            }
            ExprKind::Quantifier(q) => self.quantifier(q, e, frame),
            _ => self.plain(e, frame),
        }
    }

    fn is_component(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::SpecSelf)
    }

    /// Something that isn't about states by itself. It holds if it does in every state.
    fn plain(&mut self, e: &Expr, frame: &mut Frame) -> Truth {
        self.judge.look_at(None);
        let (holds, outside) = self.evaluate(|m| m.expr(e, frame));
        self.judge.take_atoms();
        let classes = self.explored.is_reachable();
        if is_false(&outside) && self.explored.always(vec![classes], &holds) {
            return Truth::Yes;
        }
        let why = "a condition that is only true in some states".into();
        Truth::unknown(vec![Reason {
            span: e.span,
            why: Why::Loose(why),
        }])
    }

    /// Evaluates a part of a statement: when it holds, and when it does something that the model doesn't follow.
    fn evaluate(
        &mut self,
        f: impl FnOnce(&mut crate::exec::Machine<'p>) -> Value,
    ) -> (Formula, Formula) {
        let slack = self.slack.clone();
        let m = self.explored.m();
        m.reset_steps();
        m.forget_written();
        let ((holds, _), issues) = m.isolated(|m| m.judge(&slack, f));
        let when = |stops: bool| {
            let these = issues
                .iter()
                .filter(|issue| matches!(issue.kind, IssueKind::Stop(_)) == stops);
            Formula::or(these.map(|issue: &Issue| issue.when.clone()))
        };
        (holds & !when(true), when(false))
    }

    /// `forall` or `exists` over states or turns.
    fn quantifier(&mut self, q: &Quantifier, e: &Expr, frame: &mut Frame) -> Truth {
        let m = self.explored.m();
        let about = match m.program.types.get(q.domain.ty) {
            Ty::List(item) | Ty::Set(item) => m.program.types.get(*item).clone(),
            _ => Ty::Error,
        };
        let ([name], Ty::StateRef(_) | Ty::TransitionRef(_)) = (&q.names[..], &about) else {
            return self.plain(e, frame);
        };
        let mut parts = q.filter.iter().chain([&q.body]);
        if parts.any(|part| looks_at_now(m.program, part)) {
            return Truth::about_now(e.span);
        }
        let turns: Vec<Option<usize>> = if matches!(about, Ty::StateRef(_)) {
            vec![None]
        } else {
            let turns = self.explored.turns.all.iter().enumerate();
            let turns = turns.filter(|(_, turn)| turn.cause != Cause::Start);
            turns.map(|(index, _)| Some(index)).collect()
        };
        // For `exists`, that none is like that.
        let mut all = Truth::Yes;
        for turn in turns {
            self.judge.look_at(turn);
            let time = match turn {
                None => Time::State(BEFORE),
                Some(_) => Time::Transition(0),
            };
            frame.set(*name, Value::Time(time));
            let (holds, outside) = self.evaluate(|m| {
                let mut is_one = Formula::TRUE;
                if let Some(filter) = &q.filter {
                    is_one = m.on_side(Some(q.exists), |m| m.condition(filter, frame));
                }
                // Its code only runs for those that it is about.
                let body = m.under(&is_one, |m| {
                    m.on_side(Some(true), |m| m.condition(&q.body, frame))
                });
                Value::Bool(if q.exists {
                    is_one & body
                } else {
                    is_one.implies(body)
                })
            });
            let atoms = self.judge.take_atoms();
            let known: Vec<Known> = atoms.into_iter().map(|atom| self.find_out(atom)).collect();
            let about = About {
                turn,
                holds: &holds,
                outside: &outside,
                known: &known,
                name: self
                    .names
                    .last()
                    .and_then(|names| names.get(name.0 as usize).copied()),
                span: e.span,
                body: q.body.span,
            };
            let this = if q.exists {
                self.none(&about)
            } else {
                self.each(&about)
            };
            all = both(all, this);
        }
        let open = self.explored.open.clone();
        if !open.is_empty()
            && let Truth::Yes = all
        {
            all = Truth::unknown(open);
        }
        if q.exists { not(all) } else { all }
    }

    /// Whether something holds in each state, or each turn like this one.
    fn each(&mut self, about: &About<'_>) -> Truth {
        let About {
            turn,
            holds,
            outside,
            known,
            span,
            ..
        } = *about;
        let mut spots = Vec::new();
        let mut reasons = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (class, outcome) in self.places(turn, known) {
            let next = outcome.map(|edge| self.explored.edges[edge].to);
            let (facts, unknown) = self.facts(known, class, next);
            let options = self.explored.classes[class].options.clone();
            let result = outcome.map(|edge| self.explored.edges[edge].outcome);
            if !seen.insert((options, result, format!("{facts:?}"))) {
                continue;
            }
            let place = self.place(class, turn, result);
            let solver = &mut self.explored.m().g.cx.solver;
            solver.push();
            for fact in place.into_iter().chain(facts.clone()) {
                solver.assert(fact);
            }
            let mut answer = self.explored.m().g.cx.ask(&(holds.clone() & !outside));
            if matches!(answer, Outcome::Sat(_)) {
                let solver = &mut self.explored.m().g.cx.solver;
                // Is it wrong whatever isn't known about the graph?
                for (atom, good) in &unknown {
                    match good {
                        Some(true) => drop(solver.assert(atom.clone())),
                        Some(false) => drop(solver.assert(!atom)),
                        None => {}
                    }
                }
                answer = solver.prove(&(holds.clone() | outside));
                let is_sure = unknown.iter().all(|(_, good)| good.is_some());
                if matches!(answer, Outcome::Sat(_)) && is_sure {
                    let mut known = facts;
                    known.extend(unknown.iter().map(|(atom, good)| {
                        if *good == Some(true) {
                            atom.clone()
                        } else {
                            !atom
                        }
                    }));
                    let mut spot = about.at(class, !holds, known, result);
                    spot.next = about.next(next.unwrap_or(class));
                    spots.push(spot);
                } else {
                    reasons.extend(self.why_unknown(about, class, next));
                }
            } else if matches!(answer, Outcome::Unknown(_)) {
                reasons.push(Reason {
                    span,
                    why: Why::TooHard,
                });
            }
            self.explored.m().g.cx.solver.pop();
        }
        if spots.is_empty() && reasons.is_empty() {
            return Truth::Yes;
        }
        reasons.dedup();
        reasons.truncate(MOST_REASONS);
        Truth::Maybe(Maybe {
            reasons,
            spots,
            shows: false,
        })
    }

    /// Whether something holds in no state, or in no turn like this one.
    fn none(&mut self, about: &About<'_>) -> Truth {
        let About {
            turn,
            holds,
            outside,
            known,
            ..
        } = *about;
        let mut spots = Vec::new();
        for (class, outcome) in self.places(turn, known) {
            let next = outcome.map(|edge| self.explored.edges[edge].to);
            let (facts, unknown) = self.facts(known, class, next);
            let result = outcome.map(|edge| self.explored.edges[edge].outcome);
            let mut place = self.place(class, turn, result);
            place.extend(facts.clone());
            if self
                .explored
                .always(place.clone(), &!(holds.clone() | outside))
            {
                continue;
            }
            let surely = holds.clone() & !outside;
            if turn.is_none()
                && next.is_none()
                && unknown.is_empty()
                && self.explored.starts.len() == 1
                && self.explored.always(place, &surely)
            {
                // Every state of this class will do. Does each run surely get there?
                let mut goal = vec![false; self.explored.classes.len()];
                goal[class] = true;
                let start = self.explored.starts[0];
                if self.explored.surely_leading_to(&goal)[start] {
                    return Truth::No;
                }
            }
            spots.push(about.at(class, surely, facts, result));
        }
        if spots.is_empty() {
            return Truth::Yes;
        }
        Truth::Maybe(Maybe {
            reasons: Vec::new(),
            spots,
            shows: false,
        })
    }

    /// Where to look: each class, and each edge of the turn if it matters where it leads.
    fn places(&self, turn: Option<usize>, known: &[Known]) -> Vec<(usize, Option<usize>)> {
        let explored = &self.explored;
        let classes = 0..explored.classes.len();
        let Some(turn) = turn else {
            return classes.map(|class| (class, None)).collect();
        };
        if known.iter().any(|known| known.atom.at == AFTER) {
            let edges = explored.edges.iter().enumerate();
            let edges = edges.filter(|(_, edge)| edge.turn == turn);
            return edges.map(|(id, edge)| (edge.from, Some(id))).collect();
        }
        let has = |class: &usize| {
            let mut edges = explored.out[*class].iter();
            edges.any(|edge| explored.edges[*edge].turn == turn)
        };
        classes.filter(has).map(|class| (class, None)).collect()
    }

    /// What holds in a class, and when a turn happens in it.
    fn place(&self, class: usize, turn: Option<usize>, outcome: Option<usize>) -> Vec<Formula> {
        let explored = &self.explored;
        let mut all = vec![explored.is_in(&explored.classes[class].options)];
        if let Some(turn) = turn {
            all.extend(explored.happens(turn));
            if let Some(outcome) = outcome {
                all.push(explored.has_outcome(turn, &explored.outcomes[outcome]));
            }
        }
        all
    }

    /// What is known about atoms in a class, and those of which nothing is.
    fn facts(
        &self,
        known: &[Known],
        class: usize,
        next: Option<usize>,
    ) -> (Vec<Formula>, Vec<(Formula, Option<bool>)>) {
        let mut facts = Vec::new();
        let mut unknown = Vec::new();
        for Known {
            atom,
            surely,
            perhaps,
        } in known
        {
            let class = if atom.at == BEFORE { Some(class) } else { next };
            match class {
                Some(class) if surely[class] => facts.push(atom.holds.clone()),
                Some(class) if !perhaps[class] => facts.push(!&atom.holds),
                _ => unknown.push((atom.holds.clone(), atom.good)),
            }
        }
        (facts, unknown)
    }

    fn why_unknown(&self, about: &About<'_>, class: usize, next: Option<usize>) -> Vec<Reason> {
        let mut all = Vec::new();
        // Loops and functions of works that may never arrive.
        let mut endless: Vec<Span> = Vec::new();
        for known in about.known {
            let class = if known.atom.at == BEFORE {
                Some(class)
            } else {
                next
            };
            if class.is_none_or(|class| !known.surely[class] && known.perhaps[class]) {
                let what = match known.atom.kind {
                    AtomKind::Reaches(_) => "a way that isn't there in every state like this",
                    AtomKind::Next(_) => "a step that isn't possible in every state like this",
                    _ => "what a later state is like",
                };
                all.push(Why::Loose(what.into()));
                let follow = self.explored.turns.follow.clone();
                let log = follow.0.borrow();
                endless.extend(log.points.iter().filter_map(|point| point.endless));
            }
        }
        if !is_false(about.outside) {
            all.push(Why::Outside("a part of the statement".into()));
        }
        if all.is_empty() {
            all.push(Why::Loose("a state that may not be possible".into()));
        }
        endless.dedup();
        let loops = endless.into_iter().map(|span| Reason {
            span,
            why: Why::Loose("whether this ever ends in the background".into()),
        });
        let span = about.span;
        let others = all.into_iter().map(|why| Reason { span, why });
        loops.chain(others).collect()
    }

    /// Finds out in which classes an atom holds.
    fn find_out(&mut self, atom: Atom) -> Known {
        let count = self.explored.classes.len();
        let is_open = !self.explored.open.is_empty();
        let mut surely = vec![false; count];
        let mut perhaps = vec![true; count];
        match &atom.kind {
            AtomKind::Unknown => {}
            AtomKind::Is(holds) => {
                for class in 0..count {
                    (surely[class], perhaps[class]) = self.in_class(class, holds);
                }
            }
            AtomKind::Reaches(goal) => {
                for class in 0..count {
                    (surely[class], perhaps[class]) = self.in_class(class, goal);
                }
                surely = self.explored.surely_leading_to(&surely);
                perhaps = if is_open {
                    vec![true; count]
                } else {
                    self.explored.leading_to(&perhaps)
                };
            }
            AtomKind::Next(turns) => {
                for class in 0..count {
                    let known = self.has_next(class, turns);
                    surely[class] = known.0;
                    perhaps[class] = known.1 || is_open;
                }
            }
        }
        Known {
            atom,
            surely,
            perhaps,
        }
    }

    /// Whether something holds in all states of a class, and in any.
    fn in_class(&mut self, class: usize, holds: &Formula) -> (bool, bool) {
        let place = self.place(class, None, None);
        if self.explored.always(place.clone(), holds) {
            return (true, true);
        }
        (false, !self.explored.always(place, &!holds))
    }

    /// Whether there is a next turn like this from all states of a class, and from any.
    fn has_next(&mut self, class: usize, turns: &[(usize, Formula)]) -> (bool, bool) {
        let here = self.explored.classes[class].clone();
        let mut possible = false;
        for (turn, like) in turns {
            if !self.explored.may_happen(&here, *turn) {
                continue;
            }
            let place = self.place(class, Some(*turn), None);
            if !self.explored.always(place, &!like) {
                possible = true;
                break;
            }
        }
        if !possible {
            return (false, false);
        }
        (self.explored.surely_leads(class, &Goal::Next(turns)), true)
    }
}

impl Truth {
    fn about_now(span: Span) -> Self {
        let why = "how a state or turn compares with the component at another time".into();
        Self::unknown(vec![Reason {
            span,
            why: Why::Loose(why),
        }])
    }

    fn unknown(reasons: Vec<Reason>) -> Self {
        Self::Maybe(Maybe {
            reasons,
            ..Maybe::default()
        })
    }
}

/// Whether both hold.
fn both(a: Truth, b: Truth) -> Truth {
    match (a, b) {
        (Truth::Yes, other) | (other, Truth::Yes) => other,
        (Truth::No, _) | (_, Truth::No) => Truth::No,
        (Truth::Maybe(a), Truth::Maybe(b)) => {
            let mut all = Maybe::default();
            for one in [a, b] {
                all.reasons.extend(one.reasons);
                // That one of them holds says nothing about both.
                if !one.shows {
                    all.spots.extend(one.spots);
                }
            }
            all.reasons.dedup();
            all.reasons.truncate(MOST_REASONS);
            Truth::Maybe(all)
        }
    }
}

fn not(truth: Truth) -> Truth {
    match truth {
        Truth::Yes => Truth::No,
        Truth::No => Truth::Yes,
        Truth::Maybe(maybe) => Truth::Maybe(Maybe {
            shows: !maybe.shows,
            ..maybe
        }),
    }
}
