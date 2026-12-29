//! Patterns, `match` and conditions.
//!
//! A name that a pattern binds stands for a part of what is looked at, like `t._0`, which is right as long as that can't change. So the value is
//! kept in a constant first, and shared if somebody could change it in place. Arms give the parts names of their own when they are used often.

use mosaic_base::{Idx, Span};
use mosaic_ir::{Arm, BinaryOp, Const, Expr, ExprKind, LocalId, Pattern, PatternVar, Ty, TyId};

use super::expr::{Dest, needs_statements};
use super::{Gen, Slot, Want};
use crate::js::tree::{Binary, Binding, Let, StmtKind as Js};
use crate::js::{self, Stmt, Var};

/// What patterns are tested against. All of it gives the same whenever it is evaluated.
#[derive(Clone)]
pub(super) enum Subject {
    One(js::Expr),
    /// A tuple that nobody has made: `match (a, b) { … }`.
    Parts(Vec<js::Expr>),
}

/// An arm of a `match`.
struct Branch {
    test: Option<js::Expr>,
    /// The `if` of the arm with the statements that it needs.
    guard: Option<(Vec<Stmt>, js::Expr)>,
    body: Vec<Stmt>,
    /// The value, if it doesn't have a destination.
    value: js::Expr,
}

/// What becomes of the value of an arm.
#[derive(Clone, Copy)]
enum Goal {
    Into(Dest),
    Value(Want),
}

/// Calls a function with every local that a pattern binds.
pub(super) fn bound(pattern: &Pattern, f: &mut impl FnMut(LocalId)) {
    match pattern {
        Pattern::Bind(PatternVar::Local(id)) => f(*id),
        Pattern::Some(inner) => bound(inner, f),
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
            parts.iter().for_each(|part| bound(part, f));
        }
        // Each of them binds the same.
        Pattern::Or(parts) => {
            if let Some(first) = parts.first() {
                bound(first, f);
            }
        }
        _ => {}
    }
}

/// Whether a pattern has names for parts of what it is tested against.
pub(super) fn binds(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind(_) => true,
        Pattern::Some(inner) => binds(inner),
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) | Pattern::Or(parts) => {
            parts.iter().any(binds)
        }
        _ => false,
    }
}

/// Whether a condition has names for parts of what it looks at.
pub(super) fn cond_binds(cond: &Expr) -> bool {
    match &cond.kind {
        ExprKind::Is(_, pattern) => binds(pattern),
        ExprKind::And(a, b) => cond_binds(a) || cond_binds(b),
        _ => false,
    }
}

impl<'p> Gen<'p> {
    /// The name for a value that was taken out of its map is the only one who has it.
    pub(super) fn own_taken(&mut self, pattern: &Pattern, value: &Expr) {
        if let ExprKind::CallMut(func, ..) = &value.kind
            && self.is_take(*func)
            && let Pattern::Some(inner) = pattern
            && let Pattern::Bind(PatternVar::Local(id)) = **inner
        {
            self.body.locals[id.index()].owns = true;
        }
    }

    /// The value that patterns are tested against. `is_kept` if it can change before the last name for a part of it is used.
    pub(super) fn subject(&mut self, value: &'p Expr, is_kept: bool) -> Subject {
        let want = |g: &mut Self, e: &Expr| {
            if is_kept && g.types.owns(e.ty) {
                Want::Keep
            } else {
                Want::Read
            }
        };
        if let ExprKind::Tuple(parts) = &value.kind {
            let parts: Vec<_> = parts.iter().map(|part| (part, want(self, part))).collect();
            let values = self.values(&parts);
            let values = values.into_iter().map(|value| self.stable("t", value));
            return Subject::Parts(values.collect());
        }
        let want = want(self, value);
        let found = self.value(value, want);
        Subject::One(self.stable("t", found))
    }

    /// The whole value.
    fn whole(&self, subject: &Subject) -> js::Expr {
        match subject {
            Subject::One(value) => value.clone(),
            Subject::Parts(parts) => js::Expr::Array(parts.clone()),
        }
    }

    /// Tests a pattern and gives its names their values. `None` if it always matches.
    pub(super) fn test(
        &mut self,
        pattern: &'p Pattern,
        subject: &Subject,
        ty: TyId,
    ) -> Option<js::Expr> {
        let is = |a: js::Expr, b| Some(js::Expr::binary(Binary::Eq, a, b));
        match pattern {
            Pattern::Any => None,
            Pattern::Bind(PatternVar::Local(id)) => {
                let value = self.whole(subject);
                self.body.locals[id.index()] = Slot { value, owns: false };
                None
            }
            Pattern::Bind(PatternVar::Cell(id)) => {
                let value = self.whole(subject);
                self.body.cells.bind(*id, value);
                None
            }
            Pattern::Const(c) => {
                let value = self.whole(subject);
                match c {
                    Const::Void => None,
                    Const::Bool(true) => Some(value),
                    Const::Bool(false) => Some(value.negated()),
                    c => {
                        let c = self.constant(c, ty);
                        is(value, c)
                    }
                }
            }
            Pattern::Range(low, high, is_exclusive) => {
                let value = self.whole(subject);
                let (low, high) = (self.constant(low, ty), self.constant(high, ty));
                let above = self.ordered(BinaryOp::Ge, ty, value.clone(), low);
                let op = if *is_exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                let below = self.ordered(op, ty, value, high);
                Some(js::Expr::binary(Binary::And, above, below))
            }
            Pattern::None => is(self.whole(subject), js::Expr::Undefined),
            Pattern::Some(inner) => {
                let value = self.whole(subject);
                let has = js::Expr::binary(Binary::Ne, value.clone(), js::Expr::Undefined);
                let Ty::Optional(inside) = self.types.get(ty) else {
                    unreachable!("the type of an optional");
                };
                let part = Subject::One(self.inside(value, ty));
                let more = self.test(inner, &part, *inside);
                Some(all([Some(has), more]).expect("there is a test"))
            }
            Pattern::Variant(case, parts) => {
                let value = self.whole(subject);
                let Ty::Enum(id, _) = self.types.get(ty) else {
                    unreachable!("the type of an enum");
                };
                let of = &self.program.enums[*id];
                let test = if of.cases.len() == 1 {
                    None
                } else {
                    let tag = if self.types.is_plain(*id) {
                        value.clone()
                    } else {
                        value.clone().member("_tag")
                    };
                    is(tag, js::Expr::int((*case).into()))
                };
                let mut tests = vec![test];
                for (i, (part, (_, ty))) in
                    (parts.iter().zip(&of.cases[*case as usize].payload)).enumerate()
                {
                    let value = Subject::One(value.clone().member(&format!("_{i}")));
                    tests.push(self.test(part, &value, *ty));
                }
                all(tests)
            }
            Pattern::Tuple(parts) => {
                let mut tests = Vec::new();
                for (i, part) in parts.iter().enumerate() {
                    let value = match subject {
                        Subject::One(value) => self.part(value.clone(), ty, i as u32),
                        Subject::Parts(values) => values[i].clone(),
                    };
                    let part_ty = match self.types.get(ty) {
                        Ty::Tuple(types) => types[i],
                        // Entries of a map have no type of their own.
                        Ty::Map(key, value) => [*key, *value][i],
                        ty => unreachable!("{ty:?} isn't the type of a tuple"),
                    };
                    tests.push(self.test(part, &Subject::One(value), part_ty));
                }
                all(tests)
            }
            Pattern::Or(patterns) => self.test_any(patterns, subject, ty),
        }
    }

    /// One of several patterns, which bind the same names.
    fn test_any(
        &mut self,
        patterns: &'p [Pattern],
        subject: &Subject,
        ty: TyId,
    ) -> Option<js::Expr> {
        let mut names = Vec::new();
        if let Some(first) = patterns.first() {
            bound(first, &mut |id| names.push(id));
        }
        let mut found = Vec::with_capacity(patterns.len());
        for pattern in patterns {
            let test = self.test(pattern, subject, ty);
            let is_last = test.is_none();
            let values: Vec<_> = (names.iter())
                .map(|id| self.body.locals[id.index()].value.clone())
                .collect();
            found.push((test, values));
            if is_last {
                break;
            }
        }
        // Mostly they are at the same place in each of them.
        for (i, id) in names.iter().enumerate() {
            if found.iter().all(|(_, values)| values[i] == found[0].1[i]) {
                continue;
            }
            let var = self.changing_var(self.local_name(*id));
            self.body.first.push(var);
            for (test, values) in &mut found {
                let set = js::Expr::assign(var.into(), values[i].clone());
                let set = js::Expr::Seq(vec![set, js::Expr::Bool(true)]);
                *test = all([test.take(), Some(set)]);
            }
            self.body.locals[id.index()] = Slot {
                value: var.into(),
                owns: false,
            };
        }
        let tests: Option<Vec<_>> = found.into_iter().map(|(test, _)| test).collect();
        tests?
            .into_iter()
            .reduce(|a, b| js::Expr::binary(Binary::Or, a, b))
    }

    /// Whether testing a pattern gives variables their values, so that it has to be done even when it is known to match.
    fn sets(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Or(parts) => parts.iter().any(binds),
            Pattern::Some(inner) => self.sets(inner),
            Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
                parts.iter().any(|part| self.sets(part))
            }
            _ => false,
        }
    }

    /// Gives the names of a pattern their values, where it is known to match.
    pub(super) fn bind(&mut self, pattern: &'p Pattern, subject: &Subject, ty: TyId) {
        let test = self.test(pattern, subject, ty);
        if let Some(test) = test
            && self.sets(pattern)
        {
            self.out.push(Stmt::expr(test));
        }
        self.settle_pattern(pattern);
        self.name_parts(pattern);
    }

    /// Declares constants for the parts that are used more than once, and in readable code for all.
    pub(super) fn name_parts(&mut self, pattern: &'p Pattern) {
        let mut parts = Vec::new();
        bound(pattern, &mut |id| {
            let is_part = matches!(
                self.body.locals[id.index()].value,
                js::Expr::Member(..) | js::Expr::Index(..) | js::Expr::Array(_)
            );
            let reads = self.body.reads[id.index()];
            if is_part && (reads > 1 || reads == 1 && !self.options.is_release()) {
                let var = self.script.vars.add(self.body.decls[id.index()].name);
                let value =
                    std::mem::replace(&mut self.body.locals[id.index()].value, js::Expr::from(var));
                parts.push((Binding::Var(var), Some(value)));
            }
        });
        if !parts.is_empty() {
            self.out.push(Stmt::new(Js::Let(Let::Const, parts)));
        }
    }

    fn branches(&mut self, value: &'p Expr, arms: &'p [Arm], goal: Goal) -> Vec<Branch> {
        let has_names = arms.iter().any(|arm| binds(&arm.pattern));
        let is_kept = has_names
            && self.types.owns(value.ty)
            && arms.iter().any(|arm| {
                self.may_change(value, &arm.body)
                    || (arm.guard.as_ref()).is_some_and(|guard| self.may_change(value, guard))
            });
        let subject = self.subject(value, is_kept || matches!(value.kind, ExprKind::Tuple(_)));
        let mut found = Vec::with_capacity(arms.len());
        for (i, arm) in arms.iter().enumerate() {
            let mut test = self.test(&arm.pattern, &subject, value.ty);
            self.own_taken(&arm.pattern, value);
            // One of the arms always matches.
            if i + 1 == arms.len() && arm.guard.is_none() && !self.sets(&arm.pattern) {
                test = None;
            }
            let guard =
                (arm.guard.as_ref()).map(|guard| self.apart(|g| g.value(guard, Want::Read)));
            let (body, value) = self.apart(|g| {
                if let Some(guard) = &arm.guard {
                    g.settle(guard);
                }
                g.settle_pattern(&arm.pattern);
                match goal {
                    Goal::Into(dest) => {
                        g.name_parts(&arm.pattern);
                        g.into(&arm.body, dest);
                        js::Expr::Undefined
                    }
                    Goal::Value(want) => g.value(&arm.body, want),
                }
            });
            let is_last = test.is_none() && guard.is_none();
            found.push(Branch {
                test,
                guard,
                body,
                value,
            });
            if is_last {
                break;
            }
        }
        found
    }

    /// `match` as statements.
    pub(super) fn choose(&mut self, value: &'p Expr, arms: &'p [Arm], dest: Dest) {
        let branches = self.branches(value, arms, Goal::Into(dest));
        self.decide(branches);
    }

    fn decide(&mut self, branches: Vec<Branch>) {
        let mut rest: Vec<Stmt> = Vec::new();
        for branch in branches.into_iter().rev() {
            let Branch {
                test, guard, body, ..
            } = branch;
            rest = match guard {
                Some((stmts, guard)) if !stmts.is_empty() => {
                    // What the guard has declared is known in the body too, so that is inside.
                    let out = self.var("out");
                    let mut inner = stmts;
                    let mut body = body;
                    if !leaves(&body) {
                        body.push(Stmt::new(Js::Break(Some(out))));
                    }
                    inner.push(Stmt::new(Js::If(guard, body, Vec::new())));
                    let first = match test {
                        Some(test) => vec![Stmt::new(Js::If(test, inner, Vec::new()))],
                        None => inner,
                    };
                    let all = first.into_iter().chain(rest).collect();
                    let block = Box::new(Stmt::new(Js::Block(all)));
                    vec![Stmt::new(Js::Label(out, block))]
                }
                guard => match all([test, guard.map(|(_, guard)| guard)]) {
                    None => body,
                    Some(test) => {
                        let ((), stmts) = {
                            let (stmts, ()) = self.apart(|g| g.branch(test, body, rest));
                            ((), stmts)
                        };
                        stmts
                    }
                },
            };
        }
        self.out.extend(rest);
    }

    /// `match` as a value.
    pub(super) fn match_value(&mut self, e: &'p Expr, want: Want) -> js::Expr {
        let ExprKind::Match(value, arms) = &e.kind else {
            unreachable!("only `match`");
        };
        let has_value = !matches!(self.types.get(e.ty), Ty::Void | Ty::Never);
        if !has_value || !self.body.is_simple && needs_statements(e) {
            return self.value_by_statements(e);
        }
        let outer = std::mem::replace(&mut self.body.is_simple, true);
        let mut branches = self.branches(value, arms, Goal::Value(want));
        self.body.is_simple = outer;
        let is_plain = |branch: &Branch| {
            branch.body.is_empty()
                && branch
                    .guard
                    .as_ref()
                    .is_none_or(|(stmts, _)| stmts.is_empty())
        };
        if !branches.iter().all(is_plain) {
            let var = self.changing_var("t");
            self.out.push(Stmt::variable(var, None));
            for (branch, arm) in branches.iter_mut().zip(arms) {
                let value = std::mem::replace(&mut branch.value, js::Expr::Undefined);
                if *self.types.get(arm.body.ty) == Ty::Never {
                    branch.body.push(Stmt::expr(value));
                } else {
                    let set = js::Expr::assign(var.into(), value);
                    branch.body.push(Stmt::expr(set));
                }
            }
            self.decide(branches);
            return var.into();
        }
        let mut result = None;
        for branch in branches.into_iter().rev() {
            let test = all([branch.test, branch.guard.map(|(_, guard)| guard)]);
            result = Some(match (test, result) {
                (Some(test), Some(rest)) => js::Expr::cond(test, branch.value, rest),
                (Some(test), None) if self.is_stable(&branch.value) => {
                    // The test only sets variables.
                    js::Expr::Seq(vec![test, branch.value])
                }
                (Some(test), None) => js::Expr::cond(test, branch.value, js::Expr::Undefined),
                (None, _) => branch.value,
            });
        }
        result.unwrap_or(js::Expr::Undefined)
    }

    /// `if cond { then }`, whose parts stand in each other if they need statements.
    pub(super) fn when(&mut self, cond: &'p Expr, then: impl FnOnce(&mut Self)) {
        match self.decided(cond) {
            Some(true) => return then(self),
            Some(false) => return,
            None => {}
        }
        let mut parts = Vec::new();
        conjuncts(cond, &mut parts);
        let mut levels: Vec<(js::Expr, Vec<Stmt>)> = Vec::new();
        let mut test: Option<js::Expr> = None;
        for part in parts {
            let (stmts, value) = self.apart(|g| g.value(part, Want::Read));
            match test.take() {
                None => {
                    self.out.extend(stmts);
                    test = Some(value);
                }
                Some(before) if stmts.is_empty() => {
                    test = Some(js::Expr::binary(Binary::And, before, value));
                }
                Some(before) => {
                    let around = std::mem::replace(&mut self.out, stmts);
                    levels.push((before, around));
                    test = Some(value);
                }
            }
        }
        let (then, ()) = self.apart(|g| {
            g.settle(cond);
            then(g);
        });
        self.branch(test.expect("a condition has a part"), then, Vec::new());
        while let Some((test, around)) = levels.pop() {
            let inner = std::mem::replace(&mut self.out, around);
            self.branch(test, inner, Vec::new());
        }
    }

    /// Declarations in statements that are about to get into a block of their own are taken out, because what follows the block uses them too.
    pub(super) fn hoist(&mut self, stmts: &mut [Stmt]) {
        for stmt in stmts {
            if let Js::Let(_, parts) = &mut stmt.kind {
                let parts = std::mem::take(parts);
                let mut sets = Vec::new();
                for (name, value) in parts {
                    if let Binding::Var(var) = name {
                        self.out.push(Stmt::variable(var, None));
                        let value = value.unwrap_or(js::Expr::Undefined);
                        sets.push(js::Expr::assign(var.into(), value));
                    }
                }
                stmt.kind = Js::Expr(js::Expr::seq(sets));
            }
        }
    }

    /// Something that stops when a test fails: `if (!test) stop(…)`.
    pub(super) fn guard(&mut self, test: js::Expr, stop: js::Expr, at: Span) {
        let then = vec![Stmt {
            kind: Js::Expr(stop),
            at,
        }];
        self.out
            .push(Stmt::new(Js::If(test.negated(), then, Vec::new())));
    }
}

/// The parts of `a && b && c`.
fn conjuncts<'p>(cond: &'p Expr, out: &mut Vec<&'p Expr>) {
    if let ExprKind::And(a, b) = &cond.kind {
        conjuncts(a, out);
        conjuncts(b, out);
    } else {
        out.push(cond);
    }
}

/// The tests that there are, joined.
pub(super) fn all(tests: impl IntoIterator<Item = Option<js::Expr>>) -> Option<js::Expr> {
    (tests.into_iter().flatten()).reduce(|a, b| js::Expr::binary(Binary::And, a, b))
}

/// Whether nothing after these statements is reached.
pub(super) fn leaves(stmts: &[Stmt]) -> bool {
    match stmts.last().map(|last| &last.kind) {
        Some(Js::Return(_) | Js::Throw(_) | Js::Break(_) | Js::Continue(_)) => true,
        Some(Js::If(_, then, or_else)) => leaves(then) && leaves(or_else),
        Some(Js::Block(stmts)) => leaves(stmts),
        _ => false,
    }
}

/// A variable that was just made.
pub(super) const fn var_of(e: &js::Expr) -> Option<Var> {
    match e {
        js::Expr::Var(var) => Some(*var),
        _ => None,
    }
}
