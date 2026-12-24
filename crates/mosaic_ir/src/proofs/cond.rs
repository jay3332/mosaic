//! Conditions and patterns: what is known when they hold, and when they don't.

use super::eval::{Outcome, Walker, Ways};
use super::facts::{Delta, Lin, Mark};
use super::value::{Cases, Loose, Shape, Val};
use super::whole::Slot;
use crate::{
    Arm, BinaryOp, Const, Expr, ExprKind, Pattern, PatternVar, TyId, UnaryOp,
};

/// How the state differs when something holds and when it doesn't. `None` when that can't be.
pub(super) type Both = (Option<Delta>, Option<Delta>);

/// The same for a pattern, with what is known about the value then.
type Tested = (Option<Outcome>, Option<Outcome>);

impl<'p> Walker<'p> {
    /// Evaluates a condition. What happens in any case has changed the state already.
    pub fn cond(&mut self, e: &'p Expr) -> Both {
        if !self.state.is_reached {
            self.skip(e);
            return (None, None);
        }
        self.see(e);
        let both = self.cond_of(e);
        if self.is_recording && (both.0.is_some() || both.1.is_some()) {
            self.record.choice(e, both.1.is_some(), both.0.is_some());
        }
        both
    }

    fn cond_of(&mut self, e: &'p Expr) -> Both {
        match &e.kind {
            ExprKind::Unary(UnaryOp::Not, a) => {
                let (yes, no) = self.cond(a);
                (no, yes)
            }
            ExprKind::And(a, b) => {
                let (yes, no) = self.cond(a);
                self.second(yes, no, b)
            }
            ExprKind::Or(a, b) => {
                let (yes, no) = self.cond(a);
                let (yes, no) = self.second_swapped(no, yes, b);
                (yes, no)
            }
            ExprKind::Binary(op, a, b) => self.comparison(*op, a, b),
            ExprKind::Is(value, pattern) => {
                let ways = self.ways(value);
                self.note_ways(value, &ways);
                let mark = self.state.mark();
                let (mut yes, mut no) = (Vec::new(), Vec::new());
                for (delta, known) in ways.list {
                    self.state.apply(&delta);
                    let (holds, fails) = self.test(&known, value.ty, pattern);
                    for (found, out) in [(holds, &mut yes), (fails, &mut no)] {
                        let Some((delta, known)) = found else {
                            continue;
                        };
                        let inner = self.state.mark();
                        self.state.apply(&delta);
                        self.narrow(value, &known);
                        out.push((self.state.since(mark), Val::Any));
                        self.state.undo(inner);
                    }
                    self.state.undo(mark);
                }
                (self.any_of(yes, ways.parted), self.any_of(no, ways.parted))
            }
            ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Block(..)
            | ExprKind::Call(..)
            | ExprKind::CallMut(..) => {
                let ways = self.ways(e);
                let (mut yes, mut no) = (Vec::new(), Vec::new());
                for (delta, value) in ways.list {
                    if value != Val::Truth(false) {
                        yes.push((delta.clone(), Val::Any));
                    }
                    if value != Val::Truth(true) {
                        no.push((delta, Val::Any));
                    }
                }
                (self.any_of(yes, ways.parted), self.any_of(no, ways.parted))
            }
            _ => match self.eval(e) {
                _ if !self.state.is_reached => (None, None),
                Val::Truth(true) => (Some(Delta::default()), None),
                Val::Truth(false) => (None, Some(Delta::default())),
                _ => self.split(
                    |w| w.narrow(e, &Val::Truth(true)),
                    |w| w.narrow(e, &Val::Truth(false)),
                ),
            },
        }
    }

    /// `a && b`, after `a`.
    fn second(&mut self, yes: Option<Delta>, no: Option<Delta>, b: &'p Expr) -> Both {
        let Some(yes) = yes else {
            self.skip(b);
            return (None, no);
        };
        let mark = self.state.mark();
        self.state.apply(&yes);
        let (yes_b, no_b) = self.cond(b);
        let yes = yes_b.map(|delta| self.since_with(mark, &delta));
        let no_b = no_b.map(|delta| self.since_with(mark, &delta));
        self.state.undo(mark);
        self.state.is_reached = true;
        let ways = [no, no_b].into_iter().flatten().map(|d| (d, Val::Any));
        let no = self.any_of(ways.collect(), mark.symbols);
        self.state.is_reached = yes.is_some() || no.is_some();
        (yes, no)
    }

    /// `a || b`, after `a`: the same with the opposites.
    fn second_swapped(&mut self, no: Option<Delta>, yes: Option<Delta>, b: &'p Expr) -> Both {
        let Some(no) = no else {
            self.skip(b);
            return (yes, None);
        };
        let mark = self.state.mark();
        self.state.apply(&no);
        let (yes_b, no_b) = self.cond(b);
        let yes_b = yes_b.map(|delta| self.since_with(mark, &delta));
        let no = no_b.map(|delta| self.since_with(mark, &delta));
        self.state.undo(mark);
        self.state.is_reached = true;
        let ways = [yes, yes_b].into_iter().flatten().map(|d| (d, Val::Any));
        let yes = self.any_of(ways.collect(), mark.symbols);
        self.state.is_reached = yes.is_some() || no.is_some();
        (yes, no)
    }

    /// Everything that is different since `mark`, and with `more` on top.
    fn since_with(&mut self, mark: Mark, more: &Delta) -> Delta {
        let inner = self.state.mark();
        self.state.apply(more);
        let delta = self.state.since(mark);
        self.state.undo(inner);
        delta
    }

    fn any_of(&mut self, list: Vec<Outcome>, parted: super::facts::Sym) -> Option<Delta> {
        Some(self.combine(Ways { list, parted })?.0)
    }

    /// What two assumptions lead to.
    fn split(&mut self, yes: impl FnOnce(&mut Self), no: impl FnOnce(&mut Self)) -> Both {
        let mark = self.state.mark();
        yes(self);
        let yes = self.end_way(mark, Val::Any).map(|way| way.0);
        no(self);
        let no = self.end_way(mark, Val::Any).map(|way| way.0);
        self.state.is_reached = yes.is_some() || no.is_some();
        (yes, no)
    }

    /// The value of an expression of type `bool` that is made of conditions.
    pub fn truth(&mut self, e: &'p Expr) -> Val {
        let ways = self.truth_ways(e);
        self.settle(ways)
    }

    /// The two ways through it.
    pub fn truth_ways(&mut self, e: &'p Expr) -> Ways {
        let (yes, no) = self.cond(e);
        let yes = yes.map(|delta| (delta, Val::Truth(true)));
        let no = no.map(|delta| (delta, Val::Truth(false)));
        Ways {
            list: [yes, no].into_iter().flatten().collect(),
            parted: self.state.mark().symbols,
        }
    }

    // Comparisons

    fn comparison(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr) -> Both {
        // Which case a call gives can depend on numbers, as in `a.compare(b) == .less`.
        let is_equality = matches!(op, BinaryOp::Eq | BinaryOp::Ne);
        if is_equality
            && matches!(self.types.shape(a.ty), Shape::Optional(_) | Shape::Enum(_))
            && let Some(case) = plain_case(b)
        {
            return self.is_case(a, case, op == BinaryOp::Ne);
        }
        let (x, y) = (self.eval(a), self.eval(b));
        if !self.state.is_reached {
            return (None, None);
        }
        if let (Val::Num(x), Val::Num(y)) = (&x, &y) {
            return self.numbers(op, *x, *y);
        }
        if is_equality {
            let both = self.equality(a, &x, &y);
            return if op == BinaryOp::Eq { both } else { (both.1, both.0) };
        }
        (Some(Delta::default()), Some(Delta::default()))
    }

    fn numbers(&mut self, op: BinaryOp, x: Lin, y: Lin) -> Both {
        let (op, x, y) = match op {
            BinaryOp::Gt => (BinaryOp::Lt, y, x),
            BinaryOp::Ge => (BinaryOp::Le, y, x),
            op => (op, x, y),
        };
        match op {
            BinaryOp::Lt => self.split(
                |w| w.state.assume_le(x, y, -1),
                |w| w.state.assume_le(y, x, 0),
            ),
            BinaryOp::Le => self.split(
                |w| w.state.assume_le(x, y, 0),
                |w| w.state.assume_le(y, x, -1),
            ),
            BinaryOp::Eq => self.split(
                |w| w.state.assume_eq(x, y),
                |w| w.state.assume_ne(x, y),
            ),
            BinaryOp::Ne => self.split(
                |w| w.state.assume_ne(x, y),
                |w| w.state.assume_eq(x, y),
            ),
            _ => (Some(Delta::default()), Some(Delta::default())),
        }
    }

    fn equality(&mut self, a: &'p Expr, x: &Val, y: &Val) -> Both {
        match (x, y) {
            (Val::Truth(x), Val::Truth(y)) if x == y => (Some(Delta::default()), None),
            (Val::Truth(_), Val::Truth(_)) => (None, Some(Delta::default())),
            (Val::Any, Val::Truth(b)) => {
                let b = *b;
                self.split(
                    |w| w.narrow(a, &Val::Truth(b)),
                    |w| w.narrow(a, &Val::Truth(!b)),
                )
            }
            (Val::Items { count: x, .. }, Val::Items { count: y, .. }) => {
                let (x, y) = (*x, *y);
                self.split(
                    |w| w.state.assume_eq(x, y),
                    |w| {
                        // Only one of them can be empty.
                        for (x, y) in [(x, y), (y, x)] {
                            if w.state.hi(y) == 0 {
                                w.state.assume_within(x, 1, super::facts::INF);
                            }
                        }
                    },
                )
            }
            _ => (Some(Delta::default()), Some(Delta::default())),
        }
    }

    /// The answer to a comparison whose operands are known, without learning from it.
    pub fn compare(&self, op: BinaryOp, a: &Expr, x: &Val, y: &Val) -> Option<bool> {
        let (x, y) = match (x, y) {
            (Val::Num(x), Val::Num(y)) => (*x, *y),
            (Val::Truth(x), Val::Truth(y)) => {
                return match op {
                    BinaryOp::Eq => Some(x == y),
                    BinaryOp::Ne => Some(x != y),
                    _ => None,
                };
            }
            _ => return None,
        };
        self.types.int(a.ty)?;
        let (above, below) = (self.state.gap(x, y), self.state.gap(y, x));
        let (yes, no) = match op {
            BinaryOp::Lt => (above < 0, below <= 0),
            BinaryOp::Le => (above <= 0, below < 0),
            BinaryOp::Gt => (below < 0, above <= 0),
            BinaryOp::Ge => (below <= 0, above < 0),
            BinaryOp::Eq => (above <= 0 && below <= 0, above < 0 || below < 0),
            BinaryOp::Ne => (above < 0 || below < 0, above <= 0 && below <= 0),
            _ => return None,
        };
        (yes || no).then_some(yes)
    }

    fn is_case(&mut self, value: &'p Expr, case: usize, is_not: bool) -> Both {
        let ways = self.ways(value);
        self.note_ways(value, &ways);
        let mark = self.state.mark();
        let (mut yes, mut no) = (Vec::new(), Vec::new());
        for (delta, known) in ways.list {
            self.state.apply(&delta);
            let (holds, fails) = self.test_case(&known, value.ty, case, &[]);
            for (found, out) in [(holds, &mut yes), (fails, &mut no)] {
                if let Some((delta, known)) = found {
                    let inner = self.state.mark();
                    self.state.apply(&delta);
                    self.narrow(value, &known);
                    out.push((self.state.since(mark), Val::Any));
                    self.state.undo(inner);
                }
            }
            self.state.undo(mark);
        }
        let both = (self.any_of(yes, ways.parted), self.any_of(no, ways.parted));
        if is_not { (both.1, both.0) } else { both }
    }

    // Patterns

    /// Tests a pattern, without changing the state.
    pub fn test(&mut self, value: &Val, ty: TyId, pattern: &'p Pattern) -> Tested {
        let nothing = Delta::default;
        match pattern {
            Pattern::Any => (Some((nothing(), value.clone())), None),
            Pattern::Bind(var) => {
                let value = match value {
                    Val::Any => self.unknown(ty),
                    value => value.clone(),
                };
                let mark = self.state.mark();
                self.bind(*var, &value);
                (Some((self.state.take(mark), value)), None)
            }
            Pattern::Const(c) => self.test_constant(value, ty, c),
            Pattern::Range(Const::Int(from), Const::Int(to), is_exclusive) => {
                let known = match value {
                    Val::Num(_) => value.clone(),
                    _ => self.unknown(ty),
                };
                let x = self.number(&known, ty);
                let to = to - i128::from(*is_exclusive);
                let (from, lo, hi) = (*from, self.state.lo(x), self.state.hi(x));
                let both = self.split(
                    |w| w.state.assume_within(x, from, to),
                    |w| {
                        if lo >= from {
                            w.state.assume_within(x, to + 1, super::facts::INF);
                        } else if hi <= to {
                            w.state.assume_within(x, -super::facts::INF, from - 1);
                        }
                    },
                );
                self.state.is_reached = true;
                with(both, &known)
            }
            Pattern::Range(..) => (
                Some((nothing(), value.clone())),
                Some((nothing(), value.clone())),
            ),
            Pattern::None => self.test_case(value, ty, 0, &[]),
            Pattern::Some(p) => self.test_case(value, ty, 1, std::slice::from_ref(p)),
            Pattern::Variant(case, ps) => self.test_case(value, ty, *case as usize, ps),
            Pattern::Tuple(ps) => {
                let types = self.types.part_types(ty);
                let parts: Vec<Val> = match value {
                    Val::Parts(parts) => parts.to_vec(),
                    _ => vec![Val::Any; types.len()],
                };
                let mark = self.state.mark();
                let parts = parts.into_iter().zip(&types);
                let parts = parts.map(|(part, ty)| match part {
                    Val::Any => self.unknown(*ty),
                    part => part,
                });
                let parts: Vec<Val> = parts.collect();
                let (yes, no) = self.test_parts(mark, &parts, &types, ps);
                let yes = yes.map(|(delta, parts)| (delta, Val::Parts(parts.into())));
                (yes, no.map(|delta| (delta, value.clone())))
            }
            Pattern::Or(ps) => {
                let mark = self.state.mark();
                let mut rest = Some((nothing(), value.clone()));
                let mut yes = Vec::new();
                for p in ps {
                    let Some((delta, value)) = rest.take() else {
                        break;
                    };
                    self.state.apply(&delta);
                    let (holds, fails) = self.test(&value, ty, p);
                    if let Some((delta, value)) = holds {
                        yes.push((self.since_with(mark, &delta), value));
                    }
                    rest = fails.map(|(delta, value)| (self.since_with(mark, &delta), value));
                    self.state.undo(mark);
                }
                let yes = Ways {
                    list: yes,
                    parted: mark.symbols,
                };
                (self.combine(yes), rest)
            }
        }
    }

    /// Gives a value to a name in a pattern.
    pub fn bind(&mut self, var: PatternVar, value: &Val) {
        match var {
            PatternVar::Local(id) => {
                let var = self.var(id);
                self.state.set(var, value.clone());
            }
            PatternVar::Cell(id) => {
                if let Some(comp) = self.comp {
                    self.write_slot(Slot::Cell(comp, id), value);
                    self.state.set(id.0, value.clone());
                }
            }
        }
    }

    fn test_constant(&mut self, value: &Val, ty: TyId, c: &Const) -> Tested {
        let both = match (value, c) {
            (Val::Num(x), Const::Int(c)) => {
                let (x, c) = (*x, self.state.fresh(*c, *c));
                self.split(
                    |w| w.state.assume_eq(x, c),
                    |w| w.state.assume_ne(x, c),
                )
            }
            (Val::Any, Const::Int(_)) if self.types.int(ty).is_some() => {
                let value = self.unknown(ty);
                return self.test_constant(&value, ty, c);
            }
            (Val::Truth(t), Const::Bool(b)) => {
                let yes = (t == b).then(Delta::default);
                (yes, (t != b).then(Delta::default))
            }
            (Val::Any, Const::Bool(b)) => {
                return (
                    Some((Delta::default(), Val::Truth(*b))),
                    Some((Delta::default(), Val::Truth(!b))),
                );
            }
            (Val::Items { count, .. }, Const::Str(s)) => {
                let (count, length) = (*count, s.as_str().chars().count() as i64);
                self.split(
                    |w| w.state.assume_eq(count, Lin::constant(length)),
                    |w| {
                        if length == 0 {
                            w.state.assume_within(count, 1, super::facts::INF);
                        }
                    },
                )
            }
            _ => (Some(Delta::default()), Some(Delta::default())),
        };
        self.state.is_reached = true;
        with(both, value)
    }

    /// Tests for one case of an optional or enum, and what is in it. No patterns are the same as ones that always match.
    pub fn test_case(
        &mut self,
        value: &Val,
        ty: TyId,
        case: usize,
        ps: &'p [Pattern],
    ) -> Tested {
        let cases = self.types.cases(value, ty);
        let Some(Some(parts)) = cases.get(case) else {
            return (None, Some((Delta::default(), value.clone())));
        };
        let types = self.types.payload_types(ty, case);
        let mark = self.state.mark();
        let shape = self.types.shape(ty);
        let known: Vec<Val> = parts
            .iter()
            .zip(&types)
            .enumerate()
            .map(|(i, (part, ty))| {
                let mut part = part.clone();
                if part == Loose::Any
                    && let Shape::Enum(id) = shape
                {
                    part = self.whole.read(Slot::Payload(id, case as u32, i as u32));
                    self.state.is_reached &= part != Loose::Never;
                }
                self.firm(&part, *ty)
            })
            .collect();
        let without = || -> Cases {
            let other = |(i, c): (usize, &Option<_>)| if i == case { None } else { c.clone() };
            cases.iter().enumerate().map(other).collect()
        };
        let has_others = cases.iter().enumerate().any(|(i, c)| i != case && c.is_some());
        if !self.state.is_reached {
            self.state.undo(mark);
            self.state.is_reached = true;
            let rest = has_others.then(|| (Delta::default(), Val::Cases(without())));
            return (None, rest);
        }
        let (yes, no) = self.test_parts(mark, &known, &types, ps);
        let yes = yes.map(|(delta, parts)| {
            let inner = self.state.mark();
            self.state.apply(&delta);
            let mut only = vec![None; cases.len()];
            only[case] = Some(parts.iter().map(|p| self.state.loosen(p)).collect());
            self.state.undo(inner);
            (delta, Val::Cases(only.into()))
        });
        let no = match no {
            Some(delta) if !has_others => Some((delta, value.clone())),
            Some(_) => Some((Delta::default(), value.clone())),
            None if has_others => Some((Delta::default(), Val::Cases(without()))),
            None => None,
        };
        (yes, no)
    }

    /// Tests several parts, which were made since `mark`, and goes back to there. The second result is for when one doesn't match.
    fn test_parts(
        &mut self,
        mark: Mark,
        parts: &[Val],
        types: &[TyId],
        ps: &'p [Pattern],
    ) -> (Option<(Delta, Vec<Val>)>, Option<Delta>) {
        let mut known = parts.to_vec();
        let mut fails: Vec<Delta> = Vec::new();
        let mut can_match = true;
        for (i, p) in ps.iter().enumerate() {
            let (yes, no) = self.test(&known[i], types[i], p);
            if let Some((delta, _)) = no {
                fails.push(self.since_with(mark, &delta));
            }
            let Some((delta, value)) = yes else {
                can_match = false;
                break;
            };
            self.state.apply(&delta);
            known[i] = value;
        }
        let delta = self.state.take(mark);
        self.state.is_reached = true;
        let fails = if fails.len() > 1 {
            Some(Delta::default())
        } else {
            fails.pop()
        };
        (can_match.then_some((delta, known)), fails)
    }

    // Matches

    pub fn match_ways(&mut self, e: &'p Expr, value: &'p Expr, arms: &'p [Arm]) -> Ways {
        let subject = self.ways(value);
        self.note_ways(value, &subject);
        let parted = subject.parted;
        let mut rests = subject.list;
        let mut out = Vec::new();
        let mark = self.state.mark();
        for arm in arms {
            let mut entries = Vec::new();
            let mut next = Vec::new();
            for (delta, known) in std::mem::take(&mut rests) {
                self.state.apply(&delta);
                let (yes, no) = self.test(&known, value.ty, &arm.pattern);
                if let Some((delta, known)) = yes {
                    let inner = self.state.mark();
                    self.state.apply(&delta);
                    self.narrow(value, &known);
                    if let Some(guard) = &arm.guard {
                        let (yes, no) = self.cond(guard);
                        entries.extend(yes.map(|d| (self.since_with(mark, &d), Val::Any)));
                        next.extend(no.map(|d| (self.since_with(mark, &d), known)));
                    } else {
                        entries.push((self.state.since(mark), Val::Any));
                    }
                    self.state.undo(inner);
                    self.state.is_reached = true;
                }
                if let Some((delta, known)) = no {
                    next.push((self.since_with(mark, &delta), known));
                }
                self.state.undo(mark);
            }
            if entries.is_empty() {
                if let Some(guard) = &arm.guard {
                    self.skip(guard);
                }
                self.skip(&arm.body);
            } else if let Some(entry) = self.any_of(entries, parted) {
                self.branch(&entry, Some(&arm.body), e.ty, &mut out);
            }
            if next.len() > super::eval::MOST_WAYS {
                let next_ways = Ways { list: next, parted };
                next = self.combine(next_ways).into_iter().collect();
            }
            rests = next;
        }
        Ways { list: out, parted }
    }
}

fn with(both: Both, value: &Val) -> Tested {
    let and_value = |delta: Option<Delta>| delta.map(|delta| (delta, value.clone()));
    (and_value(both.0), and_value(both.1))
}

/// The case of a value that is written out and has nothing in it.
fn plain_case(e: &Expr) -> Option<usize> {
    match &e.kind {
        ExprKind::None => Some(0),
        ExprKind::Variant(case, parts) if parts.is_empty() => Some(*case as usize),
        _ => None,
    }
}
