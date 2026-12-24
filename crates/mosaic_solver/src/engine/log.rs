//! Remembers how every clause was derived, and turns that into a proof when it is asked for.

use super::{Engine, PropKind, Reason};
use crate::literal::Lit;
use crate::proof::{Atom, Fact, Literal, Proof, RuleData, StepData};
use crate::rational::Rational;
use crate::term::Var;

/// Why a clause holds. See [`Rule`](crate::proof::Rule).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Origin {
    Fact(Fact),
    Variable(Var),
    /// The meaning of a proposition that stands for part of a formula.
    Part(u32),
}

#[derive(Clone, Copy)]
enum Derivation {
    Given(Origin),
    /// Factors start here, one per literal.
    Sum(u32),
    Hints {
        first: u32,
        count: u32,
    },
}

/// Something a derivation refers to.
#[derive(Clone, Copy)]
pub(crate) enum Hint {
    Step(u32),
    /// That the proposition has the value it was given before any decision.
    Settled(u32),
}

#[derive(Clone, Copy)]
struct Entry {
    first: u32,
    count: u32,
    derivation: Derivation,
}

#[derive(Clone, Default)]
pub(crate) struct Log {
    entries: Vec<Entry>,
    literals: Vec<Lit>,
    factors: Vec<Rational>,
    hints: Vec<Hint>,
}

impl Log {
    fn push(&mut self, literals: impl IntoIterator<Item = Lit>, derivation: Derivation) -> u32 {
        let first = self.literals.len() as u32;
        self.literals.extend(literals);
        self.entries.push(Entry {
            first,
            count: self.literals.len() as u32 - first,
            derivation,
        });
        self.entries.len() as u32 - 1
    }

    pub(crate) fn given(&mut self, literals: &[Lit], origin: Origin) -> u32 {
        self.push(literals.iter().copied(), Derivation::Given(origin))
    }

    /// The literals, taken as true, contradict each other when added up with these factors.
    pub(crate) fn sum(&mut self, contradiction: &[(Lit, Rational)]) -> u32 {
        let first = self.factors.len() as u32;
        self.factors
            .extend(contradiction.iter().map(|(_, factor)| factor.clone()));
        self.push(
            contradiction.iter().map(|(literal, _)| !*literal),
            Derivation::Sum(first),
        )
    }

    pub(crate) fn derived(
        &mut self,
        literals: &[Lit],
        hints: impl IntoIterator<Item = Hint>,
    ) -> u32 {
        let first = self.hints.len() as u32;
        self.hints.extend(hints);
        let count = self.hints.len() as u32 - first;
        self.push(literals.iter().copied(), Derivation::Hints { first, count })
    }

    pub(crate) fn literals(&self, step: u32) -> &[Lit] {
        let entry = self.entries[step as usize];
        &self.literals[entry.first as usize..][..entry.count as usize]
    }
}

/// What still has to be written, in reverse order.
#[derive(Clone, Copy)]
enum Task {
    Visit(Hint),
    Write(Hint),
}

const UNWRITTEN: u32 = u32::MAX;

/// Copies what a step depends on into a proof, renumbered.
struct Writer<'a> {
    engine: &'a Engine,
    proof: Proof,
    /// New number of each step, atom, and settled proposition.
    steps: Vec<u32>,
    atoms: Vec<u32>,
    settled: Vec<u32>,
}

impl Engine {
    /// The proof that ends with this step.
    pub(crate) fn proof(&self, last: u32) -> Proof {
        let mut writer = Writer {
            engine: self,
            proof: Proof::default(),
            steps: vec![UNWRITTEN; self.log.entries.len()],
            atoms: vec![UNWRITTEN; self.props.len()],
            settled: vec![UNWRITTEN; self.props.len()],
        };
        let mut tasks = vec![Task::Visit(Hint::Step(last))];
        while let Some(task) = tasks.pop() {
            match task {
                Task::Visit(hint) if writer.number(hint) == UNWRITTEN => {
                    tasks.push(Task::Write(hint));
                    writer.dependencies(hint, |hint| tasks.push(Task::Visit(hint)));
                }
                Task::Write(hint) if writer.number(hint) == UNWRITTEN => writer.write(hint),
                _ => {}
            }
        }
        writer.proof
    }
}

impl Writer<'_> {
    fn number(&self, hint: Hint) -> u32 {
        match hint {
            Hint::Step(step) => self.steps[step as usize],
            Hint::Settled(prop) => self.settled[prop as usize],
        }
    }

    fn dependencies(&self, hint: Hint, mut visit: impl FnMut(Hint)) {
        let log = &self.engine.log;
        match hint {
            Hint::Step(step) => {
                if let Derivation::Hints { first, count } = log.entries[step as usize].derivation {
                    log.hints[first as usize..][..count as usize]
                        .iter()
                        .copied()
                        .for_each(visit);
                }
            }
            Hint::Settled(prop) => {
                let step = match self.engine.props[prop as usize].reason {
                    Reason::Implied(by) => return visit(Hint::Settled(by.prop() as u32)),
                    Reason::Clause(clause) => self.engine.clauses.step(clause),
                    Reason::Step(step) => step,
                    Reason::Decision => unreachable!("settled propositions aren't decided"),
                };
                visit(Hint::Step(step));
                for literal in log.literals(step) {
                    if literal.prop() != prop as usize {
                        visit(Hint::Settled(literal.prop() as u32));
                    }
                }
            }
        }
    }

    fn write(&mut self, hint: Hint) {
        let engine = self.engine;
        match hint {
            Hint::Step(step) => {
                let entry = engine.log.entries[step as usize];
                let rule = match entry.derivation {
                    Derivation::Given(Origin::Fact(fact)) => RuleData::Fact(fact),
                    Derivation::Given(Origin::Variable(var)) => RuleData::Variable(var),
                    Derivation::Given(Origin::Part(prop)) => {
                        RuleData::Part(self.atom(prop as usize))
                    }
                    Derivation::Sum(first) => self.write_factors(
                        &engine.log.factors[first as usize..][..entry.count as usize],
                    ),
                    Derivation::Hints { first, count } => self.write_hints(
                        engine.log.hints[first as usize..][..count as usize]
                            .iter()
                            .copied(),
                    ),
                };
                self.steps[step as usize] =
                    self.write_step(engine.log.literals(step).iter().copied(), rule);
            }
            Hint::Settled(prop) => {
                let literal = Lit::new(prop, engine.values[prop as usize] == Some(true));
                let (source, others) = match engine.props[prop as usize].reason {
                    Reason::Implied(by) => {
                        let rule = self.write_factors(&[Rational::ONE, Rational::ONE]);
                        (
                            self.write_step([!by, literal], rule),
                            vec![by.prop() as u32],
                        )
                    }
                    reason => {
                        let step = match reason {
                            Reason::Clause(clause) => engine.clauses.step(clause),
                            Reason::Step(step) => step,
                            _ => unreachable!("settled propositions aren't decided"),
                        };
                        let others = engine
                            .log
                            .literals(step)
                            .iter()
                            .map(|literal| literal.prop() as u32);
                        (
                            self.steps[step as usize],
                            others.filter(|other| *other != prop).collect(),
                        )
                    }
                };
                self.settled[prop as usize] = if others.is_empty() {
                    source
                } else {
                    let first = self.proof.hints.len() as u32;
                    self.proof
                        .hints
                        .extend(others.iter().map(|other| self.settled[*other as usize]));
                    self.proof.hints.push(source);
                    let count = others.len() as u32 + 1;
                    self.write_step([literal], RuleData::Steps { first, count })
                };
            }
        }
    }

    fn write_factors(&mut self, factors: &[Rational]) -> RuleData {
        let first = self.proof.factors.len() as u32;
        self.proof.factors.extend_from_slice(factors);
        RuleData::Sum { first }
    }

    fn write_hints(&mut self, hints: impl Iterator<Item = Hint>) -> RuleData {
        let first = self.proof.hints.len() as u32;
        for hint in hints {
            self.proof.hints.push(self.number(hint));
        }
        let count = self.proof.hints.len() as u32 - first;
        RuleData::Steps { first, count }
    }

    fn write_step(&mut self, literals: impl IntoIterator<Item = Lit>, rule: RuleData) -> u32 {
        let first = self.proof.literals.len() as u32;
        for literal in literals {
            let atom = self.atom(literal.prop());
            self.proof.literals.push(Literal {
                atom,
                positive: literal.is_positive(),
            });
        }
        let count = self.proof.literals.len() as u32 - first;
        self.proof.steps.push(StepData { first, count, rule });
        self.proof.steps.len() as u32 - 1
    }

    fn atom(&mut self, prop: usize) -> u32 {
        if self.atoms[prop] == UNWRITTEN {
            self.atoms[prop] = self.proof.atoms.len() as u32;
            self.proof.atoms.push(match &self.engine.props[prop].kind {
                PropKind::Linear(limit) => Atom::Linear {
                    parts: self.engine.sums[limit.quantity.index()].parts.clone(),
                    bound: limit.bound.clone(),
                    strict: limit.strict,
                },
                PropKind::Bool(var) => Atom::Bool(*var),
                PropKind::Part(formula) => Atom::Part(formula.clone()),
            });
        }
        self.atoms[prop]
    }
}
