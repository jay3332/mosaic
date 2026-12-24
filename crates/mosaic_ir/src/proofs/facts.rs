//! Numbers that aren't known, and what is known about them.
//!
//! Every number that comes up while a body is looked at gets a *symbol*: one number that never changes. Variables only point to
//! symbols, so an assignment takes nothing away from what is known, and a copy knows the same. About a symbol there are bounds, and
//! differences to other symbols: `x <= y + c`.

use super::value::Val;

/// A number that isn't known.
pub(super) type Sym = u32;

/// The symbol for 0. A constant is this plus something.
pub(super) const ZERO: Sym = 0;

/// More than any number of the language, and any sum of a few of them.
pub(super) const INF: i128 = 1 << 100;

/// A symbol plus a constant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Lin {
    pub sym: Sym,
    pub plus: i64,
}

impl Lin {
    pub const fn of(sym: Sym) -> Self {
        Self { sym, plus: 0 }
    }
    pub const fn constant(value: i64) -> Self {
        Self {
            sym: ZERO,
            plus: value,
        }
    }
    pub fn plus(self, more: i128) -> Option<Self> {
        let plus = i64::try_from(i128::from(self.plus) + more).ok()?;
        Some(Self { plus, ..self })
    }
}

/// One side of a difference: the other symbol, and the constant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Edge {
    pub to: Sym,
    pub by: i64,
}

const MOST_EDGES: usize = 5;

/// A few differences.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edges {
    count: u8,
    list: [Edge; MOST_EDGES],
}

impl PartialEq for Edges {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Edges {
    pub const NONE: Self = Self {
        count: 0,
        list: [Edge { to: ZERO, by: 0 }; MOST_EDGES],
    };
    pub fn as_slice(&self) -> &[Edge] {
        &self.list[..usize::from(self.count)]
    }
    pub fn get(&self, to: Sym) -> Option<i64> {
        self.as_slice().iter().find(|e| e.to == to).map(|e| e.by)
    }
    /// Adds a difference, or makes the one that is there smaller. The oldest one goes when there are too many.
    /// False when nothing new was said.
    pub fn add(&mut self, edge: Edge) -> bool {
        let count = usize::from(self.count);
        if let Some(old) = self.list[..count].iter_mut().find(|e| e.to == edge.to) {
            if old.by <= edge.by {
                return false;
            }
            *old = edge;
            return true;
        }
        if count == MOST_EDGES {
            self.list.copy_within(1.., 0);
            self.list[MOST_EDGES - 1] = edge;
        } else {
            self.list[count] = edge;
            self.count += 1;
        }
        true
    }
    pub fn is_full(&self) -> bool {
        usize::from(self.count) == MOST_EDGES
    }
}

/// What is known about a number `x`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Bounds {
    pub lo: i128,
    pub hi: i128,
    /// A number in between that it isn't, which is mostly 0.
    pub not: Option<i64>,
    /// `x <= to + by`
    pub above: Edges,
    /// `to <= x + by`
    pub below: Edges,
}

impl Bounds {
    pub const fn within(lo: i128, hi: i128) -> Self {
        Self {
            lo,
            hi,
            not: None,
            above: Edges::NONE,
            below: Edges::NONE,
        }
    }
    pub const ANY: Self = Self::within(-INF, INF);

    pub fn is_closed(&self) -> bool {
        self.above.count == 0 && self.below.count == 0
    }
    /// Without what it says about symbols.
    pub fn closed(&self) -> Self {
        Self {
            not: self.not,
            ..Self::within(self.lo, self.hi)
        }
    }
    /// Whether it is never this number.
    pub fn excludes(&self, value: i64) -> bool {
        self.not == Some(value) || i128::from(value) < self.lo || i128::from(value) > self.hi
    }
    /// The number that neither of two is.
    pub fn not_either(a: &Self, b: &Self) -> Option<i64> {
        let of = |a: &Self, b: &Self| a.not.filter(|value| b.excludes(*value));
        of(a, b).or_else(|| of(b, a))
    }
    /// The same, with ends that it can have.
    fn tightened(mut self) -> Self {
        let Some(not) = self.not.map(i128::from) else {
            return self;
        };
        self.lo += i128::from(self.lo == not);
        self.hi -= i128::from(self.hi == not);
        if not < self.lo || not > self.hi {
            self.not = None;
        }
        self
    }
    /// The symbol and difference that it is equal to.
    pub fn exact(&self) -> Option<Lin> {
        if self.lo == self.hi
            && let Ok(value) = i64::try_from(self.lo)
        {
            return Some(Lin::constant(value));
        }
        let is_same = |e: &&Edge| self.below.get(e.to) == Some(-e.by);
        let e = self.above.as_slice().iter().find(is_same)?;
        Some(Lin {
            sym: e.to,
            plus: e.by,
        })
    }
}

/// How a symbol was made, for rules that need more than differences.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Origin {
    Other,
    /// `a + b`
    Sum(Lin, Lin),
    /// `a - b`
    Difference(Lin, Lin),
    /// `_ % b`
    Rest(Lin),
}

/// A moment to go back to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    facts: usize,
    vars: usize,
    /// How many symbols there were.
    pub symbols: Sym,
}

/// What changed since a [`Mark`].
#[derive(Clone, Default, Debug)]
pub(super) struct Delta {
    pub facts: Vec<(Sym, Bounds)>,
    pub vars: Vec<(u32, Val)>,
}

/// What is known at one point of a body. Changes are written down, so that it can go back.
pub(super) struct State {
    /// False after something that never goes on.
    pub is_reached: bool,
    facts: Vec<Bounds>,
    origins: Vec<Origin>,
    /// Cells of the instance, then the locals of the body, then those of functions that are looked into.
    pub vars: Vec<Val>,
    old_facts: Vec<(Sym, Bounds)>,
    old_vars: Vec<(u32, Val)>,
}

impl State {
    pub fn new() -> Self {
        Self {
            is_reached: true,
            facts: vec![Bounds::within(0, 0)],
            origins: vec![Origin::Other],
            vars: Vec::new(),
            old_facts: Vec::new(),
            old_vars: Vec::new(),
        }
    }

    /// Forgets everything, for another body.
    pub fn clear(&mut self) {
        self.is_reached = true;
        self.facts.truncate(1);
        self.origins.truncate(1);
        self.vars.clear();
        self.old_facts.clear();
        self.old_vars.clear();
        self.facts[0] = Bounds::within(0, 0);
    }

    // Going back

    pub fn mark(&self) -> Mark {
        Mark {
            facts: self.old_facts.len(),
            vars: self.old_vars.len(),
            symbols: self.facts.len() as Sym,
        }
    }

    /// Goes back to a mark, and gives what was different. Symbols made since stay.
    pub fn take(&mut self, mark: Mark) -> Delta {
        let mut delta = Delta::default();
        for (sym, old) in self.old_facts.drain(mark.facts..).rev() {
            let now = std::mem::replace(&mut self.facts[sym as usize], old);
            delta.facts.push((sym, now));
        }
        for (var, old) in self.old_vars.drain(mark.vars..).rev() {
            let now = std::mem::replace(&mut self.vars[var as usize], old);
            delta.vars.push((var, now));
        }
        // The first one of each came last in time.
        delta.facts.sort_by_key(|(sym, _)| *sym);
        delta.facts.dedup_by_key(|(sym, _)| *sym);
        delta.vars.sort_by_key(|(var, _)| *var);
        delta.vars.dedup_by_key(|(var, _)| *var);
        delta
    }

    /// Goes back to a mark.
    pub fn undo(&mut self, mark: Mark) {
        for (sym, old) in self.old_facts.drain(mark.facts..).rev() {
            self.facts[sym as usize] = old;
        }
        for (var, old) in self.old_vars.drain(mark.vars..).rev() {
            self.vars[var as usize] = old;
        }
    }

    /// What is different since a mark, without going back.
    pub fn since(&self, mark: Mark) -> Delta {
        let mut delta = Delta::default();
        let mut syms: Vec<Sym> = self.old_facts[mark.facts..].iter().map(|f| f.0).collect();
        syms.sort_unstable();
        syms.dedup();
        delta
            .facts
            .extend(syms.iter().map(|s| (*s, self.facts[*s as usize])));
        let mut vars: Vec<u32> = self.old_vars[mark.vars..].iter().map(|v| v.0).collect();
        vars.sort_unstable();
        vars.dedup();
        delta
            .vars
            .extend(vars.iter().map(|v| (*v, self.vars[*v as usize].clone())));
        delta
    }

    pub fn apply(&mut self, delta: &Delta) {
        for (sym, now) in &delta.facts {
            self.set_fact(*sym, *now);
        }
        for (var, now) in &delta.vars {
            self.set(*var, now.clone());
        }
    }

    /// Removes symbols that nothing uses any more: those made since the mark.
    pub fn forget_symbols(&mut self, mark: Mark) {
        self.facts.truncate(mark.symbols as usize);
        self.origins.truncate(mark.symbols as usize);
    }

    pub fn set(&mut self, var: u32, value: Val) {
        let old = std::mem::replace(&mut self.vars[var as usize], value);
        self.old_vars.push((var, old));
    }

    pub fn set_fact(&mut self, sym: Sym, now: Bounds) {
        let old = std::mem::replace(&mut self.facts[sym as usize], now);
        self.old_facts.push((sym, old));
    }

    pub fn fact(&self, sym: Sym) -> &Bounds {
        &self.facts[sym as usize]
    }

    pub fn origin(&self, sym: Sym) -> Origin {
        self.origins[sym as usize]
    }

    // Symbols

    /// A new number between these bounds.
    pub fn fresh(&mut self, lo: i128, hi: i128) -> Lin {
        self.fresh_from(lo, hi, Origin::Other)
    }

    pub fn fresh_from(&mut self, lo: i128, hi: i128, origin: Origin) -> Lin {
        if lo == hi
            && let Ok(value) = i64::try_from(lo)
        {
            return Lin::constant(value);
        }
        // Nothing can be such a number, so this is never reached. On other ways the symbol stands for any number.
        let (lo, hi) = if lo > hi {
            self.is_reached = false;
            (-INF, INF)
        } else {
            (lo, hi)
        };
        let sym = self.facts.len() as Sym;
        self.facts.push(Bounds::within(lo, hi));
        self.origins.push(origin);
        Lin::of(sym)
    }

    /// A number with these bounds: the one that it is equal to, or a new one.
    pub fn number(&mut self, bounds: &Bounds) -> Lin {
        if let Some(lin) = bounds.exact() {
            return lin;
        }
        let new = self.fresh(bounds.lo, bounds.hi);
        self.assume_not(new, bounds.not);
        for e in bounds.above.as_slice() {
            self.assume_le(new, Lin::of(e.to), e.by.into());
        }
        for e in bounds.below.as_slice() {
            self.assume_le(Lin::of(e.to), new, e.by.into());
        }
        new
    }

    // Questions

    pub fn hi(&self, x: Lin) -> i128 {
        fn go(facts: &[Bounds], sym: Sym, depth: u32) -> i128 {
            let fact = &facts[sym as usize];
            let mut best = fact.hi;
            if depth > 0 {
                for e in fact.above.as_slice() {
                    best = best.min(go(facts, e.to, depth - 1) + i128::from(e.by));
                }
            }
            best
        }
        go(&self.facts, x.sym, 2) + i128::from(x.plus)
    }

    pub fn lo(&self, x: Lin) -> i128 {
        fn go(facts: &[Bounds], sym: Sym, depth: u32) -> i128 {
            let fact = &facts[sym as usize];
            let mut best = fact.lo;
            if depth > 0 {
                for e in fact.below.as_slice() {
                    best = best.max(go(facts, e.to, depth - 1) - i128::from(e.by));
                }
            }
            best
        }
        go(&self.facts, x.sym, 2) + i128::from(x.plus)
    }

    /// The least `c` known with `a <= b + c`.
    pub fn gap(&self, a: Lin, b: Lin) -> i128 {
        let plus = i128::from(a.plus) - i128::from(b.plus);
        if a.sym == b.sym {
            return plus;
        }
        let by_range = self.hi(Lin::of(a.sym)) - self.lo(Lin::of(b.sym));
        let by_path = self.path(a.sym, b.sym).unwrap_or(INF);
        by_range.min(by_path) + plus
    }

    /// The shortest way from `a` up to `b`, looking at a few.
    fn path(&self, a: Sym, b: Sym) -> Option<i128> {
        let mut best = None;
        self.reach(a, true, 4, &mut |sym, by| {
            if sym == b && best.is_none_or(|best| by < best) {
                best = Some(by);
            }
            sym != b
        });
        best
    }

    /// Follows differences from a symbol to larger numbers (`up`) or smaller ones. Calls `f` with each symbol and the difference;
    /// it says whether to go on from there.
    pub fn reach(&self, from: Sym, up: bool, depth: u32, f: &mut impl FnMut(Sym, i128) -> bool) {
        const MOST: usize = 40;
        let mut found = [(ZERO, 0i128, 0u32); MOST];
        found[0] = (from, 0, 0);
        let (mut next, mut count) = (0, 1);
        while next < count {
            let (sym, by, steps) = found[next];
            next += 1;
            if steps == depth {
                continue;
            }
            let fact = &self.facts[sym as usize];
            let edges = if up { &fact.above } else { &fact.below };
            for e in edges.as_slice() {
                let by = by + i128::from(e.by);
                let is_known = found[..count].iter().any(|(s, b, _)| *s == e.to && *b <= by);
                if !is_known && f(e.to, by) && count < MOST {
                    found[count] = (e.to, by, steps + 1);
                    count += 1;
                }
            }
        }
    }

    /// The number that it is known not to be, besides those out of its bounds.
    pub fn is_not(&self, x: Lin) -> Option<i64> {
        self.facts[x.sym as usize].not?.checked_add(x.plus)
    }

    // Learning

    /// From here on, `a <= b + c`.
    pub fn assume_le(&mut self, a: Lin, b: Lin, c: i128) {
        let by = c + i128::from(b.plus) - i128::from(a.plus);
        if a.sym == b.sym {
            if by < 0 {
                self.is_reached = false;
            }
            return;
        }
        if self.gap(Lin::of(b.sym), Lin::of(a.sym)) < -by {
            self.is_reached = false;
            return;
        }
        if b.sym != ZERO {
            let least = self.lo(Lin::of(a.sym)) - by;
            let mut fact = self.facts[b.sym as usize];
            let mut is_new = false;
            if least > fact.lo {
                fact.lo = least;
                is_new = true;
            }
            if a.sym != ZERO
                && let Ok(by) = i64::try_from(by)
            {
                is_new |= fact.below.add(Edge { to: a.sym, by });
            }
            if is_new {
                let fact = fact.tightened();
                self.is_reached &= fact.lo <= fact.hi;
                self.set_fact(b.sym, fact);
            }
        }
        if a.sym != ZERO {
            let greatest = self.hi(Lin::of(b.sym)) + by;
            let mut fact = self.facts[a.sym as usize];
            let mut is_new = false;
            if greatest < fact.hi {
                fact.hi = greatest;
                is_new = true;
            }
            if b.sym != ZERO
                && let Ok(by) = i64::try_from(by)
            {
                is_new |= fact.above.add(Edge { to: b.sym, by });
            }
            if is_new {
                let fact = fact.tightened();
                self.is_reached &= fact.lo <= fact.hi;
                self.set_fact(a.sym, fact);
            }
        }
    }

    pub fn assume_within(&mut self, x: Lin, lo: i128, hi: i128) {
        if lo > -INF {
            self.assume_bound(x, lo, true);
        }
        if hi < INF {
            self.assume_bound(x, hi, false);
        }
    }

    fn assume_bound(&mut self, x: Lin, bound: i128, is_least: bool) {
        let bound = bound - i128::from(x.plus);
        if x.sym == ZERO {
            self.is_reached &= if is_least { bound <= 0 } else { bound >= 0 };
            return;
        }
        let mut fact = self.facts[x.sym as usize];
        if is_least && bound > fact.lo {
            fact.lo = bound;
        } else if !is_least && bound < fact.hi {
            fact.hi = bound;
        } else {
            return;
        }
        let fact = fact.tightened();
        let other = if is_least {
            self.hi(Lin::of(x.sym))
        } else {
            self.lo(Lin::of(x.sym))
        };
        self.is_reached &= if is_least {
            fact.lo <= other
        } else {
            other <= fact.hi
        };
        self.set_fact(x.sym, fact);
    }

    /// From here on, `x` isn't this number. Only one is remembered, and 0 goes first.
    pub fn assume_not(&mut self, x: Lin, value: Option<i64>) {
        let Some(not) = value.and_then(|value| value.checked_sub(x.plus)) else {
            return;
        };
        if x.sym == ZERO {
            self.is_reached &= not != 0;
            return;
        }
        let mut fact = self.facts[x.sym as usize];
        if fact.excludes(not) || (fact.not.is_some() && value != Some(0)) {
            return;
        }
        fact.not = Some(not);
        let fact = fact.tightened();
        self.is_reached &= fact.lo <= fact.hi;
        self.set_fact(x.sym, fact);
    }

    pub fn assume_eq(&mut self, a: Lin, b: Lin) {
        self.assume_le(a, b, 0);
        self.assume_le(b, a, 0);
    }

    pub fn assume_ne(&mut self, a: Lin, b: Lin) {
        if a.sym == b.sym {
            self.is_reached &= a.plus != b.plus;
            return;
        }
        for (x, other) in [(a, b), (b, a)] {
            if other.sym == ZERO {
                self.assume_not(x, Some(other.plus));
            }
        }
        // At the end of what is possible, being different means being further inside.
        if self.is_reached && self.gap(a, b) == 0 {
            self.assume_le(a, b, -1);
        }
        if self.is_reached && self.gap(b, a) == 0 {
            self.assume_le(b, a, -1);
        }
    }
}
