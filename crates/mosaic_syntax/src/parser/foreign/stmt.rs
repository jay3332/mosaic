//! Statements and match arms from other languages.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::super::expr::{COMPARISON, RANGE, starts_operand};
use super::super::recover::is_closer;
use super::loops::POSTFIX;
use crate::ast::{
    BinaryOp, Block, Condition, ConditionPart, Expr, ExprKind, FuncBody, If, Lambda, Pattern,
    PatternKind, Stmt, StmtKind, Type, TypeKind, UnaryOp,
};
use crate::token::{Token, TokenKind as T};

/// Type names that start a declaration in C, Java and Dart.
const C_TYPES: &[&str] = &[
    "int", "float", "double", "string", "String", "bool", "boolean", "char", "px", "auto", "val",
];

/// Keywords that start a statement and are followed by a name.
const STATEMENTS: &[T] = &[
    T::Let,
    T::Var,
    T::Return,
    T::While,
    T::For,
    T::If,
    T::Match,
    T::Await,
    T::Defer,
    T::Spawn,
];

impl Parser<'_> {
    /// `async let x = f()`, from Swift.
    #[cold]
    pub(in super::super) fn async_let(&mut self) -> Stmt {
        let (from, word) = (self.tok.span.start, self.tok.span);
        let to = self.nth_token(1).span.start;
        self.bump();
        let mut stmt = self.let_stmt();
        let StmtKind::Let { value, .. } = &mut stmt.kind else {
            return stmt;
        };
        let mut edits = vec![self.edit(from, to, "")];
        let is_started = matches!(value.kind, ExprKind::Spawn(_));
        let status = if is_started || matches!(value.kind, ExprKind::Call(_)) {
            FixStatus::Certain
        } else {
            FixStatus::Likely
        };
        if !is_started {
            let (at, span) = (value.span.start, value.span);
            edits.push(self.edit(at, at, "spawn "));
            let call = std::mem::replace(value, self.missing_expr());
            *value = Expr {
                span,
                kind: ExprKind::Spawn(Box::new(call)),
            };
        }
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                word,
                "a call that goes on beside this code is started with `spawn`",
            )
            .fix_edits(status, "write `spawn`", edits),
        );
        stmt
    }

    /// `for await x in xs`, at the `await`.
    #[cold]
    pub(in super::super) fn for_await(&mut self) {
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                self.tok.span,
                "`for` takes what is there already, and doesn't wait for the next",
            )
            .note("For one after the other as they come: `while let x = await next() { … }`."),
        );
        self.bump();
    }

    /// At an identifier that starts a statement. `Some(false)` when it was reported and stands for nothing.
    pub(in super::super) fn foreign_stmt(&mut self) -> Option<bool> {
        let next = self.nth_token(1);
        if next.newline_before {
            return None;
        }
        let word = self.word();
        // `val in xs` and `val is .a` ask something about `val`.
        let word_follows = next.kind.is_word() && !matches!(next.kind, T::In | T::Is)
            || next.kind == T::Underscore;
        match word {
            // `val (a, b) = pair`, from Kotlin
            "mut" | "val" | "auto"
                if word_follows
                    || next.kind == T::LParen
                        && self
                            .pair(self.pos + 1)
                            .is_some_and(|close| self.tokens[close + 1].kind == T::Eq) =>
            {
                self.read_as(if word == "mut" { T::Var } else { T::Let });
                Some(self.add(Self::let_stmt))
            }
            // `final int x = 1`, from Java and Dart
            "final" if next.kind.is_name() && self.nth(2).is_name() && self.nth(3) == T::Eq => {
                let message = "`let` says that a value never changes, so there is no `final`";
                self.drop_word("syntax.keyword", message.to_owned(), None);
                Some(self.add(Self::c_declaration))
            }
            "final" if next.kind.is_name() && matches!(self.nth(2), T::Eq | T::Colon) => {
                self.read_as(T::Let);
                Some(self.add(Self::let_stmt))
            }
            "elif" | "elseif" | "elsif" if !self.is_own(word) => {
                self.stray_else();
                Some(false)
            }
            "loop" if next.kind == T::LBrace => {
                self.keyword_mistake(self.tok.span, "while true");
                Some(self.add_kind(|p| {
                    let span = p.tok.span;
                    p.bump();
                    let body = p.beside(Self::block);
                    let cond = Condition {
                        parts: vec![ConditionPart::Expr(Expr {
                            span,
                            kind: ExprKind::Bool(true),
                        })],
                    };
                    StmtKind::While(cond, body)
                }))
            }
            "do" | "repeat"
                if next.kind == T::LBrace
                    && self
                        .pair(self.pos + 1)
                        .is_some_and(|close| self.tokens[close + 1].kind == T::While) =>
            {
                Some(self.add_kind(Self::do_while))
            }
            "try" | "do" if next.kind == T::LBrace => {
                self.no_exceptions();
                self.bump();
                self.beside(Self::block);
                self.skip_catches();
                Some(false)
            }
            "catch" | "except" if word_follows => {
                self.no_exceptions();
                self.skip_catches();
                Some(false)
            }
            "throw" | "raise" if starts_operand(next.kind) && !self.is_own(word) => {
                Some(self.add_kind(Self::throw))
            }
            "guard" if (word_follows || starts_operand(next.kind)) && !self.is_own(word) => {
                Some(self.add(Self::guard))
            }
            "foreach" if (word_follows || next.kind == T::LParen) && !self.is_own(word) => {
                self.read_as(T::For);
                Some(self.stmt())
            }
            "unless" if (word_follows || starts_operand(next.kind)) && !self.is_own(word) => {
                Some(self.add_kind(Self::unless))
            }
            "fn" | "def" | "function" | "fun" if word_follows && next.kind.is_name() => {
                self.read_as(T::Func);
                Some(self.add_some(Self::local_function))
            }
            _ if next.kind.is_name() && self.nth(2) == T::Eq && C_TYPES.contains(&word) => {
                Some(self.add(Self::c_declaration))
            }
            _ if self.starts_item() => {
                self.misplaced_item();
                Some(false)
            }
            _ if next.kind.is_name() && self.misspelled(STATEMENTS) => Some(self.stmt()),
            _ => None,
        }
    }

    /// `unless a { … }`, from Ruby.
    #[cold]
    fn unless(&mut self) -> StmtKind {
        let word = self.tok.span;
        self.bump();
        let start = self.tok.span.start;
        let cond = self.head(|p| p.beside(|p| p.expr_after("`unless`")));
        let is_alone = matches!(cond.kind, ExprKind::Paren(_))
            || !self.operand(&cond, POSTFIX).starts_with('(');
        let mut edits = vec![self.edit(word.start, start, if is_alone { "if !" } else { "if !(" })];
        if !is_alone {
            edits.push(self.edit(cond.span.end, cond.span.end, ")"));
        }
        self.report(
            Diagnostic::error("syntax.keyword", word, "`unless` is written `if !`").fix_edits(
                FixStatus::Certain,
                "write `if !`",
                edits,
            ),
        );
        let then = self.beside(Self::block);
        let or_else = self.eat(T::Else).then(|| self.beside(Self::block));
        let cond = Expr {
            span: cond.span,
            kind: ExprKind::Unary(UnaryOp::Not, Box::new(cond)),
        };
        StmtKind::Expr(Expr {
            span: self.span_from(word.start),
            kind: ExprKind::If(Box::new(If {
                cond: Condition {
                    parts: vec![ConditionPart::Expr(cond)],
                },
                then,
                or_else,
            })),
        })
    }

    /// At `try` and `catch`.
    #[cold]
    fn no_exceptions(&mut self) {
        let word = self.word();
        let message = format!("there is no `{word}`; a function that can fail returns a `Result`");
        self.report(
            Diagnostic::error("syntax.try", self.tok.span, message)
                .note("Use `match` on the result, or pass the error on with postfix `?`."),
        );
    }

    /// `catch e { … }` and the like.
    fn skip_catches(&mut self) {
        while matches!(self.word(), "catch" | "except" | "finally") {
            while !(self.at(T::LBrace) || is_closer(self.tok.kind)) {
                self.skip_one();
            }
            if self.at(T::LBrace) {
                self.beside(Self::block);
            }
        }
    }

    /// `assert e`, which only a spec has.
    #[cold]
    pub(in super::super) fn assert(&mut self) -> StmtKind {
        if self.in_test {
            self.read_as(T::Expect);
            self.bump();
            return StmtKind::Expect(self.expr_here());
        }
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                self.tok.span,
                "`assert` belongs in a `spec`, where it is proved for every size and value",
            )
            .note("`panic(\"…\")` stops the program with a message, and in a `test`, `expect` checks a condition."),
        );
        self.bump();
        let value = self.expr_here();
        StmtKind::Expr(Expr {
            span: value.span,
            kind: ExprKind::Error,
        })
    }

    /// `do { … } while c`
    #[cold]
    fn do_while(&mut self) -> StmtKind {
        let word = self.tok.span;
        self.bump();
        let body = self.beside(Self::block);
        self.bump();
        let cond = self.beside(|p| p.condition("`while`"));
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                word,
                "a loop has its condition in front: `while c { … }`",
            )
            .note("One that runs at least once is `while true { …; if !c { break } }`."),
        );
        StmtKind::While(cond, body)
    }

    /// `throw e` or `raise e`
    #[cold]
    fn throw(&mut self) -> StmtKind {
        let word = self.tok.span;
        self.bump();
        let value = self.beside(Self::expr);
        let edits = vec![
            self.edit(word.start, value.span.start, "return .error("),
            self.edit(value.span.end, value.span.end, ")"),
        ];
        self.report(
            Diagnostic::error(
                "syntax.try",
                word,
                format!(
                    "errors are returned, not thrown with `{}`",
                    self.slice(word)
                ),
            )
            .fix_edits(FixStatus::Likely, "return the error", edits),
        );
        StmtKind::Expr(value)
    }

    /// `int x = 5`
    #[cold]
    fn c_declaration(&mut self) -> Stmt {
        let ty = self.tok.span;
        let name = self.nth_token(1).span;
        let better = match self.word() {
            "double" => "float",
            "String" => "string",
            "boolean" => "bool",
            word => word,
        };
        let text = format!("let {}: {better}", self.slice(name));
        self.report(
            Diagnostic::error(
                "syntax.declaration",
                ty,
                "a variable is declared with `let` or `var`, and its type follows the name",
            )
            .fix(
                FixStatus::Certain,
                format!("write `{text}`"),
                ty.to(name),
                text.clone(),
            ),
        );
        let written = self.ty();
        let ident = self.ident();
        self.bump();
        let value = self.beside(|p| p.expr_after("`=`"));
        Stmt {
            span: self.span_from(ty.start),
            kind: StmtKind::Let {
                mutable: false,
                pattern: Pattern {
                    span: ident.span,
                    kind: PatternKind::Name(ident.name),
                },
                ty: Some(written),
                value,
                or_else: None,
            },
        }
    }

    /// `guard let x = y else { … }` and `guard c else { … }`, from Swift.
    #[cold]
    fn guard(&mut self) -> Stmt {
        let word = self.tok.span;
        self.bump();
        if self.at(T::Let) || self.at(T::Var) {
            let edit = self.edit(word.start, self.tok.span.start, "");
            self.report(
                Diagnostic::error("syntax.keyword", word, "`let … else` needs no `guard`")
                    .fix_edits(FixStatus::Certain, "remove `guard`", vec![edit]),
            );
            return self.let_stmt();
        }
        let from = self.tok.span.start;
        let value = self.beside(|p| p.head(|p| p.expr_after("`guard`")));
        let to = value.span.end;
        let mut or_else = self.missing_block();
        if self.eat(T::Else) {
            let mut diagnostic = Diagnostic::error(
                "syntax.keyword",
                word,
                "`guard c else { … }` is written `if !c { … }`",
            );
            // A condition that is missing stands before the `else`.
            if from < to {
                let edits = vec![
                    self.edit(word.start, from, "if !("),
                    self.edit(to, self.tok.span.start, ") "),
                ];
                diagnostic = diagnostic.fix_edits(FixStatus::Certain, "write `if`", edits);
            }
            self.report(diagnostic);
            or_else = self.beside(Self::block);
        } else {
            self.expected("`else`");
        }
        let span = value.span;
        let not = Expr {
            span,
            kind: ExprKind::Unary(UnaryOp::Not, Box::new(value)),
        };
        let expr = Expr {
            span: self.span_from(word.start),
            kind: ExprKind::If(Box::new(If {
                cond: Condition {
                    parts: vec![ConditionPart::Expr(not)],
                },
                then: or_else,
                or_else: None,
            })),
        };
        Stmt {
            span: expr.span,
            kind: StmtKind::Expr(expr),
        }
    }

    // `else`.

    /// `elif`, `elseif` or `elsif` after the block of an `if`.
    pub(in super::super) fn at_elif(&self) -> bool {
        self.at(T::Ident) && matches!(self.word(), "elif" | "elseif" | "elsif")
    }

    #[cold]
    pub(in super::super) fn elif(&mut self) -> Block {
        self.keyword_mistake(self.tok.span, "else if");
        // `if_expr` consumes one token where `if` would be.
        self.else_if()
    }

    /// `else` that belongs to nothing.
    #[cold]
    pub(in super::super) fn stray_else(&mut self) {
        self.structural(|p| {
            Diagnostic::error(
                "syntax.unexpected",
                p.tok.span,
                "this `else` has no `if` before it",
            )
        });
        self.bump();
        self.hush();
        if self.at(T::If) {
            self.bump();
            self.condition("`if`");
        }
        if self.at(T::LBrace) {
            self.beside(Self::block);
        }
    }

    // Declarations in blocks.

    /// `let mut x`, at `mut`.
    #[cold]
    pub(in super::super) fn let_mut(&mut self, start: u32) {
        let word = self.tok.span;
        let edit = self.edit(start, word.end, "var");
        self.report(
            Diagnostic::error("syntax.keyword", word, "`let mut` is written `var`").fix_edits(
                FixStatus::Certain,
                "write `var`",
                vec![edit],
            ),
        );
        self.bump();
    }

    /// `let x := e`, at `:`.
    #[cold]
    pub(in super::super) fn walrus(&mut self) {
        let span = self.tok.span.to(self.nth_token(1).span);
        self.report(
            Diagnostic::error("syntax.operator", span, "`:=` is written `=` here").fix(
                FixStatus::Certain,
                "write `=`",
                span,
                "=",
            ),
        );
        self.bump();
    }

    /// `a = b = c`, at the second `=`.
    #[cold]
    pub(in super::super) fn second_assignment(
        &mut self,
        start: u32,
        op: Option<BinaryOp>,
        target: &Expr,
        value: &Expr,
    ) {
        let sign = self.tok.span;
        let mut diagnostic = Diagnostic::error(
            "syntax.assignment",
            sign,
            "an assignment has no value, so it can't be assigned again",
        );
        self.bump();
        self.beside(|p| p.expr_after("`=`"));
        if op.is_none() && !(self.at(T::Eq) && self.same_line()) {
            let end = self.prev.span.end;
            let second = format!("; {} = {}", self.slice(target.span), self.slice(value.span));
            let edits = vec![
                self.edit(start, value.span.start, ""),
                self.edit(end, end, second),
            ];
            diagnostic =
                diagnostic.fix_edits(FixStatus::Likely, "assign one after the other", edits);
        }
        self.report(diagnostic);
        while self.at(T::Eq) && self.same_line() {
            self.bump();
            self.beside(|p| p.expr_after("`=`"));
        }
    }

    /// `let a = 1, b = 2`, at `,`, where the `let` or the name began at `start`.
    #[cold]
    pub(in super::super) fn second_let(&mut self, start: u32, word: &str, mutable: bool) {
        let span = self.tok.span;
        let word = word.trim_matches('`');
        let next = self.nth_token(1);
        // `b: 2` can be an argument behind a `)` too many, and `b: int = 2` can't.
        let named = next.kind.is_name()
            && match self.nth(2) {
                T::Eq => true,
                T::Colon => (3..32)
                    .take_while(|i| !self.nth_token(*i).newline_before)
                    .any(|i| self.nth(i) == T::Eq),
                _ => false,
            };
        if next.newline_before {
            let (indent, own) = (self.indent(next.span.start), self.indent(start));
            let deeper = indent > own;
            let is_again = |(at, _): (usize, bool)| self.tokens[at].span.start == start;
            let beside = indent == own && self.recovery.let_again.is_some_and(is_again);
            if !(named && (deeper || beside)) {
                let needs_sign = self.needs_sign(next);
                self.structural(|_| {
                    let message = "statements are separated by line breaks, not commas";
                    // `(c, d) = pair` would get new values.
                    let pair = matches!(next.kind, T::LParen | T::LBracket | T::LBrace);
                    let status = if deeper || beside || pair {
                        FixStatus::Likely
                    } else {
                        FixStatus::Certain
                    };
                    let (title, text) = match needs_sign {
                        true => ("write `;`", ";"),
                        false => ("remove the comma", ""),
                    };
                    Diagnostic::error("syntax.separator", span, message)
                        .fix(status, title, span, text)
                });
                self.bump();
                return;
            }
        }
        let diagnostic = Diagnostic::error(
            "syntax.declaration",
            span,
            format!("each `{word}` declares one name"),
        );
        if named {
            let edits = if next.newline_before {
                let name = next.span.start;
                vec![
                    self.edit(span.start, span.end, ""),
                    self.edit(name, name, format!("{word} ")),
                ]
            } else {
                vec![self.edit(span.start, span.end, format!("; {word}"))]
            };
            self.grouped(
                self.recovery.item,
                diagnostic.fix_edits(
                    FixStatus::Certain,
                    format!("write `{word}` before each"),
                    edits,
                ),
            );
            self.bump();
            self.recovery.let_again = Some((self.pos, mutable));
        } else {
            self.structural(|_| diagnostic);
            self.skip_line();
        }
    }

    /// At `,` after a name: true for `let a, b = pair`, from Python or Go.
    pub(in super::super) fn pair_follows(&self) -> bool {
        let mut i = 0;
        while self.nth(i) == T::Comma
            && (self.nth(i + 1).is_name() || self.nth(i + 1) == T::Underscore)
        {
            i += 2;
        }
        i > 0 && self.nth(i) == T::Eq && (i > 2 || !self.nth_token(i).newline_before)
    }

    /// `const x = 1` where statements are.
    #[cold]
    pub(in super::super) fn const_in_block(&mut self) -> Stmt {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                span,
                "`const` declares constants of a module or type; here it is `let`",
            )
            .fix(FixStatus::Certain, "write `let`", span, "let"),
        );
        self.tok.kind = T::Let;
        self.let_stmt()
    }

    /// `func f(…) { … }` where statements are. It becomes `let f = (…) => …`.
    #[cold]
    pub(in super::super) fn local_function(&mut self) -> Option<Stmt> {
        let start = self.tok.span;
        let func = self.func(None, Default::default());
        let end = self.prev.span.end;
        let mut diagnostic = Diagnostic::error(
            "syntax.local_function",
            start,
            "a function inside a function is a value: `let f = (x) => …`",
        );
        let Some(body) = func.body else {
            self.report(diagnostic);
            return None;
        };
        let (body_start, body_span) = match &body {
            FuncBody::Expr(e) => (e.span.start, e.span),
            FuncBody::Block(b) => (b.span.start, b.span),
        };
        if func.params.iter().any(|p| p.is_mutating) {
            diagnostic = diagnostic.note(
                "A value can't have `mutating` parameters: declare the function outside of this one.",
            );
        } else if func.generics.is_empty() && func.needs.is_empty() {
            let params: Vec<String> = func
                .params
                .iter()
                .map(|p| match &p.ty {
                    Some(ty) => format!("{}: {}", p.name.name, self.slice(ty.span)),
                    None => p.name.name.to_string(),
                })
                .collect();
            let word = if func.is_async { "async " } else { "" };
            let first = self.tokens.partition_point(|t| t.span.start < body_start);
            let inside = &self.tokens[first..self.pos];
            // A value isn't known inside of itself.
            let calls_itself = inside
                .iter()
                .any(|t| t.kind.is_name() && self.slice(t.span) == func.name.name.as_str());
            let is_plain = calls_itself || func.params.iter().any(|p| p.is_out || p.ty.is_none());
            let has_default = func.params.iter().any(|p| p.default.is_some());
            let status = match is_plain || has_default {
                true => FixStatus::Likely,
                false => FixStatus::Certain,
            };
            let ty = match &func.ret {
                Some(ret) if self.says_type(ret, inside) => {
                    let types: Vec<&str> = (func.params.iter())
                        .filter_map(|p| p.ty.as_ref().map(|ty| self.slice(ty.span)))
                        .collect();
                    format!(": {word}({}) -> {}", types.join(", "), self.slice(ret.span))
                }
                _ => String::new(),
            };
            let name = func.name.name;
            let text = format!("let {name}{ty} = {word}({}) => ", params.join(", "));
            let edit = self.edit(start.start, body_start, text);
            diagnostic = diagnostic.fix_edits(status, "make it a value", vec![edit]);
            if has_default {
                diagnostic = diagnostic.note("Its parameters have no default values then.");
            }
        }
        self.report(diagnostic);
        let body = match body {
            FuncBody::Expr(e) => e,
            FuncBody::Block(b) => Expr {
                span: body_span,
                kind: ExprKind::Block(b),
            },
        };
        let span = self.span_from(start.start);
        debug_assert_eq!(span.end, end);
        let value = Expr {
            span,
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async: func.is_async,
                params: func.params,
                body,
            })),
        };
        Some(Stmt {
            span,
            kind: StmtKind::Let {
                mutable: false,
                pattern: Pattern {
                    span: func.name.span,
                    kind: PatternKind::Name(func.name.name),
                },
                ty: None,
                value,
                or_else: None,
            },
        })
    }

    /// Whether the result type of a function says more than its body, whose tokens are `inside`: `none`, `.a`, `[]` and
    /// `1` take their type from what is around them.
    fn says_type(&self, ret: &Type, inside: &[Token]) -> bool {
        let is_open = |kind: T| match kind {
            T::None | T::Dot | T::LBracket => true,
            T::Number => self.slice(ret.span) == "float",
            _ => false,
        };
        matches!(ret.kind, TypeKind::Optional(_))
            || inside.first().is_some_and(|t| is_open(t.kind))
            || inside
                .windows(2)
                .any(|w| w[0].kind == T::Return && is_open(w[1].kind))
    }

    /// `_ = f()`
    #[cold]
    pub(in super::super) fn discard(&mut self) -> Stmt {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.declaration",
                span,
                "a result is ignored with `let _ = …`",
            )
            .fix(FixStatus::Certain, "add `let`", span.at_start(), "let "),
        );
        self.bump();
        self.bump();
        let value = self.beside(|p| p.expr_after("`=`"));
        Stmt {
            span: self.span_from(span.start),
            kind: StmtKind::Let {
                mutable: false,
                pattern: Pattern {
                    span,
                    kind: PatternKind::Any,
                },
                ty: None,
                value,
                or_else: None,
            },
        }
    }

    /// After an expression that starts a statement: `x := e`, `x: T = e`, `x ??= e`, `x++`.
    #[cold]
    pub(in super::super) fn odd_assignment(&mut self, left: Expr) -> Stmt {
        let start = left.span.start;
        let sign = self.tok.span;
        let next = self.nth_token(1);
        let done = |left: Expr| Stmt {
            span: left.span,
            kind: StmtKind::Expr(left),
        };
        if self.at(T::Colon) {
            let ExprKind::Name(name) = left.kind else {
                return done(left);
            };
            let typed = if next.kind == T::Eq && next.span.start == sign.end {
                None
            } else {
                match self.scan_type(self.pos + 1, 0) {
                    Some(end) if self.tokens[end].kind == T::Eq => Some(()),
                    _ => return done(left),
                }
            };
            let mut edits = vec![self.edit(start, start, "let ")];
            self.bump();
            let ty = typed.map(|()| self.ty());
            if ty.is_none() {
                edits.push(self.edit(sign.start, next.span.end, "="));
            }
            self.bump();
            self.report(
                Diagnostic::error(
                    "syntax.declaration",
                    left.span,
                    format!("`{name}` is declared with `let` or `var`"),
                )
                .fix_edits(FixStatus::Certain, "add `let`", edits),
            );
            let value = self.beside(|p| p.expr_after("`=`"));
            return Stmt {
                span: self.span_from(start),
                kind: StmtKind::Let {
                    mutable: false,
                    pattern: Pattern {
                        span: left.span,
                        kind: PatternKind::Name(name),
                    },
                    ty,
                    value,
                    or_else: None,
                },
            };
        }
        // Without a target, that was said.
        if next.span.start != sign.end || left.span.start == left.span.end {
            return done(left);
        }
        if matches!(self.tok.kind, T::Plus | T::Minus) {
            // `x++`
            let (op, text) = if self.at(T::Plus) {
                (BinaryOp::Add, " += 1")
            } else {
                (BinaryOp::Sub, " -= 1")
            };
            let both = sign.to(next.span);
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    both,
                    format!("`{}` is written `{}`", self.slice(both), text.trim()),
                )
                .fix(
                    FixStatus::Certain,
                    format!("write `{}`", text.trim()),
                    both,
                    text,
                ),
            );
            self.bump();
            self.bump();
            let value = Expr {
                span: both,
                kind: ExprKind::Number(crate::ast::Number {
                    value: crate::ast::NumberValue::Int(1),
                    unit: None,
                }),
            };
            return Stmt {
                span: self.span_from(start),
                kind: StmtKind::Assign {
                    target: left,
                    op: Some(op),
                    value,
                },
            };
        }
        if next.kind != T::Eq {
            return done(left);
        }
        let op = match self.tok.kind {
            T::QuestionQuestion => BinaryOp::Coalesce,
            T::PipePipe => BinaryOp::Or,
            _ => BinaryOp::And,
        };
        let both = sign.to(next.span);
        let text = format!("= {} {}", self.slice(left.span), op.text());
        // What is called for the target would be called twice.
        let status = if self.slice(left.span).contains('(') {
            FixStatus::Likely
        } else {
            FixStatus::Certain
        };
        self.bump();
        self.bump();
        // Not `left ?? value`: with a copy of the target in it, the tree would double with each level of nesting.
        let value = self.beside(|p| p.expr_after("`=`"));
        let title = format!("write `{text}`");
        let mut edits = vec![self.edit(both.start, both.end, text)];
        // `a &&= b || c` changes `a` by all that follows.
        let weaker = match value.kind {
            ExprKind::Binary(inner, ..) if inner == op => false,
            ExprKind::Binary(inner, ..) => inner.precedence() <= op.precedence(),
            ExprKind::Is(..) => COMPARISON <= op.precedence(),
            ExprKind::Range { .. } => RANGE <= op.precedence(),
            _ => false,
        };
        if weaker {
            let span = value.span;
            edits.push(self.edit(span.start, span.start, "("));
            edits.push(self.edit(span.end, span.end, ")"));
        }
        self.report(
            Diagnostic::error(
                "syntax.operator",
                both,
                format!("there is no `{}`; name the target twice", self.slice(both)),
            )
            .fix_edits(status, title, edits),
        );
        Stmt {
            span: self.span_from(start),
            kind: StmtKind::Assign {
                target: left,
                op: None,
                value,
            },
        }
    }
}
