//! Arguments, handlers and `use`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::Parser;
use super::expr::starts_operand;
use super::naming::to_snake;
use super::recover::is_closer;
use crate::ast::{
    Arg, ArgKind, ArgMode, Block, Call, Expr, ExprKind, Guard, Handler, Ident, Lambda, Param, Stmt,
    StmtKind, Use,
};
use crate::token::TokenKind as T;

/// Event names in other frameworks, without `on`, and what they are called here.
const EVENTS: &[(&str, &str)] = &[
    ("click", "click"),
    ("clicked", "click"),
    ("press", "click"),
    ("pressed", "click"),
    ("tap", "click"),
    ("tapped", "click"),
    ("tap_gesture", "click"),
    ("double_click", "double_click"),
    ("double_tap", "double_click"),
    ("long_press", "long_press"),
    ("context_menu", "context_menu"),
    ("change", "change"),
    ("changed", "change"),
    ("value_change", "change"),
    ("change_text", "change"),
    ("input", "change"),
    ("submit", "submit"),
    ("submitted", "submit"),
    ("hover", "hover"),
    ("mouse_enter", "hover"),
    ("mouse_leave", "hover"),
    ("mouse_down", "pointer_down"),
    ("mouse_move", "pointer_move"),
    ("mouse_up", "pointer_up"),
    ("touch_start", "pointer_down"),
    ("touch_move", "pointer_move"),
    ("touch_end", "pointer_up"),
    ("pointer_down", "pointer_down"),
    ("pointer_move", "pointer_move"),
    ("pointer_up", "pointer_up"),
    ("pointer_cancel", "pointer_cancel"),
    ("key", "key"),
    ("key_down", "key"),
    ("key_press", "key"),
    ("key_pressed", "key"),
    ("key_up", "key_up"),
    ("focus", "focus"),
    ("blur", "blur"),
    ("appear", "appear"),
    ("disappear", "disappear"),
    ("scroll", "scroll"),
    ("wheel", "wheel"),
    ("pull", "pull"),
    ("drag", "drag"),
    ("drop", "drop"),
    ("paste", "paste"),
    ("resize", "resize"),
    ("dismiss", "dismiss"),
];

impl Parser<'_> {
    /// `(a, name: b, on e => c)`, at `(`.
    pub(super) fn args(&mut self) -> Vec<Arg> {
        let open = self.pos;
        self.list("an argument", |p| {
            if p.nothing_inside(open) {
                return None;
            }
            p.arg(open)
        })
    }

    pub(super) fn arg(&mut self, open: usize) -> Option<Arg> {
        let start = self.tok.span.start;
        let next = self.nth(1);
        let labeled = self.tok.kind.is_word() && matches!(next, T::Colon | T::Eq);
        let kind = match self.tok.kind {
            _ if labeled && !(next == T::Colon && self.nth(2) == T::Colon) => {
                return self.labeled_arg(open);
            }
            T::On if self.at_handler() => {
                self.bump();
                ArgKind::On(self.handler(start))
            }
            T::Use if self.at_use_with_choice() => {
                let (cond, rules) = self.use_with_choice(", ");
                ArgKind::When(cond, rules)
            }
            T::Use if next.is_name() && !self.nth_token(1).newline_before => {
                self.bump();
                ArgKind::Use(self.use_rest())
            }
            T::When if self.at_prefix() => {
                self.bump();
                let cond = self.head(|p| p.expr_after("`when`"));
                let rules = self.style_block();
                ArgKind::When(cond, rules)
            }
            T::AtSign | T::Dollar if next.is_name() => return self.sigil_arg(open),
            _ => {
                let mode = self.arg_mode();
                if !self.starts_operand() {
                    if mode == ArgMode::Plain {
                        return None;
                    }
                    self.expected("a value");
                    let value = self.missing_expr();
                    return Some(self.finish_arg(start, None, mode, value));
                }
                self.may_be_views = mode == ArgMode::Plain && self.at(T::LBrace);
                let value = self.expr();
                return Some(self.finish_arg(start, None, mode, value));
            }
        };
        Some(Arg {
            span: self.span_from(start),
            kind,
        })
    }

    fn finish_arg(&self, start: u32, name: Option<Ident>, mode: ArgMode, value: Expr) -> Arg {
        // A missing value stands after the token before, which can be before the start.
        let start = start.min(value.span.start);
        Arg {
            span: self.span_from(start),
            kind: ArgKind::Value { name, mode, value },
        }
    }

    /// `name: value` or, as a mistake, `name = value`.
    #[inline(never)]
    fn labeled_arg(&mut self, open: usize) -> Option<Arg> {
        let start = self.tok.span.start;
        // Something else than a view can have a field called `on_dismiss`, so the checker looks at this one.
        let is_name = self.word().starts_with("on_")
            && self.nth(1) == T::Colon
            && self.nth(2) != T::LBrace
            && starts_operand(self.nth(2));
        if self.tok.kind == T::Ident
            && self.word().starts_with("on")
            && !is_name
            && let Some(event) = foreign_event(self.word())
        {
            return Some(self.foreign_handler(event));
        }
        let name = if self.tok.kind.is_keyword() {
            self.reserved_name()
        } else {
            self.ident()
        };
        if self.at(T::Eq) {
            self.equals_in_arg(open, name);
        }
        self.bump();
        let mode = self.arg_mode();
        let value = if self.starts_operand() {
            self.may_be_views = mode == ArgMode::Plain && self.at(T::LBrace);
            self.expr()
        } else {
            self.expected("a value");
            self.missing_expr()
        };
        Some(self.finish_arg(start, Some(name), mode, value))
    }

    /// `name = value`, at `=`.
    #[cold]
    #[inline(never)]
    fn equals_in_arg(&mut self, open: usize, name: Ident) {
        let span = self.tok.span;
        let end = self.nth_token(1).span.start.max(span.end);
        let touching_value = end == span.end && self.nth(1) != T::Eof;
        let edit = if touching_value || end - span.end == 1 {
            self.edit(name.span.end, end, ": ")
        } else {
            self.edit(name.span.end, span.end, ":")
        };
        self.grouped(
            open,
            Diagnostic::error(
                "syntax.argument",
                span,
                "arguments are written `name: value`, not `name = value`",
            )
            .fix_edits(FixStatus::Certain, "write `:`", vec![edit]),
        );
    }

    /// Consumes `bind`, `raw` or `&` in front of a value. `raw` before a text belongs to the text, which can stand anywhere.
    pub(super) fn arg_mode(&mut self) -> ArgMode {
        let mode = match self.tok.kind {
            T::Bind => ArgMode::Bind,
            T::Raw => ArgMode::Raw,
            T::Dollar if self.nth(1).is_name() => return self.dollar_binding(),
            T::Amp if self.nth(1).is_name() || self.nth(1) == T::SelfWord => {
                self.bump();
                let next = self.nth(1);
                if self.at(T::Ident)
                    && self.word() == "mut"
                    && (next.is_name() || next == T::SelfWord)
                    && !self.nth_token(1).newline_before
                {
                    self.lent_as_in_rust();
                }
                return ArgMode::Lent;
            }
            _ => return ArgMode::Plain,
        };
        if !self.at_prefix() || self.at_raw_text() {
            return ArgMode::Plain;
        }
        self.bump();
        mode
    }

    /// `&mut x`, at `mut`.
    #[cold]
    #[inline(never)]
    fn lent_as_in_rust(&mut self) {
        let span = self.tok.span;
        let edit = self.edit(span.start, self.nth_token(1).span.start, "");
        self.bump();
        self.report(
            Diagnostic::error(
                "syntax.reference",
                span,
                "`&` alone lends a variable to a function that may change it",
            )
            .fix_edits(FixStatus::Certain, "remove `mut`", vec![edit]),
        );
    }

    /// True when the current contextual keyword is followed by a value of its own rather than being a name itself:
    /// `raw 4px`, `raw .a`, `raw (a + b)`, `raw -1`, but not `raw.a`, `raw(a)` or `raw - 1`.
    pub(super) fn at_prefix(&self) -> bool {
        let next = self.nth_token(1);
        let spaced = next.span.start > self.tok.span.end;
        !next.newline_before
            && match next.kind {
                T::Dot | T::LParen | T::LBracket => spaced,
                T::Minus => spaced && self.nth_token(2).span.start == next.span.end,
                T::Plus | T::Star | T::Amp | T::Pipe | T::PipePipe | T::Lt | T::LBrace => false,
                kind => starts_operand(kind),
            }
    }

    /// True at `raw "a text"`.
    pub(super) fn at_raw_text(&self) -> bool {
        let next = self.nth_token(1);
        self.at(T::Raw) && !next.newline_before && matches!(next.kind, T::Str | T::StrStart)
    }

    /// `$query`, a binding in SwiftUI.
    #[cold]
    fn dollar_binding(&mut self) -> ArgMode {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.mode",
                span,
                "a two-way binding is written `bind name`",
            )
            .fix(FixStatus::Certain, "write `bind`", span, "bind "),
        );
        self.bump();
        ArgMode::Bind
    }

    /// `@click=…` from Vue, or `$x`.
    #[cold]
    fn sigil_arg(&mut self, open: usize) -> Option<Arg> {
        let start = self.tok.span.start;
        if self.at(T::AtSign) && self.is_annotation() {
            self.misplaced_annotation();
            return self.arg(open);
        }
        if self.at(T::Dollar) {
            let mode = self.arg_mode();
            let value = self.expr();
            return Some(self.finish_arg(start, None, mode, value));
        }
        if matches!(self.nth(2), T::Eq | T::Colon) {
            let name = to_snake(self.nth_word(1));
            let event = known_event(&name).map_or(name.clone(), str::to_owned);
            self.bump();
            return Some(self.foreign_handler_from(start, event));
        }
        let span = self.tok.span;
        self.report(
            Diagnostic::error("syntax.character", span, "`@` has no meaning here").fix(
                FixStatus::Likely,
                "remove it",
                span,
                "",
            ),
        );
        self.bump();
        self.arg(open)
    }

    // Handlers.

    /// At `on`: true when it starts a handler rather than being a name.
    fn at_handler(&self) -> bool {
        let next = self.nth_token(1);
        match next.kind {
            T::Eof | T::RBrace | T::StrClose => true,
            T::Comma | T::RParen => false,
            T::Is | T::In => false,
            // An operator goes on with a value called `on`.
            kind if next.newline_before => {
                kind.is_word() || !starts_operand(kind) && !is_operator(kind)
            }
            kind => kind.is_word(),
        }
    }

    /// The rest of a handler, after `on`.
    pub(super) fn handler(&mut self, start: u32) -> Handler {
        let event = if self.tok.kind.is_keyword() && self.same_line() {
            self.reserved_name()
        } else if self.tok.kind.is_name() && self.same_line() {
            self.ident()
        } else {
            self.expected("the name of an event after `on`");
            self.missing_ident()
        };
        let has_params = self.at(T::LParen) && self.same_line();
        let params = if has_params {
            self.list("a parameter name", |p| {
                let mut param = Param::named(p.binding_name()?);
                if p.at(T::Colon) {
                    // Any type can be carried, so `drop` says which one it takes.
                    if event.name == "drop" {
                        p.bump();
                        param.ty = Some(p.ty_after("`:`"));
                    } else {
                        p.typed_handler_param();
                    }
                }
                Some(param)
            })
        } else {
            Vec::new()
        };
        let guard = (self.at(T::If) && self.same_line()).then(|| self.handler_guard());
        let passed_on = !has_params
            && guard.is_none()
            && !event.name.is_empty()
            && matches!(self.tok.kind, T::Comma | T::RParen);
        let (body, arrow) = match self.tok.kind {
            _ if passed_on => (self.missing_block(), false),
            T::FatArrow => {
                self.bump();
                self.handler_body(event)
            }
            T::LBrace => (self.beside(Self::block), false),
            T::Colon | T::Eq | T::Arrow if self.same_line() => {
                self.odd_handler_separator(event);
                self.handler_body(event)
            }
            _ => {
                if !event.name.is_empty() {
                    self.expected("`=>` or `{` and what to do");
                }
                (self.missing_block(), false)
            }
        };
        Handler {
            span: self.span_from(start),
            event,
            params,
            guard,
            body,
            arrow,
            passed_on,
        }
    }

    /// `if k.is(.enter)`, at `if`.
    fn handler_guard(&mut self) -> Guard {
        let start = self.tok.span.start;
        self.bump();
        let cond = self.guard_condition("`if`");
        Guard {
            span: self.span_from(start),
            cond,
        }
    }

    /// `(p: Pointer)`: the event declares the types.
    #[cold]
    fn typed_handler_param(&mut self) {
        let colon = self.tok.span;
        let end = self.scan_type(self.pos + 1, 0).unwrap_or(self.pos + 1);
        while self.pos < end && !is_closer(self.tok.kind) {
            self.bump();
        }
        let span = colon.to(self.prev.span);
        self.report(
            Diagnostic::error(
                "syntax.handler",
                span,
                "handler parameters have no types; the event declares them",
            )
            .fix(FixStatus::Certain, "remove the type", span, ""),
        );
    }

    /// `on click: …`, `on click = …`
    #[cold]
    fn odd_handler_separator(&mut self, event: Ident) {
        let span = self.tok.span;
        let edit = self.edit(self.prev.span.end, span.end, " =>");
        self.bump();
        self.report(
            Diagnostic::error(
                "syntax.handler",
                span,
                format!("a handler is written `on {} => …`", event.name),
            )
            .fix_edits(FixStatus::Certain, "write `=>`", vec![edit]),
        );
    }

    fn handler_body(&mut self, event: Ident) -> (Block, bool) {
        let start = self.tok.span.start;
        let (block, arrow) = self.arrow_body();
        if arrow
            && let [stmt] = block.stmts.as_slice()
            && let StmtKind::Expr(expr) = &stmt.kind
            && let ExprKind::Lambda(lambda) = &expr.kind
        {
            self.lambda_as_handler(start, event, lambda);
        }
        if arrow && self.at(T::Semi) && self.ctx.free {
            self.sequence_after_arrow(start);
        }
        (block, arrow)
    }

    /// `on click => () => save()`
    #[cold]
    #[inline(never)]
    fn lambda_as_handler(&mut self, start: u32, event: Ident, lambda: &Lambda) {
        let edit = self.edit(start, lambda.body.span.start, "");
        let mut diagnostic = Diagnostic::error(
            "syntax.handler",
            Span::new(self.file, start, lambda.body.span.start.max(start)),
            "what follows `=>` runs when the event happens; it is not a function",
        );
        if lambda.params.is_empty() {
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "remove `() =>`", vec![edit]);
        } else {
            let names: Vec<Ident> = lambda.params.iter().map(|p| p.name).collect();
            let text = format!("{} => ", name_list(&names));
            let edit = self.edit(event.span.end, lambda.body.span.start, text);
            diagnostic = diagnostic.fix_edits(
                FixStatus::Certain,
                "name the parameters after the event",
                vec![edit],
            );
        }
        self.report(diagnostic);
    }

    /// `on click => a(); b()`
    #[cold]
    fn sequence_after_arrow(&mut self, start: u32) {
        let semi = self.tok.span;
        while !(self.at(T::Comma) || is_closer(self.tok.kind)) {
            self.skip_one();
        }
        let edits = vec![
            self.edit(start, start, "{ "),
            self.edit(self.prev.span.end, self.prev.span.end, " }"),
        ];
        self.report(
            Diagnostic::error(
                "syntax.handler",
                semi,
                "`=>` takes one statement; several go between braces",
            )
            .fix_edits(FixStatus::Certain, "add braces", edits),
        );
    }

    /// `onClick: …`, `on_click = …` and the like, at the name.
    #[cold]
    fn foreign_handler(&mut self, event: String) -> Arg {
        let start = self.tok.span.start;
        self.foreign_handler_from(start, event)
    }

    #[cold]
    fn foreign_handler_from(&mut self, start: u32, event: String) -> Arg {
        let word = Span::new(self.file, start, self.tok.span.end);
        self.bump();
        self.bump();
        let value_start = self.tok.span.start.max(self.prev.span.end);
        let mut fix = Vec::new();
        let mut params = Vec::new();
        let (body, arrow) = if self.at(T::LBrace) {
            let mut block = self.beside(Self::block);
            match only_function(&mut block) {
                // `onClick={() => save()}`: these braces are around a value, and not around statements.
                Some(value) => {
                    let end = self.prev.span.end;
                    let mut diagnostic = foreign_handler(word, self.slice(word), &event, &value);
                    for fix in &mut diagnostic.fixes {
                        match fix.edits.last_mut() {
                            Some(last) if last.span.end == value.span.end => last.span.end = end,
                            _ => fix.edits.push(self.edit(value.span.end, end, "")),
                        }
                    }
                    self.report(diagnostic);
                    let (body, arrow, names) = handler_of(value);
                    params = names;
                    (body, arrow)
                }
                None => {
                    fix.push(self.edit(start, value_start, format!("on {event} ")));
                    (block, false)
                }
            }
        } else if let Some(value) = self.params_and_body() {
            self.report(foreign_handler(word, self.slice(word), &event, &value));
            let (body, arrow, names) = handler_of(value);
            params = names;
            (body, arrow)
        } else if self.starts_operand() {
            let (mut block, arrow) = self.arrow_body();
            let is_value =
                matches!(block.stmts.as_slice(), [stmt] if matches!(stmt.kind, StmtKind::Expr(_)));
            match block.stmts.pop() {
                Some(Stmt {
                    kind: StmtKind::Expr(value),
                    ..
                }) if is_value => {
                    let diagnostic = foreign_handler(word, self.slice(word), &event, &value);
                    self.report(diagnostic);
                    let (body, arrow, names) = handler_of(value);
                    params = names;
                    (body, arrow)
                }
                // `onClick: count = count + 1`
                stmt => {
                    block.stmts.extend(stmt);
                    fix.push(self.edit(start, value_start, format!("on {event} => ")));
                    (block, arrow)
                }
            }
        } else {
            self.expected("what to do");
            fix.push(self.edit(start, value_start, format!("on {event} => ")));
            (self.missing_block(), true)
        };
        if !fix.is_empty() {
            self.report(written_with_on(word, &event, FixStatus::Certain, fix));
        }
        let event = Ident {
            name: event.as_str().into(),
            span: word,
        };
        let span = self.span_from(start);
        let handler = Handler {
            span,
            event,
            params: params.into_iter().map(Param::named).collect(),
            guard: None,
            body,
            arrow,
            passed_on: false,
        };
        Arg {
            span,
            kind: ArgKind::On(handler),
        }
    }

    // `use`.

    /// What follows `use`.
    pub(super) fn use_rest(&mut self) -> Use {
        let name = self.path();
        let args = if self.at(T::LParen) && self.same_line() {
            self.deeper(Self::args)
        } else {
            None
        };
        Use { name, args }
    }
}

/// `(a, b)`, or nothing for no names.
fn name_list(names: &[Ident]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = names.iter().map(|n| n.name.as_str()).collect();
    format!("({})", names.join(", "))
}

/// The function in `{() => save()}` or `{save}`, if there is nothing else in the braces. This takes it out of the block.
fn only_function(block: &mut Block) -> Option<Expr> {
    let [stmt] = block.stmts.as_slice() else {
        return None;
    };
    let StmtKind::Expr(value) = &stmt.kind else {
        return None;
    };
    let is_function = matches!(
        value.kind,
        ExprKind::Lambda(_) | ExprKind::Name(_) | ExprKind::Member { .. }
    );
    match block.stmts.pop_if(|_| is_function)?.kind {
        StmtKind::Expr(value) => Some(value),
        _ => None,
    }
}

/// What a handler does that was written as a value: its body, whether that comes after `=>`, and its parameters.
fn handler_of(value: Expr) -> (Block, bool, Vec<Ident>) {
    let span = value.span;
    match value.kind {
        ExprKind::Lambda(lambda) => {
            let params = lambda.params.iter().map(|p| p.name).collect();
            match lambda.body.kind {
                ExprKind::Block(block) => {
                    let is_bare = block.is_bare();
                    (block, is_bare, params)
                }
                _ => (one_expr(lambda.body), true, params),
            }
        }
        ExprKind::Name(_) | ExprKind::Member { .. } => {
            let call = ExprKind::Call(Box::new(Call {
                callee: value,
                type_args: Vec::new(),
                args: Some(Vec::new()),
                args_span: None,
                children: None,
            }));
            (one_expr(Expr { span, kind: call }), true, Vec::new())
        }
        _ => (one_expr(value), true, Vec::new()),
    }
}

/// A block holding only `expr`.
fn one_expr(expr: Expr) -> Block {
    Block {
        span: expr.span,
        stmts: vec![Stmt {
            span: expr.span,
            kind: StmtKind::Expr(expr),
        }],
    }
}

fn known_event(name: &str) -> Option<&'static str> {
    EVENTS.iter().find(|(n, _)| *n == name).map(|(_, e)| *e)
}

/// What to say about `on_click: save` in the arguments of a view that has no property `on_click`, if `on_click` is
/// the name of a well-known event.
pub fn handler_like_property(name: Ident, value: &Expr) -> Option<Diagnostic> {
    let event = foreign_event(name.name.as_str())?;
    let written = name.name.as_str();
    Some(foreign_handler(name.span, written, &event, value))
}

/// The message for `onClick: value`, where `name` is the place of `onClick`, and `written` the name itself.
fn foreign_handler(name: Span, written: &str, event: &str, value: &Expr) -> Diagnostic {
    // `hover` comes twice, and says with a `bool` which of the two it is.
    let status = match event {
        "hover" if !written.to_lowercase().ends_with("hover") => FixStatus::Likely,
        _ => FixStatus::Certain,
    };
    let edit = |start: u32, end: u32, text: String| Edit {
        span: Span::new(name.file, start, end),
        text,
    };
    let (start, end) = (name.start, value.span.end);
    match &value.kind {
        ExprKind::Lambda(lambda) => {
            let params: Vec<Ident> = lambda.params.iter().map(|p| p.name).collect();
            let sign = match &lambda.body.kind {
                ExprKind::Block(block) if !block.is_bare() => " ",
                _ => " => ",
            };
            let text = format!("on {event}{}{sign}", name_list(&params));
            let edits = vec![edit(start, lambda.body.span.start, text)];
            written_with_on(name, event, status, edits)
        }
        // A function is passed: the handler calls it.
        ExprKind::Name(_) | ExprKind::Member { .. } => {
            let argument = if event == "change" { "(value)" } else { "" };
            let call = if argument.is_empty() { "()" } else { argument };
            let edits = vec![
                edit(start, value.span.start, format!("on {event}{argument} => ")),
                edit(end, end, call.to_owned()),
            ];
            written_with_on(name, event, FixStatus::Likely, edits)
        }
        // `@click="save()"`, from Vue: what is in the quotes is meant. One that never ends can be a single `"`.
        ExprKind::Str(_) if end - value.span.start > 1 => {
            let edits = vec![
                edit(start, value.span.start + 1, format!("on {event} => ")),
                edit(end - 1, end, String::new()),
            ];
            written_with_on(name, event, FixStatus::Likely, edits)
        }
        _ => {
            let edits = vec![edit(start, value.span.start, format!("on {event} => "))];
            written_with_on(name, event, status, edits)
        }
    }
}

fn written_with_on(name: Span, event: &str, status: FixStatus, edits: Vec<Edit>) -> Diagnostic {
    Diagnostic::error(
        "syntax.handler",
        name,
        format!("a handler is written `on {event} => …`"),
    )
    .fix_edits(status, format!("write `on {event}`"), edits)
}

/// The event meant by `onClick`, `on_click`, `onValueChange`, … Names in snake_case only count when they are
/// well-known events, because a property may be called `on_air`.
pub(super) fn foreign_event(name: &str) -> Option<String> {
    let rest = name.strip_prefix("on")?;
    if rest.starts_with(|c: char| c.is_ascii_uppercase()) {
        let event = to_snake(rest);
        return Some(known_event(&event).map_or(event, str::to_owned));
    }
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    if rest.is_empty() {
        return None;
    }
    let joined = name.strip_prefix("on_").is_none();
    EVENTS
        .iter()
        .find(|(n, _)| {
            if joined {
                n.replace('_', "") == rest
            } else {
                *n == rest
            }
        })
        .map(|(_, event)| (*event).to_owned())
}

/// True for operators between two values that can't start one.
fn is_operator(kind: T) -> bool {
    matches!(
        kind,
        T::QuestionQuestion
            | T::QuestionDot
            | T::PipePipe
            | T::AmpAmp
            | T::EqEq
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Gt
            | T::Ge
            | T::DotDot
            | T::DotDotLt
            | T::Pipe
            | T::Caret
            | T::Amp
            | T::Shl
            | T::Plus
            | T::Star
            | T::Slash
            | T::Percent
    )
}
