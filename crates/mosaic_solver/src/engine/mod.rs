//! The search: conflict-driven clause learning over propositions, with the simplex method deciding which linear
//! inequalities can hold together.

mod analyze;
mod clauses;
mod encode;
mod integer;
mod log;
mod order;
mod propagate;

use std::sync::Arc;

use crate::delta::Delta;
use crate::formula::Formula;
use crate::index::Index;
use crate::literal::Lit;
use crate::model::Model;
use crate::rational::Rational;
use crate::simplex::{Lowest, Quantity, Side, Simplex};
use crate::term::{BoolVar, Var};
use crate::vars::Vars;
use clauses::{ClauseId, Clauses};
use log::Log;
use order::Order;

/// Conflicts between restarts, times the Luby sequence.
const RESTART_UNIT: u32 = 64;
/// Conflicts per question after which the search stops caring about what is relevant.
const FOCUSED_CONFLICTS: u32 = 200;
/// Derived clauses kept before some are forgotten.
const LEARNED_LIMIT: usize = 2000;

/// An upper limit of a quantity.
#[derive(Clone, Debug)]
struct Limit {
    quantity: Quantity,
    bound: Rational,
    /// `<` rather than `<=`.
    strict: bool,
    /// Propositions with the next lower and higher limits of the same quantity.
    lower: u32,
    higher: u32,
}

const NONE: u32 = u32::MAX;

/// What a proposition says.
#[derive(Clone, Debug)]
enum PropKind {
    Linear(Limit),
    Bool(BoolVar),
    /// Stands for part of a formula.
    Part(Formula),
}

/// Something that is true or false.
#[derive(Clone)]
struct Prop {
    kind: PropKind,
    /// How many decisions came before it got its value.
    level: u32,
    reason: Reason,
    /// Position in the trail.
    position: u32,
    /// The value it had last.
    phase: bool,
    /// The value it is taken to have as long as nothing assigns one. Has no meaning for comparisons.
    default: bool,
    /// The first given clause that relies on the default.
    relied_on: u32,
    /// Scratch space for conflict analysis.
    mark: bool,
    /// For [`PropKind::Part`]: whether the clauses exist by which the proposition, or its negation, implies the same
    /// of the formula.
    defined: [bool; 2],
}

/// What a [`Quantity`] stands for.
#[derive(Clone)]
struct Sum {
    /// In canonical form: with coprime whole coefficients, of which the first is positive.
    parts: Arc<[(Var, Rational)]>,
    /// Whether it is always whole.
    whole: bool,
    /// The proposition with its lowest limit.
    lowest: u32,
}

/// Why a proposition has its value.
#[derive(Clone, Copy, Debug)]
enum Reason {
    Decision,
    /// It is the first literal in this clause that could still hold.
    Clause(ClauseId),
    /// The same for the clause derived by this step of the log.
    Step(u32),
    /// This literal limits the same quantity more tightly.
    Implied(Lit),
}

/// Where a decision level starts.
#[derive(Clone, Copy)]
struct Level {
    trail: usize,
    bounds: usize,
    satisfied: usize,
}

/// What [`Engine::hold_whole`] has to take back.
pub(crate) struct Held(usize);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Sat,
    /// The last step of the refutation.
    Unsat(u32),
    /// Out of steps.
    Limit,
}

/// The state of a search, which can be extended with more formulas and cloned to try alternatives.
#[derive(Clone, Default)]
pub(crate) struct Engine {
    simplex: Simplex,
    clauses: Clauses,
    log: Log,
    order: Order,

    props: Vec<Prop>,
    /// The value of each proposition, separate because propagation looks at little else.
    values: Vec<Option<bool>>,
    sums: Vec<Sum>,
    /// By number variable.
    quantities: Vec<Option<Quantity>>,
    /// By boolean variable.
    bools: Vec<u32>,
    /// Quantities by the sum they stand for.
    sum_index: Index,
    /// Propositions by the address of the formula they stand for.
    part_index: Index,
    /// Variables whose bounds and definitions haven't been stated yet.
    pending: Vec<Var>,
    /// Lists that were clauses and can be used again.
    spare: Vec<Vec<Lit>>,

    trail: Vec<Lit>,
    decisions: Vec<Level>,
    /// How much of the trail clauses, and the simplex method, have seen.
    propagated: usize,
    bounded: usize,

    /// How many clauses at the start are known to be satisfied.
    satisfied: usize,

    /// A step that derives the empty clause.
    refuted: Option<u32>,
    /// What to decide next, for branching on a whole number.
    branch: Option<Lit>,
    /// Integer cuts and branches so far.
    cuts: u32,
    branches: u32,
    conflicts: u32,
    work: u64,
}

impl Engine {
    /// Steps taken so far.
    pub(crate) fn work(&self) -> u64 {
        self.work + self.simplex.work
    }

    /// About how many steps it takes to copy it.
    pub(crate) fn copy_work(&self) -> u64 {
        (self.simplex.cell_count() / 8 + self.props.len() + self.sums.len()) as u64
    }

    fn value(&self, literal: Lit) -> Option<bool> {
        self.values[literal.prop()].map(|value| value == literal.is_positive())
    }

    fn level(&self) -> u32 {
        self.decisions.len() as u32
    }

    fn add_prop(&mut self, kind: PropKind, default: bool) -> u32 {
        let prop = self.props.len() as u32;
        self.props.push(Prop {
            kind,
            level: 0,
            reason: Reason::Decision,
            position: 0,
            phase: default,
            default,
            relied_on: NONE,
            mark: false,
            defined: [false; 2],
        });
        self.values.push(None);
        self.clauses.add_prop();
        self.order.add();
        prop
    }

    fn assign(&mut self, literal: Lit, reason: Reason) {
        debug_assert_eq!(self.value(literal), None);
        let level = self.level();
        self.values[literal.prop()] = Some(literal.is_positive());
        let prop = &mut self.props[literal.prop()];
        prop.level = level;
        prop.reason = reason;
        prop.position = self.trail.len() as u32;
        self.trail.push(literal);
        if literal.is_positive() != prop.default {
            self.satisfied = self.satisfied.min(prop.relied_on as usize);
        }
    }

    fn decide(&mut self, literal: Lit) {
        self.decisions.push(Level {
            trail: self.trail.len(),
            bounds: self.simplex.mark(),
            satisfied: self.satisfied,
        });
        self.assign(literal, Reason::Decision);
    }

    /// Takes back every decision after the first `level` ones.
    fn backtrack(&mut self, level: u32) {
        if level >= self.level() {
            return;
        }
        let start = self.decisions[level as usize];
        for literal in self.trail.drain(start.trail..).rev() {
            let prop = literal.prop();
            self.values[prop] = None;
            self.props[prop].phase = literal.is_positive();
            self.order.insert(prop as u32);
        }
        self.decisions.truncate(level as usize);
        self.simplex.undo_to(start.bounds);
        self.propagated = self.propagated.min(start.trail);
        self.bounded = self.bounded.min(start.trail);
        self.satisfied = start.satisfied;
    }

    /// The next decision, or `None` if none is needed: every clause has a literal that holds.
    fn pick(&mut self, focused: bool) -> Option<Lit> {
        if let Some(branch) = self
            .branch
            .take()
            .filter(|branch| self.value(*branch).is_none())
        {
            return Some(branch);
        }
        if focused {
            return self.pick_relevant();
        }
        loop {
            let prop = self.order.pop()?;
            if self.values[prop as usize].is_some() {
                continue;
            }
            let positive = match &self.props[prop as usize].kind {
                PropKind::Linear(limit) => self.holds_now(limit),
                _ => self.props[prop as usize].phase,
            };
            return Some(Lit::new(prop, positive));
        }
    }

    /// Whether the current values respect a limit. Deciding it that way never makes them infeasible.
    fn holds_now(&self, limit: &Limit) -> bool {
        *self.simplex.value(limit.quantity) <= limit.upper()
    }

    /// A literal of the first given clause that isn't satisfied yet. Derived clauses follow from those.
    fn pick_relevant(&mut self) -> Option<Lit> {
        let is_satisfied = |literal: &Lit| match self.values[literal.prop()] {
            Some(value) => value == literal.is_positive(),
            None => {
                self.props[literal.prop()].default == literal.is_positive()
                    && !matches!(self.props[literal.prop()].kind, PropKind::Linear(_))
            }
        };
        for (number, clause) in self.clauses.given_from(self.satisfied) {
            self.work += 1;
            if clause.iter().any(is_satisfied) {
                self.satisfied = number + 1;
                continue;
            }
            let open = || {
                clause
                    .iter()
                    .filter(|literal| self.values[literal.prop()].is_none())
            };
            let holds = |literal: &&Lit| match &self.props[literal.prop()].kind {
                PropKind::Linear(limit) => self.holds_now(limit) == literal.is_positive(),
                _ => false,
            };
            let found = open().find(holds).or_else(|| {
                open().reduce(|best, other| {
                    let is_better =
                        self.order.activity(other.prop()) > self.order.activity(best.prop());
                    if is_better { other } else { best }
                })
            });
            return Some(*found.expect("propagation finds clauses in which nothing can hold"));
        }
        None
    }

    /// Looks for values that satisfy everything asserted, until [`work`](Self::work) reaches `limit`.
    pub(crate) fn solve(&mut self, vars: &Vars, limit: u64) -> Status {
        self.backtrack(0);
        self.branch = None;
        let mut restarts = 1;
        let hard = self.conflicts + FOCUSED_CONFLICTS;
        let mut next_restart = self.conflicts + RESTART_UNIT;
        loop {
            if let Some(step) = self.refuted {
                return Status::Unsat(step);
            }
            if self.work() >= limit {
                return Status::Limit;
            }
            self.simplex.limit = limit - self.work;
            match self.propagate() {
                Err(propagate::Stop::Limit) => return Status::Limit,
                Err(propagate::Stop::Conflict(step)) => {
                    self.conflicts += 1;
                    self.learn_from(step);
                }
                Ok(()) if self.conflicts >= next_restart => {
                    self.backtrack(0);
                    restarts += 1;
                    next_restart = self.conflicts + RESTART_UNIT * luby(restarts);
                    if self.clauses.learned() > LEARNED_LIMIT + self.conflicts as usize / 8 {
                        self.forget_clauses();
                    }
                }
                Ok(()) => match self.pick(self.conflicts < hard) {
                    Some(literal) => self.decide(literal),
                    None if self.make_whole(vars) => return Status::Sat,
                    None => {}
                },
            }
        }
    }

    /// Finds what follows without any decision, so that clones of this state start from there.
    pub(crate) fn settle(&mut self, limit: u64) {
        self.backtrack(0);
        if self.refuted.is_some() || self.work() >= limit {
            return;
        }
        self.simplex.limit = limit - self.work;
        if let Err(propagate::Stop::Conflict(step)) = self.propagate() {
            self.learn_from(step);
        }
    }

    fn forget_clauses(&mut self) {
        debug_assert_eq!(self.level(), 0);
        for literal in &self.trail {
            if let Reason::Clause(clause) = self.props[literal.prop()].reason {
                self.props[literal.prop()].reason = Reason::Step(self.clauses.step(clause));
            }
        }
        self.clauses.forget();
        // Clauses have new positions.
        self.satisfied = 0;
        for prop in &mut self.props {
            prop.relied_on = NONE;
        }
        for (number, clause) in self.clauses.given_from(0) {
            note_reliance(&mut self.props, number, clause);
        }
    }

    /// After [`Status::Sat`]: lowers a quantity as far as the current choices allow. `None` if out of steps.
    pub(crate) fn lower(&mut self, goal: Quantity, limit: u64) -> Option<Lowest> {
        self.simplex.minimize(goal, limit.saturating_sub(self.work))
    }

    /// After [`Status::Sat`]: keeps every integer variable at its value in a solution that makes the current choices,
    /// until [`release`](Self::release). `None` if out of steps.
    pub(crate) fn hold_whole(&mut self, vars: &Vars, solution: &Model, limit: u64) -> Option<Held> {
        let held = Held(self.simplex.mark());
        // Never used, because the solution shows that these bounds contradict nothing.
        let reason = Lit::new(0, true);
        self.simplex.limit = limit.saturating_sub(self.work);
        for (var, quantity) in self.quantities.iter().enumerate() {
            let (var, Some(quantity)) = (Var(var as u32), *quantity) else {
                continue;
            };
            if vars.is_int(var) {
                for side in [Side::Lower, Side::Upper] {
                    let value = Delta::real(solution.number(var).clone());
                    let result = self.simplex.set_bound(quantity, side, value, reason);
                    debug_assert!(result.is_ok(), "the solution is within all bounds");
                }
            }
        }
        if self.simplex.check().is_err() {
            self.release(held);
            return None;
        }
        Some(held)
    }

    pub(crate) fn release(&mut self, held: Held) {
        self.simplex.undo_to(held.0);
    }

    /// The value of a quantity now.
    pub(crate) fn quantity_value(&self, quantity: Quantity) -> Delta {
        self.simplex.value(quantity).into_owned()
    }

    /// Whether every integer variable has a whole value.
    pub(crate) fn is_whole(&self, vars: &Vars) -> bool {
        self.fractional(vars).next().is_none()
    }

    /// The value of each variable that takes part, once infinitesimals have been given a size.
    pub(crate) fn numbers(&self) -> Vec<Option<Rational>> {
        let size = self.infinitesimal();
        let value = |quantity: &Option<Quantity>| {
            quantity.map(|quantity| self.simplex.value(quantity).with_size(&size))
        };
        self.quantities.iter().map(value).collect()
    }

    /// About how many steps it takes to make a model and check it, which matters if its numbers are large.
    pub(crate) fn model_work(&self) -> u64 {
        let parts = self.sums.iter().flat_map(|sum| sum.parts.iter());
        let extra = |quantity: Quantity| self.simplex.value(quantity).extra_work();
        parts
            .map(|(var, _)| 2 + 2 * self.quantities[var.index()].map_or(0, extra))
            .sum()
    }

    /// The value of each boolean variable that takes part.
    pub(crate) fn truths(&self) -> impl Iterator<Item = Option<bool>> {
        self.bools.iter().map(|prop| {
            if *prop == NONE {
                None
            } else {
                self.values[*prop as usize]
            }
        })
    }

    /// The largest of 1, 1/2, 1/4, … that is small enough for every bound to hold when it replaces δ.
    fn infinitesimal(&self) -> Rational {
        let mut size = Rational::ONE;
        let half = Rational::new(1, 2);
        for quantity in self.simplex.quantities() {
            let value = self.simplex.value(quantity);
            for side in [Side::Lower, Side::Upper] {
                let Some(bound) = self.simplex.bound(quantity, side) else {
                    continue;
                };
                let (low, high) = match side {
                    Side::Lower => (&bound.value, &*value),
                    Side::Upper => (&*value, &bound.value),
                };
                let closing = &low.tiny - &high.tiny;
                if closing.is_positive() {
                    let room = &high.real - &low.real;
                    while &closing * &size > room {
                        size *= &half;
                    }
                }
            }
        }
        size
    }
}

/// Remembers which propositions a clause can only be satisfied by as long as they have their default.
fn note_reliance(props: &mut [Prop], number: usize, clause: &[Lit]) {
    for literal in clause {
        let prop = &mut props[literal.prop()];
        if prop.default == literal.is_positive() && prop.relied_on == NONE {
            prop.relied_on = number as u32;
        }
    }
}

impl Limit {
    /// The largest value that is allowed.
    fn upper(&self) -> Delta {
        if self.strict {
            Delta::just_below(self.bound.clone())
        } else {
            Delta::real(self.bound.clone())
        }
    }

    /// The smallest value that isn't.
    fn beyond(&self, whole: bool) -> Delta {
        if self.strict {
            Delta::real(self.bound.clone())
        } else if whole {
            Delta::real(&self.bound + Rational::ONE)
        } else {
            Delta::just_above(self.bound.clone())
        }
    }
}

/// 1, 1, 2, 1, 1, 2, 4, 1, … for `i` from 1.
fn luby(mut i: u32) -> u32 {
    loop {
        let size = u32::BITS - i.leading_zeros();
        if i == (1 << size) - 1 {
            return 1 << (size - 1);
        }
        i -= (1 << (size - 1)) - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luby_sequence() {
        let start: Vec<u32> = (1..=15).map(luby).collect();
        assert_eq!(start, [1, 1, 2, 1, 1, 2, 4, 1, 1, 2, 1, 1, 2, 4, 8]);
    }
}
