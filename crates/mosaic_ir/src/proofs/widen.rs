//! Finding out what holds in every round of a loop.
//!
//! First a guess, from the state before the loop and after its first round. Whatever isn't true again after a round that starts
//! like the guess is taken back, going straight to the ends of a type, until nothing is left to take back. What comes out for the
//! round after that is true as well, and often more exact.

use std::rc::Rc;

use super::facts::{Bounds, Edge, INF, Lin, State, Sym};
use super::join::{Head, Joined, NEW};
use super::value::{Cases, Loose, Val};

/// After this many rounds, nothing in between is tried any more.
const PATIENCE: u32 = 5;

pub(super) fn jump_down(x: i128, round: u32) -> i128 {
    const STOPS: [i128; 3] = [0, i32::MIN as i128, i64::MIN as i128];
    let stop = STOPS.into_iter().find(|s| *s <= x && round <= PATIENCE);
    stop.unwrap_or(-INF)
}

pub(super) fn jump_up(x: i128, round: u32) -> i128 {
    const STOPS: [i128; 5] = [
        0,
        i32::MAX as i128,
        u32::MAX as i128,
        i64::MAX as i128,
        u64::MAX as i128,
    ];
    let stop = STOPS.into_iter().find(|s| *s >= x && round <= PATIENCE);
    stop.unwrap_or(INF)
}

struct Widen<'a> {
    state: &'a State,
    joined: &'a Joined,
    /// New symbols that the next guess says something about.
    is_used: Vec<bool>,
    round: u32,
    is_stable: bool,
}

impl State {
    /// Compares what holds after a round (`joined`, with the state before the loop) with what was assumed, and gives what to
    /// assume next. True when the assumption was right. Nothing is ever assumed about a symbol that no variable has any more, as
    /// the next round couldn't say whether it was right.
    pub fn widen(&self, old: Option<&Head>, joined: &Joined, round: u32) -> (Head, bool) {
        let mut widen = Widen {
            state: self,
            joined,
            is_used: vec![false; joined.phis.len()],
            round,
            is_stable: old.is_some(),
        };
        let vars = joined.vars.iter().map(|(var, new)| {
            let before = old.and_then(|old| {
                let at = old.vars.binary_search_by_key(var, |(var, _)| *var).ok()?;
                Some(&old.vars[at].1)
            });
            let value = if let Some(before) = before {
                widen.val(before, new)
            } else {
                widen.is_stable = false;
                new.clone()
            };
            widen.uses(&value);
            (*var, value)
        });
        let vars = vars.collect();
        let phis = (0..joined.phis.len()).map(|j| widen.phi(old, j)).collect();
        if widen.is_stable {
            (joined.head(), true)
        } else {
            (Head { vars, phis }, false)
        }
    }
}

impl Widen<'_> {
    /// Notes the symbols in a value.
    fn uses(&mut self, value: &Val) {
        let is_used = &mut self.is_used;
        let mut is = |sym: Sym| {
            if sym >= NEW {
                is_used[(sym - NEW) as usize] = true;
            }
        };
        let inside = |value: &Loose, is: &mut dyn FnMut(Sym)| {
            value.each_bounds(&mut |b| {
                let edges = b.above.as_slice().iter().chain(b.below.as_slice());
                edges.for_each(|e| is(e.to));
            });
        };
        match value {
            Val::Any | Val::Truth(_) => {}
            Val::Num(x) => is(x.sym),
            Val::Items { count, item } => {
                is(count.sym);
                inside(item, &mut is);
            }
            Val::Parts(parts) => parts.iter().for_each(|part| self.uses(part)),
            Val::Cases(cases) => {
                let parts = cases.iter().flatten().flat_map(|parts| &**parts);
                parts.for_each(|part| inside(part, &mut is));
            }
        }
    }

    fn phi(&mut self, old: Option<&Head>, j: usize) -> Bounds {
        let joined = self.joined;
        let m = &joined.meetings[j];
        let from = joined.phis[j].from;
        let Some((h, before)) = from.and_then(|h| Some((h, old?.phis.get(h)?))) else {
            // A variable about which nothing is said has a number all the same, which is new every time.
            if !self.is_used[j] {
                return Bounds::ANY;
            }
            self.is_stable = false;
            let (mut lo, mut hi) = m.range();
            // What takes steps goes on with that. Anything else can already be all there is.
            let grew = if m.is_step() {
                m.grew()
            } else {
                (false, false)
            };
            if grew.0 {
                lo = jump_down(lo, self.round);
            }
            if grew.1 {
                hi = jump_up(hi, self.round);
            }
            return m.bounds_with((lo, hi), |s| !s.grew() && self.is_used(s.to));
        };
        // One that was thought to be the same as another.
        if joined.phis.iter().filter(|p| p.from == Some(h)).count() > 1 {
            self.is_stable = false;
        }
        let find = |to: Sym, is_above: bool| {
            let is_same = |s: &&super::join::Shared| (s.to, s.is_above) == (to, is_above);
            m.shared.iter().find(is_same)?.both()
        };
        let new = Bounds {
            not: m.not,
            ..Bounds::within(m.range().0, m.range().1)
        };
        let out = self.bounds(before, &new, Some(j), find);
        if self.is_used[j] { out } else { Bounds::ANY }
    }

    fn is_used(&self, sym: Sym) -> bool {
        sym < NEW || self.is_used[(sym - NEW) as usize]
    }

    /// What is left of `old`, when a round ends within `new` and with the differences that `find` gives.
    fn bounds(
        &mut self,
        old: &Bounds,
        new: &Bounds,
        at: Option<usize>,
        find: impl Fn(Sym, bool) -> Option<i128>,
    ) -> Bounds {
        let (lo, hi) = (new.lo, new.hi);
        let mut out = Bounds {
            not: old.not.filter(|not| new.excludes(*not)),
            ..Bounds::within(old.lo, old.hi)
        };
        self.is_stable &= out.not == old.not;
        if lo < old.lo {
            self.is_stable = false;
            out.lo = jump_down(lo, self.round);
        }
        if hi > old.hi {
            self.is_stable = false;
            out.hi = jump_up(hi, self.round);
        }
        for (is_above, edges) in [(true, &old.above), (false, &old.below)] {
            for e in edges.as_slice() {
                let names = self.names(e.to, at);
                // What it was compared with is gone.
                self.is_stable &= !names.is_empty();
                for to in names {
                    let range = self.range(to);
                    let by_range = if is_above { hi - range.0 } else { range.1 - lo };
                    let by = find(to, is_above).map_or(by_range, |by| by.min(by_range));
                    if by > e.by.into() {
                        self.is_stable = false;
                        continue;
                    }
                    // What a number inside of a value names is used by that, which isn't noted yet.
                    if at.is_some() && !self.is_used(to) {
                        continue;
                    }
                    let edges = if is_above {
                        &mut out.above
                    } else {
                        &mut out.below
                    };
                    edges.add(Edge { to, by: e.by });
                }
            }
        }
        out
    }

    /// What a symbol of the last guess is called now.
    fn names(&self, sym: Sym, at: Option<usize>) -> Vec<Sym> {
        if sym < NEW {
            return vec![sym];
        }
        let from = Some((sym - NEW) as usize);
        let phis = self.joined.phis.iter().enumerate();
        phis.filter(|(j, p)| p.from == from && Some(*j) != at)
            .map(|(j, _)| NEW + j as Sym)
            .collect()
    }

    fn range(&self, sym: Sym) -> (i128, i128) {
        if sym >= NEW {
            self.joined.meetings[(sym - NEW) as usize].range()
        } else {
            (self.state.lo(Lin::of(sym)), self.state.hi(Lin::of(sym)))
        }
    }

    fn val(&mut self, old: &Val, new: &Val) -> Val {
        match (old, new) {
            (Val::Any, _) => Val::Any,
            (Val::Num(_), Val::Num(_)) => new.clone(),
            (Val::Truth(a), Val::Truth(b)) if a == b => new.clone(),
            (Val::Items { item: before, .. }, Val::Items { count, item }) => Val::Items {
                count: *count,
                item: Rc::new(self.loose(before, item)),
            },
            (Val::Parts(a), Val::Parts(b)) if a.len() == b.len() => {
                Val::Parts(a.iter().zip(&**b).map(|(a, b)| self.val(a, b)).collect())
            }
            (Val::Cases(a), Val::Cases(b)) if a.len() == b.len() => Val::Cases(self.cases(a, b)),
            _ => {
                self.is_stable = false;
                Val::Any
            }
        }
    }

    fn cases(&mut self, old: &Cases, new: &Cases) -> Cases {
        let pairs = old.iter().zip(&**new);
        pairs
            .map(|(old, new)| match (old, new) {
                (_, None) => None,
                (None, Some(_)) => {
                    self.is_stable = false;
                    new.clone()
                }
                (Some(old), Some(new)) => {
                    let pairs = old.iter().zip(&**new);
                    Some(pairs.map(|(old, new)| self.loose(old, new)).collect())
                }
            })
            .collect()
    }

    fn loose(&mut self, old: &Loose, new: &Loose) -> Loose {
        match (old, new) {
            (Loose::Any, _) => Loose::Any,
            (Loose::Never, Loose::Never) => Loose::Never,
            (Loose::Truth(a), Loose::Truth(b)) if a == b => new.clone(),
            (Loose::Never, _) => {
                self.is_stable = false;
                new.clone()
            }
            (Loose::Num(a), Loose::Num(b)) => Loose::Num(self.inside(a, b)),
            (
                Loose::Items {
                    count: a,
                    item: before,
                },
                Loose::Items { count: b, item },
            ) => Loose::Items {
                count: self.inside(a, b),
                item: Rc::new(self.loose(before, item)),
            },
            (Loose::Parts(a), Loose::Parts(b)) if a.len() == b.len() => {
                Loose::Parts(a.iter().zip(&**b).map(|(a, b)| self.loose(a, b)).collect())
            }
            (Loose::Cases(a), Loose::Cases(b)) if a.len() == b.len() => {
                Loose::Cases(self.cases(a, b))
            }
            _ => {
                self.is_stable = false;
                Loose::Any
            }
        }
    }

    fn inside(&mut self, old: &Bounds, new: &Bounds) -> Rc<Bounds> {
        let find = |to: Sym, is_above: bool| {
            let edges = if is_above { &new.above } else { &new.below };
            edges.get(to).map(i128::from)
        };
        Rc::new(self.bounds(old, new, None, find))
    }
}

impl Joined {
    /// All of it, as what a loop starts its rounds with.
    pub fn head(&self) -> Head {
        let phis = self.meetings[..self.phis.len()].iter();
        Head {
            vars: self.vars.clone(),
            phis: phis.map(super::join::Meeting::bounds).collect(),
        }
    }
}
