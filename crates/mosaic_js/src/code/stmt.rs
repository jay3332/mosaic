//! Statements.

use mosaic_base::Idx;
use mosaic_ir::{
    BinaryOp, Expr, ExprKind, Iter, Pattern, PatternVar, Quantifier, StmtKind, Ty, TyId, TypeTable,
};

use super::expr::Dest;
use super::pattern::Subject;
use super::{Gen, Helper, Leave, Slot, Want};
use crate::js::tree::{Binary, Binding, For, ForOf, Let, StmtKind as Js, Try};
use crate::js::walk::{Visit, read};
use crate::js::{self, Stmt, Var};

impl<'p> Gen<'p> {
    /// The statements of a block, and where its value goes.
    pub(super) fn block(
        &mut self,
        stmts: &'p [mosaic_ir::Stmt],
        value: Option<&'p Expr>,
        dest: Dest,
    ) {
        let parks = std::mem::take(&mut self.parks);
        for (i, stmt) in stmts.iter().enumerate() {
            if let StmtKind::Defer(code) = &stmt.kind {
                self.body.defers += 1;
                self.parks = parks;
                let (rest, ()) = self.apart(|g| g.block(&stmts[i + 1..], value, dest));
                self.body.defers -= 1;
                if rest.is_empty() && !parks {
                    self.into(code, Dest::Discard);
                    return;
                }
                let (mut finally, ()) = self.apart(|g| g.into(code, Dest::Discard));
                if calls_something(&finally) {
                    // It doesn't run in a program that has stopped.
                    let stopped = self.of_runtime("stopped").member("_by");
                    finally = vec![Stmt::new(Js::If(stopped.negated(), finally, Vec::new()))];
                }
                self.out.push(Stmt::new(Js::Try(Box::new(Try {
                    body: rest,
                    catch: None,
                    finally: Some(finally),
                }))));
                return;
            }
            self.stmt(stmt);
            if leaves(&self.out) {
                return;
            }
        }
        match value {
            Some(value) => self.into(value, dest),
            None => self.put(js::Expr::Undefined, dest, None),
        }
    }

    pub(super) fn stmt(&mut self, stmt: &'p mosaic_ir::Stmt) {
        let outer = self.at;
        if stmt.span != mosaic_base::Span::default() {
            self.at = stmt.span;
        }
        match &stmt.kind {
            StmtKind::Let(local, value) => {
                if matches!(self.types.get(value.ty), Ty::Void | Ty::Never) {
                    self.into(value, Dest::Discard);
                } else {
                    let changes = self.is_changed(*local);
                    let found = self.value(value, Want::Keep);
                    if changes && self.declare_growing(*local, &found) {
                        self.at = outer;
                        return;
                    }
                    let name = self.local_name(*local);
                    let var = if changes {
                        self.changing_var(name)
                    } else {
                        self.var(name)
                    };
                    self.out.push(Stmt {
                        kind: if changes {
                            Stmt::variable(var, Some(found)).kind
                        } else {
                            Stmt::constant(var, found).kind
                        },
                        at: self.at,
                    });
                    self.body.locals[local.index()] = Slot {
                        value: var.into(),
                        owns: true,
                    };
                }
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let subject = self.subject(value, true);
                match or_else {
                    None => self.bind(pattern, &subject, value.ty),
                    Some(or_else) => {
                        let test = self.test(pattern, &subject, value.ty);
                        self.own_taken(pattern, value);
                        if let Some(test) = test {
                            let (or_else, ()) = self.apart(|g| g.into(or_else, Dest::Discard));
                            self.out
                                .push(Stmt::new(Js::If(test.negated(), or_else, Vec::new())));
                        }
                        self.settle_pattern(pattern);
                        self.name_parts(pattern);
                    }
                }
            }
            StmtKind::Assign(place, value) => self.assign(place, value),
            StmtKind::AssignOp(op, place, value) => self.assign_op(stmt, *op, place, value),
            StmtKind::Expr(e) => self.into(e, Dest::Discard),
            StmtKind::Return(value) => match value {
                Some(value) if !matches!(self.types.get(value.ty), Ty::Void) => {
                    self.into(value, Dest::Return);
                }
                value => {
                    if let Some(value) = value {
                        self.into(value, Dest::Discard);
                    }
                    self.put(js::Expr::Undefined, Dest::Return, None);
                }
            },
            StmtKind::Break => self.out.push(Stmt::new(Js::Break(None))),
            StmtKind::Continue => self.out.push(Stmt::new(Js::Continue(None))),
            StmtKind::While(cond, body) => self.repeat(cond, body),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => match iter {
                Iter::Range {
                    start,
                    end,
                    exclusive,
                } => self.count(pattern, start, end, *exclusive, body),
                Iter::Value(items) => self.for_each(pattern, items, body),
            },
            StmtKind::Defer(_) => unreachable!("blocks do that"),
            StmtKind::Expect(e) => self.expect(e),
        }
        self.at = outer;
    }

    /// `while cond { … }`
    fn repeat(&mut self, cond: &'p Expr, body: &'p Expr) {
        let (mut before, (test, is_plain)) = self.apart(|g| {
            let test = g.value(cond, Want::Read);
            (test, g.out.is_empty())
        });
        let (inner, ()) = self.apart(|g| {
            g.settle(cond);
            g.into(body, Dest::Discard);
        });
        if is_plain {
            self.out.push(Stmt::new(Js::While(test, inner)));
            return;
        }
        if !matches!(test, js::Expr::Bool(true)) {
            let leave = vec![Stmt::new(Js::Break(None))];
            before.push(Stmt::new(Js::If(test.negated(), leave, Vec::new())));
        }
        before.extend(inner);
        self.out
            .push(Stmt::new(Js::While(js::Expr::Bool(true), before)));
    }

    /// `for i in a..b`
    fn count(
        &mut self,
        pattern: &'p Pattern,
        start: &'p Expr,
        end: &'p Expr,
        is_exclusive: bool,
        body: &'p Expr,
    ) {
        let ends = self.values(&[(start, Want::Read), (end, Want::Read)]);
        let [first, last] = <[_; 2]>::try_from(ends).expect("two ends");
        let local = match pattern {
            Pattern::Bind(PatternVar::Local(local)) => Some(*local),
            _ => None,
        };
        let own = local.filter(|local| !self.is_changed(*local));
        let i = self.var(own.map_or("i", |local| self.local_name(local)));
        let mut parts = vec![(Binding::Var(i), Some(first))];
        let last = if self.is_stable(&last) {
            last
        } else {
            let end = self.var("end");
            parts.push((Binding::Var(end), Some(last)));
            end.into()
        };
        let (inner, ()) = self.apart(|g| {
            match own {
                Some(local) => {
                    g.body.locals[local.index()] = Slot {
                        value: i.into(),
                        owns: false,
                    };
                }
                None => g.bind(pattern, &Subject::One(i.into()), start.ty),
            }
            g.into(body, Dest::Discard);
        });
        let op = if is_exclusive { Binary::Lt } else { Binary::Le };
        self.out.push(Stmt::new(Js::For(Box::new(For {
            first: Some(Stmt::new(Js::Let(Let::Let, parts))),
            test: Some(js::Expr::binary(op, i.into(), last)),
            next: Some(js::Expr::Update {
                up: true,
                prefix: false,
                of: Box::new(i.into()),
            }),
            body: inner,
        }))));
    }

    /// `for x in xs`
    fn for_each(&mut self, pattern: &'p Pattern, items: &'p Expr, body: &'p Expr) {
        let want = self.want_until(items, Want::Read, std::iter::once(body));
        let list = self.value(items, want);
        let ty = items.ty;
        let mut item = None;
        let mut through = list;
        let name = |g: &mut Self, pattern: &Pattern, other| match pattern {
            Pattern::Bind(PatternVar::Local(id)) if !g.is_changed(*id) => g.var(g.local_name(*id)),
            _ => g.var(other),
        };
        let (inner, ()) = self.apart(|g| {
            match g.types.get(ty) {
                Ty::Map(key, value) => {
                    let is_simple = g.types.is_simple_key(*key);
                    let parts = match pattern {
                        Pattern::Tuple(parts) => &parts[..],
                        _ => &[],
                    };
                    let needs = |g: &Self, part: Option<&Pattern>| match part {
                        Some(Pattern::Any) => false,
                        Some(Pattern::Bind(PatternVar::Local(id))) => g.body.reads[id.index()] > 0,
                        _ => true,
                    };
                    match (needs(g, parts.first()), needs(g, parts.get(1))) {
                        (true, true) if !parts.is_empty() => {
                            if !is_simple {
                                g.through(&mut through, "values");
                            }
                            let vars = [name(g, &parts[0], "k"), name(g, &parts[1], "v")];
                            let bindings = vars.map(|var| Some((Binding::Var(var), None)));
                            item = Some(Binding::Array(bindings.to_vec(), None));
                            g.bind(&parts[0], &Subject::One(vars[0].into()), *key);
                            g.bind(&parts[1], &Subject::One(vars[1].into()), *value);
                        }
                        (true, false) if is_simple => {
                            g.through(&mut through, "keys");
                            let var = name(g, &parts[0], "k");
                            item = Some(Binding::Var(var));
                            g.bind(&parts[0], &Subject::One(var.into()), *key);
                        }
                        (false, true) if is_simple => {
                            g.through(&mut through, "values");
                            let var = name(g, &parts[1], "v");
                            item = Some(Binding::Var(var));
                            g.bind(&parts[1], &Subject::One(var.into()), *value);
                        }
                        _ => {
                            if !is_simple {
                                g.through(&mut through, "values");
                            }
                            let var = name(g, pattern, "entry");
                            item = Some(Binding::Var(var));
                            g.bind(pattern, &Subject::One(var.into()), ty);
                        }
                    }
                }
                Ty::Str => {
                    let text = g.var("s");
                    item = Some(Binding::Var(text));
                    let code = js::Expr::method(text.into(), "codePointAt", Vec::new());
                    let var = name(g, pattern, "c");
                    g.out.push(Stmt::constant(var, code));
                    g.bind(pattern, &Subject::One(var.into()), TypeTable::CHAR);
                }
                Ty::Set(of) | Ty::List(of) => {
                    if matches!(g.types.get(ty), Ty::Set(_)) && !g.types.is_simple_key(*of) {
                        g.through(&mut through, "values");
                    }
                    let var = name(g, pattern, "item");
                    item = Some(Binding::Var(var));
                    g.bind(pattern, &Subject::One(var.into()), *of);
                }
                ty => unreachable!("{ty:?} has no items"),
            }
            g.into(body, Dest::Discard);
        });
        self.out.push(Stmt::new(Js::ForOf(Box::new(ForOf {
            kind: Let::Const,
            item: item.expect("every kind of collection has one"),
            items: through,
            keys: false,
            waits: false,
            body: inner,
        }))));
    }

    /// `forall`, `exists`: goes through every combination, the last name fastest, until the answer is known.
    pub(super) fn quantifier(&mut self, q: &'p Quantifier) -> js::Expr {
        let mut items = self.value(&q.domain, Want::Read);
        if q.names.len() > 1 {
            items = self.stable("items", items);
        }
        if let Ty::Set(item) = self.types.get(q.domain.ty)
            && !self.types.is_simple_key(*item)
        {
            self.through(&mut items, "values");
        }
        let (found, out) = (self.changing_var("t"), self.var("out"));
        self.out
            .push(Stmt::variable(found, Some(js::Expr::Bool(!q.exists))));
        let vars: Vec<Var> = (q.names.iter())
            .map(|name| self.var(self.local_name(*name)))
            .collect();
        let (mut body, ()) = self.apart(|g| {
            for (name, var) in q.names.iter().zip(&vars) {
                g.body.locals[name.index()] = Slot {
                    value: (*var).into(),
                    owns: false,
                };
            }
            let answer = |g: &mut Self| {
                let body = g.value(&q.body, Want::Read);
                let test = if q.exists { body } else { body.negated() };
                let known = js::Expr::assign(found.into(), js::Expr::Bool(q.exists));
                let then = vec![Stmt::expr(known), Stmt::new(Js::Break(Some(out)))];
                g.out.push(Stmt::new(Js::If(test, then, Vec::new())));
            };
            match &q.filter {
                Some(filter) => {
                    let test = g.value(filter, Want::Read);
                    let (then, ()) = g.apart(answer);
                    g.out.push(Stmt::new(Js::If(test, then, Vec::new())));
                }
                None => answer(g),
            }
        });
        for var in vars.into_iter().rev() {
            body = vec![Stmt::new(Js::ForOf(Box::new(ForOf {
                kind: Let::Const,
                item: Binding::Var(var),
                items: items.clone(),
                keys: false,
                waits: false,
                body,
            })))];
        }
        let all = body
            .pop()
            .unwrap_or_else(|| Stmt::new(Js::Block(Vec::new())));
        self.out.push(Stmt::new(Js::Label(out, Box::new(all))));
        found.into()
    }

    /// `items.values()`
    #[allow(clippy::unused_self)]
    fn through(&self, items: &mut js::Expr, what: &str) {
        let of = std::mem::replace(items, js::Expr::Undefined);
        *items = js::Expr::method(of, what, Vec::new());
    }

    /// `expect e`
    fn expect(&mut self, e: &'p Expr) {
        let outer = self.at;
        if e.span != mosaic_base::Span::default() {
            self.at = e.span;
        }
        let at = self.at;
        match &e.kind {
            ExprKind::And(a, b) => {
                self.expect(a);
                self.expect(b);
            }
            ExprKind::Binary(op, a, b)
                if matches!(
                    op,
                    BinaryOp::Eq
                        | BinaryOp::Ne
                        | BinaryOp::Lt
                        | BinaryOp::Le
                        | BinaryOp::Gt
                        | BinaryOp::Ge
                ) =>
            {
                let sides = self.values(&[(a, Want::Read), (b, Want::Read)]);
                let sides: Vec<_> = (sides.into_iter())
                    .map(|side| self.stable("side", side))
                    .collect();
                let [left, right] = <[_; 2]>::try_from(sides).expect("two sides");
                let operation = super::ops::Operation {
                    op: *op,
                    left: a.ty,
                    right: b.ty,
                    is_safe: true,
                    a: None,
                    b: None,
                    at,
                };
                let test = self.operate(&operation, left.clone(), right.clone());
                let shown = [self.shown(left, a.ty), self.shown(right, b.ty)];
                let stop = self.call("fails", shown.to_vec(), at);
                self.guard(test, stop, at);
            }
            // `x == none`
            ExprKind::Is(value, pattern) if matches!(**pattern, Pattern::None) => {
                let side = self.value(value, Want::Read);
                let side = self.stable("side", side);
                let test = js::Expr::binary(Binary::Eq, side.clone(), js::Expr::Undefined);
                let shown = self.shown(side, value.ty);
                let stop = self.call("fails", vec![shown, js::Expr::str("none")], at);
                self.guard(test, stop, at);
            }
            _ => {
                let test = self.value(e, Want::Read);
                let stop = self.call("fails", Vec::new(), at);
                self.guard(test, stop, at);
            }
        }
        self.at = outer;
    }

    /// A value as text for people who read the result of a test.
    fn shown(&mut self, value: js::Expr, ty: TyId) -> js::Expr {
        let show = self.helper(Helper::Show, ty);
        js::Expr::call(show.into(), vec![value], mosaic_base::Span::default())
    }

    /// Generates a body whose results leave by a label, because a `defer` changes `self` after the value is there.
    pub(super) fn labeled(&mut self, body: &'p Expr, has_result: bool) {
        let out = self.var("out");
        let result = has_result.then(|| self.changing_var("result"));
        if let Some(result) = result {
            self.out.push(Stmt::variable(result, None));
        }
        let leave = std::mem::replace(&mut self.body.result, Leave::Break(out, result));
        let (inner, ()) = self.apart(|g| {
            let dest = if has_result {
                Dest::Return
            } else {
                Dest::Discard
            };
            g.into(body, dest);
        });
        self.body.result = leave;
        let block = Box::new(Stmt::new(Js::Block(inner)));
        self.out.push(Stmt::new(Js::Label(out, block)));
        let value = result.map_or(js::Expr::Undefined, js::Expr::from);
        self.put(value, Dest::Return, None);
    }

    /// `[value, self]`, as what called gives it: puts `self` where it belongs and gives the value.
    pub(super) fn unpack(&mut self, both: js::Expr) -> (js::Expr, js::Expr) {
        let both = self.stable("r", both);
        (
            both.clone().index(js::Expr::int(0)),
            both.index(js::Expr::int(1)),
        )
    }
}

/// Whether nothing after these statements runs.
pub(super) fn leaves(stmts: &[Stmt]) -> bool {
    match stmts.last().map(|s| &s.kind) {
        Some(Js::Return(_) | Js::Throw(_) | Js::Break(_) | Js::Continue(_)) => true,
        Some(Js::If(_, then, or_else)) => leaves(then) && leaves(or_else),
        Some(Js::Block(body)) => leaves(body),
        _ => false,
    }
}

/// Whether statements call anything. If not, nobody can tell whether they ran after the program had stopped, and they can't stop it themselves.
fn calls_something(stmts: &Vec<Stmt>) -> bool {
    struct Calls(bool);
    impl Visit for Calls {
        fn expr(&mut self, e: &js::Expr) {
            self.0 |= matches!(
                e,
                js::Expr::Call(_)
                    | js::Expr::New(_)
                    | js::Expr::Yield(_)
                    | js::Expr::YieldAll(_)
                    | js::Expr::Await(_)
            );
            read::expr(self, e);
        }
        // What only is declared doesn't run.
        fn func(&mut self, _: &js::Func) {}
    }
    let mut calls = Calls(false);
    calls.stmts(stmts);
    calls.0
}
