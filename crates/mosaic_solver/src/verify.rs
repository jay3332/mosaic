//! Checks proofs.
//!
//! Deliberately independent of the search: apart from fractions, it only uses the definitions of formulas and proofs.
//! Every step must derive a clause that holds whenever the facts do, so an accepted proof is right no matter how it
//! was found.

use std::collections::HashMap;

use crate::formula::{Formula, Relation};
use crate::proof::{Atom, Literal, Proof, Rule};
use crate::rational::Rational;
use crate::term::{Term, Var};
use crate::vars::{Definition, Vars};

/// Whether `proof` shows that `facts` can't all hold.
///
/// Facts are identified by position, and their parts by address: pass the formulas that were asserted, or clones of
/// them.
pub fn verify(vars: &Vars, facts: &[Formula], proof: &Proof) -> bool {
    let mut checker = Checker {
        vars,
        proof,
        values: vec![None; proof.atoms().len()],
        totals: vec![Rational::ZERO; vars.numbers().len()],
    };
    (0..proof.len()).all(|step| checker.step_holds(facts, step))
        && proof
            .len()
            .checked_sub(1)
            .is_some_and(|last| proof.step(last).0.is_empty())
}

struct Checker<'a> {
    vars: &'a Vars,
    proof: &'a Proof,
    /// Scratch space, empty between steps: values of atoms, and coefficients of variables.
    values: Vec<Option<bool>>,
    totals: Vec<Rational>,
}

impl Checker<'_> {
    fn step_holds(&mut self, facts: &[Formula], step: usize) -> bool {
        let (clause, rule) = self.proof.step(step);
        let mut case = Case {
            vars: self.vars,
            atoms: self.proof.atoms(),
            clause,
            known: HashMap::new(),
        };
        match rule {
            Rule::Fact(fact) => facts
                .get(fact.index())
                .is_some_and(|fact| case.value(fact) == Some(false) || case.is_impossible()),
            Rule::Variable(var) => {
                case.value(&axiom(self.vars, var)) == Some(false) || case.is_impossible()
            }
            Rule::Part(atom) => {
                let Some(Atom::Part(formula)) = self.proof.atoms().get(atom as usize) else {
                    return false;
                };
                let given = clause.iter().find(|literal| literal.atom == atom);
                given.is_some_and(|given| case.structure(formula) == Some(given.positive))
            }
            Rule::Sum(factors) => self.sum_is_contradictory(clause, factors),
            Rule::Steps(hints) => {
                let mut assumed = Vec::with_capacity(clause.len() + hints.len());
                let holds = self.propagation_fails(step, hints, &mut assumed);
                for atom in assumed {
                    self.values[atom as usize] = None;
                }
                holds
            }
        }
    }

    /// Whether the negated literals, multiplied by the factors and added up, say `0 <= -1` or `0 < 0`.
    fn sum_is_contradictory(&mut self, clause: &[Literal], factors: &[Rational]) -> bool {
        let mut right = Rational::ZERO;
        let mut strict = false;
        let mut valid = true;
        for (literal, factor) in clause.iter().zip(factors) {
            let Atom::Linear {
                parts,
                bound,
                strict: below,
            } = &self.proof.atoms()[literal.atom as usize]
            else {
                return false;
            };
            valid &= factor.is_positive();
            if literal.positive {
                // Not `parts <= bound`, so `-parts < -bound`. Whole numbers are even at least `bound + 1`.
                let whole = !below && bound.is_integer() && self.is_whole(parts);
                right -= &(bound * factor);
                if whole {
                    right -= factor;
                }
                strict |= !below && !whole;
            } else {
                right += &(bound * factor);
                strict |= *below;
            }
            for (var, coefficient) in &**parts {
                let total = &mut self.totals[var.index()];
                if literal.positive {
                    *total -= &(coefficient * factor);
                } else {
                    *total += &(coefficient * factor);
                }
            }
        }
        for literal in clause {
            if let Atom::Linear { parts, .. } = &self.proof.atoms()[literal.atom as usize] {
                for (var, _) in &**parts {
                    valid &= std::mem::take(&mut self.totals[var.index()]).is_zero();
                }
            }
        }
        valid && (right.is_negative() || right.is_zero() && strict)
    }

    fn is_whole(&self, parts: &[(Var, Rational)]) -> bool {
        parts
            .iter()
            .all(|(var, coefficient)| coefficient.is_integer() && self.vars.is_int(*var))
    }

    /// Unit propagation over the hinted steps, assuming that no literal of the clause holds.
    fn propagation_fails(&mut self, step: usize, hints: &[u32], assumed: &mut Vec<u32>) -> bool {
        for literal in self.proof.step(step).0 {
            self.values[literal.atom as usize] = Some(!literal.positive);
            assumed.push(literal.atom);
        }
        for &hint in hints {
            if hint as usize >= step {
                return false;
            }
            let mut open = self.proof.step(hint as usize).0.iter().filter(|literal| {
                self.values[literal.atom as usize].is_none_or(|value| value == literal.positive)
            });
            let (only, more) = (open.next(), open.next());
            match (only, more) {
                (None, _) => return true,
                (Some(only), None) => {
                    self.values[only.atom as usize] = Some(only.positive);
                    assumed.push(only.atom);
                }
                _ => return false,
            }
        }
        false
    }
}

/// What declaring a variable promises about it.
fn axiom(vars: &Vars, var: Var) -> Formula {
    let info = vars.info(var);
    let lower = info.min.as_ref().map(|min| var.ge(min));
    let upper = info.max.as_ref().map(|max| var.le(max));
    let meaning = match &info.definition {
        None => Formula::TRUE,
        Some(Definition::Ite(when, [then, other])) => {
            (!when | var.eq(then)) & (when | var.eq(other))
        }
        Some(Definition::Max(terms)) => {
            Formula::and(terms.iter().map(|term| var.ge(term)))
                & Formula::or(terms.iter().map(|term| var.le(term)))
        }
        Some(Definition::Min(terms)) => {
            Formula::and(terms.iter().map(|term| var.le(term)))
                & Formula::or(terms.iter().map(|term| var.ge(term)))
        }
    };
    Formula::and([lower, upper].into_iter().flatten()) & meaning
}

/// The situation in which every literal of a clause is false.
struct Case<'a> {
    vars: &'a Vars,
    atoms: &'a [Atom],
    clause: &'a [Literal],
    /// Values of parts that occur more than once.
    known: HashMap<usize, Option<bool>>,
}

impl Case<'_> {
    /// The value of an atom, if the clause mentions it.
    fn lookup(&self, is_it: impl Fn(&Atom) -> bool) -> Option<bool> {
        let mentioned = self
            .clause
            .iter()
            .find(|literal| is_it(&self.atoms[literal.atom as usize]));
        mentioned.map(|literal| !literal.positive)
    }

    /// Whether the clause says one thing about a part and the opposite about what the part consists of, as for
    /// `!p & p` where `p` is `a | b`: its clause has the literals `a`, `b` and `!p`, and always holds.
    fn is_impossible(&mut self) -> bool {
        self.clause.iter().any(|literal| {
            let Atom::Part(formula) = &self.atoms[literal.atom as usize] else {
                return false;
            };
            self.structure(formula) == Some(literal.positive)
        })
    }

    /// The value the case gives a formula, if it settles it.
    fn value(&mut self, formula: &Formula) -> Option<bool> {
        let address = formula.address();
        let mentioned =
            self.lookup(|atom| matches!(atom, Atom::Part(part) if address.is_some() && part.address() == address));
        if mentioned.is_some() {
            return mentioned;
        }
        if !formula.is_shared() {
            return self.structure(formula);
        }
        let address = address.expect("only parts on the heap are shared");
        if let Some(value) = self.known.get(&address) {
            return *value;
        }
        let value = self.structure(formula);
        self.known.insert(address, value);
        value
    }

    /// The same, from the formula's parts.
    fn structure(&mut self, formula: &Formula) -> Option<bool> {
        match formula {
            Formula::Const(value) => Some(*value),
            Formula::Bool(var) => {
                self.lookup(|atom| matches!(atom, Atom::Bool(other) if other == var))
            }
            Formula::Linear(linear) => match linear.relation {
                Relation::Le => self.comparison(&linear.term, false),
                Relation::Lt => self.comparison(&linear.term, true),
                Relation::Eq => {
                    let at_most = self.comparison(&linear.term, false);
                    let at_least = self.comparison(&-&linear.term, false);
                    all([at_most, at_least])
                }
            },
            Formula::Not(inner) => self.value(inner).map(|value| !value),
            Formula::And(parts) => all(parts.iter().map(|part| self.value(part))),
            Formula::Or(parts) => all(parts
                .iter()
                .map(|part| self.value(part).map(|value| !value)))
            .map(|none| !none),
            Formula::Iff(parts) => Some(self.value(&parts[0])? == self.value(&parts[1])?),
            Formula::Ite(parts) => {
                let [when, then, other] = &**parts;
                match self.value(when) {
                    Some(true) => self.value(then),
                    Some(false) => self.value(other),
                    None => self
                        .value(then)
                        .filter(|value| self.value(other) == Some(*value)),
                }
            }
        }
    }

    /// The value of `term <= 0`, or `term < 0`, after bringing it into the form that atoms have.
    fn comparison(&self, term: &Term, strict: bool) -> Option<bool> {
        let parts = term.parts();
        let factors = parts.iter().map(|(_, factor)| factor);
        let shared = factors.fold(Rational::ZERO, |shared, factor| shared.gcd(factor));
        let flip = parts[0].1.is_negative();
        let scale = if flip { -shared } else { shared };
        // With coefficients divided by `scale`, `term` says `parts <= limit`, or with `flip`, `parts >= limit`, which
        // is the negation of `parts < limit`.
        let limit = -term.constant() / &scale;
        let mut below = strict != flip;
        let mut bound = limit;
        if parts.iter().all(|(var, _)| self.vars.is_int(*var)) {
            // Dividing by the greatest common divisor left whole coefficients.
            bound = if below {
                bound.ceil() - Rational::ONE
            } else {
                bound.floor()
            };
            below = false;
        }
        let same_parts = |other: &[(Var, Rational)]| {
            let mut pairs = parts.iter().zip(other);
            parts.len() == other.len() && pairs.all(|(a, b)| a.0 == b.0 && a.1 == &b.1 * &scale)
        };
        let holds = self.lookup(|atom| match atom {
            Atom::Linear {
                parts,
                bound: b,
                strict: s,
            } => *s == below && *b == bound && same_parts(parts),
            _ => false,
        });
        holds.map(|holds| holds != flip)
    }
}

/// Three-valued conjunction.
fn all(values: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut known = true;
    for value in values {
        match value {
            Some(true) => {}
            Some(false) => return Some(false),
            None => known = false,
        }
    }
    known.then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proof::{Fact, RuleData, StepData};
    use crate::solver::{Outcome, Solver};
    use crate::testing::Random;

    /// Facts that contradict each other only all together.
    fn random_contradiction(random: &mut Random) -> Option<(Solver, Proof)> {
        let mut solver = Solver::new();
        let numbers: Vec<Var> = (0..3)
            .map(|_| {
                if random.below(2) == 0 {
                    solver.int("")
                } else {
                    solver.real("")
                }
            })
            .collect();
        let flag = solver.boolean("");
        let comparison = |random: &mut Random, solver: &mut Solver| {
            let mut term = Term::from(random.between(-4, 4));
            for var in &numbers {
                term += *var * random.between(-2, 2);
            }
            if random.below(4) == 0 {
                term = solver.max([term, Term::from(numbers[0])]);
            }
            match random.below(3) {
                0 => term.le(0),
                1 => term.lt(0),
                _ => term.eq(0),
            }
        };
        for _ in 0..random.between(3, 6) {
            let (a, b) = (
                comparison(random, &mut solver),
                comparison(random, &mut solver),
            );
            solver.assert(match random.below(5) {
                0 => a | b,
                1 => a | flag,
                2 => a | !flag & b,
                3 => a.iff(b),
                _ => a,
            });
        }
        match solver.check() {
            Outcome::Unsat(proof) => Some((solver, proof)),
            _ => None,
        }
    }

    fn mutate(proof: &mut Proof, random: &mut Random) {
        let mut pick = |len: usize| (len > 0).then(|| random.below(len as u64) as usize);
        for _ in 0..3 {
            match pick(8).unwrap() {
                0 => {
                    if let Some(i) = pick(proof.factors.len()) {
                        proof.factors[i] = Rational::from([-1, 0, 1, 2, 3][pick(5).unwrap()]);
                    }
                }
                1 => {
                    if let (Some(i), Some(step)) =
                        (pick(proof.hints.len()), pick(proof.steps.len()))
                    {
                        proof.hints[i] = step as u32;
                    }
                }
                2 => {
                    if let Some(i) = pick(proof.literals.len()) {
                        proof.literals[i].positive ^= true;
                    }
                }
                3 => {
                    if let (Some(i), Some(atom)) =
                        (pick(proof.literals.len()), pick(proof.atoms.len()))
                    {
                        proof.literals[i].atom = atom as u32;
                    }
                }
                4 => {
                    if let Some(i) = pick(proof.steps.len()) {
                        proof.steps[i].count = proof.steps[i].count.saturating_sub(1);
                    }
                }
                5 => {
                    if let Some(i) = pick(proof.atoms.len())
                        && let Atom::Linear { bound, strict, .. } = &mut proof.atoms[i]
                    {
                        *bound +=
                            &Rational::new([-1, 1][pick(2).unwrap()], 1 + pick(2).unwrap() as i64);
                        *strict ^= pick(2) == Some(0);
                    }
                }
                6 => {
                    if let (Some(i), Some(fact)) = (pick(proof.steps.len()), pick(4))
                        && matches!(proof.steps[i].rule, RuleData::Fact(_))
                    {
                        proof.steps[i].rule = RuleData::Fact(Fact(fact as u32));
                    }
                }
                _ => {
                    proof.steps.truncate(pick(proof.steps.len()).unwrap_or(0));
                    if let Some(last) = proof.steps.last_mut() {
                        last.count = 0;
                    }
                }
            }
        }
    }

    /// Whatever is done to a proof, it never convinces the checker of something false.
    #[test]
    fn rejects_every_proof_of_satisfiable_facts() {
        let mut random = Random::new(10);
        let (mut contradictions, mut accepted) = (0, 0);
        while contradictions < 400 {
            let Some((solver, proof)) = random_contradiction(&mut random) else {
                continue;
            };
            contradictions += 1;
            assert!(verify(solver.vars(), solver.facts(), &proof));
            let core = solver.minimal_core(&proof);
            // Without one fact of a minimal core, the others of the core can hold.
            let missing = core[random.below(core.len() as u64) as usize];
            let mut satisfiable = vec![Formula::TRUE; solver.facts().len()];
            for fact in core.iter().filter(|fact| **fact != missing) {
                satisfiable[fact.index()] = solver.facts()[fact.index()].clone();
            }
            assert!(!verify(solver.vars(), &satisfiable, &proof));
            for _ in 0..100 {
                let mut forged = proof.clone();
                mutate(&mut forged, &mut random);
                assert!(!verify(solver.vars(), &satisfiable, &forged), "{forged:?}");
                accepted += usize::from(verify(solver.vars(), solver.facts(), &forged));
            }
        }
        // Most changes do some harm, but not all: the test would be pointless if every one was obvious.
        assert!(accepted > 100, "{accepted}");
    }

    fn single_step(
        atoms: Vec<Atom>,
        literals: &[(u32, bool)],
        rule: RuleData,
        factors: Vec<Rational>,
    ) -> Proof {
        let literals = literals.iter().map(|(atom, positive)| Literal {
            atom: *atom,
            positive: *positive,
        });
        let literals: Vec<_> = literals.collect();
        Proof {
            steps: vec![StepData {
                first: 0,
                count: literals.len() as u32,
                rule,
            }],
            atoms,
            literals,
            factors,
            hints: Vec::new(),
        }
    }

    #[test]
    fn negates_whole_and_real_limits_differently() {
        let mut solver = Solver::new();
        let (real, whole) = (solver.real("x"), solver.int("n"));
        // `x <= 1 || x >= 2` holds for whole numbers only.
        for (var, holds) in [(real, false), (whole, true)] {
            let limit = |factor: i64, bound: i64| Atom::Linear {
                parts: [(var, factor.into())].into(),
                bound: bound.into(),
                strict: false,
            };
            let proof = single_step(
                vec![limit(1, 1), limit(-1, -2)],
                &[(0, true), (1, true)],
                RuleData::Sum { first: 0 },
                vec![Rational::ONE, Rational::ONE],
            );
            let mut checker = Checker {
                vars: solver.vars(),
                proof: &proof,
                values: vec![None; 2],
                totals: vec![Rational::ZERO; 2],
            };
            assert_eq!(checker.step_holds(&[], 0), holds);
        }
    }

    /// A clause that can't be false is right, although the formula that it was made from isn't false then.
    #[test]
    fn accepts_clauses_that_always_hold() {
        let mut solver = Solver::new();
        let [a, b, c, d, e] =
            ["a", "b", "c", "d", "e"].map(|name| Formula::from(solver.boolean(name)));
        let (left, right) = (&a & &b, &c & &d);
        let part = &left | &right;
        let fact = e.clone().iff(Formula::and([!&part, part.clone()]));
        let facts = [fact, Formula::TRUE];
        let atoms = [e, left, right, part].map(|formula| match formula {
            Formula::Bool(var) => Atom::Bool(var),
            formula => Atom::Part(formula),
        });
        let holds = |literals: &[(u32, bool)], fact: u32| {
            let rule = RuleData::Fact(Fact(fact));
            let proof = single_step(atoms.to_vec(), literals, rule, Vec::new());
            let mut checker = Checker {
                vars: solver.vars(),
                proof: &proof,
                values: vec![None; 4],
                totals: Vec::new(),
            };
            checker.step_holds(&facts, 0)
        };
        let always = [(0, true), (1, true), (2, true), (3, false)];
        assert!(holds(&always, 0) && holds(&always, 1));
        for without in 1..4 {
            let mut some = always.to_vec();
            some.remove(without);
            assert!(!holds(&some, 1), "{some:?}");
        }
        assert!(!holds(&[(0, true), (1, true), (2, true), (3, true)], 1));
    }

    #[test]
    fn an_empty_proof_shows_nothing() {
        let solver = Solver::new();
        assert!(!verify(solver.vars(), &[Formula::FALSE], &Proof::default()));
        let proof = single_step(Vec::new(), &[], RuleData::Fact(Fact(0)), Vec::new());
        assert!(verify(solver.vars(), &[Formula::FALSE], &proof));
        assert!(!verify(solver.vars(), &[Formula::TRUE], &proof));
        assert!(!verify(solver.vars(), &[], &proof));
        let proof = single_step(Vec::new(), &[], RuleData::Sum { first: 0 }, Vec::new());
        assert!(!verify(solver.vars(), &[Formula::FALSE], &proof));
    }
}
