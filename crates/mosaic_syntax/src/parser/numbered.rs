//! Enums whose cases have numbers: `enum Kind: uint8 { case hello = 1, case bye = 2 }`.
//!
//! What such an enum gets for it is written here as if somebody had: `computed number`, a `match` over the cases, and
//! `static func from`, one over the numbers. So nothing behind the parser has to know them.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::Parser;
use crate::ast::{
    Arm, Block, Case, Expr, ExprKind, Func, FuncBody, Ident, Match, Number, NumberValue, Param,
    Path, Pattern, PatternKind, Stmt, StmtKind, Type, TypeKind, TypeMember, UnaryOp,
};
use crate::token::TokenKind as T;

/// Documentation of the two members.
const NUMBER: &str = "The number of the case, as it is written in the enum.";
const FROM: &str = "The case with this number, or `none` if no case has it.";

impl Parser<'_> {
    /// `: uint8` after the name of an enum. Traits begin with a large letter, and aren't written there. A name of the program does
    /// too, as in `type Byte = uint8`, so then the numbers of the cases say which of both it is.
    pub(super) fn number_type(&mut self) -> Option<Type> {
        if !(self.at(T::Colon) && self.same_line()) || self.nth_token(1).newline_before {
            return None;
        }
        let mut last = 1;
        while self.nth(last + 1) == T::Dot && self.nth(last + 2).is_name() {
            last += 2;
        }
        let open = last + 1;
        let word = self.nth_word(last);
        let is_number = word.starts_with(|c: char| c.is_ascii_lowercase())
            || word.starts_with("Int")
            || word.starts_with("UInt")
            || self.nth(last).is_name() && self.has_case_number(open);
        if !is_number || self.nth(open) != T::LBrace {
            return None;
        }
        self.bump();
        Some(self.ty())
    }

    /// Whether a case has a number, in the braces that open `at` tokens after this one. One with a text has none.
    fn has_case_number(&self, at: usize) -> bool {
        let mut depth = 0_usize;
        for i in at..self.tokens.len() {
            match self.nth(i) {
                T::LBrace | T::LParen | T::LBracket => depth += 1,
                T::RBrace | T::RParen | T::RBracket if depth > 1 => depth -= 1,
                T::RBrace | T::RParen | T::RBracket | T::Eof => return false,
                T::Case
                    if depth == 1
                        && self.nth(i + 2) == T::Eq
                        && !matches!(self.nth(i + 3), T::Str | T::StrStart) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// `= 1` after a case, at `=`.
    pub(super) fn case_number(&mut self) -> Option<Expr> {
        let from = self.prev.span.end;
        let sign = self.tok.span;
        self.bump();
        let value = self.beside(|p| p.expr_after("`=`"));
        if value.whole_number().is_some() || matches!(value.kind, ExprKind::Error) {
            return Some(value);
        }
        let edit = self.edit(from, self.prev.span.end, "");
        let diagnostic = if matches!(value.kind, ExprKind::Str(_)) {
            Diagnostic::error("syntax.case", sign, "a case has no text of its own").note(
                "Its name is `.name`. A text for people comes from a `computed` that matches on `self`.",
            )
        } else {
            Diagnostic::error(
                "syntax.case",
                sign,
                "the number of a case is written as a whole number, like `1`, `0x51` or `-1`",
            )
        };
        self.report(diagnostic.fix_edits(FixStatus::Likely, "remove the value", vec![edit]));
        None
    }

    /// `number` and `from`, if every case has a number and holds nothing. The checker reports all others.
    pub(super) fn numbered(
        &mut self,
        name: Ident,
        number_type: Option<&Type>,
        cases: &[Case],
    ) -> Vec<TypeMember> {
        let mut numbers = Vec::with_capacity(cases.len());
        for case in cases {
            let Some(number) = case.number.as_ref().filter(|_| case.payload.is_empty()) else {
                return Vec::new();
            };
            let Some(value) = number.whole_number() else {
                return Vec::new();
            };
            numbers.push((case.name, number, value));
        }
        if numbers.is_empty() {
            return Vec::new();
        }
        // Nobody wrote these, so they have places without a letter. Only the numbers have their own, for what is said
        // about one that doesn't fit.
        let at = name.span.at_start();
        let from_at = name.span.at_end();
        let number_arms = numbers.iter().map(|(case, number, _)| {
            let value = (*number).clone();
            arm(number.span, case_pattern(*case, at), value)
        });
        let number_arms = number_arms.collect();
        let int = self.names.get("int");
        let member = TypeMember::Computed {
            docs: Some(NUMBER.to_owned()),
            is_private: false,
            is_intrinsic: false,
            name: Ident {
                name: self.names.get("number"),
                span: at,
            },
            ty: number_type.cloned().unwrap_or_else(|| named(int, at)),
            value: Some(matched(expr(ExprKind::SelfValue, at), number_arms)),
        };

        let mut seen = std::collections::HashSet::new();
        let mut arms = Vec::with_capacity(numbers.len() + 1);
        for (case, _, value) in &numbers {
            // Two cases with one number are reported, and the first one keeps it.
            if i64::try_from(*value).is_err() || !seen.insert(*value) {
                continue;
            }
            let pattern = Pattern {
                span: from_at,
                kind: PatternKind::Literal(Box::new(literal(*value, from_at))),
            };
            let name = Ident {
                name: case.name,
                span: from_at,
            };
            arms.push(arm(
                from_at,
                pattern,
                expr(ExprKind::Implied(name), from_at),
            ));
        }
        let any = Pattern {
            span: from_at,
            kind: PatternKind::Any,
        };
        arms.push(arm(from_at, any, expr(ExprKind::None, from_at)));
        let param = self.names.get("number");
        let this = named(self.names.get("Self"), from_at);
        let from = Func {
            docs: Some(FROM.to_owned()),
            is_private: false,
            span: from_at,
            is_async: false,
            is_static: true,
            is_const: true,
            is_mutating: false,
            is_pure: false,
            is_intrinsic: false,
            name: Ident {
                name: self.names.get("from"),
                span: from_at,
            },
            generics: Vec::new(),
            params: vec![Param {
                is_out: false,
                is_kept: false,
                is_mutating: false,
                name: Ident {
                    name: param,
                    span: from_at,
                },
                ty: Some(named(self.names.get("int64"), from_at)),
                default: None,
                given: None,
            }],
            ret: Some(Type {
                span: from_at,
                kind: TypeKind::Optional(Box::new(this)),
            }),
            given: None,
            needs: Vec::new(),
            needs_span: None,
            body: Some(FuncBody::Expr(matched(
                expr(ExprKind::Name(param), from_at),
                arms,
            ))),
        };
        vec![member, TypeMember::Func(from)]
    }
}

const fn expr(kind: ExprKind, span: Span) -> Expr {
    Expr { span, kind }
}

fn named(name: mosaic_base::Symbol, span: Span) -> Type {
    let parts = vec![Ident { name, span }];
    Type {
        span,
        kind: TypeKind::Named(Path { parts }, Vec::new()),
    }
}

fn matched(value: Expr, arms: Vec<Arm>) -> Expr {
    let span = value.span;
    expr(ExprKind::Match(Box::new(Match { value, arms })), span)
}

fn case_pattern(case: Ident, span: Span) -> Pattern {
    let name = Ident {
        name: case.name,
        span,
    };
    Pattern {
        span,
        kind: PatternKind::Case {
            path: None,
            name,
            args: None,
        },
    }
}

fn arm(span: Span, pattern: Pattern, value: Expr) -> Arm {
    let stmt = Stmt {
        span: value.span,
        kind: StmtKind::Expr(value),
    };
    Arm {
        span,
        pattern,
        guard: None,
        body: Block {
            span,
            stmts: vec![stmt],
        },
        arrow: true,
    }
}

/// A number as it would be written.
fn literal(value: i128, span: Span) -> Expr {
    let digits = expr(
        ExprKind::Number(Number {
            value: NumberValue::Int(value.unsigned_abs() as u64),
            unit: None,
        }),
        span,
    );
    if value < 0 {
        expr(ExprKind::Unary(UnaryOp::Neg, Box::new(digits)), span)
    } else {
        digits
    }
}
