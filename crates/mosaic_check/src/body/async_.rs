//! Tasks: `await`, `spawn`, and calls of async functions.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, FuncId, Stmt, StmtKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::assigned::Assigned;
use super::infer::Given;
use super::{Body, Ret, Want};
use crate::comps::Sort;
use crate::decl::{MemberKind, Needed, Owner};
use crate::effects::EffectKind;
use crate::hash::Set;
use crate::members::Candidate;
use crate::text::is_inside;

/// Why `await` or `spawn` can't stand somewhere.
enum Refusal {
    Final(Diagnostic),
    /// The function around it isn't `async`, which can be changed.
    NotAsync(Diagnostic),
}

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

    /// Whether the call of an async function only lets time pass, as all those of `clock` do.
    pub(super) fn only_waits(&self, call: &Expr) -> bool {
        let mut call = call;
        while let ExprKind::Block(_, Some(value)) = &call.kind {
            call = value;
        }
        let ExprKind::CallService(service, ..) = call.kind else {
            return false;
        };
        let service = &self.c.program.services[service];
        service.name == "clock" && self.c.project.is_std(service.span.file)
    }

    /// Warns if a `while true` that nothing leaves starts tasks and never waits. No time passes in it, so none of them can go on, and there
    /// are more and more of them.
    pub(super) fn starts_without_end(&mut self, whole: Span, body: &ast::Block) {
        let effects = self.frames.last().into_iter().flat_map(|f| &f.effects);
        let mut start = None;
        for effect in effects.filter(|effect| is_inside(effect.span, whole)) {
            match effect.kind {
                EffectKind::Wait | EffectKind::Refused => return,
                EffectKind::Start => start = start.or(Some(effect.span)),
                _ => {}
            }
        }
        let Some(start) = start else {
            return;
        };
        let mut found = Assigned::default();
        found.in_block(body, &Set::default());
        let said = |d: &Diagnostic| d.code == "async.no_pause" && is_inside(d.span, whole);
        if !found.leaves && !self.c.diagnostics.iter().any(said) {
            let message = "this loop never waits, so it starts tasks until the memory is full, and none of them can go on";
            self.report(self.no_pause(start, message));
        }
    }

    /// Something that starts a task has no use without waiting for it. `start` is the call, or the `spawn` in front of it.
    pub(super) fn no_pause(&self, start: Span, message: &str) -> Diagnostic {
        let diagnostic = Diagnostic::warning("async.no_pause", start, message);
        let before = &self.c.project.sources.file(start.file).text[..start.start as usize];
        let (span, text) = match self.c.text(start) {
            "spawn" => match before.trim_end().strip_suffix('=').map(str::trim_end) {
                // What gets the task would get its result now, which may be nothing at all.
                Some(before) => match before.strip_suffix("let _") {
                    Some(before) => (
                        Span {
                            start: before.len() as u32,
                            ..start
                        },
                        "await",
                    ),
                    None => return diagnostic,
                },
                None => (start, "await"),
            },
            _ => (start.at_start(), "await "),
        };
        let mut edits = vec![Edit {
            span,
            text: text.into(),
        }];
        if !self.could_wait() {
            let in_defer = self.frames.last().is_some_and(|f| f.in_defer);
            let more = self.make_async(start).filter(|_| !in_defer);
            let Some(more) = more else {
                return diagnostic.note("only an `async` function or lambda can wait here");
            };
            edits.extend(more);
        }
        diagnostic.fix_edits(FixStatus::Likely, "wait for it", edits)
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
        let needs = self.needs_to_wait(span);
        // The fixes add what the call needs, so it isn't reported once more.
        self.needs_wrong |= needs.is_some();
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

    /// Waiting is an effect, which the function may have to say, together with what the functions need that are called at `span`.
    fn needs_to_wait(&self, span: Span) -> Option<Edit> {
        let func = self.func.filter(|func| self.c.must_be_pure(*func))?;
        self.c.needs_edit(func, &self.needed_by_calls(span))
    }

    /// The names of services and contexts that the functions need that are called at `span`.
    fn needed_by_calls(&self, span: Span) -> Vec<Symbol> {
        let mut names = Vec::new();
        for effect in self.frames.iter().flat_map(|f| &f.effects) {
            let EffectKind::Call(func) = effect.kind else {
                continue;
            };
            let called = &self.c.funcs[func];
            if !is_inside(effect.span, span) || matches!(called.owner, Owner::Service(_)) {
                continue;
            }
            for need in called.needs.iter().flatten() {
                if need.what != Needed::Error && !names.contains(&need.name.name) {
                    names.push(need.name.name);
                }
            }
        }
        names
    }

    /// Whether `await` can stand here.
    pub(super) fn can_wait(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|f| f.is_async && !f.in_defer)
    }

    /// Whether `await` could stand here, also if nothing waits so far: a handler is only `async` if something in it waits,
    /// and one of a phase never waits.
    pub(super) fn could_wait(&self) -> bool {
        let is_handler = |f: &super::Frame| {
            f.handler.is_some() && !f.in_defer && matches!(f.ret, Ret::Known(TypeTable::VOID))
        };
        self.can_wait() || self.frames.last().is_some_and(is_handler) && !self.in_phase()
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
                let mut diagnostic = self.not_awaitable(e, &what);
                if self.only_computes(&value) {
                    diagnostic = self.with_background(diagnostic, e.span);
                }
                self.report(diagnostic);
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
    pub(super) fn word_before(&self, span: Span, word: &str) -> Option<Span> {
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
            edits.extend(self.needs_to_wait(span));
            return diagnostic.fix_edits(FixStatus::Likely, title, edits);
        }
        let name = member.map(|member| {
            let end = member.find(|c: char| !c.is_alphanumeric() && c != '_');
            &member[..end.unwrap_or(member.len())]
        });
        if let Some(name @ ("cancel" | "abort")) = name
            && self
                .c
                .value_members(result, Symbol::new(name), &self.env)
                .is_empty()
        {
            return diagnostic.note(
                "nothing cancels a task from outside: it ends with the instance that it belongs to, or with the `watch` that started it. So change the state that such a `watch` follows",
            );
        }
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
        edits.extend(self.needs_to_wait(span));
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
        if let Some(whole) = self.async_computed() {
            self.quietly_expr(e);
            return self.more_than_a_call(whole);
        }
        let word = Span::new(span.file, span.start, span.start + 5);
        let refusal = self.refusal(word, e, "await");
        let allowed = refusal.is_none();
        let value = self.awaited(e, want);
        self.refuse(refusal, span);
        let Some((tasks, result)) = value else {
            return self.error(span);
        };
        if !allowed {
            return Expr::new(ExprKind::Error, result, span);
        }
        self.effect(EffectKind::Wait, word);
        Expr::new(ExprKind::Await(Box::new(tasks)), result, span)
    }

    /// What stands after `await`, and the type of its result.
    fn awaited(&mut self, e: &'a ast::Expr, want: Want) -> Option<(Expr, TyId)> {
        let mut operand = e;
        while let ast::ExprKind::Paren(inner) = &operand.kind {
            operand = inner;
        }
        if let ast::ExprKind::Tuple(parts) = &operand.kind {
            let mut tasks = Vec::with_capacity(parts.len());
            let mut results = Vec::with_capacity(parts.len());
            for part in parts {
                if let Some((task, result)) = self.task(part, None) {
                    tasks.push(task);
                    results.push(result);
                }
            }
            if tasks.len() < parts.len() {
                return None;
            }
            let types = tasks.iter().map(|t| t.ty).collect();
            let ty = self.c.ty(Ty::Tuple(types));
            let tasks = Expr::new(ExprKind::Tuple(tasks), ty, operand.span);
            Some((tasks, self.c.ty(Ty::Tuple(results))))
        } else {
            self.task(operand, want)
        }
    }

    /// `spawn f()`. The result is a task, which only a `let` or a statement takes.
    pub(super) fn spawn(&mut self, e: &'a ast::Expr, span: Span) -> Expr {
        if let Some(whole) = self.async_computed() {
            self.quietly_expr(e);
            return self.more_than_a_call(whole);
        }
        let word = Span::new(span.file, span.start, span.start + 5);
        let refusal = self.refusal(word, e, "spawn");
        let allowed = refusal.is_none();
        let mut operand = e;
        while let ast::ExprKind::Paren(inner) = &operand.kind {
            operand = inner;
        }
        let outer = std::mem::replace(&mut self.task_ok, true);
        if let ast::ExprKind::Tuple(parts) = &operand.kind {
            for part in parts {
                self.expr(part, None);
            }
            self.task_ok = outer;
            self.refuse(refusal, span);
            let diagnostic = Diagnostic::error(
                "async.operand",
                operand.span,
                "`spawn` starts one task, and these are several values",
            );
            self.report(diagnostic.note(
                "each call has its own, as in `let a = spawn f()`, and `await (a, b)` waits for all of them",
            ));
            return self.error(span);
        }
        let value = self.expr(operand, None);
        self.task_ok = outer;
        self.refuse(refusal, span);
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
                self.report(match &operand.kind {
                    ast::ExprKind::Lambda(lambda) => call_lambda(diagnostic, e, operand, lambda),
                    _ => {
                        let before = Span::new(span.file, span.start, e.span.start);
                        diagnostic.fix(FixStatus::Certain, "remove `spawn`", before, "")
                    }
                });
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
        operand: Span,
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
        let shown = self.c.text(operand);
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
        let before = Span::new(word.file, word.start, operand.start);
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

    /// Why code can't wait here, if it can't.
    fn refusal(&mut self, word: Span, operand: &ast::Expr, name: &str) -> Option<Refusal> {
        let is_statement = self.statement.take() == Some(word.start);
        if self.frame().is_work {
            return self.no_wait_in_work(word, operand).map(Refusal::Final);
        }
        if name == "await" && self.in_phase() {
            return Some(Refusal::Final(self.no_wait_in_phase(word)));
        }
        if self.can_wait() {
            return None;
        }
        if self.frame().in_defer {
            let diagnostic = if name == "await" {
                Diagnostic::error(
                    "defer.leaves",
                    word,
                    "code after `defer` runs while the block is being left, so it can't wait",
                )
            } else {
                let message = "code after `defer` can't wait, so it has no use for `spawn`";
                self.without_spawn(word, operand, message, is_statement)
            };
            return Some(Refusal::Final(diagnostic));
        }
        // Whoever waits has effects, which would only repeat this.
        self.needs_wrong = true;
        if self.frame().handler.is_some() {
            let diagnostic = self.key_waits(word, operand.span, name, is_statement);
            return Some(Refusal::Final(diagnostic));
        }
        // A `mutating func` has no effects at all.
        let is_mutating = self
            .func
            .is_some_and(|f| self.c.program.funcs[f].inout_self);
        if name == "spawn" && is_statement && self.frame().lambda.is_none() && !is_mutating {
            let message = "`spawn` is for code that can wait, and this function isn't `async`";
            let diagnostic = self.without_spawn(word, operand, message, true);
            return Some(Refusal::Final(diagnostic));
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
        } else {
            return Some(Refusal::NotAsync(diagnostic));
        }
        Some(Refusal::Final(diagnostic))
    }

    /// Reports why code can't wait, after what it would wait for was checked: only then is known what the calls in it need.
    fn refuse(&mut self, refusal: Option<Refusal>, span: Span) {
        let diagnostic = match refusal {
            None => return,
            Some(Refusal::Final(diagnostic)) => diagnostic,
            Some(Refusal::NotAsync(diagnostic)) => {
                self.effect(EffectKind::Refused, span);
                if let Some(edits) = self.make_async(span) {
                    diagnostic.fix_edits(FixStatus::Likely, "make the function `async`", edits)
                } else if let Some(edit) = self.to_async_computed(span) {
                    let text = self.c.text(span);
                    let spaces =
                        text["await".len()..].len() - text["await".len()..].trim_start().len();
                    let end = span.start + ("await".len() + spaces) as u32;
                    let edits = vec![
                        edit,
                        Edit {
                            span: Span::new(span.file, span.start, end),
                            text: String::new(),
                        },
                    ];
                    diagnostic.fix_edits(FixStatus::Likely, "load it with `async computed`", edits)
                } else {
                    diagnostic
                }
            }
        };
        self.report(diagnostic);
    }

    /// The changes that make the function around the code `async`, so that it can wait for what stands at `span`.
    fn make_async(&self, span: Span) -> Option<Vec<Edit>> {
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
        if !self.c.is_of_instance(func) {
            let mut names = self.needed_by_calls(span);
            match &self.c.funcs[func].needs {
                None => edits.push(self.c.needs_edit(func, &names)?),
                Some(own) => {
                    names.retain(|name| own.iter().all(|need| need.name.name != *name));
                    if !names.is_empty() {
                        edits.push(self.c.needs_edit(func, &names)?);
                    }
                }
            }
        }
        Some(edits)
    }
}

/// Offers for `spawn (async () => { … })` what it is meant for: the call of this lambda. `e` has the parentheses, if there are any.
fn call_lambda(
    diagnostic: Diagnostic,
    e: &ast::Expr,
    operand: &ast::Expr,
    lambda: &ast::Lambda,
) -> Diagnostic {
    if !lambda.params.is_empty() {
        return diagnostic;
    }
    let edit = |span: Span, text: &str| Edit {
        span,
        text: text.into(),
    };
    let word = if lambda.is_async { "" } else { "async " };
    let edits = if matches!(e.kind, ast::ExprKind::Paren(_)) {
        let calls = edit(e.span.at_end(), "()");
        match word {
            "" => vec![calls],
            _ => vec![edit(operand.span.at_start(), word), calls],
        }
    } else {
        let before = format!("({word}");
        vec![
            edit(e.span.at_start(), &before),
            edit(e.span.at_end(), ")()"),
        ]
    };
    let status = if lambda.is_async {
        FixStatus::Certain
    } else {
        FixStatus::Likely
    };
    diagnostic.fix_edits(status, "call the lambda, which starts it", edits)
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
