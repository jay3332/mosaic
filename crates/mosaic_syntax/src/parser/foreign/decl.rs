//! Declarations and their parts from other languages.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use super::super::func::{Hiding, Modifiers};
use super::super::naming::to_snake;
use super::func::{FUNC_WORDS, is_type_name};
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
    pub(in super::super) fn word_in(&self, list: &[&str]) -> bool {
        self.at(T::Ident) && list.contains(&self.word())
    }

    /// True at a word that starts a declaration in other languages.
    pub(in super::super) fn foreign_item_word(&self) -> bool {
        self.word_in(FUNC_WORDS) || self.word_in(ITEM_WORDS) || self.typed_func().is_some()
    }

    pub(in super::super) fn func_word_at(&self, n: usize) -> bool {
        self.nth(n) == T::Ident && FUNC_WORDS.contains(&self.nth_word(n))
    }

    /// `init(…) { … }` in the struct `name`, from Swift and others.
    pub(in super::super) fn at_constructor(&mut self, name: Ident) -> bool {
        let word = self.word();
        let is_word = self.at(T::Ident) && matches!(word, "init" | "constructor" | "new")
            || self.tok.kind.is_name() && word == name.name.as_str();
        is_word
            && self.nth(1) == T::LParen
            && self
                .pair(self.pos + 1)
                .is_some_and(|close| self.tokens[close + 1].kind == T::LBrace)
    }

    #[cold]
    pub(in super::super) fn constructor(&mut self, name: Ident, field: Option<&Field>) {
        let word = self.tok.span;
        let field = field.map_or("field", |f| f.name.name.as_str());
        self.bump();
        self.skip_one();
        self.skip_one();
        let name = name.name;
        self.report(
            Diagnostic::error(
                "syntax.struct",
                word,
                format!("a struct has no constructor; `{name}({field}: value)` makes one"),
            )
            .note(format!(
                "A function outside of it that gives a `{name}` can compute the values first."
            )),
        );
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
        // Not `switch f(x) {`, `unless f(x) {` or `get f() {`.
        let word = self.word();
        if !(is_type_name(word) || matches!(word, "auto" | "byte" | "long" | "short")) {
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
        if self.is_annotation() {
            self.misplaced_annotation();
            self.tok.newline_before |= newline;
            return;
        }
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
            } else if self.at(T::Private) || self.word_in(PRIVATE_WORDS) {
                let message = format!("a declaration can't be `{}`", self.word());
                let note = Some("Other modules can use only what has `export` in front of it.");
                if self.at(T::Private) || self.word_in(&PRIVATE_WORDS[..3]) {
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

    /// Attributes and words in front of a member. Gives whether `private` is one of them.
    pub(in super::super) fn member_words(&mut self, mut hiding: Hiding) -> Hiding {
        loop {
            match self.tok.kind {
                T::AtSign if self.nth(1).is_word() => {
                    if self.property_wrapper() {
                        return hiding;
                    }
                    self.attribute();
                }
                T::Private if self.is_word_before(1) => self.private_word(&mut hiding),
                T::Ident => {
                    let next = self.nth_token(1);
                    if next.newline_before || !(next.kind.is_word() || next.kind == T::LParen) {
                        return hiding;
                    }
                    if self.word() == "pub" && next.kind == T::LParen {
                        self.pub_in();
                    } else if next.kind == T::LParen {
                        return hiding;
                    } else if self.word_in(PUBLIC_WORDS) {
                        let message = format!(
                            "a member needs no `{}`, because others see it anyway",
                            self.word()
                        );
                        self.drop_word("syntax.visibility", message, None);
                    } else if self.word_in(PRIVATE_WORDS) {
                        self.private_word(&mut hiding);
                    } else if !self.operator_word() && !self.empty_word(true) {
                        return hiding;
                    }
                }
                _ => return hiding,
            }
        }
    }

    fn is_word_before(&self, n: usize) -> bool {
        let next = self.nth_token(n);
        next.kind.is_word() && !next.newline_before
    }

    /// `private`, or a word for it from another language, in front of a member.
    fn private_word(&mut self, hiding: &mut Hiding) {
        let word = self.word();
        let is_ours = self.at(T::Private);
        match *hiding {
            Hiding::Open if is_ours => self.bump(),
            Hiding::Open => {
                // The others are seen in more places than one module.
                let is_same = word == "fileprivate";
                let status = match is_same {
                    true => FixStatus::Certain,
                    false => FixStatus::Likely,
                };
                let diagnostic = Diagnostic::error(
                    "syntax.visibility",
                    self.tok.span,
                    format!("a member that only its module knows is `private`, not `{word}`"),
                );
                self.report(diagnostic.fix(status, "write `private`", self.tok.span, "private"));
                self.bump();
            }
            Hiding::Private => {
                let message = match is_ours {
                    true => "`private` is written twice".to_owned(),
                    false => format!("`{word}` says what `private` says already"),
                };
                self.drop_word("syntax.visibility", message, None);
            }
            Hiding::Needless if matches!(self.nth(1), T::Property | T::Event) => {
                let what = match self.nth(1) {
                    T::Event => "an event",
                    _ => "a property",
                };
                let diagnostic = Diagnostic::error(
                    "syntax.visibility",
                    self.tok.span,
                    format!("{what} can't be `{word}`"),
                )
                .note("It is there for whoever uses the component. What others don't see is a `state` or `computed`.");
                self.without_word(diagnostic, FixStatus::Likely);
                return;
            }
            Hiding::Needless => {
                let message = format!("nothing here needs `{word}`: others can't see it anyway");
                self.drop_word("syntax.visibility", message, None);
                return;
            }
            Hiding::Public => {
                let message = format!("nothing here can be `{word}`");
                let note = "Whoever has it can use all of its members.";
                self.drop_meaning("syntax.visibility", message, Some(note));
                return;
            }
            Hiding::Impossible => {
                let diagnostic = Diagnostic::error(
                    "syntax.visibility",
                    self.tok.span,
                    format!("what belongs to a trait can't be `{word}`"),
                )
                .note("Whoever knows that a type has the trait can use all of it.");
                self.without_word(diagnostic, FixStatus::Likely);
                return;
            }
        }
        *hiding = Hiding::Private;
    }

    /// Reports the word at the parser, with the fix that removes it, and goes on behind it.
    fn without_word(&mut self, diagnostic: Diagnostic, status: FixStatus) {
        let end = self.nth_token(1).span.start;
        let edit = self.edit(self.tok.span.start, end, "");
        let title = format!("remove `{}`", self.word());
        self.report(diagnostic.fix_edits(status, title, vec![edit]));
        self.bump();
    }

    /// `private watch`, `private mount` and `private consume` in a service, behind `private`.
    #[cold]
    pub(in super::super) fn private_action(&mut self) {
        let word = self.prev.span;
        let edit = self.edit(word.start, self.tok.span.start, "");
        let message = format!(
            "`{}` needs no `private`, because it declares no member",
            self.word()
        );
        self.report(
            Diagnostic::error("syntax.visibility", word, message).fix_edits(
                FixStatus::Certain,
                "remove `private`",
                vec![edit],
            ),
        );
    }

    /// `static private func`, at `private`.
    #[cold]
    pub(in super::super) fn late_private(&mut self, modifiers: &mut Modifiers) {
        let span = self.tok.span;
        let Some(start) = modifiers.start.filter(|_| modifiers.hiding == Hiding::Open) else {
            return self.private_word(&mut modifiers.hiding);
        };
        let end = self.nth_token(1).span.start;
        let edits = vec![
            self.edit(start, start, "private "),
            self.edit(span.start, end, ""),
        ];
        self.report(
            Diagnostic::error(
                "syntax.modifier",
                span,
                "`private` stands in front of the other words",
            )
            .fix_edits(FixStatus::Certain, "move it there", edits),
        );
        self.bump();
        modifiers.hiding = Hiding::Private;
    }

    /// `private case a`, at `case`. Everybody who has a value of an enum can ask which case it is.
    #[cold]
    pub(in super::super) fn private_case(&mut self) {
        let word = self.prev.span;
        self.report(
            Diagnostic::error(
                "syntax.visibility",
                word,
                "a case can't be `private`",
            )
            .note("A `match` has to know all cases. A struct with a private field can hold the enum.")
            .fix_edits(
                FixStatus::Likely,
                "remove `private`",
                vec![self.edit(word.start, self.tok.span.start, "")],
            ),
        );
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
            "concept" => self.read_as(T::Trait),
            "val" | "constexpr" => self.read_as(T::Const),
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
                is_private: false,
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
            // `struct S(a: T) { … }`: the fields go into the braces that are there.
            let next = self.nth_token(1);
            let between = &self.text[self.tok.span.end as usize..next.span.start as usize];
            let (end, close) = if !self.at(T::LBrace) {
                (self.prev.span.end, "\n}")
            } else if next.newline_before {
                (self.tok.span.end, "")
            } else if next.kind == T::RBrace && between.trim().is_empty() {
                (next.span.start, "\n")
            } else {
                (self.tok.span.end, "\n ")
            };
            let edit = self.edit(from, end, format!(" {{\n  {}{close}", lines.join("\n  ")));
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
