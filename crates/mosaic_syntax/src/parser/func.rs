//! Functions, their modifiers and parameters.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::naming::Case;
use crate::ast::{Func, FuncBody, Given, Ident, Param, is_sign};
use crate::token::TokenKind as T;

/// Words before `func`, `type`, `component` and `computed`.
#[derive(Clone, Copy, Default)]
pub(super) struct Modifiers {
    pub(super) is_async: bool,
    pub(super) is_static: bool,
    pub(super) is_const: bool,
    pub(super) is_mutating: bool,
    pub(super) is_pure: bool,
    pub(super) is_intrinsic: bool,
    /// `private` is in front, or can still be.
    pub(super) hiding: Hiding,
    /// Where the first one starts.
    pub(super) start: Option<u32>,
}

/// What `private` in front of a member means.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Hiding {
    /// Nobody else sees the member anyway.
    #[default]
    Needless,
    /// Others see everything there, as in a theme.
    Public,
    /// Whoever has the type needs all of it, as of a trait.
    Impossible,
    /// It can be written, and isn't.
    Open,
    /// It is written.
    Private,
}

impl Parser<'_> {
    /// Modifiers in any order. The formatter writes them in the order of the fields of [`Func`].
    pub(super) fn modifiers(&mut self, mut found: Modifiers) -> Modifiers {
        loop {
            let next = self.nth_token(1);
            if next.newline_before || !next.kind.is_word() {
                return found;
            }
            let flag = match self.tok.kind {
                T::Async => &mut found.is_async,
                T::Static => &mut found.is_static,
                T::Const if self.at_const_func() => &mut found.is_const,
                T::Mutating => &mut found.is_mutating,
                T::Pure => &mut found.is_pure,
                T::Intrinsic => &mut found.is_intrinsic,
                T::Private => {
                    self.late_private(&mut found);
                    continue;
                }
                _ => return found,
            };
            let again = std::mem::replace(flag, true);
            found.start.get_or_insert(self.tok.span.start);
            if again {
                let message = format!("`{}` is written twice", self.word());
                self.drop_word("syntax.modifier", message, None);
            } else {
                self.bump();
            }
        }
    }

    /// At a `const` that belongs to a function, as in `const func f()`, and doesn't begin a constant.
    pub(super) fn at_const_func(&self) -> bool {
        // Other modifiers can stand between the two.
        let is_modifier = |kind| {
            matches!(
                kind,
                T::Async | T::Static | T::Const | T::Mutating | T::Pure | T::Intrinsic
            )
        };
        let func = (0..8).find(|n| !is_modifier(self.nth(*n)));
        self.at(T::Const)
            && func.is_some_and(|n| {
                // A constant can be called `def`.
                (self.nth(n) == T::Func || self.func_word_at(n))
                    && self.names_func(n + 1)
                    && (1..=n + 1).all(|n| !self.nth_token(n).newline_before)
            })
    }

    /// Reports modifiers in front of something that isn't a function, where at most `intrinsic` can stand.
    #[cold]
    pub(super) fn odd_modifiers(&mut self, intrinsic: bool) {
        let is_modifier = |kind| {
            matches!(kind, T::Async | T::Static | T::Mutating | T::Pure)
                || (kind == T::Intrinsic && !intrinsic)
        };
        let words: Vec<_> = self.tokens[..self.pos]
            .iter()
            .rev()
            .take_while(|t| is_modifier(t.kind) || t.kind == T::Intrinsic)
            .filter(|t| is_modifier(t.kind))
            .map(|t| t.span)
            .collect();
        let Some(first) = words.last().copied() else {
            return;
        };
        let edits = words
            .iter()
            .rev()
            .map(|word| {
                let after = &self.text[word.end as usize..];
                let space = after.len() - after.trim_start_matches([' ', '\t']).len();
                self.edit(word.start, word.end + space as u32, "")
            })
            .collect();
        let word = self.slice(first);
        // What all values have in common is something else than what each one has.
        let is_static = words.iter().any(|w| self.slice(*w) == "static");
        let is_shared = is_static && matches!(self.slice(self.tok.span), "computed" | "var");
        let status = if is_shared {
            FixStatus::Likely
        } else {
            FixStatus::Certain
        };
        self.report(
            Diagnostic::error(
                "syntax.modifier",
                first,
                format!("only functions can be `{word}`"),
            )
            .fix_edits(status, format!("remove `{word}`"), edits),
        );
    }

    /// `func f<T>(x: T) -> U needs { a } { … }`, at a modifier or `func`.
    pub(super) fn func(&mut self, docs: Option<String>, modifiers: Modifiers) -> Func {
        let modifiers = self.modifiers(modifiers);
        let mut start = modifiers.start.unwrap_or(self.tok.span.start);
        if modifiers.hiding == Hiding::Private {
            start = self.with_private(start);
        }
        self.expect(T::Func);
        self.func_after_word(docs, modifiers, start)
    }

    /// Where the `private` in front of `start` begins, or `start` if there is none.
    pub(super) fn with_private(&self, start: u32) -> u32 {
        let at = self.tokens.partition_point(|t| t.span.start < start);
        let before = at.checked_sub(1).map(|at| self.tokens[at]);
        before
            .filter(|t| t.kind == T::Private)
            .map_or(start, |t| t.span.start)
    }

    /// A function after `func`.
    pub(super) fn func_after_word(
        &mut self,
        docs: Option<String>,
        mut modifiers: Modifiers,
        start: u32,
    ) -> Func {
        let word = self.prev.span;
        let name = if let Some(sign) = self.sign_name() {
            sign
        } else if self.tok.kind.is_word()
            && self.same_line()
            && let Some(sign) = self.sign_by_name()
        {
            sign
        } else if self.tok.kind.is_word() && self.same_line() {
            // After `func` every word is a name: `func is(key: NamedKey)` is called `k.is(.enter)`.
            let name = self.ident();
            self.declare(name, Case::Snake, "function");
            name
        } else {
            self.expected("a name after `func`");
            self.missing_ident()
        };
        let mut generics = self.generics();
        let params = if self.at(T::LParen) && self.same_line() {
            self.params()
        } else {
            if !name.name.is_empty() {
                self.missing_params("function");
            }
            Vec::new()
        };
        let mut needs = Vec::new();
        let mut needs_span = None;
        if self.at(T::Needs) {
            let start = self.tok.span.start;
            needs = self.needs();
            needs_span = Some(self.span_from(start));
        }
        // Not `func a() async func b()` in a trait.
        if self.at(T::Async)
            && matches!(
                self.nth(1),
                T::Arrow | T::LBrace | T::Eq | T::Ident | T::Needs | T::Where
            )
        {
            self.async_after(word);
            modifiers.is_async = true;
        }
        if self.at(T::Ident) {
            self.throws();
        }
        if self.at(T::Colon) && self.same_line() && !self.at_python_body() {
            self.colon_result();
        }
        let arrow = self.tok.span;
        let is_bare = matches!(self.tok.kind, T::Ident | T::LParen) && self.at_bare_result();
        if is_bare {
            self.bare_result();
        }
        let ret = if is_bare || self.eat(T::Arrow) {
            let ty = self.beside(|p| p.ty_after("`->`"));
            if let Some(needs) = needs_span
                && !is_bare
            {
                self.needs_before_result(needs, arrow);
            }
            Some(ty)
        } else {
            None
        };
        let given = ret.as_ref().and_then(|_| self.given());
        if self.at(T::Needs) {
            let start = self.tok.span.start;
            let more = self.needs();
            let span = self.span_from(start);
            if let Some(first) = needs_span {
                self.second_needs(first, span);
            }
            needs.extend(more);
            needs_span = needs_span.or(Some(span));
        }
        if self.at(T::Where) && self.same_line() {
            self.bounds_after(&mut generics);
        }
        let mut body = match self.tok.kind {
            T::Eq => {
                self.bump();
                if self.at(T::LBrace) && self.same_line() {
                    self.equals_before_block();
                    Some(FuncBody::Block(self.beside(Self::block)))
                } else {
                    Some(FuncBody::Expr(self.beside(|p| p.expr_after("`=`"))))
                }
            }
            T::LBrace => Some(FuncBody::Block(self.beside(Self::block))),
            T::Colon if self.at_python_body() => Some(FuncBody::Block(self.beside(Self::block))),
            T::FatArrow => {
                self.arrow_function();
                if self.at(T::LBrace) {
                    Some(FuncBody::Block(self.beside(Self::block)))
                } else {
                    Some(FuncBody::Expr(self.beside(|p| p.expr_after("`=`"))))
                }
            }
            _ => None,
        };
        if body.is_none() && !modifiers.is_intrinsic && self.lacks_body() {
            body = Some(FuncBody::Block(self.block()));
        }
        let func = Func {
            docs,
            is_private: modifiers.hiding == Hiding::Private,
            span: self.span_from(start),
            is_async: modifiers.is_async,
            is_static: modifiers.is_static,
            is_const: modifiers.is_const,
            is_mutating: modifiers.is_mutating,
            is_pure: modifiers.is_pure,
            is_intrinsic: modifiers.is_intrinsic,
            name,
            generics,
            params,
            ret,
            given,
            needs,
            needs_span,
            body,
        };
        if is_sign(func.name.name.as_str()) {
            self.sign_func(&func);
        }
        func
    }

    /// `needs { http, clock }`
    pub(super) fn needs(&mut self) -> Vec<Ident> {
        self.bump();
        if !self.at(T::LBrace) {
            return self.needs_without_braces();
        }
        self.list("the name of a service", |p| {
            p.tok.kind.is_name().then(|| p.ident())
        })
    }

    /// Reports a function without a body where one is required.
    pub(super) fn need_body(&mut self, func: &Func) {
        if func.body.is_some() || func.is_intrinsic || func.name.name.is_empty() {
            return;
        }
        let name = func.name.name;
        self.structural(|p| {
            Diagnostic::error(
                "syntax.missing_body",
                p.here(),
                format!("`{name}` needs a body: `= expression` or `{{ … }}`"),
            )
        });
    }

    /// `(a: T, b: U = e)`, at `(`.
    pub(super) fn params(&mut self) -> Vec<Param> {
        self.list("a parameter", |p| {
            let param = p.param()?;
            if param.ty.is_none() && !p.quiet() {
                p.untyped_param(param.name);
            }
            Some(param)
        })
    }

    /// `name: T = e`, `out name: T`, `keep name: T`. The type is missing when it was not written.
    pub(super) fn param(&mut self) -> Option<Param> {
        let is_out = self.at(T::Out) && self.nth(1).is_name();
        let is_kept = self.at(T::Keep) && self.nth(1).is_name();
        if is_out || is_kept {
            self.bump();
        }
        if self.receiver() {
            return None;
        }
        let is_mutating = self.param_changes();
        self.odd_param_start();
        if self.at_type_then_name() {
            return Some(Param {
                is_kept,
                is_mutating,
                ..self.misordered_param(is_out)
            });
        }
        let name = if self.tok.kind.is_name() {
            let name = self.ident();
            self.declare(name, Case::Snake, "parameter");
            name
        } else if self.tok.kind.is_keyword()
            && matches!(self.nth(1), T::Colon | T::Comma | T::RParen)
        {
            self.reserved_name()
        } else {
            return None;
        };
        Some(Param {
            is_kept,
            is_mutating,
            ..self.param_rest(is_out, name)
        })
    }

    /// Consumes `mutating` in front of a parameter, or what other languages write for it.
    pub(super) fn param_changes(&mut self) -> bool {
        if !self.nth(1).is_name() {
            return false;
        }
        if self.at(T::Mutating) {
            self.bump();
            return true;
        }
        self.word_in(&["inout", "ref"]) && self.inout_param()
    }

    /// What follows the name of a parameter or property.
    pub(super) fn param_rest(&mut self, is_out: bool, name: Ident) -> Param {
        let optional = self.question_before_colon();
        let mut ty = if self.at_three_dots() {
            Some(self.any_number(None))
        } else {
            self.eat(T::Colon)
                .then(|| self.beside(|p| p.ty_after("`:`")))
        };
        if self.at_three_dots() {
            ty = Some(self.any_number(ty));
        }
        if optional && let Some(inner) = ty.take() {
            ty = Some(crate::ast::Type {
                span: inner.span,
                kind: crate::ast::TypeKind::Optional(Box::new(inner)),
            });
        }
        let given = is_out.then(|| self.given()).flatten();
        let default = self
            .eat(T::Eq)
            .then(|| self.beside(|p| p.expr_after("`=`")));
        Param {
            is_out,
            is_kept: false,
            is_mutating: false,
            name,
            ty,
            default,
            given,
        }
    }

    /// `count: size free: "pack_free"`, behind the type of something that a foreign function gives.
    fn given(&mut self) -> Option<Box<Given>> {
        let start = self.tok.span.start;
        let mut given = Given {
            count: None,
            free: None,
            span: self.tok.span,
        };
        let mut is_there = false;
        while self.is_foreign && self.same_line() && self.nth(1) == T::Colon {
            let word = self.tok.span;
            let is_again = match self.slice(word) {
                "count" => {
                    self.bump();
                    self.bump();
                    let count = self.beside(|p| p.expr_after("`count:`"));
                    given.count.replace(count).is_some()
                }
                "free" => {
                    self.bump();
                    self.bump();
                    let free = self.str_lit("the name of a function in C, in quotes");
                    given.free.replace(free).is_some()
                }
                _ => break,
            };
            is_there = true;
            if is_again {
                self.report(Diagnostic::error(
                    "syntax.duplicate",
                    word,
                    format!("`{}` is given twice", self.slice(word)),
                ));
            }
        }
        given.span = self.span_from(start);
        is_there.then(|| Box::new(given))
    }
}
