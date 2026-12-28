//! Products of two values that aren't constant.
//!
//! The solver only knows straight lines. What it knows about `a * b` is corrected where a case turns out to be wrong, by planes that touch the
//! curved surface there. Every such plane is a true fact, so an answer *proved* stays right however many there are.

use mosaic_solver::{Formula, Model, Outcome, Proof, Rational, Term};

use super::{BESIDE, Cx, NEAR};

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
    pub(super) fn plane_at(&self, a: &Rational, b: &Rational) -> [Formula; 2] {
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
        scale *= &two;
    }
    (value * &scale + Rational::new(1, 2)).floor() / scale
}

/// The most products that are corrected at once.
const MOST_CORRECTED: usize = 16;

/// How often [`Cx::prove_with_all`] tells the solver more about the products that it got wrong.
const MOST_CORRECTIONS: usize = 6;

impl Cx {
    /// Decides whether something always holds. Must be called outside of any scope of the solver, since it adds facts.
    ///
    /// An example that comes back may still have wrong products.
    pub fn prove(&mut self, goal: &Formula) -> Outcome {
        match self.prove_near(goal) {
            Some(proof) => Outcome::Unsat(proof),
            None => self.prove_with_all(goal),
        }
    }

    /// Looks for a proof that only needs facts about what a goal is about. Most goals have one, and it takes a small part of the time.
    pub(crate) fn prove_near(&mut self, goal: &Formula) -> Option<Proof> {
        let steps = self.steps.unwrap_or(NEAR).min(NEAR);
        self.solver.prove_near(goal, steps)
    }

    /// The same with a few more facts, for goals that [`Self::prove_near`] found no proof of.
    pub(crate) fn prove_beside(&mut self, goal: &Formula) -> Option<Proof> {
        let steps = self.steps.unwrap_or(BESIDE).min(BESIDE);
        self.solver.prove_beside(goal, steps)
    }

    /// [`Self::prove`] if [`Self::prove_near`] found nothing.
    pub(crate) fn prove_with_all(&mut self, goal: &Formula) -> Outcome {
        let mut rounds = 0;
        loop {
            let answer = self.solver.prove(goal);
            let Outcome::Sat(model) = &answer else {
                return answer;
            };
            let facts = self.corrections(model);
            if facts.is_empty() || rounds == MOST_CORRECTIONS {
                return answer;
            }
            facts.into_iter().for_each(|fact| self.fact(fact));
            rounds += 1;
        }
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
        let facts = self
            .curves_if_alike
            .iter()
            .map(|curve| curve.against(model));
        let wrong = facts.filter(|facts| !facts.is_empty());
        wrong.take(MOST_CORRECTED).flatten().collect()
    }
}
