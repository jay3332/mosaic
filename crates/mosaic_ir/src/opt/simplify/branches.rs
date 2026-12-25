//! Conditions, `if`, `match` and patterns.

use super::operators::not;
use super::*;

impl Body<'_> {
    pub(super) fn logic(&mut self, e: &mut Expr) {
        // What `a` is when `b` doesn't count.
        let decides = matches!(e.kind, ExprKind::Or(..));
        let (ExprKind::And(a, b) | ExprKind::Or(a, b)) = &mut e.kind else {
            return;
        };
        self.expr(a);
        match as_bool(a) {
            Some(known) if known == decides => {
                *e = take(a);
                return;
            }
            Some(_) => {
                self.expr(b);
                *e = take(b);
                return;
            }
            None if !decides && never_holds(a) => {
                *e = take(a);
                return;
            }
            None => self.expr(b),
        }
        match as_bool(b) {
            Some(known) if known != decides => *e = take(a),
            Some(_) if self.droppable(a) => *e = take(b),
            // Like a test with names.
            _ if gives_names(e) => {}
            _ => self.hoist(e),
        }
    }

    /// Simplifies a condition, and moves what it always does first to `out`.
    fn condition(&mut self, cond: &mut Expr, out: &mut Vec<Stmt>) {
        splice(cond, out);
        match &mut cond.kind {
            ExprKind::And(a, b) => {
                self.condition(a, out);
                if as_bool(a) == Some(true) {
                    // What `a` binds may say more about `b`.
                    self.expr(b);
                    *cond = take(b);
                    self.condition(cond, out);
                }
            }
            ExprKind::Is(value, pattern) if binds(pattern) => {
                splice(value, out);
                self.make_plain(value);
                if self.fit(pattern, value) == Fit::Yes {
                    let (value, span) = (take(value), cond.span);
                    let pattern = std::mem::replace(&mut **pattern, Pattern::Any);
                    self.take_apart(pattern, value, span, out);
                    *cond = boolean(true, span);
                }
            }
            _ => {}
        }
    }

    pub(super) fn branch(&mut self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let ExprKind::If(cond, then, or_else) = &mut e.kind else {
            return;
        };
        let mut before = Vec::new();
        self.expr(cond);
        self.condition(cond, &mut before);
        if let ExprKind::Unary(UnaryOp::Not, inner) = &mut cond.kind
            && let Some(or_else) = or_else
        {
            **cond = take(inner);
            std::mem::swap(then, or_else);
        }
        if cond.ty == TypeTable::NEVER {
            let cond = take(cond);
            *e = block(before, Some(cond), ty, span);
            return;
        }
        if as_bool(cond).is_none() && never_holds(cond) {
            before.push(Stmt {
                kind: StmtKind::Expr(take(cond)),
                span,
            });
            let mut rest = or_else.take().map_or_else(|| void(span), |e| *e);
            self.expr(&mut rest);
            *e = block(before, Some(rest), ty, span);
            return;
        }
        if let Some(known) = as_bool(cond) {
            let taken = if known {
                Some(take(then))
            } else {
                or_else.take().map(|e| *e)
            };
            let mut taken = taken.unwrap_or_else(|| void(span));
            self.expr(&mut taken);
            *e = block(before, Some(taken), ty, span);
            return;
        }
        // A test of something that is made right here in one of two ways.
        if let ExprKind::Is(value, pattern) = &mut cond.kind
            && matches!(value.kind, ExprKind::If(..))
        {
            let mut other = or_else.take().unwrap_or_else(|| Box::new(void(span)));
            let arms = vec![
                Arm {
                    pattern: std::mem::replace(&mut **pattern, Pattern::Any),
                    guard: None,
                    body: take(then),
                },
                Arm {
                    pattern: Pattern::Any,
                    guard: None,
                    body: take(&mut other),
                },
            ];
            let mut value = take(value);
            let mut arms: Vec<Option<Arm>> = arms.into_iter().map(Some).collect();
            if self.each_leaf_fits(&value, &arms) {
                self.push_into(&mut value, &mut arms, ty);
                *e = value;
                self.expr(e);
                let e_ = take(e);
                *e = block(before, Some(e_), ty, span);
                return;
            }
            let mut arms = arms.into_iter().flatten();
            let (Some(first), Some(second)) = (arms.next(), arms.next()) else {
                return;
            };
            **cond = Expr::new(
                ExprKind::Is(Box::new(value), Box::new(first.pattern)),
                TypeTable::BOOL,
                cond.span,
            );
            **then = first.body;
            *or_else = Some(Box::new(second.body));
        }
        self.expr(then);
        if let Some(e) = or_else {
            self.expr(e);
            if ty == TypeTable::VOID && matches!(e.kind, ExprKind::Const(_)) {
                *or_else = None;
            }
        }
        let same = match (as_bool(then), or_else.as_deref().and_then(as_bool)) {
            (Some(true), Some(false)) => Some(take(cond)),
            (Some(false), Some(true)) => Some(not(take(cond))),
            _ => {
                let empty = or_else.is_none() && matches!(then.kind, ExprKind::Const(_));
                let equal = or_else.as_ref().is_some_and(|o| same_scalar(self, then, o));
                ((empty || equal) && self.droppable(cond)).then(|| take(then))
            }
        };
        let new = same.unwrap_or_else(|| take(e));
        *e = block(before, Some(new), ty, span);
    }

    pub(super) fn cases(&mut self, e: &mut Expr) {
        let (ty, span) = (e.ty, e.span);
        let ExprKind::Match(value, arms) = &mut e.kind else {
            return;
        };
        let mut before = Vec::new();
        self.expr(value);
        splice(value, &mut before);
        if value.ty == TypeTable::NEVER {
            let value = take(value);
            *e = block(before, Some(value), ty, span);
            return;
        }
        self.make_plain(value);
        if matches!(value.kind, ExprKind::If(..)) {
            let mut taken: Vec<Option<Arm>> = arms.drain(..).map(Some).collect();
            if self.each_leaf_fits(value, &taken) {
                let mut new = take(value);
                self.push_into(&mut new, &mut taken, ty);
                self.expr(&mut new);
                *e = block(before, Some(new), ty, span);
                return;
            }
            arms.extend(taken.into_iter().flatten());
        }
        let mut left = Vec::with_capacity(arms.len());
        for mut arm in std::mem::take(arms) {
            let fit = self.fit(&arm.pattern, value);
            if fit == Fit::No {
                continue;
            }
            if fit == Fit::Yes && arm.guard.is_none() && left.is_empty() {
                self.take_apart(arm.pattern, take(value), span, &mut before);
                self.expr(&mut arm.body);
                *e = block(before, Some(arm.body), ty, span);
                return;
            }
            if let Some(guard) = &mut arm.guard {
                self.expr(guard);
                match as_bool(guard) {
                    Some(true) => arm.guard = None,
                    Some(false) => continue,
                    None if never_holds(guard) => arm.body = unreachable(arm.body.span),
                    None => {}
                }
            }
            self.expr(&mut arm.body);
            let last = arm.guard.is_none() && (fit == Fit::Yes || always_fits(&arm.pattern));
            left.push(arm);
            if last {
                break;
            }
        }
        *arms = left;
        *e = block(before, Some(take(e)), ty, span);
    }

    /// Simplifies `value is pattern`.
    pub(super) fn test(&mut self, e: &mut Expr) {
        let span = e.span;
        let ExprKind::Is(value, pattern) = &mut e.kind else {
            return;
        };
        self.expr(value);
        if value.ty == TypeTable::NEVER {
            *e = take(value);
            return;
        }
        let named = binds(pattern);
        // Names keep the value they were given; writing it down twice would only cost.
        if !named {
            self.make_plain(value);
        }
        let fit = self.fit(pattern, value);
        let known = fit == Fit::No || (fit == Fit::Yes && !named);
        if known && self.droppable(value) {
            *e = boolean(fit == Fit::Yes, span);
            return;
        }
        if !named && matches!(value.kind, ExprKind::If(..)) {
            let arm = |pattern, known| {
                Some(Arm {
                    pattern,
                    guard: None,
                    body: boolean(known, span),
                })
            };
            let mut arms = [arm((**pattern).clone(), true), arm(Pattern::Any, false)];
            if self.each_leaf_fits(value, &arms) {
                let mut new = take(value);
                self.push_into(&mut new, &mut arms, TypeTable::BOOL);
                self.expr(&mut new);
                *e = new;
                return;
            }
        }
        // Names are only good where the test itself is the condition, so one that has some stays whole; `condition` knows more.
        if !named {
            self.hoist(e);
        }
    }

    /// Whether every value that this chain of `if`s can give is known to belong to an arm of its own, or to one that can be repeated.
    fn each_leaf_fits(&self, value: &Expr, arms: &[Option<Arm>]) -> bool {
        fn go(body: &Body<'_>, value: &Expr, arms: &[Option<Arm>], used: &mut Vec<usize>) -> bool {
            match &value.kind {
                _ if value.ty == TypeTable::NEVER => true,
                ExprKind::If(_, then, Some(or_else)) => {
                    go(body, then, arms, used) && go(body, or_else, arms, used)
                }
                ExprKind::Block(stmts, Some(value)) if !has_defer(stmts) => {
                    go(body, value, arms, used)
                }
                _ => match body.arm_for(value, arms) {
                    Some(i) => {
                        let again = used.contains(&i);
                        used.push(i);
                        !again
                            || arms[i]
                                .as_ref()
                                .is_some_and(|a| !binds(&a.pattern) && is_scalar(&a.body))
                    }
                    None => false,
                },
            }
        }
        go(self, value, arms, &mut Vec::new())
    }

    /// The arm that is certain to be the first that takes this value.
    fn arm_for(&self, value: &Expr, arms: &[Option<Arm>]) -> Option<usize> {
        for (i, arm) in arms.iter().enumerate() {
            // One that was used up can't be asked, but then this value was asked about before too.
            let arm = arm.as_ref()?;
            match self.fit(&arm.pattern, value) {
                Fit::No => {}
                Fit::Yes if arm.guard.is_none() => return Some(i),
                _ => return None,
            }
        }
        None
    }

    /// Puts the arms in place of the values they belong to, after [`Self::each_leaf_fits`] has said yes.
    fn push_into(&mut self, value: &mut Expr, arms: &mut [Option<Arm>], ty: TyId) {
        // Which arm each value takes has to be known before the first one is moved.
        fn choose(body: &Body<'_>, value: &Expr, arms: &[Option<Arm>], out: &mut Vec<usize>) {
            match &value.kind {
                _ if value.ty == TypeTable::NEVER => {}
                ExprKind::If(_, then, Some(or_else)) => {
                    choose(body, then, arms, out);
                    choose(body, or_else, arms, out);
                }
                ExprKind::Block(_, Some(value)) => choose(body, value, arms, out),
                _ => out.extend(body.arm_for(value, arms)),
            }
        }
        fn put(
            body: &mut Body<'_>,
            value: &mut Expr,
            arms: &mut [Option<Arm>],
            chosen: &mut std::vec::IntoIter<usize>,
            ty: TyId,
        ) {
            if value.ty == TypeTable::NEVER {
                return;
            }
            match &mut value.kind {
                ExprKind::If(_, then, Some(or_else)) => {
                    put(body, then, arms, chosen, ty);
                    put(body, or_else, arms, chosen, ty);
                    value.ty = ty;
                }
                ExprKind::Block(_, Some(inner)) => {
                    put(body, inner, arms, chosen, ty);
                    value.ty = ty;
                }
                _ => {
                    let Some(slot) = chosen.next().map(|i| &mut arms[i]) else {
                        return;
                    };
                    let repeated = slot.as_ref().is_some_and(|a| is_scalar(&a.body));
                    let arm = if repeated { slot.clone() } else { slot.take() };
                    let Some(arm) = arm else { return };
                    let span = value.span;
                    let mut out = Vec::new();
                    body.take_apart(arm.pattern, take(value), span, &mut out);
                    *value = block(out, Some(arm.body), ty, span);
                }
            }
        }
        let mut chosen = Vec::new();
        choose(self, value, arms, &mut chosen);
        put(self, value, arms, &mut chosen.into_iter(), ty);
    }

    /// Whether a value is certain to match, or not to.
    pub(super) fn fit(&self, p: &Pattern, v: &Expr) -> Fit {
        let all = |ps: &[Pattern], vs: &[Expr]| {
            let mut fit = Fit::Yes;
            for (p, v) in ps.iter().zip(vs) {
                match self.fit(p, v) {
                    Fit::No => return Fit::No,
                    Fit::Maybe => fit = Fit::Maybe,
                    Fit::Yes => {}
                }
            }
            fit
        };
        match (p, &v.kind) {
            (Pattern::Any, _) => Fit::Yes,
            (Pattern::Bind(var), _) => match var {
                crate::PatternVar::Local(_) => Fit::Yes,
                crate::PatternVar::Cell(_) => Fit::Maybe,
            },
            (Pattern::Or(ps), _) => {
                for p in ps {
                    match self.fit(p, v) {
                        Fit::No => {}
                        other => return other,
                    }
                }
                Fit::No
            }
            (Pattern::Const(_) | Pattern::Range(..), _) => {
                let Some(value) = self.value(v) else {
                    return Fit::Maybe;
                };
                let mut eval = Eval::new(self.cx.program, self.cx.globals, 100);
                match eval.pattern(p, &value, &mut Vec::new()) {
                    Ok(true) => Fit::Yes,
                    Ok(false) => Fit::No,
                    Err(_) => Fit::Maybe,
                }
            }
            (Pattern::Variant(case, ps), ExprKind::Variant(actual, vs)) => {
                if case == actual {
                    all(ps, vs)
                } else {
                    Fit::No
                }
            }
            (Pattern::None, ExprKind::None) => Fit::Yes,
            (Pattern::None, ExprKind::Some(_) | ExprKind::Convert(Conversion::Wrap, _))
            | (Pattern::Some(_), ExprKind::None) => Fit::No,
            (Pattern::Some(p), ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v)) => {
                self.fit(p, v)
            }
            (Pattern::Tuple(ps), ExprKind::Tuple(vs)) => all(ps, vs),
            _ => Fit::Maybe,
        }
    }

    /// Sets the names in a pattern that is certain to match, evaluating the value just as before.
    pub(super) fn take_apart(&mut self, p: Pattern, v: Expr, span: Span, out: &mut Vec<Stmt>) {
        match (p, v.kind) {
            (Pattern::Bind(crate::PatternVar::Local(id)), kind) => {
                self.bind(id, Expr { kind, ..v }, span, out);
            }
            (Pattern::Variant(_, ps), ExprKind::Variant(_, vs))
            | (Pattern::Tuple(ps), ExprKind::Tuple(vs)) => {
                for (p, v) in ps.into_iter().zip(vs) {
                    self.take_apart(p, v, span, out);
                }
            }
            (Pattern::Some(p), ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v)) => {
                self.take_apart(*p, *v, span, out);
            }
            (Pattern::Or(ps), kind) => {
                let v = Expr { kind, ..v };
                if let Some(p) = ps.into_iter().find(|p| self.fit(p, &v) == Fit::Yes) {
                    self.take_apart(p, v, span, out);
                }
            }
            (_, kind) => {
                let mut v = Expr { kind, ..v };
                splice(&mut v, out);
                if !self.droppable(&v) {
                    out.push(Stmt {
                        kind: StmtKind::Expr(v),
                        span,
                    });
                }
            }
        }
    }
}

/// Whether this condition gives names to anything where it holds.
fn gives_names(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::And(a, b) => gives_names(a) || gives_names(b),
        ExprKind::Is(_, pattern) => binds(pattern),
        _ => false,
    }
}

/// Whether this condition never holds: evaluating it gives `false`, or never ends.
pub(super) fn never_holds(e: &Expr) -> bool {
    match &e.kind {
        _ if e.ty == TypeTable::NEVER => true,
        ExprKind::And(a, b) => never_holds(a) || never_holds(b),
        ExprKind::Block(_, Some(value)) => never_holds(value),
        _ => as_bool(e) == Some(false),
    }
}

/// Stands where nothing ever gets to.
fn unreachable(span: Span) -> Expr {
    let message = Expr::new(
        ExprKind::Const(crate::Const::Str("unreachable".into())),
        TypeTable::STR,
        span,
    );
    Expr::new(ExprKind::Panic(Box::new(message)), TypeTable::NEVER, span)
}

/// Whether two results are the same constant.
fn same_scalar(body: &Body<'_>, a: &Expr, b: &Expr) -> bool {
    let bits = |e: &Expr| match &e.kind {
        ExprKind::Const(crate::Const::Float(f)) => Some(f.to_bits()),
        _ => None,
    };
    is_scalar(a)
        && is_scalar(b)
        && a.ty == b.ty
        && bits(a) == bits(b)
        && (bits(a).is_some()
            || match (body.value(a), body.value(b)) {
                (Some(a), Some(b)) => a.equals(&b) == Some(true),
                _ => false,
            })
}

/// Whether a value matches a pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Fit {
    Yes,
    No,
    Maybe,
}
