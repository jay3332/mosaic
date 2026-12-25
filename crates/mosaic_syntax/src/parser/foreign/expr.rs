//! Operands and calls from other languages.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::super::expr::starts_operand;
use super::super::recover::{indentation, is_closer};
use super::super::{Ctx, Parser};
use crate::ast::{
    Arg, ArgKind, ArgMode, Block, Call, Expr, ExprKind, Ident, Lambda, Param, Pattern, PatternKind,
    Stmt, StmtKind,
};
use crate::token::TokenKind as T;

/// How a trailing closure names its parameters.
pub(in super::super) enum ClosureNames {
    /// `{ a, b in … }` or `{ a, b -> … }`; the number of tokens up to and including `in`.
    Named(usize),
    /// `{ $0 … }`
    Numbered,
    /// `{ it … }`, from Kotlin, or without any parameter.
    Implied { it: bool },
}

/// `e ?? return x`, which `let` can still make something of.
pub(in super::super) struct Leaving {
    /// The expression before the `??`.
    value: Expr,
    question: Span,
    /// `return x`, `break` or `continue`.
    stmt: Stmt,
}

impl Parser<'_> {
    /// `?? return x`, from Kotlin, at the `return`.
    #[cold]
    pub(in super::super) fn leaves_instead(&mut self, value: Expr) -> Expr {
        let question = self.prev.span;
        let start = value.span.start;
        let (word, at) = (self.word(), self.tok.span);
        let kind = match self.tok.kind {
            T::Return => self.return_stmt(),
            T::Break => {
                self.bump();
                StmtKind::Break
            }
            _ => {
                self.bump();
                StmtKind::Continue
            }
        };
        let stmt = Stmt {
            span: self.span_from(at.start),
            kind,
        };
        let note =
            format!("`{word}` can stand in the `else` of a `let`: `let x = … else {{ {word} }}`");
        self.report(
            Diagnostic::error(
                "syntax.expected",
                at,
                format!("`??` needs another value, and `{word}` gives none"),
            )
            .note(note),
        );
        self.recovery.leaving = Some(Leaving {
            value,
            question,
            stmt,
        });
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Error,
        }
    }

    /// The `else { return x }` that is meant after `let … = e ?? return x`, whose value becomes `e`.
    pub(in super::super) fn else_leaves(&mut self, value: &mut Expr) -> Option<Block> {
        let leaving = self.recovery.leaving.take()?;
        let stmt = leaving.stmt;
        if !matches!(value.kind, ExprKind::Error) || value.span != leaving.value.span.to(stmt.span)
        {
            return None;
        }
        let mut diagnostics = self.diagnostics.iter_mut().rev();
        let diagnostic = diagnostics.find(|d| d.span.start == stmt.span.start)?;
        diagnostic.notes.clear();
        let shown = &self.text[stmt.span.start as usize..stmt.span.end as usize];
        let shown = if shown.contains('\n') { "…" } else { shown };
        let before = leaving.question.to(stmt.span.at_start());
        *diagnostic = diagnostic.clone().fix_edits(
            FixStatus::Certain,
            format!("write `else {{ {shown} }}`"),
            vec![
                Edit {
                    span: before,
                    text: "else { ".into(),
                },
                Edit {
                    span: stmt.span.at_end(),
                    text: " }".into(),
                },
            ],
        );
        *value = leaving.value;
        Some(Block {
            span: leaving.question.to(stmt.span),
            stmts: vec![stmt],
        })
    }

    /// `f(())`, from Rust, after the bracket at `open`. What has no value isn't given.
    #[cold]
    fn unit_inside(&mut self, open: usize) {
        let mut callee = self.tokens[open - 1].span;
        if open > 1 && self.tokens[open - 2].kind == T::Dot {
            callee.start = self.tokens[open - 2].span.start;
        }
        let callee = self.slice(callee).to_string();
        let span = self.tok.span.to(self.nth_token(1).span);
        self.report(
            Diagnostic::error(
                "syntax.unexpected",
                span,
                "`()` is not a value, so nothing stands between the parentheses",
            )
            .fix(FixStatus::Certain, format!("write `{callee}()`"), span, ""),
        );
        self.bump();
        self.bump();
    }

    /// Passes over the `()` in `.ok(())`, at the first argument of the call whose bracket is at `open`.
    pub(in super::super) fn nothing_inside(&mut self, open: usize) -> bool {
        let is_unit = self.pos == open + 1
            && self.at(T::LParen)
            && self.nth(1) == T::RParen
            && self.nth(2) == T::RParen;
        if is_unit {
            self.unit_inside(open);
        }
        is_unit
    }

    /// `return ()`, at the bracket.
    #[cold]
    pub(in super::super) fn returns_nothing(&mut self) {
        let word = self.prev.span;
        let span = self.tok.span.to(self.nth_token(1).span);
        let after_word = Span::new(span.file, word.end, span.end);
        self.report(
            Diagnostic::error(
                "syntax.unexpected",
                span,
                "`()` is not a value, and `return` needs none here",
            )
            .fix(FixStatus::Certain, "write `return`", after_word, ""),
        );
        self.bump();
        self.bump();
    }

    /// At `{` in `({ id, name }) => …`: the names as a tuple.
    #[cold]
    pub(in super::super) fn object_pattern(&mut self) -> Option<Expr> {
        if !matches!(self.prev.kind, T::LParen | T::Comma) {
            return None;
        }
        let close = self.pair(self.pos)?;
        // The end of the parameters, after a type if there is one.
        let mut end = close + 1;
        // Each brace of a long list looks for it.
        let limit = close + 64;
        while end < limit {
            match self.tokens.get(end)?.kind {
                T::RParen => break,
                T::LParen | T::LBracket | T::LBrace => end = self.pair(end)? + 1,
                T::RBracket | T::RBrace | T::Semi | T::Eof => return None,
                _ => end += 1,
            }
        }
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |t| t.kind);
        if kind(end) != T::RParen || kind(end + 1) != T::FatArrow {
            return None;
        }
        let open = self.tok.span;
        let mut names = Vec::new();
        for i in self.pos + 1..close {
            // In `{ id: other = 1 }` the name is `other`.
            if kind(i).is_name() && matches!(kind(i + 1), T::Comma | T::RBrace | T::Eq) {
                let span = self.tokens[i].span;
                names.push(Expr {
                    span,
                    kind: ExprKind::Name(self.slice(span).into()),
                });
            }
        }
        let field = names.first().map_or("name", |n| self.slice(n.span));
        let note = format!("Take one value and read its fields: `item => item.{field}`.");
        self.skip_one();
        let span = self.span_from(open.start);
        if self.eat(T::Colon) {
            if self.at(T::LBrace) {
                self.skip_one();
            } else {
                self.ty_after("`:`");
            }
        }
        self.report(
            Diagnostic::error(
                "syntax.lambda",
                span,
                "a parameter can't take a value apart",
            )
            .note(note),
        );
        // The arrow would be reported again.
        self.recovery.error_at = Some(end + 1);
        Some(Expr {
            span,
            kind: ExprKind::Tuple(names),
        })
    }

    /// `let { id, name: other } = p`, from JavaScript, at the `{`: one declaration for each field.
    #[cold]
    pub(in super::super) fn fields_apart(
        &mut self,
        start: u32,
        word: &str,
        mutable: bool,
    ) -> Option<Stmt> {
        let between = match self.prev.newline_before {
            true => format!("\n{}", indentation(self.indent(start))),
            // Something else is on the line of the `let`.
            false => "; ".to_owned(),
        };
        let close = self.pair(self.pos)?;
        if !self.nth(1).is_name() || self.tokens[close + 1].kind != T::Eq {
            return None;
        }
        let (braces, names, only_names) = self.names_of_fields(close);
        self.bump();
        let value = self.beside(|p| p.expr_after("`=`"));
        let is_path = self.report_fields_apart(
            word.trim_matches('`'),
            braces,
            &names,
            only_names.then_some(between),
            &value,
        );
        let (pattern, value) = self.fields_as_tuple(braces, &names, value, is_path);
        Some(Stmt {
            span: self.span_from(start),
            kind: StmtKind::Let {
                mutable,
                pattern,
                ty: None,
                value,
                or_else: None,
            },
        })
    }

    /// `{ id, name: other }`, which ends at the token `close`: where it is, each field with its new name, and whether
    /// nothing else is in it.
    fn names_of_fields(&mut self, close: usize) -> (Span, Vec<(Ident, Ident)>, bool) {
        let open = self.tok.span;
        self.bump();
        let mut names = Vec::new();
        let mut only_names = true;
        while self.pos < close {
            if self.tok.kind.is_name() {
                let field = self.ident();
                let mut name = field;
                if self.at(T::Colon) && self.nth(1).is_name() {
                    self.bump();
                    name = self.ident();
                }
                names.push((field, name));
            }
            only_names &= matches!(self.tok.kind, T::Comma | T::RBrace);
            if self.pos < close {
                self.skip_one();
            }
        }
        let braces = open.to(self.tok.span);
        self.bump();
        (braces, names, only_names)
    }

    /// Gives whether the value is only a name or a field, so that it can be written several times.
    #[inline(never)]
    fn report_fields_apart(
        &mut self,
        word: &str,
        braces: Span,
        names: &[(Ident, Ident)],
        between: Option<String>,
        value: &Expr,
    ) -> bool {
        let mut path = value;
        while let ExprKind::Member {
            object,
            optional: false,
            ..
        } = &path.kind
        {
            path = object;
        }
        let is_path = matches!(path.kind, ExprKind::Name(_) | ExprKind::SelfValue);
        let from = match is_path {
            true => self.slice(value.span),
            false => "value",
        };
        let lines: Vec<String> = names
            .iter()
            .map(|(field, name)| format!("{word} {} = {from}.{}", name.name, field.name))
            .collect();
        let message = format!("each `{word}` declares one name: `{}`", lines[0]);
        let mut diagnostic = Diagnostic::error("syntax.declaration", braces, message);
        if !is_path {
            diagnostic = diagnostic.note("The value gets a name of its own first.");
        } else if let Some(between) = between {
            let text = lines.join(&between);
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                "declare each by itself",
                braces.to(value.span),
                // The first word is there already.
                &text[word.len() + 1..],
            );
        }
        self.report(diagnostic);
        is_path
    }

    /// The declarations of all fields in one, as a tuple.
    fn fields_as_tuple(
        &self,
        braces: Span,
        names: &[(Ident, Ident)],
        value: Expr,
        is_path: bool,
    ) -> (Pattern, Expr) {
        let span = value.span;
        let of = |object: Expr, field: Ident| Expr {
            span,
            kind: ExprKind::Member {
                object: Box::new(object),
                name: Ident {
                    name: field.name,
                    span: span.at_end(),
                },
                optional: false,
            },
        };
        let mut patterns = names.iter().map(|(_, name)| Pattern {
            span: name.span,
            kind: PatternKind::Name(name.name),
        });
        let path = is_path.then(|| value.clone());
        let first = of(value, names[0].0);
        if let (Some(pattern), 1) = (patterns.next(), names.len()) {
            return (pattern, first);
        }
        // A copy of a longer value could have copies in it.
        let others = names[1..].iter().map(|(field, _)| match &path {
            Some(path) => of(path.clone(), *field),
            None => self.missing_expr(),
        });
        let values = std::iter::once(first).chain(others).collect();
        let patterns = names.iter().map(|(_, name)| Pattern {
            span: name.span,
            kind: PatternKind::Name(name.name),
        });
        let pattern = Pattern {
            span: braces,
            kind: PatternKind::Tuple(patterns.collect()),
        };
        let kind = ExprKind::Tuple(values);
        (pattern, Expr { span, kind })
    }

    /// `{ x in x + 1 }` and `{ x -> x + 1 }`, from Swift and Kotlin, as a value.
    #[cold]
    pub(in super::super) fn closure_value(&mut self) -> Option<Expr> {
        let Some(ClosureNames::Named(count)) = self.at_trailing_closure() else {
            return None;
        };
        let (open, brace) = (self.pos, self.tok.span);
        let sign = open + count;
        let mut params = Vec::new();
        self.bump();
        while self.pos < sign {
            if let Some(name) = self.binding_name() {
                params.push(plain_param(name));
            }
            self.eat(T::Comma);
        }
        self.bump();
        let start = self.tok.span.start;
        let one_line = self.pair(open).is_some_and(|close| {
            let body = self.tokens.get(self.pos..=close).unwrap_or_default();
            body.len() > 1 && !body.iter().any(|t| t.newline_before || t.kind == T::Semi)
        });
        let body = if one_line {
            self.beside(Self::lambda_body_deeper)
        } else {
            let stmts = self.deeper(|p| p.stmts(open)).unwrap_or_default();
            let span = brace.to(self.prev.span);
            Expr {
                span,
                kind: ExprKind::Block(Block { span, stmts }),
            }
        };
        self.report_closure_value(open, sign, &params, one_line.then_some(start));
        Some(self.make_lambda(brace.start, params, body))
    }

    /// Reports the closure between the braces that begin at the token `open`. `one_line` is where its body starts if
    /// that is one expression, before the `}`.
    #[inline(never)]
    fn report_closure_value(
        &mut self,
        open: usize,
        sign: usize,
        params: &[Param],
        one_line: Option<u32>,
    ) {
        let brace = self.tokens[open].span;
        let last = self.prev.span.end;
        let is_whole = match one_line {
            Some(_) => self.eat(T::RBrace),
            None => self.prev.kind == T::RBrace,
        };
        let head = lambda_head(params);
        let message = format!("a function without a name is written `{head} => …`");
        let mut diagnostic = Diagnostic::error("syntax.lambda", brace, message);
        if is_whole {
            // `{ x in xs }` can also ask whether `x` is one of `xs`.
            let mut body = self.tokens[sign + 1..self.pos].iter();
            let names = body.any(|t| {
                let word = self.slice(t.span);
                params.iter().any(|p| p.name.name == word)
            });
            let sign = self.tokens[sign];
            let status = match sign.kind == T::In && !names {
                true => FixStatus::Likely,
                false => FixStatus::Certain,
            };
            let edits = match one_line {
                Some(start) => vec![
                    self.edit(brace.start, start, format!("{head} => ")),
                    self.edit(last, self.prev.span.end, ""),
                ],
                None => vec![self.edit(brace.start, sign.span.end, format!("{head} => {{"))],
            };
            diagnostic = diagnostic.fix_edits(status, "write `=>`", edits);
        }
        self.report(diagnostic);
    }

    /// At an identifier in an operand's place: reads words that mean something in other languages.
    pub(in super::super) fn foreign_operand(&mut self) -> Option<Expr> {
        let word = self.word();
        // Every word below is at least two bytes and starts with one of these.
        if word.len() < 2
            || !matches!(
                word.as_bytes()[0],
                b'n' | b'u'
                    | b'N'
                    | b'S'
                    | b'T'
                    | b'F'
                    | b's'
                    | b't'
                    | b'f'
                    | b'l'
                    | b'm'
                    | b'd'
                    | b'e'
            )
        {
            return None;
        }
        let next = self.nth_token(1);
        let same_line = !next.newline_before;
        let alone = !same_line
            || match next.kind {
                T::Dot | T::LParen | T::Lt => false,
                T::LBrace => self.ctx.head,
                _ => true,
            };
        let word_follows = same_line && next.span.start > self.tok.span.end;
        let span = self.tok.span;
        let kind = match word {
            "null" | "nil" | "undefined" | "nullptr" | "None" if alone && !self.is_own(word) => {
                self.foreign_none();
                ExprKind::None
            }
            "True" | "False" if alone && !self.is_own(word) => {
                let value = word == "True";
                self.keyword_mistake(span, if value { "true" } else { "false" });
                self.bump();
                ExprKind::Bool(value)
            }
            "Some" if next.kind == T::LParen && !self.is_own(word) => {
                return Some(self.some_expr());
            }
            "new" if word_follows && next.kind.is_name() && !self.is_own(word) => {
                self.drop_word(
                    "syntax.keyword",
                    "values are made without `new`".to_owned(),
                    None,
                );
                return Some(self.primary_again());
            }
            "switch"
                if word_follows
                    && (starts_operand(next.kind) && next.kind != T::LBrace)
                    && !self.is_own(word) =>
            {
                self.read_as(T::Match);
                return Some(self.match_expr());
            }
            "try" if word_follows && next.kind.is_word() && !self.is_own(word) => {
                return Some(self.prefix_try());
            }
            "emit" if word_follows && next.kind.is_name() && self.nth(2) == T::LParen => {
                let message = "an event is called by its name, without `emit`".to_owned();
                self.drop_word("syntax.keyword", message, None);
                return Some(self.primary_again());
            }
            "fn" | "function" | "fun" | "lambda" | "def" if next.kind == T::LParen && same_line => {
                return self.at_function_literal().then(|| self.function_literal());
            }
            "lambda" if word_follows && next.kind.is_name() => return self.python_lambda(),
            "move" if matches!(next.kind, T::Pipe | T::PipePipe) && !self.is_own(word) => {
                self.drop_word(
                    "syntax.lambda",
                    "functions copy what they use, so there is no `move`".to_owned(),
                    None,
                );
                return Some(self.primary_again());
            }
            _ => return None,
        };
        Some(Expr { span, kind })
    }

    /// The operand after a word that was dropped.
    fn primary_again(&mut self) -> Expr {
        match self.deeper(Self::primary) {
            Some(expr) => expr,
            None => self.missing_expr(),
        }
    }

    /// `try f()`, from Swift, which passes an error on as `f()?` does.
    #[cold]
    fn prefix_try(&mut self) -> Expr {
        let word = self.tok.span;
        self.bump();
        let from = self.tok.span.start;
        let value = match self.deeper(|p| p.binary(9)) {
            Some(expr) => expr,
            None => self.missing_expr(),
        };
        let span = self.span_from(from);
        let mut edits = vec![self.edit(word.start, from, "")];
        let has_mark = matches!(value.kind, ExprKind::Try(_));
        let missing = self.prev.span == word;
        let error = Diagnostic::error(
            "syntax.try",
            word,
            "there is no `try`; a function that can fail returns a `Result`",
        );
        let (status, title) = if missing {
            (FixStatus::Likely, "remove `try`")
        } else if can_fail(&value) {
            (FixStatus::Certain, "write `?` after it")
        } else {
            (FixStatus::Likely, "write `?` after it")
        };
        if !has_mark && !missing {
            edits.push(self.edit(span.end, span.end, "?"));
        }
        // Nobody would get the error that `?` passes on.
        self.report(match self.gives_nothing && !missing {
            true => error.note(
                "This code has no result, so it looks at both: `match read(path) { case ok(text) => …; case error(e) => … }`.",
            ),
            false => error
                .note("Postfix `?` passes an error on: `let text = read(path)?`.")
                .fix_edits(status, title, edits),
        });
        if has_mark || missing || !self.wrap() {
            return value;
        }
        Expr {
            span,
            kind: ExprKind::Try(Box::new(value)),
        }
    }

    /// `null`, `nil`, `undefined`, `None`
    #[cold]
    pub(in super::super) fn foreign_none(&mut self) {
        let span = self.tok.span;
        let word = self.word();
        self.report(
            Diagnostic::error("syntax.none", span, format!("`{word}` is written `none`")).fix(
                FixStatus::Certain,
                "write `none`",
                span,
                "none",
            ),
        );
        self.bump();
    }

    /// `Some(x)`
    #[cold]
    fn some_expr(&mut self) -> Expr {
        let name = self.tok.span;
        let before = self.prev.kind;
        self.bump();
        let open = self.tok.span;
        let last = self.pair(self.pos);
        let mut inner = self
            .list("a value", |p| p.starts_operand().then(|| p.expr()))
            .into_iter();
        let one = inner.len() == 1;
        let value = inner.next().unwrap_or_else(|| self.missing_expr());
        let close = self.prev.span;
        let atom = matches!(
            value.kind,
            ExprKind::Name(_)
                | ExprKind::Number(_)
                | ExprKind::Str(_)
                | ExprKind::Call(_)
                | ExprKind::Member { .. }
                | ExprKind::List(_)
                | ExprKind::Implied(_)
        );
        // What stands alone needs no parentheses.
        let alone = matches!(
            before,
            T::Eq
                | T::Return
                | T::Comma
                | T::LParen
                | T::LBracket
                | T::FatArrow
                | T::Colon
                | T::LBrace
        ) && (self.tok.newline_before
            || is_closer(self.tok.kind)
            || matches!(self.tok.kind, T::Comma | T::Semi));
        let closed = last.is_some_and(|last| self.tokens[last].span == close);
        let edits = if !one {
            // Two values would become two elements of what is around.
            Vec::new()
        } else if closed && (atom || alone) {
            vec![
                self.edit(name.start, open.end, ""),
                self.edit(close.start, close.end, ""),
            ]
        } else {
            vec![self.edit(name.start, name.end, "")]
        };
        self.without_some(name, edits);
        value
    }

    /// Reports the `Some` at `name`, with the edits that remove it if it holds one value.
    #[cold]
    pub(in super::super) fn without_some(&mut self, name: Span, edits: Vec<Edit>) {
        let mut diagnostic = Diagnostic::error(
            "syntax.none",
            name,
            "an optional holds its value directly, without `Some`",
        );
        if !edits.is_empty() {
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "remove `Some`", edits);
        }
        self.report(diagnostic);
    }

    /// `f"…"`, `r"…"` and other prefixes, already consumed.
    #[cold]
    pub(in super::super) fn string_prefix(&mut self, prefix: Ident) {
        let mut edits = vec![self.edit(prefix.span.start, prefix.span.end, "")];
        let is_raw = matches!(prefix.name.as_str(), "r" | "R");
        let is_python = matches!(prefix.name.as_str(), "f" | "F");
        let mut status = match prefix.name.as_str() {
            "f" | "F" => self.python_braces(&mut edits),
            "r" | "R" if !self.raw_marks(&mut edits) => Some(FixStatus::Likely),
            "r" | "R" | "s" => Some(FixStatus::Certain),
            "u" | "U" | "L" => {
                self.plain_dollars(&mut edits);
                Some(FixStatus::Certain)
            }
            // Bytes, or something else that isn't a text.
            _ => Some(FixStatus::Likely),
        };
        let has_format = is_python && status != Some(FixStatus::Certain);
        // `"""` takes away the indentation that the lines have in common.
        let (start, end) = self.string_here();
        if status.is_some() && self.text[start as usize..end as usize].contains('\n') {
            status = Some(FixStatus::Likely);
        }
        let note = if is_raw {
            "In `#\"…\"#` nothing is special, neither `\\` nor `$`."
        } else if prefix.name == "f" || prefix.name == "s" {
            "Every string interpolates `$name` and `${expression}`."
        } else {
            "Every string is written the same way; `\\` starts an escape."
        };
        let title = if edits.len() == 1 {
            format!("remove `{}`", prefix.name)
        } else if is_raw {
            "write `#\"…\"#`".to_owned()
        } else {
            "write a Mosaic string".to_owned()
        };
        let mut diagnostic = Diagnostic::error(
            "syntax.quotes",
            prefix.span,
            format!("strings have no prefix such as `{}`", prefix.name),
        )
        .note(note);
        if has_format {
            diagnostic = diagnostic.note(
                "A value has no format after `:`; functions make the text, as in `${x.fixed(2)}`.",
            );
        }
        if let Some(status) = status {
            diagnostic = diagnostic.fix_edits(status, title, edits);
        }
        self.report(diagnostic);
    }

    /// Where the string at the current token starts and ends.
    fn string_here(&mut self) -> (u32, u32) {
        let last = if self.at(T::Str) {
            self.pos
        } else {
            self.pair(self.pos).unwrap_or(self.pos)
        };
        (self.tok.span.start, self.tokens[last].span.end)
    }

    /// Puts `#` around the string at the current token, a raw one, if something in it would be special. False if nobody
    /// knows where it ends.
    fn raw_marks(&mut self, edits: &mut Vec<Edit>) -> bool {
        let (start, end) = self.string_here();
        let text = &self.text[start as usize..end as usize];
        // From Rust, with its own marks.
        if text.starts_with('#') {
            return true;
        }
        if self.tok.broken {
            return false;
        }
        if text.contains(['\\', '$']) {
            let (quote, len) = quotes(text);
            let inside = &text[len as usize..text.len() - len as usize];
            let mut marks = "#".to_owned();
            while inside.contains(&format!("\"{marks}")) {
                marks.push('#');
            }
            edits.push(self.edit(start, start + len, quote));
            edits.push(self.edit(end - len, end, format!("{quote}{marks}")));
            edits[0].text = marks;
            self.drop_lexed(start, end, None);
        }
        true
    }

    /// Puts a `\` in front of each `$` in the string at the current token that would begin a value, which it doesn't in
    /// the language of the string.
    fn plain_dollars(&mut self, edits: &mut Vec<Edit>) {
        let (start, end) = self.string_here();
        let text = &self.text[start as usize..end as usize];
        // One in single quotes gets them together with its new quotes.
        if text.starts_with('\'') {
            return;
        }
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if c == '\\' {
                chars.next();
            } else if c == '$'
                && chars
                    .peek()
                    .is_some_and(|(_, c)| *c == '{' || starts_word(*c))
            {
                let at = start + at as u32;
                edits.push(self.edit(at, at, "\\"));
            }
        }
    }

    /// Adds the `$` to `{…}` in the string at the current token, an f-string. `None` if a value has a format that nothing
    /// stands for here.
    fn python_braces(&mut self, edits: &mut Vec<Edit>) -> Option<FixStatus> {
        let (start, end) = self.string_here();
        let text = &self.text[start as usize..end as usize];
        let (quote, len) = quotes(text);
        let is_single = text.starts_with('\'') && !self.tok.broken;
        let mut status = Some(FixStatus::Certain);
        if is_single {
            edits.push(self.edit(start, start + len, quote));
            let inside = &text[len as usize..text.len() - len as usize];
            if len == 3 && (inside.contains(quote) || inside.ends_with('"')) {
                status = None;
            }
        }
        let mut bytes = text.bytes().zip(start..).peekable();
        let mut depth = 0u32;
        // Brackets in the value, and where it begins.
        let (mut inner, mut value) = (0u32, start);
        while let Some((b, at)) = bytes.next() {
            let doubled =
                bytes.next_if(|(next, _)| *next == b && matches!(b, b'{' | b'}') && depth == 0);
            match b {
                // `{{` is a plain brace.
                _ if doubled.is_some() => edits.push(self.edit(at, at + 1, "")),
                b'\\' if depth == 0 => {
                    let next = bytes.next_if(|(next, _)| b"\\$'\"".contains(next));
                    if is_single && next.is_some_and(|(next, _)| next == b'\'') {
                        edits.push(self.edit(at, at + 1, ""));
                    }
                }
                b'"' if depth == 0 && is_single && len == 1 => {
                    edits.push(self.edit(at, at, "\\"));
                }
                // Only braces are special there. `$${x}` is a `$` in front of a value.
                b'$' if depth == 0 => {
                    let rest = &self.text[at as usize + 1..end as usize];
                    if rest.starts_with("{{") || rest.starts_with(starts_word) {
                        edits.push(self.edit(at, at, "\\"));
                    }
                }
                b'{' => {
                    if depth == 0 {
                        edits.push(self.edit(at, at, "$"));
                        (inner, value) = (0, at + 1);
                    }
                    depth += 1;
                }
                b'}' => depth = depth.saturating_sub(1),
                b'(' | b'[' => inner += 1,
                b')' | b']' => inner = inner.saturating_sub(1),
                b':' | b'!' if depth == 1 && inner == 0 => {
                    let rest = &self.text.as_bytes()[at as usize + 1..end as usize];
                    if b == b'!' && !matches!(rest, [b'r' | b's' | b'a', b'}', ..]) {
                        continue;
                    }
                    let value = &self.text[value as usize..at as usize];
                    let is_simple = value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.()".contains(&b));
                    match rest {
                        [b'.', digit @ b'0'..=b'9', b'f', b'}', ..] if is_simple => {
                            let digits = char::from(*digit);
                            edits.push(self.edit(at, at + 4, format!(".fixed({digits})")));
                            status = Some(FixStatus::Likely);
                        }
                        // There is no fix, so the rest doesn't matter.
                        _ => {
                            status = None;
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        if is_single && status.is_some() {
            edits.push(self.edit(end - len, end, quote));
            self.drop_lexed(start, end, Some("syntax.quotes"));
        }
        // They are in the order of the source. Without a name they say nothing.
        let found = &mut self.braces_in_strings;
        let first = found.partition_point(|b| b.span.start < start);
        for brace in found[first..].iter_mut().take_while(|b| b.span.end <= end) {
            brace.name = "".into();
        }
        status
    }

    // Functions as values.

    /// At `func`, `fn` or `function` with `(`: true when a body follows the parameters.
    fn at_function_literal(&self) -> bool {
        let mut depth = 0u32;
        let tokens = self.tokens.iter().enumerate().skip(self.pos + 1);
        for (i, token) in tokens.take(256) {
            match token.kind {
                T::LParen => depth += 1,
                T::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        // A call of something with this name can end a head or a guard.
                        return match self.tokens[i + 1].kind {
                            T::LBrace => !self.ctx.head,
                            T::Arrow | T::FatArrow => !self.ctx.guard,
                            _ => false,
                        };
                    }
                }
                T::LBrace | T::RBrace | T::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// `func(x) { … }`: a function without a name.
    #[cold]
    pub(in super::super) fn function_literal(&mut self) -> Expr {
        let start = self.tok.span;
        self.bump();
        let mut edits = vec![self.edit(start.start, self.tok.span.start, "")];
        let params = self.list("a parameter", Self::param);
        if self.at(T::Arrow) {
            let from = self.prev.span.end;
            self.bump();
            self.ty_after("`->`");
            edits.push(self.edit(from, self.prev.span.end, ""));
        }
        if self.at(T::LBrace) {
            edits.push(self.edit(self.tok.span.start, self.tok.span.start, "=> "));
        } else {
            self.expect(T::FatArrow);
        }
        self.report(
            Diagnostic::error(
                "syntax.lambda",
                start,
                "a function without a name is written `(x) => …`",
            )
            .fix_edits(FixStatus::Certain, "write `=>`", edits),
        );
        let body = self.beside(Self::lambda_body_deeper);
        self.make_lambda(start.start, params, body)
    }

    /// `() { save() }`, from Dart, and `v -> save(v)` in parentheses, from Java: a function. Who asks reports it.
    #[cold]
    pub(in super::super) fn params_and_body(&mut self) -> Option<Expr> {
        if !self.at(T::LParen) {
            return None;
        }
        let close = self.pair(self.pos)?;
        let after = self.tokens[close + 1];
        if after.newline_before || !matches!(after.kind, T::LBrace | T::Arrow) {
            return None;
        }
        let start = self.tok.span.start;
        let params = self.list("a parameter", Self::param);
        self.eat(T::Arrow);
        let body = self.beside(Self::lambda_body_deeper);
        Some(self.make_lambda(start, params, body))
    }

    fn make_lambda(&self, start: u32, params: Vec<Param>, body: Expr) -> Expr {
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async: false,
                params,
                body,
            })),
        }
    }

    /// `lambda x, y: e`, from Python.
    #[cold]
    fn python_lambda(&mut self) -> Option<Expr> {
        let mut names = 1;
        while self.nth(names).is_name() && self.nth(names + 1) == T::Comma {
            names += 2;
        }
        if !(self.nth(names).is_name() && self.nth(names + 1) == T::Colon) {
            return None;
        }
        let start = self.tok.span;
        self.bump();
        let mut params = Vec::new();
        while !self.at(T::Colon) {
            if let Some(name) = self.binding_name() {
                params.push(plain_param(name));
            }
            self.eat(T::Comma);
        }
        let colon = self.tok.span;
        self.bump();
        let text = lambda_head(&params);
        let edits = vec![self.edit(
            start.start,
            self.tok.span.start.max(colon.end),
            format!("{text} => "),
        )];
        self.report(
            Diagnostic::error(
                "syntax.lambda",
                start,
                "a function without a name is written `x => …`",
            )
            .fix_edits(FixStatus::Certain, "write `=>`", edits),
        );
        let body = self.beside(Self::lambda_body_deeper);
        Some(self.make_lambda(start.start, params, body))
    }

    /// `|x| e` and `|| e`, from Rust.
    #[cold]
    pub(in super::super) fn bar_closure(&mut self) -> Expr {
        let start = self.tok.span;
        let mut end = self.pos + 1;
        if self.at(T::Pipe) {
            while self.tokens[end].kind != T::Pipe {
                let kind = self.tokens[end].kind;
                if !(kind.is_word()
                    || matches!(kind, T::Comma | T::Colon | T::Amp | T::Question | T::Dot))
                {
                    self.expected("an expression");
                    return self.missing_expr();
                }
                end += 1;
            }
            end += 1;
        }
        if !starts_operand(self.tokens[end].kind) {
            self.expected("an expression");
            return self.missing_expr();
        }
        self.recovery.closing_bar = Some(end - 1);
        let mut params = Vec::new();
        let mut status = FixStatus::Certain;
        while self.pos < end {
            let is_mut = self.at(T::Ident) && self.word() == "mut" && self.nth(1).is_name();
            let named = self.tok.kind.is_name() || self.at(T::Underscore);
            if !named || is_mut {
                self.bump();
                continue;
            }
            let mut param = plain_param(self.ident());
            if self.eat(T::Colon) {
                // `&T` and `&mut T` are read like `T`.
                while self.at(T::Amp) || self.at(T::Ident) && self.word() == "mut" {
                    self.bump();
                }
                if self.scan_type(self.pos, 0).is_some() {
                    param.ty = Some(self.ty());
                }
            }
            params.push(param);
            while self.pos < end && !matches!(self.tok.kind, T::Comma | T::Pipe) {
                // Something else than a name and a type.
                status = FixStatus::Likely;
                self.bump();
            }
        }
        let typed = params.iter().any(|p| p.ty.is_some());
        let text = if typed {
            let list: Vec<String> = params
                .iter()
                .map(|p| match &p.ty {
                    Some(ty) => format!("{}: {}", p.name.name, self.slice(ty.span)),
                    None => p.name.name.to_string(),
                })
                .collect();
            format!("({})", list.join(", "))
        } else {
            lambda_head(&params)
        };
        let edits = vec![self.edit(start.start, self.tok.span.start, format!("{text} => "))];
        self.report(
            Diagnostic::error(
                "syntax.lambda",
                start,
                "a function without a name is written `x => …`",
            )
            .fix_edits(status, "write `=>`", edits),
        );
        let body = self.beside(Self::lambda_body_deeper);
        self.make_lambda(start.start, params, body)
    }

    /// At `{` after a name in lower case: how a closure there names its parameters, if it is one.
    pub(in super::super) fn at_trailing_closure(&self) -> Option<ClosureNames> {
        let mut i = 1;
        while self.nth(i).is_name() || self.nth(i) == T::Underscore {
            match self.nth(i + 1) {
                T::Comma => i += 2,
                T::In | T::Arrow | T::FatArrow => return Some(ClosureNames::Named(i + 1)),
                _ => break,
            }
        }
        let numbered = self.tokens[self.pos + 1..]
            .windows(2)
            .take(64)
            .take_while(|w| w[0].kind != T::RBrace)
            .any(|w| {
                w[0].kind == T::Dollar && w[1].kind == T::Number && w[0].span.end == w[1].span.start
            });
        numbered.then_some(ClosureNames::Numbered)
    }

    /// At `{` after `a.b`, which can't be a component: whether what follows reads `it`.
    pub(in super::super) fn implied_closure(&self) -> ClosureNames {
        let mut before = [T::LBrace; 2];
        let mut depth = 0u32;
        // Where another closure begins, which has an `it` of its own.
        let mut inner = None;
        let mut it = false;
        for token in self.tokens[self.pos + 1..].iter().take(256) {
            match token.kind {
                T::LBrace => {
                    if before == [T::Dot, T::Ident] {
                        inner.get_or_insert(depth);
                    }
                    depth += 1;
                }
                T::RBrace if depth == 0 => break,
                T::RBrace => {
                    depth -= 1;
                    inner.take_if(|start| *start == depth);
                }
                T::Ident if before[1] != T::Dot && inner.is_none() => {
                    it |= self.slice(token.span) == "it";
                }
                _ => {}
            }
            before = [before[1], token.kind];
        }
        ClosureNames::Implied { it }
    }

    /// Reports the closure of the brace at `open`, which ends here. `one_line` is where its body starts if that is one
    /// expression on the line of the brace, `sign` the end of its `in` or `->`.
    #[cold]
    #[inline(never)]
    fn report_closure(
        &mut self,
        open: usize,
        callee: &Expr,
        params: &[Param],
        one_line: Option<u32>,
        sign: u32,
    ) {
        let mut diagnostic = closure_mistake(self.tokens[open].span);
        let close = self.prev.span;
        let args = match &callee.kind {
            ExprKind::Call(call) if call.children.is_none() => {
                call.args_span.map(|s| (s, call.args.as_ref()))
            }
            _ => None,
        };
        // Without its `}`, or the `)` before it, nobody knows what belongs to it.
        let last = self
            .pair(open)
            .filter(|last| self.tokens[*last].span == close);
        if let Some(last) = last
            && args.is_none_or(|(s, _)| self.closes(open - 1, s.start))
        {
            let args = args.map(|(s, args)| (s.end, args.is_some_and(Vec::is_empty)));
            let head = lambda_head(params);
            let (start, before) = match args {
                Some((end, true)) => (end - 1, ""),
                Some((end, false)) => (end - 1, ", "),
                None => (callee.span.end, "("),
            };
            let edits = if let Some(body) = one_line {
                let body_end = self.tokens[last - 1].span.end;
                vec![
                    self.edit(start, body, format!("{before}{head} => ")),
                    self.edit(body_end, close.end, ")"),
                ]
            } else {
                vec![
                    self.edit(start, sign, format!("{before}{head} => {{")),
                    self.edit(close.start, close.end, "})"),
                ]
            };
            // Without a parameter it can also be children of something that should have another name.
            let status = if params.is_empty() {
                FixStatus::Likely
            } else {
                FixStatus::Certain
            };
            diagnostic = diagnostic.fix_edits(status, "put it in the parentheses", edits);
        }
        self.report(diagnostic);
    }

    /// `items.map { x in … }`, from Swift and Kotlin.
    #[cold]
    pub(in super::super) fn trailing_closure(&mut self, callee: Expr, names: ClosureNames) -> Expr {
        let brace = self.tok.span;
        let open = self.pos;
        if self.depth >= super::super::MAX_DEPTH {
            self.too_deep();
            return callee;
        }
        let mut params = Vec::new();
        let count = match names {
            ClosureNames::Named(count) => count,
            ClosureNames::Numbered => {
                let note = "Name its parameter: `$0` is not available.";
                self.report(closure_mistake(brace).note(note));
                self.skip_one();
                return callee;
            }
            ClosureNames::Implied { it } => {
                if it {
                    params.push(plain_param(Ident {
                        name: "it".into(),
                        span: brace.at_end(),
                    }));
                }
                0
            }
        };
        self.bump();
        while self.pos < open + count {
            if let Some(name) = self.binding_name() {
                params.push(plain_param(name));
            }
            self.eat(T::Comma);
        }
        let mut sign = brace;
        if count > 0 {
            sign = self.tok.span;
            self.bump();
        }
        let first = self.pos;
        let outer = std::mem::replace(&mut self.ctx, Ctx::BLOCK);
        let body_start = self.tok.span.start;
        let mut stmts = self
            .beside(|p| p.deeper(|p| p.stmts(open)))
            .unwrap_or_default();
        self.ctx = outer;
        // Without its own `}` the last one can belong to a statement.
        let last = stmts.last().map_or(0, |s| s.span.end);
        let end = if self.prev.kind == T::RBrace && self.prev.span.start >= last {
            self.prev.span.start
        } else {
            self.prev.span.end
        };
        let one_line = stmts.len() == 1
            && !self.tokens[first..self.pos]
                .iter()
                .any(|t| t.newline_before);
        self.report_closure(
            open,
            &callee,
            &params,
            one_line.then_some(body_start),
            sign.end,
        );
        // A value that is missing stands after the token before.
        let start = stmts.first().map_or(end, |s| s.span.start);
        let span = Span::new(self.file, start.min(body_start).min(end), end);
        let body = if one_line
            && let Some(crate::ast::Stmt {
                kind: crate::ast::StmtKind::Expr(_),
                ..
            }) = stmts.first()
            && let Some(crate::ast::Stmt {
                kind: crate::ast::StmtKind::Expr(expr),
                ..
            }) = stmts.pop()
        {
            expr
        } else {
            Expr {
                span,
                kind: ExprKind::Block(Block { span, stmts }),
            }
        };
        let lambda = self.make_lambda(brace.start, params, body);
        let arg = Arg {
            span: lambda.span,
            kind: ArgKind::Value {
                name: None,
                mode: ArgMode::Plain,
                value: lambda,
            },
        };
        if !self.wrap() {
            return callee;
        }
        let start = callee.span.start;
        let call = match callee.kind {
            ExprKind::Call(mut call) if call.children.is_none() => {
                call.args.get_or_insert_default().push(arg);
                call.args_span = call.args_span.map(|s| s.to(self.prev.span));
                call
            }
            _ => Box::new(Call {
                callee,
                type_args: Vec::new(),
                args: Some(vec![arg]),
                args_span: Some(brace.to(self.prev.span)),
                children: None,
            }),
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Call(call),
        }
    }

    // Signs.

    /// `&x`, `&mut x`, `*x`, `+x`
    #[cold]
    pub(in super::super) fn prefix_junk(&mut self) -> Expr {
        let span = self.tok.span;
        let next = self.nth_token(1);
        if next.span.start != span.end || !starts_operand(next.kind) {
            self.expected("an expression");
            return self.missing_expr();
        }
        let sign = self.tok.kind;
        if sign == T::Plus && next.kind == T::Plus {
            return self.plus_plus();
        }
        let mut end = span.end;
        self.bump();
        if sign == T::Amp && self.at(T::Ident) && self.word() == "mut" {
            end = self.nth_token(1).span.start;
            self.bump();
        }
        let edit = self.edit(span.start, end, "");
        let (diagnostic, status) = if sign == T::Plus {
            let message = "a sign `+` is not needed";
            let diagnostic = Diagnostic::error("syntax.operator", span, message);
            (diagnostic, FixStatus::Certain)
        } else {
            let message = "there are no references or pointers";
            let diagnostic = Diagnostic::error("syntax.reference", span, message);
            // Whoever gets a reference may be meant to change what is behind it.
            let note = "Every value is passed by value; copies are cheap.";
            (diagnostic.note(note), FixStatus::Likely)
        };
        self.report(diagnostic.fix_edits(status, "remove it", vec![edit]));
        match self.deeper(Self::primary) {
            Some(expr) => expr,
            None => self.missing_expr(),
        }
    }

    /// `++x`, at the first `+`.
    #[cold]
    fn plus_plus(&mut self) -> Expr {
        let begins = self.tok.newline_before || matches!(self.prev.kind, T::LBrace | T::Semi);
        let start = self.tok.span;
        self.bump();
        let both = start.to(self.tok.span);
        self.bump();
        let touches = self.touching();
        let value = self.primary_again();
        let mut diagnostic = Diagnostic::error(
            "syntax.operator",
            both,
            "there is no `++`; a statement of its own counts up with `x += 1`",
        );
        let ends = self.tok.newline_before || matches!(self.tok.kind, T::Semi | T::RBrace);
        if touches && begins && ends && matches!(value.kind, ExprKind::Name(_)) {
            let edits = vec![
                self.edit(both.start, both.end, ""),
                self.edit(value.span.end, value.span.end, " += 1"),
            ];
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "write `+= 1`", edits);
        }
        self.report(diagnostic);
        value
    }

    /// `$name` outside a string, or `@`.
    #[cold]
    pub(in super::super) fn sigil(&mut self) -> Expr {
        let span = self.tok.span;
        let dollar = self.at(T::Dollar);
        let mut diagnostic = Diagnostic::error(
            "syntax.character",
            span,
            if dollar {
                "`$` is only used in strings"
            } else {
                "`@` has no meaning here"
            },
        );
        if self.nth(1).is_word() && self.nth_token(1).span.start == span.end {
            diagnostic = diagnostic.fix(FixStatus::Likely, "remove it", span, "");
        }
        self.report(diagnostic);
        self.bump();
        if is_closer(self.tok.kind)
            || !self.touching()
            || matches!(self.tok.kind, T::Dollar | T::AtSign)
        {
            self.hush();
            return self.missing_expr();
        }
        self.primary_again()
    }
}

fn plain_param(name: Ident) -> Param {
    Param {
        is_out: false,
        name,
        ty: None,
        default: None,
    }
}

/// `x` or `(x, y)`
fn lambda_head(params: &[Param]) -> String {
    match params {
        [one] => one.name.name.to_string(),
        _ => {
            let names: Vec<&str> = params.iter().map(|p| p.name.name.as_str()).collect();
            format!("({})", names.join(", "))
        }
    }
}

/// True for what can fail itself, rather than a call somewhere in it.
fn can_fail(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Await(inner) | ExprKind::Paren(inner) => can_fail(inner),
        ExprKind::Call(_) | ExprKind::Name(_) | ExprKind::Try(_) => true,
        _ => false,
    }
}

fn closure_mistake(brace: Span) -> Diagnostic {
    Diagnostic::error(
        "syntax.lambda",
        brace,
        "a function is passed between parentheses: `xs.map(x => …)`",
    )
}

/// The quotes that a string gets here, and how long each of its own are.
fn quotes(text: &str) -> (&'static str, u32) {
    if text.len() >= 6 && (text.starts_with("'''") || text.starts_with("\"\"\"")) {
        ("\"\"\"", 3)
    } else {
        ("\"", 1)
    }
}

/// Whether a `$` in front of `c` begins a value in a string.
fn starts_word(c: char) -> bool {
    c == '_' || unicode_ident::is_xid_start(c)
}
