//! Who waits after a turn.
//!
//! A class says for each point in the code how many tasks wait there: none, one, or several. A turn can start tasks, end them and start them
//! again, in several rounds. Only what is left in the end tells one outcome from another.

use mosaic_base::Span;
use mosaic_solver::Formula;

use super::follow::{Act, PointId, RootCode, RootId};
use super::graph::{Explored, Outcome_};
use super::turns::{Cause, Turns};
use crate::answer::Why;
use crate::exec::Waits;
use crate::math::is_false;

/// How many steps the solver may take to find out that something doesn't happen. Without that, the graph is only larger.
const MOST_STEPS: u64 = 50_000;

/// Something that a turn does to waiting tasks, when it does it. They happen in order.
#[derive(Clone, Debug)]
pub(super) struct Change {
    pub act: Act,
    pub when: Formula,
    pub span: Span,
}

/// What a turn does to waiting tasks, with as few changes as possible: first those that end, then those that start.
pub(super) fn changes_of(turns: &mut Turns<'_>, turn: usize) -> Vec<Change> {
    let Turns {
        all, follow, case, ..
    } = turns;
    let all = &all[turn];
    let (mut ends, mut waits): (Vec<Change>, Vec<Change>) = (Vec::new(), Vec::new());
    let mut changes = Vec::new();
    let mut is_simple = true;
    {
        let log = follow.0.borrow();
        for done in &all.acts {
            let counts = match done.act {
                Act::Wait(point) | Act::Join(point) => !log.roots[log.points[point].root].is_inside,
                // Nothing ends if the code never waits.
                Act::Cancel(root) => log.points.iter().any(|point| point.root == root),
                _ => false,
            };
            if !counts {
                continue;
            }
            is_simple &= match done.act {
                Act::Join(_) => false,
                // What it waits for ends as well, and that depends on who else waits.
                Act::Cancel(root) => {
                    let mut points = log.points.iter();
                    !points.any(|p| p.root == root && p.waits == Waits::Tasks)
                }
                _ => true,
            };
            changes.push(Change {
                act: done.act.clone(),
                when: done.when.clone(),
                span: done.span,
            });
        }
        if !is_simple {
            return changes;
        }
        for (index, change) in changes.iter().enumerate() {
            match change.act {
                Act::Cancel(root) => {
                    let is_same =
                        |end: &&mut Change| matches!(end.act, Act::Cancel(r) if r == root);
                    match ends.iter_mut().find(is_same) {
                        Some(end) => end.when = end.when.clone() | &change.when,
                        None => ends.push(change.clone()),
                    }
                }
                Act::Wait(point) => {
                    let root = log.points[point].root;
                    let later = changes[index + 1..].iter();
                    let ends = later.filter(|c| matches!(c.act, Act::Cancel(r) if r == root));
                    let ends = Formula::or(ends.map(|c| c.when.clone()));
                    waits.push(Change {
                        when: change.when.clone() & !ends,
                        ..change.clone()
                    });
                }
                _ => {}
            }
        }
    }
    let m = &mut case.machine;
    m.g.cx.at_most(MOST_STEPS);
    m.g.cx.solver.push();
    for fact in [all.when.clone(), all.given.clone(), !&all.stops] {
        m.g.cx.solver.assert(fact);
    }
    let mut merged: Vec<Change> = Vec::new();
    for change in ends.into_iter().chain(waits) {
        let solver = &mut m.g.cx.solver;
        if is_false(&change.when) || solver.prove(&!&change.when).is_unsat() {
            continue;
        }
        let Act::Wait(point) = change.act else {
            merged.push(change);
            continue;
        };
        // Usually only one task waits at a point, whichever way it got there.
        let same = merged.iter_mut().find(|other| {
            matches!(other.act, Act::Wait(p) if p == point)
                && solver
                    .prove(&!(other.when.clone() & &change.when))
                    .is_unsat()
        });
        match same {
            Some(other) => other.when = other.when.clone() | &change.when,
            None => merged.push(change),
        }
    }
    m.g.cx.solver.pop();
    m.g.cx.at_most(u64::MAX);
    for change in &mut merged {
        change.when = m.short_name(&change.when);
    }
    merged
}

impl Explored<'_> {
    /// Whether it is known how many tasks wait at a point.
    pub(super) fn is_counted(&self, point: PointId) -> bool {
        let log = self.turns.follow.0.borrow();
        !log.roots[log.points[point].root].is_inside
    }

    /// Who may wait after a turn.
    pub(super) fn waits_after(
        &mut self,
        before: &[u8],
        turn: usize,
        outcome: &Outcome_,
    ) -> Vec<Vec<u8>> {
        let mut all = vec![before.to_vec()];
        if let Cause::GoOn(point) = self.turns.all[turn].cause
            && self.is_counted(point)
        {
            all = one_less(all, point);
        }
        for (index, done) in outcome.changes.iter().enumerate() {
            if !done {
                continue;
            }
            let Change { act, span, .. } = self.changes[turn][index].clone();
            match act {
                Act::Wait(point) => {
                    for waits in &mut all {
                        waits[point] = (waits[point] + 1).min(2);
                    }
                }
                Act::Join(point) => {
                    all.retain(|waits| waits[point] > 0);
                    if all.iter().any(|waits| waits[point] > 1) {
                        // All of them may go on in this turn.
                        let what = "several tasks that wait for others at the same place";
                        self.leave_open(span, Why::Outside(what.into()));
                    }
                    all = one_less(all, point);
                }
                Act::Cancel(root) => all = self.cancelled(all, root),
                _ => {}
            }
        }
        all.sort();
        all.dedup();
        all
    }

    /// How many tasks wait at each point after a turn, given how many did before. `None` if that depends on something else.
    pub(super) fn really_waiting(
        &self,
        before: &[u32],
        turn: usize,
        outcome: usize,
    ) -> Option<Vec<u32>> {
        let mut waits = before.to_vec();
        if let Cause::GoOn(point) = self.turns.all[turn].cause
            && self.is_counted(point)
        {
            waits[point] = waits[point].checked_sub(1)?;
        }
        for (change, done) in self.changes[turn]
            .iter()
            .zip(&self.outcomes[outcome].changes)
        {
            if !done {
                continue;
            }
            match change.act {
                Act::Wait(point) => waits[point] += 1,
                Act::Join(point) if waits[point] == 1 => waits[point] = 0,
                Act::Join(_) => return None,
                Act::Cancel(root) => {
                    let log = self.turns.follow.0.borrow();
                    for (point, count) in waits.iter_mut().enumerate() {
                        if log.points[point].root != root {
                            continue;
                        }
                        if *count > 0 && log.points[point].waits == Waits::Tasks {
                            // Whose tasks these are isn't known.
                            return None;
                        }
                        *count = 0;
                    }
                }
                _ => {}
            }
        }
        Some(waits)
    }

    /// Who may wait after the tasks of some code are cancelled, with the tasks that they wait for.
    fn cancelled(&self, all: Vec<Vec<u8>>, root: RootId) -> Vec<Vec<u8>> {
        let log = self.turns.follow.0.borrow();
        let mut out = Vec::new();
        for waits in all {
            let mut left = waits.clone();
            let mut waited_for_tasks = false;
            for (point, count) in left.iter_mut().enumerate() {
                if log.points[point].root == root {
                    waited_for_tasks |= *count > 0 && log.points[point].waits == Waits::Tasks;
                    *count = 0;
                }
            }
            let mut each = vec![left];
            if waited_for_tasks {
                for point in 0..waits.len() {
                    let code = log.roots[log.points[point].root].code;
                    if !matches!(code, RootCode::Func(_)) {
                        continue;
                    }
                    // Whose tasks these are isn't known.
                    let mut fewer = Vec::new();
                    for waits in each.iter().filter(|waits| waits[point] > 0) {
                        fewer.extend((0..waits[point]).map(|count| {
                            let mut waits = waits.clone();
                            waits[point] = count;
                            waits
                        }));
                    }
                    each.extend(fewer);
                }
            }
            out.extend(each);
        }
        out
    }
}

/// One task goes on that waited at a point.
fn one_less(all: Vec<Vec<u8>>, point: PointId) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for mut waits in all {
        match waits[point] {
            0 => {}
            1 => {
                waits[point] = 0;
                out.push(waits);
            }
            _ => {
                // There were two, or more.
                out.push(waits.clone());
                waits[point] = 1;
                out.push(waits);
            }
        }
    }
    out
}
