//! The search and its proofs, against trying all values.

use super::super::circuit::{Circuit, Gate, Lit, NO, YES, value};
use super::super::proof::is_proof;
use super::super::sample::Random;
use super::super::search::{Outcome, Search, Step};
use super::super::sweep::{Effort, Swept, sweep};

#[test]
fn the_search_agrees_with_trying() {
    let (mut possible, mut impossible) = (0, 0);
    for seed in 0..super::seeds(2000) {
        let mut random = Random::new(seed);
        let count = 3 + random.below(9) as usize;
        let clauses: Vec<Vec<Lit>> = (0..count as u64 * 2 + random.below(count as u64 * 3))
            .map(|_| {
                let mut clause: Vec<Lit> = (0..if random.below(12) == 0 {
                    1
                } else {
                    2 + random.below(3)
                })
                    .map(|_| {
                        let lit = Lit::of(1 + random.below(count as u64) as usize);
                        lit.flipped_if(random.below(2) == 1)
                    })
                    .collect();
                clause.sort_unstable();
                clause.dedup();
                clause
            })
            .collect();
        let holds = |values: u32, lit: Lit| (values >> lit.gate() & 1 != 0) != lit.is_opposite();
        let mut search = Search::new();
        search.reserve(count + 1);
        for clause in &clauses {
            search.add(clause);
        }
        let variables: Vec<u32> = (1..=count as u32).collect();
        // Several questions to the same search, so that what it learned from one is used for the next.
        for _ in 0..4 {
            let mut assumptions: Vec<Lit> = (0..random.below(3))
                .map(|_| {
                    Lit::of(1 + random.below(count as u64) as usize)
                        .flipped_if(random.below(2) == 1)
                })
                .collect();
            assumptions.dedup();
            let fits = |values: &u32| {
                clauses
                    .iter()
                    .all(|clause| clause.iter().any(|lit| holds(*values, *lit)))
                    && assumptions.iter().all(|lit| holds(*values, *lit))
            };
            let expected = (0..2u32 << count).step_by(2).any(|values| fits(&values));
            match search.solve(&assumptions, &variables, u64::MAX) {
                Outcome::Possible => {
                    possible += 1;
                    let mut values = 0;
                    for variable in 1..=count {
                        values |= u32::from(search.value(Lit::of(variable))) << variable;
                    }
                    assert!(fits(&values), "seed {seed}: {values:b}");
                }
                Outcome::Impossible => {
                    impossible += 1;
                    assert!(!expected, "seed {seed}");
                }
                Outcome::Open => panic!("seed {seed}: there is no limit"),
            }
        }
    }
    assert!(possible > 0 && impossible > 0);
}

/// Random gates over a few inputs.
fn circuit(random: &mut Random, inputs: usize, gates: usize) -> (Circuit, Lit) {
    let mut circuit = Circuit::default();
    let mut lits: Vec<Lit> = (0..inputs).map(|_| circuit.input()).collect();
    for _ in 0..gates {
        let mut any = || {
            let at = random
                .below(lits.len() as u64)
                .max(random.below(lits.len() as u64));
            lits[at as usize].flipped_if(random.below(2) == 1)
        };
        let (a, b) = (any(), any());
        let made = if random.below(3) == 0 {
            circuit.xor(a, b)
        } else {
            circuit.and(a, b)
        };
        if made != NO && made != YES {
            lits.push(made);
        }
    }
    (circuit, *lits.last().expect("there are inputs"))
}

fn count(circuit: &Circuit, root: Lit) -> usize {
    let every = 1u64 << circuit.inputs;
    (0..every)
        .filter(|values| {
            let mut all = Vec::new();
            circuit.simulate(|input| (values >> input & 1) * u64::MAX, &mut all);
            value(&all, root) != 0
        })
        .count()
}

#[test]
fn sweeping_agrees_with_trying() {
    let (mut never, mut holds) = (0, 0);
    for seed in 0..super::seeds(2000) {
        let mut random = Random::new(seed);
        let (mut made, root) = circuit(&mut random, 6, 40);
        // Two such conditions together hold rarely.
        let (more, other) = {
            let at = 1 + random.below(made.gates.len() as u64 - 1) as usize;
            (Lit::of(at), Lit::of(1 + random.below(at as u64) as usize))
        };
        let root = made.and(root, more);
        let root = made.and(root, !other);
        let expected = count(&made, root);
        match sweep(made.clone(), root, Effort::default()) {
            Swept::Never => {
                never += 1;
                assert_eq!(expected, 0, "seed {seed}");
            }
            Swept::Holds(bits) => {
                holds += 1;
                let mut all = Vec::new();
                made.simulate(|input| u64::from(bits[input as usize]), &mut all);
                assert_eq!(value(&all, root) & 1, 1, "seed {seed}");
            }
            Swept::Open => panic!("seed {seed}: this is small"),
        }
    }
    assert!(never > 0 && holds > 0);
}

/// Whatever is claimed, a condition that can hold isn't refuted.
#[test]
fn wrong_proofs_are_noticed() {
    let mut tried = 0;
    for seed in 0..super::seeds(1000) {
        let mut random = Random::new(seed);
        let (made, root) = circuit(&mut random, 5, 20);
        if count(&made, root) == 0 {
            continue;
        }
        tried += 1;
        let mut steps = vec![];
        for _ in 0..random.below(12) {
            let clause = (0..random.below(4)).map(|_| {
                let lit = Lit::of(random.below(made.gates.len() as u64) as usize);
                lit.flipped_if(random.below(2) == 1)
            });
            steps.push(Step::Learned(clause.collect()));
        }
        steps.push(Step::Learned(vec![!root]));
        steps.push(Step::Learned(Vec::new()));
        assert!(!is_proof(&made, root, &steps), "seed {seed}");
        assert!(!is_proof(&made, root, &[]), "seed {seed}");
    }
    assert!(tried > 0);
}

/// Adding in another order, with 32 bits: too much to try, and hard without knowing which sums in between are the same.
#[test]
fn sums_in_another_order() {
    let mut c = Circuit::default();
    let words: Vec<Vec<Lit>> = (0..3)
        .map(|_| (0..32).map(|_| c.input()).collect())
        .collect();
    let add = |c: &mut Circuit, a: &[Lit], b: &[Lit]| -> Vec<Lit> {
        let mut carry = NO;
        let bits = a.iter().zip(b);
        bits.map(|(a, b)| {
            let (sum, next) = c.sum(*a, *b, carry);
            carry = next;
            sum
        })
        .collect()
    };
    let left = add(&mut c, &words[0], &words[1]);
    let left = add(&mut c, &left, &words[2]);
    let right = add(&mut c, &words[1], &words[0]);
    let right = add(&mut c, &words[2], &right);
    let mut differs = NO;
    for (a, b) in left.iter().zip(&right) {
        let other = c.xor(*a, *b);
        differs = c.or(differs, other);
    }
    assert!(matches!(
        sweep(c.clone(), differs, Effort::default()),
        Swept::Never
    ));
    let gate = c
        .gates
        .iter()
        .rposition(|gate| matches!(gate, Gate::And(..)));
    assert!(gate.is_some());
}
