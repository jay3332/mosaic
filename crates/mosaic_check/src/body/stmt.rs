//! Statements.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, Iter, Stmt, StmtKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, PatternKind};

use super::assigned::Assigned;
use super::control::to_type;
use super::pattern::{Lowered, Role};
use super::{Body, LocalName, Part, Ret, VarKind};
use crate::effects::EffectKind;
use crate::refine::Facts;

impl<'a> Body<'_, 'a> {
    /// A block whose value nobody uses. Its type is `never` if its end can't be reached, and `void` otherwise.
    pub(super) fn steps(&mut self, block: &'a ast::Block) -> Expr {
        self.scoped(|b| {
            let mut stmts = Vec::new();
            let leaves = b.statements(&block.stmts, &mut stmts);
            b.after_defers(block);
            let ty = if leaves.is_some() {
                TypeTable::NEVER
            } else {
                TypeTable::VOID
            };
            if stmts.is_empty() && ty == TypeTable::VOID {
                return b.void(block.span);
            }
            if let [
                Stmt {
                    kind: StmtKind::Expr(only),
                    ..
                },
            ] = &stmts[..]
                && only.ty == ty
                && let Some(Stmt {
                    kind: StmtKind::Expr(only),
                    ..
                }) = stmts.pop()
            {
                return only;
            }
            Expr::new(ExprKind::Block(stmts, None), ty, block.span)
        })
    }

    /// Statements in order. Gives the first one that always leaves, if there is one. What follows it is checked, but not
    /// kept.
    pub(super) fn statements(
        &mut self,
        stmts: &'a [ast::Stmt],
        out: &mut Vec<Stmt>,
    ) -> Option<usize> {
        let reported = self.c.diagnostics.len();
        let mut leaves = None;
        for (i, stmt) in stmts.iter().enumerate() {
            let before = self.c.diagnostics.len();
            if !self.statement(stmt, out) {
                continue;
            }
            if let Some(next) = stmts.get(i + 1) {
                // A `go`, `break` or `return` that can't stand here goes away or changes.
                let said = self.c.diagnostics.get(before..).unwrap_or_default();
                if !said
                    .iter()
                    .any(|d| d.span.at_start() == stmt.span.at_start())
                {
                    self.unreachable(next.span);
                }
                stmts[i + 1..].iter().for_each(|s| self.not_reached(s));
            }
            leaves = Some(i);
            break;
        }
        self.after_guards(stmts, reported);
        leaves
    }

    pub(super) fn unreachable(&mut self, span: Span) {
        self.report(Diagnostic::warning(
            "statement.unreachable",
            span,
            "nothing gets here, because what stands before always leaves",
        ));
    }

    /// Checks a statement that never runs.
    pub(super) fn not_reached(&mut self, stmt: &'a ast::Stmt) {
        self.statement(stmt, &mut Vec::new());
    }

    /// What a block with `defer` changes at its end.
    pub(super) fn after_defers(&mut self, block: &'a ast::Block) {
        let mut assigned = Assigned::default();
        let mut any = false;
        for stmt in &block.stmts {
            if let ast::StmtKind::Defer(e) = &stmt.kind {
                any = true;
                assigned.expr(e, &self.c.mutating);
            }
        }
        if any {
            self.forget_assigned(&assigned);
        }
    }

    /// Checks one statement, and says whether it always leaves.
    fn statement(&mut self, stmt: &'a ast::Stmt, out: &mut Vec<Stmt>) -> bool {
        let span = stmt.span;
        self.c.broken.unit(span);
        match &stmt.kind {
            ast::StmtKind::Let {
                mutable,
                pattern,
                ty,
                value,
                or_else,
            } => {
                let kind = if *mutable { VarKind::Var } else { VarKind::Let };
                let ty = ty.as_ref().map(|t| {
                    let written = self.written(t);
                    if matches!(written, TypeTable::VOID | TypeTable::NEVER) {
                        self.c.no_value(t.span, written, "a name");
                        return TypeTable::ERROR;
                    }
                    written
                });
                let found = match or_else {
                    Some(block) => self.let_else(pattern, ty, value, block, kind, span),
                    None => self.let_(pattern, ty, value, kind, span),
                };
                let (stmt, leaves) = found;
                out.push(stmt);
                leaves
            }
            ast::StmtKind::Assign { target, op, value } => {
                out.extend(self.assign(target, *op, value, span));
                false
            }
            ast::StmtKind::Expr(e) => {
                let value = self.expression_statement(e);
                let leaves = value.ty == TypeTable::NEVER;
                out.push(Stmt {
                    kind: StmtKind::Expr(value),
                    span,
                });
                leaves
            }
            ast::StmtKind::Return(value) => {
                self.return_(value.as_ref(), span, out);
                true
            }
            ast::StmtKind::Break | ast::StmtKind::Continue => {
                let is_break = matches!(stmt.kind, ast::StmtKind::Break);
                if let Some(last) = self.frame().loops.last_mut() {
                    *last |= is_break;
                    out.push(Stmt {
                        kind: if is_break {
                            StmtKind::Break
                        } else {
                            StmtKind::Continue
                        },
                        span,
                    });
                } else {
                    self.no_loop(if is_break { "break" } else { "continue" }, span);
                }
                true
            }
            ast::StmtKind::While(condition, body) => self.while_(condition, body, span, out),
            ast::StmtKind::For {
                pattern,
                iter,
                key,
                body,
            } => {
                self.for_(pattern, iter, key.as_ref(), body, span, out);
                false
            }
            ast::StmtKind::Defer(e) => {
                let value = self.defer(e);
                out.push(Stmt {
                    kind: StmtKind::Defer(value),
                    span,
                });
                false
            }
            ast::StmtKind::Provide { .. } => {
                let word = Span::new(span.file, span.start, span.start + "provide".len() as u32);
                self.report(
                    Diagnostic::error(
                        "view.statement",
                        word,
                        "`provide` is for the views in its block, and there are none here",
                    )
                    .note("code gets a service from its component: `provide` stands around the place where that is shown"),
                );
                false
            }
            ast::StmtKind::Expect(e) => {
                self.expect(e, span, out);
                false
            }
            ast::StmtKind::Go(to) => {
                self.go(*to, span, out);
                true
            }
        }
    }

    // Let

    /// The value of a `let`, which can be a task that was spawned.
    fn bound_value(
        &mut self,
        pattern: &ast::Pattern,
        value: &'a ast::Expr,
        ty: Option<TyId>,
    ) -> Expr {
        if let Some(ty) = ty {
            return self.check(value, ty);
        }
        let mut inner = value;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        match &inner.kind {
            ast::ExprKind::Spawn(_) => self.expr(value, None),
            // Whether the name is for the result or for the task has to be said.
            ast::ExprKind::Call(_) if self.is_waiting() => {
                let outer = std::mem::replace(&mut self.task_ok, true);
                let found = self.expr(inner, None);
                self.task_ok = outer;
                let result = match *self.c.kind(found.ty) {
                    Ty::Task(result) => Some(result),
                    _ => None,
                };
                if result.is_some() && !self.is_hidden_call(inner) {
                    return self.forgotten(found.span, result.map(|ty| (pattern, ty)));
                }
                self.as_value(found, inner)
            }
            _ => self.value(value, None),
        }
    }

    /// The value in `let _ = …`, which nobody looks at. `let _ = store.save()` starts a task that nobody waits for.
    fn unnamed_value(&mut self, pattern: &ast::Pattern, value: &'a ast::Expr) -> Expr {
        let mut inner = value;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if !matches!(inner.kind, ast::ExprKind::Call(_)) {
            return self.bound_value(pattern, value, None);
        }
        let outer = std::mem::replace(&mut self.task_ok, true);
        let found = self.expr(inner, None);
        self.task_ok = outer;
        match self.c.kind(found.ty) {
            Ty::Task(_) => self.start(found),
            _ => self.as_value(found, inner),
        }
    }

    fn let_(
        &mut self,
        pattern: &'a ast::Pattern,
        ty: Option<TyId>,
        value: &'a ast::Expr,
        kind: VarKind,
        span: Span,
    ) -> (Stmt, bool) {
        let value = match pattern.kind {
            PatternKind::Any if ty.is_none() => self.unnamed_value(pattern, value),
            _ => self.bound_value(pattern, value, ty),
        };
        let found = value.ty;
        let stmt = |kind| Stmt { kind, span };
        if let PatternKind::Name(name) = &pattern.kind {
            let name = Ident {
                name: *name,
                span: pattern.span,
            };
            let (var, local) = self.declare(name, ty.unwrap_or(found), kind);
            if ty.is_none() && matches!(value.kind, ExprKind::Const(_)) && found == TypeTable::INT {
                self.vars[var].start = Some(value.span);
            }
            if self.is_changeable(&value) {
                self.vars[var].copy_of = Some(value.span);
            }
            if found == TypeTable::NEVER {
                return (stmt(StmtKind::Expr(value)), true);
            }
            self.has_value(var, &value);
            return (stmt(StmtKind::Let(local, value)), false);
        }
        if let Ty::Task(_) = self.c.kind(found)
            && !matches!(pattern.kind, PatternKind::Any)
        {
            self.report(Diagnostic::error(
                "async.task_value",
                pattern.span,
                "a task only has a name, and no parts",
            ));
            self.pattern(pattern, TypeTable::ERROR, false, Role::Bind(kind));
            return (stmt(StmtKind::Expr(value)), false);
        }
        let Lowered { ir, pat } = self.pattern(pattern, found, false, Role::Bind(kind));
        if found == TypeTable::NEVER {
            return (stmt(StmtKind::Expr(value)), true);
        }
        if matches!(pattern.kind, PatternKind::Any | PatternKind::Error) {
            return (stmt(StmtKind::Expr(value)), false);
        }
        self.must_always_match(pattern, &pat, found, true);
        self.matched(&value, &ir, false);
        (stmt(StmtKind::LetPattern(ir, value, None)), false)
    }

    /// `let p = e else { … }`
    fn let_else(
        &mut self,
        pattern: &'a ast::Pattern,
        ty: Option<TyId>,
        value: &'a ast::Expr,
        block: &'a ast::Block,
        kind: VarKind,
        span: Span,
    ) -> (Stmt, bool) {
        // A written type is that of the name.
        let want = ty.map(|ty| match self.c.kind(ty) {
            Ty::Optional(_) => ty,
            _ => self.c.optional(ty),
        });
        let value_span = value.span;
        let value = match want {
            Some(want) => self.check(value, want),
            None => self.value(value, None),
        };
        let found = value.ty;
        let before = self.flow.fork();
        let otherwise = self.steps(block);
        self.flow.back(before);
        if otherwise.ty != TypeTable::NEVER {
            self.else_continues(block, &otherwise, found, value_span);
        }
        let errors = self.c.diagnostics.len();
        let Lowered { ir, pat } = self.pattern(pattern, found, true, Role::Bind(kind));
        if found == TypeTable::NEVER {
            let kind = StmtKind::Expr(value);
            return (Stmt { kind, span }, true);
        }
        if errors == self.c.diagnostics.len()
            && !self.c.has_error(found)
            && self.c.always_matches(found, &pat)
        {
            let shown = self.show(found);
            let is_optional = matches!(self.c.kind(found), Ty::Optional(_));
            let message = if is_optional {
                "`_` also stands for `none`, so the block after `else` never runs".to_string()
            } else {
                format!("this matches every `{shown}`, so the block after `else` never runs")
            };
            let diagnostic = Diagnostic::error("match.always", pattern.span, message);
            let rest = Span::new(span.file, value_span.end, block.span.end);
            self.report(self.is_never_none(diagnostic, &value, |d| {
                d.fix(FixStatus::Likely, "remove the `else`", rest, "")
            }));
        }
        if let PatternKind::Name(_) = pattern.kind
            && matches!(self.c.kind(found), Ty::Optional(_))
            && let Some((_, LocalName::Var(var))) = self.names.last()
            && self.vars[*var].span == pattern.span
        {
            // `_` would also match `none`.
            let test = self.with_test(value_span, "== none");
            let head = Span::new(span.file, span.start, block.span.start);
            self.vars[*var].instead = Some((head, format!("if {test} ")));
        }
        self.matched(&value, &ir, true);
        let otherwise = if otherwise.ty == TypeTable::NEVER {
            otherwise
        } else {
            Expr::new(ExprKind::Error, TypeTable::NEVER, block.span)
        };
        let kind = StmtKind::LetPattern(ir, value, Some(otherwise));
        (Stmt { kind, span }, false)
    }

    /// `x == none` or `(await f()) != none` for the value at a place.
    pub(super) fn with_test(&self, value: Span, with: &str) -> String {
        let text = self.c.text(value);
        match text.contains(' ') {
            true => format!("({text}) {with}"),
            false => format!("{text} {with}"),
        }
    }

    /// The block of a `let … else` whose end can be reached.
    fn else_continues(&mut self, block: &ast::Block, code: &Expr, found: TyId, value: Span) {
        let end = Span::new(
            block.span.file,
            block.span.end.saturating_sub(1).max(block.span.start),
            block.span.end,
        );
        let mut diagnostic = Diagnostic::error(
            "statement.else_continues",
            end,
            "the block after `else` must leave, because the names before it have no value then",
        );
        // `else { 0 }` is meant as `?? 0`.
        if let [only] = &block.stmts[..]
            && let ast::StmtKind::Expr(e) = &only.kind
            && let Ty::Optional(inner) = *self.c.kind(found)
            && let ExprKind::Block(stmts, _) = &code.kind
            && let [only] = &stmts[..]
            && let StmtKind::Expr(instead) = &only.kind
            && self.fits(instead.ty, inner)
        {
            self.is_meant_as_result(e.span);
            let text = self.c.text(e.span);
            let text = match e.kind {
                ast::ExprKind::Binary(..)
                | ast::ExprKind::If(_)
                | ast::ExprKind::Match(_)
                | ast::ExprKind::Lambda(_) => format!("({text})"),
                _ => text.to_string(),
            };
            let rest = Span::new(value.file, value.end, block.span.end);
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "use this value in place of `none`",
                rest,
                format!(" ?? {text}"),
            );
            self.report(diagnostic);
            return;
        }
        let ret = match &self.frame().ret {
            Ret::Known(ret) => Some(*ret),
            _ => None,
        };
        let word = if !self.frame().loops.is_empty() {
            Some("continue")
        } else if ret == Some(TypeTable::VOID) {
            Some("return")
        } else if ret.is_some_and(|r| matches!(self.c.kind(r), Ty::Optional(_))) {
            Some("return none")
        } else {
            None
        };
        if let Some(word) = word {
            let before = &self.c.project.sources.file(end.file).text[..end.start as usize];
            let space = if before.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("leave with `{word}`"),
                end.at_start(),
                format!("{space}{word} "),
            );
        } else {
            diagnostic = diagnostic.note("`return`, `break`, `continue` and `panic(…)` leave");
        }
        self.report(diagnostic);
    }

    // Expressions

    /// Evaluates an expression whose value, if there is one, isn't used by a place that expects a type. The result can be a
    /// task.
    pub(super) fn run(&mut self, e: &'a ast::Expr) -> Expr {
        match &e.kind {
            ast::ExprKind::If(i) => self.if_statement(i, e.span),
            ast::ExprKind::Match(m) => self.match_statement(m, e.span),
            ast::ExprKind::Block(block) => self.steps(block),
            ast::ExprKind::Paren(inner) => self.run(inner),
            _ => {
                let outer = std::mem::replace(&mut self.task_ok, true);
                let waits = matches!(e.kind, ast::ExprKind::Await(_) | ast::ExprKind::Spawn(_));
                self.statement = waits.then_some(e.span.start);
                let value = self.expr(e, None);
                self.task_ok = outer;
                value
            }
        }
    }

    fn expression_statement(&mut self, e: &'a ast::Expr) -> Expr {
        let mark = self.frame().effects.len();
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let value = self.run(e);
        let is_block = matches!(
            inner.kind,
            ast::ExprKind::If(_) | ast::ExprKind::Match(_) | ast::ExprKind::Block(_)
        );
        if is_block {
            return value;
        }
        if let Ty::Task(result) = *self.c.kind(value.ty) {
            if matches!(value.kind, ExprKind::Spawn(_)) {
                return value;
            }
            if !matches!(value.kind, ExprKind::Local(_)) {
                return self.start_and_forget(value, result);
            }
        }
        self.must_be_used(inner, &value, mark);
        value
    }

    /// The call of an async function stands alone. Its result, of the type given, is lost, and with it whether it has failed.
    fn start_and_forget(&mut self, call: Expr, result: TyId) -> Expr {
        let span = call.span;
        let started = self.start(call);
        if started.ty != TypeTable::ERROR
            && let Some(lost) = self.lost_error(span, result, true)
        {
            self.report(lost);
        }
        started
    }

    /// Starts a task by calling an async function, if nothing around it waits.
    fn start(&mut self, call: Expr) -> Expr {
        if self.is_waiting() {
            return self.forgotten(call.span, None);
        }
        self.effect(EffectKind::Start, call.span);
        call
    }

    /// Whether something around this waits, so that a task isn't started without saying so.
    fn is_waiting(&mut self) -> bool {
        let frame = self.frame();
        frame.must_wait && !frame.in_defer
    }

    /// An async function is called without `await` or `spawn`. A pattern may get its result, which has the type given.
    fn forgotten(&mut self, span: Span, bound: Option<(&ast::Pattern, TyId)>) -> Expr {
        let text = self.c.text(span);
        let name = text.split(['(', '<']).next().unwrap_or(text);
        let mut diagnostic = Diagnostic::error(
            "async.forgotten",
            span,
            format!("`{name}` is `async`, and nothing says whether to wait for it"),
        );
        // Both are effects, which the function may have to say.
        let func = self.func.filter(|func| self.c.must_be_pure(*func));
        let needs = func.and_then(|func| self.c.needs_edit(func, &[]));
        let (wait, run) = match bound {
            Some((_, result)) => (
                format!("wait for its result, a `{}`", self.show(result)),
                "let it run on its own, and wait for it with `await` later",
            ),
            None => (
                "wait until it has ended".to_string(),
                "let it run on its own",
            ),
        };
        // What is awaited later is the task, and what is used otherwise is its result.
        let is_awaited = match bound.map(|(pattern, _)| &pattern.kind) {
            Some(PatternKind::Name(name)) => self.is_awaited_later(*name, span),
            Some(_) => Some(false),
            None => None,
        };
        let fits = [is_awaited != Some(true), is_awaited != Some(false)];
        let ways = [("await ", wait), ("spawn ", run.to_string())];
        for ((word, title), fits) in ways.into_iter().zip(fits) {
            if !fits {
                continue;
            }
            let mut edits = vec![Edit {
                span: span.at_start(),
                text: word.into(),
            }];
            edits.extend(needs.clone());
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
        }
        self.report(diagnostic);
        self.error(span)
    }

    /// Whether a name stands after `await` where it is first used in the rest of the block, as in `await a` and `await (a, b)`. `None`
    /// if nothing uses it.
    fn is_awaited_later(&self, name: Symbol, after: Span) -> Option<bool> {
        let rest = &self.c.project.sources.file(after.file).text[after.end as usize..];
        let mut depth = 0;
        let is_end = |c: char| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            depth < 0
        };
        let rest = &rest[..rest.find(is_end).unwrap_or(rest.len())];
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        let is_alone = |at: &usize| {
            let after = &rest[at + name.as_str().len()..];
            !rest[..*at].ends_with(is_part) && !after.starts_with(is_part)
        };
        let uses = rest.match_indices(name.as_str()).map(|(at, _)| at);
        let before = &rest[..uses.into_iter().find(is_alone)?];
        let is_tuple = |between: &str| between.chars().all(|c| is_part(c) || " (,".contains(c));
        Some(
            before
                .rsplit_once("await")
                .is_some_and(|(_, b)| is_tuple(b)),
        )
    }

    /// Something that was evaluated for what it does, with the type `void` or `never`.
    pub(super) fn dropped(&mut self, value: Expr) -> Expr {
        match self.c.kind(value.ty) {
            Ty::Void | Ty::Never => value,
            Ty::Task(result) if !matches!(value.kind, ExprKind::Spawn(_) | ExprKind::Local(_)) => {
                let result = *result;
                let value = self.start_and_forget(value, result);
                self.discarded(value)
            }
            _ => self.discarded(value),
        }
    }

    // Leaving

    fn return_(&mut self, value: Option<&'a ast::Expr>, span: Span, out: &mut Vec<Stmt>) {
        let word = Span::new(span.file, span.start, span.start + 6);
        if self.frame().in_defer {
            self.report(Diagnostic::error(
                "defer.leaves",
                word,
                "code after `defer` can't return, because the function is being left already",
            ));
            if let Some(value) = value {
                self.run(value);
            }
            return;
        }
        let ret = match &self.frame().ret {
            Ret::Known(ret) => *ret,
            Ret::Open(_) => {
                self.return_open(value, span, out);
                return;
            }
            Ret::Nothing => {
                self.report(Diagnostic::error(
                    "statement.return",
                    word,
                    "there is no function here that `return` could leave",
                ));
                if let Some(value) = value {
                    self.run(value);
                }
                return;
            }
        };
        let result = match value {
            None if matches!(ret, TypeTable::VOID | TypeTable::ERROR) => None,
            // Only handlers of keys have a result, and then the key wasn't used.
            None if self.frame().handler.is_some() && ret == TypeTable::BOOL => {
                Some(Expr::new(ExprKind::Const(Const::Bool(false)), ret, word))
            }
            None => {
                let shown = self.show(ret);
                self.report(Diagnostic::error(
                    "statement.return",
                    word,
                    format!(
                        "{} gives a `{shown}`, so `return` needs a value",
                        self.this_code()
                    ),
                ));
                None
            }
            Some(e) if ret == TypeTable::VOID => {
                let value = self.run(e);
                self.no_result(e, &value);
                let value = self.dropped(value);
                out.push(Stmt {
                    span: e.span,
                    kind: StmtKind::Expr(value),
                });
                None
            }
            Some(e) => Some(self.check(e, ret)),
        };
        out.push(Stmt {
            kind: StmtKind::Return(result),
            span,
        });
    }

    /// `this function`, `this lambda`, or the name.
    fn this_code(&self) -> String {
        if self.frames.last().is_some_and(|f| f.handler.is_some()) {
            return "a handler".into();
        }
        if self.frames.len() > 1 {
            return "this lambda".into();
        }
        match self.func.and_then(|f| self.c.funcs[f].source.func()) {
            Some(ast) => format!("`{}`", ast.name.name),
            None => "this code".into(),
        }
    }

    /// Reports `return value` where there is no result.
    fn no_result(&mut self, e: &'a ast::Expr, value: &Expr) {
        if matches!(
            self.c.kind(value.ty),
            Ty::Void | Ty::Never | Ty::Error | Ty::Task(_)
        ) {
            return;
        }
        let shown = self.show(value.ty);
        let mut diagnostic = Diagnostic::error(
            "statement.return",
            e.span,
            format!(
                "this is a `{shown}`, and {} has no result",
                self.this_code()
            ),
        );
        let ast = self.func.and_then(|f| self.c.funcs[f].source.func());
        if self.frames.len() == 1
            && let Some(ast) = ast
            && ast.ret.is_none()
            && let Some(at) = self.c.after_params(ast)
        {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("give the function the result type `{shown}`"),
                at,
                format!(" -> {shown}"),
            );
        }
        self.report(diagnostic);
    }

    /// `return` in a lambda whose result type isn't known yet.
    fn return_open(&mut self, value: Option<&'a ast::Expr>, span: Span, out: &mut Vec<Stmt>) {
        let mut part = Part {
            ty: TypeTable::VOID,
            span: value.map_or(span, |v| v.span),
        };
        let mut is_flexible = false;
        let mut is_float_literal = false;
        let mut can_be_none = false;
        let result = value.map(|e| {
            is_flexible = self.is_flexible(e);
            is_float_literal = super::flexible::is_float_literal(e);
            can_be_none = super::expr::can_be_none(e);
            if super::expr::is_only_none(e) {
                part.ty = TypeTable::ERROR;
                return self.error(e.span);
            }
            let value = self.value(e, None);
            part.ty = value.ty;
            value
        });
        if let Ret::Open(open) = &mut self.frame().ret {
            open.push(super::Returned {
                part,
                is_flexible,
                is_float_literal,
                can_be_none,
                has_type: value.is_none_or(|e| !super::expr::is_only_none(e)),
            });
        }
        if let Some(value) = &result
            && value.ty == TypeTable::NEVER
        {
            out.push(Stmt {
                kind: StmtKind::Expr(value.clone()),
                span,
            });
            return;
        }
        out.push(Stmt {
            kind: StmtKind::Return(result),
            span,
        });
    }

    fn no_loop(&mut self, word: &str, span: Span) {
        let frame = self.frame();
        if frame.in_defer && frame.defer_in_loop {
            self.report(Diagnostic::error(
                "defer.leaves",
                span,
                format!("code after `defer` can't `{word}` a loop around it"),
            ));
            return;
        }
        let diagnostic = Diagnostic::error(
            "statement.no_loop",
            span,
            format!("there is no loop here for `{word}`"),
        );
        let outer = &self.frames[..self.frames.len() - 1];
        let is_outside = outer.iter().any(|f| !f.loops.is_empty());
        self.report(if is_outside {
            diagnostic.note("a lambda can't leave the loop around it; `return` ends the lambda")
        } else {
            diagnostic
        });
    }

    // Loops

    fn while_(
        &mut self,
        condition: &'a ast::Condition,
        body: &'a ast::Block,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> bool {
        if self.flow.is_on() {
            let mut assigned = Assigned::default();
            assigned.condition(condition, &self.c.mutating);
            assigned.in_block(body, &self.c.mutating);
            self.forget_assigned(&assigned);
        }
        let before = self.flow.fork();
        let (condition, body, broke) = self.scoped(|b| {
            let condition = b.condition_list(condition, None);
            b.frame().loops.push(false);
            let body = b.steps(body);
            let broke = b.frame().loops.pop().unwrap_or(true);
            (condition, body, broke)
        });
        self.flow.back(before);
        let is_endless = matches!(condition.kind, ExprKind::Const(Const::Bool(true))) && !broke;
        out.push(Stmt {
            kind: StmtKind::While(condition, body),
            span,
        });
        is_endless
    }

    fn for_(
        &mut self,
        pattern: &'a ast::Pattern,
        iter: &'a ast::Expr,
        key: Option<&'a ast::Expr>,
        body: &'a ast::Block,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let iter_ast = iter;
        let (iter, item) = self.items(iter);
        if self.flow.is_on() {
            let mut assigned = Assigned::default();
            assigned.in_block(body, &self.c.mutating);
            self.forget_assigned(&assigned);
        }
        let before = self.flow.fork();
        let (pattern, body) = self.scoped(|b| {
            let Lowered { ir, pat } = b.pattern(pattern, item, false, Role::Bind(VarKind::Pattern));
            b.must_always_match(pattern, &pat, item, false);
            b.name_item(pattern, iter_ast);
            if let Some(key) = key {
                b.report(
                    Diagnostic::error(
                        "statement.key",
                        key.span,
                        "`key` tells the views of a loop apart, and this loop makes none",
                    )
                    .fix(
                        FixStatus::Certain,
                        "remove it",
                        b.with_word_before(key.span, "key"),
                        "",
                    ),
                );
                b.run(key);
            }
            if let Some(iter) = &iter {
                b.going_through(iter, &ir);
            }
            b.frame().loops.push(false);
            let body = b.steps(body);
            b.frame().loops.pop();
            (ir, body)
        });
        self.flow.back(before);
        let Some(iter) = iter else {
            return;
        };
        out.push(Stmt {
            kind: StmtKind::For {
                pattern,
                iter,
                body,
            },
            span,
        });
    }

    /// A place with the word and the spaces before it.
    fn with_word_before(&self, span: Span, word: &str) -> Span {
        let text = &self.c.project.sources.file(span.file).text[..span.start as usize];
        let start = text
            .trim_end()
            .strip_suffix(word)
            .map_or(span.start, |t| t.trim_end().len() as u32);
        Span::new(span.file, start, span.end)
    }

    /// What a `for` goes through, with the type of an item.
    pub(super) fn items(&mut self, e: &'a ast::Expr) -> (Option<Iter>, TyId) {
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Range {
            exclusive,
            start,
            end,
        } = &inner.kind
        {
            let Some((start, end, ty)) = self.range_ends(start, end, inner.span, None) else {
                return (None, TypeTable::ERROR);
            };
            let iter = Iter::Range {
                start,
                end,
                exclusive: *exclusive,
            };
            return (Some(iter), ty);
        }
        let value = self.value(e, None);
        let value = self.without_refinement(value);
        let ty = value.ty;
        if self.c.has_error(ty) || ty == TypeTable::NEVER {
            return (None, TypeTable::ERROR);
        }
        if let Some(item) = self.item_type(ty) {
            return (Some(Iter::Value(value)), item);
        }
        let shown = self.show(ty);
        let text = self.c.text(e.span).to_string();
        let mut diagnostic = Diagnostic::error(
            "type.not_iterable",
            e.span,
            format!("`for` can't go through a `{shown}`"),
        );
        let below = self.c.below_optionals(ty);
        let has_items = self.item_type(below).is_some();
        diagnostic = match self.c.kind(ty) {
            Ty::Int(_) => diagnostic.fix(
                FixStatus::Likely,
                format!("go through the numbers below `{text}`"),
                e.span.at_start(),
                "0..<",
            ),
            Ty::Optional(_) if has_items => diagnostic.note("`if let` takes care of `none` first"),
            _ if let Some(loaded) = self.loaded_type(ty) => {
                let diagnostic = diagnostic.note(self.how_to_read(e.span));
                let has_items = self.item_type(loaded).is_some();
                match self.loaded_or_empty(loaded, e.span) {
                    Some(new) if has_items => {
                        let title = "go through what is loaded, and through nothing before that";
                        diagnostic.fix(FixStatus::Likely, title, e.span, new)
                    }
                    _ => diagnostic,
                }
            }
            _ => diagnostic.note("lists, sets, maps, texts and ranges of integers have items"),
        };
        self.report(diagnostic);
        (None, TypeTable::ERROR)
    }

    /// `defer e`
    fn defer(&mut self, e: &'a ast::Expr) -> Expr {
        // It runs later, when variables may have other values.
        let facts = self.flow.back(Facts::new());
        let frame = self.frame();
        let loops = std::mem::take(&mut frame.loops);
        let outer = (frame.in_defer, frame.defer_in_loop);
        frame.in_defer = true;
        frame.defer_in_loop = !loops.is_empty() || outer.1;
        let value = self.expression_statement(e);
        let value = self.dropped_after_start(value);
        let frame = self.frame();
        (frame.in_defer, frame.defer_in_loop) = outer;
        frame.loops = loops;
        self.flow.back(facts);
        to_type(value, TypeTable::VOID)
    }

    /// The same as [`Self::dropped`], for something whose task was started already.
    fn dropped_after_start(&mut self, value: Expr) -> Expr {
        match self.c.kind(value.ty) {
            Ty::Void | Ty::Never => value,
            _ => self.discarded(value),
        }
    }
}
