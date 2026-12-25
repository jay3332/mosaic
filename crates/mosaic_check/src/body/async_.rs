//! Tasks: `await`, `spawn`, and calls of async functions.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, FuncId, Stmt, StmtKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::infer::Given;
use super::{Body, Ret, Want};
use crate::comps::Sort;
use crate::decl::{MemberKind, Owner};
use crate::effects::EffectKind;
use crate::members::Candidate;

impl<'a> Body<'_, 'a> {
    /// The call of an async function stands alone, which starts a task if nothing around it waits.
    pub(super) fn start(&mut self, call: Expr) -> Expr {
        let span = call.span;
        let frame = self.frame();
        if frame.must_wait && !frame.in_defer {
            return self.forgotten(span, None, None);
        }
        self.effect(EffectKind::Start, span);
        call
    }

    /// Reports the call of an async function that nothing waits for. Something may get its result, which has the type given. If it is
    /// known whether that must be the task itself, only the word that fits is offered.
    pub(super) fn forgotten(
        &mut self,
        span: Span,
        result: Option<TyId>,
        is_task: Option<bool>,
    ) -> Expr {
        let text = self.c.text(span);
        let name = text.split(['(', '<']).next().unwrap_or(text);
        let mut diagnostic = Diagnostic::error(
            "async.forgotten",
            span,
            format!("`{name}` is `async`, and nothing says whether to wait for it"),
        );
        let needs = self.needs_to_wait();
        let (wait, run) = match result {
            Some(result) => (
                format!("wait for its result, a `{}`", self.show(result)),
                "let it run on its own, and wait for it with `await` later",
            ),
            None => (
                "wait until it has ended".to_string(),
                "let it run on its own",
            ),
        };
        let ways = [(false, "await ", wait), (true, "spawn ", run.to_string())];
        for (spawns, word, title) in ways {
            if is_task.is_some_and(|is_task| is_task != spawns) {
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
    pub(super) fn is_awaited_later(&self, name: Symbol, after: Span) -> Option<bool> {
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

    /// Waiting is an effect, which the function may have to say.
    fn needs_to_wait(&self) -> Option<Edit> {
        let func = self.func.filter(|func| self.c.must_be_pure(*func))?;
        self.c.needs_edit(func, &[])
    }

    /// Whether `await` can stand here.
    pub(super) fn can_wait(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|f| f.is_async && !f.in_defer)
    }

    /// Whether `await` could stand here, also if nothing waits so far: a handler is only `async` if something in it waits.
    pub(super) fn could_wait(&self) -> bool {
        let is_handler = |f: &super::Frame| {
            f.handler.is_some() && !f.in_defer && matches!(f.ret, Ret::Known(TypeTable::VOID))
        };
        self.can_wait() || self.frames.last().is_some_and(is_handler)
    }

    /// The call of an async function gives a task.
    pub(super) fn start_task(&mut self, mut call: Expr, given: Given<'a>) -> Expr {
        if call.ty == TypeTable::ERROR {
            return call;
        }
        let task = self.c.ty(Ty::Task(call.ty));
        give_type(&mut call, task);
        // Before anything is said about the task, the position of its name is where it starts.
        let _ = given;
        call
    }

    /// An expression that must be a task.
    fn task(&mut self, e: &'a ast::Expr, want: Want) -> Option<(Expr, TyId)> {
        let outer = std::mem::replace(&mut self.task_ok, true);
        let value = self.expr(e, want);
        self.task_ok = outer;
        match *self.c.kind(value.ty) {
            Ty::Task(result) => Some((value, result)),
            Ty::Error => None,
            Ty::Void if starts_maybe(e) => {
                let diagnostic = self.no_task_without_value(e.span);
                self.report(diagnostic);
                None
            }
            _ => {
                let shown = self.show(value.ty);
                let what = if value.ty == TypeTable::VOID {
                    "this is no task".to_string()
                } else {
                    format!("this is a `{shown}`, not a task")
                };
                self.report(self.not_awaitable(e, &what));
                None
            }
        }
    }

    fn not_awaitable(&self, e: &ast::Expr, what: &str) -> Diagnostic {
        let diagnostic = Diagnostic::error(
            "async.operand",
            e.span,
            format!("{what}, so there is nothing to wait for"),
        );
        match self.word_before(e.span, "await") {
            Some(word) => diagnostic.fix(FixStatus::Certain, "remove `await`", word, ""),
            None => diagnostic,
        }
    }

    /// A word right before a place, with the space after it.
    fn word_before(&self, span: Span, word: &str) -> Option<Span> {
        let text = &self.c.project.sources.file(span.file).text;
        let before = &text[..span.start as usize];
        let start = before.trim_end().strip_suffix(word)?.len() as u32;
        Some(Span::new(span.file, start, span.start))
    }

    /// Says where `await` goes for a task that is used as its result: in front of it, and in parentheses if something is
    /// done with the result right away, as in `(await http.get(url)).map_error(…)`.
    pub(super) fn with_await(
        &mut self,
        mut diagnostic: Diagnostic,
        task: &ast::Expr,
        result: TyId,
    ) -> Diagnostic {
        let span = task.span;
        let title = format!("wait for its result, a `{}`", self.show(result));
        let text = &self.c.project.sources.file(span.file).text;
        let rest = text[span.end as usize..].trim_start();
        let member = rest.strip_prefix("?.").or_else(|| rest.strip_prefix('.'));
        let member = member.filter(|member| !member.starts_with('.'));
        if member.is_none() && !rest.starts_with('[') {
            let mut edits = vec![Edit {
                span: span.at_start(),
                text: "await ".into(),
            }];
            edits.extend(self.needs_to_wait());
            return diagnostic.fix_edits(FixStatus::Likely, title, edits);
        }
        let name = member.map(|member| {
            let end = member.find(|c: char| !c.is_alphanumeric() && c != '_');
            &member[..end.unwrap_or(member.len())]
        });
        let gives_task = name.is_some_and(|name| self.is_async_member(result, name));
        let mut edits = vec![Edit {
            span: span.at_start(),
            text: "(await ".into(),
        }];
        if !gives_task && let Some(word) = self.word_before(span, "await") {
            // The `await` that is there waits for something that isn't a task.
            if let Some(name) = name {
                diagnostic.message = format!(
                    "`await` waits for all of this, so `.{name}` gets the task and not its result"
                );
            }
            edits[0].span = word;
        }
        edits.push(Edit {
            span: span.at_end(),
            text: ")".into(),
        });
        edits.extend(self.needs_to_wait());
        diagnostic.fix_edits(FixStatus::Likely, title, edits)
    }

    /// Whether values of a type have an `async` function with a name.
    fn is_async_member(&mut self, ty: TyId, name: &str) -> bool {
        let found = self.c.value_members(ty, Symbol::new(name), &self.env);
        found.iter().any(|member| match member {
            Candidate::Member { id, .. } => match self.c.members[*id].kind {
                MemberKind::Func(func) => {
                    let source = self.c.funcs[func].source.func();
                    source.is_some_and(|ast| ast.is_async)
                }
                _ => false,
            },
            _ => false,
        })
    }

    /// `await e`
    pub(super) fn await_(&mut self, e: &'a ast::Expr, span: Span, want: Want) -> Expr {
        let word = Span::new(span.file, span.start, span.start + 5);
        let allowed = self.waits_here(word, e, "await");
        let mut operand = e;
        while let ast::ExprKind::Paren(inner) = &operand.kind {
            operand = inner;
        }
        let (tasks, result) = if let ast::ExprKind::Tuple(parts) = &operand.kind {
            let mut tasks = Vec::with_capacity(parts.len());
            let mut results = Vec::with_capacity(parts.len());
            for part in parts {
                if let Some((task, result)) = self.task(part, None) {
                    tasks.push(task);
                    results.push(result);
                }
            }
            if tasks.len() < parts.len() {
                return self.error(span);
            }
            let types = tasks.iter().map(|t| t.ty).collect();
            let ty = self.c.ty(Ty::Tuple(types));
            let tasks = Expr::new(ExprKind::Tuple(tasks), ty, operand.span);
            (tasks, self.c.ty(Ty::Tuple(results)))
        } else {
            let Some(found) = self.task(operand, want) else {
                return self.error(span);
            };
            found
        };
        if !allowed {
            return Expr::new(ExprKind::Error, result, span);
        }
        self.effect(EffectKind::Wait, word);
        Expr::new(ExprKind::Await(Box::new(tasks)), result, span)
    }

    /// `spawn f()`. The result is a task, which only a `let` or a statement takes.
    pub(super) fn spawn(&mut self, e: &'a ast::Expr, span: Span) -> Expr {
        let word = Span::new(span.file, span.start, span.start + 5);
        let allowed = self.waits_here(word, e, "spawn");
        let mut operand = e;
        while let ast::ExprKind::Paren(inner) = &operand.kind {
            operand = inner;
        }
        let outer = std::mem::replace(&mut self.task_ok, true);
        let value = self.expr(operand, None);
        self.task_ok = outer;
        let is_call = matches!(operand.kind, ast::ExprKind::Call(_));
        match self.c.kind(value.ty) {
            Ty::Task(_) if is_call => {}
            Ty::Error => return self.error(span),
            Ty::Void if starts_maybe(operand) => {
                let diagnostic = self.no_task_without_value(operand.span);
                self.report(diagnostic);
                return self.error(span);
            }
            _ => {
                let diagnostic = Diagnostic::error(
                    "async.operand",
                    operand.span,
                    "`spawn` starts a task by calling an `async` function, and this isn't such a call",
                );
                let before = Span::new(span.file, span.start, operand.span.start);
                self.report(diagnostic.fix(FixStatus::Certain, "remove `spawn`", before, ""));
                return self.error(span);
            }
        }
        if !allowed {
            return self.error(span);
        }
        self.effect(EffectKind::Start, word);
        let ty = value.ty;
        Expr::new(ExprKind::Spawn(Box::new(value)), ty, span)
    }

    /// `await` or `spawn` in a handler that says whether it has used a key. All other handlers can wait.
    pub(super) fn key_waits(
        &self,
        word: Span,
        operand: &ast::Expr,
        name: &str,
        is_statement: bool,
    ) -> Diagnostic {
        let is_spawn = name == "spawn";
        let message = if is_spawn {
            "a `key` handler answers at once and waits for nothing, so it has no use for `spawn`"
        } else {
            "a `key` handler answers at once whether it has used the key, so it can't wait"
        };
        let diagnostic = Diagnostic::error("async.no_wait", word, message);
        if !is_statement {
            return diagnostic.note(
                "write what has to wait in an `async` function, call it here, and `return true`",
            );
        }
        let shown = self.c.text(operand.span);
        let title = if shown.contains('\n') {
            format!("remove `{name}`, the call goes on by itself")
        } else {
            format!("write `{shown}`, it goes on by itself")
        };
        let status = if is_spawn {
            FixStatus::Certain
        } else {
            FixStatus::Likely
        };
        let before = Span::new(word.file, word.start, operand.span.start);
        diagnostic.fix(status, title, before, "")
    }

    /// `spawn tick()` in code that can't wait, where `tick()` does the same.
    fn without_spawn(
        &self,
        word: Span,
        operand: &ast::Expr,
        message: &str,
        is_statement: bool,
    ) -> Diagnostic {
        let before = Span::new(word.file, word.start, operand.span.start);
        let diagnostic = Diagnostic::error("async.no_wait", word, message);
        let owner = self.func.map(|func| self.c.funcs[func].owner);
        if let Some(Owner::Component(comp)) = owner
            && self.c.comps[comp].sort == Sort::Primitive
        {
            return diagnostic.note(
                "layouts and drawings run as often as the screen needs, so they start nothing",
            );
        }
        let diagnostic = diagnostic.note("a call of an `async` function by itself starts a task");
        if !is_statement {
            return diagnostic;
        }
        let is_pure =
            |func: &FuncId| self.c.funcs[*func].needs.is_none() && !self.c.is_of_instance(*func);
        let Some(func) = self.func.filter(is_pure) else {
            return diagnostic.fix(FixStatus::Certain, "remove `spawn`", before, "");
        };
        let Some(needs) = self.c.needs_edit(func, &[]) else {
            return diagnostic;
        };
        let name = self.c.func_name(func);
        let without = Edit {
            span: before,
            text: String::new(),
        };
        diagnostic.fix_edits(
            FixStatus::Likely,
            format!("remove `spawn`, and let `{name}` have effects"),
            vec![needs, without],
        )
    }

    /// Whether code can wait here, reported if it can't.
    fn waits_here(&mut self, word: Span, operand: &ast::Expr, name: &str) -> bool {
        let is_statement = self.statement.take() == Some(word.start);
        if name == "await" && self.in_phase() {
            self.no_wait_in_phase(word);
            return false;
        }
        if self.can_wait() {
            return true;
        }
        if self.frame().in_defer {
            if name == "await" {
                self.report(Diagnostic::error(
                    "defer.leaves",
                    word,
                    "code after `defer` runs while the block is being left, so it can't wait",
                ));
                return false;
            }
            let message = "code after `defer` can't wait, so it has no use for `spawn`";
            self.report(self.without_spawn(word, operand, message, is_statement));
            return false;
        }
        // Whoever waits has effects, which would only repeat this.
        self.needs_wrong = true;
        if self.frame().handler.is_some() {
            let diagnostic = self.key_waits(word, operand, name, is_statement);
            self.report(diagnostic);
            return false;
        }
        // A `mutating func` has no effects at all.
        let is_mutating = self
            .func
            .is_some_and(|f| self.c.program.funcs[f].inout_self);
        if name == "spawn" && is_statement && self.frame().lambda.is_none() && !is_mutating {
            let message = "`spawn` is for code that can wait, and this function isn't `async`";
            self.report(self.without_spawn(word, operand, message, true));
            return false;
        }
        let mut diagnostic = Diagnostic::error(
            "async.no_wait",
            word,
            match &self.frame().lambda {
                Some(_) => format!(
                    "`{name}` can only stand in an `async` lambda, and this one isn't `async`"
                ),
                None => format!(
                    "`{name}` can only stand in code that can wait, such as an `async` function"
                ),
            },
        );
        if self.frame().sync_wanted {
            diagnostic = diagnostic.note(super::lambda::ONLY_ASYNC);
        } else if let Some(lambda) = self.frame().lambda {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "make the lambda `async`",
                lambda.at_start(),
                "async ",
            );
        } else if let Some(edits) = self.make_async() {
            diagnostic =
                diagnostic.fix_edits(FixStatus::Likely, "make the function `async`", edits);
        }
        self.report(diagnostic);
        false
    }

    /// The changes that make the function around the code `async`.
    fn make_async(&self) -> Option<Vec<Edit>> {
        if self.default_of.is_some() || self.frames.len() > 1 {
            return None;
        }
        let func = self.func.filter(|func| !self.c.is_in_drawing(*func))?;
        let ast = self.c.funcs[func].source.func()?;
        if ast.is_mutating {
            return None;
        }
        let mut edits = vec![Edit {
            span: self.func_word(ast)?,
            text: "async ".into(),
        }];
        if self.c.funcs[func].needs.is_none() && !self.c.is_of_instance(func) {
            edits.push(self.c.needs_edit(func, &[])?);
        }
        Some(edits)
    }
}

/// Gives a call another type, also if other values are named before it.
fn give_type(call: &mut Expr, task: TyId) {
    call.ty = task;
    if let ExprKind::Block(stmts, value) = &mut call.kind {
        if value.is_none()
            && let Some(Stmt {
                kind: StmtKind::Expr(last),
                ..
            }) = stmts.pop()
        {
            *value = Some(Box::new(last));
        }
        if let Some(value) = value {
            give_type(value, task);
        }
    }
}

/// Whether a chain has a `?.`, after which there may be no task.
fn starts_maybe(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Member {
            object, optional, ..
        } => *optional || starts_maybe(object),
        ast::ExprKind::Call(call) => starts_maybe(&call.callee),
        ast::ExprKind::Index(object, _) => starts_maybe(object),
        _ => false,
    }
}
