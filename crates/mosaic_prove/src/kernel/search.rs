//! Looks for bits that make all clauses true: a search that learns from its mistakes.
//!
//! When a choice leads to a contradiction, the reasons for it become a new clause, and the search goes back to where that would have helped. Every
//! clause that it learns is written down, so that [`proof`](super::proof) can check them without trusting this module.

use super::circuit::Lit;

/// What the search did, in order.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Step {
    /// This follows from everything before it. An empty clause is a contradiction.
    Learned(Vec<Lit>),
    /// The clause that was learned as this one isn't used any more.
    Dropped(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Outcome {
    /// [`Search::value`] tells how.
    Possible,
    Impossible,
    /// It took too long.
    Open,
}

/// Position of a clause in [`Search::store`].
type Clause = u32;

const NONE: Clause = u32::MAX;

/// Words in front of the literals: how many there are, which step learned it, and how many levels it connects.
const HEADER: usize = 3;

#[derive(Clone, Copy)]
struct Watch {
    clause: Clause,
    /// Another literal of the clause. If that holds, the clause doesn't need to be looked at.
    other: Lit,
}

#[derive(Default)]
pub(crate) struct Search {
    store: Vec<u32>,
    learned: Vec<Clause>,
    watches: Vec<Vec<Watch>>,
    /// By literal: 1 if it holds, -1 if its opposite does, 0 if neither is known.
    values: Vec<i8>,
    level: Vec<u32>,
    reason: Vec<Clause>,
    trail: Vec<Lit>,
    levels: Vec<usize>,
    done: usize,
    activity: Vec<f64>,
    bump: f64,
    heap: Heap,
    phase: Vec<bool>,
    /// Variables that the current question is about.
    asked: Vec<bool>,
    seen: Vec<bool>,
    is_impossible: bool,
    pub steps: Vec<Step>,
    learned_steps: u32,
    /// Contradictions so far.
    pub conflicts: u64,
    /// Clauses looked at so far.
    pub work: u64,
    /// Every question is given up once this many clauses were looked at.
    pub most_work: u64,
    most_learned: usize,
}

/// Variables by activity, the highest one first.
#[derive(Default)]
struct Heap {
    items: Vec<u32>,
    /// Where each variable is, plus one.
    places: Vec<u32>,
}

impl Search {
    pub fn new() -> Self {
        Self {
            bump: 1.0,
            most_learned: 4000,
            most_work: u64::MAX,
            ..Self::default()
        }
    }

    /// Makes room for variables up to this number.
    pub fn reserve(&mut self, variables: usize) {
        while self.level.len() < variables {
            self.level.push(0);
            self.reason.push(NONE);
            self.activity.push(0.0);
            self.phase.push(false);
            self.seen.push(false);
            self.values.extend([0, 0]);
            self.watches.extend([Vec::new(), Vec::new()]);
            self.heap.places.push(0);
            self.asked.push(false);
        }
    }

    /// The value of a literal after [`Outcome::Possible`].
    pub fn value(&self, lit: Lit) -> bool {
        self.phase[lit.gate()] != lit.is_opposite()
    }

    /// Something that has to hold. Not between levels.
    pub fn add(&mut self, clause: &[Lit]) {
        debug_assert!(self.levels.is_empty());
        if self.is_impossible {
            return;
        }
        let mut lits = clause.to_vec();
        lits.sort_unstable();
        lits.dedup();
        let is_done = lits
            .iter()
            .enumerate()
            .any(|(i, lit)| self.values[lit.index()] == 1 || lits.get(i + 1) == Some(&!*lit));
        if is_done {
            return;
        }
        lits.retain(|lit| self.values[lit.index()] == 0);
        match lits.as_slice() {
            [] => self.fail(),
            [one] => {
                self.set(*one, NONE);
                if self.propagate() != NONE {
                    self.fail();
                }
            }
            _ => {
                self.attach(&lits, 0, 0);
            }
        }
    }

    /// Something that follows from what was added. It becomes a step.
    pub fn add_learned(&mut self, clause: &[Lit]) {
        self.note(clause.to_vec());
        self.add(clause);
    }

    /// Writes something down that follows from the steps so far, for steps that come after it. The search itself doesn't use it.
    pub fn note(&mut self, clause: Vec<Lit>) -> u32 {
        self.steps.push(Step::Learned(clause));
        self.learned_steps += 1;
        self.learned_steps - 1
    }

    fn fail(&mut self) {
        if !self.is_impossible {
            self.is_impossible = true;
            self.note(Vec::new());
        }
    }

    fn attach(&mut self, lits: &[Lit], step: u32, connected: u32) -> Clause {
        let clause = self.store.len() as Clause;
        self.store.extend([lits.len() as u32, step, connected]);
        self.store.extend(lits.iter().map(|lit| lit.0));
        self.watch(clause, lits[0], lits[1]);
        clause
    }

    fn watch(&mut self, clause: Clause, a: Lit, b: Lit) {
        self.watches[(!a).index()].push(Watch { clause, other: b });
        self.watches[(!b).index()].push(Watch { clause, other: a });
    }

    fn lits(&self, clause: Clause) -> &[u32] {
        let at = clause as usize;
        &self.store[at + HEADER..at + HEADER + self.store[at] as usize]
    }

    fn set(&mut self, lit: Lit, reason: Clause) {
        self.values[lit.index()] = 1;
        self.values[(!lit).index()] = -1;
        let variable = lit.gate();
        self.level[variable] = self.levels.len() as u32;
        self.reason[variable] = reason;
        self.phase[variable] = !lit.is_opposite();
        self.trail.push(lit);
    }

    /// Finds what follows from what is set. Gives a clause that doesn't hold any more, or [`NONE`].
    fn propagate(&mut self) -> Clause {
        while self.done < self.trail.len() {
            let lit = self.trail[self.done];
            self.done += 1;
            let mut watches = std::mem::take(&mut self.watches[lit.index()]);
            self.work += watches.len() as u64;
            let mut kept = 0;
            let mut at = 0;
            let mut broken = NONE;
            while at < watches.len() {
                let watch = watches[at];
                at += 1;
                if self.values[watch.other.index()] == 1 {
                    watches[kept] = watch;
                    kept += 1;
                    continue;
                }
                let start = watch.clause as usize + HEADER;
                let end = start + self.store[watch.clause as usize] as usize;
                // The literal that has become false goes second.
                if self.store[start] == (!lit).0 {
                    self.store.swap(start, start + 1);
                }
                let first = Lit(self.store[start]);
                let new = Watch {
                    clause: watch.clause,
                    other: first,
                };
                if self.values[first.index()] == 1 {
                    watches[kept] = new;
                    kept += 1;
                    continue;
                }
                let free = (start + 2..end).find(|i| self.values[self.store[*i] as usize] != -1);
                if let Some(free) = free {
                    self.store.swap(start + 1, free);
                    let lit = !Lit(self.store[start + 1]);
                    self.watches[lit.index()].push(new);
                    continue;
                }
                watches[kept] = new;
                kept += 1;
                if self.values[first.index()] == -1 {
                    broken = watch.clause;
                    break;
                }
                self.set(first, watch.clause);
            }
            while at < watches.len() {
                watches[kept] = watches[at];
                kept += 1;
                at += 1;
            }
            watches.truncate(kept);
            self.watches[lit.index()] = watches;
            if broken != NONE {
                self.done = self.trail.len();
                return broken;
            }
        }
        NONE
    }

    fn undo(&mut self, level: usize) {
        let Some(&start) = self.levels.get(level) else {
            return;
        };
        for lit in self.trail.drain(start..).rev() {
            self.values[lit.index()] = 0;
            self.values[(!lit).index()] = 0;
            if self.asked[lit.gate()] {
                self.heap.push(lit.gate() as u32, &self.activity);
            }
        }
        self.levels.truncate(level);
        self.done = start;
    }

    fn touch(&mut self, variable: usize) {
        self.activity[variable] += self.bump;
        if self.activity[variable] > 1e100 {
            self.activity.iter_mut().for_each(|a| *a *= 1e-100);
            self.bump *= 1e-100;
        }
        self.heap.raise(variable as u32, &self.activity);
    }

    /// Why a clause doesn't hold: a clause that follows from the others, whose first literal is the only one of the current level, and the level
    /// to go back to.
    fn explain(&mut self, broken: Clause) -> (Vec<Lit>, usize) {
        let current = self.levels.len() as u32;
        let mut clause = vec![Lit(0)];
        let mut touched = Vec::new();
        let mut open = 0;
        let mut reason = broken;
        let mut at = self.trail.len();
        let mut lit = None;
        loop {
            for i in 0..self.store[reason as usize] as usize {
                let other = Lit(self.store[reason as usize + HEADER + i]);
                let variable = other.gate();
                if Some(other) == lit || self.seen[variable] || self.level[variable] == 0 {
                    continue;
                }
                self.seen[variable] = true;
                touched.push(variable);
                self.touch(variable);
                if self.level[variable] == current {
                    open += 1;
                } else {
                    clause.push(other);
                }
            }
            loop {
                at -= 1;
                if self.seen[self.trail[at].gate()] {
                    break;
                }
            }
            let found = self.trail[at];
            open -= 1;
            if open == 0 {
                clause[0] = !found;
                break;
            }
            reason = self.reason[found.gate()];
            lit = Some(found);
        }
        // Leaves out what the others imply.
        let redundant: Vec<bool> = clause
            .iter()
            .map(|lit| {
                let reason = self.reason[lit.gate()];
                reason != NONE
                    && self.lits(reason).iter().all(|other| {
                        let variable = Lit(*other).gate();
                        variable == lit.gate() || self.seen[variable] || self.level[variable] == 0
                    })
            })
            .collect();
        let mut at = 0;
        clause.retain(|_| {
            at += 1;
            at == 1 || !redundant[at - 1]
        });
        for variable in touched {
            self.seen[variable] = false;
        }
        // The highest of the other levels goes second.
        let mut back = 0;
        for i in 1..clause.len() {
            let level = self.level[clause[i].gate()] as usize;
            if level > back {
                back = level;
                clause.swap(1, i);
            }
        }
        (clause, back)
    }

    fn learn(&mut self, clause: &[Lit]) {
        let step = self.note(clause.to_vec());
        if let [one] = clause {
            self.set(*one, NONE);
            return;
        }
        let mut levels: Vec<u32> = clause.iter().map(|lit| self.level[lit.gate()]).collect();
        levels.sort_unstable();
        levels.dedup();
        let id = self.attach(clause, step, levels.len() as u32);
        self.learned.push(id);
        self.set(clause[0], id);
    }

    /// Forgets half of what was learned, and puts the rest closer together.
    fn forget(&mut self) {
        let connected = |s: &Self, clause: Clause| s.store[clause as usize + 2];
        let mut order = std::mem::take(&mut self.learned);
        let is_reason = |s: &Self, clause: Clause| {
            let first = Lit(s.store[clause as usize + HEADER]);
            s.values[first.index()] == 1 && s.reason[first.gate()] == clause
        };
        order.sort_by_key(|clause| (connected(self, *clause), std::cmp::Reverse(*clause)));
        let half = order.len() / 2;
        let mut dropped = std::collections::HashSet::new();
        for clause in &order[half..] {
            if connected(self, *clause) > 2 && !is_reason(self, *clause) {
                dropped.insert(*clause);
                self.steps
                    .push(Step::Dropped(self.store[*clause as usize + 1]));
            }
        }
        // Clauses keep their order in the store.
        let old = std::mem::take(&mut self.store);
        let mut moved = std::collections::HashMap::new();
        let mut at = 0;
        while at < old.len() {
            let end = at + HEADER + old[at] as usize;
            if !dropped.contains(&(at as Clause)) {
                moved.insert(at as Clause, self.store.len() as Clause);
                self.store.extend_from_slice(&old[at..end]);
            }
            at = end;
        }
        self.learned = order.iter().filter_map(|c| moved.get(c).copied()).collect();
        for reason in &mut self.reason {
            if *reason != NONE {
                *reason = moved.get(reason).copied().unwrap_or(NONE);
            }
        }
        for watches in &mut self.watches {
            watches.retain_mut(|watch| match moved.get(&watch.clause) {
                Some(new) => {
                    watch.clause = *new;
                    true
                }
                None => false,
            });
        }
    }

    /// Whether everything that was added can hold together with some assumptions. If not, that no two of the assumptions hold together follows
    /// from the steps by setting one and looking what follows.
    ///
    /// Only `variables` are given values. Whatever these are, there have to be fitting values for all others.
    pub fn solve(
        &mut self,
        assumptions: &[Lit],
        variables: &[u32],
        most_conflicts: u64,
    ) -> Outcome {
        if self.is_impossible {
            return Outcome::Impossible;
        }
        for variable in variables {
            self.asked[*variable as usize] = true;
            self.heap.push(*variable, &self.activity);
        }
        let outcome = self.look(assumptions, most_conflicts);
        self.undo(0);
        for variable in variables {
            self.asked[*variable as usize] = false;
        }
        self.heap.clear();
        outcome
    }

    fn look(&mut self, assumptions: &[Lit], most_conflicts: u64) -> Outcome {
        let end = self.conflicts.saturating_add(most_conflicts);
        let mut restarts = 0;
        let mut until_restart = luby(restarts) * 100;
        loop {
            let broken = self.propagate();
            if broken != NONE {
                self.conflicts += 1;
                if self.levels.is_empty() {
                    self.fail();
                    return Outcome::Impossible;
                }
                let (clause, back) = self.explain(broken);
                self.undo(back);
                self.learn(&clause);
                self.bump /= 0.95;
                until_restart = until_restart.saturating_sub(1);
                continue;
            }
            if self.conflicts >= end || self.work >= self.most_work {
                return Outcome::Open;
            }
            if until_restart == 0 {
                restarts += 1;
                until_restart = luby(restarts) * 100;
                self.undo(0);
                if self.learned.len() > self.most_learned {
                    self.forget();
                    self.most_learned += 500;
                }
                continue;
            }
            // Assumptions first, each on a level of its own.
            if let Some(assumption) = assumptions.get(self.levels.len()) {
                match self.values[assumption.index()] {
                    -1 => return Outcome::Impossible,
                    1 => self.levels.push(self.trail.len()),
                    _ => {
                        self.levels.push(self.trail.len());
                        self.set(*assumption, NONE);
                    }
                }
                continue;
            }
            let Some(variable) = self.next() else {
                return Outcome::Possible;
            };
            self.levels.push(self.trail.len());
            let lit = Lit::of(variable).flipped_if(!self.phase[variable]);
            self.set(lit, NONE);
        }
    }

    /// The most active variable without a value.
    fn next(&mut self) -> Option<usize> {
        loop {
            let variable = self.heap.pop(&self.activity)? as usize;
            if self.values[variable * 2] == 0 {
                return Some(variable);
            }
        }
    }
}

/// 1 1 2 1 1 2 4 …
fn luby(mut at: u64) -> u64 {
    let (mut size, mut power) = (1, 0);
    while size < at + 1 {
        size = 2 * size + 1;
        power += 1;
    }
    while size - 1 != at {
        size = (size - 1) / 2;
        power -= 1;
        at %= size;
    }
    1 << power
}

impl Heap {
    fn clear(&mut self) {
        for variable in self.items.drain(..) {
            self.places[variable as usize] = 0;
        }
    }

    fn push(&mut self, variable: u32, activity: &[f64]) {
        if self.places[variable as usize] == 0 {
            self.items.push(variable);
            self.places[variable as usize] = self.items.len() as u32;
            self.up(self.items.len() - 1, activity);
        }
    }

    fn raise(&mut self, variable: u32, activity: &[f64]) {
        let place = self.places[variable as usize];
        if place > 0 {
            self.up(place as usize - 1, activity);
        }
    }

    fn pop(&mut self, activity: &[f64]) -> Option<u32> {
        let first = *self.items.first()?;
        self.places[first as usize] = 0;
        let last = self.items.pop()?;
        if !self.items.is_empty() {
            self.items[0] = last;
            self.places[last as usize] = 1;
            self.down(0, activity);
        }
        Some(first)
    }

    fn up(&mut self, mut at: usize, activity: &[f64]) {
        while at > 0 {
            let parent = (at - 1) / 2;
            if activity[self.items[parent] as usize] >= activity[self.items[at] as usize] {
                break;
            }
            self.swap(at, parent);
            at = parent;
        }
    }

    fn down(&mut self, mut at: usize, activity: &[f64]) {
        let of = |heap: &Self, i: usize| activity[heap.items[i] as usize];
        loop {
            let mut child = 2 * at + 1;
            if child >= self.items.len() {
                break;
            }
            if child + 1 < self.items.len() && of(self, child + 1) > of(self, child) {
                child += 1;
            }
            if of(self, at) >= of(self, child) {
                break;
            }
            self.swap(at, child);
            at = child;
        }
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.items.swap(a, b);
        self.places[self.items[a] as usize] = a as u32 + 1;
        self.places[self.items[b] as usize] = b as u32 + 1;
    }
}
