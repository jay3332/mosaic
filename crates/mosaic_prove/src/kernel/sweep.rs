//! Decides whether a condition on circuits can hold.
//!
//! The two sides of a comparison often have the same number in the middle, computed in different ways. So the circuit is gone through from
//! the inputs on: gates that are equal for many random inputs are shown to be equal by a short search, and then the second one is replaced by
//! the first. What is left of the condition is searched as a whole.

use std::collections::HashMap;

use super::circuit::{Circuit, Gate, Lit, NO, value};
use super::proof;
use super::sample::Random;
use super::search::{Outcome, Search};

/// What came out.
#[derive(Clone, Debug)]
pub(crate) enum Swept {
    /// The condition never holds. A proof was checked.
    Never,
    /// It holds for these values of the inputs of the circuit.
    Holds(Vec<bool>),
    /// It took too long.
    Open,
}

/// How much is tried. All but the last are in contradictions.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Effort {
    /// For two gates that look equal.
    pub pair: u64,
    /// For all of them.
    pub pairs: u64,
    /// For the condition.
    pub root: u64,
    /// For everything, in clauses that are looked at.
    pub work: u64,
}

impl Default for Effort {
    fn default() -> Self {
        Self {
            pair: 100,
            pairs: 100_000,
            root: 200_000,
            work: 300_000_000,
        }
    }
}

/// Groups of 64 random inputs.
const ROUNDS: usize = 8;

/// So many inputs that showed a difference are used together to tell other gates apart.
const FOUND: usize = 16;

struct Sweep {
    circuit: Circuit,
    search: Search,
    /// Gates that the search knows.
    loaded: usize,
    /// Values of every gate for 64 inputs at a time.
    values: Vec<Vec<u64>>,
    /// How many values were computed for inputs that showed a difference.
    simulated: u64,
    /// Inputs for which two gates differ that looked equal.
    found: Vec<Vec<bool>>,
    /// What each gate is replaced by, once that is known.
    new: Vec<Option<Lit>>,
    /// Gates that nothing else is equal to, by their values for the inputs so far.
    classes: HashMap<Vec<u64>, Lit>,
    /// Marks gates that were visited.
    visited: Vec<u32>,
    visits: u32,
}

/// Whether `root` can hold.
pub(crate) fn sweep(circuit: Circuit, root: Lit, effort: Effort) -> Swept {
    let gates = circuit.gates.len();
    let mut random = Random::new(gates as u64);
    let mut sweep = Sweep {
        circuit,
        search: Search::new(),
        loaded: 0,
        values: Vec::new(),
        simulated: 0,
        found: Vec::new(),
        new: vec![None; gates],
        classes: HashMap::new(),
        visited: Vec::new(),
        visits: 0,
    };
    sweep.search.most_work = effort.work;
    for _ in 0..ROUNDS {
        let words: Vec<u64> = (0..sweep.circuit.inputs).map(|_| random.next()).collect();
        let mut values = Vec::with_capacity(gates);
        sweep
            .circuit
            .simulate(|input| words[input as usize], &mut values);
        let hits = value(&values, root);
        if hits != 0 {
            let lane = hits.trailing_zeros();
            return Swept::Holds(words.iter().map(|word| word >> lane & 1 != 0).collect());
        }
        sweep.values.push(values);
    }
    let left = sweep.merge(root, effort);
    if left == NO {
        return sweep.finish(root);
    }
    match sweep.solve(&[left], effort.root) {
        Outcome::Impossible => sweep.finish(root),
        Outcome::Possible => Swept::Holds(sweep.model()),
        Outcome::Open => Swept::Open,
    }
}

impl Sweep {
    /// Tells the search about new gates.
    fn load(&mut self) {
        let gates = &self.circuit.gates;
        self.search.reserve(gates.len());
        for (at, gate) in gates.iter().enumerate().skip(self.loaded) {
            for clause in proof::clauses(at, *gate) {
                self.search.add(&clause);
            }
        }
        self.loaded = gates.len();
    }

    /// The values of new gates.
    fn simulate(&mut self) {
        for values in &mut self.values {
            for gate in &self.circuit.gates[values.len()..] {
                let new = gate.value(
                    |_| unreachable!("there are no new inputs"),
                    |lit| value(values, lit),
                );
                values.push(new);
            }
        }
        self.new.resize(self.circuit.gates.len(), None);
    }

    /// The gates that some others need, from the first to the last.
    fn cone(&mut self, roots: &[Lit]) -> Vec<u32> {
        self.visited.resize(self.circuit.gates.len(), 0);
        self.visits += 1;
        let mut open: Vec<u32> = roots.iter().map(|lit| lit.gate() as u32).collect();
        let mut all = Vec::new();
        while let Some(at) = open.pop() {
            let mark = &mut self.visited[at as usize];
            if *mark == self.visits {
                continue;
            }
            *mark = self.visits;
            all.push(at);
            if let Gate::And(a, b) | Gate::Xor(a, b) = self.circuit.gates[at as usize] {
                open.extend([a.gate() as u32, b.gate() as u32]);
            }
        }
        all.sort_unstable();
        all
    }

    fn solve(&mut self, assumptions: &[Lit], effort: u64) -> Outcome {
        self.load();
        let cone = self.cone(assumptions);
        self.search.solve(assumptions, &cone, effort)
    }

    /// The values of the inputs that the search found.
    fn model(&self) -> Vec<bool> {
        let mut inputs = vec![false; self.circuit.inputs as usize];
        for (at, gate) in self.circuit.gates.iter().enumerate() {
            if let Gate::Input(input) = gate {
                inputs[*input as usize] = self.search.value(Lit::of(at));
            }
        }
        inputs
    }

    /// Checks the proof that the condition never holds.
    fn finish(self, root: Lit) -> Swept {
        if proof::is_proof(&self.circuit, root, &self.search.steps) {
            Swept::Never
        } else {
            debug_assert!(false, "a proof was wrong");
            Swept::Open
        }
    }

    /// The values of a gate or of its opposite, whichever start with 0, and whether it is the opposite.
    fn signature(&self, gate: usize) -> (Vec<u64>, bool) {
        let flip = self.values[0][gate] & 1 != 0;
        let mask = if flip { u64::MAX } else { 0 };
        (self.values.iter().map(|v| v[gate] ^ mask).collect(), flip)
    }

    /// Goes through the circuit and gives what the condition has become.
    fn merge(&mut self, root: Lit, effort: Effort) -> Lit {
        self.classes.insert(vec![0; self.values.len()], NO);
        self.new[NO.gate()] = Some(NO);
        let end = effort.pairs;
        for at in self.cone(&[root]) {
            let at = at as usize;
            if self.new[at].is_some() {
                continue;
            }
            let own = Lit::of(at);
            let made = match self.circuit.gates[at] {
                Gate::No | Gate::Input(_) => own,
                Gate::And(a, b) => {
                    let (a, b) = (self.replaced(a), self.replaced(b));
                    self.circuit.and(a, b)
                }
                Gate::Xor(a, b) => {
                    let (a, b) = (self.replaced(a), self.replaced(b));
                    self.circuit.xor(a, b)
                }
            };
            self.simulate();
            if made != own {
                self.load();
                self.note_equal(own, made);
            }
            if self.new[made.gate()].is_none() {
                let gate = Lit::of(made.gate());
                let has_time = self.search.conflicts < end && self.simulated < effort.work;
                let new = if has_time {
                    self.known_equal(gate, effort.pair)
                } else {
                    None
                };
                self.new[made.gate()] = Some(new.unwrap_or(gate));
                if self.found.len() >= FOUND {
                    self.add_found();
                }
            }
            self.new[at] = Some(self.replaced(made));
        }
        self.replaced(root)
    }

    fn replaced(&self, lit: Lit) -> Lit {
        let new = self.new[lit.gate()].expect("operands come first");
        new.flipped_if(lit.is_opposite())
    }

    /// Writes down that a gate equals the one made from what its operands were replaced by.
    fn note_equal(&mut self, own: Lit, made: Lit) {
        for (a, b) in [(own, made), (made, own)] {
            if let Gate::Xor(operand, _) = self.circuit.gates[own.gate()] {
                // What follows from a value of an operand is seen for each of its values.
                self.search.note(vec![!a, b, operand]);
                self.search.note(vec![!a, b, !operand]);
            }
            self.search.add_learned(&[!a, b]);
        }
    }

    /// A gate that was looked at before and is equal to this one.
    fn known_equal(&mut self, gate: Lit, effort: u64) -> Option<Lit> {
        let (signature, flip) = self.signature(gate.gate());
        let Some(known) = self.classes.get(&signature) else {
            self.classes.insert(signature, gate.flipped_if(flip));
            return None;
        };
        let known = known.flipped_if(flip);
        for (a, b) in [(gate, known), (known, gate)] {
            match self.solve(&[a, !b], effort) {
                Outcome::Impossible => self.search.add_learned(&[!a, b]),
                Outcome::Possible => {
                    let model = self.model();
                    self.found.push(model);
                    return None;
                }
                Outcome::Open => return None,
            }
        }
        Some(known)
    }

    /// Another group of values, from inputs that were found.
    fn add_found(&mut self) {
        let found = std::mem::take(&mut self.found);
        let word = |input: u32| {
            let bits = found.iter().take(64).enumerate();
            bits.fold(0u64, |word, (lane, values)| {
                word | u64::from(values[input as usize]) << lane
            })
        };
        let mut values = Vec::with_capacity(self.circuit.gates.len());
        self.circuit.simulate(word, &mut values);
        self.values.push(values);
        self.simulated += (self.new.len() * self.values.len()) as u64;
        self.classes.clear();
        for gate in 0..self.new.len() {
            if self.new[gate] == Some(Lit::of(gate)) {
                let (signature, flip) = self.signature(gate);
                let lit = Lit::of(gate).flipped_if(flip);
                self.classes.entry(signature).or_insert(lit);
            }
        }
    }
}
