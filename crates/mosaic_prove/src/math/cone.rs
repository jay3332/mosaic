//! What a formula consists of and depends on.

use mosaic_solver::{BoolVar, Definition, Formula, Term};

use super::{Cx, LooseId};

impl Cx {
    /// Where the model is loose among the variables that some formulas depend on, in the order the places were found.
    pub fn loose_in(&self, formulas: &[Formula]) -> Vec<LooseId> {
        let mut found = Cone::new(self);
        for formula in formulas {
            found.formula(formula);
        }
        found.follow_facts();
        let mut ids = found.loose;
        ids.sort();
        ids.dedup();
        ids
    }

    /// Whether these are made of something that the model is loose about.
    pub fn is_loose(&self, formulas: &[Formula], terms: &[Term]) -> bool {
        let mut found = Cone::new(self);
        formulas.iter().for_each(|formula| found.formula(formula));
        terms.iter().for_each(|term| found.term(term));
        !found.loose.is_empty()
    }
}

/// The variables that formulas depend on, through definitions and facts.
struct Cone<'a> {
    cx: &'a Cx,
    numbers: Vec<bool>,
    truths: Vec<bool>,
    loose: Vec<LooseId>,
    grown: bool,
}

impl<'a> Cone<'a> {
    fn new(cx: &'a Cx) -> Self {
        Self {
            cx,
            numbers: vec![false; cx.solver.vars().numbers().len()],
            truths: vec![false; cx.solver.vars().bools().len()],
            loose: Vec::new(),
            grown: false,
        }
    }

    fn term(&mut self, term: &Term) {
        for (var, _) in term.parts() {
            if std::mem::replace(&mut self.numbers[var.index()], true) {
                continue;
            }
            self.grown = true;
            self.loose.extend(self.cx.loose_numbers.get(var));
            match &self.cx.solver.vars().info(*var).definition {
                Some(Definition::Ite(when, sides)) => {
                    self.formula(when);
                    sides.iter().for_each(|side| self.term(side));
                }
                Some(Definition::Max(terms) | Definition::Min(terms)) => {
                    terms.iter().for_each(|term| self.term(term));
                }
                None => {}
            }
        }
    }

    fn formula(&mut self, formula: &Formula) {
        each_atom(formula, &mut |atom| match atom {
            Atom::Truth(var) => {
                if !std::mem::replace(&mut self.truths[var.index()], true) {
                    self.grown = true;
                    self.loose.extend(self.cx.loose_truths.get(&var));
                }
            }
            Atom::Term(term) => self.term(term),
        });
    }

    fn touches(&self, formula: &Formula) -> bool {
        let mut touches = false;
        each_atom(formula, &mut |atom| {
            touches |= match atom {
                Atom::Truth(var) => self.truths[var.index()],
                Atom::Term(term) => term
                    .parts()
                    .iter()
                    .any(|(var, _)| self.numbers[var.index()]),
            };
        });
        touches
    }

    fn follow_facts(&mut self) {
        let facts = self.cx.solver.facts();
        let mut left: Vec<&Formula> = facts.iter().collect();
        while std::mem::take(&mut self.grown) {
            let (now, later): (Vec<_>, Vec<_>) = left.into_iter().partition(|f| self.touches(f));
            now.into_iter().for_each(|fact| self.formula(fact));
            left = later;
        }
    }
}

/// A part of a formula that isn't a formula.
pub(crate) enum Atom<'a> {
    Truth(BoolVar),
    Term(&'a Term),
}

/// Calls `f` for every variable and term in a formula.
pub(crate) fn each_atom<'a>(formula: &'a Formula, f: &mut dyn FnMut(Atom<'a>)) {
    match formula {
        Formula::Const(_) => {}
        Formula::Bool(var) => f(Atom::Truth(*var)),
        Formula::Linear(linear) => f(Atom::Term(&linear.term)),
        Formula::Not(inner) => each_atom(inner, f),
        Formula::And(parts) | Formula::Or(parts) => parts.iter().for_each(|p| each_atom(p, f)),
        Formula::Iff(parts) => parts.iter().for_each(|p| each_atom(p, f)),
        Formula::Ite(parts) => parts.iter().for_each(|p| each_atom(p, f)),
    }
}

/// Whether a formula has more than this many parts. Formulas that share parts can be larger than memory, so this stops early.
pub(crate) fn is_larger_than(formula: &Formula, most: usize) -> bool {
    let mut left = vec![formula];
    let mut count = 0;
    while let Some(formula) = left.pop() {
        count += 1;
        if count + left.len() > most {
            return true;
        }
        match formula {
            Formula::Const(_) | Formula::Bool(_) | Formula::Linear(_) => {}
            Formula::Not(inner) => left.push(inner),
            Formula::And(parts) | Formula::Or(parts) => {
                if parts.len() > most {
                    return true;
                }
                left.extend(parts.iter());
            }
            Formula::Iff(parts) => left.extend(parts.iter()),
            Formula::Ite(parts) => left.extend(parts.iter()),
        }
    }
    false
}

/// True for `true`.
pub(crate) fn is_true(f: &Formula) -> bool {
    matches!(f, Formula::Const(true))
}

/// True for `false`.
pub(crate) fn is_false(f: &Formula) -> bool {
    matches!(f, Formula::Const(false))
}
