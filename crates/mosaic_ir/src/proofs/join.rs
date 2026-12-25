//! Where ways through a body meet, and what stays true around a loop.
//!
//! A variable that points to different numbers on the two ways gets a new symbol. What is known about it is what holds on both:
//! bounds, and differences to symbols that were there before and to the other new ones. Variables that differ by the same
//! amount on both ways share a symbol, so that `i == out.count` stays known around a loop that adds one to each.

use std::rc::Rc;

use super::facts::{Bounds, Delta, Edge, Edges, INF, Lin, State, Sym, ZERO};
use super::value::{Cases, Loose, Val};

/// Names of new symbols until they are made: this plus their position.
pub(super) const NEW: Sym = 1 << 31;

/// New symbols whose differences to all other numbers are looked at.
const MOST_COMPARED: usize = 6;

/// Differences that are looked at for each number.
const MOST_SHARED: usize = 24;

/// A number on one of the ways.
#[derive(Clone, Debug)]
enum Side {
    At(Lin),
    /// Any number with these bounds.
    Some(Rc<Bounds>),
    /// There is none.
    Never,
}

/// A difference between a number and `to`, on each way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shared {
    pub to: Sym,
    /// `x <= to + by`, or else `to <= x + by`.
    pub is_above: bool,
    /// Found for the first way and for the second.
    by: [Option<i128>; 2],
}

impl Shared {
    pub fn both(&self) -> Option<i128> {
        Some(self.by[0]?.max(self.by[1]?))
    }
    pub fn grew(&self) -> bool {
        self.by[1] > self.by[0]
    }
}

/// What is known about a number where the ways meet.
#[derive(Clone, Debug)]
pub(super) struct Meeting {
    sides: [Side; 2],
    /// What was assumed about it the last time around.
    old: Option<Rc<Bounds>>,
    /// Least and greatest on each way.
    ranges: [(i128, i128); 2],
    /// What it isn't on either.
    pub not: Option<i64>,
    pub shared: Vec<Shared>,
}

impl Meeting {
    fn new(a: Side, b: Side, old: Option<Rc<Bounds>>) -> Self {
        Self {
            sides: [a, b],
            old,
            ranges: [(INF, -INF); 2],
            not: None,
            shared: Vec::new(),
        }
    }

    pub fn range(&self) -> (i128, i128) {
        let [a, b] = self.ranges;
        let (lo, hi) = (a.0.min(b.0), a.1.max(b.1));
        // Neither way has one.
        if lo > hi { (-INF, INF) } else { (lo, hi) }
    }

    /// Whether the second way has the number of the first one plus something that is always the same, as after `i += 1`.
    pub fn is_step(&self) -> bool {
        matches!(&self.sides, [Side::At(a), Side::At(b)] if a.sym == b.sym)
    }

    /// Whether the second way has smaller, or larger ones.
    pub fn grew(&self) -> (bool, bool) {
        let [a, b] = self.ranges;
        (b.0 < a.0, b.1 > a.1)
    }

    pub fn bounds(&self) -> Bounds {
        self.bounds_with(self.range(), |_| true)
    }

    pub fn bounds_with(&self, (lo, hi): (i128, i128), keep: impl Fn(&Shared) -> bool) -> Bounds {
        let mut bounds = Bounds {
            not: self
                .not
                .filter(|not| lo < i128::from(*not) && i128::from(*not) < hi),
            ..Bounds::within(lo, hi)
        };
        for s in self.shared.iter().filter(|s| keep(s)) {
            let Some(Ok(by)) = s.both().map(i64::try_from) else {
                continue;
            };
            let edges = if s.is_above {
                &mut bounds.above
            } else {
                &mut bounds.below
            };
            if !edges.is_full() {
                edges.add(Edge { to: s.to, by });
            }
        }
        bounds
    }
}

/// A new symbol: a variable has `x + plus` for some `plus`.
pub(super) struct Phi {
    a: Lin,
    b: Lin,
    /// Which one of the last time around it is.
    pub from: Option<usize>,
}

/// What is known where two ways meet. New symbols are called [`NEW`] and up.
pub(super) struct Joined {
    pub vars: Vec<(u32, Val)>,
    pub value: Val,
    pub phis: Vec<Phi>,
    /// About the new symbols, then about numbers inside of values.
    pub meetings: Vec<Meeting>,
    facts: Vec<(Sym, Bounds)>,
}

/// What is taken to hold whenever a loop starts a round.
#[derive(Clone, PartialEq)]
pub(super) struct Head {
    pub vars: Vec<(u32, Val)>,
    pub phis: Vec<Bounds>,
}

/// Goes through values of both ways at the same time.
struct Matcher {
    base: Sym,
    phis: Vec<Phi>,
    /// Numbers inside of values.
    inside: Vec<Meeting>,
    /// What came out for them, on the second go.
    found: Option<std::vec::IntoIter<Rc<Bounds>>>,
}

impl Matcher {
    fn number(&mut self, a: Lin, b: Lin, old: Option<&Val>) -> Lin {
        let old = match old {
            Some(Val::Num(x) | Val::Items { count: x, .. }) if x.sym >= NEW => Some(*x),
            _ => None,
        };
        // A symbol that both ways have was there before they parted.
        if a == b && old.is_none() {
            return a;
        }
        let from = old.map(|x| (x.sym - NEW) as usize);
        let step = |a: Lin, b: Lin| i128::from(a.plus) - i128::from(b.plus);
        let same = |p: &Phi| {
            (p.a.sym, p.b.sym, p.from) == (a.sym, b.sym, from) && step(p.a, p.b) == step(a, b)
        };
        if let Some(at) = self.phis.iter().position(same)
            && let Some(plus) = a.plus.checked_sub(self.phis[at].a.plus)
        {
            return Lin {
                sym: NEW + at as Sym,
                plus,
            };
        }
        // With the offset that it had, so that differences to it mean the same.
        let mut plus = old.map_or(0, |x| x.plus);
        let (a, b) = match (a.plus(-i128::from(plus)), b.plus(-i128::from(plus))) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                plus = 0;
                (a, b)
            }
        };
        self.phis.push(Phi { a, b, from });
        Lin {
            sym: NEW + (self.phis.len() - 1) as Sym,
            plus,
        }
    }

    fn inside(&mut self, a: Side, b: Side, old: Option<&Rc<Bounds>>) -> Rc<Bounds> {
        if let Some(found) = &mut self.found
            && let Some(bounds) = found.next()
        {
            return bounds;
        }
        self.inside.push(Meeting::new(a, b, old.cloned()));
        Rc::new(Bounds::ANY)
    }

    fn val(&mut self, a: &Val, b: &Val, old: Option<&Val>) -> Val {
        match (a, b) {
            (Val::Num(x), Val::Num(y)) => Val::Num(self.number(*x, *y, old)),
            (Val::Truth(x), Val::Truth(y)) if x == y => a.clone(),
            (
                Val::Items { count, item },
                Val::Items {
                    count: other,
                    item: one,
                },
            ) => Val::Items {
                count: self.number(*count, *other, old),
                item: {
                    let old = match old {
                        Some(Val::Items { item, .. }) => Some(&**item),
                        _ => None,
                    };
                    self.shared(item, one, old)
                },
            },
            (Val::Parts(x), Val::Parts(y)) if x.len() == y.len() => {
                let old = match old {
                    Some(Val::Parts(old)) if old.len() == x.len() => Some(old),
                    _ => None,
                };
                let pairs = x.iter().zip(&**y).enumerate();
                Val::Parts(
                    pairs
                        .map(|(i, (x, y))| self.val(x, y, old.map(|old| &old[i])))
                        .collect(),
                )
            }
            (Val::Cases(x), Val::Cases(y)) if x.len() == y.len() => {
                let old = match old {
                    Some(Val::Cases(old)) => Some(old),
                    _ => None,
                };
                Val::Cases(self.cases(x, y, old))
            }
            _ => Val::Any,
        }
    }

    fn shared(&mut self, a: &Rc<Loose>, b: &Rc<Loose>, old: Option<&Loose>) -> Rc<Loose> {
        if Rc::ptr_eq(a, b) {
            a.clone()
        } else {
            Rc::new(self.loose(a, b, old))
        }
    }

    fn cases(&mut self, a: &Cases, b: &Cases, old: Option<&Cases>) -> Cases {
        let never = |n: usize| -> Rc<[Loose]> { vec![Loose::Never; n].into() };
        let pairs = a.iter().zip(&**b).enumerate();
        pairs
            .map(|(i, (a, b))| {
                let (a, b) = match (a, b) {
                    (None, None) => return None,
                    (Some(a), Some(b)) => (a.clone(), b.clone()),
                    (Some(a), None) => (a.clone(), never(a.len())),
                    (None, Some(b)) => (never(b.len()), b.clone()),
                };
                let old = old.and_then(|old| old.get(i)?.as_ref());
                let pairs = a.iter().zip(&*b).enumerate();
                let parts =
                    pairs.map(|(i, (a, b))| self.loose(a, b, old.and_then(|old| old.get(i))));
                Some(parts.collect())
            })
            .collect()
    }

    fn loose(&mut self, a: &Loose, b: &Loose, old: Option<&Loose>) -> Loose {
        let is_outer = |x: &Loose| {
            let mut is_outer = true;
            x.each_bounds(&mut |b| {
                let edges = b.above.as_slice().iter().chain(b.below.as_slice());
                is_outer &= edges.into_iter().all(|e| e.to < self.base);
            });
            is_outer
        };
        if a == b && is_outer(a) {
            return a.clone();
        }
        match (a, b) {
            (Loose::Never, Loose::Never) => Loose::Never,
            (Loose::Any, _) | (_, Loose::Any) => Loose::Any,
            (Loose::Never | Loose::Num(_), Loose::Never | Loose::Num(_)) => {
                let side = |x: &Loose| match x {
                    Loose::Num(b) => Side::Some(b.clone()),
                    _ => Side::Never,
                };
                let old = match old {
                    Some(Loose::Num(old)) => Some(old),
                    _ => None,
                };
                Loose::Num(self.inside(side(a), side(b), old))
            }
            (Loose::Truth(x), Loose::Truth(y)) if x == y => a.clone(),
            (Loose::Never, Loose::Truth(_)) => b.clone(),
            (Loose::Truth(_), Loose::Never) => a.clone(),
            (Loose::Never | Loose::Items { .. }, Loose::Never | Loose::Items { .. }) => {
                let never = Rc::new(Loose::Never);
                let side = |x: &Loose| match x {
                    Loose::Items { count, item } => (Side::Some(count.clone()), item.clone()),
                    _ => (Side::Never, never.clone()),
                };
                let ((count, item), (other, one)) = (side(a), side(b));
                let old = match old {
                    Some(Loose::Items { count, item }) => Some((count, &**item)),
                    _ => None,
                };
                Loose::Items {
                    count: self.inside(count, other, old.map(|old| old.0)),
                    item: self.shared(&item, &one, old.map(|old| old.1)),
                }
            }
            (Loose::Never | Loose::Parts(_), Loose::Never | Loose::Parts(_)) => {
                let parts = |x: &Loose, n: usize| match x {
                    Loose::Parts(parts) => parts.clone(),
                    _ => vec![Loose::Never; n].into(),
                };
                let count = parts(a, 0).len().max(parts(b, 0).len());
                let (a, b) = (parts(a, count), parts(b, count));
                if a.len() != b.len() {
                    return Loose::Any;
                }
                let old = match old {
                    Some(Loose::Parts(old)) if old.len() == count => Some(old),
                    _ => None,
                };
                let pairs = a.iter().zip(&*b).enumerate();
                Loose::Parts(
                    pairs
                        .map(|(i, (a, b))| self.loose(a, b, old.map(|old| &old[i])))
                        .collect(),
                )
            }
            (Loose::Never | Loose::Cases(_), Loose::Never | Loose::Cases(_)) => {
                let cases = |x: &Loose, n: usize| match x {
                    Loose::Cases(cases) => cases.clone(),
                    _ => vec![None; n].into(),
                };
                let count = cases(a, 0).len().max(cases(b, 0).len());
                let (a, b) = (cases(a, count), cases(b, count));
                if a.len() != b.len() {
                    return Loose::Any;
                }
                let old = match old {
                    Some(Loose::Cases(old)) => Some(old),
                    _ => None,
                };
                Loose::Cases(self.cases(&a, &b, old))
            }
            _ => Loose::Any,
        }
    }
}

/// Where a number can be compared with others: which way, and how the new symbols are called there.
struct Way<'a> {
    state: &'a State,
    base: Sym,
    phis: &'a [Phi],
    is_first: bool,
}

impl Way<'_> {
    fn phi(&self, at: usize) -> Lin {
        let phi = &self.phis[at];
        if self.is_first { phi.a } else { phi.b }
    }
    fn target(&self, to: Sym) -> Lin {
        if to >= NEW {
            self.phi((to - NEW) as usize)
        } else {
            Lin::of(to)
        }
    }

    fn range(&self, x: &Side) -> (i128, i128) {
        match x {
            Side::At(x) => (self.state.lo(*x), self.state.hi(*x)),
            Side::Some(b) => {
                let mut range = (b.lo, b.hi);
                for e in b.above.as_slice() {
                    range.1 = range.1.min(self.state.hi(Lin::of(e.to)) + i128::from(e.by));
                }
                for e in b.below.as_slice() {
                    range.0 = range.0.max(self.state.lo(Lin::of(e.to)) - i128::from(e.by));
                }
                range
            }
            Side::Never => (INF, -INF),
        }
    }

    /// What a number isn't, on this way and those before.
    fn exclude(&self, m: &Meeting, way: usize) -> Option<i64> {
        let here = match &m.sides[way] {
            Side::At(x) => Bounds {
                not: self.state.is_not(*x),
                ..Bounds::within(m.ranges[way].0, m.ranges[way].1)
            },
            Side::Some(b) => **b,
            Side::Never => return m.not,
        };
        match (&m.sides[0], way) {
            (_, 0) | (Side::Never, _) => here.not,
            _ => {
                let first = Bounds {
                    not: m.not,
                    ..Bounds::within(m.ranges[0].0, m.ranges[0].1)
                };
                Bounds::not_either(&first, &here)
            }
        }
    }

    /// The least `c` with `x <= y + c`, or `y <= x + c`.
    fn gap(&self, x: &Side, y: Lin, is_above: bool) -> i128 {
        match x {
            Side::At(x) if is_above => self.state.gap(*x, y),
            Side::At(x) => self.state.gap(y, *x),
            Side::Some(b) => {
                let by_range = if is_above {
                    b.hi - self.state.lo(y)
                } else {
                    self.state.hi(y) - b.lo
                };
                let edges = if is_above { &b.above } else { &b.below };
                let by_edges = edges.as_slice().iter().map(|e| {
                    let to = Lin::of(e.to);
                    let rest = if is_above {
                        self.state.gap(to, y)
                    } else {
                        self.state.gap(y, to)
                    };
                    rest + i128::from(e.by)
                });
                by_edges.fold(by_range, i128::min)
            }
            Side::Never => -INF,
        }
    }

    /// Adds differences to symbols that both ways have.
    fn known(&self, at: Option<usize>, x: &Side, found: &mut Vec<Shared>) {
        let way = usize::from(!self.is_first);
        let mut add = |to: Sym, is_above: bool, by: i128| {
            let is_same = |s: &&mut Shared| (s.to, s.is_above) == (to, is_above);
            if to == ZERO || (to >= self.base && to < NEW) {
                return true;
            }
            if let Some(old) = found.iter_mut().find(is_same) {
                old.by[way] = Some(old.by[way].map_or(by, |old| old.min(by)));
            } else if found.len() < MOST_SHARED {
                let mut new = Shared {
                    to,
                    is_above,
                    by: [None; 2],
                };
                new.by[way] = Some(by);
                found.push(new);
            }
            true
        };
        for is_above in [true, false] {
            match x {
                Side::At(x) => {
                    let plus = i128::from(x.plus);
                    let plus = if is_above { plus } else { -plus };
                    add(x.sym, is_above, plus);
                    let mut next = |to, by| add(to, is_above, by + plus);
                    self.state.reach(x.sym, is_above, 3, &mut next);
                }
                Side::Some(b) => {
                    let edges = if is_above { &b.above } else { &b.below };
                    for e in edges.as_slice() {
                        let plus = i128::from(e.by);
                        add(e.to, is_above, plus);
                        let mut next = |to, by| add(to, is_above, by + plus);
                        self.state.reach(e.to, is_above, 3, &mut next);
                    }
                }
                Side::Never => return,
            }
        }
        for other in 0..self.phis.len().min(MOST_COMPARED) {
            if at == Some(other) {
                continue;
            }
            let to = NEW + other as Sym;
            add(to, true, self.gap(x, self.phi(other), true));
            // Between new symbols, one direction for each pair says all.
            if at.is_none() {
                add(to, false, self.gap(x, self.phi(other), false));
            }
        }
    }

    /// Looks up what only the other way has found so far.
    fn complete(&self, x: &Side, found: &mut [Shared]) {
        let way = usize::from(!self.is_first);
        for s in found.iter_mut().filter(|s| s.by[way].is_none()) {
            s.by[way] = Some(self.gap(x, self.target(s.to), s.is_above));
        }
    }
}

impl State {
    /// What is known where two ways from here meet, with a value that each gave. `base` is the number of symbols where they
    /// parted.
    pub fn join(
        &mut self,
        base: Sym,
        (a, value_a): (&Delta, &Val),
        (b, value_b): (&Delta, &Val),
        old: Option<&Head>,
    ) -> Joined {
        let mut matcher = Matcher {
            base,
            phis: Vec::new(),
            inside: Vec::new(),
            found: None,
        };
        let mut joined = Joined {
            vars: self.match_vars(&mut matcher, a, b, old),
            value: matcher.val(value_a, value_b, None),
            phis: Vec::new(),
            meetings: Vec::new(),
            facts: self.join_facts(a, b),
        };
        let phis = std::mem::take(&mut matcher.phis);
        let old_phi = |p: &Phi| Some(Rc::new(*old?.phis.get(p.from?)?));
        let mut meetings: Vec<Meeting> = phis
            .iter()
            .map(|p| Meeting::new(Side::At(p.a), Side::At(p.b), old_phi(p)))
            .collect();
        let count = phis.len();
        meetings.append(&mut matcher.inside);
        if !meetings.is_empty() {
            self.meet(base, a, b, &phis, &mut meetings);
        }
        if meetings.len() > count {
            // Once more, now with what came out for the numbers inside of values.
            let found: Vec<_> = meetings[count..]
                .iter()
                .map(|m| Rc::new(m.bounds()))
                .collect();
            matcher.found = Some(found.into_iter());
            joined.vars = self.match_vars(&mut matcher, a, b, old);
            joined.value = matcher.val(value_a, value_b, None);
        }
        joined.phis = phis;
        joined.meetings = meetings;
        joined
    }

    fn match_vars(
        &self,
        matcher: &mut Matcher,
        a: &Delta,
        b: &Delta,
        old: Option<&Head>,
    ) -> Vec<(u32, Val)> {
        let mut out = Vec::new();
        let (mut at_a, mut at_b) = (0, 0);
        loop {
            let (next_a, next_b) = (a.vars.get(at_a), b.vars.get(at_b));
            let var = match (next_a, next_b) {
                (None, None) => return out,
                (Some((var, _)), None) | (None, Some((var, _))) => *var,
                (Some((x, _)), Some((y, _))) => *x.min(y),
            };
            let here = &self.vars[var as usize];
            let now = |next: Option<&(u32, Val)>, at: &mut usize| match next {
                Some((v, value)) if *v == var => {
                    *at += 1;
                    value.clone()
                }
                _ => here.clone(),
            };
            let (x, y) = (now(next_a, &mut at_a), now(next_b, &mut at_b));
            let old = old.and_then(|old| {
                let at = old.vars.binary_search_by_key(&var, |(var, _)| *var).ok()?;
                Some(&old.vars[at].1)
            });
            let value = matcher.val(&x, &y, old);
            if old.is_some() || value != *here {
                out.push((var, value));
            }
        }
    }

    /// Facts about symbols that both ways know more about.
    fn join_facts(&self, a: &Delta, b: &Delta) -> Vec<(Sym, Bounds)> {
        let mut out = Vec::new();
        let mut others = b.facts.iter().peekable();
        for (sym, x) in &a.facts {
            while others.next_if(|(other, _)| other < sym).is_some() {}
            let Some((_, y)) = others.next_if(|(other, _)| other == sym) else {
                continue;
            };
            let here = self.fact(*sym);
            let both = |x: &Edges, y: &Edges, here: &Edges| {
                let mut edges = *here;
                for e in x.as_slice() {
                    if let Some(by) = y.get(e.to)
                        && !(edges.is_full() && edges.get(e.to).is_none())
                    {
                        let by = by.max(e.by);
                        edges.add(Edge { to: e.to, by });
                    }
                }
                edges
            };
            let fact = Bounds {
                lo: x.lo.min(y.lo),
                hi: x.hi.max(y.hi),
                not: Bounds::not_either(x, y),
                above: both(&x.above, &y.above, &here.above),
                below: both(&x.below, &y.below, &here.below),
            };
            if fact != *here {
                out.push((*sym, fact));
            }
        }
        out
    }

    /// Finds out what holds for numbers on both ways.
    fn meet(&mut self, base: Sym, a: &Delta, b: &Delta, phis: &[Phi], meetings: &mut [Meeting]) {
        // First what was assumed the last time, so that it isn't lost for lack of room.
        for (i, m) in meetings.iter_mut().enumerate() {
            let Some(old) = m.old.clone() else { continue };
            for (is_above, edges) in [(true, &old.above), (false, &old.below)] {
                for e in edges.as_slice() {
                    let new = |to| Shared {
                        to,
                        is_above,
                        by: [None; 2],
                    };
                    if e.to < NEW {
                        m.shared.push(new(e.to));
                        continue;
                    }
                    let from = Some((e.to - NEW) as usize);
                    let same = (0..phis.len()).filter(|j| phis[*j].from == from && *j != i);
                    m.shared.extend(same.map(|j| new(NEW + j as Sym)));
                }
            }
        }
        let mark = self.mark();
        let was_reached = self.is_reached;
        // On the first way, on the second, and once more on the first for what only the second one knew.
        for (way_at, delta, is_last) in [(0, a, false), (1, b, false), (0, a, true)] {
            if is_last {
                let is_done = |m: &Meeting| m.shared.iter().all(|s| s.by[0].is_some());
                if meetings.iter().all(is_done) {
                    break;
                }
            }
            self.apply(delta);
            let way = Way {
                state: self,
                base,
                phis,
                is_first: way_at == 0,
            };
            for (i, m) in meetings.iter_mut().enumerate() {
                let x = &m.sides[way_at];
                if !is_last {
                    m.ranges[way_at] = way.range(x);
                    m.not = way.exclude(m, way_at);
                    let at = (i < phis.len()).then_some(i);
                    way.known(at, x, &mut m.shared);
                }
                if is_last || way_at == 1 {
                    way.complete(x, &mut m.shared);
                }
            }
            self.undo(mark);
        }
        self.is_reached = was_reached;
        // Only what the bounds don't say already.
        let ranges: Vec<_> = meetings.iter().map(Meeting::range).collect();
        for (m, (lo, hi)) in meetings.iter_mut().zip(&ranges) {
            m.shared.retain(|s| {
                let to = if s.to >= NEW {
                    ranges[(s.to - NEW) as usize]
                } else {
                    (self.lo(Lin::of(s.to)), self.hi(Lin::of(s.to)))
                };
                let by_range = if s.is_above { hi - to.0 } else { to.1 - lo };
                s.both().is_some_and(|by| -INF < by && by < by_range)
            });
        }
    }

    /// Goes on with what was found, and gives the value.
    pub fn adopt(&mut self, joined: &Joined) -> Val {
        for (sym, fact) in &joined.facts {
            self.set_fact(*sym, *fact);
        }
        let phis: Vec<Bounds> = joined.meetings[..joined.phis.len()]
            .iter()
            .map(Meeting::bounds)
            .collect();
        let names = self.introduce(&phis);
        for (var, value) in &joined.vars {
            self.set(*var, rename(value, &names));
        }
        rename(&joined.value, &names)
    }

    /// Starts a round of a loop.
    pub fn start_round(&mut self, head: &Head) {
        let names = self.introduce(&head.phis);
        for (var, value) in &head.vars {
            self.set(*var, rename(value, &names));
        }
    }

    /// Makes new symbols, and gives what they are called now.
    fn introduce(&mut self, phis: &[Bounds]) -> Vec<Lin> {
        let names: Vec<Lin> = phis.iter().map(|b| self.fresh(b.lo, b.hi)).collect();
        for (x, bounds) in names.iter().zip(phis) {
            self.assume_not(*x, bounds.not);
            for e in bounds.above.as_slice() {
                self.assume_le(*x, name_of(e.to, &names), e.by.into());
            }
            for e in bounds.below.as_slice() {
                self.assume_le(name_of(e.to, &names), *x, e.by.into());
            }
        }
        names
    }
}

fn name_of(sym: Sym, names: &[Lin]) -> Lin {
    if sym >= NEW {
        names[(sym - NEW) as usize]
    } else {
        Lin::of(sym)
    }
}

/// Uses the names that new symbols have got.
fn rename(value: &Val, names: &[Lin]) -> Val {
    let number = |x: Lin| {
        let name = name_of(x.sym, names);
        // Offsets are those of numbers that were there, so this fits; if not, the bounds are still right for `name`.
        name.plus(x.plus.into())
    };
    match value {
        Val::Any | Val::Truth(_) => value.clone(),
        Val::Num(x) => number(*x).map_or(Val::Any, Val::Num),
        Val::Items { count, item } => match number(*count) {
            Some(count) => Val::Items {
                count,
                item: rename_shared(item, names),
            },
            None => Val::Any,
        },
        Val::Parts(parts) => Val::Parts(parts.iter().map(|p| rename(p, names)).collect()),
        Val::Cases(cases) => Val::Cases(rename_cases(cases, names)),
    }
}

fn rename_shared(value: &Rc<Loose>, names: &[Lin]) -> Rc<Loose> {
    let mut has_new = false;
    value.each_bounds(&mut |b| has_new |= mentions_new(b));
    if has_new {
        Rc::new(rename_loose(value, names))
    } else {
        value.clone()
    }
}

fn rename_cases(cases: &Cases, names: &[Lin]) -> Cases {
    let parts = |parts: &Rc<[Loose]>| parts.iter().map(|p| rename_loose(p, names)).collect();
    cases.iter().map(|c| c.as_ref().map(parts)).collect()
}

fn mentions_new(b: &Bounds) -> bool {
    let mut edges = b.above.as_slice().iter().chain(b.below.as_slice());
    edges.any(|e| e.to >= NEW)
}

fn rename_bounds(b: &Rc<Bounds>, names: &[Lin]) -> Rc<Bounds> {
    if !mentions_new(b) {
        return b.clone();
    }
    let edges = |edges: &Edges, is_above: bool| {
        let mut out = Edges::NONE;
        for e in edges.as_slice() {
            let name = name_of(e.to, names);
            // `x <= name + by`, or `name <= x + by`.
            let more = if is_above {
                name.plus
            } else {
                name.plus.wrapping_neg()
            };
            if name.sym != ZERO
                && let Some(by) = e.by.checked_add(more)
            {
                out.add(Edge { to: name.sym, by });
            }
        }
        out
    };
    Rc::new(Bounds {
        lo: b.lo,
        hi: b.hi,
        not: b.not,
        above: edges(&b.above, true),
        below: edges(&b.below, false),
    })
}

fn rename_loose(value: &Loose, names: &[Lin]) -> Loose {
    match value {
        Loose::Never | Loose::Any | Loose::Truth(_) => value.clone(),
        Loose::Num(b) => Loose::Num(rename_bounds(b, names)),
        Loose::Items { count, item } => Loose::Items {
            count: rename_bounds(count, names),
            item: rename_shared(item, names),
        },
        Loose::Parts(parts) => Loose::Parts(parts.iter().map(|p| rename_loose(p, names)).collect()),
        Loose::Cases(cases) => Loose::Cases(rename_cases(cases, names)),
    }
}
