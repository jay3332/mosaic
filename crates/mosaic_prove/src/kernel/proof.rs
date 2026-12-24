//! Checks what [`search`](super::search) says it has learned.
//!
//! A step is right if setting all literals of its clause to false leads to a contradiction by itself, only by looking at clauses in which a single
//! literal is left. That is simple enough to be checked by a few lines that share nothing with the search. The clauses to start with are made
//! here too, from the gates.

use super::circuit::{Circuit, Gate, Lit, NO};
use super::search::Step;

/// The clauses that say what a gate computes.
pub(crate) fn clauses(at: usize, gate: Gate) -> Vec<Vec<Lit>> {
    let out = Lit::of(at);
    match gate {
        Gate::No => vec![vec![!NO]],
        Gate::Input(_) => Vec::new(),
        Gate::And(a, b) => vec![vec![!out, a], vec![!out, b], vec![out, !a, !b]],
        Gate::Xor(a, b) => vec![
            vec![!out, a, b],
            vec![!out, !a, !b],
            vec![out, !a, b],
            vec![out, a, !b],
        ],
    }
}

#[derive(Default)]
struct Checker {
    clauses: Vec<Vec<Lit>>,
    /// For each literal, clauses that watch its opposite.
    watches: Vec<Vec<u32>>,
    is_set: Vec<bool>,
    trail: Vec<Lit>,
    done: usize,
    /// The clauses so far contradict each other.
    is_impossible: bool,
}

/// Whether the steps show that `root` never holds.
pub(crate) fn is_proof(circuit: &Circuit, root: Lit, steps: &[Step]) -> bool {
    let mut checker = Checker {
        watches: vec![Vec::new(); circuit.gates.len() * 2],
        is_set: vec![false; circuit.gates.len() * 2],
        ..Checker::default()
    };
    for (at, gate) in circuit.gates.iter().enumerate() {
        // A circuit isn't one if a gate depends on itself.
        if let Gate::And(a, b) | Gate::Xor(a, b) = gate
            && (a.gate() >= at || b.gate() >= at)
        {
            return false;
        }
        for clause in clauses(at, *gate) {
            checker.add(clause);
        }
    }
    let mut learned = Vec::new();
    for step in steps {
        if checker.is_impossible {
            break;
        }
        match step {
            Step::Learned(clause) => {
                if !checker.follows(clause) {
                    return false;
                }
                learned.push(checker.add(clause.clone()));
            }
            Step::Dropped(step) => match learned.get(*step as usize) {
                Some(Some(clause)) => checker.clauses[*clause as usize].clear(),
                Some(None) => {}
                None => return false,
            },
        }
    }
    checker.is_impossible || checker.follows(&[!root])
}

impl Checker {
    /// Adds a clause, and keeps what follows from it. Gives its number if it is one to look at.
    fn add(&mut self, clause: Vec<Lit>) -> Option<u32> {
        // What is known by now stays known, so a clause with a literal that holds isn't needed.
        if clause.iter().any(|lit| self.is_set[lit.index()]) {
            return None;
        }
        let mut clause = clause;
        clause.sort_unstable();
        clause.dedup();
        clause.retain(|lit| !self.is_set[(!*lit).index()]);
        match clause.as_slice() {
            [] => self.is_impossible = true,
            [one] => {
                self.is_set[one.index()] = true;
                self.trail.push(*one);
                if !self.propagate() {
                    self.is_impossible = true;
                }
            }
            [a, b, ..] => {
                let id = self.clauses.len() as u32;
                self.watches[(!*a).index()].push(id);
                self.watches[(!*b).index()].push(id);
                self.clauses.push(clause);
                return Some(id);
            }
        }
        None
    }

    /// Whether a contradiction follows when all of these are false.
    fn follows(&mut self, clause: &[Lit]) -> bool {
        if self.is_impossible {
            return true;
        }
        let (start, done) = (self.trail.len(), self.done);
        let mut contradicts = false;
        for lit in clause {
            if self.is_set[lit.index()] {
                contradicts = true;
                break;
            }
            if !self.is_set[(!*lit).index()] {
                self.is_set[(!*lit).index()] = true;
                self.trail.push(!*lit);
            }
        }
        let contradicts = contradicts || !self.propagate();
        for lit in self.trail.drain(start..) {
            self.is_set[lit.index()] = false;
        }
        self.done = done;
        contradicts
    }

    /// Sets what is left over in clauses. `false` if nothing is.
    fn propagate(&mut self) -> bool {
        while self.done < self.trail.len() {
            let lit = self.trail[self.done];
            self.done += 1;
            let mut watches = std::mem::take(&mut self.watches[lit.index()]);
            let mut is_fine = true;
            watches.retain(|id| {
                let clause = &mut self.clauses[*id as usize];
                if clause.is_empty() {
                    return false;
                }
                if !is_fine {
                    return true;
                }
                if clause[0] == !lit {
                    clause.swap(0, 1);
                }
                if self.is_set[clause[0].index()] {
                    return true;
                }
                let free = (2..clause.len()).find(|i| !self.is_set[(!clause[*i]).index()]);
                if let Some(free) = free {
                    clause.swap(1, free);
                    self.watches[(!clause[1]).index()].push(*id);
                    return false;
                }
                if self.is_set[(!clause[0]).index()] {
                    is_fine = false;
                } else {
                    self.is_set[clause[0].index()] = true;
                    self.trail.push(clause[0]);
                }
                true
            });
            let added = std::mem::replace(&mut self.watches[lit.index()], watches);
            self.watches[lit.index()].extend(added);
            if !is_fine {
                return false;
            }
        }
        true
    }
}
