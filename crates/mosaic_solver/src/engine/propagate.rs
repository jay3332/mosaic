//! Consequences of what has been decided.

use super::clauses::Visit;
use super::{Engine, NONE, PropKind, Reason};
use crate::literal::Lit;
use crate::simplex::{self, Side};

/// Why propagation ended early.
pub(super) enum Stop {
    /// All literals of the clause derived by this step are false.
    Conflict(u32),
    Limit,
}

impl Engine {
    /// Assigns everything that follows from clauses and bounds, and makes sure that the bounds can hold together.
    pub(super) fn propagate(&mut self) -> Result<(), Stop> {
        loop {
            if let Some(&literal) = self.trail.get(self.propagated) {
                self.propagated += 1;
                self.visit_clauses(!literal)?;
            } else if let Some(&literal) = self.trail.get(self.bounded) {
                // A bound can wake a row, and in a large table that is a lot of work.
                if self.simplex.work >= self.simplex.limit {
                    return Err(Stop::Limit);
                }
                self.bounded += 1;
                self.apply_limit(literal)?;
            } else {
                let result = self.simplex.check();
                return result.map_err(|stop| self.explain(stop));
            }
        }
    }

    fn visit_clauses(&mut self, falsified: Lit) -> Result<(), Stop> {
        let mut cursor = self.clauses.start(falsified);
        loop {
            let values = &self.values;
            let value =
                |literal: Lit| values[literal.prop()].map(|value| value == literal.is_positive());
            match self
                .clauses
                .visit(falsified, &mut cursor, value, &mut self.work)
            {
                Visit::Done => return Ok(()),
                Visit::Unit(literal, clause) if self.value(literal).is_none() => {
                    self.assign(literal, Reason::Clause(clause));
                }
                Visit::Unit(_, clause) => {
                    self.clauses.stop(falsified, cursor);
                    self.clauses.mark_used(clause, self.conflicts);
                    return Err(Stop::Conflict(self.clauses.step(clause)));
                }
            }
        }
    }

    /// Tells the simplex method about a comparison that got a value, and settles weaker ones of the same quantity.
    fn apply_limit(&mut self, literal: Lit) -> Result<(), Stop> {
        let PropKind::Linear(limit) = &self.props[literal.prop()].kind else {
            return Ok(());
        };
        let quantity = limit.quantity;
        let up = literal.is_positive();
        let result = if up {
            self.simplex
                .set_bound(quantity, Side::Upper, limit.upper(), literal)
        } else {
            let value = limit.beyond(self.sums[quantity.index()].whole);
            self.simplex
                .set_bound(quantity, Side::Lower, value, literal)
        };
        let mut at = if up { limit.higher } else { limit.lower };
        result.map_err(|stop| self.explain(stop))?;
        while at != NONE && self.values[at as usize].is_none() {
            self.assign(Lit::new(at, up), Reason::Implied(literal));
            let PropKind::Linear(limit) = &self.props[at as usize].kind else {
                unreachable!("limits are linked with limits");
            };
            at = if up { limit.higher } else { limit.lower };
        }
        Ok(())
    }

    fn explain(&mut self, stop: simplex::Stop) -> Stop {
        match stop {
            simplex::Stop::Infeasible => Stop::Conflict(self.log.sum(&self.simplex.explanation)),
            simplex::Stop::Limit => Stop::Limit,
        }
    }
}
