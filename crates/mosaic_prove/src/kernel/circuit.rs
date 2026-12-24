//! Circuits: numbers as bits, and operations as gates.
//!
//! Gates that are equal are one gate, and gates whose result follows from their operands aren't made.

use std::collections::HashMap;

/// A gate, or its opposite: twice the number of the gate, plus one for the opposite.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Lit(pub u32);

pub(crate) const NO: Lit = Lit(0);
pub(crate) const YES: Lit = Lit(1);

impl Lit {
    pub fn of(gate: usize) -> Self {
        Self((gate as u32) << 1)
    }

    pub fn gate(self) -> usize {
        self.0 as usize >> 1
    }

    pub fn is_opposite(self) -> bool {
        self.0 & 1 != 0
    }

    pub fn flipped_if(self, flip: bool) -> Self {
        Self(self.0 ^ u32::from(flip))
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl std::ops::Not for Lit {
    type Output = Self;

    fn not(self) -> Self {
        Self(self.0 ^ 1)
    }
}

/// What a gate computes. Operands come from gates with smaller numbers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Gate {
    /// Always false: gate 0.
    No,
    /// Anything, by number.
    Input(u32),
    And(Lit, Lit),
    Xor(Lit, Lit),
}

/// See the [module](self).
#[derive(Clone, Debug)]
pub(crate) struct Circuit {
    pub gates: Vec<Gate>,
    known: HashMap<Gate, Lit>,
    pub inputs: u32,
}

impl Default for Circuit {
    fn default() -> Self {
        Self {
            gates: vec![Gate::No],
            known: HashMap::new(),
            inputs: 0,
        }
    }
}

impl Circuit {
    pub fn input(&mut self) -> Lit {
        self.inputs += 1;
        self.gate(Gate::Input(self.inputs - 1))
    }

    fn gate(&mut self, gate: Gate) -> Lit {
        *self.known.entry(gate).or_insert_with(|| {
            self.gates.push(gate);
            Lit::of(self.gates.len() - 1)
        })
    }

    pub fn and(&mut self, a: Lit, b: Lit) -> Lit {
        let (a, b) = (a.min(b), a.max(b));
        if a == NO || a == !b {
            return NO;
        }
        if a == YES || a == b {
            return b;
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Gate::And(p, q) = self.gates[y.gate()] {
                if y.is_opposite() {
                    // `x && !(p && q)`
                    if p == !x || q == !x {
                        return x;
                    }
                    if p == x {
                        return self.and(x, !q);
                    }
                    if q == x {
                        return self.and(x, !p);
                    }
                } else {
                    if p == x || q == x {
                        return y;
                    }
                    if p == !x || q == !x {
                        return NO;
                    }
                }
            }
        }
        self.gate(Gate::And(a, b))
    }

    pub fn or(&mut self, a: Lit, b: Lit) -> Lit {
        !self.and(!a, !b)
    }

    pub fn xor(&mut self, a: Lit, b: Lit) -> Lit {
        let flip = a.is_opposite() != b.is_opposite();
        let (a, b) = (a.flipped_if(a.is_opposite()), b.flipped_if(b.is_opposite()));
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return NO.flipped_if(flip);
        }
        if a == NO {
            return b.flipped_if(flip);
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Gate::Xor(p, q) = self.gates[y.gate()] {
                if p == x {
                    return q.flipped_if(flip);
                }
                if q == x {
                    return p.flipped_if(flip);
                }
            }
        }
        self.gate(Gate::Xor(a, b)).flipped_if(flip)
    }

    /// `yes` where `when` holds, and otherwise `no`.
    pub fn select(&mut self, when: Lit, yes: Lit, no: Lit) -> Lit {
        if yes == no {
            return yes;
        }
        if yes == !no {
            return self.xor(when, no);
        }
        let (yes, no) = (self.and(when, yes), self.and(!when, no));
        self.or(yes, no)
    }

    /// Sum of three bits, and what goes to the next place.
    pub fn sum(&mut self, a: Lit, b: Lit, c: Lit) -> (Lit, Lit) {
        let one = self.xor(a, b);
        let (both, carried) = (self.and(a, b), self.and(one, c));
        (self.xor(one, c), self.or(both, carried))
    }

    /// The value of every gate for 64 inputs at once.
    pub fn simulate(&self, input: impl Fn(u32) -> u64, values: &mut Vec<u64>) {
        values.clear();
        for gate in &self.gates {
            values.push(gate.value(&input, |lit| value(values, lit)));
        }
    }
}

impl Gate {
    pub fn value(self, input: impl Fn(u32) -> u64, get: impl Fn(Lit) -> u64) -> u64 {
        match self {
            Self::No => 0,
            Self::Input(i) => input(i),
            Self::And(a, b) => get(a) & get(b),
            Self::Xor(a, b) => get(a) ^ get(b),
        }
    }
}

pub(crate) fn value(values: &[u64], lit: Lit) -> u64 {
    let value = values[lit.gate()];
    if lit.is_opposite() { !value } else { value }
}
