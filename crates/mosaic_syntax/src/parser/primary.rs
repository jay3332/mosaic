//! Operands: literals, names, collections, parentheses, `match` and `render`.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::recover::is_closer;
use crate::ast::{Arm, Block, Expr, ExprKind, Ident, Match, Render, Stmt, StmtKind, StrPart};
use crate::lexer::{color_value, dedent, number_value, unescape};
use crate::token::TokenKind as T;

impl Parser<'_> {
    pub(super) fn primary(&mut self) -> Expr {
        let span = self.tok.span;
        let kind = match self.tok.kind {
            T::Ident => {
                if let Some(expr) = self.foreign_operand() {
                    return expr;
                }
                let name = self.ident();
                if self.touching() && matches!(self.tok.kind, T::Str | T::StrStart) {
                    self.string_prefix(name);
                    return self.string();
                }
                return Expr {
                    span,
                    kind: ExprKind::Name(name.name),
                };
            }
            T::Number => ExprKind::Number(number_value(self.word())),
            T::Str | T::StrStart => return self.string(),
            T::Dot => return self.implied(),
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::None => ExprKind::None,
            T::Char => ExprKind::Char(self.char_value()),
            T::Color => ExprKind::Color(color_value(self.word())),
            T::SelfWord => ExprKind::SelfValue,
            T::LParen => return self.paren(),
            T::LBracket => return self.collection(),
            T::If => return self.if_expr(),
            T::Match => return self.match_expr(),
            T::Render if self.nth(1).is_name() && !self.nth_token(1).newline_before => {
                return self.render();
            }
            T::Async => return self.async_operand(),
            T::LBrace if !self.ctx.head => return self.block_value(),
            T::Func if self.nth(1) == T::LParen => return self.function_literal(),
            T::Lt if self.at_jsx() => return self.jsx(),
            T::Underscore => {
                self.report(Diagnostic::error(
                    "syntax.expected",
                    span,
                    "`_` stands for a value nobody needs, so it can't be read",
                ));
                ExprKind::Error
            }
            T::Pipe | T::PipePipe => return self.bar_closure(),
            T::Amp | T::Star | T::Plus if !self.nth_token(1).newline_before => {
                return self.prefix_junk();
            }
            T::Dollar | T::AtSign => return self.sigil(),
            T::Raw | T::Bind if self.at_prefix() => return self.misplaced_mode(),
            kind if kind.is_name() => {
                let name = self.ident();
                return Expr {
                    span,
                    kind: ExprKind::Name(name.name),
                };
            }
            _ => {
                self.expected("an expression");
                return self.missing_expr();
            }
        };
        self.bump();
        Expr { span, kind }
    }

    /// `.name`
    fn implied(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let name = self.member_name();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Implied(name),
        }
    }

    /// `async` after an operator: a function there needs parentheses, which `expr_here` can't see.
    #[cold]
    fn async_operand(&mut self) -> Expr {
        self.expected("a value; put parentheses around the `async` function");
        self.bump();
        self.missing_expr()
    }

    /// `raw x` or `bind x` inside a value.
    #[cold]
    fn misplaced_mode(&mut self) -> Expr {
        let span = self.tok.span;
        let word = self.word();
        self.report(
            Diagnostic::error(
                "syntax.mode",
                span,
                format!("`{word}` goes right after the name of an argument"),
            )
            .note(if self.at(T::Raw) {
                "For example `background: raw if dark { #101010 } else { #f0f0f0 }`."
            } else {
                "For example `value: bind query`."
            }),
        );
        self.bump();
        match self.deeper(|p| p.binary(0)) {
            Some(expr) => expr,
            None => self.missing_expr(),
        }
    }

    // Text.

    /// The value of a character token. The lexer has reported malformed ones.
    pub(super) fn char_value(&self) -> char {
        let raw = self.word();
        let raw = raw.strip_prefix('\'').unwrap_or(raw);
        let raw = raw.strip_suffix('\'').unwrap_or(raw);
        let mut text = String::new();
        unescape(raw, &mut text);
        text.chars().next().unwrap_or('\u{fffd}')
    }

    /// A string, at its first token.
    pub(super) fn string(&mut self) -> Expr {
        let start = self.tok.span.start;
        if self.at(T::Str) {
            let token = self.tok;
            let raw = self.slice(token.span);
            self.bump();
            let quote = if raw.starts_with("\"\"\"") { 3 } else { 1 };
            let end = raw.len() - if token.broken { 0 } else { quote };
            let raw = &raw[quote.min(end)..end];
            let mut parts = Vec::new();
            if !raw.is_empty() {
                let text = if quote == 3 {
                    let mut text = String::with_capacity(raw.len());
                    unescape(&dedent(&[raw])[0], &mut text);
                    text
                } else if raw.contains('\\') {
                    let mut text = String::with_capacity(raw.len());
                    unescape(raw, &mut text);
                    text
                } else {
                    raw.to_owned()
                };
                if !text.is_empty() {
                    parts.push(StrPart::Text(text));
                }
            }
            return Expr {
                span: token.span,
                kind: ExprKind::Str(parts),
            };
        }
        let triple = self.tok.span.len() == 3;
        self.bump();
        // Text pieces and the expressions between them: `pieces.len() == exprs.len() + 1`.
        let mut pieces = vec![""];
        let mut exprs = Vec::new();
        loop {
            match self.tok.kind {
                T::StrText => {
                    if let Some(last) = pieces.last_mut() {
                        *last = self.word();
                    }
                    self.bump();
                }
                T::StrName => {
                    exprs.push(self.interpolated_name());
                    pieces.push("");
                }
                T::StrOpen => {
                    exprs.push(self.interpolation());
                    pieces.push("");
                }
                T::StrEnd => {
                    self.bump();
                    break;
                }
                // The lexer closes every string, so this is only a safeguard.
                _ => break,
            }
        }
        let texts = if triple {
            dedent(&pieces)
        } else {
            pieces.iter().map(|p| (*p).to_owned()).collect()
        };
        let mut parts = Vec::with_capacity(exprs.len() * 2 + 1);
        let mut exprs = exprs.into_iter();
        for raw in texts {
            let text = if raw.contains(['\\', '\r']) {
                let mut text = String::with_capacity(raw.len());
                unescape(&raw, &mut text);
                text
            } else {
                raw
            };
            if !text.is_empty() {
                parts.push(StrPart::Text(text));
            }
            parts.extend(exprs.next().map(StrPart::Expr));
        }
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Str(parts),
        }
    }

    /// `$name` in a string.
    fn interpolated_name(&mut self) -> Expr {
        let mut span = self.tok.span;
        span.start += 1;
        let text = self.slice(span);
        let word = T::of_word(text);
        let kind = if word == T::SelfWord {
            ExprKind::SelfValue
        } else {
            ExprKind::Name(self.names.get(text))
        };
        if word.is_keyword() {
            let at = self.tok.span.at_start();
            self.report(
                Diagnostic::error(
                    "syntax.interpolation",
                    self.tok.span,
                    format!("`{text}` is a keyword, so `${text}` can't be a value"),
                )
                .fix(FixStatus::Likely, "write a plain `$`", at, "\\"),
            );
        }
        self.bump();
        Expr { span, kind }
    }

    /// `${e}` in a string.
    fn interpolation(&mut self) -> Expr {
        let open = self.tok.span;
        self.bump();
        let expr = if self.at(T::StrClose) {
            if !self.quiet() {
                let span = open.to(self.tok.span);
                self.report(
                    Diagnostic::error(
                        "syntax.interpolation",
                        span,
                        "nothing is between the braces",
                    )
                    .fix(FixStatus::Likely, "remove it", span, ""),
                );
            }
            self.missing_expr()
        } else {
            self.beside(|p| p.within(super::Ctx::PAREN, Self::expr))
        };
        if !self.at(T::StrClose) && !self.at(T::Eof) {
            self.expected("`}` after the value");
            while !matches!(self.tok.kind, T::StrClose | T::Eof) {
                self.skip_one();
            }
            self.hush();
        }
        self.eat(T::StrClose);
        expr
    }

    // Brackets.

    /// `(e)` or `(a, b)`
    fn paren(&mut self) -> Expr {
        let start = self.tok.span.start;
        let mut parts = self.list("an expression", |p| p.starts_operand().then(|| p.expr()));
        let span = self.span_from(start);
        let kind = match parts.len() {
            0 => {
                if !self.quiet() {
                    self.report(
                        Diagnostic::error(
                            "syntax.expected",
                            span,
                            "`()` is not a value; an expression is missing",
                        )
                        .note("A function without parameters is written `() => …`."),
                    );
                }
                ExprKind::Error
            }
            1 => ExprKind::Paren(Box::new(parts.swap_remove(0))),
            _ => ExprKind::Tuple(parts),
        };
        Expr { span, kind }
    }

    /// `[a, b]`, `[k: v]`, `[]` or `[:]`
    fn collection(&mut self) -> Expr {
        let start = self.tok.span.start;
        if self.nth(1) == T::Colon && self.nth(2) == T::RBracket {
            self.bump();
            self.bump();
            self.bump();
            return Expr {
                span: self.span_from(start),
                kind: ExprKind::Map(Vec::new()),
            };
        }
        let mut values = Vec::new();
        let mut entries = Vec::new();
        self.list("a value", |p| {
            if !p.starts_operand() {
                return None;
            }
            let first = p.expr();
            if p.at(T::Colon) {
                p.bump();
                let value = p.expr_after("`:`");
                if !values.is_empty() {
                    p.mixed_map(first.span);
                }
                entries.push((first, value));
            } else if entries.is_empty() {
                if p.at(T::For) {
                    p.comprehension(start, &first);
                }
                values.push(first);
            } else {
                p.mixed_map(first.span);
            }
            None::<()>
        });
        Expr {
            span: self.span_from(start),
            kind: if entries.is_empty() {
                ExprKind::List(values)
            } else {
                ExprKind::Map(entries)
            },
        }
    }

    #[cold]
    fn mixed_map(&mut self, span: mosaic_base::Span) {
        if self.quiet() {
            return;
        }
        self.report(Diagnostic::error(
            "syntax.expected",
            span,
            "either every entry has a `key:` or none has",
        ));
    }

    /// `[f(x) for x in xs if c]`, from Python, at `for`.
    #[cold]
    fn comprehension(&mut self, start: u32, value: &Expr) {
        let word = self.tok.span;
        let value = self.slice(value.span);
        self.bump();
        let simple = self.tok.kind.is_name() && self.nth(1) == T::In;
        let name = self.word();
        if simple {
            self.bump();
            self.bump();
        }
        let from = self.tok.span.start;
        let filter = (self.pos..self.tokens.len())
            .map(|i| self.tokens[i])
            .take_while(|t| !is_closer(t.kind))
            .find(|t| t.kind == T::If);
        while !(is_closer(self.tok.kind) || self.at(T::Comma)) {
            self.skip_one();
        }
        self.hush();
        let mut diagnostic = Diagnostic::error(
            "syntax.comprehension",
            word,
            "a list is made from another with `map` and `filter`",
        );
        if simple && self.at(T::RBracket) {
            let end = self.prev.span.end;
            let list_end = filter.map_or(end, |t| t.span.start);
            let mut text = self.text[from as usize..list_end.max(from) as usize]
                .trim()
                .to_owned();
            if let Some(filter) = filter {
                let cond = self.text[filter.span.end as usize..end as usize].trim();
                text = format!("{text}.filter({name} => {cond})");
            }
            if value != name {
                text = format!("{text}.map({name} => {value})");
            }
            let edit = self.edit(start, self.tok.span.end, text.clone());
            diagnostic =
                diagnostic.fix_edits(FixStatus::Likely, format!("write `{text}`"), vec![edit]);
        }
        self.report(diagnostic);
    }

    /// `{ … }` where a value is expected: a map from another language, or a misplaced block.
    #[cold]
    fn block_value(&mut self) -> Expr {
        let open = self.tok.span;
        let first = self.nth(1);
        if first == T::RBrace || (self.nth(2) == T::Colon && (first.is_name() || first == T::Str)) {
            return self.brace_map();
        }
        self.report(
            Diagnostic::error(
                "syntax.block_value",
                open,
                "a block is not a value here",
            )
            .note("A value that needs several statements is `run(() => { … })`; `if` and `match` give values too."),
        );
        let block = self.beside(Self::block);
        Expr {
            span: block.span,
            kind: ExprKind::Block(block),
        }
    }

    /// `{ "a": 1 }` and `{ a: 1 }`
    #[cold]
    fn brace_map(&mut self) -> Expr {
        let open = self.tok.span;
        let mut entries = Vec::new();
        let mut edits = vec![self.edit(open.start, open.end, "[")];
        self.list("an entry", |p| {
            if p.nth(1) != T::Colon {
                return None;
            }
            let key = if p.tok.kind.is_name() {
                let span = p.tok.span;
                let text = p.word().to_owned();
                p.bump();
                edits.push(p.edit(span.start, span.end, format!("\"{text}\"")));
                Expr {
                    span,
                    kind: ExprKind::Str(vec![StrPart::Text(text)]),
                }
            } else {
                p.expr()
            };
            p.eat(T::Colon);
            entries.push((key, p.expr_after("`:`")));
            None::<()>
        });
        let close = self.prev.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.map",
            open,
            "maps are written with brackets: `[key: value]`",
        );
        if entries.is_empty() {
            diagnostic = diagnostic.note("An empty map is `[:]`, an empty list `[]`.");
            edits[0].text = "[:".to_owned();
        }
        if self.prev.kind == T::RBrace {
            edits.push(self.edit(close.start, close.end, "]"));
            diagnostic = diagnostic
                .note("A struct is made with `Name(field: value)`.")
                .fix_edits(FixStatus::Likely, "use brackets", edits);
        }
        self.report(diagnostic);
        Expr {
            span: self.span_from(open.start),
            kind: ExprKind::Map(entries),
        }
    }

    // `match` and `render`.

    pub(super) fn match_expr(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let first = self.pos;
        let value = self.beside(|p| p.head(|p| p.expr_after("`match`")));
        if self.at(T::LBrace)
            && self.tokens[first].kind == T::LParen
            && matches!(value.kind, ExprKind::Paren(_))
        {
            self.redundant_parens(first, "the value of a `match`");
        }
        let arms = if self.at(T::LBrace) {
            self.deeper(Self::arms).unwrap_or_default()
        } else {
            self.expected("`{` and the cases");
            Vec::new()
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Match(Box::new(Match { value, arms })),
        }
    }

    fn arms(&mut self) -> Vec<Arm> {
        let open = self.pos;
        self.bump();
        let outer = std::mem::replace(&mut self.ctx, super::Ctx::BLOCK);
        let mut arms = Vec::new();
        loop {
            match self.tok.kind {
                T::RBrace => {
                    self.bump();
                    break;
                }
                T::Semi => {
                    self.bump();
                    continue;
                }
                T::Comma => {
                    self.odd_comma(open, "cases are separated by line breaks, not commas");
                    continue;
                }
                T::RParen | T::RBracket => {
                    if self.pair(open).is_none() {
                        self.unclosed(open);
                        break;
                    }
                    self.unexpected();
                    continue;
                }
                kind if is_closer(kind) => {
                    self.unclosed(open);
                    break;
                }
                _ => {}
            }
            if self.at_outer_item(open) {
                self.unclosed(open);
                break;
            }
            let before = self.pos;
            if let Some(arm) = self.beside(|p| p.arm(open)) {
                arms.push(arm);
            }
            let ends = matches!(self.tok.kind, T::Case | T::Comma | T::Semi | T::Else)
                || is_closer(self.tok.kind)
                || self.tok.newline_before
                || (!self.quiet() && self.starts_pattern() && self.arm_follows());
            if self.pos == before || !ends {
                if !self.quiet() {
                    self.expected("the next `case`");
                }
                self.skip_line();
                if self.pos == before && !is_closer(self.tok.kind) {
                    self.bump();
                }
            }
        }
        self.ctx = outer;
        arms
    }

    /// `case p if g => s` or `case p { … }`
    fn arm(&mut self, group: usize) -> Option<Arm> {
        let start = self.tok.span.start;
        let mut pattern = None;
        if !self.eat(T::Case) {
            pattern = self.arm_without_case(group)?;
        }
        let pattern = match pattern {
            Some(pattern) => pattern,
            None if self.starts_pattern() && self.same_line() => self.pattern(),
            None => {
                self.expected("a pattern after `case`");
                self.missing_pattern()
            }
        };
        let guard = if self.at(T::If) && self.same_line() {
            self.bump();
            let ctx = super::Ctx {
                head: true,
                free: false,
                guard: true,
            };
            Some(self.beside(|p| p.within(ctx, |p| p.expr_after("`if`"))))
        } else {
            None
        };
        let (body, arrow) = match self.tok.kind {
            T::FatArrow => {
                self.bump();
                self.arrow_body()
            }
            T::LBrace => (self.beside(Self::block), false),
            T::Colon | T::Arrow | T::Eq if self.same_line() => self.odd_arm_separator(group),
            _ => {
                self.expected("`=>` or `{` after the pattern");
                (self.missing_block(), false)
            }
        };
        Some(Arm {
            span: self.span_from(start),
            pattern,
            guard,
            body,
            arrow,
        })
    }

    /// What follows `=>` in a match arm or handler: `s` as a block with one statement, or a block. The second result
    /// is false for `=> { … }`, which means the same as leaving out the arrow.
    pub(super) fn arrow_body(&mut self) -> (Block, bool) {
        if self.at(T::LBrace) {
            return (self.beside(Self::block), false);
        }
        let stmt = self.beside(Self::arrow_stmt);
        if let Stmt {
            kind:
                StmtKind::Expr(Expr {
                    kind: ExprKind::Error,
                    ..
                }),
            ..
        } = stmt
            && stmt.span.is_empty()
        {
            return (self.missing_block(), true);
        }
        (
            Block {
                span: stmt.span,
                stmts: vec![stmt],
            },
            true,
        )
    }

    /// `render C(…) with { … } at (w, h)`
    fn render(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let view = self.postfix();
        let mut with = Vec::new();
        let mut at = None;
        loop {
            if self.at(T::With) && self.same_line() && self.nth(1) == T::LBrace {
                self.bump();
                with.extend(self.list("a service or context", |p| {
                    if !p.tok.kind.is_name() {
                        return None;
                    }
                    let name: Ident = p.ident();
                    let value = p.eat(T::Colon).then(|| p.expr_after("`:`"));
                    Some((name, value))
                }));
            } else if self.at(T::At) && self.same_line() && self.nth(1) == T::LParen {
                self.bump();
                at = Some(self.beside(Self::paren));
            } else {
                break;
            }
        }
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Render(Box::new(Render { view, with, at })),
        }
    }
}
