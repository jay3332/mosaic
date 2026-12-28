//! Functions without a name, and `forall` and `exists`.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::naming::Case;
use crate::ast::{Block, Expr, ExprKind, Ident, Lambda, Param, Quantifier, StmtKind};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// At `(`: true when it starts `(a, b: T) =>`, or this with an arrow or a result type from another language.
    pub(super) fn at_lambda(&self) -> bool {
        if self.ctx.guard {
            return false;
        }
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |t| t.kind);
        let mut i = self.pos + 1;
        loop {
            if kind(i) == T::RParen {
                return kind(i + 1) == T::FatArrow || self.at_odd_arrow(i + 1);
            }
            if self.changes_param(i) {
                i += 1;
            }
            let is_reserved =
                kind(i).is_keyword() && matches!(kind(i + 1), T::Colon | T::Comma | T::RParen);
            if !(kind(i).is_name() || kind(i) == T::Underscore || is_reserved) {
                return false;
            }
            i += 1;
            if kind(i) == T::Colon {
                match self.scan_type(i + 1, 0) {
                    Some(end) => i = end,
                    None => return false,
                }
            }
            match kind(i) {
                T::Comma => i += 1,
                T::RParen => {}
                // A default value, which is a mistake.
                T::Eq => match self.scan_default(i + 1) {
                    Some(end) => i = end,
                    None => return false,
                },
                _ => return false,
            }
        }
    }

    /// Whether token `i` is the `mutating` of `(mutating x) => …`, which the checker reports, or the word of another language.
    fn changes_param(&self, i: usize) -> bool {
        let Some([word, name, ..]) = self.tokens.get(i..) else {
            return false;
        };
        name.kind.is_name()
            && match word.kind {
                T::Mutating => true,
                T::Ident => ["inout", "ref"].contains(&self.slice(word.span)),
                _ => false,
            }
    }

    /// Whether token `i` is the `->` of `(a) -> a + 1`, or the `:` of `(a: int): int => a + 1`.
    fn at_odd_arrow(&self, i: usize) -> bool {
        let Some(sign) = self.tokens.get(i).filter(|t| !t.newline_before) else {
            return false;
        };
        match sign.kind {
            T::Arrow => true,
            // `[(a): b => c]` is a map.
            T::Colon if !self.ctx.key => self
                .scan_type(i + 1, 0)
                .is_some_and(|end| self.tokens[end].kind == T::FatArrow),
            _ => false,
        }
    }

    /// The same behind the parameters.
    #[cold]
    fn odd_arrow(&mut self) {
        let sign = self.tok.span;
        let end = self.scan_type(self.pos + 1, 0);
        if let Some(end) = end.filter(|end| self.tokens[*end].kind == T::FatArrow) {
            let span = sign.to(self.tokens[end - 1].span);
            let edit = self.edit(self.prev.span.end, span.end, "");
            self.report(
                Diagnostic::error(
                    "syntax.lambda",
                    span,
                    "the result type of a function without a name comes from its body, and isn't written",
                )
                .fix_edits(FixStatus::Likely, "remove it", vec![edit]),
            );
            while self.pos < end {
                self.bump();
            }
        } else if self.at(T::Arrow) {
            let message = "functions are written with `=>`; `->` is for types";
            self.report(Diagnostic::error("syntax.operator", sign, message).fix(
                FixStatus::Certain,
                "write `=>`",
                sign,
                "=>",
            ));
            self.tok.kind = T::FatArrow;
        }
        self.expect(T::FatArrow);
    }

    /// The token after a default value that starts at token `i`: a `,` or `)`.
    #[cold]
    fn scan_default(&self, mut i: usize) -> Option<usize> {
        let mut depth = 0u32;
        // Long enough for any value that somebody would write there.
        for token in self.tokens.get(i..)?.iter().take(64) {
            match token.kind {
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::Comma if depth == 0 => {
                    return Some(if token.kind == T::Comma { i + 1 } else { i });
                }
                T::RParen | T::RBracket | T::RBrace => depth = depth.checked_sub(1)?,
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// `= value` after a parameter of a lambda.
    #[cold]
    fn lambda_default(&mut self) {
        let from = self.prev.span;
        let start = self.tok.span;
        self.bump();
        self.expr_after("`=`");
        let span = start.to(self.prev.span);
        self.report(
            Diagnostic::error(
                "syntax.lambda",
                span,
                "parameters of a function without a name have no default values",
            )
            .fix(
                FixStatus::Likely,
                "remove the value",
                from.at_end().to(span),
                "",
            ),
        );
    }

    #[inline(never)]
    pub(super) fn async_lambda(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let lambda = match self.tok.kind {
            T::LParen => self.at_lambda(),
            kind => (kind.is_name() || kind == T::Underscore) && self.nth(1) == T::FatArrow,
        };
        if lambda {
            let mut expr = self.lambda(true);
            expr.span.start = start;
            return expr;
        }
        self.expected("a function such as `() => …` after `async`");
        if self.starts_operand() && !self.at(T::Async) {
            return self.binary(0);
        }
        self.missing_expr()
    }

    #[inline(never)]
    pub(super) fn lambda(&mut self, is_async: bool) -> Expr {
        let start = self.tok.span.start;
        let params = if self.at(T::LParen) {
            self.list("a parameter", |p| {
                let is_mutating = p.param_changes();
                let is_reserved =
                    p.tok.kind.is_keyword() && matches!(p.nth(1), T::Colon | T::Comma | T::RParen);
                let name = match is_reserved {
                    true => p.reserved_name(),
                    false => p.binding_name()?,
                };
                let ty = p.eat(T::Colon).then(|| p.ty_after("`:`"));
                if p.at(T::Eq) {
                    p.lambda_default();
                }
                Some(Param {
                    is_out: false,
                    is_kept: false,
                    is_mutating,
                    name,
                    ty,
                    default: None,
                    given: None,
                })
            })
        } else {
            let name = self.ident();
            self.declare(name, Case::Snake, "parameter");
            vec![Param {
                is_out: false,
                is_kept: false,
                is_mutating: false,
                name,
                ty: None,
                default: None,
                given: None,
            }]
        };
        if !self.eat(T::FatArrow) {
            self.odd_arrow();
        }
        let body = self.lambda_body_deeper();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async,
                params,
                body,
            })),
        }
    }

    /// A parameter name or `_`.
    pub(super) fn binding_name(&mut self) -> Option<crate::ast::Ident> {
        if !(self.tok.kind.is_name() || self.at(T::Underscore)) {
            return None;
        }
        let name = self.ident();
        self.declare(name, Case::Snake, "parameter");
        Some(name)
    }

    pub(super) fn lambda_body_deeper(&mut self) -> Expr {
        match self.deeper(Self::lambda_body) {
            Some(body) => body,
            None => self.missing_expr(),
        }
    }

    /// What follows `=>` in a lambda: an expression, a block, or a statement, which becomes a block.
    pub(super) fn lambda_body(&mut self) -> Expr {
        if self.at(T::LBrace) {
            let block = self.block();
            return Expr {
                span: block.span,
                kind: ExprKind::Block(block),
            };
        }
        let stmt = self.arrow_stmt();
        match stmt.kind {
            StmtKind::Expr(expr) => expr,
            _ => Expr {
                span: stmt.span,
                kind: ExprKind::Block(Block {
                    span: stmt.span,
                    stmts: vec![stmt],
                }),
            },
        }
    }

    /// `(a + b) => …`, `((a, b)) => …`, `x -> …`: something that looks like a lambda but isn't one.
    #[cold]
    pub(super) fn odd_lambda(&mut self, left: Expr) -> Expr {
        let arrow = self.tok.span;
        let start = left.span.start;
        let mut params = Vec::new();
        let plain = lambda_params(&left, &mut params);
        if self.at(T::Arrow) {
            if !plain {
                return left;
            }
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    arrow,
                    "functions are written with `=>`; `->` is for types",
                )
                .fix(FixStatus::Certain, "write `=>`", arrow, "=>"),
            );
        } else if matches!(left.kind, ExprKind::Paren(_) | ExprKind::Tuple(_)) {
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.lambda",
                    left.span,
                    "the parameters of a function must be names",
                )
                .note("Take a tuple apart in the body: `pair => { let (a, b) = pair … }`.")
            });
        } else if let ExprKind::Binary(op, ..) = left.kind {
            // `a ?? x => x`
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.lambda",
                    arrow,
                    format!(
                        "a function after `{}` needs parentheses around it",
                        op.text()
                    ),
                )
            });
        } else {
            self.expected("the end of the expression");
        }
        self.bump();
        let body = self.lambda_body_deeper();
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Lambda(Box::new(Lambda {
                is_async: false,
                params,
                body,
            })),
        }
    }

    // Quantifiers.

    /// `(k, v) in` behind `forall` or `exists`, as in a `for`.
    pub(super) fn at_pair_of_names(&self) -> bool {
        self.nth(1) == T::LParen
            && self.nth(2).is_name()
            && self.nth(3) == T::Comma
            && self.nth(4).is_name()
            && self.nth(5) == T::RParen
            && self.nth(6) == T::In
    }

    /// Goes past `(k, v)`, after saying that it can't be taken apart here.
    #[cold]
    fn pair_of_names(&mut self, word: &str) {
        let start = self.tok.span.start;
        for _ in 0..5 {
            self.bump();
        }
        let span = self.span_from(start);
        self.report(
            Diagnostic::error(
                "syntax.expected",
                span,
                format!("`{word}` gives each item one name"),
            )
            .note(format!(
                "`{word} k in map.keys {{ map[k] == 0 }}` goes through a map, and `{word} pair in pairs {{ pair.1 == 0 }}` through a list of pairs"
            )),
        );
    }

    /// `forall a, b in e where c { e }`
    #[inline(never)]
    pub(super) fn quantifier(&mut self) -> Expr {
        let start = self.tok.span.start;
        let exists = self.at(T::Exists);
        let takes_apart = self.at_pair_of_names();
        self.bump();
        if takes_apart {
            self.pair_of_names(if exists { "exists" } else { "forall" });
            // What follows is read as with one name, and nothing more is said about it.
            self.quantified(start, exists, Vec::new());
            return Expr {
                span: self.span_from(start),
                ..self.missing_expr()
            };
        }
        let mut names = Vec::new();
        loop {
            if self.at(T::Underscore) {
                self.expected("a name for each value");
            }
            match self.binding_name() {
                Some(name) => names.push(name),
                None => {
                    self.expected("a name");
                    break;
                }
            }
            if !self.eat(T::Comma) {
                break;
            }
        }
        self.quantified(start, exists, names)
    }

    /// The rest, from `in` on.
    fn quantified(&mut self, start: u32, exists: bool, names: Vec<Ident>) -> Expr {
        let domain = if self.expect(T::In) {
            self.beside(|p| p.head(|p| p.expr_after("`in`")))
        } else {
            self.missing_expr()
        };
        let filter = (self.at(T::Where))
            .then(|| self.bump())
            .map(|()| self.beside(|p| p.head(|p| p.expr_after("`where`"))));
        let body = if self.at(T::LBrace) {
            let open = self.pos;
            self.bump();
            let body = self.beside(|p| {
                p.within(super::Ctx::BLOCK, |p| {
                    if p.starts_operand() {
                        p.expr()
                    } else {
                        p.expr_after("`{`")
                    }
                })
            });
            self.close_brace(open);
            body
        } else {
            self.expected("`{` and what must hold");
            self.missing_expr()
        };
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Quantifier(Box::new(Quantifier {
                exists,
                names,
                domain,
                filter,
                body,
            })),
        }
    }
}

/// The names in `x`, `(x)`, `(a, b)` or `((a, b))` as parameters; false when there is anything else.
fn lambda_params(expr: &Expr, out: &mut Vec<Param>) -> bool {
    match &expr.kind {
        ExprKind::Name(name) => {
            out.push(Param {
                is_out: false,
                is_kept: false,
                is_mutating: false,
                name: crate::ast::Ident {
                    name: *name,
                    span: expr.span,
                },
                ty: None,
                default: None,
                given: None,
            });
            true
        }
        ExprKind::Paren(inner) => lambda_params(inner, out),
        ExprKind::Tuple(parts) => parts.iter().all(|p| lambda_params(p, out)),
        _ => false,
    }
}
