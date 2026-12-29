//! The interface: variables, facts and questions.

use crate::engine::{Engine, Status};
use crate::formula::Formula;
use crate::model::Model;
use crate::near::ByNewest;
use crate::proof::{Fact, Proof};
use crate::rational::Rational;
use crate::simplex::Lowest;
use crate::term::{BoolVar, Term, Var};
use crate::vars::{Definition, Sort, VarInfo, Vars};
use crate::verify::verify;

/// An answer.
#[derive(Clone, Debug)]
pub enum Outcome<T = Model> {
    /// The facts can all hold, for example like this.
    Sat(T),
    /// The facts contradict each other.
    Unsat(Proof),
    /// It couldn't be decided.
    Unknown(Reason),
}

impl<T> Outcome<T> {
    /// Whether the facts can all hold.
    pub fn is_sat(&self) -> bool {
        matches!(self, Self::Sat(_))
    }

    /// Whether the facts contradict each other.
    pub fn is_unsat(&self) -> bool {
        matches!(self, Self::Unsat(_))
    }
}

/// Why there is no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// The limit of [`Solver::set_step_limit`] was reached, or it would take more than some hundred megabytes to go on.
    StepLimit,
    /// There are more facts than [`Solver::set_fact_limit`] allows, so nothing was tried.
    FactLimit,
    /// An answer was found but failed its own check. This would be a bug in the solver; debug builds panic instead.
    CheckFailed,
}

/// The smallest solution.
#[derive(Clone, Debug)]
pub struct Minimum {
    /// Values that achieve [`best`](Self::best).
    pub model: Model,
    /// What is known about each objective, given the ones before it.
    pub best: Vec<Best>,
}

/// How low an objective gets.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Best {
    /// This is the smallest value, and the model has it.
    Reached(Rational),
    /// It gets as close to this as one likes, but never reaches it. The model is close.
    Approached(Rational),
    /// It has no lower limit. The model has some value.
    Unbounded,
    /// The step limit was reached. The model has this value; there may be a smaller one.
    AtMost(Rational),
}

/// The engine for a scope and those around it.
#[derive(Clone)]
struct Layer {
    engine: Engine,
    /// How many facts, and how many of [`Solver::impossible`], it has been given.
    facts: usize,
    impossible: usize,
}

/// Improvements of an objective before looking for shortcuts.
const PATIENCE: u32 = 4;

const HAS_LAYER: &str = "`update_layers` makes one engine per scope and one more";

/// Decides whether linear facts about numbers can all hold.
///
/// ```
/// use mosaic_solver::{Outcome, Solver};
///
/// let mut solver = Solver::new();
/// let (left, width) = (solver.real("left"), solver.real("width"));
/// let total = solver.real("total");
/// solver.assert(left.ge(16));
/// solver.assert(width.eq(total - 32));
/// // The view ends 16 before the total width only if it starts exactly at 16.
/// match solver.prove(&(left + width).le(total - 16)) {
///     Outcome::Sat(example) => assert!(*example.number(left) > 16.into()),
///     other => panic!("{other:?}"),
/// }
/// solver.assert(left.le(16));
/// assert!(solver.prove(&(left + width).le(total - 16)).is_unsat());
/// ```
pub struct Solver {
    pub(crate) vars: Vars,
    pub(crate) facts: Vec<Formula>,
    pub(crate) near: ByNewest,
    /// Empty for facts without a name.
    names: Vec<Box<str>>,
    /// The number of facts when each scope was opened.
    scopes: Vec<usize>,
    /// For the outermost scope and inner ones, as far as they were needed.
    layers: Vec<Layer>,
    /// Variables without any possible value, which make everything contradictory even when nothing mentions them.
    impossible: Vec<Var>,
    step_limit: u64,
    pub(crate) fact_limit: usize,
    minimize_limit: u64,
    pub(crate) steps_taken: u64,
    pub(crate) facts_read: u64,
    pub(crate) checks_proofs: bool,
}

impl Default for Solver {
    fn default() -> Self {
        Self::new()
    }
}

impl Solver {
    /// Steps allowed per question unless [`set_step_limit`](Self::set_step_limit) says otherwise: usually less than a
    /// second of work, thousands of times what a typical question takes.
    pub const DEFAULT_STEP_LIMIT: u64 = 2_000_000;

    /// Without variables or facts.
    pub fn new() -> Self {
        Self {
            vars: Vars::default(),
            facts: Vec::new(),
            near: ByNewest::default(),
            names: Vec::new(),
            scopes: Vec::new(),
            layers: Vec::new(),
            impossible: Vec::new(),
            step_limit: Self::DEFAULT_STEP_LIMIT,
            fact_limit: usize::MAX,
            minimize_limit: u64::MAX,
            steps_taken: 0,
            facts_read: 0,
            checks_proofs: true,
        }
    }

    /// How many steps a question may take before it is answered with [`Outcome::Unknown`]. Steps are counted, not
    /// timed, so answers don't depend on the machine.
    pub fn set_step_limit(&mut self, steps: u64) {
        self.step_limit = steps;
    }

    /// How many facts a question may be about before it is answered with [`Outcome::Unknown`] at once. Memory grows faster than their
    /// number, and is needed before the first step. At first there is no limit.
    pub fn set_fact_limit(&mut self, facts: usize) {
        self.fact_limit = facts;
    }

    /// How many steps all questions took together until now.
    pub fn steps_taken(&self) -> u64 {
        self.steps_taken
    }

    /// How many facts [`prove_near`](Self::prove_near) and [`prove_beside`](Self::prove_beside) have chosen so far, all questions together.
    /// To read one takes as long as some hundred steps.
    pub fn facts_read(&self) -> u64 {
        self.facts_read
    }

    /// How many of these steps [`minimize`](Self::minimize) may take after it found a first solution, which is then the answer if it finds no
    /// better one. Without a limit of its own it takes all that are left.
    pub fn set_minimize_limit(&mut self, steps: u64) {
        self.minimize_limit = steps;
    }

    /// Whether proofs are checked before they are returned, as they are at first. It takes a small part of the time.
    /// Debug builds always check.
    pub fn set_checks_proofs(&mut self, on: bool) {
        self.checks_proofs = on;
    }

    /// Declares a real variable. The name may be empty.
    pub fn real(&mut self, name: &str) -> Var {
        self.declare(Sort::Real, name, None, None)
    }

    /// Declares an integer variable. The name may be empty.
    pub fn int(&mut self, name: &str) -> Var {
        self.declare(Sort::Int, name, None, None)
    }

    /// Declares a variable that is never outside of `min..=max`. Variables stay when scopes end.
    pub fn declare(
        &mut self,
        sort: Sort,
        name: &str,
        min: Option<Rational>,
        max: Option<Rational>,
    ) -> Var {
        let empty = match (&min, &max, sort) {
            (Some(min), Some(max), Sort::Real) => min > max,
            (Some(min), Some(max), Sort::Int) => min.ceil() > max.floor(),
            _ => false,
        };
        let var = self.vars.declare(VarInfo {
            name: name.into(),
            sort,
            min,
            max,
            definition: None,
        });
        if empty {
            self.impossible.push(var);
        }
        var
    }

    /// Declares a boolean variable. The name may be empty.
    pub fn boolean(&mut self, name: &str) -> BoolVar {
        self.vars.declare_bool(name)
    }

    /// The declared variables.
    pub fn vars(&self) -> &Vars {
        &self.vars
    }

    /// The largest of some terms. Panics if there are none.
    pub fn max<T: Into<Term>>(&mut self, terms: impl IntoIterator<Item = T>) -> Term {
        self.extreme(terms, true)
    }

    /// The smallest of some terms. Panics if there are none.
    pub fn min<T: Into<Term>>(&mut self, terms: impl IntoIterator<Item = T>) -> Term {
        self.extreme(terms, false)
    }

    fn extreme<T: Into<Term>>(
        &mut self,
        terms: impl IntoIterator<Item = T>,
        largest: bool,
    ) -> Term {
        let mut kept: Vec<Term> = Vec::new();
        for term in terms {
            let term = term.into();
            // Terms that differ by a constant can be compared now.
            let difference = |other: &Term| (&term - other).as_constant().cloned();
            match kept
                .iter_mut()
                .find_map(|other| difference(other).map(|gap| (other, gap)))
            {
                Some((other, gap)) if gap.is_positive() == largest => *other = term,
                Some(_) => {}
                None => kept.push(term),
            }
        }
        match kept.len() {
            0 => panic!("the minimum or maximum of nothing"),
            1 => kept.remove(0),
            _ if largest => self.vars.define(Definition::Max(kept.into())).into(),
            _ => self.vars.define(Definition::Min(kept.into())).into(),
        }
    }

    /// `term`, but at least `min`, and at most `max` unless that is less than `min`: a minimum beats a maximum, as in
    /// layout.
    pub fn clamp(
        &mut self,
        term: impl Into<Term>,
        min: impl Into<Term>,
        max: impl Into<Term>,
    ) -> Term {
        let below = self.min([term.into(), max.into()]);
        self.max([below, min.into()])
    }

    /// The distance of a term from 0.
    pub fn abs(&mut self, term: impl Into<Term>) -> Term {
        let term = term.into();
        self.max([-&term, term])
    }

    /// `then` if the formula holds, otherwise `other`.
    pub fn ite(
        &mut self,
        when: impl Into<Formula>,
        then: impl Into<Term>,
        other: impl Into<Term>,
    ) -> Term {
        let (when, then, other) = (when.into(), then.into(), other.into());
        match when {
            Formula::Const(true) => then,
            Formula::Const(false) => other,
            _ if then == other => then,
            Formula::Not(inner) => self.ite((*inner).clone(), other, then),
            when => self
                .vars
                .define(Definition::Ite(when, [then, other]))
                .into(),
        }
    }

    /// Adds a fact.
    pub fn assert(&mut self, fact: impl Into<Formula>) -> Fact {
        self.assert_named("", fact)
    }

    /// Adds a fact with a name, which [`unsat_core`](Self::unsat_core) reports if a contradiction depends on it.
    pub fn assert_named(&mut self, name: &str, fact: impl Into<Formula>) -> Fact {
        self.facts.push(fact.into());
        self.names.push(name.into());
        Fact(self.facts.len() as u32 - 1)
    }

    /// All facts, in order.
    pub fn facts(&self) -> &[Formula] {
        &self.facts
    }

    /// The name of a fact, empty if it has none.
    pub fn name(&self, fact: Fact) -> &str {
        &self.names[fact.index()]
    }

    /// Opens a scope: facts added from now on are removed by the matching [`pop`](Self::pop).
    ///
    /// What was found out about the facts so far is reused, so when several questions share facts, asking each in its
    /// own scope is much faster than starting over. Answers never depend on questions in scopes that have ended.
    pub fn push(&mut self) {
        self.scopes.push(self.facts.len());
    }

    /// Closes the innermost scope. Panics if there is none.
    pub fn pop(&mut self) {
        let facts = self.scopes.pop().expect("`pop` without `push`");
        self.facts.truncate(facts);
        self.names.truncate(facts);
        self.near.truncate(facts);
        self.layers.truncate(self.scopes.len() + 1);
    }

    /// Decides whether all facts can hold.
    pub fn check(&mut self) -> Outcome {
        let mut budget = self.step_limit;
        self.run(&mut budget)
    }

    /// Decides whether `goal` follows from the facts: if so, the outcome is [`Outcome::Unsat`], because the facts
    /// contradict its negation. Otherwise [`Outcome::Sat`] has a counterexample.
    ///
    /// The proof refers to the negated goal as one more fact, after the others.
    pub fn prove(&mut self, goal: &Formula) -> Outcome {
        self.push();
        self.assert(!goal);
        let outcome = self.check();
        self.pop();
        outcome
    }

    /// Like [`prove`](Self::prove), but gives the counterexample for which the terms are smallest, the first one
    /// counting most.
    pub fn prove_or_minimize(&mut self, goal: &Formula, objectives: &[Term]) -> Outcome<Minimum> {
        self.push();
        self.assert(!goal);
        let outcome = self.minimize(objectives);
        self.pop();
        outcome
    }

    /// Finds the solution for which the terms are smallest, the first one counting most.
    pub fn minimize(&mut self, objectives: &[Term]) -> Outcome<Minimum> {
        self.push();
        let mut budget = self.step_limit;
        let outcome = match self.run(&mut budget) {
            Outcome::Sat(model) => {
                budget = budget.min(self.minimize_limit);
                let mut minimum = Minimum {
                    model,
                    best: Vec::with_capacity(objectives.len()),
                };
                for objective in objectives {
                    let best = self.improve(objective, &mut minimum.model, &mut budget);
                    // Later objectives must not make this one worse.
                    self.assert(objective.le(minimum.model.eval(objective)));
                    minimum.best.push(best);
                }
                Outcome::Sat(minimum)
            }
            Outcome::Unsat(proof) => Outcome::Unsat(proof),
            Outcome::Unknown(reason) => Outcome::Unknown(reason),
        };
        self.pop();
        outcome
    }

    /// Lowers one objective by looking for better and better solutions until there are none.
    fn improve(&mut self, objective: &Term, model: &mut Model, budget: &mut u64) -> Best {
        if let Some(value) = objective.as_constant() {
            return Best::Reached(value.clone());
        }
        self.push();
        let mut best = Best::AtMost(model.eval(objective));
        let mut leaps_after = PATIENCE;
        loop {
            // Rows for objectives can only be added before the search.
            self.update_layers(budget);
            let goal = innermost(&mut self.layers).track(&self.vars, objective);
            match self.run(budget) {
                Outcome::Sat(better) => *model = better,
                Outcome::Unsat(_) => break,
                Outcome::Unknown(_) => {
                    best = Best::AtMost(model.eval(objective));
                    break;
                }
            }
            // Among all solutions that make the same choices, go straight to the smallest. If that needs fractions,
            // only among those with the same whole numbers. Doing neither could go on forever, with ever smaller steps.
            let vars = &self.vars;
            let engine = innermost(&mut self.layers);
            let end = engine.work().saturating_add(*budget);
            let mut lowest = engine.lower(goal, end);
            let below = engine.quantity_value(goal).real + objective.constant();
            let mut held = None;
            let mut is_whole = engine.is_whole(vars);
            if lowest == Some(Lowest::Reached) && !is_whole {
                held = engine.hold_whole(vars, model, end);
                lowest = if held.is_some() {
                    engine.lower(goal, end)
                } else {
                    None
                };
                // Out of steps, values may be anywhere.
                is_whole = held.is_some();
            }
            let limit = engine.quantity_value(goal);
            *budget = end.saturating_sub(engine.work());
            if is_whole && let Outcome::Sat(better) = self.current_model(budget) {
                *model = better;
            }
            if let Some(held) = held {
                innermost(&mut self.layers).release(held);
            }
            let value = model.eval(objective);
            match lowest {
                None => {
                    best = Best::AtMost(value);
                    break;
                }
                Some(Lowest::Unbounded) => {
                    best = Best::Unbounded;
                    break;
                }
                Some(Lowest::Reached) if !limit.tiny.is_zero() => {
                    let limit = limit.real + objective.constant();
                    self.assert(objective.le(&limit));
                    best = Best::Approached(limit);
                }
                Some(Lowest::Reached) => {
                    self.assert(objective.lt(&value));
                    best = Best::Reached(value.clone());
                }
            }
            leaps_after = leaps_after.saturating_sub(1);
            if leaps_after == 0 && below < value {
                match self.leap(objective, &below, &value, budget) {
                    Outcome::Sat(better) => {
                        let value = better.eval(objective);
                        *model = better;
                        self.assert(objective.lt(&value));
                        best = Best::Reached(value);
                    }
                    Outcome::Unsat(_) => {}
                    Outcome::Unknown(_) => leaps_after = u32::MAX,
                }
            }
        }
        self.pop();
        best
    }

    /// Looks for a solution at least about halfway from `above` to `below`, which a solution with fractions reaches.
    /// If there is none, says so to the search. That way, the number of steps towards a minimum only grows with the
    /// logarithm of the distance.
    fn leap(
        &mut self,
        objective: &Term,
        below: &Rational,
        above: &Rational,
        budget: &mut u64,
    ) -> Outcome {
        debug_assert!(below < above);
        let half = Rational::new(1, 2);
        let middle = (below + above) * &half;
        // A nearby number that is as simple as possible.
        let gap = above - below;
        let mut unit = Rational::ONE;
        while &unit * Rational::from(4) > gap {
            unit *= &half;
        }
        let target = (&middle / &unit).floor() * &unit;
        self.push();
        self.assert(objective.le(&target));
        // Not finding a shortcut must leave enough steps for the long way.
        let mut share = *budget / 8;
        *budget -= share;
        let outcome = self.run(&mut share);
        *budget += share;
        self.pop();
        if outcome.is_unsat() {
            self.assert(objective.gt(&target));
        }
        outcome
    }

    /// The names of the facts that a proof uses.
    pub fn unsat_core(&self, proof: &Proof) -> Vec<&str> {
        let facts = proof.facts().into_iter();
        facts
            .filter_map(|fact| self.names.get(fact.index()))
            .map(|name| &**name)
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// Facts that contradict each other, but no longer do when any one of them is left out. Starts from the facts of
    /// a proof, and repeats the search once for each. Facts that can't be decided about within the step limit stay.
    pub fn minimal_core(&self, proof: &Proof) -> Vec<Fact> {
        let mut core = proof.facts();
        let mut i = 0;
        while i < core.len() {
            let rest = core.iter().copied().filter(|fact| *fact != core[i]);
            let mut engine = Engine::default();
            for var in &self.impossible {
                engine.include(&self.vars, *var);
            }
            for fact in rest {
                engine.assert(&self.vars, fact, &self.facts[fact.index()]);
            }
            match engine.solve(&self.vars, self.step_limit) {
                Status::Unsat(step) => {
                    // Facts before `i` are all needed, so they are still there.
                    core = engine.proof(step).facts();
                }
                _ => i += 1,
            }
        }
        core
    }

    /// Makes an engine for the innermost scope if there is none, and gives it new facts.
    fn update_layers(&mut self, budget: &mut u64) {
        for depth in 0..=self.scopes.len() {
            if depth == self.layers.len() {
                let layer = match self.layers.last_mut() {
                    Some(outer) => {
                        let before = outer.engine.work();
                        outer.engine.settle(before.saturating_add(*budget));
                        let work = outer.engine.work() - before + outer.engine.copy_work();
                        *budget = budget.saturating_sub(work);
                        outer.clone()
                    }
                    None => Layer {
                        engine: Engine::default(),
                        facts: 0,
                        impossible: 0,
                    },
                };
                self.layers.push(layer);
            }
            let end = self.scopes.get(depth).copied().unwrap_or(self.facts.len());
            let layer = &mut self.layers[depth];
            for i in layer.facts..end {
                layer
                    .engine
                    .assert(&self.vars, Fact(i as u32), &self.facts[i]);
            }
            layer.facts = end;
        }
        let layer = self.layers.last_mut().expect(HAS_LAYER);
        for var in &self.impossible[layer.impossible..] {
            layer.engine.include(&self.vars, *var);
        }
        layer.impossible = self.impossible.len();
    }

    /// Answers the question for the innermost scope and checks the answer.
    fn run(&mut self, budget: &mut u64) -> Outcome {
        let before = *budget;
        let outcome = self.run_within(budget);
        self.steps_taken += before - *budget;
        outcome
    }

    fn run_within(&mut self, budget: &mut u64) -> Outcome {
        if self.facts.len() > self.fact_limit {
            return Outcome::Unknown(Reason::FactLimit);
        }
        self.update_layers(budget);
        let engine = innermost(&mut self.layers);
        let end = engine.work().saturating_add(*budget);
        let status = engine.solve(&self.vars, end);
        *budget = end.saturating_sub(engine.work());
        match status {
            Status::Sat => self.current_model(budget),
            Status::Limit => Outcome::Unknown(Reason::StepLimit),
            Status::Unsat(step) => {
                let proof = engine.proof(step);
                let checks = self.checks_proofs || cfg!(debug_assertions);
                if checks && !verify(&self.vars, &self.facts, &proof) {
                    debug_assert!(false, "a proof doesn't hold: {proof:?}");
                    return Outcome::Unknown(Reason::CheckFailed);
                }
                Outcome::Unsat(proof)
            }
        }
    }

    /// The solution the innermost engine is at.
    fn current_model(&self, budget: &mut u64) -> Outcome {
        let engine = &self.layers.last().expect(HAS_LAYER).engine;
        *budget = budget.saturating_sub(engine.model_work());
        let truths = engine
            .truths()
            .map(|value| value.unwrap_or(false))
            .collect();
        let model = Model::complete(&self.vars, engine.numbers(), truths);
        if model.respects(&self.vars) && self.facts.iter().all(|fact| model.holds(fact)) {
            return Outcome::Sat(model);
        }
        debug_assert!(false, "a model doesn't satisfy the facts: {model:?}");
        Outcome::Unknown(Reason::CheckFailed)
    }
}

/// The engine for the innermost scope, once [`Solver::update_layers`] made one.
fn innermost(layers: &mut [Layer]) -> &mut Engine {
    &mut layers.last_mut().expect(HAS_LAYER).engine
}
