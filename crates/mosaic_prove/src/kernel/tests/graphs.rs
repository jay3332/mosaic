//! Random calculations on small numbers. All of their inputs can be tried one by one.

use std::sync::Arc;

use super::super::blast::blast;
use super::super::circuit::Gate;
use super::super::columns::{self, Digit};
use super::super::cover::{Condition, Covered, all_inputs, cover, plan};
use super::super::demand::demand;
use super::super::domain::Leaf;
use super::super::graph::{Graph, Range};
use super::super::normal::normalize;
use super::super::op::{Bits, Func, Id, Op, RealOp, Scalar};
use super::super::sample::Random;
use super::super::sweep::{Effort, Swept, sweep};
use super::super::values::Values;

/// A calculation, once in a graph that simplifies it and once as plain steps.
struct Sums {
    g: Graph,
    leaves: Vec<Leaf>,
    /// The steps, with operands as positions in here, and where each is in the graph.
    steps: Vec<(Op, Id)>,
    /// Whether each step is a float.
    reals: Vec<usize>,
    numbers: Vec<usize>,
    truths: Vec<usize>,
    random: Random,
}

/// Ranges of inputs, with what they are inside of.
const INPUTS: [(i128, i128); 7] = [
    (0, 1),
    (0, 15),
    (-8, 7),
    (0, 31),
    (-3, 12),
    (5, 9),
    (-16, 15),
];

impl Sums {
    fn new(seed: u64, count: usize, with_reals: bool) -> Self {
        let mut sums = Self {
            g: Graph::default(),
            leaves: Vec::new(),
            steps: Vec::new(),
            reals: Vec::new(),
            numbers: Vec::new(),
            truths: Vec::new(),
            random: Random::new(seed),
        };
        for at in 0..2 + sums.below(2) as u32 {
            let (least, most) = INPUTS[sums.below(INPUTS.len())];
            let id = sums.g.input(Range::Int(least, most));
            sums.leaves.push(Leaf {
                ty: mosaic_ir::TypeTable::INT,
                values: Some(Values::span(least, most)),
            });
            sums.put(Op::Input(at), id);
        }
        for value in [0, 1, 3, 8] {
            let id = sums.g.int(value);
            sums.put(Op::Int(value), id);
        }
        for _ in 0..count {
            sums.step(with_reals);
        }
        // Enough conditions, on what came last.
        for _ in 0..4 {
            let (a, b) = (sums.any(|s| &s.numbers), sums.any(|s| &s.numbers));
            let (na, nb) = (sums.steps[a].1, sums.steps[b].1);
            let made = sums.g.lt(na, nb);
            sums.put(Op::Lt(Id(a as u32), Id(b as u32)), made);
        }
        sums
    }

    fn below(&mut self, end: usize) -> usize {
        self.random.below(end as u64) as usize
    }

    fn put(&mut self, op: Op, id: Id) {
        let at = self.steps.len();
        self.steps.push((op, id));
        let list = match op {
            Op::Eq(..)
            | Op::Lt(..)
            | Op::RealLt(..)
            | Op::RealEq(..)
            | Op::RealLe(..)
            | Op::Same(..) => &mut self.truths,
            Op::Arith(..)
            | Op::ToReal(_)
            | Op::Neg(_)
            | Op::Floored(_)
            | Op::Single(_)
            | Op::ToSingle(_) => &mut self.reals,
            _ => &mut self.numbers,
        };
        list.push(at);
    }

    /// A step from before, more often a late one.
    fn any(&mut self, list: impl Fn(&Self) -> &Vec<usize>) -> usize {
        let count = list(self).len();
        let at = self.below(count).max(self.below(count));
        list(self)[at]
    }

    fn step(&mut self, with_reals: bool) {
        let a = self.any(|s| &s.numbers);
        let b = self.any(|s| &s.numbers);
        let id = |at: usize| Id(at as u32);
        let kinds = [
            (4, false),
            (4, true),
            (5, false),
            (8, false),
            (8, true),
            (32, true),
        ];
        let (count, is_signed) = kinds[self.below(kinds.len())];
        let bits = Bits { count, is_signed };
        let by = self.below(6) as i128;
        let kind = self.below(if with_reals { 27 } else { 21 });
        let (na, nb) = (self.steps[a].1, self.steps[b].1);
        let small = |s: &Self, id: Id| {
            let (least, most) = s.g.bounds(id);
            least.abs().max(most.abs()) < 1 << 40
        };
        // Numbers may not grow without end, which code can't make them do either.
        if !small(self, na) || !small(self, nb) {
            let made = self.g.wrap(na, bits);
            self.put(Op::Wrap(id(a), bits), made);
            return;
        }
        let g = &mut self.g;
        let (op, made) = match kind {
            0 | 1 => (Op::Add(id(a), id(b)), g.add(na, nb)),
            2 => (Op::Sub(id(a), id(b)), g.sub(na, nb)),
            3 => (Op::Mul(id(a), id(b)), g.mul(na, nb)),
            4 => (Op::Div(id(a), id(b)), g.div(na, nb)),
            5 => (Op::Rem(id(a), id(b)), g.rem(na, nb)),
            6 => (Op::BitAnd(id(a), id(b)), g.and(na, nb)),
            7 => (Op::BitOr(id(a), id(b)), g.or(na, nb)),
            8 => (Op::BitXor(id(a), id(b)), g.xor(na, nb)),
            9 | 10 => (Op::Wrap(id(a), bits), g.wrap(na, bits)),
            11 => (Op::Min(id(a), id(b)), g.min(na, nb)),
            12 => (Op::Max(id(a), id(b)), g.max(na, nb)),
            13 | 14 => {
                let at = self.steps.len();
                let nby = g.int(by);
                self.steps.push((Op::Int(by), nby));
                if kind == 13 {
                    (Op::Shr(id(a), id(at)), self.g.shr(na, nby))
                } else {
                    (Op::Shl(id(a), id(at), bits), self.g.shl(na, nby, bits))
                }
            }
            15 => (Op::Eq(id(a), id(b)), g.eq(na, nb)),
            16 => (Op::Lt(id(a), id(b)), g.lt(na, nb)),
            17 | 18 if !self.truths.is_empty() => {
                let when = self.any(|s| &s.truths);
                let nwhen = self.steps[when].1;
                (Op::If(id(when), id(a), id(b)), self.g.select(nwhen, na, nb))
            }
            19 if self.truths.len() > 1 => {
                let (a, b) = (self.any(|s| &s.truths), self.any(|s| &s.truths));
                let (na, nb) = (self.steps[a].1, self.steps[b].1);
                (Op::BitXor(id(a), id(b)), self.g.xor(na, nb))
            }
            20 => {
                let items: Vec<i128> = (0..16).map(|i: i128| i * i % 11 - 4).collect();
                let table = g.table(items);
                let low = self.steps.len();
                let mask = self.g.int(15);
                self.steps.push((Op::Int(15), mask));
                let at = self.g.and(na, mask);
                self.steps.push((Op::BitAnd(id(a), id(low)), at));
                (
                    Op::Item(table, id(low + 1)),
                    self.g.push(Op::Item(table, at)),
                )
            }
            21 => (Op::ToReal(id(a)), g.push(Op::ToReal(na))),
            22..=26 if !self.reals.is_empty() => {
                let (a, b) = (self.any(|s| &s.reals), self.any(|s| &s.reals));
                let (na, nb) = (self.steps[a].1, self.steps[b].1);
                let ops = [RealOp::Add, RealOp::Sub, RealOp::Mul, RealOp::Div];
                let op = ops[self.below(ops.len())];
                let g = &mut self.g;
                match kind {
                    22 | 23 => (Op::Arith(op, id(a), id(b)), g.arith(op, na, nb)),
                    24 => (Op::RealLt(id(a), id(b)), g.push(Op::RealLt(na, nb))),
                    25 => (Op::Same(id(a), id(b)), g.same(na, nb)),
                    _ => (Op::Single(id(a)), g.single(na)),
                }
            }
            _ => (Op::Add(id(a), id(b)), g.add(na, nb)),
        };
        self.put(op, made);
    }

    /// The values of all steps, without the graph.
    fn run(&self, input: &[Scalar]) -> Vec<Scalar> {
        let mut values: Vec<Scalar> = Vec::new();
        for (op, _) in &self.steps {
            let value = op.apply(
                |at| input[at as usize],
                |id| values[id.index()],
                |table, at| self.g.item_of(table, at),
            );
            values.push(value);
        }
        values
    }

    fn inputs(&self) -> Vec<Vec<Scalar>> {
        let mut all = vec![Vec::new()];
        for leaf in &self.leaves {
            let values = leaf.values.as_ref().expect("they are integers");
            all = all
                .into_iter()
                .flat_map(|before| {
                    (0..values.count()).map(move |at| {
                        let mut input: Vec<Scalar> = before.clone();
                        input.push(values.get(at));
                        input
                    })
                })
                .collect();
        }
        all
    }

    /// Conditions that aren't known from the start.
    fn conditions(&self, count: usize) -> Vec<Id> {
        let ids = self.truths.iter().rev().map(|at| self.steps[*at].1);
        ids.filter(|id| self.g.constant(*id).is_none())
            .take(count)
            .collect()
    }
}

#[test]
fn graphs_give_the_same_as_their_steps() {
    for seed in 0..super::seeds(300) {
        let sums = Sums::new(seed, 40, true);
        let ids: Vec<Id> = sums.steps.iter().map(|(_, id)| *id).collect();
        let (form, normal) = normalize(&sums.g, &ids);
        for input in sums.inputs().iter().step_by(7) {
            let expected = sums.run(input);
            let found = sums.g.evaluate(&ids, input);
            let normal = form.evaluate(&normal, input);
            for (at, expected) in expected.iter().enumerate() {
                let step = sums.steps[at];
                assert!(
                    expected.is_same(found[at]),
                    "seed {seed}, {step:?} for {input:?}"
                );
                assert!(
                    expected.is_same(normal[at]),
                    "seed {seed}, normal {step:?} for {input:?}"
                );
                if let (Scalar::Int(value), Range::Int(least, most)) =
                    (found[at], sums.g.range(ids[at]))
                {
                    assert!((least..=most).contains(&value), "seed {seed}, {step:?}");
                    let may = sums.g.may(ids[at]);
                    assert_eq!(value as u128 & !may, 0, "seed {seed}, bits of {step:?}");
                }
            }
        }
    }
}

#[test]
fn columns_find_the_first_input() {
    for seed in 0..super::seeds(300) {
        let sums = Sums::new(seed, 30, true);
        let conditions = sums.conditions(2);
        let [wanted, allowed] = conditions[..] else {
            continue;
        };
        let holds = |input: &Vec<Scalar>| {
            let values = sums.g.evaluate(&[allowed, wanted], input);
            (values[0].int() != 0, values[1].int() != 0)
        };
        let inputs = sums.inputs();
        let digits: Vec<Digit> = sums
            .leaves
            .iter()
            .enumerate()
            .map(|(i, leaf)| Digit {
                input: i as u32,
                values: leaf.values.clone().expect("they are integers"),
            })
            .collect();
        let found = columns::find(&sums.g, &digits, allowed, wanted);
        let first = inputs.iter().find(|input| holds(input) == (true, true));
        assert_eq!(found.first.is_some(), first.is_some(), "seed {seed}");
        match &found.first {
            Some(found) => assert_eq!(holds(found), (true, true), "seed {seed}"),
            None => {
                let count = inputs.iter().filter(|input| holds(input).0).count();
                assert_eq!(found.allowed, count as u64, "seed {seed}");
            }
        }
        let all: Vec<_> = inputs
            .iter()
            .filter(|input| holds(input).1)
            .cloned()
            .collect();
        let collected = columns::collect(&sums.g, &digits, wanted, all.len());
        // They come in another order.
        let sorted = |inputs: &[Vec<Scalar>]| {
            let numbers = |input: &Vec<Scalar>| input.iter().map(|n| n.int()).collect::<Vec<_>>();
            let mut all: Vec<Vec<i128>> = inputs.iter().map(numbers).collect();
            all.sort();
            all
        };
        let collected = collected.expect("there aren't more");
        assert_eq!(sorted(&collected), sorted(&all), "seed {seed}");
        if !all.is_empty() {
            let too_few = columns::collect(&sums.g, &digits, wanted, all.len() - 1);
            assert_eq!(too_few, None, "seed {seed}");
        }
        // The same inputs as rows.
        let rows = digits.iter().map(|digit| Digit {
            input: digit.input,
            values: Values::List(Arc::from_iter(
                inputs.iter().map(|input| input[digit.input as usize]),
            )),
        });
        let rows: Vec<Digit> = rows.collect();
        let found = columns::find_in_rows(&sums.g, &rows, allowed, wanted);
        assert_eq!(found.first.as_ref(), first, "seed {seed}, rows");
    }
}

#[test]
fn bits_without_demand_change_nothing() {
    let mut unused = 0;
    for seed in 0..super::seeds(300) {
        let mut sums = Sums::new(seed, 30, false);
        for id in sums.conditions(4) {
            let bits = demand(&sums.g, id);
            for input in sums.inputs().iter().step_by(5) {
                let before = sums.g.evaluate(&[id], input)[0].int();
                for at in 0..input.len() {
                    let used = bits.iter().find(|(known, _)| *known == at as u32);
                    let used = used.map_or(0, |(_, bits)| *bits);
                    let flip = 1i128 << sums.below(6);
                    let changed = input[at].int() ^ flip;
                    let (least, most) = sums.leaves[at]
                        .values
                        .as_ref()
                        .and_then(Values::bounds)
                        .expect("a range");
                    // All bits that the flip changed.
                    if used & (changed ^ input[at].int()) as u128 != 0
                        || changed < least
                        || changed > most
                    {
                        continue;
                    }
                    unused += 1;
                    let mut other = input.clone();
                    other[at] = Scalar::Int(changed);
                    let after = sums.g.evaluate(&[id], &other)[0].int();
                    assert_eq!(
                        before, after,
                        "seed {seed}, {id:?}: {input:?} and {other:?}"
                    );
                }
            }
        }
    }
    assert!(unused > 0);
}

#[test]
fn covering_and_circuits_agree_with_trying() {
    let (mut never, mut holds, mut open) = (0, 0, 0);
    for seed in 0..super::seeds(400) {
        let mut sums = Sums::new(seed, 25, seed % 4 == 0);
        let conditions = sums.conditions(3);
        let [first, second, allowed] = conditions[..] else {
            continue;
        };
        // Conditions that hold rarely, or never.
        let (a, b) = (sums.g.and(first, second), sums.g.not(second));
        let b = sums.g.and(b, first);
        let shares = sums.g.and(a, b);
        for parts in [vec![a, b], vec![a], vec![b], vec![shares]] {
            let expected = |input: &Vec<Scalar>| {
                let is_allowed = sums.g.evaluate(&[allowed], input)[0].int() != 0;
                let parts = sums.g.evaluate(&parts, input);
                is_allowed && parts.iter().any(|part| part.int() != 0)
            };
            let count = sums.inputs().iter().filter(|input| expected(input)).count();
            let mut g = sums.g.clone();
            let conditions: Vec<Condition> = parts
                .iter()
                .map(|holds| Condition {
                    holds: *holds,
                    of: Vec::new(),
                })
                .collect();
            let plan = plan(&g, &sums.leaves, allowed, &conditions);
            match cover(&mut g, &sums.leaves, allowed, &plan) {
                Covered::Never { allowed: counted } => {
                    assert_eq!(count, 0, "seed {seed}");
                    let is_allowed =
                        |input: &Vec<Scalar>| sums.g.evaluate(&[allowed], input)[0].int() != 0;
                    let all = sums
                        .inputs()
                        .iter()
                        .filter(|input| is_allowed(input))
                        .count();
                    let counted = counted.unwrap_or(all as u128);
                    assert_eq!(counted, all as u128, "seed {seed}");
                }
                Covered::Holds(input) => {
                    let leaves = sums.leaves.iter().zip(input);
                    let input: Vec<Scalar> = leaves
                        .map(|(leaf, value)| {
                            let (least, _) = leaf
                                .values
                                .as_ref()
                                .and_then(Values::bounds)
                                .expect("a range");
                            value.unwrap_or(Scalar::Int(least))
                        })
                        .collect();
                    assert!(expected(&input), "seed {seed}: {input:?}");
                }
            }
            let mut any = g.truth(false);
            for part in &parts {
                any = g.or(any, *part);
            }
            let root = g.and(any, allowed);
            let listed = all_inputs(&g, &sums.leaves, root, 1 << 30, 1 << 20);
            assert_eq!(listed.map(|all| all.len()), Some(count), "seed {seed}");
            let Some(blasted) = blast(&g, root) else {
                open += 1;
                continue;
            };
            match sweep(blasted.circuit.clone(), blasted.root, Effort::default()) {
                Swept::Never => {
                    never += 1;
                    assert_eq!(count, 0, "seed {seed}");
                }
                Swept::Holds(bits) => {
                    holds += 1;
                    if blasted.is_loose {
                        continue;
                    }
                    let mut input: Vec<Scalar> = sums.inputs()[0].clone();
                    for (at, word) in &blasted.inputs {
                        let kind = Bits {
                            count: word.len() as u8,
                            is_signed: true,
                        };
                        let ones = word.iter().enumerate().filter(|(_, lit)| {
                            let Gate::Input(i) = blasted.circuit.gates[lit.gate()] else {
                                return false;
                            };
                            bits[i as usize] != lit.is_opposite()
                        });
                        let number = ones.fold(0i128, |all, (place, _)| all | 1 << place);
                        input[*at as usize] = Scalar::Int(kind.wrap(number));
                    }
                    assert!(expected(&input), "seed {seed}: {input:?}");
                }
                Swept::Open => open += 1,
            }
        }
    }
    println!("{never} never, {holds} hold, {open} open");
    assert!(never > 0 && holds > 0 && open * 20 < never + holds);
}

/// Every operation on single floats, integers of all sizes and colors, against the graph on columns.
#[test]
fn columns_calculate_like_single_numbers() {
    let mut random = Random::new(1);
    let mut g = Graph::default();
    let ranges = [
        (i128::from(i64::MIN), i128::from(i64::MAX)),
        (0, i128::from(u64::MAX)),
        (0, i128::from(u32::MAX)),
        (i128::from(i32::MIN), i128::from(i32::MAX)),
        (-128, 127),
        (0, 1),
    ];
    let ints: Vec<Id> = ranges
        .iter()
        .map(|(a, b)| g.input(Range::Int(*a, *b)))
        .collect();
    let reals: Vec<Id> = (0..2).map(|_| g.input(Range::Real)).collect();
    let mut all = Vec::new();
    let kinds: Vec<Bits> = [8, 16, 32, 64]
        .into_iter()
        .flat_map(|count| [true, false].map(|is_signed| Bits { count, is_signed }))
        .collect();
    for a in &ints {
        for b in &ints {
            let (a, b) = (*a, *b);
            all.extend([
                Op::Add(a, b),
                Op::Sub(a, b),
                Op::Div(a, b),
                Op::Rem(a, b),
                Op::BitAnd(a, b),
                Op::BitOr(a, b),
                Op::BitXor(a, b),
                Op::Shr(a, b),
                Op::Min(a, b),
                Op::Max(a, b),
                Op::Eq(a, b),
                Op::Lt(a, b),
                Op::If(ints[5], a, b),
            ]);
            if g.has_product(a, b) {
                all.push(Op::Mul(a, b));
            }
            for bits in &kinds {
                all.extend([
                    Op::Shl(a, b, *bits),
                    Op::MulLow(a, b, *bits),
                    Op::MulOver(a, b, *bits),
                ]);
            }
        }
        all.push(Op::ToReal(*a));
        all.push(Op::ToSingle(*a));
        all.extend(kinds.iter().map(|bits| Op::Wrap(*a, *bits)));
    }
    let [x, y] = reals[..] else { unreachable!() };
    for op in [
        RealOp::Add,
        RealOp::Sub,
        RealOp::Mul,
        RealOp::Div,
        RealOp::Rem,
    ] {
        all.push(Op::Arith(op, x, y));
    }
    all.extend([
        Op::Neg(x),
        Op::Sqrt(x),
        Op::Floored(x),
        Op::Single(x),
        Op::RealEq(x, y),
        Op::RealLt(x, y),
        Op::RealLe(x, y),
        Op::Same(x, y),
        Op::If(ints[5], x, y),
    ]);
    for func in [
        Func::HasRound,
        Func::Round,
        Func::HasFloor,
        Func::Floor,
        Func::HasCeil,
        Func::Ceil,
        Func::HasTruncate,
        Func::Truncate,
        Func::IsInt,
        Func::Int,
        Func::IsInt64,
        Func::Int64,
        Func::Nearest,
    ] {
        all.push(Op::Call(func, [x; 4]));
    }
    for func in [
        Func::HasBytesTimes,
        Func::BytesTimes,
        Func::HasBytesOver,
        Func::BytesOver,
    ] {
        all.push(Op::Call(func, [ints[0], x, x, x]));
    }
    all.push(Op::Call(
        Func::BytesRatio,
        [ints[0], ints[3], ints[3], ints[3]],
    ));
    all.push(Op::Call(Func::Mix, [ints[2], ints[2], x, x]));
    let made: Vec<Id> = all.iter().map(|op| g.push(*op)).collect();
    // One row for each value, so that each is compared with what the column gives.
    let leaves = ranges
        .iter()
        .map(|(a, b)| Some(Values::span(*a, *b)))
        .chain([None, None]);
    let leaves: Vec<Leaf> = leaves
        .map(|values| Leaf {
            ty: mosaic_ir::TypeTable::INT,
            values,
        })
        .collect();
    let rows = 3000;
    let columns = super::super::sample::inputs(&leaves, rows, &mut random);
    for (op, id) in all.iter().zip(&made) {
        let digits: Vec<Digit> = columns
            .iter()
            .enumerate()
            .map(|(i, column)| Digit {
                input: i as u32,
                values: Values::List(Arc::from(&column[..])),
            })
            .collect();
        // The expected results as one more input.
        let expected: Vec<Scalar> = (0..rows)
            .map(|row| {
                op.apply(
                    |at| columns[at as usize][row],
                    |id| match g.op(id) {
                        Op::Input(at) => columns[at as usize][row],
                        _ => unreachable!("operands are inputs"),
                    },
                    |_, _| unreachable!("no tables"),
                )
            })
            .collect();
        let mut g = g.clone();
        let is_real = g.is_real(*id);
        let input = g.input(g.range(*id));
        let equal = if is_real {
            g.push(Op::Same(input, *id))
        } else {
            g.push(Op::Eq(input, *id))
        };
        let differs = g.not(equal);
        let mut digits = digits;
        digits.push(Digit {
            input: columns.len() as u32,
            values: Values::List(expected.into()),
        });
        let always = g.truth(true);
        let found = columns::find_in_rows(&g, &digits, always, differs);
        assert_eq!(found.first, None, "{op:?}");
    }
}
