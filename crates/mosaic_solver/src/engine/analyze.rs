//! Learning from conflicts.

use super::log::Hint;
use super::{Engine, Reason};
use crate::literal::Lit;
use crate::rational::Rational;

impl Engine {
    /// Derives a clause that rules out the reasons of a conflict, and goes back to where it first says something new.
    /// If the conflict doesn't depend on any decision, everything asserted is contradictory.
    pub(super) fn learn_from(&mut self, conflict: u32) {
        let literals = self.log.literals(conflict);
        let level = literals
            .iter()
            .map(|literal| self.props[literal.prop()].level)
            .max();
        let level = level.unwrap_or(0);
        if level == 0 {
            let settled = literals
                .iter()
                .map(|literal| Hint::Settled(literal.prop() as u32));
            let hints: Vec<Hint> = settled.chain([Hint::Step(conflict)]).collect();
            self.refuted = Some(self.log.derived(&[], hints));
            return;
        }
        self.backtrack(level);

        // Replace literals of this level by the reasons for them until a single one is left: from the point of view of
        // earlier levels, that one alone caused the conflict.
        let mut learned = vec![Lit::new(0, true)];
        let mut settled = Vec::new();
        let mut resolved: Vec<usize> = Vec::new();
        let mut marked = Vec::new();
        let mut open = 0;
        let mut at = self.trail.len();
        let mut step = conflict;
        loop {
            for i in 0..self.log.literals(step).len() {
                let literal = self.log.literals(step)[i];
                let prop = literal.prop();
                if self.props[prop].mark {
                    continue;
                }
                self.props[prop].mark = true;
                marked.push(prop);
                match self.props[prop].level {
                    0 => {
                        settled.push(prop);
                        continue;
                    }
                    here if here == level => open += 1,
                    _ => learned.push(literal),
                }
                self.order.bump(prop);
            }
            let last = loop {
                at -= 1;
                let literal = self.trail[at];
                if self.props[literal.prop()].mark {
                    break literal;
                }
            };
            open -= 1;
            if open == 0 {
                learned[0] = !last;
                break;
            }
            resolved.push(last.prop());
            step = self.reason_step(last.prop());
        }

        // Drop literals that the others already imply.
        let mut kept = 1;
        for i in 1..learned.len() {
            let prop = learned[i].prop();
            if self.is_implied(prop) {
                let step = self.reason_step(prop);
                resolved.push(prop);
                for literal in self.log.literals(step) {
                    let other = literal.prop();
                    if !self.props[other].mark {
                        self.props[other].mark = true;
                        marked.push(other);
                        settled.push(other);
                    }
                }
            } else {
                learned[kept] = learned[i];
                kept += 1;
            }
        }
        learned.truncate(kept);
        for prop in marked {
            self.props[prop].mark = false;
        }

        // In the order in which things were assigned, each reason determines one more literal.
        resolved.sort_unstable_by_key(|prop| self.props[*prop].position);
        let mut hints: Vec<Hint> = settled
            .into_iter()
            .map(|prop| Hint::Settled(prop as u32))
            .collect();
        for prop in resolved {
            hints.push(Hint::Step(self.reason_step(prop)));
        }
        hints.push(Hint::Step(conflict));
        let step = self.log.derived(&learned, hints);
        self.work += self.log.literals(step).len() as u64;
        self.order.decay();

        let newest = (1..learned.len()).max_by_key(|i| self.props[learned[*i].prop()].level);
        let Some(newest) = newest else {
            self.backtrack(0);
            self.assign(learned[0], Reason::Step(step));
            return;
        };
        learned.swap(1, newest);
        self.backtrack(self.props[learned[1].prop()].level);
        let clause = self.clauses.add(&learned, step, true, self.conflicts);
        self.assign(learned[0], Reason::Clause(clause));
    }

    /// Whether marked and settled propositions alone gave this one its value.
    fn is_implied(&self, prop: usize) -> bool {
        let implied = |other: usize| self.props[other].mark || self.props[other].level == 0;
        let step = match self.props[prop].reason {
            Reason::Decision => return false,
            Reason::Implied(by) => return implied(by.prop()),
            Reason::Clause(clause) => self.clauses.step(clause),
            Reason::Step(step) => step,
        };
        self.log
            .literals(step)
            .iter()
            .all(|literal| implied(literal.prop()))
    }

    /// The step that derives the clause which gave the proposition its value.
    fn reason_step(&mut self, prop: usize) -> u32 {
        match self.props[prop].reason {
            Reason::Decision => unreachable!("decisions have no reason"),
            Reason::Clause(clause) => {
                self.clauses.mark_used(clause, self.conflicts);
                self.clauses.step(clause)
            }
            Reason::Step(step) => step,
            Reason::Implied(by) => {
                let opposite = Lit::new(prop as u32, self.values[prop] == Some(false));
                let step = self
                    .log
                    .sum(&[(by, Rational::ONE), (opposite, Rational::ONE)]);
                self.props[prop].reason = Reason::Step(step);
                step
            }
        }
    }
}
