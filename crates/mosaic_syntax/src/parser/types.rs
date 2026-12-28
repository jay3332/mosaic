//! Types, type parameters and type arguments.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::Parser;
use super::naming::Case;
use super::recover::is_closer;
use crate::ast::{Alias, BinaryOp, Expr, ExprKind, Fixed, Generic, Ident, Path, Type, TypeKind};
use crate::token::TokenKind as T;

impl Parser<'_> {
    pub(super) fn ty(&mut self) -> Type {
        match self.deeper(Self::ty_here) {
            Some(ty) => ty,
            None => self.missing_type(),
        }
    }

    /// The type after `:`, `->` and the like. Outside parentheses it must be on the same line, so that a half-typed
    /// line doesn't take the next one.
    pub(super) fn ty_after(&mut self, after: &str) -> Type {
        if !self.starts_type() || (self.tok.newline_before && !self.ctx.free) {
            self.expected(&format!("a type after {after}"));
            return self.missing_type();
        }
        self.ty()
    }

    /// Like [`Self::ty_after`], for a type that may be on the next line, where no declaration may start.
    pub(super) fn ty_next(&mut self, after: &str) -> Type {
        if !self.starts_type() || (self.tok.newline_before && self.starts_item()) {
            self.expected(&format!("a type after {after}"));
            return self.missing_type();
        }
        self.ty()
    }

    pub(super) fn starts_type(&self) -> bool {
        self.tok.kind.is_name()
            || matches!(
                self.tok.kind,
                T::LParen | T::Async | T::LBracket | T::Amp | T::Star | T::None
            )
            || self.at_type_as_trait()
    }

    fn ty_here(&mut self) -> Type {
        let mut with_trait = None;
        if matches!(self.tok.kind, T::Ident | T::Impl) && self.nth(1).is_name() {
            with_trait = self.type_with_trait();
            self.type_words();
        }
        let start = self.tok.span.start;
        let mut ty = with_trait.unwrap_or_else(|| self.primary_type());
        // A type that is missing stands before the current token.
        let start = start.min(ty.span.start);
        loop {
            match self.tok.kind {
                T::Question if self.same_line() => {
                    self.bump();
                    ty = self.optional(ty, start);
                }
                T::QuestionQuestion if self.same_line() => {
                    self.bump();
                    let inner = self.optional(ty, start);
                    ty = self.optional(inner, start);
                }
                T::LBracket if self.touching() && self.nth(1) == T::RBracket => {
                    ty = self.array_suffix(ty, start);
                }
                T::LBracket if self.touching() && self.is_count(self.pos) => {
                    ty = self.fixed(ty, start);
                }
                T::LBracket if self.touching() && matches!(self.nth(1), T::Number | T::Minus) => {
                    self.odd_count();
                }
                T::LBracket
                    if self.touching()
                        && self.prev.kind.is_name()
                        && self.nth(1).is_name()
                        && matches!(ty.kind, TypeKind::Named(..)) =>
                {
                    ty = self.bracketed_args(ty, start);
                }
                T::Pipe
                    if matches!(self.nth(1), T::None | T::Ident)
                        && self.recovery.closing_bar != Some(self.pos) =>
                {
                    ty = self.union(ty, start);
                }
                _ => return ty,
            }
        }
    }

    /// Whether `[4]` stands at a token.
    fn is_count(&self, at: usize) -> bool {
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |token| token.kind);
        [kind(at), kind(at + 1), kind(at + 2)] == [T::LBracket, T::Number, T::RBracket]
    }

    /// `T[-1]` or `T[2, 3]`.
    #[cold]
    fn odd_count(&mut self) {
        let start = self.tok.span.start;
        let open = self.pos;
        let mut counts = Vec::new();
        self.bump();
        while self.at(T::Number) {
            counts.push(self.slice(self.tok.span));
            self.bump();
            if !self.eat(T::Comma) {
                break;
            }
        }
        let is_table = self.at(T::RBracket) && counts.len() > 1;
        let written: String = counts.iter().map(|count| format!("[{count}]")).collect();
        if let Some(close) = self.pair(open) {
            while self.pos <= close && !self.at(T::Eof) {
                self.bump();
            }
        }
        let span = self.span_from(start);
        let message = "the number of items is a whole number from 0 to 2147483647";
        let diagnostic = Diagnostic::error("type.fixed", span, message);
        self.report(if is_table {
            let title = format!("write `{written}`, a list of lists");
            diagnostic.fix(FixStatus::Likely, title, span, written)
        } else {
            diagnostic.note(
                "`float32[16]` is a list of 16 numbers, and `List<float32>` one of any length",
            )
        });
    }

    /// `T[4]`, and `T[4][3]`: four lists of three.
    fn fixed(&mut self, mut ty: Type, start: u32) -> Type {
        let mut counts = Vec::new();
        while self.at(T::LBracket) && self.touching() && self.is_count(self.pos) {
            self.bump();
            let count = self.primary();
            self.bump();
            counts.push(count);
        }
        let span = self.span_from(start);
        for count in counts.into_iter().rev() {
            if !self.wrap() {
                return ty;
            }
            if !count.whole_number().is_some_and(|n| n <= i32::MAX.into()) {
                self.report(
                    Diagnostic::error(
                        "type.fixed",
                        count.span,
                        "the number of items is a whole number from 0 to 2147483647",
                    )
                    .note("`float32[16]` is a list of 16 numbers, and `List<float32>` one of any length"),
                );
                return Type {
                    span,
                    kind: TypeKind::Error,
                };
            }
            self.has_fixed = true;
            let alias = self.count_is(&count);
            ty = Type {
                span,
                kind: TypeKind::Fixed(Box::new(Fixed {
                    item: ty,
                    count,
                    alias,
                })),
            };
        }
        ty
    }

    /// `type T = … where self.count == 4`. Nobody has written that, so its places are empty.
    fn count_is(&mut self, count: &Expr) -> Alias {
        let at = count.span.at_start();
        let e = |kind| Expr { span: at, kind };
        let member = ExprKind::Member {
            object: Box::new(e(ExprKind::SelfValue)),
            name: Ident {
                name: self.names.get("count"),
                span: at,
            },
            optional: false,
        };
        let number = e(count.kind.clone());
        let same = ExprKind::Binary(BinaryOp::Eq, Box::new(e(member)), Box::new(number));
        Alias {
            name: Ident {
                name: self.names.get("List"),
                span: at,
            },
            generics: Vec::new(),
            ty: None,
            condition: Some(e(same)),
        }
    }

    /// `start` is where the whole type begins: `ty` doesn't know the parenthesis around it.
    fn optional(&mut self, ty: Type, start: u32) -> Type {
        if !self.wrap() {
            return ty;
        }
        Type {
            span: self.span_from(start),
            kind: TypeKind::Optional(Box::new(ty)),
        }
    }

    fn primary_type(&mut self) -> Type {
        let start = self.tok.span.start;
        match self.tok.kind {
            T::Async if matches!(self.nth(1), T::LParen) => {
                self.bump();
                self.paren_type(start, true)
            }
            T::LParen => self.paren_type(start, false),
            T::LBracket => self.bracket_type(),
            T::Amp | T::Star => self.reference_type(),
            T::None => {
                self.expected("a type; the type of nothing is `void`");
                self.bump();
                Type {
                    span: self.span_from(start),
                    kind: TypeKind::Error,
                }
            }
            kind if kind.is_name() => self.named_type(),
            T::Lt if self.at_type_as_trait() => self.type_as_trait(),
            _ => {
                self.expected("a type");
                self.missing_type()
            }
        }
    }

    pub(super) fn path(&mut self) -> Path {
        let mut parts = Vec::with_capacity(1);
        if !self.tok.kind.is_name() {
            self.expected("a name");
            parts.push(self.missing_ident());
            return Path { parts };
        }
        parts.push(self.ident());
        while self.at(T::Dot) {
            self.bump();
            parts.push(self.path_part());
        }
        Path { parts }
    }

    /// The name after a `.` in a path, which unlike that of a member can't be a keyword.
    pub(super) fn path_part(&mut self) -> crate::ast::Ident {
        if self.tok.kind.is_keyword() && self.same_line() {
            self.reserved_name()
        } else {
            self.member_name()
        }
    }

    fn named_type(&mut self) -> Type {
        let start = self.tok.span.start;
        let mut path = self.path();
        while self.at(T::Colon) && self.touching() && self.nth(1) == T::Colon {
            if !self.colons_for_dot(&mut path) {
                break;
            }
        }
        let args = if self.at(T::Lt) && self.same_line() {
            self.type_args()
        } else {
            Vec::new()
        };
        if !args.is_empty() && self.at(T::Dot) && self.touching() && self.nth(1).is_name() {
            return self.type_behind_args(start);
        }
        Type {
            span: self.span_from(start),
            kind: TypeKind::Named(path, args),
        }
    }

    /// `Pairs<A, B>.Item`: only a name has types behind it.
    #[cold]
    fn type_behind_args(&mut self, start: u32) -> Type {
        let from = self.tok.span.start;
        while self.eat(T::Dot) {
            self.path_part();
        }
        let behind = self.span_from(from);
        let shown = self.slice(behind);
        let diagnostic = Diagnostic::error(
            "syntax.type",
            behind,
            format!("`{shown}` can stand behind a name, but not behind type arguments"),
        )
        .note(format!(
            "write the type that it is; generic code asks for it with a type parameter, as in `<S: Source>` and `S{shown}`"
        ));
        self.report(diagnostic);
        Type {
            span: self.span_from(start),
            kind: TypeKind::Error,
        }
    }

    /// `<A, B>`, starting at `<`.
    pub(super) fn type_args(&mut self) -> Vec<Type> {
        self.angle_list("a type", |p| {
            let part = p.type_of_trait();
            part.or_else(|| p.starts_type().then(|| p.ty()))
        })
    }

    /// `<T: A + B, U>` if there is one.
    pub(super) fn generics(&mut self) -> Vec<Generic> {
        let all = self.generics_of_trait();
        for generic in &all {
            let Some(default) = &generic.default else {
                continue;
            };
            let name = generic.bounds.last().map_or(generic.name.span, |b| b.span);
            let span = Span::new(name.file, name.end, default.span.end);
            self.report(
                Diagnostic::error(
                    "syntax.misplaced",
                    default.span,
                    "only a type parameter of a trait has a type of its own when none is given",
                )
                .fix(FixStatus::Likely, "remove it", span, ""),
            );
        }
        all
    }

    /// The same for a trait, whose type parameters can have a default: `<By = Self>`.
    pub(super) fn generics_of_trait(&mut self) -> Vec<Generic> {
        if !(self.at(T::Lt) && self.same_line()) {
            return Vec::new();
        }
        self.angle_list("a type parameter", |p| {
            if !p.tok.kind.is_name() {
                return None;
            }
            let name = p.ident();
            p.declare(name, Case::Upper, "type parameter");
            if p.word_in(&["extends", "implements"]) {
                p.bounds_word();
            }
            let bounds = if p.eat(T::Colon) {
                p.bounds()
            } else {
                Vec::new()
            };
            let default = p.eat(T::Eq).then(|| p.ty_after("`=`"));
            Some(Generic {
                name,
                bounds,
                default,
            })
        })
    }

    /// `A + B` behind a `:`.
    pub(super) fn bounds(&mut self) -> Vec<Type> {
        let mut bounds = vec![self.ty_after("`:`")];
        while self.eat(T::Plus) || self.at(T::Amp) && self.and_between_bounds() {
            bounds.push(self.ty_next("`+`"));
        }
        bounds
    }

    /// `Item = int` and `Item: Hashable` between the `<` and `>` of a trait.
    fn type_of_trait(&mut self) -> Option<Type> {
        let start = self.tok.span.start;
        let asks = match self.nth(1) {
            T::Eq => false,
            T::Colon if self.nth(2) != T::Colon => true,
            _ => return None,
        };
        if !self.tok.kind.is_name() {
            return None;
        }
        let name = self.ident();
        self.bump();
        if !self.wrap() {
            return Some(self.missing_type());
        }
        let kind = match asks {
            true => TypeKind::Asked(name, self.bounds()),
            false => TypeKind::Given(name, Box::new(self.ty_after("`=`"))),
        };
        Some(Type {
            span: self.span_from(start),
            kind,
        })
    }

    /// Reports `<S>` behind the name of something that has none, `what`, and goes on after it.
    pub(super) fn no_type_params(&mut self, what: &str) {
        if !(self.at(T::Lt) && self.same_line()) {
            return;
        }
        let start = self.tok.span;
        self.generics();
        let span = start.to(self.prev.span);
        self.report(Diagnostic::error(
            "syntax.unexpected",
            span,
            format!("{what} has no type parameters"),
        ));
    }

    /// Like [`Self::list`] for `<…>`, which are not brackets elsewhere.
    fn angle_list<R>(
        &mut self,
        what: &str,
        mut item: impl FnMut(&mut Self) -> Option<R>,
    ) -> Vec<R> {
        let open = self.pos;
        self.bump();
        if matches!(self.tok.kind, T::Gt | T::Ge) {
            self.expected(what);
        }
        let mut out = Vec::new();
        loop {
            if self.prev.kind == T::Comma && matches!(self.tok.kind, T::Gt | T::Ge) {
                let comma = self.prev.span;
                self.report(
                    Diagnostic::error("syntax.unexpected", comma, "there is no comma before `>`")
                        .fix(FixStatus::Certain, "remove the comma", comma, ""),
                );
            }
            match self.tok.kind {
                T::Gt => {
                    self.bump();
                    break;
                }
                T::Ge => {
                    self.split_ge();
                    break;
                }
                _ => {}
            }
            let before = self.pos;
            out.extend(self.beside(&mut item));
            if self.pos == before {
                self.expected(what);
                break;
            }
            if !self.eat(T::Comma) && !matches!(self.tok.kind, T::Gt | T::Ge) {
                self.unclosed(open);
                break;
            }
        }
        out
    }

    /// `(A, B)`, `(A)`, `(A, B) -> R`, `(a: A, b: B) -> R`
    fn paren_type(&mut self, start: u32, is_async: bool) -> Type {
        let is_empty = self.nth(1) == T::RParen;
        let mut names = Vec::new();
        let mut parts = self.list("a type", |p| {
            let is_named = p.nth(1) == T::Colon && p.tok.kind.is_word();
            let name = is_named.then(|| {
                let name = match p.tok.kind.is_name() {
                    true => p.ident(),
                    false => p.reserved_name(),
                };
                p.bump();
                name
            });
            if !p.starts_type() {
                return None;
            }
            names.push(name);
            Some(p.ty())
        });
        if self.at(T::FatArrow) && self.same_line() {
            let span = self.tok.span;
            self.report(
                Diagnostic::error(
                    "syntax.operator",
                    span,
                    "function types are written with `->`",
                )
                .fix(FixStatus::Certain, "write `->`", span, "->"),
            );
            self.tok.kind = T::Arrow;
        }
        let kind = if self.at(T::Arrow) {
            self.bump();
            let ret = Box::new(self.beside(|p| p.ty_after("`->`")));
            TypeKind::Func {
                is_async,
                params: parts,
                names: if names.iter().any(Option::is_some) {
                    names
                } else {
                    Vec::new()
                },
                ret,
            }
        } else if is_async {
            self.expected("`->` and a result type");
            TypeKind::Error
        } else {
            for (name, part) in names.iter().zip(&parts) {
                if let Some(name) = name {
                    self.named_part(*name, part.span.start);
                }
            }
            match parts.len() {
                0 => {
                    let span = self.span_from(start);
                    if is_empty && !self.quiet() {
                        self.report(
                            Diagnostic::error(
                                "syntax.type",
                                span,
                                "the type of nothing is `void`, not `()`",
                            )
                            .fix(
                                FixStatus::Certain,
                                "write `void`",
                                span,
                                "void",
                            ),
                        );
                    }
                    TypeKind::Error
                }
                1 => {
                    self.lonely_comma("a tuple type has at least two parts");
                    return parts.remove(0);
                }
                _ => TypeKind::Tuple(parts),
            }
        };
        Type {
            span: self.span_from(start),
            kind,
        }
    }

    /// `name:` before a part of a tuple type.
    #[cold]
    fn named_part(&mut self, name: Ident, start: u32) {
        let text = self.slice(name.span);
        let message = format!("parts of a tuple have no names, so `{text}:` can't be here");
        let colon = Span::new(name.span.file, name.span.end, start);
        let after = self.slice(colon).find(':').map_or(0, |at| at as u32 + 1);
        let span = Span::new(name.span.file, name.span.start, name.span.end + after);
        let edit = self.edit(name.span.start, start, "");
        self.report(
            Diagnostic::error("syntax.type", span, message)
                .note("a `struct` has names for its fields")
                .fix_edits(FixStatus::Certain, "remove the name", vec![edit]),
        );
    }

    /// `[T]` and `[K: V]`, from Swift.
    #[cold]
    fn bracket_type(&mut self) -> Type {
        let start = self.tok.span.start;
        let open = self.pos;
        let outermost = self.recovery.type_edits.is_none();
        let edits = self.recovery.type_edits.get_or_insert_default().len();
        self.bump();
        if self.starts_type() {
            let first = self.ty();
            let colon = self.tok.span;
            let second = if self.eat(T::Colon) && self.starts_type() {
                Some(self.ty())
            } else {
                None
            };
            // `[T; 4]`, from Rust.
            if second.is_none()
                && self.at(T::Semi)
                && [self.nth(1), self.nth(2)] == [T::Number, T::RBracket]
            {
                let count = self.nth_token(1).span.start;
                let first_edit = self.edit(start, start + 1, "");
                let count_edit = self.edit(self.tok.span.start, count, "[");
                for _ in 0..3 {
                    self.bump();
                }
                let edits = self.recovery.type_edits.get_or_insert_default();
                edits.extend([first_edit, count_edit]);
                if outermost {
                    self.report_type_edits(start);
                }
                return self.generic_type("List", vec![first], start);
            }
            if self.eat(T::RBracket) {
                let name = if second.is_some() { "Map" } else { "List" };
                let first_edit = self.edit(start, start + 1, format!("{name}<"));
                let last_edit = self.edit(self.prev.span.start, self.prev.span.end, ">");
                let comma = self.edit(colon.start, colon.end, ",");
                let edits = self.recovery.type_edits.get_or_insert_default();
                edits.push(first_edit);
                if second.is_some() {
                    edits.push(comma);
                }
                edits.push(last_edit);
                if outermost {
                    self.report_type_edits(start);
                }
                let mut args = vec![first];
                args.extend(second);
                return self.generic_type(name, args, start);
            }
        }
        if outermost {
            self.recovery.type_edits = None;
        } else if let Some(all) = &mut self.recovery.type_edits {
            all.truncate(edits);
        }
        self.expected("a type; lists are `List<T>`");
        if let Some(close) = self.pair(open) {
            while self.pos <= close && !is_closer(self.tok.kind) {
                self.skip_one();
            }
            self.eat(T::RBracket);
        }
        Type {
            span: self.span_from(start),
            kind: TypeKind::Error,
        }
    }

    pub(super) fn generic_type(&mut self, name: &'static str, args: Vec<Type>, start: u32) -> Type {
        let span = self.span_from(start);
        let part = crate::ast::Ident {
            name: name.into(),
            span: span.at_start(),
        };
        Type {
            span,
            kind: TypeKind::Named(Path { parts: vec![part] }, args),
        }
    }

    /// `T[]`, from TypeScript and Java.
    #[cold]
    fn array_suffix(&mut self, mut ty: Type, start: u32) -> Type {
        let outermost = self.recovery.type_edits.is_none();
        let mut opening = String::new();
        let mut edits = Vec::new();
        loop {
            // `T[]?[]` is one mistake as well.
            if self.at(T::Question) && self.nth(1) == T::LBracket && self.nth(2) == T::RBracket {
                self.bump();
                ty = self.optional(ty, start);
            }
            if !(self.at(T::LBracket) && self.touching() && self.nth(1) == T::RBracket) {
                break;
            }
            let from = self.tok.span.start;
            self.bump();
            self.bump();
            opening.push_str("List<");
            edits.push(self.edit(from, self.prev.span.end, ">"));
            if self.wrap() {
                ty = self.generic_type("List", vec![ty], start);
            }
        }
        edits.insert(0, self.edit(start, start, opening));
        self.recovery
            .type_edits
            .get_or_insert_default()
            .append(&mut edits);
        if outermost {
            self.report_type_edits(start);
        }
        ty
    }

    /// Reports the type that ends here with the edits collected for it.
    #[cold]
    pub(super) fn report_type_edits(&mut self, start: u32) {
        let mut edits = self.recovery.type_edits.take().unwrap_or_default();
        edits.sort_by_key(|e| (e.span.start, e.span.end));
        let span = self.span_from(start);
        let mut text = String::new();
        let mut at = start;
        for edit in &edits {
            text.push_str(&self.text[at.min(edit.span.start) as usize..edit.span.start as usize]);
            text.push_str(&edit.text);
            at = edit.span.end;
        }
        text.push_str(&self.text[at as usize..span.end as usize]);
        self.report(
            Diagnostic::error(
                "syntax.type",
                span,
                format!("this type is written `{text}`"),
            )
            .fix_edits(FixStatus::Certain, format!("write `{text}`"), edits),
        );
    }

    /// `T | null`, from TypeScript.
    #[cold]
    fn union(&mut self, ty: Type, start: u32) -> Type {
        // The type may end before the `)` around it.
        let end = self.prev.span.end;
        let bar = self.tok.span;
        self.bump();
        let empty = matches!(self.word(), "none" | "null" | "undefined" | "nil" | "None");
        if !empty {
            self.expected("a single type; alternatives are declared as an `enum`");
            self.ty();
            return ty;
        }
        self.bump();
        let span = bar.to(self.prev.span);
        let edit = self.edit(end, span.end, "?");
        self.report(
            Diagnostic::error("syntax.type", span, "an optional type is written `T?`").fix_edits(
                FixStatus::Certain,
                "write `?`",
                vec![edit],
            ),
        );
        self.optional(ty, start)
    }

    /// `&T`, `&mut T`, `*T`
    #[cold]
    fn reference_type(&mut self) -> Type {
        let start = self.tok.span.start;
        while matches!(self.tok.kind, T::Amp | T::AmpAmp | T::Star)
            || (self.at(T::Ident) && self.word() == "mut")
        {
            self.bump();
        }
        let span = self.span_from(start);
        let note = if self.slice(span).ends_with("mut") {
            "a parameter that changes what the caller has is written `mutating name: T`"
        } else {
            "Every value is passed by value; copies are cheap."
        };
        let end = self.tok.span.start.max(self.prev.span.end);
        let edit = self.edit(start, end, "");
        // What is behind another one than `&T` can change, or be missing.
        let status = if self.slice(span) == "&" {
            FixStatus::Certain
        } else {
            FixStatus::Likely
        };
        self.report(
            Diagnostic::error(
                "syntax.reference",
                span,
                "there are no references or pointers",
            )
            .note(note)
            .fix_edits(status, "remove it", vec![edit]),
        );
        self.ty()
    }

    // Looking ahead.

    /// If a complete type starts at token `at`, the index after it. Consumes and reports nothing.
    pub(super) fn scan_type(&self, at: usize, depth: u32) -> Option<usize> {
        if depth > super::MAX_DEPTH {
            return None;
        }
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |t| t.kind);
        let mut i = at;
        let is_async = kind(i) == T::Async;
        i += usize::from(is_async);
        if kind(i) == T::LParen {
            i += 1;
            while kind(i) != T::RParen {
                i = self.scan_type(i, depth + 1)?;
                match kind(i) {
                    T::Comma => i += 1,
                    T::RParen => {}
                    _ => return None,
                }
            }
            i += 1;
            if kind(i) == T::Arrow {
                i = self.scan_type(i + 1, depth + 1)?;
            } else if is_async {
                return None;
            }
        } else if kind(i).is_name() && !is_async {
            i += 1;
            while kind(i) == T::Dot && kind(i + 1).is_name() {
                i += 2;
            }
            if kind(i) == T::Lt {
                i = self.scan_type_args(i, depth + 1)?;
                // A type that a trait asks for, as in `List<int>.Item`.
                while kind(i) == T::Dot && kind(i + 1).is_name() {
                    i += 2;
                }
            }
        } else {
            return None;
        }
        loop {
            match kind(i) {
                T::Question | T::QuestionQuestion => i += 1,
                T::LBracket if self.is_count(i) => i += 3,
                _ => return Some(i),
            }
        }
    }

    /// If `<A, B>` starts at token `at`, the index after it: that of the `>=` in `List<int>= …`, whose `=` comes after it.
    pub(super) fn scan_type_args(&self, at: usize, depth: u32) -> Option<usize> {
        let mut i = at + 1;
        loop {
            i = self.scan_type(i, depth)?;
            match self.tokens.get(i)?.kind {
                T::Comma => i += 1,
                T::Gt => return Some(i + 1),
                T::Ge => return Some(i),
                _ => return None,
            }
        }
    }
}
