//! Answers about states and turns, and about ordinary statements in states that a component only gets into later.

use mosaic_ir::{Code, CompId};

use super::decide::{Decider, Maybe, Spot, Truth};
use super::graph::Explored;
use super::plan::{Own, leaves_of};
use super::walk::{Found, Lost, Walk};
use crate::answer::{Fact, Part, Reason, Refutation, Shown, Verdict, Why};
use crate::prove::{Prover, slack_to_prove, slack_to_refute, stats};
use crate::replay::Example;

/// The most classes of states in which a statement is looked at.
const MOST_CLASSES: usize = 256;

/// How often the solver is asked for a step if nobody wrote the statement: the ones of `mosaic check` itself.
const QUERIES_FOR_UNASKED: usize = 100;

/// How much work the solver may have with the way to a later state in which a statement is wrong. There is no proof any more, so more time could
/// only find an example, and a person waits for the answer.
const WORK_LATER: u64 = 12_000_000;

impl<'p> Prover<'p> {
    /// Decides a statement about states or turns.
    pub(crate) fn over_time(
        &self,
        comp: CompId,
        statement: &Code,
        explored: &mut Explored<'p>,
    ) -> Verdict {
        let truth = Decider::new(explored, slack_to_prove()).statement(statement);
        let maybe = match truth {
            Truth::Yes => {
                let steps = explored.proof_steps;
                return Verdict::Proved(stats(&explored.m().g.cx, steps));
            }
            // It is wrong in every run, so the shortest one will do.
            Truth::No => Maybe {
                reasons: Vec::new(),
                spots: self.starts(explored, statement),
                shows: false,
            },
            Truth::Maybe(maybe) => maybe,
        };
        let Maybe {
            mut reasons,
            spots,
            shows,
        } = maybe;
        // A run can show that something happens. Otherwise it only shows that the statement is wrong.
        if !spots.is_empty() && (shows || !self.only_proofs) {
            let mut walk = Walk::new(explored, None);
            match walk.reach(&spots) {
                Ok(_) if shows => {
                    let steps = explored.proof_steps;
                    return Verdict::Proved(stats(&explored.m().g.cx, steps));
                }
                Ok(found) => {
                    let part = walk.part(&spots[found.spot], &found);
                    let refutation = self.refutation_over_time(comp, walk, found, part);
                    return Verdict::Refuted(Box::new(refutation));
                }
                Err(lost) => reasons.insert(
                    0,
                    Reason {
                        span: spots[0].span,
                        why: match lost {
                            Lost::Untried(problem) => Why::NotReplayed(problem),
                            Lost::Nowhere if shows => {
                                Why::NotReplayed("no run was found that gets there".into())
                            }
                            Lost::Nowhere => Why::MaybeUnreachable(walk.inputs_at(&spots[0])),
                        },
                    },
                ),
            }
        }
        Verdict::Unknown(reasons)
    }

    /// The states in which a component starts.
    fn starts(&self, explored: &Explored<'p>, statement: &Code) -> Vec<Spot> {
        let starts = explored.starts.iter();
        starts
            .map(|class| Spot::of(*class, &statement.expr))
            .collect()
    }

    /// Describes a run in which a statement about states or turns is wrong, with the boxes of its last state if there are any.
    fn refutation_over_time(
        &self,
        comp: CompId,
        walk: Walk<'_, 'p>,
        found: Found,
        parts: Vec<Part>,
    ) -> Refutation {
        let Walk {
            explored, cells, ..
        } = walk;
        let mut example = Example {
            window: found.size.clone(),
            given: found.size.clone(),
            ..Example::default()
        };
        if let Some(model) = explored.model_of(found.pins.clone()) {
            example = explored.turns.case.example_of(&model);
            example.window.clone_from(&found.size);
            example.given.clone_from(&found.size);
        }
        if let Some(leaves) = leaves_of(self.program, &found, &cells) {
            example.leaves.extend(leaves);
        }
        let replay = self.replay(comp, example.clone(), None);
        Refutation {
            example,
            inputs: found.inputs,
            steps: found.steps,
            boxes: replay.map_or_else(|_| Vec::new(), |replay| replay.boxes),
            parts,
        }
    }

    /// Decides a statement that isn't about states itself, and that may be wrong in a later one. `None` if that isn't known.
    pub(crate) fn in_later_states(
        &self,
        comp: CompId,
        givens: &[Code],
        statement: &Code,
        explored: &mut Explored<'p>,
    ) -> Option<Verdict> {
        // What the statements before were about doesn't matter here.
        let m = explored.m();
        m.more_facts = None;
        m.forget_written();
        if explored.open.is_empty() {
            let asked = explored.turns.case.ask(statement, &slack_to_prove());
            if asked.needs > 1 {
                return None;
            }
            let reachable = explored.is_reachable();
            let solver = &mut explored.m().g.cx.solver;
            solver.push();
            solver.assert(reachable);
            let proved = self.prove(&mut explored.turns.case, &asked);
            explored.m().g.cx.solver.pop();
            if let Ok(stats) = proved {
                return Some(Verdict::Proved(stats));
            }
        }
        if self.only_proofs {
            return None;
        }
        let asked = explored.turns.case.ask(statement, &slack_to_refute());
        if asked.needs > 1 {
            return None;
        }
        let mut spots: Vec<Spot> = Vec::new();
        let mut options: Vec<&[u8]> = Vec::new();
        for (class, all) in explored.classes.iter().enumerate() {
            if !options.contains(&&*all.options) && spots.len() < MOST_CLASSES {
                options.push(&all.options);
                spots.push(Spot {
                    holds: !&asked.holds,
                    ..Spot::of(class, &statement.expr)
                });
            }
        }
        let mut refutation = None;
        let mut check = |explored: &mut Explored<'p>, found: &Found, cells: &[Own]| {
            let unknown = || Some("not all values in that state are known".into());
            let leaves = leaves_of(self.program, found, cells).ok_or_else(unknown)?;
            let state = Example {
                leaves,
                window: found.size.clone(),
                given: found.size.clone(),
                ..Example::default()
            };
            let case = &mut explored.turns.case;
            let mut result =
                self.refute_in_state(comp, givens, statement, case, &state, &found.pins)?;
            result.steps.clone_from(&found.steps);
            refutation = Some(result);
            Ok(())
        };
        let mut walk = Walk::new(explored, Some(&mut check));
        walk.most_work = walk.work() + WORK_LATER;
        if self.assumed.usual_window {
            walk.most_queries = QUERIES_FOR_UNASKED;
        }
        let found = walk.reach(&spots);
        found.ok()?;
        refutation.map(|refutation| Verdict::Refuted(Box::new(refutation)))
    }
}

impl Walk<'_, '_> {
    /// What is wrong in the state or turn that a run got to.
    fn part(&mut self, spot: &Spot, found: &Found) -> Vec<Part> {
        let before = self.shown(&found.before);
        let after = found.after.as_ref().map(|after| self.shown(after));
        let is = Part {
            span: spot.body,
            fact: Fact::Is(false),
        };
        let Some(name) = spot.name else {
            return vec![is];
        };
        let value = match after {
            None => Shown::State(before),
            Some(after) => Shown::Turn(before, found.cause.clone(), after),
        };
        let named = Part {
            span: spot.span,
            fact: Fact::Named(name.to_string(), value),
        };
        vec![named, is]
    }
}
