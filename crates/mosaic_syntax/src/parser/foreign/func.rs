//! Functions and parameters from other languages.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};

use super::super::Parser;
use super::super::naming::to_snake;
use crate::ast::{Field, Func, Generic, Ident, Param, Path, Type, TypeKind};
use crate::token::TokenKind as T;

/// Words that start a function elsewhere.
pub(super) const FUNC_WORDS: &[&str] = &["fn", "def", "function", "fun", "proc"];

/// Types written without a capital letter, and what other languages call them.
const TYPE_WORDS: &[&str] = &[
    "int", "int8", "int16", "int32", "int64", "uint8", "uint16", "uint32", "uint64", "float",
    "float2", "float3", "float4", "float32", "float64", "string", "bool", "char", "px", "void",
    "deg", "fr", "double", "boolean", "number",
];

/// True for words that name a type rather than a value.
pub(super) fn is_type_name(word: &str) -> bool {
    TYPE_WORDS.contains(&word) || word.starts_with(char::is_uppercase)
}

impl Parser<'_> {
    /// How `param` is written, for fixes that move it.
    pub(in super::super) fn param_text(&self, param: &Param) -> String {
        let mut text = self.slice(param.name.span).to_owned();
        if let Some(ty) = &param.ty {
            let written = self.slice(ty.span);
            text.push_str(": ");
            text.push_str(written);
            if matches!(ty.kind, TypeKind::Optional(_)) && !written.ends_with('?') {
                text.push('?');
            }
        }
        if let Some(default) = &param.default {
            text.push_str(" = ");
            text.push_str(self.slice(default.span));
        }
        text
    }

    /// Drops the diagnostics after the first `known` when all are about how parameters are written, which a fix that
    /// uses [`Self::param_text`] corrects as well. False when there are others.
    pub(in super::super) fn only_params_changed(&mut self, known: usize) -> bool {
        let only = self.diagnostics[known..]
            .iter()
            .all(|d| matches!(d.code, "syntax.parameter" | "syntax.type"));
        if only {
            self.keep_diagnostics(known);
        }
        only
    }

    /// `func f {`
    #[cold]
    pub(in super::super) fn missing_params(&mut self, what: &str) {
        if !matches!(self.tok.kind, T::LBrace | T::Arrow | T::Eq | T::Colon) {
            self.expected("`(` and the parameters");
            return;
        }
        let at = self.missing();
        self.structural(|_| {
            Diagnostic::error(
                "syntax.expected",
                at,
                format!("a {what} has parentheses, even without parameters"),
            )
            .fix(FixStatus::Certain, "add `()`", at, "()")
        });
    }

    /// `func f() async`, from Swift, where `func` is at `word`.
    #[cold]
    pub(in super::super) fn async_after(&mut self, word: Span) {
        let span = self.tok.span;
        let edits = vec![
            self.edit(word.start, word.start, "async "),
            self.edit(self.prev.span.end, span.end, ""),
        ];
        self.bump();
        self.report(
            Diagnostic::error("syntax.modifier", span, "`async` stands in front of `func`")
                .fix_edits(FixStatus::Certain, "move it", edits),
        );
    }

    /// `S.Item: Hashable`, `S.Item == int` or `S.Item = int` behind a `where`: `S`, and what stands in the `< >` of its trait.
    fn bound_of_part(&mut self) -> Option<(Ident, String)> {
        let is_part = self.tok.kind.is_name() && self.nth(1) == T::Dot && self.nth(2).is_name();
        let sign = self.nth(3);
        if !is_part || !matches!(sign, T::Colon | T::EqEq | T::Eq) {
            return None;
        }
        let of = self.ident();
        self.bump();
        let item = self.ident();
        self.bump();
        let first = self.tok.span.start;
        self.beside(|p| p.ty_after("the name"));
        while sign == T::Colon && self.eat(T::Plus) {
            self.beside(|p| p.ty_after("`+`"));
        }
        let text = self.text.get(first as usize..self.prev.span.end as usize)?;
        let sign = match sign {
            T::Colon => ":",
            _ => " =",
        };
        Some((of, format!("{}{sign} {text}", item.name)))
    }

    /// `where T: A`, from Swift and Rust, after the head of a function.
    #[cold]
    pub(in super::super) fn bounds_after(&mut self, generics: &mut [Generic]) {
        let (word, before) = (self.tok.span, self.prev.span.end);
        self.bump();
        let mut edits = Vec::new();
        let mut moved: Vec<(Symbol, u32, String)> = Vec::new();
        let mut all = true;
        // `S.Item: Hashable` and `S.Item == int` go into the `< >` of the trait of `S`.
        let mut inside: Vec<(Ident, String)> = Vec::new();
        loop {
            if let Some(found) = self.bound_of_part() {
                inside.push(found);
                if !self.eat(T::Comma) {
                    break;
                }
                continue;
            }
            if !(self.tok.kind.is_name() && self.nth(1) == T::Colon) {
                break;
            }
            let name = self.ident();
            self.bump();
            let first = self.tok.span.start;
            let mut bounds = vec![self.beside(|p| p.ty_after("`:`"))];
            while self.eat(T::Plus) {
                bounds.push(self.beside(|p| p.ty_after("`+`")));
            }
            // Nobody writes more, and each of them is looked up.
            let mut generics = generics.iter_mut().take(64);
            // Without a type after the `:`, the last token is before it.
            let text = self.text.get(first as usize..self.prev.span.end as usize);
            match generics.find(|g| g.name.name == name.name).zip(text) {
                Some((generic, text)) if generic.bounds.is_empty() => {
                    let at = generic.name.span.end;
                    moved.push((name.name, at, text.to_owned()));
                    generic.bounds = bounds;
                }
                _ => all = false,
            }
            if !self.eat(T::Comma) {
                break;
            }
        }
        for (name, asked) in inside {
            let bound = moved.iter_mut().find(|(of, ..)| *of == name.name);
            match bound {
                // `Source` becomes `Source<Item: Hashable>`, and `Source<int>` gets it as well.
                Some((_, _, text)) if !text.contains('+') => match text.strip_suffix('>') {
                    Some(before) => *text = format!("{before}, {asked}>"),
                    None => *text = format!("{text}<{asked}>"),
                },
                Some(_) => all = false,
                None => {
                    let mut generics = generics.iter().take(64);
                    let generic = generics.find(|g| g.name.name == name.name);
                    match generic.map(|g| &g.bounds[..]) {
                        Some([only]) if !self.slice(only.span).ends_with('>') => {
                            let at = only.span.end;
                            edits.push(self.edit(at, at, format!("<{asked}>")));
                            // Another one would need the same place.
                            all &= edits.iter().filter(|e| e.span.start == at).count() == 1;
                        }
                        _ => all = false,
                    }
                }
            }
        }
        for (_, at, text) in moved {
            edits.push(self.edit(at, at, format!(": {text}")));
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.type",
            word,
            "what a type parameter must be able to do stands with it: `func f<T: Show>(a: T)`",
        );
        if all && !edits.is_empty() {
            edits.push(self.edit(before, self.prev.span.end, ""));
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "move it", edits);
        }
        self.report(diagnostic);
    }

    /// `needs { a } -> T`, after the type. The `arrow` can also be a `:`.
    #[cold]
    pub(in super::super) fn needs_before_result(&mut self, needs: Span, arrow: Span) {
        let end = self.prev.span.end;
        let text = format!(" {}", self.slice(needs));
        let edits = vec![
            self.edit(needs.start, arrow.start, ""),
            self.edit(end, end, text),
        ];
        self.report(
            Diagnostic::error(
                "syntax.expected",
                needs,
                "`needs` follows the type of the result",
            )
            .fix_edits(FixStatus::Certain, "change the order", edits),
        );
    }

    /// `needs { a } needs { b }`
    #[cold]
    pub(in super::super) fn second_needs(&mut self, first: Span, span: Span) {
        self.report(
            Diagnostic::error(
                "syntax.expected",
                span,
                "a function has one list after `needs`",
            )
            .label(first, "it is here, and takes the others, too"),
        );
    }

    /// `throws`, from Swift and Java.
    pub(in super::super) fn throws(&mut self) {
        if !self.word_in(&["throws", "rethrows", "raises"]) {
            return;
        }
        let span = self.tok.span;
        self.bump();
        if self.tok.kind.is_name() && !self.at(T::Needs) {
            self.path();
        }
        self.report(
            Diagnostic::error(
                "syntax.try",
                span,
                "a function that can fail returns a `Result<T, E>`",
            )
            .note("Inside, `return .ok(value)` or `return .error(reason)`."),
        );
    }

    /// `func f(): T`, at `:`.
    #[cold]
    pub(in super::super) fn colon_result(&mut self) {
        let span = self.tok.span;
        let edit = self.edit(self.prev.span.end, span.end, " ->");
        self.report(
            Diagnostic::error("syntax.operator", span, "the result type follows `->`").fix_edits(
                FixStatus::Certain,
                "write `->`",
                vec![edit],
            ),
        );
        self.tok.kind = T::Arrow;
    }

    /// Whether a type is here and the body behind it: `func f() int {`, from Go.
    pub(in super::super) fn at_bare_result(&self) -> bool {
        self.same_line()
            && self.scan_type(self.pos, 0).is_some_and(|end| {
                let body = self.tokens[end];
                matches!(body.kind, T::LBrace | T::Eq | T::Needs) && !body.newline_before
            })
    }

    /// Reports the arrow that is missing in front of the type.
    #[cold]
    pub(in super::super) fn bare_result(&mut self) {
        let span = self.tok.span;
        // `noexcept` and the like aren't types.
        let status = match self.at(T::LParen) || is_type_name(self.word()) {
            true => FixStatus::Certain,
            false => FixStatus::Likely,
        };
        self.report(
            Diagnostic::error("syntax.operator", span, "the result type follows `->`").fix(
                status,
                "add `->`",
                span.at_start(),
                "-> ",
            ),
        );
    }

    /// `<T extends A>`, from TypeScript and Java, at the word, which becomes a `:`.
    #[cold]
    pub(in super::super) fn bounds_word(&mut self) {
        let span = self.tok.span;
        let edit = self.edit(self.prev.span.end, span.end, ":");
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                "what a type parameter must be able to do follows `:`",
            )
            .fix_edits(FixStatus::Certain, "write `:`", vec![edit]),
        );
        self.tok.kind = T::Colon;
    }

    /// `T: A & B`, from TypeScript and Java, at the `&`.
    #[cold]
    pub(in super::super) fn and_between_bounds(&mut self) -> bool {
        let span = self.tok.span;
        self.bump();
        let message = "several traits are joined with `+`";
        self.report(Diagnostic::error("syntax.operator", span, message).fix(
            FixStatus::Certain,
            "write `+`",
            span,
            "+",
        ));
        true
    }

    /// `func f() = {`, after `=`.
    #[cold]
    pub(in super::super) fn equals_before_block(&mut self) {
        let span = self.prev.span;
        let edit = self.edit(span.start, self.tok.span.start, "");
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                "a body in braces has no `=` before it",
            )
            .fix_edits(FixStatus::Certain, "remove `=`", vec![edit]),
        );
    }

    /// `func f() => e`, at `=>`.
    #[cold]
    pub(in super::super) fn arrow_function(&mut self) {
        let span = self.tok.span;
        self.bump();
        let block = self.at(T::LBrace);
        let edit = if block {
            self.edit(span.start, self.tok.span.start, "")
        } else {
            self.edit(span.start, span.end, "=")
        };
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                "a function is written `func f() = value` or `func f() { … }`; `=>` is for functions without a name",
            )
            .fix_edits(
                FixStatus::Certain,
                if block { "remove `=>`" } else { "write `=`" },
                vec![edit],
            ),
        );
    }

    /// `needs a, b {`, after `needs`.
    #[cold]
    pub(in super::super) fn needs_without_braces(&mut self) -> Vec<Ident> {
        if !(self.tok.kind.is_name() && self.same_line()) {
            self.expected("`{` and the names of services");
            return Vec::new();
        }
        let start = self.tok.span;
        let mut names = Vec::new();
        while self.tok.kind.is_name() {
            names.push(self.ident());
            if !self.eat(T::Comma) {
                break;
            }
        }
        let end = self.prev.span.end;
        let edits = vec![
            self.edit(start.start, start.start, "{ "),
            self.edit(end, end, " }"),
        ];
        let span = self.span_from(start.start);
        self.report(
            Diagnostic::error(
                "syntax.expected",
                span,
                "the services a function needs go in braces",
            )
            .fix_edits(FixStatus::Certain, "add braces", edits),
        );
        names
    }

    /// `static func` or `mutating func` outside a type.
    pub(in super::super) fn no_receiver(&mut self, func: &Func) {
        let word = match (func.is_static, func.is_mutating) {
            (true, _) => "static",
            (_, true) => "mutating",
            _ => return,
        };
        let name = func.name.span;
        let before = self.tokens.partition_point(|t| t.span.start < name.start);
        let modifier = self.tokens[..before]
            .iter()
            .rev()
            .take_while(|t| t.span.start >= func.span.start)
            .filter(|t| self.slice(t.span) == word)
            .last()
            .map_or(name, |t| t.span);
        let mut diagnostic = Diagnostic::error(
            "syntax.modifier",
            modifier,
            format!("only functions inside a type can be `{word}`"),
        );
        if modifier != name {
            let rest = &self.text[modifier.end as usize..];
            let end = (self.text.len() - rest.trim_start().len()) as u32;
            let edit = self.edit(modifier.start, end, "");
            diagnostic =
                diagnostic.fix_edits(FixStatus::Certain, format!("remove `{word}`"), vec![edit]);
        }
        self.report(diagnostic);
    }

    /// `mut x`, `_ x` and the like at the start of a parameter.
    pub(in super::super) fn odd_param_start(&mut self) {
        while (matches!(self.tok.kind, T::Var | T::Let | T::Const | T::Underscore)
            || self.word_in(&["mut", "val", "final"]))
            && self.nth(1).is_name()
        {
            let word = self.word();
            let message = format!("a parameter is written `name: T`, without `{word}`");
            let note = (word != "_")
                .then_some("A parameter keeps its value; copy it with `var` to change the copy.");
            self.drop_word("syntax.parameter", message, note);
        }
    }

    /// `self`, `&mut self` or `mutating self` as a parameter. True when it was consumed.
    pub(in super::super) fn receiver(&mut self) -> bool {
        let changes = self.at(T::Mutating) || self.word_in(&["inout", "ref"]);
        let skip = usize::from(changes);
        let is_reference = self.nth(skip) == T::Amp;
        let skip = skip + usize::from(is_reference);
        let is_mut = self.nth(skip) == T::Ident && self.nth_word(skip) == "mut";
        let skip = skip + usize::from(is_mut);
        let is_receiver = self.nth(skip) == T::SelfWord
            || self.nth(skip) == T::Ident && self.nth_word(skip) == "this";
        if !is_receiver || self.nth(skip + 1) == T::Colon {
            return false;
        }
        self.receiver_param(skip, changes || is_reference && is_mut);
        true
    }

    /// `inout x: T` and `ref x: T`, at the word.
    #[cold]
    pub(in super::super) fn inout_param(&mut self) -> bool {
        let span = self.tok.span;
        let name = self.slice(self.nth_token(1).span);
        let message =
            format!("a parameter that changes what the caller has is written `mutating {name}`");
        let diagnostic = Diagnostic::error("syntax.parameter", span, message)
            .note("The call says it too: `sort(&names)`.")
            .fix(FixStatus::Certain, "write `mutating`", span, "mutating");
        self.report(diagnostic);
        self.bump();
        true
    }

    pub(in super::super) fn at_three_dots(&self) -> bool {
        self.at(T::DotDot) && self.same_line() && self.word() == "..."
    }

    /// `numbers: int...`, from Swift, at the dots after `ty`, and `numbers ...int`, from Go, at those before the type.
    #[cold]
    pub(in super::super) fn any_number(&mut self, ty: Option<Type>) -> Type {
        let dots = self.tok.span;
        let before = self.prev.span.end;
        self.drop_lexed(dots.start, dots.end, Some("syntax.operator"));
        self.bump();
        let (from, colon, ty) = match ty {
            Some(ty) => (ty.span.start, "", ty),
            None => (before, ": ", self.beside(|p| p.ty_after("`...`"))),
        };
        let text = format!("List<{}>", self.slice(ty.span));
        let end = self.prev.span.end;
        self.report(crate::lexer::any_number(dots).fix_edits(
            FixStatus::Likely,
            format!("write `{text}`"),
            vec![self.edit(from, end, format!("{colon}{text}"))],
        ));
        let start = ty.span.start.min(dots.start);
        self.generic_type("List", vec![ty], start)
    }

    #[cold]
    fn receiver_param(&mut self, skip: usize, changes: bool) {
        let start = self.tok.span;
        let before = self.tokens[..self.pos].iter().rev();
        let func = before
            .take_while(|t| t.kind.is_word() || t.kind == T::LParen)
            .find(|t| t.kind == T::Func || FUNC_WORDS.contains(&self.slice(t.span)));
        let func = func.map(|t| t.span.start);
        for _ in 0..=skip {
            self.bump();
        }
        let span = start.to(self.prev.span);
        let end = if self.at(T::Comma) {
            self.nth_token(1).span.start
        } else {
            span.end
        };
        let mut edits = vec![self.edit(start.start, end, "")];
        let mut title = "remove it";
        let is_mutating = func.is_some_and(|at| {
            let before = self.text[..at as usize].trim_end();
            before.ends_with("mutating")
        });
        if let Some(func) = func
            && changes
            && !is_mutating
        {
            edits.insert(0, self.edit(func, func, "mutating "));
            title = "write `mutating func`";
        }
        self.report(
            Diagnostic::error(
                "syntax.parameter",
                span,
                "functions in a type have `self` without declaring it",
            )
            .fix_edits(FixStatus::Certain, title, edits)
            .note("A function that changes it is a `mutating func`."),
        );
    }

    /// `name?: T`, from TypeScript, at the `?`. True when the type becomes optional.
    pub(in super::super) fn question_before_colon(&mut self) -> bool {
        if !(self.at(T::Question) && self.nth(1) == T::Colon) {
            return false;
        }
        let span = self.tok.span;
        let mut edits = vec![self.edit(span.start, span.end, "")];
        if let Some(end) = self.scan_type(self.pos + 2, 0) {
            let at = match self.tokens[end] {
                // `xs?: List<int>= []`
                after if after.kind == T::Ge => after.span.start + 1,
                _ => self.tokens[end - 1].span.end,
            };
            edits.push(self.edit(at, at, "?"));
        }
        self.report(
            Diagnostic::error(
                "syntax.type",
                span,
                "the `?` of an optional goes after its type: `name: T?`",
            )
            .fix_edits(FixStatus::Certain, "move the `?`", edits),
        );
        self.bump();
        true
    }

    /// At `int x`, `List<int> xs` or `x int` where `x: int` belongs.
    pub(in super::super) fn at_type_then_name(&self) -> bool {
        self.tok.kind.is_name()
            && (self.same_line_name(1) && self.nth(2) != T::LParen
                || (matches!(self.nth(1), T::Lt | T::Question)
                    && self.scan_type(self.pos, 0).is_some_and(|end| {
                        let name = self.tokens[end];
                        name.kind.is_name() && !name.newline_before
                    })))
    }

    /// `int x` from C, `x int` from Go, or `label x: T` from Swift, at two names in a row.
    #[cold]
    pub(in super::super) fn misordered_param(&mut self, is_out: bool) -> Param {
        let (first, second) = (self.tok.span, self.nth_token(1).span);
        let (a, b) = (self.slice(first), self.slice(second));
        if self.nth(2) == T::Colon {
            // Those who call it may use the first one.
            self.drop_meaning(
                "syntax.parameter",
                format!("a parameter has one name, so `{a}` can't be here"),
                None,
            );
            let name = self.ident();
            return self.param_rest(is_out, name);
        }
        // Go has fields such as `Name string`.
        let from_go = TYPE_WORDS.contains(&b) && !TYPE_WORDS.contains(&a);
        let type_first = !from_go && (is_type_name(a) || !is_type_name(b));
        let (name, ty) = if type_first {
            let ty = self.beside(Self::ty);
            (self.ident(), ty)
        } else {
            let name = self.ident();
            let ty = self.ident();
            let kind = TypeKind::Named(Path { parts: vec![ty] }, Vec::new());
            (
                name,
                Type {
                    span: ty.span,
                    kind,
                },
            )
        };
        let text = format!("{}: {}", self.slice(name.span), self.slice(ty.span));
        let both = self.span_from(first.start);
        self.report(
            Diagnostic::error(
                "syntax.parameter",
                both,
                format!("the type follows the name: `{text}`"),
            )
            .fix(
                FixStatus::Certain,
                format!("write `{text}`"),
                both,
                text.clone(),
            ),
        );
        let default = self
            .eat(T::Eq)
            .then(|| self.beside(|p| p.expr_after("`=`")));
        Param {
            is_out,
            is_kept: false,
            is_mutating: false,
            name,
            ty: Some(ty),
            default,
            given: None,
        }
    }

    /// `int x` as a struct field.
    #[cold]
    pub(in super::super) fn misordered_field(&mut self, is_private: bool) -> Field {
        let param = if self.nth(1).is_name() && self.nth(2) == T::Colon {
            // `var`-like words are gone, so the first one is a word such as `field` or `property`.
            let message = format!("a field is written `name: T`, without `{}`", self.word());
            self.drop_word("syntax.keyword", message, None);
            let name = self.ident();
            self.param_rest(false, name)
        } else {
            self.misordered_param(false)
        };
        Field {
            docs: None,
            is_private,
            name: param.name,
            ty: param.ty.unwrap_or_else(|| self.missing_type()),
            default: param.default,
        }
    }

    /// `(x)` where `(x: T)` is needed; the name has been read.
    #[cold]
    pub(in super::super) fn untyped_param(&mut self, name: Ident) {
        let text = self.slice(name.span);
        let diagnostic = if is_type_name(text) {
            let better = if TYPE_WORDS.contains(&text) {
                "value".to_owned()
            } else {
                to_snake(text)
            };
            // Its case was checked as if it were a name.
            self.naming.forget(name);
            Diagnostic::error(
                "syntax.parameter",
                name.span,
                format!("this parameter needs a name: `{better}: {text}`"),
            )
            .fix(
                FixStatus::Likely,
                format!("call it `{better}`"),
                name.span.at_start(),
                format!("{better}: "),
            )
        } else {
            Diagnostic::error(
                "syntax.missing_type",
                name.span,
                format!("the parameter `{text}` needs its type: `{text}: T`"),
            )
        };
        self.report(diagnostic);
    }
}
