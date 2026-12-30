//! Statements, and leaving blocks.

use mosaic_ir::{
    BinaryOp, Expr, ExprKind, FuncId, IntTy, Iter, LocalId, Pattern, PatternVar, Stmt, StmtKind,
    Ty, TyId, UnaryOp,
};

use super::{Compiler, Deferred, Label, Loop, constant};
use crate::cells::underlying;
use crate::code::{Among, Asking, Expect, Giving, N, Op, Register, Repr, V};
use crate::value::Value;

impl<'p> Compiler<'p> {
    pub(super) fn block(
        &mut self,
        stmts: &'p [Stmt],
        value: Option<&'p Expr>,
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        let around = self.defers.len();
        let has_defers = stmts.iter().any(|s| matches!(s.kind, StmtKind::Defer(_)));
        // The result is on the way out while the `defer`s run, so it has a place of its own then.
        let d = match want {
            Some(d) if !has_defers => d,
            _ => self.fresh(self.repr(ty)),
        };
        let mark = self.top;
        let mut rest = stmts;
        while let [stmt, after @ ..] = rest {
            rest = match self.on_one_item(rest) {
                0 => {
                    self.stmt(stmt);
                    after
                }
                count => &rest[count..],
            };
        }
        if let Some(value) = value {
            if d == Register::None {
                self.run(value);
            } else {
                self.put(value, d);
            }
            self.top = mark;
        }
        self.run_defers(around);
        self.defers.truncate(around);
        d
    }

    pub(super) fn stmt(&mut self, stmt: &'p Stmt) {
        let outer = self.span;
        if stmt.span != mosaic_base::Span::default() {
            self.span = stmt.span;
        }
        let mark = self.top;
        let is_loop = matches!(stmt.kind, StmtKind::While(..) | StmtKind::For { .. });
        let is_outermost = is_loop && self.pinned.is_none();
        if is_outermost {
            self.pin();
        }
        match &stmt.kind {
            StmtKind::Let(local, value) => {
                let d = self.registers[*local];
                if d == Register::None {
                    self.run(value)
                } else {
                    self.put(value, d)
                }
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let s = self.get(value);
                match or_else {
                    None => self.always(pattern, s, value.ty),
                    Some(or_else) => {
                        let (fail, end) = (self.label(), self.label());
                        self.pattern(pattern, s, value.ty, fail);
                        self.jump(end);
                        self.place(fail);
                        self.run(or_else);
                        self.place(end);
                    }
                }
            }
            StmtKind::Assign(place, value) => self.assign(place, value),
            StmtKind::AssignOp(op, place, value) => self.assign_op(*op, place, value),
            StmtKind::Expr(e) => self.run(e),
            StmtKind::Return(value) => {
                let result = match value {
                    None => Register::None,
                    Some(value) if self.defers.is_empty() => self.get(value),
                    Some(value) => {
                        let d = self.fresh(self.repr(value.ty));
                        if d == Register::None {
                            self.run(value)
                        } else {
                            self.put(value, d)
                        }
                        d
                    }
                };
                self.leave(result);
            }
            StmtKind::Break | StmtKind::Continue => {
                if let Some(around) = self.loops.last() {
                    let to = if matches!(stmt.kind, StmtKind::Break) {
                        around.leave
                    } else {
                        around.next
                    };
                    self.run_defers(around.defers);
                    self.jump(to);
                }
            }
            StmtKind::While(cond, body) => {
                let (head, leave) = (self.label(), self.label());
                self.place(head);
                self.jump_if(cond, false, leave);
                self.loop_body(body, leave, head);
                self.emit(Op::Again { to: head.0 });
                self.place(leave);
            }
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
            StmtKind::Defer(code) => {
                self.every_defer.push(Deferred {
                    code,
                    next: self.defers.last().copied(),
                    cleanup: None,
                });
                self.defers.push(self.every_defer.len() as u32 - 1);
            }
            StmtKind::Expect(e) => self.expect(e),
        }
        if is_outermost {
            self.unpin();
        }
        self.top = mark;
        self.span = outer;
    }

    /// A pattern that matches every value.
    fn always(&mut self, pattern: &Pattern, s: Register, ty: TyId) {
        let (fail, end) = (self.label(), self.label());
        self.pattern(pattern, s, ty, fail);
        // Nothing jumps there when the pattern has no tests, and then there is nothing to emit.
        let used = self
            .chunk
            .ops
            .iter_mut()
            .rev()
            .filter_map(Op::target)
            .any(|to| *to == fail.0);
        if used {
            self.jump(end);
            self.place(fail);
            self.broken("a pattern that matches everything doesn't match");
        } else {
            self.place(fail);
        }
        self.place(end);
    }

    fn loop_body(&mut self, body: &'p Expr, leave: Label, next: Label) {
        self.loops.push(Loop {
            leave,
            next,
            defers: self.defers.len(),
        });
        self.run(body);
        self.loops.pop();
    }

    /// `for i in a..b`
    fn count(
        &mut self,
        pattern: &'p Pattern,
        start: &'p Expr,
        end: &'p Expr,
        exclusive: bool,
        body: &'p Expr,
    ) {
        let ty = start.ty;
        // The name can be the counter itself if nothing changes it.
        let own = match pattern {
            Pattern::Bind(PatternVar::Local(local)) if !self.locals[*local].mutable => {
                Some(self.registers[*local])
            }
            _ => None,
        };
        // `end` can't see the name, but it may use a variable that has its register for a moment.
        let counter = own.unwrap_or(Register::None);
        let i = self.number(counter);
        self.put(start, Register::N(i));
        let last = self.new_number();
        self.put(end, Register::N(last));
        let (leave, head, next) = (self.label(), self.label(), self.label());
        let unsigned = matches!(
            self.program.types.get(underlying(self.program, ty)),
            Ty::Int(IntTy::U64)
        );
        if unsigned {
            let d = self.new_number();
            self.emit(if exclusive {
                Op::LtU { d, a: i, b: last }
            } else {
                Op::LeU { d, a: i, b: last }
            });
            self.emit(Op::IfNot { s: d, to: leave.0 });
        } else if exclusive {
            self.emit(Op::IfLe {
                a: last,
                b: i,
                to: leave.0,
            });
        } else {
            self.emit(Op::IfLt {
                a: last,
                b: i,
                to: leave.0,
            });
        }
        self.place(head);
        if own.is_none() {
            self.always(pattern, Register::N(i), ty);
        }
        self.loop_body(body, leave, next);
        self.place(next);
        self.emit(match (exclusive, unsigned) {
            (true, false) => Op::LoopLt {
                i,
                end: last,
                to: head.0,
            },
            (false, false) => Op::LoopLe {
                i,
                end: last,
                to: head.0,
            },
            (true, true) => Op::LoopLtU {
                i,
                end: last,
                to: head.0,
            },
            (false, true) => Op::LoopLeU {
                i,
                end: last,
                to: head.0,
            },
        });
        self.place(leave);
    }

    /// `for x in xs`. What is gone through is kept, so that changes of the variable it came from copy it.
    fn for_each(&mut self, pattern: &'p Pattern, items: &'p Expr, body: &'p Expr) {
        let s = self.new_value();
        self.value_into(items, s);
        let i = self.new_number();
        self.emit(Op::Int { d: i, k: 0 });
        let (head, leave) = (self.label(), self.label());
        self.place(head);
        let to = leave.0;
        let mark = self.top;
        let name = |local: &LocalId| self.registers[*local];
        match self.program.types.get(underlying(self.program, items.ty)) {
            Ty::Str => {
                let d = self.new_number();
                self.emit(Op::NextChar { d, text: s, i, to });
                self.always(pattern, Register::N(d), mosaic_ir::TypeTable::CHAR);
            }
            Ty::Map(key, value) => {
                let (k, v) = (self.new_value(), self.new_value());
                self.emit(Op::NextEntry {
                    d: k,
                    map: s,
                    i,
                    to,
                });
                if let Pattern::Tuple(parts) = pattern {
                    for (part, (register, ty)) in parts.iter().zip([(k, *key), (v, *value)]) {
                        if !matches!(part, Pattern::Any) {
                            let register = self.open(register, ty);
                            self.always(part, register, ty);
                        }
                    }
                } else if !matches!(pattern, Pattern::Any) {
                    self.emit(Op::Struct { d: k, at: k, n: 2 });
                    self.always(
                        pattern,
                        Register::V(k),
                        self.pair(*key, *value).unwrap_or(items.ty),
                    );
                }
            }
            Ty::Set(item) => {
                let d = self.new_value();
                self.emit(Op::NextInSet { d, set: s, i, to });
                let register = self.open(d, *item);
                self.always(pattern, register, *item);
            }
            Ty::List(item) => match (self.repr(*item), pattern) {
                (Repr::Number(_), Pattern::Bind(PatternVar::Local(local))) => {
                    let name = name(local);
                    let d = self.number(name);
                    self.emit(Op::NextItemN { d, list: s, i, to });
                }
                (Repr::Number(_), _) => {
                    let d = self.new_number();
                    self.emit(Op::NextItemN { d, list: s, i, to });
                    self.always(pattern, Register::N(d), *item);
                }
                (_, Pattern::Bind(PatternVar::Local(local))) => {
                    let name = name(local);
                    let d = self.value(name);
                    self.emit(Op::NextItem { d, list: s, i, to });
                }
                _ => {
                    let d = self.new_value();
                    self.emit(Op::NextItem { d, list: s, i, to });
                    self.always(pattern, Register::V(d), *item);
                }
            },
            _ => self.broken("a `for` goes through something without items"),
        }
        self.top = mark;
        self.loop_body(body, leave, head);
        self.emit(Op::Again { to: head.0 });
        self.place(leave);
        self.emit(Op::Drop { s });
    }

    fn pair(&self, key: TyId, value: TyId) -> Option<TyId> {
        self.program
            .types
            .iter()
            .find(|(_, ty)| matches!(ty, Ty::Tuple(parts) if parts[..] == [key, value]))
            .map(|(id, _)| id)
    }

    /// `expect e`. Parts joined by `&&` are tested on their own, so that the message can name the one that is false.
    fn expect(&mut self, e: &'p Expr) {
        let outer = self.span;
        if e.span != mosaic_base::Span::default() {
            self.span = e.span;
        }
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
                let first = self.operand(a, &[b]);
                let second = self.get(b);
                let s = self.new_number();
                self.operate(*op, a.ty, b.ty, e.ty, first, second, s);
                self.expects(s, Some([(first, a.ty), (second, b.ty)]));
            }
            // `x == none`
            ExprKind::Is(value, pattern) if matches!(**pattern, Pattern::None) => {
                let first = self.get(value);
                let (s, end) = (self.new_number(), self.label());
                self.emit(Op::Int { d: s, k: 0 });
                self.pattern(pattern, first, value.ty, end);
                self.emit(Op::Int { d: s, k: 1 });
                self.place(end);
                let none = self.new_value();
                self.load(none, Value::None);
                let sides = [first, Register::V(none)].map(|side| (side, value.ty));
                self.expects(s, Some(sides));
            }
            ExprKind::Quantifier(q) => {
                let (known, end) = (self.label(), self.label());
                let (list, items) = self.rounds(q, known);
                if q.exists {
                    // Those that `where` leaves out aren't candidates, and which ones that are isn't kept.
                    let tried = q.filter.is_none().then_some((list, q.domain.ty));
                    self.fails(tried);
                    self.place(known);
                } else {
                    self.jump(end);
                    self.place(known);
                    let around = self.among.len();
                    self.among.extend(items);
                    // It is false for these items. Once more, as an `expect` of its own, it says which part and why. It has no effects.
                    self.expect(&q.body);
                    self.fails(None);
                    self.among.truncate(around);
                    self.place(end);
                }
            }
            ExprKind::Call(func, _, args)
                if let [list, test] = &args[..]
                    && let Some(is_all) = self.goes_through(*func, list.ty) =>
            {
                self.expect_items(is_all, list, test);
            }
            ExprKind::Call(func, _, args) => self.expect_call(e, *func, args),
            ExprKind::Unary(UnaryOp::Not, call)
                if let ExprKind::Call(func, _, args) = &call.kind =>
            {
                self.expect_call(e, *func, args);
            }
            _ => {
                let s = self.number_of(e);
                self.expects(s, None);
            }
        }
        self.span = outer;
    }

    /// `expect text.contains(part)`, or the same with `!`: `e` is or has this call. What it is given is kept, to be told if the answer is wrong.
    fn expect_call(&mut self, e: &'p Expr, func: FuncId, args: &'p [Expr]) {
        let around = self.known.len();
        let mut given = Vec::new();
        for (at, arg) in args.iter().enumerate() {
            let after: Vec<&Expr> = args[at + 1..].iter().collect();
            let value = self.operand(arg, &after);
            self.known.push((arg, value));
            if self.can_be_told(arg.ty) {
                given.push(Giving {
                    span: arg.span,
                    ty: arg.ty,
                    value,
                    is_constant: constant::value(self.program, arg).is_some(),
                });
            }
        }
        let s = self.number_of(e);
        self.known.truncate(around);
        self.expects(s, None);
        if let Some(last) = self.chunk.expects.last_mut() {
            last.asked = Some(Asking { func, given });
        }
    }

    /// Whether values of a type say something to people when they are written out.
    fn can_be_told(&self, ty: TyId) -> bool {
        !matches!(
            self.program.types.get(ty),
            Ty::Error
                | Ty::Never
                | Ty::Void
                | Ty::View
                | Ty::Func { .. }
                | Ty::Task(_)
                | Ty::Opaque(_)
                | Ty::Service(..)
                | Ty::Rendered(_)
        )
    }

    /// Whether a function is `list.all`, or `list.any`, of the standard library.
    fn goes_through(&self, func: FuncId, list: TyId) -> Option<bool> {
        let func = &self.program.funcs[func];
        let is_all = match func.name.as_str().split('<').next()? {
            "List.all" => true,
            "List.any" => false,
            _ => return None,
        };
        let params = func.locals.raw.iter().map(|param| param.name.as_str());
        let is_of_list = matches!(self.program.types.get(list), Ty::List(_));
        (is_of_list && params.take(func.params as usize).eq(["self", "test"])).then_some(is_all)
    }

    /// `expect list.all(test)` and `any`: calls `test` as those do, and knows for which item it says no.
    fn expect_items(&mut self, is_all: bool, list: &'p Expr, test: &'p Expr) {
        let Ty::List(ty) = *self.program.types.get(list.ty) else {
            unreachable!("it is a list");
        };
        let name = match &test.kind {
            ExprKind::Closure(func, _) => {
                let func = &self.program.funcs[*func];
                let param = func.locals.raw.get(func.captures as usize);
                param.map(|param| param.name)
            }
            _ => None,
        };
        let items = self.new_value();
        self.value_into(list, items);
        let f = self.new_value();
        self.value_into(test, f);
        let next = self.new_number();
        self.emit(Op::Int { d: next, k: 0 });
        let value = self.fresh(self.repr(ty));
        let (head, done, known) = (self.label(), self.label(), self.label());
        self.place(head);
        let mark = self.top;
        let item = self.new_value();
        self.emit(Op::NextItem {
            d: item,
            list: items,
            i: next,
            to: done.0,
        });
        self.open_into(value, item);
        self.top = mark;
        let s = self.asks(f, value, ty);
        self.top = mark;
        self.emit(if is_all {
            Op::IfNot { s, to: known.0 }
        } else {
            Op::If { s, to: known.0 }
        });
        self.emit(Op::Again { to: head.0 });
        self.place(done);
        if is_all {
            let end = self.label();
            self.jump(end);
            self.place(known);
            self.among.push(Among {
                name,
                ty,
                value,
                next: Some(next),
            });
            self.fails(None);
            self.among.pop();
            self.place(end);
        } else {
            self.fails(Some((items, list.ty)));
            self.place(known);
        }
    }

    /// An `expect` that is known to be false when it is reached.
    fn fails(&mut self, tried: Option<(V, TyId)>) {
        let s = self.new_number();
        self.emit(Op::Int { d: s, k: 0 });
        self.expects(s, None);
        if let Some(last) = self.chunk.expects.last_mut() {
            last.tried = tried;
        }
    }

    fn expects(&mut self, s: N, sides: Option<[(Register, TyId); 2]>) {
        let k = self.chunk.expects.len() as u32;
        self.chunk.expects.push(Expect {
            sides,
            among: self.among.clone(),
            tried: None,
            asked: None,
        });
        self.emit(Op::Expect { s, k });
    }

    // Leaving

    /// Runs the `defer`s that were reached inside of the first `around`, the last first. They stay active for other ways out.
    fn run_defers(&mut self, around: usize) {
        if self.defers.len() <= around {
            return;
        }
        let active = self.defers.clone();
        while self.defers.len() > around {
            let last = self.defers.pop().unwrap_or_default();
            let code = self.every_defer[last as usize].code;
            let loops = std::mem::take(&mut self.loops);
            self.run(code);
            self.loops = loops;
        }
        self.defers = active;
    }

    /// Leaves the function with a result.
    pub(super) fn leave(&mut self, result: Register) {
        if self.mount {
            // Only those directly in the body stay.
            let own = self.own_defers();
            self.run_defers(own);
            match own.checked_sub(1).map(|last| self.defers[last]) {
                Some(last) => {
                    let cleanup = self.cleanup(last).0;
                    self.emit(Op::Keep { cleanup });
                }
                None => self.emit(Op::Ret),
            }
            return;
        }
        // A `defer` could change the variable that is the result.
        let result = if self.defers.is_empty() {
            result
        } else {
            let mark = self.top;
            let kept = match result {
                Register::None => Register::None,
                Register::N(n) if n < mark.numbers && self.is_local(result) => {
                    let d = self.new_number();
                    self.emit(Op::CopyN { d, s: n });
                    Register::N(d)
                }
                Register::V(v) if v < mark.values && self.is_local(result) => {
                    let d = self.new_value();
                    self.emit(Op::Copy { d, s: v });
                    Register::V(d)
                }
                other => other,
            };
            self.run_defers(0);
            kept
        };
        let result = match result {
            // Both the changed `self` and the result go back.
            Register::V(0) if self.chunk.inout && self.is_local(result) => {
                let d = self.new_value();
                self.emit(Op::Copy { d, s: 0 });
                Register::V(d)
            }
            other => other,
        };
        self.emit(match result {
            Register::None => Op::Ret,
            Register::N(s) => Op::RetN { s },
            Register::V(s) => Op::RetV { s },
        });
    }

    fn is_local(&self, register: Register) -> bool {
        self.registers.iter().any(|r| *r == register)
    }

    /// How many of the active `defer`s of a `mount` stand directly in its body.
    fn own_defers(&self) -> usize {
        self.defers
            .iter()
            .take_while(|d| self.in_mount(**d))
            .count()
    }

    fn in_mount(&self, defer: u32) -> bool {
        let code: *const Expr = self.every_defer[defer as usize].code;
        self.mount_defers.iter().any(|d| std::ptr::eq(*d, code))
    }

    /// Where a `defer` and all that run after it are for a call that is cancelled.
    fn cleanup(&mut self, defer: u32) -> Label {
        if let Some(label) = self.every_defer[defer as usize].cleanup {
            return label;
        }
        let label = self.label();
        self.every_defer[defer as usize].cleanup = Some(label);
        label
    }

    /// Emits what runs when the call is cancelled.
    pub(super) fn cleanups(&mut self) {
        for (pc, last) in std::mem::take(&mut self.waits) {
            let label = self.cleanup(last);
            self.chunk.cleanups.push((pc, label.0));
        }
        // Those that run later were made earlier, so going from the last to the first finds all of them.
        for defer in (0..self.every_defer.len() as u32).rev() {
            let Some(label) = self.every_defer[defer as usize].cleanup else {
                continue;
            };
            self.place(label);
            let code = self.every_defer[defer as usize].code;
            self.defers.clear();
            self.top = self.above_locals;
            self.run(code);
            match self.every_defer[defer as usize].next {
                Some(after) => {
                    let cleanup = self.cleanup(after).0;
                    self.emit(Op::Keep { cleanup });
                }
                None => self.emit(Op::Cleaned),
            }
        }
    }
}
