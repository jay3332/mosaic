//! Evaluates a [`Graph`] for very many inputs, a block of them at a time.
//!
//! Some inputs vary inside of a block, the others from block to block. What depends only on the ones or only on the others isn't computed again
//! for each block. Every node has a column of the smallest numbers that hold its range.

use std::ops::Range as Lanes;
use std::sync::atomic::{AtomicU64, Ordering};

use super::graph::{Graph, Range};
use super::op::{Bits, Id, Op, RealOp, Scalar, amount, same};
use super::values::Values;

/// How many inputs a block has at most.
const LANES: usize = 1024;

/// Fewer lanes than this aren't worth a block, so more inputs vary inside of it.
const FEW_LANES: u64 = 256;

/// So many blocks are done before looking for others.
const BATCH: u64 = 32;

/// An input that takes several values.
#[derive(Clone, Debug)]
pub(crate) struct Digit {
    pub input: u32,
    pub values: Values,
}

/// What [`find`] saw.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    /// An input for which the condition holds: the values of the digits.
    pub first: Option<Vec<Scalar>>,
    /// How many inputs are allowed, if all were tried.
    pub allowed: u64,
}

/// How a graph is evaluated.
struct Plan<'g> {
    g: &'g Graph,
    digits: &'g [Digit],
    /// The digits that vary inside of a block, the last one fastest, and how often each value is repeated.
    inner: Vec<(usize, u64)>,
    outer: Vec<(usize, u64)>,
    /// How many combinations there are of each.
    inner_count: u64,
    outer_count: u64,
    /// Nodes that depend on no input or on outer ones, those that depend on inner ones, and those that depend on both.
    once: Vec<Id>,
    per_chunk: Vec<Id>,
    per_block: Vec<Id>,
    /// Nodes of `once` that are needed as columns.
    spread: Vec<Id>,
    /// Column of each node.
    slots: Vec<usize>,
    /// The class of each column.
    classes: Vec<Class>,
    allowed: Id,
    wanted: Id,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Class {
    W32,
    W64,
    W128,
    Real,
}

#[derive(Clone, Debug)]
enum Column {
    W32(Vec<i32>),
    W64(Vec<i64>),
    W128(Vec<i128>),
    Real(Vec<f64>),
}

const NOWHERE: usize = usize::MAX;

/// Looks for an input for which `wanted` holds, where `allowed` does too. Which one is found of several is always the same.
pub(crate) fn find(g: &Graph, digits: &[Digit], allowed: Id, wanted: Id) -> Found {
    find_with(&Plan::new(g, digits, allowed, wanted, false))
}

/// The same, but the first value of each digit belongs to the first value of the others, and so on. All have the same number of values.
pub(crate) fn find_in_rows(g: &Graph, digits: &[Digit], allowed: Id, wanted: Id) -> Found {
    find_with(&Plan::new(g, digits, allowed, wanted, true))
}

fn find_with(plan: &Plan<'_>) -> Found {
    let blocks = plan.blocks();
    let batches = blocks.div_ceil(BATCH);
    let next = AtomicU64::new(0);
    let first = AtomicU64::new(u64::MAX);
    let count = AtomicU64::new(0);
    let work = || {
        let mut run = Run::new(plan);
        let mut own = 0;
        loop {
            let batch = next.fetch_add(1, Ordering::Relaxed);
            if batch >= batches || batch * BATCH >= first.load(Ordering::Relaxed) / LANES as u64 {
                break;
            }
            for block in batch * BATCH..((batch + 1) * BATCH).min(blocks) {
                run.block(block);
                let (allowed, wanted) = run.results();
                let mut hit = None;
                for (lane, (allowed, wanted)) in allowed.iter().zip(wanted).enumerate() {
                    own += u64::from(*allowed != 0);
                    if allowed & wanted != 0 && hit.is_none() {
                        hit = Some(lane);
                    }
                }
                if let Some(lane) = hit {
                    first.fetch_min(block * LANES as u64 + lane as u64, Ordering::Relaxed);
                    break;
                }
            }
        }
        count.fetch_add(own, Ordering::Relaxed);
    };
    let helpers = match std::thread::available_parallelism() {
        Ok(cores) if batches > 1 => (cores.get() as u64).min(batches) as usize,
        _ => 1,
    };
    std::thread::scope(|scope| {
        for _ in 1..helpers {
            scope.spawn(work);
        }
        work();
    });
    let at = first.into_inner();
    Found {
        first: (at != u64::MAX).then(|| plan.input(at / LANES as u64, at as usize % LANES)),
        allowed: count.into_inner(),
    }
}

/// Every input for which `wanted` holds, unless there are more than `most`.
pub(crate) fn collect(
    g: &Graph,
    digits: &[Digit],
    wanted: Id,
    most: usize,
) -> Option<Vec<Vec<Scalar>>> {
    let plan = Plan::new(g, digits, wanted, wanted, false);
    let mut run = Run::new(&plan);
    let mut all = Vec::new();
    for block in 0..plan.blocks() {
        run.block(block);
        let (_, wanted) = run.results();
        let hits: Vec<usize> = (0..wanted.len()).filter(|at| wanted[*at] != 0).collect();
        if all.len() + hits.len() > most {
            return None;
        }
        all.extend(hits.into_iter().map(|lane| plan.input(block, lane)));
    }
    Some(all)
}

impl Class {
    fn of(range: Range) -> Self {
        match range {
            Range::Real => Self::Real,
            Range::Int(least, most) => {
                if least >= i32::MIN.into() && most <= i32::MAX.into() {
                    Self::W32
                } else if least >= i64::MIN.into() && most <= i64::MAX.into() {
                    Self::W64
                } else {
                    Self::W128
                }
            }
        }
    }

    fn column(self) -> Column {
        match self {
            Self::W32 => Column::W32(vec![0; LANES]),
            Self::W64 => Column::W64(vec![0; LANES]),
            Self::W128 => Column::W128(vec![0; LANES]),
            Self::Real => Column::Real(vec![0.0; LANES]),
        }
    }
}

impl<'g> Plan<'g> {
    fn new(g: &'g Graph, digits: &'g [Digit], allowed: Id, wanted: Id, in_rows: bool) -> Self {
        let mut order: Vec<usize> = (0..digits.len()).collect();
        // The one with the most values varies fastest.
        order.sort_by_key(|i| digits[*i].values.count());
        let mut inner = Vec::new();
        let mut inner_count = 1;
        if in_rows {
            inner_count = digits.first().map_or(1, |digit| digit.values.count());
            inner.extend(order.drain(..).map(|digit| (digit, 1)));
        }
        while inner_count < FEW_LANES {
            let Some(digit) = order.pop() else { break };
            inner.push((digit, inner_count));
            inner_count *= digits[digit].values.count();
        }
        inner.reverse();
        // The first digit varies slowest.
        order.sort_unstable();
        let mut outer = Vec::new();
        let mut outer_count = 1;
        for digit in order.into_iter().rev() {
            outer.push((digit, outer_count));
            outer_count *= digits[digit].values.count();
        }

        let cone = g.cone(&[allowed, wanted]);
        let size = cone.last().map_or(0, |id| id.index() + 1);
        let mut depends = vec![(false, false); size];
        let (mut once, mut per_chunk, mut per_block) = (Vec::new(), Vec::new(), Vec::new());
        for id in &cone {
            let op = g.op(*id);
            let mut own = (false, false);
            if let Op::Input(input) = op {
                let digit = digits.iter().position(|d| d.input == input);
                let digit = digit.expect("every input that is used has values");
                let is_inner = inner.iter().any(|(d, _)| *d == digit);
                own = (is_inner, !is_inner);
            }
            op.operands(|a| {
                let other = depends[a.index()];
                own = (own.0 || other.0, own.1 || other.1);
            });
            depends[id.index()] = own;
            match own {
                (false, _) => once.push(*id),
                (true, false) => per_chunk.push(*id),
                (true, true) => per_block.push(*id),
            }
        }

        let mut plan = Self {
            g,
            digits,
            inner,
            outer,
            inner_count,
            outer_count,
            once,
            per_chunk,
            per_block,
            spread: Vec::new(),
            slots: vec![NOWHERE; size],
            classes: Vec::new(),
            allowed,
            wanted,
        };
        plan.assign(&depends);
        plan
    }

    /// Gives columns to nodes. Those of a block are used again when nothing needs them any more, so that they stay in the cache.
    fn assign(&mut self, depends: &[(bool, bool)]) {
        let is_column = |id: Id| depends[id.index()].0;
        let mut last_use = vec![0; depends.len()];
        let mut needed = vec![false; depends.len()];
        for id in self.per_chunk.iter().chain(&self.per_block) {
            self.g.op(*id).operands(|a| {
                needed[a.index()] = true;
                last_use[a.index()] = id.index();
            });
        }
        for root in [self.allowed, self.wanted] {
            needed[root.index()] = true;
            last_use[root.index()] = usize::MAX;
        }
        self.spread = self.once.clone();
        self.spread.retain(|id| needed[id.index()]);
        for id in self.spread.iter().chain(&self.per_chunk) {
            self.slots[id.index()] = self.classes.len();
            self.classes.push(Class::of(self.g.range(*id)));
        }
        let kept = self.classes.len();
        let mut free: Vec<usize> = Vec::new();
        for id in &self.per_block {
            let class = Class::of(self.g.range(*id));
            let slot = match free.iter().rposition(|slot| self.classes[*slot] == class) {
                Some(at) => free.swap_remove(at),
                None => {
                    self.classes.push(class);
                    self.classes.len() - 1
                }
            };
            self.slots[id.index()] = slot;
            let slots = &self.slots;
            self.g.op(*id).operands(|a| {
                let slot = slots[a.index()];
                let is_last = last_use[a.index()] == id.index();
                if is_column(a) && is_last && slot >= kept && !free.contains(&slot) {
                    free.push(slot);
                }
            });
        }
    }

    fn chunks(&self) -> u64 {
        self.inner_count.div_ceil(LANES as u64)
    }

    fn blocks(&self) -> u64 {
        self.chunks() * self.outer_count
    }

    /// The part of the inner combinations that a chunk covers.
    fn lanes(&self, chunk: u64) -> Lanes<u64> {
        let start = chunk * LANES as u64;
        start..(start + LANES as u64).min(self.inner_count)
    }

    fn input(&self, block: u64, lane: usize) -> Vec<Scalar> {
        let (chunk, outer) = (block / self.outer_count, block % self.outer_count);
        let mut all = vec![Scalar::Int(0); self.digits.len()];
        for (at, digits) in [
            (chunk * LANES as u64 + lane as u64, &self.inner),
            (outer, &self.outer),
        ] {
            for (digit, stride) in digits {
                let values = &self.digits[*digit].values;
                all[*digit] = values.get(at / stride % values.count());
            }
        }
        all
    }
}

/// The columns of one thread.
struct Run<'p> {
    plan: &'p Plan<'p>,
    columns: Vec<Column>,
    scalars: Vec<Scalar>,
    chunk: Option<u64>,
    outer: Option<u64>,
    lanes: usize,
    scratch: Scratch,
}

/// Space for operands and results of another class.
#[derive(Default)]
struct Scratch {
    w32: [Vec<i32>; 3],
    w64: [Vec<i64>; 3],
    w128: [Vec<i128>; 3],
}

impl<'p> Run<'p> {
    fn new(plan: &'p Plan<'p>) -> Self {
        Self {
            plan,
            columns: plan.classes.iter().map(|class| class.column()).collect(),
            scalars: vec![Scalar::Int(0); plan.slots.len()],
            chunk: None,
            outer: None,
            lanes: 0,
            scratch: Scratch::default(),
        }
    }

    fn block(&mut self, block: u64) {
        let plan = self.plan;
        let (chunk, outer) = (block / plan.outer_count, block % plan.outer_count);
        let is_new = self.chunk != Some(chunk);
        if is_new {
            self.chunk = Some(chunk);
            let lanes = plan.lanes(chunk);
            self.lanes = (lanes.end - lanes.start) as usize;
        }
        if self.outer != Some(outer) {
            self.outer = Some(outer);
            for id in &plan.once {
                let value = plan.g.op(*id).apply(
                    |input| {
                        let (digit, stride) = plan
                            .outer
                            .iter()
                            .find(|(digit, _)| plan.digits[*digit].input == input)
                            .expect("an outer input");
                        let values = &plan.digits[*digit].values;
                        values.get(outer / stride % values.count())
                    },
                    |a| self.scalars[a.index()],
                    |table, at| plan.g.item_of(table, at),
                );
                self.scalars[id.index()] = value;
            }
            for id in &plan.spread {
                let value = self.scalars[id.index()];
                self.columns[plan.slots[id.index()]].spread(value);
            }
        }
        if is_new {
            for id in &plan.per_chunk {
                self.node(*id);
            }
        }
        for id in &plan.per_block {
            self.node(*id);
        }
    }

    /// The conditions for each lane.
    fn results(&self) -> (&[i32], &[i32]) {
        let column = |id: Id| match &self.columns[self.plan.slots[id.index()]] {
            Column::W32(lanes) => &lanes[..self.lanes],
            _ => unreachable!("conditions are small"),
        };
        (column(self.plan.allowed), column(self.plan.wanted))
    }

    fn node(&mut self, id: Id) {
        let plan = self.plan;
        let slot = plan.slots[id.index()];
        let mut out = std::mem::replace(&mut self.columns[slot], Column::W32(Vec::new()));
        if let Op::Input(input) = plan.g.op(id) {
            let mut inner = plan.inner.iter();
            let (digit, stride) = inner
                .find(|(digit, _)| plan.digits[*digit].input == input)
                .expect("an inner input");
            let lanes = plan.lanes(self.chunk.unwrap_or(0));
            let values = &plan.digits[*digit].values;
            values.fill(lanes, *stride, &mut |lane, value| out.set(lane, value));
        } else {
            let mut eval = Eval {
                plan,
                columns: &self.columns,
                scratch: &mut self.scratch,
                lanes: self.lanes,
            };
            eval.run(id, &mut out);
        }
        self.columns[slot] = out;
    }
}

impl Column {
    fn spread(&mut self, value: Scalar) {
        match self {
            Self::W32(lanes) => lanes.fill(value.int() as i32),
            Self::W64(lanes) => lanes.fill(value.int() as i64),
            Self::W128(lanes) => lanes.fill(value.int()),
            Self::Real(lanes) => lanes.fill(value.real()),
        }
    }

    fn set(&mut self, lane: usize, value: Scalar) {
        match self {
            Self::W32(lanes) => lanes[lane] = value.int() as i32,
            Self::W64(lanes) => lanes[lane] = value.int() as i64,
            Self::W128(lanes) => lanes[lane] = value.int(),
            Self::Real(lanes) => lanes[lane] = value.real(),
        }
    }

    fn get(&self, lane: usize) -> Scalar {
        match self {
            Self::W32(lanes) => Scalar::Int(lanes[lane].into()),
            Self::W64(lanes) => Scalar::Int(lanes[lane].into()),
            Self::W128(lanes) => Scalar::Int(lanes[lane]),
            Self::Real(lanes) => Scalar::Real(lanes[lane]),
        }
    }

    fn class(&self) -> Class {
        match self {
            Self::W32(_) => Class::W32,
            Self::W64(_) => Class::W64,
            Self::W128(_) => Class::W128,
            Self::Real(_) => Class::Real,
        }
    }

    fn reals(&self) -> &[f64] {
        match self {
            Self::Real(lanes) => lanes,
            _ => unreachable!("not a float"),
        }
    }

    fn reals_mut(&mut self) -> &mut [f64] {
        match self {
            Self::Real(lanes) => lanes,
            _ => unreachable!("not a float"),
        }
    }

    fn truths_mut(&mut self) -> &mut [i32] {
        match self {
            Self::W32(lanes) => lanes,
            _ => unreachable!("not a condition"),
        }
    }
}

/// Integers of one size. Their operations keep the low bits, which are all bits where the range of a node says so.
trait Word: Copy + Default + Ord {
    fn view(column: &Column) -> Option<&[Self]>;
    fn view_mut(column: &mut Column) -> Option<&mut [Self]>;
    fn scratch(scratch: &mut Scratch) -> &mut [Vec<Self>; 3];
    fn from_wide(value: i128) -> Self;
    fn from_small(value: i32) -> Self;
    fn from_medium(value: i64) -> Self;
    fn wide(self) -> i128;
    fn small(self) -> i32;
    fn medium(self) -> i64;
    fn add(self, other: Self) -> Self;
    fn sub(self, other: Self) -> Self;
    fn mul(self, other: Self) -> Self;
    fn div(self, other: Self) -> Self;
    fn rem(self, other: Self) -> Self;
    fn and(self, other: Self) -> Self;
    fn or(self, other: Self) -> Self;
    fn xor(self, other: Self) -> Self;
    /// By at most 63, and less than the size.
    fn shl(self, by: u32) -> Self;
    /// By at most 63.
    fn shr(self, by: u32) -> Self;
    fn wrap(self, bits: Bits) -> Self;
    fn real(self) -> f64;
    fn single(self) -> f64;
}

macro_rules! word {
    ($ty:ident, $unsigned:ident, $variant:ident, $scratch:ident) => {
        #[allow(trivial_numeric_casts, clippy::unnecessary_cast)]
        impl Word for $ty {
            fn view(column: &Column) -> Option<&[Self]> {
                match column {
                    Column::$variant(lanes) => Some(lanes),
                    _ => None,
                }
            }
            fn view_mut(column: &mut Column) -> Option<&mut [Self]> {
                match column {
                    Column::$variant(lanes) => Some(lanes),
                    _ => None,
                }
            }
            fn scratch(scratch: &mut Scratch) -> &mut [Vec<Self>; 3] {
                &mut scratch.$scratch
            }
            fn from_wide(value: i128) -> Self {
                value as Self
            }
            fn from_small(value: i32) -> Self {
                value as Self
            }
            fn from_medium(value: i64) -> Self {
                value as Self
            }
            fn wide(self) -> i128 {
                self as i128
            }
            fn small(self) -> i32 {
                self as i32
            }
            fn medium(self) -> i64 {
                self as i64
            }
            fn add(self, other: Self) -> Self {
                self.wrapping_add(other)
            }
            fn sub(self, other: Self) -> Self {
                self.wrapping_sub(other)
            }
            fn mul(self, other: Self) -> Self {
                self.wrapping_mul(other)
            }
            fn div(self, other: Self) -> Self {
                if other == 0 {
                    0
                } else {
                    self.wrapping_div(other)
                }
            }
            fn rem(self, other: Self) -> Self {
                if other == 0 {
                    0
                } else {
                    self.wrapping_rem(other)
                }
            }
            fn and(self, other: Self) -> Self {
                self & other
            }
            fn or(self, other: Self) -> Self {
                self | other
            }
            fn xor(self, other: Self) -> Self {
                self ^ other
            }
            fn shl(self, by: u32) -> Self {
                self.wrapping_shl(by)
            }
            fn shr(self, by: u32) -> Self {
                self >> by.min($ty::BITS - 1)
            }
            fn wrap(self, bits: Bits) -> Self {
                let unused = $ty::BITS.saturating_sub(bits.count.into());
                if bits.is_signed {
                    self << unused >> unused
                } else {
                    ((self as $unsigned) << unused >> unused) as Self
                }
            }
            fn real(self) -> f64 {
                self as f64
            }
            fn single(self) -> f64 {
                f64::from(self as f32)
            }
        }
    };
}

word!(i32, u32, W32, w32);
word!(i64, u64, W64, w64);
word!(i128, u128, W128, w128);

/// Computes one column.
struct Eval<'r> {
    plan: &'r Plan<'r>,
    columns: &'r [Column],
    scratch: &'r mut Scratch,
    lanes: usize,
}

/// Runs code with `K` as the type of a class of integers.
macro_rules! with_word {
    ($class:expr, $K:ident => $code:expr) => {
        match $class {
            Class::W32 => {
                type $K = i32;
                $code
            }
            Class::W64 => {
                type $K = i64;
                $code
            }
            Class::W128 | Class::Real => {
                type $K = i128;
                $code
            }
        }
    };
}

impl<'r> Eval<'r> {
    fn column(&self, id: Id) -> &'r Column {
        &self.columns[self.plan.slots[id.index()]]
    }

    fn run(&mut self, id: Id, out: &mut Column) {
        let g = self.plan.g;
        let op = g.op(id);
        match op {
            Op::Add(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::add))
            }
            Op::Sub(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::sub))
            }
            Op::Mul(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::mul))
            }
            Op::Div(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::div))
            }
            Op::Rem(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::rem))
            }
            Op::BitAnd(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::and))
            }
            Op::BitOr(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::or))
            }
            Op::BitXor(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::xor))
            }
            Op::Min(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::min))
            }
            Op::Max(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.pairs::<K>(a, b, out, K::max))
            }
            Op::Shl(a, by, bits) => {
                // Only the low bits matter, so the result says which size is enough, as long as the shift stays below it.
                let class = match self.widest(&[a], out) {
                    Class::W32 if g.bounds(by).1 > 31 || g.bounds(by).0 < 0 => Class::W64,
                    class => class,
                };
                with_word!(class, K => self.pairs::<K>(a, by, out, |a, by| {
                    a.shl(amount(by.wide())).wrap(bits)
                }));
            }
            Op::Shr(a, by) => {
                let class = self.widest(&[a, by], out);
                with_word!(class, K => self.pairs::<K>(a, by, out, |a, by| a.shr(amount(by.wide()))));
            }
            Op::Wrap(a, bits) => {
                with_word!(self.widest(&[a], out), K => self.pairs::<K>(a, a, out, |a, _| a.wrap(bits)));
            }
            Op::Eq(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.tests::<K>(a, b, out, |a, b| a == b));
            }
            Op::Lt(a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.tests::<K>(a, b, out, |a, b| a < b));
            }
            Op::If(when, a, b) if g.is_real(id) => {
                let when = self.truths(when);
                let (a, b) = (self.column(a).reals(), self.column(b).reals());
                let lanes = out.reals_mut().iter_mut().zip(when).zip(a.iter().zip(b));
                for ((out, when), (a, b)) in lanes.take(self.lanes) {
                    *out = if *when != 0 { *a } else { *b };
                }
            }
            Op::If(when, a, b) => {
                with_word!(self.widest(&[a, b], out), K => self.choices::<K>(when, a, b, out));
            }
            Op::Arith(op, a, b) => match op {
                RealOp::Add => self.reals(a, b, out, |a, b| a + b),
                RealOp::Sub => self.reals(a, b, out, |a, b| a - b),
                RealOp::Mul => self.reals(a, b, out, |a, b| a * b),
                RealOp::Div => self.reals(a, b, out, |a, b| a / b),
                RealOp::Rem => self.reals(a, b, out, |a, b| a % b),
            },
            Op::Neg(a) => self.reals(a, a, out, |a, _| -a),
            Op::Sqrt(a) => self.reals(a, a, out, |a, _| a.sqrt()),
            Op::Floored(a) => self.reals(a, a, out, |a, _| a.floor()),
            Op::Single(a) => self.reals(a, a, out, |a, _| f64::from(a as f32)),
            Op::ToReal(a) => self.to_reals(a, out, i32::real, i64::real, i128::real),
            Op::ToSingle(a) => self.to_reals(a, out, i32::single, i64::single, i128::single),
            Op::RealEq(a, b) => self.real_tests(a, b, out, |a, b| a == b),
            Op::RealLt(a, b) => self.real_tests(a, b, out, |a, b| a < b),
            Op::RealLe(a, b) => self.real_tests(a, b, out, |a, b| a <= b),
            Op::Same(a, b) => self.real_tests(a, b, out, same),
            Op::Input(_) | Op::Int(_) | Op::Real(_) => unreachable!("these aren't computed"),
            Op::Item(..) | Op::MulLow(..) | Op::MulOver(..) | Op::Call(..) => {
                for lane in 0..self.lanes {
                    let value = op.apply(
                        |_| unreachable!("inputs aren't computed"),
                        |a| self.column(a).get(lane),
                        |table, at| g.item_of(table, at),
                    );
                    out.set(lane, value);
                }
            }
        }
    }

    /// The smallest numbers that hold all of these.
    fn widest(&self, operands: &[Id], out: &Column) -> Class {
        let classes = operands.iter().map(|id| self.column(*id).class());
        classes.fold(out.class(), Class::max)
    }

    fn truths(&self, id: Id) -> &'r [i32] {
        match self.column(id) {
            Column::W32(lanes) => lanes,
            _ => unreachable!("not a condition"),
        }
    }

    fn pairs<K: Word>(&mut self, a: Id, b: Id, out: &mut Column, f: impl Fn(K, K) -> K) {
        let (a, b) = (self.column(a), self.column(b));
        let [space_a, space_b, space_out] = K::scratch(self.scratch);
        let (a, b) = (load(a, space_a), load(b, space_b));
        let lanes = a.iter().zip(b).take(self.lanes);
        if let Some(out) = K::view_mut(out) {
            for (out, (a, b)) in out.iter_mut().zip(lanes) {
                *out = f(*a, *b);
            }
            return;
        }
        space_out.resize(LANES, K::default());
        for (out, (a, b)) in space_out.iter_mut().zip(lanes) {
            *out = f(*a, *b);
        }
        store(space_out, out, self.lanes);
    }

    fn tests<K: Word>(&mut self, a: Id, b: Id, out: &mut Column, f: impl Fn(K, K) -> bool) {
        let (a, b) = (self.column(a), self.column(b));
        let [space_a, space_b, _] = K::scratch(self.scratch);
        let (a, b) = (load(a, space_a), load(b, space_b));
        let lanes = a.iter().zip(b).take(self.lanes);
        for (out, (a, b)) in out.truths_mut().iter_mut().zip(lanes) {
            *out = f(*a, *b).into();
        }
    }

    fn choices<K: Word>(&mut self, when: Id, a: Id, b: Id, out: &mut Column) {
        let when = self.truths(when);
        let (a, b) = (self.column(a), self.column(b));
        let [space_a, space_b, space_out] = K::scratch(self.scratch);
        let (a, b) = (load(a, space_a), load(b, space_b));
        let lanes = when.iter().zip(a.iter().zip(b)).take(self.lanes);
        let choose = |(when, (a, b)): (&i32, (&K, &K))| if *when != 0 { *a } else { *b };
        if let Some(out) = K::view_mut(out) {
            for (out, lane) in out.iter_mut().zip(lanes) {
                *out = choose(lane);
            }
            return;
        }
        space_out.resize(LANES, K::default());
        for (out, lane) in space_out.iter_mut().zip(lanes) {
            *out = choose(lane);
        }
        store(space_out, out, self.lanes);
    }

    fn reals(&self, a: Id, b: Id, out: &mut Column, f: impl Fn(f64, f64) -> f64) {
        let (a, b) = (self.column(a).reals(), self.column(b).reals());
        let lanes = a.iter().zip(b).take(self.lanes);
        for (out, (a, b)) in out.reals_mut().iter_mut().zip(lanes) {
            *out = f(*a, *b);
        }
    }

    fn real_tests(&self, a: Id, b: Id, out: &mut Column, f: impl Fn(f64, f64) -> bool) {
        let (a, b) = (self.column(a).reals(), self.column(b).reals());
        let lanes = a.iter().zip(b).take(self.lanes);
        for (out, (a, b)) in out.truths_mut().iter_mut().zip(lanes) {
            *out = f(*a, *b).into();
        }
    }

    fn to_reals(
        &self,
        a: Id,
        out: &mut Column,
        small: impl Fn(i32) -> f64,
        medium: impl Fn(i64) -> f64,
        wide: impl Fn(i128) -> f64,
    ) {
        let out = out.reals_mut().iter_mut().take(self.lanes);
        match self.column(a) {
            Column::W32(a) => out.zip(a).for_each(|(out, a)| *out = small(*a)),
            Column::W64(a) => out.zip(a).for_each(|(out, a)| *out = medium(*a)),
            Column::W128(a) => out.zip(a).for_each(|(out, a)| *out = wide(*a)),
            Column::Real(_) => unreachable!("not an integer"),
        }
    }
}

/// A column as numbers of another size.
fn load<'c, K: Word>(column: &'c Column, space: &'c mut Vec<K>) -> &'c [K] {
    if let Some(lanes) = K::view(column) {
        return lanes;
    }
    space.clear();
    match column {
        Column::W32(lanes) => space.extend(lanes.iter().map(|v| K::from_small(*v))),
        Column::W64(lanes) => space.extend(lanes.iter().map(|v| K::from_medium(*v))),
        Column::W128(lanes) => space.extend(lanes.iter().map(|v| K::from_wide(*v))),
        Column::Real(_) => unreachable!("not an integer"),
    }
    space
}

fn store<K: Word>(from: &[K], out: &mut Column, lanes: usize) {
    let from = from.iter().take(lanes);
    match out {
        Column::W32(out) => out.iter_mut().zip(from).for_each(|(o, v)| *o = v.small()),
        Column::W64(out) => out.iter_mut().zip(from).for_each(|(o, v)| *o = v.medium()),
        Column::W128(out) => out.iter_mut().zip(from).for_each(|(o, v)| *o = v.wide()),
        Column::Real(_) => unreachable!("not an integer"),
    }
}
