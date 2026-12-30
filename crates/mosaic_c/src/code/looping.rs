//! Statements, and loops.

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Const, Expr, ExprKind, FuncBody, Iter, LocalId, Pattern, PatternVar, Place, PlaceRoot, Program,
    Quantifier, Stmt, StmtKind, TyId, TypeTable,
};

use super::args::Want;
use super::branch::{Test, tests_of};
use super::flow::AWAITS;
use super::parts::Part;
use super::value::{Fx, Own, Val, bit, in_macro};
use super::{Dest, End, Fun, Key, Scope, Var};
use crate::types::layout::{Repr, int_name};

/// What each item of a loop is called.
#[derive(Clone, Copy)]
enum Names<'p> {
    Of(&'p Pattern),
    One(LocalId),
}

impl Names<'_> {
    /// The local that is the whole item.
    fn direct(self) -> Option<LocalId> {
        match self {
            Self::One(id) => Some(id),
            Self::Of(Pattern::Bind(PatternVar::Local(id))) => Some(*id),
            Self::Of(_) => None,
        }
    }
}

impl<'p> Fun<'_, 'p> {
    pub(crate) fn stmts(&mut self, stmts: &'p [Stmt]) {
        for stmt in stmts {
            if self.is_dead {
                return;
            }
            let span = std::mem::replace(&mut self.span, stmt.span);
            self.statement(stmt);
            self.span = span;
        }
    }

    fn statement(&mut self, stmt: &'p Stmt) {
        match &stmt.kind {
            StmtKind::Let(id, e) => self.let_(*id, e),
            StmtKind::LetPattern(pattern, e, or_else) => {
                // What the names point to stays until the block ends.
                let val = self.scrutinee(e);
                if self.is_dead {
                    return;
                }
                let mut names = Vec::new();
                let cond = self.matches(&val, e.ty, pattern, &mut names);
                if let Some(or_else) = or_else
                    && cond.text != "true"
                {
                    let alive = self.alive();
                    let ((), aside) = self.inside(|f| f.eval_to(or_else, &Dest::None));
                    self.set_alive(&alive);
                    let not = self.not(&cond);
                    self.braces(&format!("if ({})", not.text), &aside);
                }
                self.bind_all(names, Some((&val, e.ty, pattern)));
            }
            StmtKind::Assign(place, e) => self.assign(place, e),
            StmtKind::AssignOp(op, place, e) => self.assign_op(*op, place, e, stmt),
            StmtKind::Expr(e) if self.starts_quietly(e) => {}
            StmtKind::Expr(e) => self.eval_to(e, &Dest::None),
            StmtKind::Return(value) => match value {
                Some(value) => self.eval_to(value, &Dest::Return),
                None => self.return_value(Val::constant("0", Own::Plain)),
            },
            StmtKind::Break => self.jump("break"),
            StmtKind::Continue => self.jump("continue"),
            StmtKind::While(cond, body) => self.while_(cond, body),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => match iter {
                Iter::Value(of) => self.each(pattern, of, body),
                Iter::Range {
                    start,
                    end,
                    exclusive,
                } => self.range(pattern, start, end, *exclusive, body),
            },
            StmtKind::Defer(body) => {
                if let Some(scope) = self.scopes.last_mut() {
                    scope.ends.push(End::Defer(body));
                }
            }
            StmtKind::Expect(e) => self.expect(e),
        }
    }

    fn let_(&mut self, id: LocalId, e: &'p Expr) {
        if self.flow.reads(id) == 0 && !self.flow.is_changed(id) {
            self.eval_to(e, &Dest::None);
            return;
        }
        if self.lend(id, e) {
            return;
        }
        let ty = self.locals[id].ty;
        self.enter();
        let val = self.expr(e);
        if self.is_dead {
            self.leave();
            return;
        }
        // The value of a block is in a variable already: that one gets the name.
        let val = match val.own {
            // What the local points to must stay as long as the local.
            Own::Slot(slot) if self.is_mine(slot) => self.owned(val, ty),
            _ => val,
        };
        let count = self.scopes.last().map_or(0, |s| s.ends.len());
        let borrows = val.own == Own::Lent
            && self.uses.local(id).borrows
            && !self.choices.no_borrow.contains(&id);
        if count > 0 && borrows {
            // It borrows from a temporary: that ends with the block.
            let scope = self.scopes.pop().unwrap_or_default();
            if let Some(around) = self.scopes.last_mut() {
                around.ends.extend(scope.ends);
            }
            self.bind(id, val, ty);
            return;
        }
        self.bind(id, val, ty);
        // The local belongs to the block, and not to this statement.
        let own = self.vars[id].as_ref().and_then(|v| v.slot);
        let scope = self.scopes.last_mut();
        let moved = own.is_some_and(|slot| {
            scope.is_some_and(|s| match s.ends.last() {
                Some(End::Slot(last)) if *last == slot => s.ends.pop().is_some(),
                _ => false,
            })
        });
        self.leave();
        if let (true, Some(slot)) = (moved, own)
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.ends.push(End::Slot(slot));
        }
    }

    /// Whether a slot ends with the innermost scope.
    fn is_mine(&self, slot: usize) -> bool {
        self.scopes.last().is_some_and(|s| {
            s.ends
                .iter()
                .any(|e| matches!(e, End::Slot(s) if *s == slot))
        })
    }

    // Loops --------------------------------------------------------------------------------------------------------------

    fn jump(&mut self, word: &str) {
        if let Some(depth) = self.scopes.iter().rposition(|s| s.loops.is_some()) {
            self.end_until(depth);
        }
        // A `defer` can have read or written what the loop shares with what is around it.
        self.same_as_before_loop();
        self.line(&format!("{word};"));
        self.is_dead = true;
    }

    /// Translates the body of a loop, one level in. `start` writes what stands in front of it.
    fn loop_body(
        &mut self,
        waits: bool,
        start: impl FnOnce(&mut Self),
        body: impl FnOnce(&mut Self),
    ) -> super::Aside {
        if waits {
            // What was there before the loop can be used after a wait of the round before.
            self.waits += 1;
        }
        let alive = self.alive();
        let look = std::mem::take(&mut self.look);
        let count = matches!(look, Look::First | Look::Last).then(|| {
            let left = self.temp().0;
            self.declared += 1;
            self.line(&format!("uint32_t {left} = {ROUNDS};"));
            format!("if (MOS_UNLIKELY(!--{left})) {{ {left} = {ROUNDS}; MOS_LOOK(); }}")
        });
        let ((), aside) = self.inside(|f| {
            f.scopes.push(Scope {
                loops: Some(alive.clone()),
                ..Scope::default()
            });
            if look == Look::Always {
                f.line("MOS_LOOK();");
            }
            if let (Look::First, Some(count)) = (look, &count) {
                f.line(count);
            }
            start(f);
            body(f);
            f.leave();
            if let (Look::Last, Some(count), false) = (look, &count, f.is_dead) {
                f.line(count);
            }
            // The scope of the loop is gone, but the check needs its state.
            if !f.is_dead {
                f.scopes.push(Scope {
                    loops: Some(alive.clone()),
                    ..Scope::default()
                });
                f.same_as_before_loop();
                f.scopes.pop();
            }
        });
        self.set_alive(&alive);
        if waits {
            self.waits += 1;
        }
        super::Aside {
            is_dead: false,
            ..aside
        }
    }

    fn while_(&mut self, cond: &'p Expr, body: &'p Expr) {
        let waits = (self.flow.get(cond) | self.flow.get(body)) & AWAITS != 0;
        let mut tests = Vec::new();
        tests_of(cond, &mut tests);
        let is_plain = tests.iter().all(|t| matches!(t, Test::Plain(_)));
        let endless =
            matches!(cond.kind, ExprKind::Const(Const::Bool(true))) && !super::flow::breaks(body);
        if waits {
            self.waits += 1;
        }
        let opened = self.open(&[cond, body], waits, &[]);
        self.while_opened(cond, body, tests, is_plain, waits);
        self.close(opened);
        self.is_dead = endless;
    }

    fn while_opened(
        &mut self,
        cond: &'p Expr,
        body: &'p Expr,
        tests: Vec<Test<'p>>,
        is_plain: bool,
        waits: bool,
    ) {
        // Nobody knows how many rounds it has.
        let look = if waits || takes_long(self.cx.program, cond) {
            self.look_always()
        } else {
            self.look_in(body)
        };
        if is_plain && !waits {
            let alive = self.alive();
            let (test, aside) =
                self.inside(|f| f.complete(TypeTable::BOOL, |f| f.wanted(cond, Want::Lent)));
            self.look = look;
            if aside.is_empty() && !aside.is_dead {
                self.set_alive(&alive);
                let body = self.loop_body(false, |_| {}, |f| f.eval_to(body, &Dest::None));
                self.fx = self.fx.and(test.fx).and(body.fx);
                self.braces_of_loop(&format!("while ({})", test.text), &body);
                return;
            }
            self.set_alive(&alive);
            let body = self.loop_body(
                false,
                |f| {
                    f.put(&aside);
                    let not = f.not(&test);
                    f.line(&format!("if ({}) break;", not.text));
                },
                |f| f.eval_to(body, &Dest::None),
            );
            self.braces_of_loop("while (true)", &body);
            return;
        }
        let alive = self.alive();
        let ((), aside) = self.inside(|f| {
            f.scopes.push(Scope {
                loops: Some(alive.clone()),
                ..Scope::default()
            });
            if look != Look::Never {
                f.line("MOS_LOOK();");
            }
            f.choose(
                tests,
                Box::new(|f| f.eval_to(body, &Dest::None)),
                Some(Box::new(|f| f.jump("break"))),
            );
            f.same_as_before_loop();
            f.leave();
        });
        self.set_alive(&alive);
        if waits {
            self.waits += 1;
        }
        self.braces_of_loop(
            "while (true)",
            &super::Aside {
                is_dead: false,
                ..aside
            },
        );
    }

    fn look_always(&self) -> Look {
        if self.looks {
            Look::Always
        } else {
            Look::Never
        }
    }

    /// How a loop with this body looks if nobody knows how many rounds it has.
    fn look_in(&self, body: &Expr) -> Look {
        if !self.looks || takes_long(self.cx.program, body) {
            self.look_always()
        } else if super::flow::continues(body) {
            Look::First
        } else {
            Look::Last
        }
    }

    fn braces_of_loop(&mut self, head: &str, body: &super::Aside) {
        if body.is_empty() {
            self.line(&format!("{head} {{}}"));
            return;
        }
        self.braces(head, body);
    }

    /// `for i in a..b`
    fn range(
        &mut self,
        pattern: &'p Pattern,
        start: &'p Expr,
        end: &'p Expr,
        exclusive: bool,
        body: &'p Expr,
    ) {
        self.enter();
        let waits = self.flow.awaits(body);
        let vals = self.operands(&[(start, Want::Lent), (end, Want::Lent)]);
        if self.is_dead {
            self.leave();
            return;
        }
        let Repr::Int(int) = self.cx.layouts.get(start.ty).repr else {
            self.problem(start.span, "a range of something else than integers");
            self.leave();
            return;
        };
        let local = match pattern {
            Pattern::Bind(PatternVar::Local(id)) if self.flow.reads(*id) > 0 => Some(*id),
            _ => None,
        };
        let (from, to) = (&vals[0], &vals[1]);
        let fx = from.fx.and(to.fx);
        let greatest = self
            .cx
            .proofs
            .range(end)
            .map_or(int.range().1, |r| r.greatest);
        let (name, key) = match local {
            Some(id) => (self.local_name(id), Key::Local(id)),
            None => self.temp(),
        };
        let limit = self.temp();
        let c_type = int_name(int);
        // The end stays as it was, whatever the body does.
        let is_fixed = to.is_apart()
            || (to.is_place
                && !to.fx.sees
                && to.fx.reads & self.changing == 0
                && !to.text.contains(['(', '>', '.']));
        if waits {
            self.learned.framed.extend([key, limit.1]);
        }
        let plan = if waits {
            None
        } else {
            self.plan(local, [start, end], exclusive, body)
        };
        let wanted = plan.as_ref().map_or(Vec::new(), super::sure::Plan::lists);
        let opened = self.open(&[body], waits, &wanted);
        self.look = match self.look_in(body) {
            // At most 2^31 short rounds. The C compiler can do several at once, which it couldn't if they were counted.
            Look::First | Look::Last if int.bits() < 64 => Look::Never,
            Look::First | Look::Last if waits => Look::Always,
            look => look,
        };
        let write = |f: &mut Self| {
            if exclusive || greatest < int.range().1 {
                let (place, head) = f.declare(&name, key, c_type);
                let (end, start) = f.limit(&limit, c_type, to, is_fixed);
                f.set_loop_var(local, &place);
                let aside = f.loop_body(waits, |_| {}, |f: &mut Self| f.eval_to(body, &Dest::None));
                f.fx = f.fx.and(fx);
                let less = if exclusive { "<" } else { "<=" };
                f.braces_of_loop(
                    &format!(
                        "for ({head}{place} = {}{start}; {place} {less} {end}; {place}++)",
                        from.text
                    ),
                    &aside,
                );
            } else if int.bits() < 64 {
                // The counter goes one beyond the greatest number.
                let counter = f.temp();
                if waits {
                    f.learned.framed.insert(counter.1);
                }
                let (count, head) = f.declare(&counter.0, counter.1, "int64_t");
                let (end, start) = f.limit(&limit, "int64_t", to, is_fixed);
                let (place, own_head) = f.declare(&name, key, c_type);
                f.set_loop_var(local, &place);
                let set = |f: &mut Self| {
                    if local.is_some() {
                        f.declared += 1;
                        f.line(&format!("{own_head}{place} = ({c_type}){count};"));
                    }
                };
                let aside = f.loop_body(waits, set, |f: &mut Self| f.eval_to(body, &Dest::None));
                f.fx = f.fx.and(fx);
                f.braces_of_loop(
                    &format!(
                        "for ({head}{count} = {}{start}; {count} <= {end}; {count}++)",
                        from.text
                    ),
                    &aside,
                );
            } else {
                let goes_on = f.temp();
                if waits {
                    f.learned.framed.insert(goes_on.1);
                }
                let (place, head) = f.declare(&name, key, c_type);
                let (end, start) = f.limit(&limit, c_type, to, is_fixed);
                let (more, _) = f.declare(&goes_on.0, goes_on.1, "bool");
                f.set_loop_var(local, &place);
                f.stmt(&format!("{head}{place} = {}{start}", from.text), fx);
                let aside = f.loop_body(waits, |_| {}, |f: &mut Self| f.eval_to(body, &Dest::None));
                let head = if more.starts_with("f->") { "" } else { "bool " };
                f.braces_of_loop(&format!("for ({head}{more} = {place} <= {end}; {more}; {more} = {place} < {end}, {place} += {more})"), &aside);
            }
        };
        match plan {
            Some(plan) => self.with_plan(plan, write),
            None => write(self),
        }
        self.close(opened);
        self.leave();
    }

    /// The end of a range: its text, and what declares it behind the counter.
    fn limit(
        &mut self,
        limit: &(String, Key),
        c_type: &str,
        to: &Val,
        is_fixed: bool,
    ) -> (String, String) {
        if is_fixed {
            return (to.text.clone(), String::new());
        }
        let (place, _) = self.declare(&limit.0, limit.1, c_type);
        let start = format!(", {place} = {}", to.text);
        (place, start)
    }

    fn set_loop_var(&mut self, local: Option<LocalId>, place: &str) {
        if let Some(id) = local {
            // Rounds after a wait count from the start of the loop.
            let born = self.waits + 1;
            self.vars[id] = Some(Var {
                place: place.to_owned(),
                slot: None,
                born,
                is_pointer: false,
                is_static: false,
            });
        }
    }

    /// `for x in xs`
    fn each(&mut self, pattern: &'p Pattern, of: &'p Expr, body: &'p Expr) {
        if let Some((place, call)) = self.appended(pattern, of, body) {
            self.enter();
            let val = self.intrinsic_mut("list.append", place, std::slice::from_ref(of), call);
            if !self.is_dead {
                self.forget(val, call.ty);
            }
            self.leave();
            return;
        }
        // The characters of a text are read one after the other, without making a list of them.
        let of = match &of.kind {
            ExprKind::Call(func, _, args) if self.cx.is_intrinsic(*func, "string.chars") => {
                &args[0]
            }
            _ => of,
        };
        self.enter();
        let waits = self.flow.awaits(body);
        let known = self.lent_part(of);
        let cut = if waits { None } else { self.cut(of) };
        let held = if waits { None } else { self.held_flat(of) };
        let mut part = None;
        let source = if let Some(known) = known {
            part.insert(known).from.clone()
        } else if let Some(ty) = held {
            let val = self.held_place(of);
            if self.is_dead {
                self.leave();
                return;
            }
            let keeps = self.can_change(&val, of, body);
            part.insert(self.held_part(val, ty, keeps)).from.clone()
        } else {
            let vals = match &cut {
                Some(cut) => self.cut_values(cut),
                None => vec![self.expr(of)],
            };
            if self.is_dead {
                self.leave();
                return;
            }
            let list = cut.as_ref().map_or(of, |cut| cut[0]);
            let keeps = waits || self.can_change(&vals[0], list, body);
            if cut.is_some() {
                let name = self.temp().0;
                let made = self.make_part(vals, list, keeps, &name);
                part.insert(made).from.clone()
            } else {
                let val = vals.into_iter().next().expect("the list");
                self.source(val, of.ty, keeps, waits)
            }
        };
        let layout = self.cx.layouts.get(of.ty);
        let opened = self.open(&[body], waits, &[]);
        self.look = match self.look_in(body) {
            Look::Always => Look::Always,
            _ => Look::Never, // no more short rounds than there are items
        };
        let (names, run) = (Names::Of(pattern), |f: &mut Self| {
            f.eval_to(body, &Dest::None)
        });
        match layout.repr {
            Repr::List(item) => {
                self.each_item(names, (&source, part.as_ref()), item, run, waits);
            }
            Repr::Str => self.each_char(pattern, &source, run, waits),
            Repr::Set(item) => self.each_entry(names, &source, of, (item, None), run, waits),
            Repr::Map(key, value) => {
                self.each_entry(names, &source, of, (key, Some(value)), run, waits)
            }
            _ => self.problem(of.span, "a loop over something else than a collection"),
        }
        self.close(opened);
        self.leave();
    }

    /// The list that gets all items of another one, for `for x in xs { list.push(x) }`: they can be copied at once.
    fn appended(
        &self,
        pattern: &Pattern,
        of: &'p Expr,
        body: &'p Expr,
    ) -> Option<(&'p Place, &'p Expr)> {
        let Pattern::Bind(PatternVar::Local(item)) = pattern else {
            return None;
        };
        let call = match &body.kind {
            ExprKind::Block(stmts, None) => match &stmts[..] {
                [
                    Stmt {
                        kind: StmtKind::Expr(call),
                        ..
                    },
                ] => call,
                _ => return None,
            },
            _ => body,
        };
        let ExprKind::CallMut(func, _, place, args) = &call.kind else {
            return None;
        };
        let layouts = &self.cx.layouts;
        let is_push = self.cx.is_intrinsic(*func, "list.push")
            && matches!(&args[..], [Expr { kind: ExprKind::Local(id), .. }] if id == item)
            && matches!(place.root, PlaceRoot::Local(_))
            && place.path.is_empty();
        let is_same = matches!(layouts.get(of.ty).repr, Repr::List(_))
            && layouts.base(of.ty) == layouts.base(place.ty)
            && !layouts.is_held(of.ty)
            && !layouts.is_held(place.ty);
        // Those that the loop reads without making a list.
        let is_part = self.lent_part(of).is_some()
            || self.held_flat(of).is_some()
            || self.cut(of).is_some()
            || matches!(&of.kind, ExprKind::Call(func, ..) if self.cx.is_intrinsic(*func, "string.chars"));
        (is_push && is_same && !is_part).then_some((place, call))
    }

    /// What a loop goes through, as a place that stays as it is. `keeps`: something may change where it comes from.
    pub(super) fn source(&mut self, val: Val, ty: TyId, keeps: bool, waits: bool) -> Val {
        match val.own {
            Own::Given | Own::Slot(_) => self.hold(val, ty, waits),
            Own::Lent if keeps => self.hold(val, ty, waits),
            // After a wait, only what is in the frame is still there: also a list that never changes, once a variable has it.
            _ if val.is_apart()
                || (!waits && val.is_place && !val.fx.is_active() && !val.text.contains('(')) =>
            {
                val
            }
            _ => self.spill_as(val, ty, waits),
        }
    }

    /// `forall x in xs where c { p }` and `exists`. They are pure, so nothing changes while they run.
    pub(crate) fn quantifier(&mut self, q: &'p Quantifier) -> Val {
        self.enter();
        let held = self.held_flat(&q.domain);
        let val = match held {
            Some(_) => self.held_place(&q.domain),
            None => self.expr(&q.domain),
        };
        if self.is_dead {
            self.leave();
            return val;
        }
        let mut part = None;
        let source = match held {
            Some(ty) => part.insert(self.held_part(val, ty, false)).from.clone(),
            None => self.source(val, q.domain.ty, false, false),
        };
        let (found, _) = self.temp();
        self.declared += 1;
        self.line(&format!("bool {found} = {};", !q.exists));
        self.rounds(q, &q.names, (&source, part.as_ref()), &found);
        self.settle(Val::place(found, Own::Plain, Fx::NONE), TypeTable::BOOL)
    }

    /// One loop for each name, the first outside.
    fn rounds(
        &mut self,
        q: &'p Quantifier,
        names: &'p [LocalId],
        (source, part): (&Val, Option<&Part>),
        found: &str,
    ) {
        let Some((name, inner)) = names.split_first() else {
            return;
        };
        let is_known = if q.exists {
            found.to_owned()
        } else {
            format!("!{found}")
        };
        let run = |f: &mut Self| {
            if !inner.is_empty() {
                f.rounds(q, inner, (source, part), found);
                f.line(&format!("if ({is_known}) break;"));
                return;
            }
            let mut tests = Vec::new();
            if let Some(filter) = &q.filter {
                tests_of(filter, &mut tests);
            }
            let stop = |f: &mut Self| {
                f.line(&format!("{found} = {};", q.exists));
                f.jump("break");
            };
            if q.exists {
                tests_of(&q.body, &mut tests);
                f.choose(tests, Box::new(stop), None);
            } else {
                let mut wanted = Vec::new();
                tests_of(&q.body, &mut wanted);
                f.choose(
                    tests,
                    Box::new(move |f| f.choose(wanted, Box::new(|_| {}), Some(Box::new(stop)))),
                    None,
                );
            }
        };
        match self.cx.layouts.get(q.domain.ty).repr {
            Repr::List(item) => {
                self.each_item(Names::One(*name), (source, part), item, run, false);
            }
            Repr::Set(item) => self.each_entry(
                Names::One(*name),
                source,
                &q.domain,
                (item, None),
                run,
                false,
            ),
            _ => self.problem(
                q.domain.span,
                "a quantifier over something else than a list or a set",
            ),
        }
    }

    /// Whether the body of a loop can change the place that is gone through.
    fn can_change(&self, val: &Val, of: &Expr, body: &Expr) -> bool {
        if val.own != Own::Lent && val.own != Own::Plain {
            return false;
        }
        let changes = self.uses.changes(body);
        if changes.is_nothing() {
            return false;
        }
        if val.fx.sees {
            return true;
        }
        let mut locals = Locals(Vec::new());
        locals.expr(of);
        locals
            .0
            .iter()
            .any(|id| self.flow.is_changed(*id) && changes.local(*id))
    }

    fn each_item(
        &mut self,
        names: Names<'p>,
        (source, part): (&Val, Option<&Part>),
        item: TyId,
        body: impl FnOnce(&mut Self),
        waits: bool,
    ) {
        let c_type = self.cx.ty(&mut self.needs, item).to_owned();
        let own = if self.cx.layouts.get(item).counted {
            if source.own == Own::Static {
                Own::Static
            } else {
                Own::Lent
            }
        } else {
            Own::Plain
        };
        let direct = names.direct();
        if waits {
            let (index, key) = self.temp();
            self.learned.framed.insert(key);
            let (place, _) = self.declare(&index, key, "uint32_t");
            let list = source.at(super::value::prec::ONE);
            let val = Val::place(
                format!("{list}->at[{place}]"),
                own,
                Fx {
                    sees: false,
                    ..source.fx
                },
            );
            // The list can move from the stack to the frame, but its items stay.
            let aside = self.loop_body(true, |f| f.bind_names(names, val, item), body);
            self.braces_of_loop(
                &format!("for ({place} = 0; {place} < {list}->head.count; {place}++)"),
                &aside,
            );
            return;
        }
        let name = match direct {
            Some(id) => self.local_name(id),
            None => self.temp().0,
        };
        let val = Val::place(format!("*{name}"), own, source.fx);
        if let Some(id) = direct {
            self.vars[id] = Some(Var {
                place: val.text.clone(),
                slot: None,
                born: self.waits,
                is_pointer: true,
                is_static: own == Own::Static,
            });
        }
        let aside = self.loop_body(
            false,
            |f| {
                if direct.is_none() {
                    f.bind_names(names, val, item)
                }
            },
            body,
        );
        self.fx = self.fx.and(source.fx);
        let head = match part {
            Some(part) => format!(
                "MOS_EACH_OF({c_type}, {name}, {}, {})",
                in_macro(&part.first),
                part.count
            ),
            None => format!("MOS_EACH({c_type}, {name}, {})", in_macro(&source.text)),
        };
        self.braces_of_loop(&head, &aside);
    }

    fn bind_names(&mut self, names: Names<'p>, val: Val, ty: TyId) {
        match names {
            Names::Of(pattern) => self.bind_pattern(pattern, val, ty),
            Names::One(id) if self.flow.reads(id) > 0 => self.bind(id, val, ty),
            Names::One(_) => {}
        }
    }

    /// Gives the names of a pattern that always matches.
    fn bind_pattern(&mut self, pattern: &'p Pattern, val: Val, ty: TyId) {
        let mut names = Vec::new();
        self.matches(&val, ty, pattern, &mut names);
        self.bind_all(names, None);
    }

    fn each_char(
        &mut self,
        pattern: &'p Pattern,
        source: &Val,
        body: impl FnOnce(&mut Self),
        waits: bool,
    ) {
        let ((at, at_key), (end, end_key)) = (self.temp(), self.temp());
        let text = source.at(super::value::prec::ONE);
        if waits {
            self.learned.framed.extend([at_key, end_key]);
        }
        let (at, at_head) = self.declare(&at, at_key, "const char *");
        let (end, _) = self.declare(&end, end_key, "const char *");
        let aside = self.loop_body(
            waits,
            |f| match pattern {
                Pattern::Bind(PatternVar::Local(id)) if f.flow.reads(*id) > 0 => {
                    let val = Val::one(
                        format!("mos_char_next(&{at})"),
                        Fx {
                            acts: true,
                            ..Fx::NONE
                        },
                    );
                    f.bind(*id, val, TypeTable::CHAR);
                }
                _ => f.line(&format!("mos_char_next(&{at});")),
            },
            body,
        );
        let head = if at_head.is_empty() {
            format!("for ({at} = {text}->text, {end} = {at} + {text}->bytes; {at} < {end};)")
        } else {
            format!(
                "for ({at_head}{at} = {text}->text, *{end} = {at} + {text}->bytes; {at} < {end};)"
            )
        };
        self.fx = self.fx.and(source.fx);
        self.braces_of_loop(&head, &aside);
    }

    fn each_entry(
        &mut self,
        names: Names<'p>,
        source: &Val,
        from: &Expr,
        of: (TyId, Option<TyId>),
        body: impl FnOnce(&mut Self),
        waits: bool,
    ) {
        let name = self.cx.ty(&mut self.needs, from.ty).to_owned();
        let (entry, key) = self.temp();
        let map = source.at(super::value::prec::ONE);
        let place = if waits {
            self.learned.framed.insert(key);
            let (index, _) = self.declare(&entry, key, "uint32_t");
            format!("{map}->at[{index}].")
        } else {
            format!("{entry}->")
        };
        let part = |f: &Self, ty: TyId, field: &str| {
            let own = if f.cx.layouts.get(ty).counted {
                if source.own == Own::Static {
                    Own::Static
                } else {
                    Own::Lent
                }
            } else {
                Own::Plain
            };
            Val::place(format!("{place}{field}"), own, source.fx)
        };
        let key_val = part(self, of.0, "key");
        let value_val = of.1.map(|value| (part(self, value, "value"), value));
        let aside = self.loop_body(
            waits,
            |f| {
                if waits {
                    f.line(&format!("if (!{place}hash) continue;"));
                }
                match (names, value_val) {
                    (_, None) => f.bind_names(names, key_val, of.0),
                    (Names::Of(Pattern::Tuple(parts)), Some((value_val, value)))
                        if parts.len() == 2 =>
                    {
                        f.bind_pattern(&parts[0], key_val, of.0);
                        f.bind_pattern(&parts[1], value_val, value);
                    }
                    (Names::Of(Pattern::Any), _) => {}
                    (_, Some((value_val, value))) => {
                        // The pair as one value.
                        let Some(id) = names.direct() else {
                            return f.problem(from.span, "a pattern for a pair");
                        };
                        let pair = f.locals[id].ty;
                        let (k, v) = (f.owned(key_val, of.0), f.owned(value_val, value));
                        let c_type = f.cx.ty(&mut f.needs, pair).to_owned();
                        let own = if f.cx.layouts.get(pair).counted {
                            Own::Given
                        } else {
                            Own::Plain
                        };
                        let val = Val {
                            is_place: true,
                            ..Val::one(
                                format!("({c_type}){{{}, {}}}", k.text, v.text),
                                k.fx.and(v.fx),
                            )
                            .owned_by(own)
                        };
                        let val = f.looked_at(val, pair, false);
                        f.bind_names(names, val, pair);
                    }
                }
            },
            body,
        );
        self.fx = self.fx.and(source.fx);
        if waits {
            let index = &place[map.len() + 5..place.len() - 2];
            self.braces_of_loop(
                &format!("for ({index} = 0; {index} < {map}->head.used; {index}++)"),
                &aside,
            );
        } else {
            let aside = super::Aside {
                declares: true,
                ..aside
            };
            self.braces_of_loop(
                &format!("MOS_ENTRIES({name}, {entry}, {})", in_macro(&source.text)),
                &aside,
            );
        }
    }
}

/// How a loop of a work looks whether anybody still waits for that.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Look {
    #[default]
    Never,
    /// In each round.
    Always,
    /// Once in `ROUNDS` rounds, which are counted at their beginning. For short ones, looking each time costs up to 10 %.
    First,
    /// The same, counted at their end. It is cheaper, but a `continue` would leave it out.
    Last,
}
const ROUNDS: u32 = 1024;

/// Whether a round of a loop can take long: it has a loop in it, or calls something.
fn takes_long(program: &Program, body: &Expr) -> bool {
    struct Search<'p>(&'p Program, bool);
    impl Visitor for Search<'_> {
        fn expr(&mut self, e: &Expr) {
            self.1 |= match &e.kind {
                ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => {
                    match &self.0.funcs[*func].body {
                        FuncBody::Intrinsic(name) => {
                            let name = name.as_str();
                            let is_short = ["int", "uint", "float", "char.", "color."];
                            let is_short = is_short.iter().any(|start| name.starts_with(start));
                            !is_short && !matches!(name, "list.at" | "list.count" | "list.push")
                        }
                        _ => true,
                    }
                }
                ExprKind::CallValue(..) => true,
                _ => false,
            };
            if !self.1 {
                read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &Stmt) {
            self.1 |= matches!(s.kind, StmtKind::While(..) | StmtKind::For { .. });
            if !self.1 {
                read::walk_stmt(self, s);
            }
        }
    }
    let mut search = Search(program, false);
    search.expr(body);
    search.1
}

/// The locals that an expression reads.
struct Locals(Vec<LocalId>);

impl Visitor for Locals {
    fn expr(&mut self, e: &Expr) {
        read::walk_expr(self, e);
    }
    fn local(&mut self, id: &LocalId) {
        self.0.push(*id);
    }
}

/// The bits of all locals that change.
pub(crate) fn changing(flow: &super::Flow, count: usize) -> u64 {
    (0..count)
        .map(|i| LocalId(i as u32))
        .filter(|id| flow.is_changed(*id))
        .fold(0, |bits, id| bits | bit(id))
}
