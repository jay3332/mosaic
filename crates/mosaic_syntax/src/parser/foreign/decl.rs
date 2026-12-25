//! Declarations and their parts from other languages.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use super::super::naming::to_snake;
use super::func::FUNC_WORDS;
use super::view::is_view_base;
use crate::ast::{Extend, Field, Ident, StrLit, Type};
use crate::token::TokenKind as T;

/// Words that start a declaration elsewhere, besides [`FUNC_WORDS`].
const ITEM_WORDS: &[&str] = &[
    "class",
    "interface",
    "protocol",
    "extension",
    "typealias",
    "pub",
    "public",
    "private",
    "internal",
    "namespace",
    "module",
];

/// Keywords that start a declaration.
const ITEMS: &[T] = &[
    T::Component,
    T::Func,
    T::Struct,
    T::Enum,
    T::Trait,
    T::Extend,
    T::Const,
    T::Import,
    T::Type,
    T::Theme,
    T::Template,
    T::Service,
    T::Context,
    T::Kernel,
    T::Gesture,
    T::Platform,
    T::Layout,
    T::Draw,
];

/// Words that make a declaration visible elsewhere.
const PUBLIC_WORDS: &[&str] = &["pub", "public", "open"];

/// Words that hide a declaration. The first few hide it from other files, as it is here without `export`.
pub(super) const PRIVATE_WORDS: &[&str] = &[
    "private",
    "fileprivate",
    "local",
    "internal",
    "protected",
    "crate",
];

/// Words before declarations that forbid something, and that nothing here can say.
const LIMITING_WORDS: &[&str] = &["abstract", "sealed", "readonly"];

/// Words before declarations that mean nothing here.
const EMPTY_WORDS: &[&str] = &[
    "final", "override", "virtual", "inline", "partial", "data", "unsafe", "default", "lateinit",
    "declare",
];

impl Parser<'_> {
    pub(super) fn word_in(&self, list: &[&str]) -> bool {
        self.at(T::Ident) && list.contains(&self.word())
    }

    /// True at a word that starts a declaration in other languages.
    pub(in super::super) fn foreign_item_word(&self) -> bool {
        self.word_in(FUNC_WORDS) || self.word_in(ITEM_WORDS) || self.typed_func().is_some()
    }

    pub(in super::super) fn func_word_at(&self, n: usize) -> bool {
        self.nth(n) == T::Ident && FUNC_WORDS.contains(&self.nth_word(n))
    }

    /// Reads `fn`, `def` and the like as `func` when a name follows.
    pub(in super::super) fn foreign_func_word(&mut self) {
        if self.at(T::Ident) && self.same_line_name(1) && self.word_in(FUNC_WORDS) {
            self.read_as(T::Func);
        } else if let Some(name) = self.typed_func() {
            self.type_before_func(name);
        }
    }

    /// Where the name of the function is at `int f(…) {`, from C, Java and others.
    fn typed_func(&self) -> Option<usize> {
        if !self.at(T::Ident) || !(self.same_line_name(1) || self.nth(1) == T::Lt) {
            return None;
        }
        let name = self.scan_type(self.pos, 0)?;
        let mut tokens = self.tokens[name..].iter();
        let is_name = tokens.next()?.kind.is_name() && tokens.next()?.kind == T::LParen;
        let close = tokens.take(256).position(|t| t.kind == T::RParen)?;
        (is_name && self.tokens.get(name + close + 3)?.kind == T::LBrace).then_some(name)
    }

    /// At `int f(…) {`, whose name is token `name`. Leaves the current token at `func`.
    #[cold]
    fn type_before_func(&mut self, name: usize) {
        let ty = self.tok.span.to(self.tokens[name - 1].span);
        let text = self.slice(ty);
        let mut edits = vec![self.edit(ty.start, ty.end, "func")];
        let is_void = text == "void";
        if !is_void && let Some(close) = self.pair(name + 1) {
            let end = self.tokens[close].span.end;
            edits.push(self.edit(end, end, format!(" -> {text}")));
        }
        let message = if is_void {
            format!("a function starts with `func`, not with `{text}`")
        } else {
            format!("the type of the result comes last: `func f() -> {text}`")
        };
        self.report(Diagnostic::error("syntax.keyword", ty, message).fix_edits(
            FixStatus::Certain,
            "write a function of Mosaic",
            edits,
        ));
        let newline = self.tok.newline_before;
        while self.pos + 1 < name {
            self.bump();
        }
        self.tok.kind = T::Func;
        self.tok.newline_before |= newline;
    }

    // In front of declarations.

    /// `@Name(…)`, from Swift, Kotlin, Python and TypeScript.
    pub(in super::super) fn attributes(&mut self) {
        while self.at(T::AtSign) && self.nth(1).is_word() {
            self.attribute();
        }
    }

    #[cold]
    fn attribute(&mut self) {
        let start = self.tok.span.start;
        let newline = self.tok.newline_before;
        self.bump();
        self.bump();
        while self.at(T::Dot) && self.nth(1).is_word() {
            self.bump();
            self.bump();
        }
        if self.at(T::LParen) && self.touching() {
            self.skip_one();
        }
        let span = self.span_from(start);
        let end = self.tok.span.start.max(span.end);
        let edit = self.edit(start, end, "");
        let text = self.slice(span);
        let text = text.split('(').next().unwrap_or(text);
        self.report(
            Diagnostic::error(
                "syntax.attribute",
                span,
                format!("there are no attributes such as `{text}`"),
            )
            .fix_edits(FixStatus::Likely, "remove it", vec![edit]),
        );
        self.tok.newline_before |= newline;
    }

    /// Words such as `pub` and `private` in front of an item. True when one of them exports it.
    pub(in super::super) fn visibility(&mut self, may_export: bool) -> bool {
        let mut exported = false;
        loop {
            let next = self.nth_token(1);
            if self.at(T::Ident) && self.word() == "pub" && next.kind == T::LParen {
                self.pub_in();
                continue;
            }
            if next.newline_before || !next.kind.is_word() {
                return exported;
            }
            if self.word_in(PUBLIC_WORDS) {
                if may_export && !exported {
                    self.keyword_mistake(self.tok.span, "export");
                    self.bump();
                    exported = true;
                } else {
                    let message = format!("`{}` says the same as `export`", self.word());
                    self.drop_word("syntax.visibility", message, None);
                }
            } else if self.word_in(PRIVATE_WORDS) {
                let message = format!("there is no `{}`", self.word());
                let note = Some("Only declarations with `export` can be used in other modules.");
                if self.word_in(&PRIVATE_WORDS[..3]) {
                    self.drop_word("syntax.visibility", message, note);
                } else {
                    // Some other files may use it.
                    self.drop_meaning("syntax.visibility", message, note);
                }
            } else if !self.empty_word(false) {
                return exported;
            }
        }
    }

    /// `pub(crate)`
    #[cold]
    fn pub_in(&mut self) {
        let start = self.tok.span.start;
        self.bump();
        self.skip_one();
        let span = self.span_from(start);
        let edit = self.edit(start, self.tok.span.start.max(span.end), "");
        self.report(
            Diagnostic::error(
                "syntax.visibility",
                span,
                "a declaration is either private to its module or exported with `export`",
            )
            .fix_edits(FixStatus::Likely, "remove it", vec![edit]),
        );
    }

    /// Drops a word such as `final`. False when there is none.
    fn empty_word(&mut self, in_type: bool) -> bool {
        if self.word_in(&["suspend"]) {
            self.read_as(T::Async);
            return false;
        }
        // Nothing can be derived from a type, but a field can change.
        if self.word_in(LIMITING_WORDS) || in_type && self.word_in(&["final"]) {
            let message = format!("nothing here can be `{}`", self.word());
            self.drop_meaning("syntax.modifier", message, None);
            return true;
        }
        if !self.word_in(EMPTY_WORDS) {
            return false;
        }
        let message = format!("`{}` has no meaning here", self.word());
        self.drop_word("syntax.modifier", message, None);
        true
    }

    /// Attributes and words in front of a member. `closed` says that others see only the properties and events of what it
    /// is in.
    pub(in super::super) fn member_words(&mut self, closed: bool) {
        loop {
            match self.tok.kind {
                T::AtSign if self.nth(1).is_word() => {
                    if self.property_wrapper() {
                        return;
                    }
                    self.attribute();
                }
                T::Ident => {
                    let next = self.nth_token(1);
                    if next.newline_before || !(next.kind.is_word() || next.kind == T::LParen) {
                        return;
                    }
                    if self.word() == "pub" && next.kind == T::LParen {
                        self.pub_in();
                    } else if next.kind == T::LParen {
                        return;
                    } else if self.word_in(PUBLIC_WORDS) {
                        let message =
                            format!("members have no visibility such as `{}`", self.word());
                        self.drop_word("syntax.visibility", message, None);
                    } else if self.word_in(PRIVATE_WORDS) {
                        let message =
                            format!("members have no visibility such as `{}`", self.word());
                        if closed && !matches!(next.kind, T::Property | T::Event) {
                            self.drop_word("syntax.visibility", message, None);
                        } else {
                            let note = "Whoever has it can use all of its members.";
                            self.drop_meaning("syntax.visibility", message, Some(note));
                        }
                    } else if !self.empty_word(true) {
                        return;
                    }
                }
                _ => return,
            }
        }
    }

    // Items.

    /// At an identifier where an item belongs: reads words of other languages as ours.
    #[cold]
    pub(in super::super) fn foreign_item(&mut self) {
        if let Some(name) = self.typed_func()
            && !FUNC_WORDS.contains(&self.word())
        {
            return self.type_before_func(name);
        }
        if !self.same_line_name(1) {
            return;
        }
        let upper = self.nth_word(1).starts_with(char::is_uppercase);
        match self.word() {
            word if FUNC_WORDS.contains(&word) => self.read_as(T::Func),
            "class" | "record" => {
                if self.extends_view() {
                    self.view_type();
                } else {
                    self.read_as(T::Struct);
                }
            }
            "interface" | "protocol" => {
                let fields = self.tokens[self.pos..]
                    .iter()
                    .take(256)
                    .skip_while(|t| !matches!(t.kind, T::LBrace | T::Eof))
                    .take(3)
                    .any(|t| matches!(t.kind, T::Colon | T::Question));
                self.read_as(if fields { T::Struct } else { T::Trait });
            }
            "extension" => self.read_as(T::Extend),
            "typealias" | "newtype" | "alias" => self.read_as(T::Type),
            "val" => self.read_as(T::Const),
            "view" | "widget" | "screen" | "page" if upper => self.read_as(T::Component),
            "action" | "procedure" | "method" if !upper => self.read_as(T::Func),
            _ => {
                self.misspelled(ITEMS);
            }
        }
    }

    /// `: Base` or `extends Base` after the name of a type that doesn't take one.
    pub(in super::super) fn conformance(&mut self, name: Ident) {
        let foreign_word = self.word_in(&["extends", "implements"]);
        if !(foreign_word || self.at(T::Colon))
            || !self.same_line()
            || self.nth_token(1).newline_before
        {
            return;
        }
        let from = self.prev.span.end;
        let start = self.tok.span.start;
        while self.at(T::Colon)
            || self.at(T::Comma)
            || self.at(T::Plus)
            || self.word_in(&["extends", "implements"])
        {
            self.bump();
            if self.starts_type() {
                self.ty();
            }
        }
        let span = self.span_from(start);
        let edit = self.edit(from, span.end, "");
        let view = self
            .slice(span)
            .split(|c: char| !c.is_alphanumeric())
            .any(is_view_base);
        let diagnostic = if view {
            Diagnostic::error(
                "syntax.component",
                span,
                "a component has no base; what it shows is written in its braces",
            )
        } else {
            Diagnostic::error(
                "syntax.conformance",
                span,
                format!(
                    "a trait is implemented apart from the type: `extend {}: Trait {{ … }}`",
                    name.name
                ),
            )
            .note("Structs and enums can always be compared and copied; that needs no trait.")
        };
        self.grouped(
            self.recovery.item,
            diagnostic.fix_edits(FixStatus::Likely, "remove it", vec![edit]),
        );
    }

    /// `: Trait` after the type of `extend`.
    pub(in super::super) fn implemented_trait(&mut self) -> Option<Type> {
        if self.eat(T::Colon) {
            let first = self.ty_after("`:`");
            if self.at(T::Comma) || self.at(T::Plus) {
                self.structural(|p| {
                    Diagnostic::error(
                        "syntax.conformance",
                        p.tok.span,
                        "each `extend` implements one trait",
                    )
                });
                while self.at(T::Comma) || self.at(T::Plus) {
                    self.bump();
                    if self.starts_type() {
                        self.ty();
                    }
                }
            }
            return Some(first);
        }
        if self.at(T::With) || self.word_in(&["implements"]) {
            let span = self.tok.span;
            let edit = self.edit(self.prev.span.end, span.end, ":");
            self.report(
                Diagnostic::error(
                    "syntax.conformance",
                    span,
                    "a trait is implemented with `extend Type: Trait { … }`",
                )
                .fix_edits(FixStatus::Certain, "write `:`", vec![edit]),
            );
            self.bump();
            return Some(self.ty_after("`:`"));
        }
        None
    }

    /// `impl Trait for Type { … }` and `impl Type { … }`, from Rust, at `impl`.
    #[cold]
    pub(in super::super) fn rust_impl(&mut self) -> Extend {
        let word = self.tok.span;
        self.bump();
        let generics = self.generics();
        let from = self.tok.span.start;
        let first = self.ty_after("`impl`");
        let mut edits = vec![self.edit(word.start, word.end, "extend")];
        let mut text = self.slice(first.span).to_owned();
        let (ty, implements) = if self.eat(T::For) {
            let ty = self.ty_after("`for`");
            text = format!("{}: {text}", self.slice(ty.span));
            edits.push(self.edit(from, ty.span.end, text.clone()));
            (ty, Some(first))
        } else {
            (first, None)
        };
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                word,
                format!("this is written `extend {text} {{ … }}`"),
            )
            .fix_edits(FixStatus::Certain, "write `extend`", edits),
        );
        self.extend_body(generics, ty, implements)
    }

    /// `struct S(a: T)`: fields between parentheses.
    #[cold]
    pub(in super::super) fn fields_in_parens(&mut self, fields: &mut Vec<Field>) {
        let from = self.prev.span.end;
        let open = self.tok.span;
        let known = self.diagnostics.len();
        let mut lines: Vec<String> = Vec::new();
        let mut named = true;
        self.list("a field", |p| {
            if p.tok.kind.is_name()
                && !matches!(p.nth(1), T::Colon | T::Question)
                && !p.same_line_name(1)
            {
                named = false;
                return Some(p.ty()).map(|_| ());
            }
            let param = p.param()?;
            lines.push(p.param_text(&param));
            fields.push(Field {
                docs: None,
                name: param.name,
                ty: param.ty.unwrap_or_else(|| p.missing_type()),
                default: param.default,
            });
            Some(())
        });
        if !self.only_params_changed(known) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.struct",
            open,
            if named {
                "the fields of a struct go in braces, one per line"
            } else {
                "a struct has named fields: `struct Name { field: T }`"
            },
        );
        if named {
            let edit = self.edit(
                from,
                self.prev.span.end,
                format!(" {{\n  {}\n}}", lines.join("\n  ")),
            );
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "use braces", vec![edit]);
        }
        self.report(diagnostic);
    }

    /// At `type`: true for `type T = { … }`.
    pub(in super::super) fn at_object_type(&self) -> bool {
        let after = if self.nth(2) == T::Lt {
            match self.scan_type_args(self.pos + 2, 0) {
                Some(end) => end,
                None => return false,
            }
        } else {
            self.pos + 2
        };
        self.same_line_name(1)
            && self.tokens.get(after).is_some_and(|t| t.kind == T::Eq)
            && self
                .tokens
                .get(after + 1)
                .is_some_and(|t| t.kind == T::LBrace)
    }

    /// `type T = { a: int }`, from TypeScript, at `=`. `word` is the `type`.
    #[cold]
    pub(in super::super) fn object_type(&mut self, word: Span) {
        let from = self.prev.span.end;
        let equals = self.tok.span;
        let edits = vec![
            self.edit(word.start, word.end, "struct"),
            self.edit(from, equals.end, ""),
        ];
        self.report(
            Diagnostic::error(
                "syntax.struct",
                word,
                "a type with fields is declared with `struct Name { field: T }`",
            )
            .fix_edits(FixStatus::Certain, "make it a struct", edits),
        );
        self.bump();
    }

    /// `let name: T` as a field, at `let` or `var`.
    #[cold]
    pub(in super::super) fn drop_field_word(&mut self) {
        let message = format!("a field is written `name: T`, without `{}`", self.word());
        self.drop_word("syntax.keyword", message, None);
    }

    /// `test adds_up {`, at the name.
    #[cold]
    pub(in super::super) fn unquoted_test(&mut self) -> StrLit {
        let span = self.tok.span;
        let value = to_snake(self.word()).replace('_', " ");
        self.report(
            Diagnostic::error("syntax.expected", span, "the name of a test is a string").fix(
                FixStatus::Certain,
                format!("write `\"{value}\"`"),
                span,
                format!("\"{value}\""),
            ),
        );
        self.bump();
        StrLit { value, span }
    }
}
