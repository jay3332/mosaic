//! Clauses, and which literals they are waiting for.

use crate::literal::Lit;

const END: u32 = u32::MAX;

/// Position of a clause.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ClauseId(pub(crate) u32);

#[derive(Clone, Copy)]
struct Clause {
    first: u32,
    count: u32,
    /// The proof step that derives it.
    step: u32,
    /// Derived rather than given, so it may be forgotten.
    learned: bool,
    /// When it last took part in a conflict.
    used: u32,
    /// The next watch of the same literal, for each of the first two literals.
    next: [u32; 2],
}

/// Every clause watches its first two literals: only when one becomes false does it need attention.
///
/// The clauses watching a literal form a linked list, which keeps everything in a few flat allocations.
#[derive(Clone, Default)]
pub(crate) struct Clauses {
    literals: Vec<Lit>,
    clauses: Vec<Clause>,
    /// By literal: clause number times two, plus which of its two watches it is.
    heads: Vec<u32>,
    learned: usize,
}

/// What became of a clause whose watched literal turned false.
pub(crate) enum Visit {
    /// Nothing else to visit.
    Done,
    /// This literal is the last one that can hold.
    Unit(Lit, ClauseId),
}

impl Clauses {
    pub(crate) fn add_prop(&mut self) {
        self.heads.extend([END; 2]);
    }

    pub(crate) fn learned(&self) -> usize {
        self.learned
    }

    /// Given clauses with their positions, from some position on.
    pub(crate) fn given_from(&self, start: usize) -> impl Iterator<Item = (usize, &[Lit])> {
        let clauses = self.clauses.iter().enumerate().skip(start);
        clauses
            .filter(|(_, clause)| !clause.learned)
            .map(|(number, clause)| {
                (
                    number,
                    &self.literals[clause.first as usize..][..clause.count as usize],
                )
            })
    }

    pub(crate) fn len(&self) -> usize {
        self.clauses.len()
    }

    pub(crate) fn step(&self, id: ClauseId) -> u32 {
        self.clauses[id.0 as usize].step
    }

    pub(crate) fn mark_used(&mut self, id: ClauseId, time: u32) {
        self.clauses[id.0 as usize].used = time;
    }

    /// Adds a clause of at least two literals. The first two are watched.
    pub(crate) fn add(
        &mut self,
        literals: &[Lit],
        step: u32,
        learned: bool,
        time: u32,
    ) -> ClauseId {
        debug_assert!(literals.len() >= 2);
        let id = self.clauses.len() as u32;
        self.clauses.push(Clause {
            first: self.literals.len() as u32,
            count: literals.len() as u32,
            step,
            learned,
            used: time,
            next: [END; 2],
        });
        self.literals.extend_from_slice(literals);
        self.learned += usize::from(learned);
        self.link(id * 2, literals[0]);
        self.link(id * 2 + 1, literals[1]);
        ClauseId(id)
    }

    fn link(&mut self, watch: u32, literal: Lit) {
        let head = &mut self.heads[literal.index()];
        self.clauses[watch as usize / 2].next[watch as usize % 2] = *head;
        *head = watch;
    }

    /// Starts going through the clauses that watch a literal which became false.
    pub(crate) fn start(&mut self, falsified: Lit) -> u32 {
        std::mem::replace(&mut self.heads[falsified.index()], END)
    }

    /// Continues until a clause has at most one literal left that can hold. `cursor` comes from [`start`](Self::start).
    pub(crate) fn visit(
        &mut self,
        falsified: Lit,
        cursor: &mut u32,
        is: impl Fn(Lit) -> Option<bool>,
        work: &mut u64,
    ) -> Visit {
        while *cursor != END {
            let watch = *cursor;
            let (number, side) = (watch as usize / 2, watch as usize % 2);
            let clause = self.clauses[number];
            *cursor = clause.next[side];
            *work += 1;
            let literals = &mut self.literals[clause.first as usize..][..clause.count as usize];
            let other = literals[1 - side];
            if is(other) != Some(true) {
                let replacement = (2..literals.len()).find(|&i| is(literals[i]) != Some(false));
                if let Some(i) = replacement {
                    literals.swap(side, i);
                    let watched = literals[side];
                    self.link(watch, watched);
                    continue;
                }
                self.link(watch, falsified);
                return Visit::Unit(other, ClauseId(number as u32));
            }
            self.link(watch, falsified);
        }
        Visit::Done
    }

    /// Puts back what [`visit`](Self::visit) didn't get to.
    pub(crate) fn stop(&mut self, falsified: Lit, mut cursor: u32) {
        while cursor != END {
            let next = self.clauses[cursor as usize / 2].next[cursor as usize % 2];
            self.link(cursor, falsified);
            cursor = next;
        }
    }

    /// Forgets the half of the derived clauses that has gone unused the longest. No clause may be in use as a reason.
    pub(crate) fn forget(&mut self) {
        let mut times: Vec<u32> = self
            .clauses
            .iter()
            .filter(|clause| clause.learned)
            .map(|clause| clause.used)
            .collect();
        times.sort_unstable();
        let Some(&cutoff) = times.get(times.len() / 2) else {
            return;
        };
        let old = std::mem::take(&mut self.clauses);
        let literals = std::mem::take(&mut self.literals);
        self.heads.fill(END);
        self.learned = 0;
        for clause in old {
            if !clause.learned || clause.used > cutoff || clause.count == 2 {
                let kept = &literals[clause.first as usize..][..clause.count as usize];
                self.add(kept, clause.step, clause.learned, clause.used);
            }
        }
    }
}
