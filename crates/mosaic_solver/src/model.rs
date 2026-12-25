//! Values that satisfy what was asserted.

use std::collections::{HashMap, HashSet};

use crate::formula::Formula;
use crate::rational::Rational;
use crate::term::{BoolVar, Term, Var};
use crate::vars::{Definition, Sort, VarInfo, Vars};

/// A value for every variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    numbers: Vec<Rational>,
    truths: Vec<bool>,
}

impl Model {
    /// Fills in variables that nothing depends on: defined ones as their definition says, others as close to 0 as
    /// their bounds allow.
    pub(crate) fn complete(vars: &Vars, known: Vec<Option<Rational>>, truths: Vec<bool>) -> Self {
        let mut truths = truths;
        truths.resize(vars.bools().len(), false);
        let mut model = Self {
            numbers: Vec::with_capacity(vars.numbers().len()),
            truths,
        };
        let mut known = known.into_iter();
        for (_, info) in vars.numbers() {
            let value = known
                .next()
                .flatten()
                .unwrap_or_else(|| match &info.definition {
                    Some(definition) => model.defined(definition),
                    None => closest_to_zero(info),
                });
            model.numbers.push(value);
        }
        model
    }

    /// The value of a variable.
    pub fn number(&self, var: Var) -> &Rational {
        &self.numbers[var.index()]
    }

    /// The value of a boolean variable.
    pub fn truth(&self, var: BoolVar) -> bool {
        self.truths[var.index()]
    }

    /// Whether it was found after all variables of a term were made. It has no value for later ones.
    pub fn knows(&self, term: &Term) -> bool {
        let mut vars = term.parts().iter().map(|(var, _)| var.index());
        vars.all(|index| index < self.numbers.len())
    }

    /// The same for a formula.
    pub fn knows_all_of(&self, formula: &Formula) -> bool {
        self.knows_all_but(formula, &mut HashSet::new())
    }

    /// `seen` are parts that occur more than once and are known.
    fn knows_all_but(&self, formula: &Formula, seen: &mut HashSet<usize>) -> bool {
        if formula.is_shared()
            && let Some(address) = formula.address()
            && !seen.insert(address)
        {
            return true;
        }
        let mut all = |parts: &[Formula]| parts.iter().all(|part| self.knows_all_but(part, seen));
        match formula {
            Formula::Const(_) => true,
            Formula::Bool(var) => var.index() < self.truths.len(),
            Formula::Linear(linear) => self.knows(&linear.term),
            Formula::Not(inner) => self.knows_all_but(inner, seen),
            Formula::And(parts) | Formula::Or(parts) => all(parts),
            Formula::Iff(parts) => all(&parts[..]),
            Formula::Ite(parts) => all(&parts[..]),
        }
    }

    /// The value of a term.
    pub fn eval(&self, term: &Term) -> Rational {
        let mut value = term.constant().clone();
        for (var, coefficient) in term.parts() {
            value.add_product(coefficient, self.number(*var));
        }
        value
    }

    /// Whether a formula is true.
    pub fn holds(&self, formula: &Formula) -> bool {
        self.holds_with(formula, &mut HashMap::new())
    }

    /// `known` has the values of parts that occur more than once.
    fn holds_with(&self, formula: &Formula, known: &mut HashMap<usize, bool>) -> bool {
        let shared = if formula.is_shared() {
            formula.address()
        } else {
            None
        };
        if let Some(value) = shared.and_then(|address| known.get(&address)) {
            return *value;
        }
        let value = match formula {
            Formula::Const(value) => *value,
            Formula::Bool(var) => self.truth(*var),
            Formula::Linear(linear) => linear.relation.holds(&self.eval(&linear.term)),
            Formula::Not(inner) => !self.holds_with(inner, known),
            Formula::And(parts) => parts.iter().all(|part| self.holds_with(part, known)),
            Formula::Or(parts) => parts.iter().any(|part| self.holds_with(part, known)),
            Formula::Iff(parts) => {
                self.holds_with(&parts[0], known) == self.holds_with(&parts[1], known)
            }
            Formula::Ite(parts) => {
                let chosen = if self.holds_with(&parts[0], known) {
                    &parts[1]
                } else {
                    &parts[2]
                };
                self.holds_with(chosen, known)
            }
        };
        if let Some(address) = shared {
            known.insert(address, value);
        }
        value
    }

    /// Whether every variable is within its declared bounds, whole if it should be, and as its definition says.
    pub fn respects(&self, vars: &Vars) -> bool {
        self.numbers.len() == vars.numbers().len()
            && vars.numbers().zip(&self.numbers).all(|((_, info), value)| {
                (info.sort == Sort::Real || value.is_integer())
                    && info.min.as_ref().is_none_or(|min| min <= value)
                    && info.max.as_ref().is_none_or(|max| max >= value)
                    && info
                        .definition
                        .as_ref()
                        .is_none_or(|definition| self.defined(definition) == *value)
            })
    }

    fn defined(&self, definition: &Definition) -> Rational {
        match definition {
            Definition::Ite(when, [then, other]) => {
                self.eval(if self.holds(when) { then } else { other })
            }
            Definition::Max(terms) => terms
                .iter()
                .map(|term| self.eval(term))
                .max()
                .unwrap_or_default(),
            Definition::Min(terms) => terms
                .iter()
                .map(|term| self.eval(term))
                .min()
                .unwrap_or_default(),
        }
    }
}

fn closest_to_zero(info: &VarInfo) -> Rational {
    let round = |bound: &Rational, up: bool| match (info.sort, up) {
        (Sort::Real, _) => bound.clone(),
        (Sort::Int, true) => bound.ceil(),
        (Sort::Int, false) => bound.floor(),
    };
    match (&info.min, &info.max) {
        (Some(min), _) if min.is_positive() => round(min, true),
        (_, Some(max)) if max.is_negative() => round(max, false),
        _ => Rational::ZERO,
    }
}
