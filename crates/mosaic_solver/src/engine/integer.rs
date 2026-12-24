//! Whole numbers: turning values that satisfy all inequalities into ones where integer variables are whole.

use super::{Engine, Reason};
use crate::delta::Delta;
use crate::literal::Lit;
use crate::rational::Rational;
use crate::simplex::{Quantity, Side};
use crate::term::{Term, Var};
use crate::vars::Vars;

/// Bounds times factors: upper bounds times positive ones, lower bounds times negative ones.
type Combination = Vec<(Quantity, Rational)>;

/// Cuts with larger coefficients than this do more harm than good.
const LARGEST_COEFFICIENT: i64 = 1 << 16;
/// Rounds of cuts before each branch, while there are few branches.
const CUT_ROUNDS: u32 = 4;
/// Largest system of equations to solve over the integers.
const LARGEST_SYSTEM: usize = 64;

impl Engine {
    /// The integer variables whose values aren't whole.
    pub(super) fn fractional<'a>(&'a self, vars: &'a Vars) -> impl Iterator<Item = Quantity> + 'a {
        let quantities = self.quantities.iter().enumerate();
        quantities.filter_map(|(var, quantity)| {
            let quantity = (*quantity)?;
            (vars.is_int(Var(var as u32)) && !self.simplex.value(quantity).is_integer())
                .then_some(quantity)
        })
    }

    /// Called when all propositions have values. Returns true if integer variables are whole. Otherwise adds
    /// something that excludes the current values, for the search to continue with.
    pub(super) fn make_whole(&mut self, vars: &Vars) -> bool {
        if self.fractional(vars).next().is_none() {
            return true;
        }
        if let Some(combination) = self.indivisible_row()
            && self.add_cut(vars, &combination)
        {
            return false;
        }
        // The full system is expensive. It matters for problems without bounds, where branching alone never ends.
        if self.branches.is_power_of_two()
            && let Some(mut system) = self.system()
        {
            match system.find_contradiction() {
                Some(combination) if self.add_cut(vars, &combination) => return false,
                Some(_) => {}
                None if self.move_to(vars, &system.nearby_solution()) => return true,
                None => {}
            }
        }
        if self.cuts < CUT_ROUNDS * (self.branches + 1).min(32) {
            self.cuts += 1;
            for combination in self.rounding_cuts() {
                if self.add_cut(vars, &combination) {
                    return false;
                }
            }
        }
        self.branch(vars);
        false
    }

    /// Decides that a fractional variable is at most, or above, its value.
    fn branch(&mut self, vars: &Vars) {
        // Prefer the smallest range of possible values, which is exhausted soonest.
        let range = |quantity: Quantity| {
            let lower = self.simplex.bound(quantity, Side::Lower)?;
            let upper = self.simplex.bound(quantity, Side::Upper)?;
            Some(&upper.value.real - &lower.value.real)
        };
        let best = self.fractional(vars).min_by_key(|quantity| {
            let range = range(*quantity);
            (range.is_none(), range)
        });
        let quantity = best.expect("called because there is a fractional value");
        let value = self.simplex.value(quantity).into_owned();
        let floor = value.floor();
        let nearest_is_below = &value.real - &floor <= Rational::new(1, 2);
        let term = Term::from_parts(self.sums[quantity.index()].parts.iter().cloned(), -floor);
        let literal = self.compare(vars, &term, false).literal;
        self.branches += 1;
        self.branch = Some(if nearest_is_below { literal } else { !literal });
    }

    /// Adds the inequality that a combination of bounds implies for whole numbers: if the sum of its left sides has
    /// whole coefficients and only integer variables, its right side can be rounded down. False if that says nothing
    /// new.
    fn add_cut(&mut self, vars: &Vars, combination: &Combination) -> bool {
        let mut parts = Vec::new();
        let mut limit = Delta::default();
        let mut contradiction = Vec::with_capacity(combination.len() + 1);
        for (quantity, factor) in combination {
            let side = if factor.is_positive() {
                Side::Upper
            } else {
                Side::Lower
            };
            let Some(bound) = self.simplex.bound(*quantity, side) else {
                return false;
            };
            limit.add_product(factor, &bound.value);
            contradiction.push((bound.reason, factor.abs()));
            let sum = self.sums[quantity.index()].parts.iter();
            parts.extend(sum.map(|(var, coefficient)| (*var, coefficient * factor)));
        }
        let floor = limit.floor();
        let term = Term::from_parts(parts, -&floor);
        let small = |factor: &Rational| {
            factor.is_integer() && factor.abs() <= Rational::from(LARGEST_COEFFICIENT)
        };
        let usable = !term.parts().is_empty()
            && floor < limit.real
            && term
                .parts()
                .iter()
                .all(|(var, factor)| small(factor) && vars.is_int(*var));
        if !usable {
            return false;
        }
        let cut = self.compare(vars, &term, false);
        if self.value(cut.literal) == Some(true) {
            return false;
        }
        contradiction.push((!cut.literal, cut.shared));
        let step = self.log.sum(&contradiction);
        self.add_consequence(step, cut.literal);
        true
    }

    /// Adds a clause of which `literal` is the only one that may still hold.
    fn add_consequence(&mut self, step: u32, literal: Lit) {
        let mut literals = self.log.literals(step).to_vec();
        if literals.len() == 1 {
            self.backtrack(0);
            if self.value(literal).is_none() {
                self.assign(literal, Reason::Step(step));
            } else if self.value(literal) == Some(false) {
                self.learn_from(step);
            }
            return;
        }
        literals.sort_by_key(|other| {
            let level = self.props[other.prop()].level;
            (*other != literal, std::cmp::Reverse(level))
        });
        let clause = self.clauses.add(&literals, step, true, self.conflicts);
        match self.value(literal) {
            None => self.assign(literal, Reason::Clause(clause)),
            // The bounds of the cut already contradict it.
            _ => self.learn_from(step),
        }
    }

    /// A row that no whole numbers satisfy: apart from quantities with a single possible value, everything in it is a
    /// multiple of something that the rest isn't.
    fn indivisible_row(&self) -> Option<Combination> {
        self.simplex.definitions().find_map(|(basic, parts)| {
            if !self.sums[basic.index()].whole {
                return None;
            }
            let mut shared = if self.simplex.is_fixed(basic) {
                Rational::ZERO
            } else {
                Rational::ONE
            };
            let mut rest = Rational::ZERO;
            let mut combination = Vec::new();
            if self.simplex.is_fixed(basic) {
                rest -= &self.simplex.value(basic).real;
                combination.push((basic, Rational::MINUS_ONE));
            }
            for (quantity, factor) in parts {
                if self.simplex.is_fixed(quantity) {
                    rest.add_product(factor, &self.simplex.value(quantity).real);
                    combination.push((quantity, factor.clone()));
                } else if self.sums[quantity.index()].whole {
                    shared = shared.gcd(factor);
                } else {
                    return None;
                }
            }
            if shared.is_zero() || (&rest / &shared).is_integer() {
                return None;
            }
            for (_, factor) in &mut combination {
                *factor = &*factor / &shared;
            }
            Some(combination)
        })
    }

    /// All equations between quantities that are always whole. `None` if there are too many.
    fn system(&mut self) -> Option<System> {
        let is_open = |quantity: Quantity| {
            self.sums[quantity.index()].whole && !self.simplex.is_fixed(quantity)
        };
        let mut system = System::default();
        let mut columns = vec![None; self.sums.len()];
        for quantity in self
            .simplex
            .quantities()
            .filter(|quantity| is_open(*quantity) && self.simplex.has_place(*quantity))
        {
            columns[quantity.index()] = Some(system.unknowns.len());
            system.unknowns.push(quantity);
            system.point.push(self.simplex.value(quantity).real.clone());
        }
        let count = system.unknowns.len();
        if count > LARGEST_SYSTEM {
            return None;
        }
        for (basic, parts) in self.simplex.definitions() {
            if !self.sums[basic.index()].whole {
                continue;
            }
            let mut equation = Equation {
                left: vec![Rational::ZERO; count],
                right: Rational::ZERO,
                combination: Vec::new(),
            };
            let mut is_whole = true;
            for (quantity, factor) in parts
                .map(|(quantity, factor)| (quantity, -factor))
                .chain([(basic, Rational::ONE)])
            {
                if let Some(column) = columns[quantity.index()] {
                    equation.left[column] = factor;
                } else if self.simplex.is_fixed(quantity) {
                    let factor = -factor;
                    equation
                        .right
                        .add_product(&factor, &self.simplex.value(quantity).real);
                    equation.combination.push((quantity, factor));
                } else {
                    is_whole = false;
                    break;
                }
            }
            if is_whole {
                system.equations.push(equation);
            }
        }
        for i in 0..count {
            let mut row = vec![Rational::ZERO; count];
            row[i] = Rational::ONE;
            system.basis.push(row);
        }
        self.work += ((system.equations.len() + count) * system.equations.len() * count) as u64;
        Some(system)
    }

    /// Gives quantities other values if that keeps all bounds and makes integer variables whole.
    fn move_to(&mut self, vars: &Vars, values: &[(Quantity, Rational)]) -> bool {
        let old = self.simplex.shift(
            values
                .iter()
                .map(|(quantity, value)| (*quantity, Delta::real(value.clone()))),
        );
        if self.simplex.is_within_bounds() && self.is_whole(vars) {
            return true;
        }
        self.simplex.shift(old.into_iter());
        false
    }

    /// Gomory cuts: rows in which every quantity is at a bound, but the sum isn't whole.
    fn rounding_cuts(&self) -> Vec<Combination> {
        let mut cuts = Vec::new();
        for (basic, parts) in self.simplex.definitions() {
            if !self.sums[basic.index()].whole || self.simplex.value(basic).is_integer() {
                continue;
            }
            let parts: Vec<_> = parts.collect();
            for direction in [Rational::ONE, Rational::MINUS_ONE] {
                let factors = parts.iter().map(|(quantity, factor)| {
                    let factor = self.rounded_factor(*quantity, *factor * &direction)?;
                    Some((*quantity, factor))
                });
                if let Some(mut combination) = factors.collect::<Option<Combination>>() {
                    combination.retain(|(_, factor)| !factor.is_zero());
                    cuts.push(combination);
                }
            }
            if cuts.len() >= 2 {
                break;
            }
        }
        cuts
    }

    /// The part of a factor that a cut has to bound: the rest is whole and can move to its left side. `None` if the
    /// quantity isn't at the bound that would be needed.
    fn rounded_factor(&self, quantity: Quantity, factor: Rational) -> Option<Rational> {
        let whole = self.sums[quantity.index()].whole;
        if whole && factor.is_integer() {
            return Some(Rational::ZERO);
        }
        let value = self.simplex.value(quantity);
        let at = |side: Side| {
            self.simplex
                .bound(quantity, side)
                .is_some_and(|bound| bound.value == *value)
        };
        if whole {
            // The bounds of whole quantities are whole, so what moves to the left side stays whole.
            if at(Side::Upper) {
                return Some(&factor - factor.floor());
            }
            return at(Side::Lower).then(|| &factor - factor.ceil());
        }
        let side = if factor.is_positive() {
            Side::Upper
        } else {
            Side::Lower
        };
        at(side).then_some(factor)
    }
}

/// Equations between whole numbers.
#[derive(Default)]
struct System {
    unknowns: Vec<Quantity>,
    equations: Vec<Equation>,
    /// By unknown: its value as a sum of multiples. Which multiples go together, `point` and the equations are about.
    /// Starts as the unknowns themselves; changes keep whole numbers whole in both directions.
    basis: Vec<Vec<Rational>>,
    /// Values that satisfy all equations but don't have to be whole.
    point: Vec<Rational>,
}

/// `left · multiples = right`, where `right` is the combination of quantities with a single possible value.
struct Equation {
    left: Vec<Rational>,
    right: Rational,
    combination: Combination,
}

impl System {
    /// Eliminates unknowns by steps that keep whole solutions whole, until an equation has a right side that isn't.
    fn find_contradiction(&mut self) -> Option<Combination> {
        for i in 0..self.equations.len() {
            let (done, rest) = self.equations.split_at_mut(i + 1);
            let equation = &mut done[i];
            let shared = equation
                .left
                .iter()
                .fold(Rational::ZERO, |shared, factor| shared.gcd(factor));
            if shared.is_zero() {
                continue;
            }
            for factor in &mut equation.left {
                *factor = &*factor / &shared;
            }
            equation.right = &equation.right / &shared;
            for (_, factor) in &mut equation.combination {
                *factor = &*factor / &shared;
            }
            if !equation.right.is_integer() {
                return Some(std::mem::take(&mut equation.combination));
            }
            // Euclid's algorithm on the factors: adding a whole multiple of one column to another.
            let pivot = loop {
                let left = &equation.left;
                let nonzero = (0..left.len()).filter(|column| !left[*column].is_zero());
                let pivot = nonzero.clone().min_by_key(|column| left[*column].abs())?;
                let mut others = nonzero.filter(|column| *column != pivot);
                let Some(other) = others.next() else {
                    break pivot;
                };
                let times = -(&left[other] / &left[pivot]).floor();
                let equations = std::iter::once(&mut *equation)
                    .chain(rest.iter_mut())
                    .map(|equation| &mut equation.left);
                for row in equations.chain(&mut self.basis) {
                    let factor = row[pivot].clone();
                    row[other].add_product(&times, &factor);
                }
                let moved = self.point[other].clone();
                self.point[pivot].add_product(&-times, &moved);
            };
            for other in rest {
                // The pivot is 1 or -1, because the factors were coprime.
                let times = -(&other.left[pivot] * &equation.left[pivot]);
                if times.is_zero() {
                    continue;
                }
                other.left[pivot] = Rational::ZERO;
                other.right.add_product(&times, &equation.right);
                for (quantity, factor) in &equation.combination {
                    match other
                        .combination
                        .iter_mut()
                        .find(|(known, _)| known == quantity)
                    {
                        Some((_, known)) => known.add_product(&times, factor),
                        None => other.combination.push((*quantity, &times * factor)),
                    }
                }
                other.combination.retain(|(_, factor)| !factor.is_zero());
            }
        }
        None
    }

    /// After no contradiction was found: a whole solution close to the values the system was made with.
    fn nearby_solution(&self) -> Vec<(Quantity, Rational)> {
        // Each equation has come to determine one multiple, which is whole already.
        let half = Rational::new(1, 2);
        let multiples: Vec<_> = self
            .point
            .iter()
            .map(|value| (value + &half).floor())
            .collect();
        let sum = |row: &Vec<Rational>| {
            let mut total = Rational::ZERO;
            row.iter()
                .zip(&multiples)
                .for_each(|(factor, multiple)| total.add_product(factor, multiple));
            total
        };
        self.unknowns
            .iter()
            .copied()
            .zip(self.basis.iter().map(sum))
            .collect()
    }
}
