//! From formulas to clauses over propositions.
//!
//! Conjunctions and disjunctions become clauses directly. A part that is nested deeper gets a proposition of its own,
//! which implies the part (or, where the part is negated, is implied by it), so formulas never blow up.

use std::collections::HashSet;

use super::log::Origin;
use super::{Engine, Limit, NONE, Prop, PropKind, Reason, Sum, note_reliance};
use crate::formula::{Formula, Relation};
use crate::index::hash_of;
use crate::literal::Lit;
use crate::proof::Fact;
use crate::rational::Rational;
use crate::simplex::{Quantity, Side};
use crate::term::{BoolVar, Term, Var};
use crate::vars::{Definition, Vars};

/// A literal that says the same as an inequality.
pub(super) struct Scaled {
    pub(super) literal: Lit,
    /// What the inequality's left side was divided by to get the sum that the literal limits. Positive.
    pub(super) shared: Rational,
}

impl Engine {
    /// Adds a formula that must hold.
    pub(crate) fn assert(&mut self, vars: &Vars, fact: Fact, formula: &Formula) {
        self.backtrack(0);
        self.emit(vars, formula, true, None, Origin::Fact(fact));
        self.state_axioms(vars);
    }

    /// Makes sure that the variable takes part, even if no formula mentions it.
    pub(crate) fn include(&mut self, vars: &Vars, var: Var) {
        self.backtrack(0);
        self.quantity(vars, var);
        self.state_axioms(vars);
    }

    /// Follows the value of a term, without its constant.
    pub(crate) fn track(&mut self, vars: &Vars, term: &Term) -> Quantity {
        self.backtrack(0);
        let parts: Vec<_> = term
            .parts()
            .iter()
            .map(|(var, factor)| (self.quantity(vars, *var), factor.clone()))
            .collect();
        self.state_axioms(vars);
        let quantity = self.simplex.add_sum(&parts);
        let whole = term
            .parts()
            .iter()
            .all(|(var, factor)| factor.is_integer() && vars.is_int(*var));
        self.add_quantity(term.parts().into(), whole);
        quantity
    }

    /// Writes clauses that hold exactly if `formula` has the value `sign`, or if `guard` holds.
    fn emit(
        &mut self,
        vars: &Vars,
        formula: &Formula,
        sign: bool,
        guard: Option<Lit>,
        origin: Origin,
    ) {
        self.emit_but(vars, formula, sign, guard, origin, &mut HashSet::new());
    }

    /// The same without the shared parts that have been here with their sign.
    fn emit_but(
        &mut self,
        vars: &Vars,
        formula: &Formula,
        sign: bool,
        guard: Option<Lit>,
        origin: Origin,
        done: &mut HashSet<(usize, bool)>,
    ) {
        if is_done(formula, sign, done) {
            return;
        }
        let clause = |parts: &[(&Formula, bool)], engine: &mut Self| {
            let mut literals = Vec::with_capacity(4);
            literals.extend(guard);
            let mut done = HashSet::new();
            if parts
                .iter()
                .all(|(part, sign)| engine.disjuncts(vars, part, *sign, &mut literals, &mut done))
            {
                engine.add_clause(literals, origin);
            }
        };
        match formula {
            Formula::Not(inner) => self.emit_but(vars, inner, !sign, guard, origin, done),
            Formula::And(parts) if sign => parts
                .iter()
                .for_each(|part| self.emit_but(vars, part, sign, guard, origin, done)),
            Formula::Or(parts) if !sign => parts
                .iter()
                .for_each(|part| self.emit_but(vars, part, sign, guard, origin, done)),
            Formula::Linear(linear) if sign && linear.relation == Relation::Eq => {
                for term in [linear.term.clone(), -&linear.term] {
                    let literal = self.compare(vars, &term, false).literal;
                    self.add_clause(guard.into_iter().chain([literal]).collect(), origin);
                }
            }
            Formula::Iff(parts) => {
                let [left, right] = &**parts;
                clause(&[(left, true), (right, !sign)], self);
                clause(&[(left, false), (right, sign)], self);
            }
            Formula::Ite(parts) => {
                let [when, then, other] = &**parts;
                clause(&[(when, false), (then, sign)], self);
                clause(&[(when, true), (other, sign)], self);
            }
            _ => clause(&[(formula, sign)], self),
        }
    }

    /// Adds literals of which one holds exactly if `formula` has the value `sign`. False if it always does.
    /// `done` are the shared parts that have been here with their sign: their literals are there already.
    fn disjuncts(
        &mut self,
        vars: &Vars,
        formula: &Formula,
        sign: bool,
        out: &mut Vec<Lit>,
        done: &mut HashSet<(usize, bool)>,
    ) -> bool {
        if is_done(formula, sign, done) {
            return true;
        }
        match formula {
            Formula::Const(value) => return *value != sign,
            Formula::Not(inner) => return self.disjuncts(vars, inner, !sign, out, done),
            Formula::Bool(var) => out.push(self.bool_literal(*var, sign)),
            Formula::Or(parts) if sign => {
                return parts
                    .iter()
                    .all(|part| self.disjuncts(vars, part, sign, out, done));
            }
            Formula::And(parts) if !sign => {
                return parts
                    .iter()
                    .all(|part| self.disjuncts(vars, part, sign, out, done));
            }
            Formula::Linear(linear) => {
                let term = &linear.term;
                match linear.relation {
                    Relation::Le | Relation::Lt => {
                        let literal = self
                            .compare(vars, term, linear.relation == Relation::Lt)
                            .literal;
                        out.push(if sign { literal } else { !literal });
                    }
                    Relation::Eq if sign => out.push(self.part(vars, formula, sign)),
                    Relation::Eq => {
                        out.push(self.compare(vars, term, true).literal);
                        out.push(self.compare(vars, &-term, true).literal);
                    }
                }
            }
            _ => out.push(self.part(vars, formula, sign)),
        }
        true
    }

    /// The literal for a formula that isn't a disjunction, defined at least as far as `sign` needs it.
    fn part(&mut self, vars: &Vars, formula: &Formula, sign: bool) -> Lit {
        let address = formula
            .address()
            .expect("constants and variables have no parts");
        let hash = hash_of(address);
        let address_of = |props: &[Prop], prop: u32| match &props[prop as usize].kind {
            PropKind::Part(part) => part.address(),
            _ => None,
        };
        let found = self
            .part_index
            .find(hash, |prop| address_of(&self.props, prop) == Some(address));
        let prop = found.unwrap_or_else(|| {
            // The value that doesn't demand anything of the formula.
            let prop = self.add_prop(PropKind::Part(formula.clone()), !sign);
            let props = &self.props;
            self.part_index.insert(hash, prop, |prop| {
                hash_of(address_of(props, prop).unwrap_or(0))
            });
            prop
        });
        let literal = Lit::new(prop, sign);
        if !std::mem::replace(
            &mut self.props[prop as usize].defined[usize::from(sign)],
            true,
        ) {
            self.emit(vars, formula, sign, Some(!literal), Origin::Part(prop));
        }
        literal
    }

    fn bool_literal(&mut self, var: BoolVar, sign: bool) -> Lit {
        if var.index() >= self.bools.len() {
            self.bools.resize(var.index() + 1, NONE);
        }
        if self.bools[var.index()] == NONE {
            self.bools[var.index()] = self.add_prop(PropKind::Bool(var), false);
        }
        Lit::new(self.bools[var.index()], sign)
    }

    /// The literal for `term <= 0`, or `term < 0`.
    pub(super) fn compare(&mut self, vars: &Vars, term: &Term, strict: bool) -> Scaled {
        let factors = term.parts().iter().map(|(_, factor)| factor);
        let shared = factors.fold(Rational::ZERO, |shared, factor| shared.gcd(factor));
        // Atoms limit sums from above, with coprime whole coefficients of which the first is positive. A lower limit
        // is the negation of an upper one.
        let flip = term.parts()[0].1.is_negative();
        let (quantity, limit) = if shared.is_one() && !flip {
            (self.sum(vars, term.parts()), -term.constant())
        } else {
            let scale = if flip { -&shared } else { shared.clone() };
            let parts: Vec<_> = term
                .parts()
                .iter()
                .map(|(var, factor)| (*var, factor / &scale))
                .collect();
            (self.sum(vars, &parts), -term.constant() / scale)
        };
        let below = strict != flip;
        let (bound, below) = match (self.sums[quantity.index()].whole, below) {
            (true, true) => (limit.ceil() - Rational::ONE, false),
            (true, false) => (limit.floor(), false),
            (false, below) => (limit, below),
        };
        let prop = self.limit(quantity, bound, below);
        Scaled {
            literal: Lit::new(prop, !flip),
            shared,
        }
    }

    /// The quantity for a sum in canonical form.
    fn sum(&mut self, vars: &Vars, parts: &[(Var, Rational)]) -> Quantity {
        if let [(var, _)] = parts {
            return self.quantity(vars, *var);
        }
        let hash = hash_of(parts);
        if let Some(found) = self.sum_index.find(hash, |quantity| {
            *self.sums[quantity as usize].parts == *parts
        }) {
            return Quantity(found);
        }
        let tracked: Vec<_> = parts
            .iter()
            .map(|(var, factor)| (self.quantity(vars, *var), factor.clone()))
            .collect();
        let quantity = self.simplex.add_sum(&tracked);
        self.add_quantity(parts.into(), parts.iter().all(|(var, _)| vars.is_int(*var)));
        let sums = &self.sums;
        self.sum_index.insert(hash, quantity.0, |quantity| {
            hash_of(&*sums[quantity as usize].parts)
        });
        quantity
    }

    fn quantity(&mut self, vars: &Vars, var: Var) -> Quantity {
        if var.index() >= self.quantities.len() {
            self.quantities.resize(var.index() + 1, None);
        }
        if let Some(quantity) = self.quantities[var.index()] {
            return quantity;
        }
        let quantity = self.simplex.add_variable();
        self.add_quantity([(var, Rational::ONE)].into(), vars.is_int(var));
        self.quantities[var.index()] = Some(quantity);
        self.pending.push(var);
        quantity
    }

    fn add_quantity(&mut self, parts: std::sync::Arc<[(Var, Rational)]>, whole: bool) {
        self.sums.push(Sum {
            parts,
            whole,
            lowest: NONE,
        });
    }

    /// The proposition that a quantity is at most `bound`, or below it.
    fn limit(&mut self, quantity: Quantity, bound: Rational, strict: bool) -> u32 {
        let mut limit = Limit {
            quantity,
            bound,
            strict,
            lower: NONE,
            higher: self.sums[quantity.index()].lowest,
        };
        let upper = limit.upper();
        while let Some(PropKind::Linear(next)) =
            self.props.get(limit.higher as usize).map(|prop| &prop.kind)
        {
            match next.upper().cmp(&upper) {
                std::cmp::Ordering::Less => {
                    (limit.lower, limit.higher) = (limit.higher, next.higher)
                }
                std::cmp::Ordering::Equal => return limit.higher,
                std::cmp::Ordering::Greater => break,
            }
        }
        let (lower, higher) = (limit.lower, limit.higher);
        let beyond = limit.beyond(self.sums[quantity.index()].whole);
        let prop = self.add_prop(PropKind::Linear(limit), false);
        match self
            .props
            .get_mut(lower as usize)
            .map(|prop| &mut prop.kind)
        {
            Some(PropKind::Linear(lower)) => lower.higher = prop,
            _ => self.sums[quantity.index()].lowest = prop,
        }
        if let Some(PropKind::Linear(higher)) = self
            .props
            .get_mut(higher as usize)
            .map(|prop| &mut prop.kind)
        {
            higher.lower = prop;
        }
        // Bounds that are known already may settle it.
        let implied_by = |side: Side, implies: &dyn Fn(&crate::delta::Delta) -> bool| {
            let bound = self.simplex.bound(quantity, side);
            bound
                .filter(|bound| implies(&bound.value))
                .map(|bound| bound.reason)
        };
        if let Some(reason) = implied_by(Side::Upper, &|value| *value <= upper) {
            self.assign(Lit::new(prop, true), Reason::Implied(reason));
        } else if let Some(reason) = implied_by(Side::Lower, &|value| *value >= beyond) {
            self.assign(Lit::new(prop, false), Reason::Implied(reason));
        }
        prop
    }

    /// States the bounds and definitions of variables that started to take part.
    fn state_axioms(&mut self, vars: &Vars) {
        while let Some(var) = self.pending.pop() {
            let origin = Origin::Variable(var);
            let info = vars.info(var);
            let mut state = |formula: Formula| self.emit(vars, &formula, true, None, origin);
            if let Some(min) = &info.min {
                state(var.ge(min));
            }
            if let Some(max) = &info.max {
                state(var.le(max));
            }
            match &info.definition {
                None => {}
                Some(Definition::Ite(when, [then, other])) => {
                    let unless = !when;
                    state(&unless | var.le(then));
                    state(unless | var.ge(then));
                    state(when | var.le(other));
                    state(when | var.ge(other));
                }
                Some(Definition::Max(terms)) => {
                    terms.iter().for_each(|term| state(var.ge(term)));
                    state(Formula::or(terms.iter().map(|term| var.le(term))));
                }
                Some(Definition::Min(terms)) => {
                    terms.iter().for_each(|term| state(var.le(term)));
                    state(Formula::or(terms.iter().map(|term| var.ge(term))));
                }
            }
        }
    }

    /// Adds a clause that is given rather than derived. Must be called before any decision.
    fn add_clause(&mut self, mut literals: Vec<Lit>, origin: Origin) {
        debug_assert_eq!(self.level(), 0);
        literals.sort_unstable();
        literals.dedup();
        let always_true = literals.windows(2).any(|pair| pair[0] == !pair[1]);
        if self.refuted.is_some()
            || always_true
            || literals
                .iter()
                .any(|literal| self.value(*literal) == Some(true))
        {
            return;
        }
        let step = self.log.given(&literals, origin);
        // Watch literals that can still hold.
        literals.sort_by_key(|literal| self.value(*literal).is_some());
        match literals
            .iter()
            .filter(|literal| self.value(**literal).is_none())
            .count()
        {
            0 => self.learn_from(step),
            1 => self.assign(literals[0], Reason::Step(step)),
            _ => {
                note_reliance(&mut self.props, self.clauses.len(), &literals);
                self.clauses.add(&literals, step, false, 0);
            }
        }
    }
}

/// Whether a part that is in several places has been there with this sign. It is from now on.
fn is_done(formula: &Formula, sign: bool, done: &mut HashSet<(usize, bool)>) -> bool {
    let shared = formula.address().filter(|_| formula.is_shared());
    shared.is_some_and(|address| !done.insert((address, sign)))
}
