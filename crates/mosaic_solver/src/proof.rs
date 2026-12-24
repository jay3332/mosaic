//! Certificates that facts contradict each other.

use std::sync::Arc;

use crate::formula::Formula;
use crate::rational::Rational;
use crate::term::{BoolVar, Var};

/// One asserted formula, by its position among all that were asserted.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Fact(pub(crate) u32);

impl Fact {
    /// Its position in the order of assertion.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A statement that is true or false in a proof.
#[derive(Clone, Debug)]
pub enum Atom {
    /// The sum of variables times coefficients is at most `bound`, or below it if `strict`.
    ///
    /// Over integers with whole coefficients and a whole bound, the negation is "at least `bound + 1`". That is the
    /// only integer reasoning proofs need: branching is a pair of steps that use an atom and its negation, and
    /// rounding a derived bound is a contradiction with the negation of the rounded one.
    Linear {
        /// Variables with coefficients.
        parts: Arc<[(Var, Rational)]>,
        /// The right side.
        bound: Rational,
        /// `<` rather than `<=`.
        strict: bool,
    },
    /// A boolean variable.
    Bool(BoolVar),
    /// A part of an asserted formula, identified by its address.
    Part(Formula),
}

/// An atom or its negation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Literal {
    /// Index into [`Proof::atoms`].
    pub atom: u32,
    /// False for the negation.
    pub positive: bool,
}

/// Why at least one literal of a step's clause must hold.
#[derive(Clone, Copy, Debug)]
pub enum Rule<'a> {
    /// Otherwise this fact would be false.
    Fact(Fact),
    /// Otherwise this variable would be out of its declared bounds or wouldn't match its definition.
    Variable(Var),
    /// Otherwise the formula of this atom, an [`Atom::Part`], would not have the value the clause gives it.
    Part(u32),
    /// Otherwise the inequalities that the negated literals stand for, multiplied by these positive factors, would add
    /// up to `0 <= -1` or `0 < 0` (Farkas' lemma).
    Sum(&'a [Rational]),
    /// Negating the clause and going through these earlier steps in order, each leaves a single literal that can still
    /// hold, until one leaves none.
    Steps(&'a [u32]),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RuleData {
    Fact(Fact),
    Variable(Var),
    Part(u32),
    Sum { first: u32 },
    Steps { first: u32, count: u32 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StepData {
    pub(crate) first: u32,
    pub(crate) count: u32,
    pub(crate) rule: RuleData,
}

/// A derivation of a contradiction from asserted formulas, checked by [`verify`](crate::verify()).
///
/// A sequence of clauses, each of which must hold if the facts do. The last one is empty, so the facts can't all hold.
/// This is a tree of case splits whose leaves are sums of inequalities, except that equal subtrees are shared.
#[derive(Clone, Debug, Default)]
pub struct Proof {
    pub(crate) atoms: Vec<Atom>,
    pub(crate) literals: Vec<Literal>,
    pub(crate) factors: Vec<Rational>,
    pub(crate) hints: Vec<u32>,
    pub(crate) steps: Vec<StepData>,
}

impl Proof {
    /// The statements it talks about.
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// The number of steps.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether there are no steps. Such a proof shows nothing.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The clause a step derives, and why.
    pub fn step(&self, index: usize) -> (&[Literal], Rule<'_>) {
        let step = self.steps[index];
        let range = |first: u32, count: u32| first as usize..(first + count) as usize;
        let rule = match step.rule {
            RuleData::Fact(fact) => Rule::Fact(fact),
            RuleData::Variable(var) => Rule::Variable(var),
            RuleData::Part(atom) => Rule::Part(atom),
            RuleData::Sum { first } => Rule::Sum(&self.factors[range(first, step.count)]),
            RuleData::Steps { first, count } => Rule::Steps(&self.hints[range(first, count)]),
        };
        (&self.literals[range(step.first, step.count)], rule)
    }

    /// The facts it uses, in order. Together they are already contradictory.
    pub fn facts(&self) -> Vec<Fact> {
        let mut facts: Vec<Fact> = self
            .steps
            .iter()
            .filter_map(|step| match step.rule {
                RuleData::Fact(fact) => Some(fact),
                _ => None,
            })
            .collect();
        facts.sort_unstable();
        facts.dedup();
        facts
    }
}
