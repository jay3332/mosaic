//! What other languages write after a value or in a type: `x as T`, `x instanceof T`, `8 px`, `inout T`, `List[T]`.

use mosaic_base::{Diagnostic, FixStatus};

use super::super::Parser;
use super::func::is_type_name;
use super::loops::POSTFIX;
use crate::ast::{Expr, ExprKind, Number, Type, TypeKind, UnaryOp};
use crate::lexer::unit;
use crate::token::TokenKind as T;

/// Types that make their value from a number.
const NUMBER_TYPES: &[&str] = &[
    "int", "int8", "int16", "int32", "int64", "uint8", "uint16", "uint32", "uint64", "float",
    "float32", "px",
];

/// Words before a type that say how the value is passed or that its exact type is hidden.
const TYPE_WORDS: &[&str] = &[
    "inout",
    "ref",
    "mut",
    "borrowing",
    "consuming",
    "some",
    "any",
    "dyn",
];

impl Parser<'_> {
    /// Reads a word after `left` that can't follow a value. False, with nothing consumed, when it isn't one of those.
    #[cold]
    pub(in super::super) fn foreign_suffix(&mut self, left: &mut Expr) -> bool {
        if matches!(left.kind, ExprKind::Error) {
            return false;
        }
        let word = self.word();
        if self.at(T::As) || word == "satisfies" {
            return self.cast(left);
        }
        if self.at(T::If) {
            return self.at_python_choice() && self.python_choice(left);
        }
        if word == "instanceof" {
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    self.tok.span,
                    "there are no classes, so `instanceof` has nothing to ask for",
                )
                .note("Which case of an enum a value is says `value is .a`."),
            );
            self.bump();
            if self.starts_type() && self.same_line() {
                self.beside(Self::ty);
            }
            return true;
        }
        if matches!(left.kind, ExprKind::Name(name) if name.as_str() == "typeof") {
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    left.span,
                    "there is no `typeof`; the type of every value is known before the program runs",
                )
                .note("Which case of an enum a value is says `value is .a`."),
            );
            *left = self.beside(Self::unary);
            return true;
        }
        self.unit_apart(left)
    }

    /// At `if`: true when an `else` follows on this line, and no `{` before it.
    fn at_python_choice(&self) -> bool {
        let mut depth = 0u32;
        for token in self.tokens[self.pos + 1..].iter().take(256) {
            match token.kind {
                _ if token.newline_before && depth == 0 => return false,
                T::Else if depth == 0 => return true,
                T::LBrace if depth == 0 => return false,
                T::LParen | T::LBracket | T::LBrace | T::StrStart => depth += 1,
                T::RParen | T::RBracket | T::RBrace | T::StrEnd if depth > 0 => depth -= 1,
                T::RParen | T::RBracket | T::RBrace | T::StrEnd | T::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// `a if c else b`, at `if`.
    fn python_choice(&mut self, left: &mut Expr) -> bool {
        let word = self.tok.span;
        let known = self.diagnostics.len();
        self.bump();
        let cond = self.beside(Self::expr);
        if !self.eat(T::Else) {
            self.expected("`else`");
            return true;
        }
        let no = self.beside(|p| p.expr_after("`else`"));
        let yes = std::mem::replace(left, self.missing_expr());
        let span = yes.span.to(no.span);
        let texts = [cond.span, yes.span, no.span].map(|span| self.slice(span));
        let text = format!("if {} {{ {} }} else {{ {} }}", texts[0], texts[1], texts[2]);
        // With a mistake inside, its own fix comes first.
        if self.diagnostics.len() == known {
            self.report(
                Diagnostic::error(
                    "syntax.ternary",
                    word,
                    "a choice between two values is written `if c { a } else { b }`",
                )
                .fix(FixStatus::Certain, "write `if`", span, text),
            );
        }
        *left = if self.wrap() {
            super::choice(span, cond, yes, no)
        } else {
            yes
        };
        true
    }

    /// `x as T`, `x as? T` and `x satisfies T`
    fn cast(&mut self, left: &mut Expr) -> bool {
        let word = self.tok.span;
        let sign = matches!(self.nth(1), T::Question | T::Not);
        let ty = self.nth_token(1 + usize::from(sign));
        if ty.newline_before || !(ty.kind.is_name() || matches!(ty.kind, T::LParen | T::LBracket)) {
            return false;
        }
        for _ in 0..1 + usize::from(sign) {
            self.bump();
        }
        self.beside(Self::ty);
        let end = self.prev.span.end;
        let name = self.slice(ty.span);
        let span = word.to(self.prev.span);
        let is_number = ty.span.end == end && NUMBER_TYPES.contains(&name);
        self.report(if is_number {
            let edits = vec![
                self.edit(left.span.start, left.span.start, format!("{name}(")),
                self.edit(left.span.end, end, ")"),
            ];
            Diagnostic::error(
                "syntax.operator",
                span,
                format!("a number is converted by calling the type: `{name}(…)`"),
            )
            .fix_edits(FixStatus::Likely, format!("write `{name}(…)`"), edits)
        } else {
            let edit = self.edit(left.span.end, end, "");
            Diagnostic::error(
                "syntax.operator",
                span,
                format!("`{}` can't give a value another type", self.slice(word)),
            )
            .fix_edits(FixStatus::Likely, "remove it", vec![edit])
        });
        true
    }

    /// `${x:.2f}`, from Python and C#, at the `:`.
    #[cold]
    pub(in super::super) fn format_of_value(&mut self, value: &Expr) {
        let colon = self.tok.span;
        self.bump();
        while !matches!(self.tok.kind, T::StrClose | T::Eof) {
            self.skip_one();
        }
        let span = colon.to(self.prev.span);
        let format = self.slice(span);
        self.drop_lexed(span.start, span.end, None);
        let mut diagnostic = Diagnostic::error(
            "syntax.interpolation",
            span,
            "a value has no format after `:`",
        )
        .note("Functions make the text, as in `${x.fixed(2)}`.");
        let digits = format.rsplit_once('.').map_or("", |(_, digits)| digits);
        let digits = digits.strip_suffix('f').unwrap_or(digits);
        if matches!(digits.as_bytes(), [b'0'..=b'9']) {
            let text = format!("{}.fixed({digits})", self.operand(value, POSTFIX));
            let title = format!("write `{text}`");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, value.span.to(span), text);
        }
        self.report(diagnostic);
    }

    /// `1,000`, at the comma, where no list can go on.
    #[cold]
    pub(in super::super) fn thousands(&mut self) -> bool {
        let first = self.prev;
        let digits = self.slice(first.span);
        if digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let mut edits = Vec::new();
        while self.at(T::Comma) && self.touching() && self.second_touches(T::Number) {
            let group = self.slice(self.nth_token(1).span).as_bytes();
            let count = group.iter().take_while(|b| b.is_ascii_digit()).count();
            if count != 3 || group.get(3) == Some(&b'_') {
                break;
            }
            edits.push(self.edit(self.tok.span.start, self.tok.span.end, "_"));
            self.bump();
            self.bump();
        }
        if edits.is_empty() {
            return false;
        }
        let span = first.span.to(self.prev.span);
        let text = self.slice(span).replace(',', "_");
        self.report(
            Diagnostic::error(
                "syntax.number",
                span,
                "a number has no commas; `_` can stand between its digits",
            )
            .fix_edits(FixStatus::Certain, format!("write `{text}`"), edits),
        );
        true
    }

    /// `8 px`
    fn unit_apart(&mut self, left: &mut Expr) -> bool {
        if let ExprKind::Unary(UnaryOp::Neg, number) = &mut left.kind {
            let found = self.unit_apart(number);
            left.span.end = left.span.end.max(number.span.end);
            return found;
        }
        let word = self.tok.span;
        let ExprKind::Number(Number {
            unit: none @ None, ..
        }) = &mut left.kind
        else {
            return false;
        };
        let text = &self.text[word.start as usize..word.end as usize];
        // The others are names that someone may use.
        let is_unit = matches!(text, "px" | "fr" | "deg" | "ms" | "kb" | "mb" | "gb");
        // `a = 1  ms = 2ms` are two tokens of a theme.
        let is_name = matches!(self.nth(1), T::Eq | T::Colon);
        if self.prev.span != left.span || !is_unit || is_name {
            return false;
        }
        *none = unit(text);
        let digits = &self.text[left.span.start as usize..left.span.end as usize];
        // `0x10px` is no number.
        let is_decimal = !digits.starts_with("0x") && !digits.starts_with("0b");
        let between = mosaic_base::Span::new(self.file, left.span.end, word.start);
        left.span = left.span.to(word);
        self.report(if is_decimal {
            Diagnostic::error(
                "syntax.unit",
                left.span,
                "a unit stands right after its number",
            )
            .fix(FixStatus::Certain, "remove the space", between, "")
        } else {
            Diagnostic::error("syntax.unit", left.span, "only decimal numbers have a unit")
        });
        self.bump();
        true
    }

    /// `a: impl A`, from Rust and Swift, at the word in front of the trait: a type parameter of the function.
    #[cold]
    pub(in super::super) fn type_with_trait(&mut self) -> Option<Type> {
        // `some View` is how Swift writes what is called `View` here.
        if !matches!(self.word(), "impl" | "some" | "any" | "dyn")
            || !self.same_line_name(1)
            || self.nth_word(1) == "View"
        {
            return None;
        }
        // The parenthesis of the parameters.
        let mut depth = 0;
        let mut before = (0..self.pos).rev().take(256);
        let open = before.find(|i| match self.tokens[*i].kind {
            T::RParen | T::RBracket | T::RBrace => {
                depth += 1;
                false
            }
            T::LParen | T::LBracket | T::LBrace if depth > 0 => {
                depth -= 1;
                false
            }
            kind => matches!(kind, T::LParen | T::LBracket | T::LBrace),
        })?;
        let func = (0..open)
            .rev()
            .take(64)
            .find(|i| self.tokens[*i].kind == T::Func)?;
        let (name, last) = (self.tokens[func + 1], self.tokens[open - 1]);
        let has_others = last.kind == T::Gt && self.tokens[func + 2].kind == T::Lt;
        if self.tokens[open].kind != T::LParen || !(has_others || func + 2 == open) {
            return None;
        }
        let word = self.tok.span;
        self.bump();
        let from = self.tok.span.start;
        self.path_with_args();
        while self.at(T::Amp) || self.at(T::Plus) {
            self.bump();
            self.path_with_args();
        }
        let end = self.prev.span.end;
        let bound = self.text[from as usize..end as usize].replace('&', "+");
        let head = &self.text[name.span.start as usize..last.span.end as usize];
        let param = ["T", "U", "V", "W"]
            .into_iter()
            .find(|p| !head.contains(p))?;
        let (at, text) = match has_others {
            true => (last.span.start, format!(", {param}: {bound}")),
            false => (last.span.end, format!("<{param}: {bound}>")),
        };
        let edits = vec![self.edit(at, at, text), self.edit(word.start, end, param)];
        let message =
            format!("a type that a trait describes is a type parameter: `<{param}: {bound}>`");
        self.report(Diagnostic::error("syntax.type", word, message).fix_edits(
            FixStatus::Likely,
            "add a type parameter",
            edits,
        ));
        Some(Type {
            span: self.span_from(word.start),
            kind: TypeKind::Error,
        })
    }

    /// `A` or `A<int>`, where nothing is made of it.
    fn path_with_args(&mut self) {
        self.path();
        if self.at(T::Lt) && self.same_line() {
            self.type_args();
        }
    }

    /// `inout T`, `some T` and the like, at the word.
    #[cold]
    pub(in super::super) fn type_words(&mut self) {
        while (self.at(T::Impl) || self.word_in(TYPE_WORDS)) && self.same_line_name(1) {
            let word = self.word();
            let span = self.tok.span;
            let edit = self.edit(span.start, self.nth_token(1).span.start, "");
            let mut diagnostic = Diagnostic::error(
                "syntax.type",
                span,
                format!("a type has no `{word}` in front of it"),
            );
            if matches!(word, "inout" | "ref" | "mut") {
                diagnostic = diagnostic.note(
                    "A parameter that changes what the caller has is written `mutating xs: List<int>`, and the call `f(&xs)`.",
                );
            }
            self.report(diagnostic.fix_edits(
                FixStatus::Likely,
                format!("remove `{word}`"),
                vec![edit],
            ));
            self.bump();
        }
    }

    /// `int[N]`, at the bracket. A type such as `int` has no type arguments, so `N` is meant to be a number.
    #[cold]
    fn named_count(&mut self, start: u32) -> Type {
        let from = self.tok.span;
        let mut counts = Vec::new();
        while self.at(T::LBracket) && self.touching() {
            counts.extend(self.list("a number", |p| Some(p.expr())));
        }
        let span = counts.first().map_or(from, |count| count.span);
        self.report(
            Diagnostic::error(
                "type.fixed",
                span,
                "the number of items is written as a number from 0 to 2147483647, not as a name",
            )
            .note("`float32[16]` is a list of 16 numbers, and `List<float32>` one of any length"),
        );
        Type {
            span: self.span_from(start),
            kind: TypeKind::Error,
        }
    }

    /// `List[T]`, from Python, at the bracket. `start` is where the type starts.
    #[cold]
    pub(in super::super) fn bracketed_args(&mut self, ty: Type, start: u32) -> Type {
        let TypeKind::Named(path, _) = &ty.kind else {
            return ty;
        };
        let word = self.slice(ty.span);
        if is_type_name(word) && word.starts_with(char::is_lowercase) {
            return self.named_count(start);
        }
        let name = match word {
            "list" => Some("List"),
            "dict" | "Dict" => Some("Map"),
            "set" => Some("Set"),
            _ => None,
        };
        let path = path.clone();
        let outermost = self.recovery.type_edits.is_none();
        let mut edits = Vec::new();
        if let Some(name) = name {
            edits.push(self.edit(ty.span.start, ty.span.end, name));
        }
        edits.push(self.edit(self.tok.span.start, self.tok.span.end, "<"));
        self.recovery
            .type_edits
            .get_or_insert_default()
            .append(&mut edits);
        let open = self.pos;
        let args = self.list("a type", |p| p.starts_type().then(|| p.ty()));
        let end = self.prev;
        let close = self.pair(open).map(|close| self.tokens[close].span);
        let is_closed = close == Some(end.span);
        if is_closed {
            let last = self.edit(end.span.start, end.span.end, ">");
            self.recovery.type_edits.get_or_insert_default().push(last);
        }
        if outermost {
            if is_closed {
                self.report_type_edits(start);
            } else {
                self.recovery.type_edits = None;
            }
        }
        match name {
            Some(name) => self.generic_type(name, args, start),
            None => Type {
                span: self.span_from(start),
                kind: TypeKind::Named(path, args),
            },
        }
    }
}
