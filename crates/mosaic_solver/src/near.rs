//! Questions about a few of the facts.
//!
//! Facts are mostly written down when a variable is made, and say how it follows from older ones. So whatever a goal is about, most of the
//! facts that matter for it are found by going back from its variables: those that say something about a variable and only mention older
//! ones besides, and then those about the older ones. A proof that needs no others is a proof.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use crate::engine::{Engine, Status};
use crate::formula::Formula;
use crate::index::QuickHasher;
use crate::model::Model;
use crate::proof::{Fact, Proof};
use crate::solver::Solver;
use crate::term::{BoolVar, Term, Var};
use crate::vars::{Definition, Vars};
use crate::verify::verify;

/// How many facts are tried first, and for how many steps, before more are read.
const FIRST_FACTS: usize = 400;
const FIRST_STEPS: u64 = 1_000;

/// How often [`Solver::cases_near`] adds the facts that a case gets wrong.
const MOST_ROUNDS: usize = 6;

/// What is looked up here are short numbers, millions of times.
type Quick = BuildHasherDefault<QuickHasher>;

/// A variable of either kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Any {
    Number(Var),
    Bool(BoolVar),
}

/// Lists of variables, one after the other.
#[derive(Default)]
struct Lists {
    all: Vec<Any>,
    /// Where each one ends.
    ends: Vec<usize>,
}

impl Lists {
    fn len(&self) -> usize {
        self.ends.len()
    }

    fn start(&self, index: usize) -> usize {
        index.checked_sub(1).map_or(0, |before| self.ends[before])
    }

    fn get(&self, index: usize) -> &[Any] {
        &self.all[self.start(index)..self.ends[index]]
    }

    fn truncate(&mut self, count: usize) {
        if count < self.len() {
            self.all.truncate(self.start(count));
            self.ends.truncate(count);
        }
    }

    /// Adds a list of what `each` sees, each variable where it comes first.
    fn push(&mut self, seen: &mut HashSet<Any, Quick>, each: impl FnOnce(&mut dyn FnMut(Any))) {
        seen.clear();
        each(&mut |var| {
            if seen.insert(var) {
                self.all.push(var);
            }
        });
        self.ends.push(self.all.len());
    }
}

/// The facts by the newest variable in them.
#[derive(Default)]
pub(crate) struct ByNewest {
    facts: HashMap<Any, Vec<u32>, Quick>,
    /// The newest variable of each fact. `None` for those without any.
    newest: Vec<Option<Any>>,
    /// The variables in each fact. Hundreds of questions about a component go through the same thousands of facts, in which the same large conditions occur
    /// again and again.
    inside: Lists,
    /// The variables that each number is defined with.
    defined: Lists,
}

impl ByNewest {
    /// Forgets all facts but the first ones.
    pub fn truncate(&mut self, count: usize) {
        for newest in self.newest.drain(count.min(self.newest.len())..).rev() {
            if let Some(facts) = newest.and_then(|var| self.facts.get_mut(&var)) {
                facts.pop();
            }
        }
        self.inside.truncate(count);
    }

    fn update(&mut self, vars: &Vars, facts: &[Formula]) {
        let mut seen = HashSet::default();
        for (_, info) in vars.numbers().skip(self.defined.len()) {
            self.defined
                .push(&mut seen, |mut need| match &info.definition {
                    Some(Definition::Ite(when, terms)) => {
                        each_var(when, &mut need);
                        terms.iter().for_each(|term| each_number(term, &mut need));
                    }
                    Some(Definition::Max(terms) | Definition::Min(terms)) => {
                        terms.iter().for_each(|term| each_number(term, &mut need));
                    }
                    None => {}
                });
        }
        for (index, fact) in facts.iter().enumerate().skip(self.newest.len()) {
            self.inside
                .push(&mut seen, |mut see| each_var(fact, &mut see));
            let newest = (self.inside.get(index).iter().copied()).reduce(|known, var| {
                if age(vars, known) < age(vars, var) {
                    var
                } else {
                    known
                }
            });
            if let Some(var) = newest {
                self.facts.entry(var).or_default().push(index as u32);
            }
            self.newest.push(newest);
        }
    }

    /// The facts of which this is the newest variable.
    fn facts_about(&self, var: Any) -> impl Iterator<Item = u32> {
        self.facts.get(&var).into_iter().flatten().copied()
    }
}

/// Later variables have greater ones.
fn age(vars: &Vars, var: Any) -> (u32, u32) {
    match var {
        Any::Number(var) => (var.0 * 2 + 1, 0),
        Any::Bool(var) => (vars.numbers_before(var) * 2, var.0),
    }
}

fn each_var(formula: &Formula, see: &mut impl FnMut(Any)) {
    each_var_but(formula, &mut HashSet::default(), see);
}

/// `done` are parts that occur more than once and were looked at.
fn each_var_but(formula: &Formula, done: &mut HashSet<usize, Quick>, see: &mut impl FnMut(Any)) {
    if formula.is_shared()
        && let Some(address) = formula.address()
        && !done.insert(address)
    {
        return;
    }
    let mut all = |parts: &[Formula]| {
        parts.iter().for_each(|part| each_var_but(part, done, see));
    };
    match formula {
        Formula::Const(_) => {}
        Formula::Bool(var) => see(Any::Bool(*var)),
        Formula::Linear(linear) => each_number(&linear.term, see),
        Formula::Not(inner) => each_var_but(inner, done, see),
        Formula::And(parts) | Formula::Or(parts) => all(parts),
        Formula::Iff(parts) => all(&parts[..]),
        Formula::Ite(parts) => all(&parts[..]),
    }
}

fn each_number(term: &Term, see: &mut impl FnMut(Any)) {
    let numbers = term.parts().iter();
    numbers.for_each(|(var, _)| see(Any::Number(*var)));
}

/// Variables that matter for a goal.
struct Needed {
    numbers: Vec<bool>,
    bools: Vec<bool>,
    /// All of them, and how many were looked at. The ones closest to the goal come first.
    all: Vec<Any>,
    seen: usize,
}

impl Needed {
    fn new(vars: &Vars) -> Self {
        Self {
            numbers: vec![false; vars.numbers().len()],
            bools: vec![false; vars.bools().len()],
            all: Vec::new(),
            seen: 0,
        }
    }

    fn need(&mut self, var: Any) {
        let seen = match var {
            Any::Number(var) => &mut self.numbers[var.index()],
            Any::Bool(var) => &mut self.bools[var.index()],
        };
        if !std::mem::replace(seen, true) {
            self.all.push(var);
        }
    }

    /// The next one to look at.
    fn next(&mut self) -> Option<Any> {
        let next = self.all.get(self.seen).copied();
        self.seen += usize::from(next.is_some());
        next
    }

    fn is_done(&self) -> bool {
        self.seen == self.all.len()
    }

    /// Whether it is a number that is needed. Conditions are in facts about anything.
    fn is_needed_number(&self, var: Any) -> bool {
        matches!(var, Any::Number(var) if self.numbers[var.index()])
    }

    /// Needs what a variable is defined with.
    fn need_definition(&mut self, near: &ByNewest, var: Any) {
        if let Any::Number(var) = var {
            self.need_all(near.defined.get(var.index()));
        }
    }

    fn need_all(&mut self, vars: &[Any]) {
        vars.iter().for_each(|var| self.need(*var));
    }
}

impl Solver {
    /// Looks for a proof of `goal` that only needs facts about what the goal is about, and about what that was made from. That is much
    /// faster than [`prove`](Self::prove) if there are many others. `None` says nothing: there may be such a proof, or one with other facts.
    ///
    /// The proof refers to the negated goal as one more fact, after the others.
    pub fn prove_near(&mut self, goal: &Formula, steps: u64) -> Option<Proof> {
        let mut needed = Needed::new(&self.vars);
        each_var(goal, &mut |var| needed.need(var));
        self.prove_with(goal, needed, Vec::new(), steps)
    }

    /// Looks for cases in which `goal` is wrong, all of `also` holds, and the facts hold that these are about, or what that was made from.
    /// Each one also meets the facts that those before it got wrong. The last one may still get some wrong, so whoever asks has to try
    /// whether a case is possible. For when [`prove`](Self::prove) can't decide.
    pub fn cases_near(&mut self, goal: &Formula, also: &[Formula], steps: u64) -> Vec<Model> {
        self.near.update(&self.vars, &self.facts);
        let mut needed = Needed::new(&self.vars);
        let mut engine = Engine::default();
        let opposite = !goal;
        let first = self.facts.len() as u32;
        for (index, formula) in [&opposite].into_iter().chain(also).enumerate() {
            each_var(formula, &mut |var| needed.need(var));
            engine.assert(&self.vars, Fact(first + index as u32), formula);
        }
        let mut chosen = Vec::new();
        while let Some(var) = needed.next() {
            needed.need_definition(&self.near, var);
            for fact in self.near.facts_about(var) {
                needed.need_all(self.near.inside.get(fact as usize));
                chosen.push(fact);
            }
            if chosen.len()
                >= self
                    .fact_limit
                    .min(usize::try_from(steps).unwrap_or(usize::MAX))
            {
                return Vec::new();
            }
        }
        chosen.sort_unstable();
        self.facts_read += chosen.len() as u64;
        for &fact in &chosen {
            engine.assert(&self.vars, Fact(fact), &self.facts[fact as usize]);
        }
        let end = engine.work().saturating_add(steps);
        let mut is_in = vec![false; self.facts.len()];
        chosen.iter().for_each(|fact| is_in[*fact as usize] = true);
        let mut found = Vec::new();
        // Facts that a case gets wrong are added until there are none.
        for _ in 0..MOST_ROUNDS {
            let Status::Sat = engine.solve(&self.vars, end) else {
                break;
            };
            let truths = engine.truths().map(|value| value.unwrap_or(false));
            let model = Model::complete(&self.vars, engine.numbers(), truths.collect());
            let mut is_right = true;
            for (index, fact) in self.facts.iter().enumerate() {
                if !is_in[index] && !model.holds(fact) {
                    is_in[index] = true;
                    is_right = false;
                    engine.assert(&self.vars, Fact(index as u32), fact);
                }
            }
            found.push(model);
            if is_right {
                break;
            }
        }
        self.steps_taken += engine.work() + chosen.len() as u64;
        found
    }

    /// [`prove_near`](Self::prove_near) with one more step: also with all facts about the numbers that the goal is about and newer ones, such as that both fit into
    /// a line. Takes longer than [`prove_near`](Self::prove_near), and so is for what has no proof there.
    pub fn prove_beside(&mut self, goal: &Formula, steps: u64) -> Option<Proof> {
        self.near.update(&self.vars, &self.facts);
        let mut about = Needed::new(&self.vars);
        each_var(goal, &mut |var| about.need(var));
        while let Some(var) = about.next() {
            about.need_definition(&self.near, var);
        }
        let mut needed = Needed::new(&self.vars);
        each_var(goal, &mut |var| needed.need(var));
        let mut chosen = Vec::new();
        for index in 0..self.facts.len() {
            let vars = self.near.inside.get(index);
            if vars.iter().any(|var| about.is_needed_number(*var)) {
                chosen.push(index as u32);
                needed.need_all(vars);
            }
        }
        self.prove_with(goal, needed, chosen, steps)
    }

    /// Whether something was made from a variable. `links` are numbers that are something else, which was said after they were declared.
    pub fn is_made_from(&mut self, term: &Term, of: Var, links: &[(Var, Term)]) -> bool {
        self.near.update(&self.vars, &self.facts);
        let mut needed = Needed::new(&self.vars);
        each_number(term, &mut |var| needed.need(var));
        while let Some(var) = needed.next() {
            if var == Any::Number(of) {
                return true;
            }
            needed.need_definition(&self.near, var);
            for fact in self.near.facts_about(var) {
                needed.need_all(self.near.inside.get(fact as usize));
            }
            let is_it = |(link, _): &&(Var, Term)| var == Any::Number(*link);
            for (_, term) in links.iter().filter(is_it) {
                each_number(term, &mut |var| needed.need(var));
            }
        }
        false
    }

    /// Looks for a proof with these facts, and with those from which the variables were made that they and the goal are about.
    ///
    /// Most proofs only need the facts closest to the goal, so these are tried first. Reading a fact takes longer than a step, so no more of
    /// them are read than the question may take steps.
    fn prove_with(
        &mut self,
        goal: &Formula,
        mut needed: Needed,
        beside: Vec<u32>,
        steps: u64,
    ) -> Option<Proof> {
        self.near.update(&self.vars, &self.facts);
        let mut engine = Engine::default();
        let opposite = !goal;
        engine.assert(&self.vars, Fact(self.facts.len() as u32), &opposite);
        let most = self
            .fact_limit
            .min(usize::try_from(steps).unwrap_or(usize::MAX));
        let (mut chosen, mut count) = (beside.clone(), beside.len());
        let mut found = None;
        for (room, few) in [(FIRST_FACTS, FIRST_STEPS), (most, steps)] {
            while count < room.min(most) {
                let Some(var) = needed.next() else {
                    break;
                };
                needed.need_definition(&self.near, var);
                for fact in self.near.facts_about(var) {
                    needed.need_all(self.near.inside.get(fact as usize));
                    if beside.binary_search(&fact).is_err() {
                        chosen.push(fact);
                        count += 1;
                    }
                }
            }
            if count >= self.fact_limit {
                break;
            }
            chosen.sort_unstable();
            for fact in chosen.drain(..) {
                engine.assert(&self.vars, Fact(fact), &self.facts[fact as usize]);
            }
            let is_all = needed.is_done();
            let limit = if is_all { steps } else { few.min(steps) };
            let status = engine.solve(&self.vars, engine.work().saturating_add(limit));
            if let Status::Unsat(step) = status {
                found = Some(step);
            }
            if is_all || found.is_some() {
                break;
            }
        }
        self.facts_read += count as u64;
        self.steps_taken += engine.work() + count as u64;
        let step = found?;
        let proof = engine.proof(step);
        if self.checks_proofs || cfg!(debug_assertions) {
            self.facts.push(opposite);
            let is_right = verify(&self.vars, &self.facts, &proof);
            self.facts.pop();
            debug_assert!(is_right, "a proof doesn't hold: {proof:?}");
            if !is_right {
                return None;
            }
        }
        Some(proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Outcome, verify};

    /// It finds a case in which facts hold that nothing leads to from the goal, and none where there is none.
    #[test]
    fn a_case_near_a_goal_meets_the_facts_that_it_got_wrong() {
        let mut solver = Solver::new();
        let (a, b) = (solver.real("a"), solver.real("b"));
        solver.assert(a.ge(1));
        solver.assert(b.ge(&Term::from(a) + 5));
        let case = solver
            .cases_near(&a.le(0), &[], 10_000)
            .pop()
            .expect("a case");
        assert!(
            solver.facts().iter().all(|fact| case.holds(fact)),
            "{case:?}"
        );
        assert!(solver.cases_near(&a.ge(0), &[], 10_000).is_empty());
        assert!(solver.cases_near(&a.le(0), &[a.le(0)], 10_000).is_empty());
    }

    /// Boxes in a line, each one made from those before it, and facts about something else.
    #[test]
    fn a_proof_needs_no_other_facts() {
        let mut solver = Solver::new();
        let width = solver.real("width");
        solver.assert(width.ge(100));
        let mut end = Term::zero();
        let mut ends = Vec::new();
        for _ in 0..5 {
            let other = solver.real("other");
            solver.assert(other.ge(width));
            let size = solver.real("size");
            solver.assert(size.ge(0) & size.le(width / 5));
            let size = solver.max([size.into(), Term::from(3)]);
            end += size;
            ends.push(end.clone());
        }
        for end in &ends {
            let goal = end.le(width);
            let read = solver.facts_read();
            let proof = solver.prove_near(&goal, 100_000).expect("it follows");
            let read = solver.facts_read() - read;
            assert!(0 < read && read < solver.facts().len() as u64, "{read}");
            let mut facts = solver.facts().to_vec();
            let count = facts.len();
            facts.push(!&goal);
            assert!(verify(solver.vars(), &facts, &proof));
            assert!(proof.facts().iter().all(|fact| fact.index() <= count));
        }
        assert!(solver.prove_near(&ends[4].le(width - 1), 100_000).is_none());
    }

    /// Lines below each other. That each one ends before the last one does is said with their heights, which are newer.
    #[test]
    fn a_fact_about_something_newer_is_beside() {
        let mut solver = Solver::new();
        let all = solver.real("all");
        let is_open = solver.boolean("is_open");
        let starts: Vec<_> = (0..5).map(|_| solver.real("start")).collect();
        for start in &starts {
            let height = solver.real("height");
            solver.assert(!Formula::from(is_open) | (Term::from(*start) + height).le(all));
            solver.assert(height.ge(36));
        }
        for start in starts {
            let goal = !Formula::from(is_open) | (Term::from(start) + 36).le(all);
            assert!(solver.prove_near(&goal, 1000).is_none());
            assert!(solver.prove_beside(&goal, 1000).is_some());
            let more = (Term::from(start) + 37).le(all);
            assert!(solver.prove_beside(&more, 1000).is_none());
        }
    }

    /// A long line of boxes, of which the last ones are enough. A question reads no more facts than it may take steps.
    #[test]
    fn the_closest_facts_come_first() {
        let mut solver = Solver::new();
        let mut last = solver.real("start");
        for _ in 0..3000 {
            let next = solver.real("next");
            solver.assert(next.ge(last));
            last = next;
        }
        let end = solver.real("end");
        solver.assert(end.ge(Term::from(last) + 1));
        let read = solver.facts_read();
        assert!(solver.prove_near(&last.le(end), 100_000).is_some());
        assert_eq!(solver.facts_read() - read, FIRST_FACTS as u64);
        let read = solver.facts_read();
        assert!(solver.prove_near(&end.le(last), 1000).is_none());
        assert_eq!(solver.facts_read() - read, 1000);
    }

    /// A part that occurs in many places is looked at once: written out, this formula has a million.
    #[test]
    fn shared_parts_are_read_once() {
        let mut solver = Solver::new();
        let mut formula = solver.real("x").ge(1);
        for _ in 0..20 {
            let flag = Formula::from(solver.boolean(""));
            formula = (&formula & flag).iff(formula);
        }
        let mut seen = 0;
        each_var(&formula, &mut |_| seen += 1);
        assert!((21..100).contains(&seen), "{seen}");
    }

    #[test]
    fn facts_of_a_scope_end_with_it() {
        let mut solver = Solver::new();
        let (a, b) = (solver.real("a"), solver.real("b"));
        let is_so = solver.boolean("is_so");
        let first = solver.real("first");
        solver.assert(b.ge(a));
        let goal = first.le(b);
        for _ in 0..2 {
            assert!(solver.prove_near(&goal, 1000).is_none());
            solver.push();
            solver.assert(first.le(a) | is_so);
            solver.assert(!Formula::from(is_so));
            assert!(solver.prove_near(&goal, 1000).is_some());
            solver.pop();
        }
        solver.assert(first.le(a) | is_so);
        assert!(solver.prove_near(&goal, 1000).is_none());
        assert!(matches!(solver.prove(&goal), Outcome::Sat(_)));
    }
}
