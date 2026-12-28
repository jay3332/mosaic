//! What follows an operand: members, calls, children blocks, indexes and `?`.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::Parser;
use super::expr::starts_operand;
use super::naming::to_upper;
use crate::ast::{Call, Expr, ExprKind, Ident, Type};
use crate::token::TokenKind as T;

/// Views of the library with children, whose names nobody gives to a value in front of a `{`.
const VIEWS: &[&str] = &[
    "Row", "Column", "Box", "Grid", "Flow", "Scroll", "Layer", "Button", "Card", "Dialog",
];

impl Parser<'_> {
    /// An operand and everything attached to it.
    pub(super) fn postfix(&mut self) -> Expr {
        let outer = std::mem::replace(&mut self.height, 0);
        let mut expr = self.primary();
        loop {
            match self.tok.kind {
                T::Dot | T::QuestionDot => expr = self.member_access(expr),
                T::LParen if self.same_line() => expr = self.call(expr, Vec::new()),
                T::LBracket if self.same_line() => expr = self.index(expr),
                T::LBrace if self.same_line() && !self.ctx.head => match self.children(expr) {
                    Ok(call) => expr = call,
                    Err(same) => {
                        expr = same;
                        break;
                    }
                },
                T::Lt if self.touching() && self.prev.kind.is_word() => {
                    let Some(types) = self.call_type_args() else {
                        // Reported and skipped, as in `List<int>.empty`.
                        if self.at(T::Dot) {
                            continue;
                        }
                        break;
                    };
                    expr = if self.at(T::LParen) {
                        self.call(expr, types)
                    } else {
                        self.check_component_path(&expr);
                        self.children_after(expr, types)
                    };
                }
                T::Question if self.same_line() && !self.at_elvis() && !self.at_ternary() => {
                    self.bump();
                    if self.wrap() {
                        expr = Expr {
                            span: self.span_from(expr.span.start),
                            kind: ExprKind::Try(Box::new(expr)),
                        };
                    }
                }
                T::Not if self.touching() => self.force_unwrap(),
                T::Star if self.second_touches(T::Star) && self.same_line() => {
                    expr = self.double_star(expr);
                }
                T::Arrow if self.touching() && self.at_pointer_access() => {
                    self.pointer_access();
                    expr = self.member_access(expr);
                }
                T::Colon if self.at_double_colon() => {
                    if !self.double_colon() {
                        break;
                    }
                }
                _ => break,
            }
        }
        self.height = outer.max(self.height);
        expr
    }

    /// The name after a `.`, which may be a keyword. Without one on the same line the name is empty, which is what
    /// an editor sees right after the dot is typed.
    pub(super) fn member_name(&mut self) -> Ident {
        if self.same_line() && self.tok.kind.is_word() {
            return self.ident();
        }
        self.expected("a name after `.`");
        self.missing_ident()
    }

    fn member_access(&mut self, object: Expr) -> Expr {
        let optional = self.at(T::QuestionDot);
        self.bump();
        if self.at(T::Await) && self.same_line() && self.nth(1) != T::LParen {
            return self.postfix_await(object);
        }
        let name = if self.at(T::Number) && self.touching() {
            self.ident()
        } else {
            self.member_name()
        };
        if !self.wrap() {
            return object;
        }
        Expr {
            span: self.span_from(object.span.start),
            kind: ExprKind::Member {
                object: Box::new(object),
                name,
                optional,
            },
        }
    }

    /// `x.await`, from Rust.
    #[cold]
    #[inline(never)]
    fn postfix_await(&mut self, object: Expr) -> Expr {
        let dot = self.prev.span;
        let word = self.tok.span;
        self.bump();
        // `await a.b` waits for `a.b`.
        let goes_on = matches!(self.tok.kind, T::Dot | T::QuestionDot)
            || matches!(self.tok.kind, T::LParen | T::LBracket) && self.touching()
            || self.at(T::Question) && matches!(self.nth(1), T::Dot);
        let (before, after) = if goes_on {
            ("(await ", ")")
        } else {
            ("await ", "")
        };
        let edits = vec![
            self.edit(object.span.start, object.span.start, before),
            self.edit(dot.start, word.end, after),
        ];
        self.report(
            Diagnostic::error("syntax.keyword", word, "`await` is written before the call")
                .fix_edits(FixStatus::Certain, "move `await` to the front", edits),
        );
        if !self.wrap() {
            return object;
        }
        Expr {
            span: self.span_from(object.span.start),
            kind: ExprKind::Await(Box::new(object)),
        }
    }

    fn call(&mut self, callee: Expr, type_args: Vec<Type>) -> Expr {
        let open = self.tok.span.start;
        let pattern = match &callee.kind {
            ExprKind::Member { name, .. } => name.name == "reaches",
            ExprKind::Implied(_) => self.ctx.pattern,
            _ => false,
        };
        let args = self.within(
            super::Ctx {
                pattern,
                ..self.ctx
            },
            Self::args,
        );
        if !self.wrap() {
            return callee;
        }
        Expr {
            span: self.span_from(callee.span.start),
            kind: ExprKind::Call(Box::new(Call {
                args_span: Some(self.span_from(open)),
                callee,
                type_args,
                args: Some(args),
                children: None,
            })),
        }
    }

    #[inline(never)]
    fn index(&mut self, object: Expr) -> Expr {
        let open = self.pos;
        let list = object.span;
        let mut parts = self.list("an index", |p| {
            let index = p.starts_operand().then(|| p.expr());
            if p.at_foreign_slice() {
                return p.foreign_slice(list, open, index);
            }
            index
        });
        if parts.len() == 1 {
            self.lonely_comma("an index is a single value, without a comma");
        }
        if parts.len() > 1 {
            let span = self.tokens[open].span.to(self.prev.span);
            self.report(Diagnostic::error(
                "syntax.expected",
                span,
                "an index is a single value; nested lists are read with `a[i][j]`",
            ));
        }
        let index = if parts.is_empty() {
            if self.pair(open) == Some(self.pos.saturating_sub(1)) && !self.quiet() {
                let span = self.tokens[open].span.to(self.prev.span);
                self.report(Diagnostic::error(
                    "syntax.expected",
                    span,
                    "an index is missing between the brackets",
                ));
            }
            Expr {
                span: self.tokens[open].span.at_end(),
                kind: ExprKind::Error,
            }
        } else {
            parts.swap_remove(0)
        };
        if !self.wrap() {
            return object;
        }
        Expr {
            span: self.span_from(object.span.start),
            kind: ExprKind::Index(Box::new(object), Box::new(index)),
        }
    }

    // Type arguments.

    /// At `<` right after a name: the type arguments of a call, or `None` when it is a comparison.
    #[inline(never)]
    fn call_type_args(&mut self) -> Option<Vec<Type>> {
        let end = self.scan_type_args(self.pos, 0)?;
        let next = self.tokens.get(end)?;
        match next.kind {
            T::LParen if !next.newline_before => Some(self.type_args()),
            T::LBrace if !next.newline_before && !self.ctx.head && self.after_upper() => {
                Some(self.type_args())
            }
            T::Dot if self.after_upper() => {
                let span = Span::new(
                    self.file,
                    self.tok.span.start,
                    self.tokens[end - 1].span.end,
                );
                self.report(
                    Diagnostic::error(
                        "syntax.type_args",
                        span,
                        "type arguments are only written on calls",
                    )
                    .note("Here they come from the arguments or from the expected type.")
                    .fix(FixStatus::Likely, "remove them", span, ""),
                );
                self.type_args();
                None
            }
            _ => None,
        }
    }

    /// True when the last token starts with an upper-case letter.
    fn after_upper(&self) -> bool {
        self.slice(self.prev.span).starts_with(char::is_uppercase)
    }

    // Children.

    /// At `{` after an operand. Gives the operand back when the brace isn't for it.
    fn children(&mut self, callee: Expr) -> Result<Expr, Expr> {
        let Some(name) = called_name(&callee) else {
            return Err(callee);
        };
        if self.slice(name).starts_with(char::is_uppercase) {
            self.check_component_path(&callee);
            return Ok(self.children_after(callee, Vec::new()));
        }
        if name.is_empty() {
            return Err(callee);
        }
        Ok(self.odd_children(callee, name))
    }

    /// What takes children is named by a path such as `Card` or `charts.Bar`.
    fn check_component_path(&mut self, callee: &Expr) {
        let mut path = match &callee.kind {
            ExprKind::Call(call) => &call.callee,
            _ => callee,
        };
        let mut last = true;
        loop {
            match &path.kind {
                ExprKind::Name(_) => {
                    if !last && self.slice(path.span).starts_with(char::is_uppercase) {
                        break;
                    }
                    return;
                }
                ExprKind::Member {
                    object,
                    name,
                    optional: false,
                } if last || !self.slice(name.span).starts_with(char::is_uppercase) => {
                    path = object;
                    last = false;
                }
                _ => break,
            }
        }
        let brace = self.tok.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.children",
            brace,
            "only a component takes children, which is named directly as in `Card { … }`",
        );
        if let ExprKind::Implied(name) = &path.kind {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("write `{}`", name.name),
                Span::new(self.file, path.span.start, name.span.start),
                "",
            );
        }
        self.report(diagnostic);
    }

    /// `f { x in … }` or `row { … }`
    #[cold]
    fn odd_children(&mut self, callee: Expr, name: Span) -> Expr {
        if let Some(names) = self.at_trailing_closure() {
            return self.trailing_closure(callee, names);
        }
        let text = self.slice(name);
        let mut diagnostic = Diagnostic::error(
            "syntax.children",
            self.tok.span,
            format!("only names in UpperCamelCase take children, so `{{` can't follow `{text}`"),
        );
        let upper = to_upper(text);
        if text == "when" && matches!(callee.kind, ExprKind::Call(_)) {
            return self.kotlin_when(callee);
        }
        let called = match &callee.kind {
            ExprKind::Call(call) => &call.callee.kind,
            kind => kind,
        };
        let is_member = matches!(called, ExprKind::Member { .. });
        let is_view = VIEWS.contains(&upper.as_str());
        if is_member && !is_view {
            return self.trailing_closure(callee, self.implied_closure());
        }
        if !is_view && let Some(note) = starts_work(text) {
            self.report(diagnostic.note(note));
            return self.children_after(callee, Vec::new());
        }
        // `_Row` is something else than the `Row` of the library, and `名` has no upper case.
        let is_other = text.starts_with('_') || upper == text;
        if is_view && !is_other {
            diagnostic = diagnostic.fix(
                if is_member {
                    FixStatus::Likely
                } else {
                    FixStatus::Certain
                },
                format!("write `{upper}`"),
                name,
                upper.clone(),
            );
        } else if matches!(callee.kind, ExprKind::Call(_)) {
            diagnostic = diagnostic
                .note("A statement starts with `if`, `for`, `while` or `match` to have a body.");
        } else if !upper.is_empty() && !is_other {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("write `{upper}`"),
                name,
                upper.clone(),
            );
        }
        self.report(diagnostic);
        self.children_after(callee, Vec::new())
    }

    /// Attaches a block that starts on the next line.
    pub(super) fn attach_block(&mut self, callee: Expr) -> Expr {
        self.children_after(callee, Vec::new())
    }

    /// Attaches the block at the current token to `callee`.
    fn children_after(&mut self, callee: Expr, type_args: Vec<Type>) -> Expr {
        let open = self.pos;
        let block = self.beside(Self::block);
        let start = callee.span.start;
        let args = match &callee.kind {
            ExprKind::Call(call) if call.children.is_none() => call.args_span,
            _ => None,
        };
        let name = called_name(&callee).unwrap_or(callee.span);
        let strays = self.take_strays(open, name, args, &block);
        match callee.kind {
            ExprKind::Call(mut call) if call.children.is_none() && type_args.is_empty() => {
                if let Some(last) = strays.last() {
                    call.args_span = call.args_span.map(|s| s.to(last.span));
                    call.args.get_or_insert_default().extend(strays);
                }
                call.children = Some(block);
                Expr {
                    span: self.span_from(start),
                    kind: ExprKind::Call(call),
                }
            }
            _ => {
                if !self.wrap() {
                    return callee;
                }
                Expr {
                    span: self.span_from(start),
                    kind: ExprKind::Call(Box::new(Call {
                        callee,
                        type_args,
                        args: (!strays.is_empty()).then_some(strays),
                        args_span: None,
                        children: Some(block),
                    })),
                }
            }
        }
    }

    // Ternaries and other habits.

    /// At `?`: true for `a ? b : c`.
    pub(super) fn at_ternary(&self) -> bool {
        let first = self.nth_token(1);
        if self.touching() && first.kind == T::LParen && first.span.start == self.tok.span.end {
            // `Track?(id: 0)`
            return false;
        }
        let spaced = first.span.start > self.tok.span.end;
        if self.touching() && first.kind == (if spaced { T::Dot } else { T::LBracket }) {
            // `a? .b`, whose line break the formatter has taken away, and `a?[0]`
            return false;
        }
        let operand = starts_operand(first.kind)
            && !matches!(
                first.kind,
                T::Plus | T::Star | T::Amp | T::Pipe | T::PipePipe | T::Lt | T::LBrace
            )
            // `a? - b`
            && !(first.kind == T::Minus && self.nth_token(2).span.start > first.span.end);
        if !operand || first.newline_before {
            return false;
        }
        let mut depth = 0u32;
        let mut prev = T::Question;
        for token in self.tokens[self.pos + 1..].iter().take(256) {
            let after = std::mem::replace(&mut prev, token.kind);
            match token.kind {
                T::LParen | T::LBracket | T::LBrace | T::StrStart => depth += 1,
                T::RParen | T::RBracket | T::RBrace | T::StrEnd if depth > 0 => depth -= 1,
                T::Colon if depth == 0 => return true,
                T::RParen
                | T::RBracket
                | T::RBrace
                | T::StrEnd
                | T::StrClose
                | T::Comma
                | T::Semi
                | T::Eof => {
                    if depth == 0 {
                        return false;
                    }
                }
                kind if depth == 0 && token.newline_before => {
                    // The next statement or field, unless it is the operand of an operator.
                    let ended = ends_operand(after) && kind.is_word();
                    if ended || kind.is_keyword() {
                        return false;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// `a ? b : c`, at `?`.
    #[cold]
    pub(super) fn ternary(&mut self, cond: Expr) -> Expr {
        let question = self.tok.span;
        let start = cond.span.start;
        self.bump();
        let yes = self.expr();
        if !self.expect(T::Colon) {
            return cond;
        }
        let no = self.expr_after("`:`");
        // `a ? b : c ? d : e` is one mistake.
        let chained = matches!(no.kind, ExprKind::If(_))
            && self
                .diagnostics
                .last()
                .is_some_and(|d| d.code == "syntax.ternary" && d.span.start > no.span.start);
        let inner = if chained {
            self.diagnostics.pop()
        } else {
            None
        };
        let test = match &cond.kind {
            ExprKind::Paren(inner) => self.slice(inner.span),
            _ => self.slice(cond.span),
        };
        let mut edits = vec![
            self.edit(start, yes.span.start, format!("if {test} {{ ")),
            self.edit(
                yes.span.end,
                no.span.start,
                if chained { " } else " } else { " } else { " },
            ),
        ];
        match inner {
            Some(inner) => edits.extend(inner.fixes.into_iter().flat_map(|f| f.edits)),
            None => edits.push(self.edit(no.span.end, no.span.end, " }")),
        }
        // `[b? -1: 2]` can be meant as a map.
        let status = match self.ctx.key {
            true => FixStatus::Likely,
            false => FixStatus::Certain,
        };
        self.report(
            Diagnostic::error(
                "syntax.ternary",
                question,
                "a choice between two values is written `if c { a } else { b }`",
            )
            .fix_edits(status, "write `if`", edits),
        );
        super::foreign::choice(self.span_from(start), cond, yes, no)
    }

    /// `x!`, from Swift and TypeScript.
    #[cold]
    #[inline(never)]
    fn force_unwrap(&mut self) {
        let span = self.tok.span;
        if self.nth(1) == T::LBrace && self.slice(self.prev.span) == "select" {
            let whole = self.prev.span.to(span);
            self.report(
                Diagnostic::error(
                    "syntax.keyword",
                    whole,
                    "`first` waits for the first of several works, and is a function",
                )
                .note("With `import std.tasks.{first}`: `await first(() => a(), () => b())` ends the other one. If they give different things, let them give the cases of an `enum`."),
            );
            self.bump();
            self.skip_one();
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.unwrap",
            span,
            "an optional can't be forced; say what happens when it is `none`",
        )
        .note("Use `x ?? other`, `if let y = x { … }` or `let y = x else { return }`.");
        if self.nth(1) == T::Dot {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "give `none` when it is `none`",
                span,
                "?",
            );
        }
        self.report(diagnostic);
        self.bump();
    }

    /// `x ** 2`, from Python and JavaScript, at the first `*`.
    #[cold]
    #[inline(never)]
    fn double_star(&mut self, base: Expr) -> Expr {
        let sign = self.tok.span.to(self.nth_token(1).span);
        let from = self.prev.span.end;
        self.bump();
        self.bump();
        let exponent = if self.starts_operand() {
            // Stronger than any operator but signs.
            match self.deeper(|p| p.binary(u8::MAX)) {
                Some(expr) => expr,
                None => self.missing_expr(),
            }
        } else {
            self.expected("an expression after `**`");
            return base;
        };
        let edits = vec![
            self.edit(from, exponent.span.start, ".pow("),
            self.edit(exponent.span.end, exponent.span.end, ")"),
        ];
        self.report(
            Diagnostic::error("syntax.operator", sign, "a power is written `x.pow(y)`").fix_edits(
                FixStatus::Certain,
                "write `pow`",
                edits,
            ),
        );
        if !self.wrap() {
            return base;
        }
        let name = Ident {
            name: "pow".into(),
            span: sign,
        };
        let span = self.span_from(base.span.start);
        Expr {
            span,
            kind: ExprKind::Call(Box::new(Call {
                callee: Expr {
                    span: base.span.to(sign),
                    kind: ExprKind::Member {
                        object: Box::new(base),
                        name,
                        optional: false,
                    },
                },
                type_args: Vec::new(),
                args: Some(vec![crate::ast::Arg {
                    span: exponent.span,
                    kind: crate::ast::ArgKind::Value {
                        name: None,
                        mode: crate::ast::ArgMode::Plain,
                        value: exponent,
                    },
                }]),
                args_span: None,
                children: None,
            })),
        }
    }

    /// At `->` right after an operand: true for `a->b`, and not for `x -> x + 1`.
    fn at_pointer_access(&self) -> bool {
        let next = self.nth_token(1);
        next.kind.is_word() && next.span.start == self.tok.span.end
    }

    /// `a->b`, from C++ and PHP. Leaves the current token at `.`.
    #[cold]
    #[inline(never)]
    fn pointer_access(&mut self) {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                "members are read with `.`, not `->`",
            )
            .fix(FixStatus::Certain, "write `.`", span, "."),
        );
        self.tok.kind = T::Dot;
    }

    pub(super) fn at_double_colon(&self) -> bool {
        self.at(T::Colon) && self.touching() && self.second_touches(T::Colon)
    }

    /// `A::b` and `f::<T>(x)`, from Rust and C++. Leaves the current token at `.` or `<`.
    #[cold]
    #[inline(never)]
    pub(super) fn double_colon(&mut self) -> bool {
        let span = self.tok.span.to(self.nth_token(1).span);
        let after = self.nth(2);
        let better = match after {
            T::Lt => "",
            kind if kind.is_word() => ".",
            _ => return false,
        };
        // `tokio::select! { … }` is reported as a whole.
        if self.slice(self.nth_token(2).span) != "select" || self.nth(3) != T::Not {
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    span,
                    "parts of a name are joined with `.`",
                )
                .fix(
                    FixStatus::Certain,
                    if better.is_empty() {
                        "remove `::`"
                    } else {
                        "write `.`"
                    },
                    span,
                    better,
                ),
            );
        }
        self.bump();
        if better.is_empty() {
            self.bump();
            // The type arguments now follow the name directly.
            self.tok.span.start = self.prev.span.end;
            self.prev.kind = T::Ident;
        } else {
            self.tok.kind = T::Dot;
        }
        true
    }
}

/// Where the last name of what is called is.
fn called_name(callee: &Expr) -> Option<Span> {
    match &callee.kind {
        ExprKind::Name(_) => Some(callee.span),
        ExprKind::Member { name, .. } | ExprKind::Implied(name) => Some(name.span),
        ExprKind::Call(call) if call.children.is_none() => called_name(&call.callee),
        _ => None,
    }
}

/// True for the last token of a complete operand.
fn ends_operand(kind: T) -> bool {
    kind.is_word()
        || matches!(
            kind,
            T::Number
                | T::Char
                | T::Color
                | T::Str
                | T::StrEnd
                | T::RParen
                | T::RBracket
                | T::RBrace
                | T::Question
        )
}

/// What is written for a function of another language that starts the work in a block, or gives it a limit.
fn starts_work(name: &str) -> Option<&'static str> {
    Some(match name {
        "launch" | "async" | "go" | "coroutineScope" | "supervisorScope" | "runBlocking" => {
            "Work starts with the call of an `async func`: `load(id)` in a handler, and `spawn load(id)` in code that waits."
        }
        "withTimeout" | "withTimeoutOrNull" => {
            "`within(5s, () => load(id))` from `std.tasks` gives `none` when the work takes longer."
        }
        _ => return None,
    })
}
