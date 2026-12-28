//! Operands: literals, names, collections, parentheses, `match` and `render`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};

use super::Parser;
use super::expr::starts_operand;
use super::recover::is_closer;
use crate::ast::{Arm, Block, Expr, ExprKind, Ident, Match, Render, Stmt, StmtKind, StrPart};
use crate::lexer::{Marks, color_value, dedent, line_breaks, number_value, unescape};
use crate::token::{Token, TokenKind as T};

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
                    let known = self.diagnostics.len();
                    let string = self.string();
                    // `${{a}}` in an f-string is a plain text.
                    self.drop_since(known, |d| d.code == "syntax.block_value");
                    return string;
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
            T::Underscore if self.ctx.pattern => ExprKind::Name(Symbol::new("_")),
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
            T::Raw if self.at_raw_text() => {
                self.bump();
                let text = self.string();
                return Expr {
                    span: self.span_from(span.start),
                    kind: ExprKind::Raw(Box::new(text)),
                };
            }
            // `x + raw (1)` calls something called `raw`, and `in raw key x.id` reads it.
            T::Raw | T::Bind
                if self.at_prefix()
                    && !matches!(self.nth(1), T::LParen | T::LBracket | T::Dot | T::Minus)
                    && !self.nth(1).is_contextual() =>
            {
                return self.misplaced_mode();
            }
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
                format!("`{word}` goes in front of a whole value"),
            )
            .note(if self.at(T::Raw) {
                "For example `background: raw #101010`, or in a branch `if dark { raw #101010 } else { color.surface }`."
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
            if let Some(marks) = Marks::at_start_of(raw) {
                return raw_string(token, raw, marks);
            }
            let triple = raw.starts_with("\"\"\"");
            // Curly quotes are longer than one byte.
            let first = raw.chars().next().map_or(1, char::len_utf8);
            let quote = if triple || raw.starts_with("'''") {
                3
            } else {
                first
            };
            let end = raw.len() - if token.broken { 0 } else { quote };
            let raw = &raw[quote.min(end)..end];
            let text = if triple {
                unescaped(&dedent(&[raw])[0])
            } else {
                unescaped(raw)
            };
            return text_expr(token.span, text);
        }
        let triple = self.tok.span.len() == 3;
        self.bump();
        let parts = if triple {
            self.parts_over_lines()
        } else {
            self.parts_on_line()
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Str(parts),
        }
    }

    /// The parts of an interpolated string on one line, after its opening quote.
    fn parts_on_line(&mut self) -> Vec<StrPart> {
        let start = self.pool::<StrPart>().len();
        loop {
            let part = match self.tok.kind {
                T::StrText => {
                    let text = unescaped(self.word());
                    self.bump();
                    StrPart::Text(text)
                }
                T::StrName => StrPart::Expr(self.interpolated_name()),
                T::StrOpen => StrPart::Expr(self.interpolation()),
                kind => {
                    // The lexer closes every string, so anything else is only a safeguard.
                    if kind == T::StrEnd {
                        self.bump();
                    }
                    return self.take_from(start);
                }
            };
            self.pool().push(part);
        }
    }

    /// The parts of an interpolated `"""` string, after its opening quotes.
    fn parts_over_lines(&mut self) -> Vec<StrPart> {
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
                _ => break,
            }
        }
        let mut parts = Vec::with_capacity(exprs.len() * 2 + 1);
        let mut exprs = exprs.into_iter();
        for raw in dedent(&pieces) {
            let text = unescaped(&raw);
            if !text.is_empty() {
                parts.push(StrPart::Text(text));
            }
            parts.extend(exprs.next().map(StrPart::Expr));
        }
        parts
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
        if word.is_keyword() && self.is_reserved_name(word) {
            self.also_reserved(word, self.tok.span);
        } else if word.is_keyword() {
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
        if self.at(T::Colon) {
            self.format_of_value(&expr);
        }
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
            1 => {
                self.lonely_comma("a tuple has at least two parts");
                ExprKind::Paren(Box::new(parts.swap_remove(0)))
            }
            _ => ExprKind::Tuple(parts),
        };
        Expr { span, kind }
    }

    /// Reports the comma of `(a,)` or `[a,]` after the closing bracket.
    pub(super) fn lonely_comma(&mut self, message: &str) {
        if !matches!(self.prev.kind, T::RParen | T::RBracket)
            || self.pos < 2
            || self.tokens[self.pos - 2].kind != T::Comma
        {
            return;
        }
        let comma = self.tokens[self.pos - 2].span;
        self.report(Diagnostic::error("syntax.unexpected", comma, message).fix(
            FixStatus::Certain,
            "remove the comma",
            comma,
            "",
        ));
    }

    /// `[a, b]`, `[k: v]`, `[]` or `[:]`
    fn collection(&mut self) -> Expr {
        let open = self.pos;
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
        let before = self.pool::<(Expr, Expr)>().len();
        let mut has_values = false;
        let values = self.list("a value", |p| {
            if !p.starts_operand() {
                return None;
            }
            let ctx = super::Ctx { key: true, ..p.ctx };
            let first = p.within(ctx, Self::expr);
            if p.at(T::Colon) {
                p.bump();
                let value = p.expr_after("`:`");
                if has_values {
                    p.mixed_map(open, first.span);
                }
                p.pool().push((first, value));
                return None;
            }
            if p.pool::<(Expr, Expr)>().len() > before {
                p.mixed_map(open, first.span);
                return None;
            }
            if p.at(T::For) {
                p.comprehension(start, &first);
            }
            has_values = true;
            Some(first)
        });
        let entries = self.take_from(before);
        Expr {
            span: self.span_from(start),
            kind: if entries.is_empty() {
                ExprKind::List(values)
            } else {
                ExprKind::Map(entries)
            },
        }
    }

    /// In the brackets that open at `open`. The first such entry speaks for all.
    #[cold]
    fn mixed_map(&mut self, open: usize, span: mosaic_base::Span) {
        if self.quiet() {
            return;
        }
        let message = "either every entry has a `key:` or none has";
        self.grouped(open, Diagnostic::error("syntax.map", span, message));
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
            .take_while(|t| !is_closer(t.kind) && t.kind != T::Comma)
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
        let may_be_views = std::mem::take(&mut self.may_be_views);
        if self.prev.kind == T::Spawn {
            return self.spawned_block();
        }
        if let Some(fields) = self.object_pattern() {
            return fields;
        }
        if let Some(closure) = self.closure_value() {
            return closure;
        }
        let open = self.tok.span;
        let first = self.nth(1);
        let is_key = first.is_name() || matches!(first, T::Str | T::Number | T::Char | T::Color);
        if first == T::RBrace || is_key && self.nth(2) == T::Colon {
            return self.brace_map();
        }
        if self.at_brace_list() {
            return self.brace_list();
        }
        if may_be_views {
            // The checker knows whether views belong there.
            let block = self.beside(Self::block);
            return Expr {
                span: block.span,
                kind: ExprKind::Views(block),
            };
        }
        let diagnostic = Diagnostic::error("syntax.block_value", open, NO_VALUE);
        self.block_instead(diagnostic, "")
    }

    /// `spawn { … }`, as other languages start several statements together.
    #[cold]
    fn spawned_block(&mut self) -> Expr {
        let open = self.tok.span;
        let block = self.beside(Self::block);
        self.report_spawned_block(open, block.span);
        Expr {
            span: block.span,
            kind: ExprKind::Block(block),
        }
    }

    /// Not a part of [`Self::spawned_block`], because blocks nest, as in [`Self::report_block_instead`].
    #[cold]
    #[inline(never)]
    fn report_spawned_block(&mut self, open: Span, block: Span) {
        let edits = vec![
            self.edit(block.start, block.start, "(async () => "),
            self.edit(block.end, block.end, ")()"),
        ];
        let message = "`spawn` starts a call, and this is a block";
        let diagnostic = Diagnostic::error("syntax.block_value", open, message);
        self.report(diagnostic.fix_edits(
            FixStatus::Likely,
            "start it as an `async` lambda",
            edits,
        ));
    }

    /// `computed total: int { return a + b }`, at the brace. `word` is `computed` with its backticks.
    #[cold]
    pub(super) fn block_after(&mut self, name: Ident, word: &str) -> Expr {
        let message = format!(
            "{word} takes a value, `{} = …`, and this is a block",
            name.name
        );
        let diagnostic = Diagnostic::error("syntax.block_value", self.tok.span, message);
        self.block_instead(diagnostic, "= ")
    }

    /// Reads a block where a value belongs. `before` is what is missing before the value, such as `= `.
    #[cold]
    pub(super) fn block_instead(&mut self, diagnostic: Diagnostic, before: &str) -> Expr {
        let block = self.beside(Self::block);
        self.report_block_instead(&block, diagnostic, before);
        Expr {
            span: block.span,
            kind: ExprKind::Block(block),
        }
    }

    /// Not a part of [`Self::block_instead`], because blocks nest: what this needs would be on the stack for each.
    #[cold]
    #[inline(never)]
    fn report_block_instead(&mut self, block: &Block, diagnostic: Diagnostic, before: &str) {
        self.report(without_block(self.text, block, diagnostic, before));
    }

    /// At `{`: whether a comma follows the first value in it, on the line of that value.
    fn at_brace_list(&mut self) -> bool {
        if !starts_operand(self.nth(1)) || matches!(self.nth(1), T::If | T::Match) {
            return false;
        }
        let mut i = self.pos + 1;
        for first in 0..256 {
            let Some(token) = self.tokens.get(i) else {
                return false;
            };
            if first > 0 && token.newline_before {
                return false;
            }
            i = match token.kind {
                T::Comma => return true,
                T::Semi | T::FatArrow => return false,
                kind if is_closer(kind) => return false,
                T::LParen | T::LBracket | T::LBrace | T::StrStart => match self.pair(i) {
                    Some(close) => close + 1,
                    None => return false,
                },
                _ => i + 1,
            };
        }
        false
    }

    /// `{1, 2}`, a set in Python and in mathematics, and a list of values in C.
    #[cold]
    fn brace_list(&mut self) -> Expr {
        let open = self.tok.span;
        let values = self.list("a value", |p| p.starts_operand().then(|| p.expr()));
        let close = self.prev.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.map",
            open,
            "lists and sets are written with brackets: `[a, b]`",
        );
        if self.prev.kind == T::RBrace {
            let edits = vec![
                self.edit(open.start, open.end, "["),
                self.edit(close.start, close.end, "]"),
            ];
            // `{ a, b }` in JavaScript gives names to the fields too.
            let only_names = values.iter().all(|e| matches!(e.kind, ExprKind::Name(_)));
            let status = match only_names {
                true => FixStatus::Likely,
                false => FixStatus::Certain,
            };
            diagnostic = diagnostic.fix_edits(status, "use brackets", edits);
        }
        self.report(diagnostic);
        Expr {
            span: self.span_from(open.start),
            kind: ExprKind::List(values),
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
            let group = self.pos;
            let start = self.pool::<Arm>().len();
            self.no_brace("`{` and the cases", |p| {
                p.arm_line(group);
                if p.nth(1) == T::Case {
                    p.eat(T::Comma);
                }
            });
            self.take_from(start)
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Match(Box::new(Match { value, arms })),
        }
    }

    pub(super) fn arms(&mut self) -> Vec<Arm> {
        let open = self.pos;
        self.bump();
        let outer = std::mem::replace(&mut self.ctx, super::Ctx::BLOCK);
        let start = self.pool::<Arm>().len();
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
                    self.odd_comma(open);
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
            self.arm_line(open);
            self.eat(T::Comma);
        }
        self.ctx = outer;
        self.take_from(start)
    }

    /// One arm and the end of its line, added to the pool of arms.
    fn arm_line(&mut self, group: usize) {
        let before = self.pos;
        if let Some(arm) = self.beside(|p| p.arm(group)) {
            self.pool().push(arm);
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

    /// `case p if g => s` or `case p { … }`
    fn arm(&mut self, group: usize) -> Option<Arm> {
        let start = self.tok.span.start;
        let mut pattern = if !self.eat(T::Case) {
            self.arm_without_case(group)?
        } else if self.starts_pattern() && self.same_line() {
            self.pattern()
        } else if self.at(T::Else) && self.same_line() {
            self.arm_without_case(group)?
        } else if self.same_line()
            && matches!(
                self.tok.kind,
                T::Lt | T::Le | T::Gt | T::Ge | T::EqEq | T::NotEq
            )
        {
            self.comparing_pattern()
        } else {
            self.expected("a pattern after `case`");
            self.missing_pattern()
        };
        if self.at(T::Comma) && self.same_line() {
            pattern = self.patterns_with_commas(pattern);
        }
        self.type_in_pattern(T::FatArrow);
        if self.at(T::Colon) && matches!(self.nth(1), T::Case | T::Ident | T::Else) {
            pattern = self.cases_in_a_row(pattern);
        }
        let guard = if self.at(T::If) && self.same_line() {
            self.bump();
            let ctx = super::Ctx {
                head: true,
                guard: true,
                ..super::Ctx::BLOCK
            };
            Some(self.beside(|p| p.within(ctx, |p| p.expr_after("`if`"))))
        } else {
            None
        };
        let is_sign = matches!(
            self.tok.kind,
            T::FatArrow | T::LBrace | T::Colon | T::Arrow | T::Eq
        );
        let lacks_brace = !is_sign && self.lacks_brace();
        let (body, arrow) = match self.tok.kind {
            T::FatArrow => {
                self.bump();
                self.arrow_body()
            }
            T::LBrace => (self.beside(Self::block), false),
            T::Colon | T::Arrow | T::Eq if self.same_line() => self.odd_arm_separator(group),
            _ if lacks_brace => (self.block(), false),
            _ => {
                self.structural(|p| {
                    let operator = p.operator().is_some() && p.same_line();
                    if operator && matches!(p.prev.kind, T::Number | T::Ident | T::RParen) {
                        return Diagnostic::error(
                            "syntax.pattern",
                            p.tok.span,
                            "a pattern can't compute a value; compare in a guard: `case x if x == …`",
                        );
                    }
                    Diagnostic::error(
                        "syntax.arm",
                        p.here(),
                        format!("expected `=>` or `{{` after the pattern, but {}", p.found()),
                    )
                });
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
        let Some(stmt) = self.beside(|p| p.deeper(Self::arrow_stmt)) else {
            return (self.missing_block(), true);
        };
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

    /// `with { http: fake, clock }`
    pub(super) fn with_list(&mut self) -> Vec<(Ident, Option<Expr>)> {
        self.bump();
        self.list("a service or context", |p| {
            if !p.tok.kind.is_name() {
                return None;
            }
            let name: Ident = p.ident();
            let value = p.eat(T::Colon).then(|| p.expr_after("`:`"));
            Some((name, value))
        })
    }

    /// `render C(…) with { … } at (w, h)`
    fn render(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let view = self
            .deeper(Self::postfix)
            .unwrap_or_else(|| self.missing_expr());
        let mut with = Vec::new();
        let mut at = None;
        // Where each part is, for one that stands twice or in the wrong order.
        let mut first: [Option<Span>; 2] = [None, None];
        loop {
            let part = self.tok.span.start;
            if self.at(T::With) && self.same_line() && self.nth(1) == T::LBrace {
                with.extend(self.with_list());
                let span = self.span_from(part);
                if let Some(first) = first[0] {
                    let error = Diagnostic::error(
                        "syntax.expected",
                        span,
                        "a `render` has one list after `with`",
                    )
                    .label(first, "it is here, and takes the others, too");
                    self.report(error);
                } else if let Some(at) = first[1] {
                    let text = &self.text[at.start as usize..at.end as usize];
                    let edits = vec![
                        self.edit(at.start, part, ""),
                        self.edit(span.end, span.end, format!(" {text}")),
                    ];
                    let error = Diagnostic::error(
                        "syntax.expected",
                        span,
                        "in a `render`, `with` comes before `at`",
                    )
                    .fix_edits(FixStatus::Certain, "change the order", edits);
                    self.report(error);
                }
                first[0] = first[0].or(Some(span));
            } else if self.at(T::At) && self.same_line() && self.nth(1) == T::LParen {
                self.bump();
                at = Some(self.beside(Self::paren));
                let span = self.span_from(part);
                if let Some(first) = first[1] {
                    let error =
                        Diagnostic::error("syntax.expected", span, "a `render` has one size")
                            .label(first, "it is here");
                    self.report(error);
                } else if !matches!(&at, Some(Expr { kind: ExprKind::Tuple(sizes), .. }) if sizes.len() == 2)
                    && !self.quiet()
                {
                    let message =
                        "the size of a view has a width and a height: `at (640px, 480px)`";
                    self.report(Diagnostic::error("syntax.expected", span, message));
                }
                first[1] = first[1].or(Some(span));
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

/// The string `#"…"#`, whose source is `raw`.
fn raw_string(token: Token, raw: &str, marks: Marks) -> Expr {
    let inside = &raw[marks.len()..];
    let inside = if token.broken {
        // Without its end, or with too few `#`.
        let end = inside.trim_end_matches('#');
        end.strip_suffix(marks.quotes()).unwrap_or(inside)
    } else {
        &inside[..inside.len() - marks.len()]
    };
    let text = match marks.is_long {
        true => line_breaks(&dedent(&[inside])[0]),
        false => inside.to_owned(),
    };
    text_expr(token.span, text)
}

fn text_expr(span: Span, text: String) -> Expr {
    let parts = if text.is_empty() {
        Vec::new()
    } else {
        vec![StrPart::Text(text)]
    };
    Expr {
        span,
        kind: ExprKind::Str(parts),
    }
}

/// The value of `raw`, part of a string.
fn unescaped(raw: &str) -> String {
    // Two searches for one byte are faster than one search for two.
    let bytes = raw.as_bytes();
    if !bytes.contains(&b'\\') && !bytes.contains(&b'\r') {
        return raw.to_owned();
    }
    let mut text = String::with_capacity(raw.len());
    unescape(raw, &mut text);
    text
}

const NO_VALUE: &str = "a block is not a value here";

/// The message for a block as an argument that isn't a `View`. `text` is that of the file.
pub fn block_as_argument(text: &str, block: &Block) -> Diagnostic {
    let span = block.span;
    let open = Span::new(span.file, span.start, span.start + 1);
    let diagnostic = Diagnostic::error("syntax.block_value", open, NO_VALUE);
    if shows_views(text, block) {
        return diagnostic.note("braces with views are for what takes a `View`");
    }
    without_block(text, block, diagnostic, "")
}

/// Whether each statement of a block is a view.
fn shows_views(text: &str, block: &Block) -> bool {
    let has_capital = |span: Span| {
        let text = &text[span.start as usize..span.end as usize];
        (
            text.starts_with(char::is_uppercase),
            text.contains(char::is_uppercase),
        )
    };
    let shows = |stmt: &Stmt| match &stmt.kind {
        StmtKind::Expr(e) => match &e.kind {
            ExprKind::Call(_) => has_capital(e.span).0,
            ExprKind::Str(_) => block.stmts.len() > 1,
            ExprKind::If(_) => has_capital(e.span).1,
            _ => false,
        },
        _ => false,
    };
    !block.stmts.is_empty() && block.stmts.iter().all(shows)
}

/// Says what to write in place of a block where a value belongs. `before` is what is missing before the value, such as `= `.
fn without_block(text: &str, block: &Block, diagnostic: Diagnostic, before: &str) -> Diagnostic {
    let slice = |span: Span| &text[span.start as usize..span.end as usize];
    let edit = |start: u32, end: u32, text: String| Edit {
        span: Span::new(block.span.file, start, end),
        text,
    };
    let span = block.span;
    // The last value, and whether it is given by a `return`. Without one, only an `if` alone can stay as it is.
    let is_alone = block.stmts.len() == 1;
    let last = block.stmts.last().filter(|_| slice(span).ends_with('}'));
    let value = last.and_then(|last| match &last.kind {
        StmtKind::Return(Some(e)) => Some((e, !is_alone)),
        StmtKind::Expr(e) => match &e.kind {
            ExprKind::Block(_) | ExprKind::Error => None,
            ExprKind::If(_) | ExprKind::Match(_) if slice(e.span).contains("return") => {
                Some((e, true))
            }
            ExprKind::If(i) => (is_alone && i.or_else.is_some()).then_some((e, false)),
            ExprKind::Match(_) => is_alone.then_some((e, false)),
            _ => Some((e, false)),
        },
        _ => None,
    });
    let is_shown = before.is_empty() && (!is_alone || value.is_none()) && shows_views(text, block);
    match value {
        _ if is_shown => diagnostic
            .note("One view belongs here. `Column { … }` puts several into one, and a function shows them next to those around it.")
            .fix_edits(
                FixStatus::Likely,
                "show them with a function",
                vec![
                    edit(span.start, span.start, "run(() => ".into()),
                    edit(span.end, span.end, ")".into()),
                ],
            ),
        Some((e, false)) if is_alone => {
            let new = format!("{before}{}", slice(e.span));
            diagnostic.fix(
                FixStatus::Likely,
                "write the value without braces",
                span,
                new,
            )
        }
        found => {
            let diagnostic = diagnostic.note("A value that needs several statements is `run(() => { … })`; `if` and `match` give values too.");
            match found {
                Some((e, has_return)) => {
                    let mut edits =
                        vec![edit(span.start, span.start, format!("{before}run(() => "))];
                    if !has_return {
                        edits.push(edit(e.span.start, e.span.start, "return ".into()));
                    }
                    edits.push(edit(span.end, span.end, ")".into()));
                    diagnostic.fix_edits(FixStatus::Likely, "put the block into `run`", edits)
                }
                None => diagnostic,
            }
        }
    }
}
