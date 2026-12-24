//! Numbers and conditions with everything that can be known about them before asking the solver.
//!
//! [`Cx`] wraps a [`Solver`]. It keeps a range for every variable, so that most comparisons and extremes that a program makes with constants
//! never become questions, and it remembers where the model says less than the program, so that an answer *unknown* can name the place.

use std::collections::HashMap;

use mosaic_base::Span;
use mosaic_solver::{BoolVar, Definition, Formula, Model, Rational, Relation, Solver, Sort, Term, Var};

/// The least and the greatest value of something; `None` when there is no limit.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Range {
    /// Never below this.
    pub lo: Option<Rational>,
    /// Never above this.
    pub hi: Option<Rational>,
}

impl Range {
    /// Any number.
    pub const ANY: Self = Self { lo: None, hi: None };

    /// Limits on both sides.
    pub fn new(lo: impl Into<Rational>, hi: impl Into<Rational>) -> Self {
        Self {
            lo: Some(lo.into()),
            hi: Some(hi.into()),
        }
    }

    /// Only a lower limit.
    pub fn from(lo: impl Into<Rational>) -> Self {
        Self {
            lo: Some(lo.into()),
            hi: None,
        }
    }

    fn join(&self, other: &Self) -> Self {
        Self {
            lo: lesser(&self.lo, &other.lo),
            hi: greater(&self.hi, &other.hi),
        }
    }

    fn scaled(&self, factor: &Rational) -> Self {
        let scale = |v: &Option<Rational>| v.as_ref().map(|v| v * factor);
        if factor.is_negative() {
            Self {
                lo: scale(&self.hi),
                hi: scale(&self.lo),
            }
        } else {
            Self {
                lo: scale(&self.lo),
                hi: scale(&self.hi),
            }
        }
    }

    /// True when 0 or more.
    pub fn is_never_negative(&self) -> bool {
        self.lo.as_ref().is_some_and(|lo| !lo.is_negative())
    }

    /// True when more than 0.
    pub fn is_positive(&self) -> bool {
        self.lo.as_ref().is_some_and(Rational::is_positive)
    }

    /// True when every value is in `lo..=hi`.
    pub fn is_within(&self, lo: &Rational, hi: &Rational) -> bool {
        self.lo.as_ref().is_some_and(|v| v >= lo) && self.hi.as_ref().is_some_and(|v| v <= hi)
    }
}

/// The lower one of two lower limits, where `None` is below everything.
fn lesser(a: &Option<Rational>, b: &Option<Rational>) -> Option<Rational> {
    Some(a.as_ref()?.min(b.as_ref()?).clone())
}

fn greater(a: &Option<Rational>, b: &Option<Rational>) -> Option<Rational> {
    Some(a.as_ref()?.max(b.as_ref()?).clone())
}

/// A place where the model allows more than the program does.
#[derive(Clone, PartialEq, Debug)]
pub struct Loose {
    /// Where, in the source.
    pub span: Span,
    /// What isn't known exactly, as part of a sentence: `the product of two values`.
    pub what: String,
}

/// Index of a [`Loose`] in [`Cx::loose`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct LooseId(pub u32);

/// The solver with what is known about its variables.
#[derive(Default)]
pub struct Cx {
    /// Decides. Facts are added with [`Cx::fact`], outside of any scope.
    pub solver: Solver,
    ranges: Vec<Range>,
    /// Places where something isn't known exactly.
    pub loose: Vec<Loose>,
    /// Which place a variable stands for.
    loose_numbers: HashMap<Var, LooseId>,
    loose_truths: HashMap<BoolVar, LooseId>,
    /// Where the program is, for new entries in `loose`.
    pub at: Span,
    products: HashMap<(Term, Term), Term>,
    divisions: HashMap<(Term, Rational), (Term, Term)>,
    floors: HashMap<Term, Term>,
    /// A fact that is false was added, so what is described can't exist.
    pub is_impossible: bool,
    /// Products of which only a part of what holds is a fact.
    curves: Vec<Curve>,
    /// The same for products that only runs have in which all items of a list are alike.
    curves_if_alike: Vec<Curve>,
    /// What holds in many of the runs that are tried as an example, though not in all.
    pub(crate) usual: Vec<Formula>,
}

/// `area == a * b`, if the condition holds. The solver only knows this where one of them is fixed.
#[derive(Clone, Debug)]
pub(crate) struct Curve {
    pub area: Term,
    pub a: Term,
    pub b: Term,
    pub when: Formula,
}

impl Curve {
    /// What holds because of a point on the surface `area == a * b`: the plane that touches it there is below it on two sides, and above it
    /// on the other two.
    fn plane_at(&self, a: &Rational, b: &Rational) -> [Formula; 2] {
        let plane = &self.a * b.clone() + &self.b * a.clone() - a * b;
        let (low, high) = (self.a.le(a.clone()), self.a.ge(a.clone()));
        let (left, right) = (self.b.le(b.clone()), self.b.ge(b.clone()));
        let same = (low.clone() & &left) | (high.clone() & &right);
        let across = (low & right) | (high & left);
        [
            (self.when.clone() & same).implies(self.area.ge(&plane)),
            (self.when.clone() & across).implies(self.area.le(&plane)),
        ]
    }

    /// True facts that rule a case out in which the product is wrong. Empty if it is right.
    fn against(&self, model: &Model) -> Vec<Formula> {
        let [area, a, b] = [&self.area, &self.a, &self.b].map(|term| model.eval(term));
        if area == &a * &b || !model.holds(&self.when) {
            return Vec::new();
        }
        // The point itself, and those on the surface that are next to it.
        let mut points = vec![(a.clone(), b.clone())];
        if !b.is_zero() {
            points.push((&area / &b, b.clone()));
        }
        if !a.is_zero() {
            points.push((a.clone(), &area / &a));
        }
        let mut all = Vec::new();
        for (a, b) in points {
            // Any point near it will do. Short numbers are faster.
            let short = |v: &Rational| rounded_to_bits(v, SHORT);
            let facts = self.plane_at(&short(&a), &short(&b));
            all.extend(facts.into_iter().filter(|fact| !model.holds(fact)));
        }
        if all.is_empty() {
            return self.plane_at(&a, &b).into();
        }
        all
    }
}

/// How many binary digits the numbers in a [`Curve::against`] have.
const SHORT: u32 = 12;

/// The number with this many binary digits that is nearest.
fn rounded_to_bits(value: &Rational, digits: u32) -> Rational {
    let limit = Rational::from(1i64 << digits);
    let mut scale = Rational::ONE;
    let two = Rational::from(2);
    if value.is_zero() || value.abs() >= limit {
        return value.floor();
    }
    // Numbers that are almost 0 are 0.
    while (value * &scale).abs() < &limit / &two && scale < Rational::from(1i64 << 40) {
        scale = scale * &two;
    }
    (value * &scale + Rational::new(1, 2)).floor() / scale
}

/// The most products that are corrected at once.
const MOST_CORRECTED: usize = 16;

/// Most constants that a value may stand for in [`Cx::choices`].
const MOST_CHOICES: usize = 24;

impl Cx {
    /// Without variables or facts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares a real number.
    pub fn real(&mut self, name: &str, range: Range) -> Term {
        self.number(Sort::Real, name, range)
    }

    /// Declares an integer.
    pub fn int(&mut self, name: &str, range: Range) -> Term {
        self.number(Sort::Int, name, range)
    }

    fn number(&mut self, sort: Sort, name: &str, range: Range) -> Term {
        if let (Some(lo), Some(hi)) = (&range.lo, &range.hi)
            && lo == hi
        {
            return lo.clone().into();
        }
        let var = self
            .solver
            .declare(sort, name, range.lo.clone(), range.hi.clone());
        self.know(var, range);
        var.into()
    }

    /// Declares a condition.
    pub fn boolean(&mut self, name: &str) -> Formula {
        self.solver.boolean(name).into()
    }

    /// A variable that is true when the formula is.
    pub fn name(&mut self, formula: &Formula) -> Formula {
        let named = self.boolean("");
        self.fact(named.clone().iff(formula.clone()));
        named
    }

    /// Remembers that something isn't known exactly here.
    pub fn note(&mut self, what: impl Into<String>) -> LooseId {
        let entry = Loose {
            span: self.at,
            what: what.into(),
        };
        let known = self.loose.iter().position(|old| *old == entry);
        LooseId(known.unwrap_or_else(|| {
            self.loose.push(entry);
            self.loose.len() - 1
        }) as u32)
    }

    /// A number that the model knows less about than the program does.
    pub fn loose_real(&mut self, why: LooseId, range: Range) -> Term {
        self.loose_number(Sort::Real, why, range)
    }

    /// An integer that the model knows less about than the program does.
    pub fn loose_int(&mut self, why: LooseId, range: Range) -> Term {
        self.loose_number(Sort::Int, why, range)
    }

    fn loose_number(&mut self, sort: Sort, why: LooseId, range: Range) -> Term {
        let term = self.number(sort, "", range);
        if let [(var, _)] = term.parts() {
            self.loose_numbers.insert(*var, why);
        }
        term
    }

    /// A condition that the model knows less about than the program does.
    pub fn loose_truth(&mut self, why: LooseId) -> Formula {
        let var = self.solver.boolean("");
        self.loose_truths.insert(var, why);
        var.into()
    }

    fn know(&mut self, var: Var, range: Range) {
        if self.ranges.len() <= var.index() {
            self.ranges.resize(var.index() + 1, Range::ANY);
        }
        self.ranges[var.index()] = range;
    }

    /// Adds a fact that is always true.
    pub fn fact(&mut self, fact: Formula) {
        match fact {
            Formula::Const(true) => {}
            Formula::And(parts) => {
                for part in parts.iter() {
                    self.fact(part.clone());
                }
            }
            fact => {
                self.is_impossible |= is_false(&fact);
                self.narrow(&fact);
                self.solver.assert(fact);
            }
        }
    }

    /// Remembers what a fact says about the values of a variable.
    fn narrow(&mut self, fact: &Formula) {
        let known = match fact {
            Formula::Linear(known) => known,
            Formula::Not(inner) => match &**inner {
                Formula::Linear(known) => known,
                _ => return,
            },
            _ => return,
        };
        if let [(var, _)] = known.term.parts() {
            let range = self.range_under(&(*var).into(), fact);
            self.know(*var, range);
        }
    }

    /// Adds `then` as a fact for the case that `when` holds.
    pub fn fact_when(&mut self, when: &Formula, then: Formula) {
        self.fact(when.clone().implies(then));
    }

    /// The values that a term can have, as far as the ranges of its variables say.
    pub fn range(&self, term: &Term) -> Range {
        let mut lo = Some(term.constant().clone());
        let mut hi = lo.clone();
        for (var, factor) in term.parts() {
            let Some(range) = self.ranges.get(var.index()) else {
                return Range::ANY;
            };
            let part = range.scaled(factor);
            lo = lo.and_then(|sum| Some(sum + part.lo.as_ref()?));
            hi = hi.and_then(|sum| Some(sum + part.hi.as_ref()?));
            if lo.is_none() && hi.is_none() {
                return Range::ANY;
            }
        }
        Range { lo, hi }
    }

    /// The values that a term can have where a condition holds: `x` is positive where `0 < x`.
    fn range_under(&self, term: &Term, when: &Formula) -> Range {
        let mut range = self.range(term);
        let mut atoms = vec![(when, true)];
        while let Some((atom, holds)) = atoms.pop() {
            match atom {
                Formula::Not(inner) => atoms.push((inner, !holds)),
                Formula::And(parts) if holds => atoms.extend(parts.iter().map(|p| (p, true))),
                Formula::Or(parts) if !holds => atoms.extend(parts.iter().map(|p| (p, false))),
                Formula::Linear(linear) => {
                    // `factor * term + rest`, with a constant rest.
                    let ([(var, own), ..], [(first, theirs), ..]) =
                        (term.parts(), linear.term.parts())
                    else {
                        continue;
                    };
                    if var != first {
                        continue;
                    }
                    let factor = theirs / own;
                    let rest = &linear.term - term * factor.clone();
                    let Some(rest) = rest.as_constant() else {
                        continue;
                    };
                    let limit = -rest / &factor;
                    let (low, high) = match (linear.relation, holds) {
                        (Relation::Eq, true) => (true, true),
                        (Relation::Eq, false) => (false, false),
                        // `factor * term + rest <= 0` is an upper limit for a positive factor.
                        (_, holds) => {
                            let is_upper = holds != factor.is_negative();
                            (!is_upper, is_upper)
                        }
                    };
                    if low {
                        let lo = range.lo.take();
                        range.lo = Some(lo.map_or(limit.clone(), |v| v.max(limit.clone())));
                    }
                    if high {
                        let hi = range.hi.take();
                        range.hi = Some(hi.map_or(limit.clone(), |v| v.min(limit)));
                    }
                }
                _ => {}
            }
        }
        range
    }

    /// True when every value of the term is a whole number.
    pub fn is_whole(&self, term: &Term) -> bool {
        term.constant().is_integer()
            && term.parts().iter().all(|(var, factor)| {
                factor.is_integer() && self.solver.vars().info(*var).sort == Sort::Int
            })
    }

    fn compare(&self, term: Term, relation: Relation) -> Formula {
        if term.as_constant().is_none() {
            let Range { lo, hi } = self.range(&term);
            let below = |v: &Option<Rational>| v.as_ref().is_some_and(Rational::is_negative);
            let above = |v: &Option<Rational>| v.as_ref().is_some_and(Rational::is_positive);
            let zero = |v: &Option<Rational>| v.as_ref().is_some_and(Rational::is_zero);
            let known = match relation {
                Relation::Le if below(&hi) || zero(&hi) => Some(true),
                Relation::Le if above(&lo) => Some(false),
                Relation::Lt if below(&hi) => Some(true),
                Relation::Lt if above(&lo) || zero(&lo) => Some(false),
                Relation::Eq if above(&lo) || below(&hi) => Some(false),
                _ => None,
            };
            if let Some(known) = known {
                return Formula::Const(known);
            }
        }
        Formula::linear(term, relation)
    }

    /// `a <= b`
    pub fn le(&self, a: &Term, b: &Term) -> Formula {
        self.compare(a - b, Relation::Le)
    }

    /// `a < b`
    pub fn lt(&self, a: &Term, b: &Term) -> Formula {
        self.compare(a - b, Relation::Lt)
    }

    /// `a == b`
    pub fn eq(&self, a: &Term, b: &Term) -> Formula {
        self.compare(a - b, Relation::Eq)
    }

    /// The largest of some terms. Panics if there are none.
    pub fn max(&mut self, terms: impl IntoIterator<Item = Term>) -> Term {
        self.extreme(terms, true)
    }

    /// The smallest of some terms. Panics if there are none.
    pub fn min(&mut self, terms: impl IntoIterator<Item = Term>) -> Term {
        self.extreme(terms, false)
    }

    fn extreme(&mut self, terms: impl IntoIterator<Item = Term>, largest: bool) -> Term {
        let mut kept: Vec<Term> = Vec::new();
        for term in terms {
            // `beaten(a, b)`: b is always at least as good.
            let beaten = |a: &Term, b: &Term| {
                let known = if largest { self.le(a, b) } else { self.le(b, a) };
                matches!(known, Formula::Const(true))
            };
            if kept.iter().any(|other| beaten(&term, other)) {
                continue;
            }
            kept.retain(|other| !beaten(other, &term));
            kept.push(term);
        }
        if kept.len() == 1 {
            return kept.remove(0);
        }
        let ranges: Vec<Range> = kept.iter().map(|t| self.range(t)).collect();
        let pick = |values: Vec<&Option<Rational>>| -> Option<Rational> {
            // The maximum is at least the largest lower limit that is known, and at most the largest upper one if all are.
            let known = values.iter().filter_map(|v| v.as_ref());
            if largest { known.max() } else { known.min() }.cloned()
        };
        let all = |values: Vec<&Option<Rational>>| {
            if values.iter().all(|v| v.is_some()) {
                pick(values)
            } else {
                None
            }
        };
        let los = ranges.iter().map(|r| &r.lo).collect();
        let his = ranges.iter().map(|r| &r.hi).collect();
        let range = if largest {
            Range {
                lo: pick(los),
                hi: all(his),
            }
        } else {
            Range {
                lo: all(los),
                hi: pick(his),
            }
        };
        let term = if largest {
            self.solver.max(kept)
        } else {
            self.solver.min(kept)
        };
        self.know_term(&term, range);
        term
    }

    fn know_term(&mut self, term: &Term, range: Range) {
        if let ([(var, factor)], true) = (term.parts(), term.constant().is_zero())
            && factor.is_one()
        {
            self.know(*var, range);
        }
    }

    /// `term`, at most `max`, and at least `min` even if that is more than `max`.
    pub fn clamp(&mut self, term: Term, min: Option<Term>, max: Option<Term>) -> Term {
        let term = match max {
            Some(max) => self.min([term, max]),
            None => term,
        };
        match min {
            Some(min) => self.max([term, min]),
            None => term,
        }
    }

    /// `term`, but at least 0.
    pub fn positive(&mut self, term: Term) -> Term {
        self.max([term, Term::zero()])
    }

    /// `then` if the condition holds, otherwise `other`.
    pub fn ite(&mut self, when: &Formula, then: Term, other: Term) -> Term {
        match when {
            Formula::Const(true) => return then,
            Formula::Const(false) => return other,
            _ if then == other => return then,
            _ => {}
        }
        let range = self
            .range_under(&then, when)
            .join(&self.range_under(&other, &!when));
        let term = self.solver.ite(when.clone(), then, other);
        self.know_term(&term, range);
        term
    }

    /// `term` if the condition holds, otherwise 0.
    pub fn only_if(&mut self, when: &Formula, term: Term) -> Term {
        self.ite(when, term, Term::zero())
    }

    /// The distance from 0.
    pub fn abs(&mut self, term: Term) -> Term {
        self.max([-&term, term])
    }

    /// The constants that a term stands for, each with its condition, when there are only a few. The conditions exclude each other, and
    /// one of them always holds.
    pub fn choices(&self, term: &Term) -> Option<Vec<(Formula, Rational)>> {
        if let Some(value) = term.as_constant() {
            return Some(vec![(Formula::TRUE, value.clone())]);
        }
        let [(var, factor)] = term.parts() else {
            return None;
        };
        let info = self.solver.vars().info(*var);
        let mut all = Vec::new();
        match &info.definition {
            Some(Definition::Ite(when, [then, other])) => {
                for (guard, side) in [(when.clone(), then), (!when, other)] {
                    for (inner, value) in self.choices(side)? {
                        all.push((guard.clone() & inner, value));
                    }
                }
            }
            None if info.sort == Sort::Int => {
                let (lo, hi) = (info.min.as_ref()?.to_i64()?, info.max.as_ref()?.to_i64()?);
                if hi.checked_sub(lo)? >= MOST_CHOICES as i64 {
                    return None;
                }
                let var = Term::from(*var);
                all.extend((lo..=hi).map(|v| (var.eq(v), v.into())));
            }
            _ => return None,
        }
        // Equal constants under different conditions are one choice.
        let mut merged: Vec<(Formula, Rational)> = Vec::new();
        for (when, value) in all {
            match merged.iter_mut().find(|(_, old)| *old == value) {
                Some((old, _)) => *old = old.clone() | when,
                None => merged.push((when, value)),
            }
        }
        if merged.len() > MOST_CHOICES {
            return None;
        }
        for (_, value) in &mut merged {
            *value = &*value * factor + term.constant();
        }
        Some(merged)
    }

    /// `f` of a value that is one of a few constants.
    pub fn by_choice(
        &mut self,
        choices: Vec<(Formula, Rational)>,
        mut f: impl FnMut(&mut Self, &Rational) -> Term,
    ) -> Term {
        let mut choices = choices.into_iter().rev();
        let (_, last) = choices.next().expect("at least one choice");
        let mut result = f(self, &last);
        for (when, value) in choices {
            let term = f(self, &value);
            result = self.ite(&when, term, result);
        }
        result
    }

    /// `a * b`: exact when one of them is one of a few constants, otherwise bounded by what is known about both.
    pub fn mul(&mut self, a: &Term, b: &Term) -> Term {
        if let Some(factor) = a.as_constant() {
            return b * factor.clone();
        }
        if let Some(factor) = b.as_constant() {
            return a * factor.clone();
        }
        for (few, other) in [(a, b), (b, a)] {
            if let Some(choices) = self.choices(few) {
                let other = other.clone();
                return self.by_choice(choices, |_, value| &other * value.clone());
            }
        }
        let key = (a.clone(), b.clone());
        if let Some(known) = self.products.get(&key) {
            return known.clone();
        }
        let why = self.note("the product of two values that aren't constant");
        let (x, y) = (self.range(a), self.range(b));
        let corner = |p: &Option<Rational>, q: &Option<Rational>| Some(p.as_ref()? * q.as_ref()?);
        let corners = [
            corner(&x.lo, &y.lo),
            corner(&x.lo, &y.hi),
            corner(&x.hi, &y.lo),
            corner(&x.hi, &y.hi),
        ];
        let mut range = if corners.iter().all(Option::is_some) {
            let values = || corners.iter().flatten().cloned();
            Range {
                lo: values().min(),
                hi: values().max(),
            }
        } else {
            Range::ANY
        };
        if range.lo.is_none() && x.is_never_negative() && y.is_never_negative() {
            range.lo = corners[0].clone();
        }
        let product = if self.is_whole(a) && self.is_whole(b) {
            self.loose_int(why, range)
        } else {
            self.loose_real(why, range)
        };
        // The signs, and the four planes that touch the surface z = x * y at the limits of both factors.
        for (p, q) in [(a, b), (b, a)] {
            let zero = Term::zero();
            let (p_low, q_low) = (p.le(&zero), q.le(&zero));
            let (p_high, q_high) = (p.ge(&zero), q.ge(&zero));
            self.fact((p_high.clone() & q_high).implies(product.ge(0)));
            self.fact((p_low & q_low.clone()).implies(product.ge(0)));
            self.fact((p_high & q_low).implies(product.le(0)));
        }
        let plane = |p: &Option<Rational>, q: &Option<Rational>| {
            let (p, q) = (p.as_ref()?, q.as_ref()?);
            Some(b * p.clone() + a * q.clone() - p * q)
        };
        for (term, below) in [
            (plane(&x.lo, &y.lo), true),
            (plane(&x.hi, &y.hi), true),
            (plane(&x.lo, &y.hi), false),
            (plane(&x.hi, &y.lo), false),
        ] {
            if let Some(term) = term {
                self.fact(if below {
                    product.ge(term)
                } else {
                    product.le(term)
                });
            }
        }
        self.curves.push(Curve {
            area: product.clone(),
            a: a.clone(),
            b: b.clone(),
            when: Formula::TRUE,
        });
        self.products.insert((b.clone(), a.clone()), product.clone());
        self.products.insert(key, product.clone());
        product
    }

    /// `a / b` for a `b` that isn't 0. Where `b` is 0 the result means nothing.
    pub fn div(&mut self, a: &Term, b: &Term) -> Term {
        if let Some(divisor) = b.as_constant() {
            return if divisor.is_zero() {
                Term::zero()
            } else {
                a * divisor.recip()
            };
        }
        if let Some(choices) = self.choices(b) {
            let a = a.clone();
            return self.by_choice(choices, |_, value| {
                if value.is_zero() {
                    Term::zero()
                } else {
                    &a * value.recip()
                }
            });
        }
        let why = self.note("a division by a value that isn't constant");
        let (x, y) = (self.range(a), self.range(b));
        let range = match (&x, &y) {
            // Between the quotients at the limits, if there are any and 0 isn't in between.
            (
                Range {
                    lo: Some(x0),
                    hi: Some(x1),
                },
                Range {
                    lo: Some(y0), hi, ..
                },
            ) if y0.is_positive() => {
                let far = hi.as_ref().map_or(Rational::ZERO, Rational::recip);
                let ends = [&far, &y0.recip()].map(|scale| [x0 * scale, x1 * scale]);
                let ends = ends.concat();
                Range {
                    lo: ends.iter().min().cloned(),
                    hi: ends.iter().max().cloned(),
                }
            }
            _ => Range::ANY,
        };
        let quotient = self.loose_real(why, range);
        self.curves.push(Curve {
            area: a.clone(),
            a: quotient.clone(),
            b: b.clone(),
            when: b.ne(0),
        });
        let zero = Term::zero();
        let positive = b.gt(&zero);
        let negative = b.lt(&zero);
        let (up, down) = (a.ge(&zero), a.le(&zero));
        self.fact((positive.clone() & up.clone()).implies(quotient.ge(0)));
        self.fact((positive.clone() & down.clone()).implies(quotient.le(0)));
        self.fact((negative.clone() & up.clone()).implies(quotient.le(0)));
        self.fact((negative & down.clone()).implies(quotient.ge(0)));
        // |a / b| gets smaller as |b| grows.
        let range = self.range(b);
        if let Some(lo) = range.lo.filter(Rational::is_positive) {
            let most = a * lo.recip();
            self.fact(up.clone().implies(quotient.le(&most)));
            self.fact(down.clone().implies(quotient.ge(&most)));
            if let Some(hi) = range.hi {
                let least = a * hi.recip();
                self.fact(up.implies(quotient.ge(&least)));
                self.fact(down.implies(quotient.le(&least)));
            }
        }
        // Whether the quotient is above or below 1 is whether `a` is above or below `b`.
        self.fact((positive.clone() & a.le(b)).implies(quotient.le(1)));
        self.fact((positive & a.ge(b)).implies(quotient.ge(1)));
        quotient
    }

    /// The largest whole number that isn't above `term`.
    pub fn floor(&mut self, term: &Term) -> Term {
        if let Some(value) = term.as_constant() {
            return value.floor().into();
        }
        if self.is_whole(term) {
            return term.clone();
        }
        if let Some(known) = self.floors.get(term) {
            return known.clone();
        }
        let range = self.range(term);
        let whole = self.int(
            "",
            Range {
                lo: range.lo.map(|v| v.floor()),
                hi: range.hi.map(|v| v.floor()),
            },
        );
        self.fact(whole.le(term));
        self.fact(term.lt(&whole + 1));
        self.floors.insert(term.clone(), whole.clone());
        whole
    }

    /// Quotient and rest of a whole number by a whole constant other than 0, rounded towards 0 as in the language.
    pub fn div_rem(&mut self, a: &Term, divisor: &Rational) -> (Term, Term) {
        if let Some(value) = a.as_constant() {
            let exact = value / divisor;
            let quotient = if exact.is_negative() {
                exact.ceil()
            } else {
                exact.floor()
            };
            let rest = value - &quotient * divisor;
            return (quotient.into(), rest.into());
        }
        let key = (a.clone(), divisor.clone());
        if let Some(known) = self.divisions.get(&key) {
            return known.clone();
        }
        let size = divisor.abs();
        let range = self.range(a);
        let most = &size - Rational::ONE;
        let rest = self.int(
            "",
            Range {
                lo: Some(if range.is_never_negative() {
                    Rational::ZERO
                } else {
                    -&most
                }),
                hi: Some(if range.hi.as_ref().is_some_and(|v| !v.is_positive()) {
                    Rational::ZERO
                } else {
                    most
                }),
            },
        );
        let quotient = range.scaled(&divisor.recip());
        let toward_zero = |v: Rational| if v.is_negative() { v.ceil() } else { v.floor() };
        let quotient = self.int(
            "",
            Range {
                lo: quotient.lo.map(toward_zero),
                hi: quotient.hi.map(toward_zero),
            },
        );
        self.fact(a.eq(&quotient * divisor.clone() + &rest));
        self.fact(a.ge(0).implies(rest.ge(0)));
        self.fact(a.le(0).implies(rest.le(0)));
        let result = (quotient, rest);
        self.divisions.insert(key, result.clone());
        result
    }

    /// The value in a `float` operation whose exact result is `exact`: anything that rounding can make of it.
    pub fn rounded(&mut self, exact: Term, products: bool) -> Term {
        self.rounded_to(exact, products, 52)
    }

    /// The same for numbers with this many binary digits after the first: 52 for `float`, 23 for `float32`.
    pub fn rounded_to(&mut self, exact: Term, products: bool, digits: u32) -> Term {
        let single = digits == 23;
        let nearest = |v: &Rational| {
            let near = v.to_f64();
            Rational::from_f64(if single { f64::from(near as f32) } else { near })
        };
        let range = self.range(&exact);
        let limit = Rational::from(1i64 << (digits + 1));
        let is_exact = exact
            .as_constant()
            .is_some_and(|v| nearest(v).as_ref() == Some(v));
        if is_exact || (self.is_whole(&exact) && range.is_within(&-&limit, &limit)) {
            return exact;
        }
        let why = self.note("rounding of `float`");
        // Rounding never crosses a limit that is a `float` itself.
        let representable = |v: Option<Rational>| v.filter(|v| nearest(v).as_ref() == Some(v));
        let result = self.loose_real(
            why,
            Range {
                lo: representable(range.lo),
                hi: representable(range.hi),
            },
        );
        let unit = Rational::new(1, 1 << digits);
        // Products and quotients can be so small that they have fewer digits. 2^-60 is far more than that costs.
        let tiny = if products {
            Rational::new(1, 1 << 60)
        } else {
            Rational::ZERO
        };
        let size = self.abs(exact.clone());
        let slack = size * unit + tiny;
        self.fact(result.le(&exact + &slack));
        self.fact(result.ge(&exact - &slack));
        self.fact(exact.ge(0).implies(result.ge(0)));
        self.fact(exact.le(0).implies(result.le(0)));
        result
    }

    /// `area` is `a * b` if all items of a list are alike.
    pub(crate) fn alike(&mut self, area: Term, a: Term, b: Term) {
        self.curves_if_alike.push(Curve {
            area,
            a,
            b,
            when: Formula::TRUE,
        });
    }

    /// True facts about products that a case gets wrong which the solver found. Empty if all are right.
    pub fn corrections(&self, model: &Model) -> Vec<Formula> {
        let facts = self.curves.iter().map(|curve| curve.against(model));
        let wrong = facts.filter(|facts| !facts.is_empty());
        wrong.take(MOST_CORRECTED).flatten().collect()
    }

    /// The same for runs in which all items of a list are alike.
    pub(crate) fn corrections_if_alike(&self, model: &Model) -> Vec<Formula> {
        let facts = self.curves_if_alike.iter().map(|curve| curve.against(model));
        let wrong = facts.filter(|facts| !facts.is_empty());
        wrong.take(MOST_CORRECTED).flatten().collect()
    }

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
                Atom::Term(term) => term.parts().iter().any(|(var, _)| self.numbers[var.index()]),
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
