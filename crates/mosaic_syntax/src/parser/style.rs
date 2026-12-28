//! Themes, templates and style rules.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::Parser;
use super::func::{Hiding, Modifiers};
use super::naming::Case;
use crate::ast::{ArgMode, Style, StyleKind, Template, Theme, ThemeEntry, ThemeToken};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `template T(p: X) for C { … }`
    pub(super) fn template(&mut self) -> Template {
        self.bump();
        let name = self.type_name("`template`", "template");
        self.no_type_params("a `template`");
        let params = self.optional_params();
        let target = if self.at(T::For) {
            self.bump();
            self.ty_next("`for`")
        } else if self.at(T::Colon) && self.same_line() {
            self.colon_for("a template names its component with `for`");
            self.ty_next("`for`")
        } else {
            self.expected("`for` and the component the template is for");
            self.missing_type()
        };
        Template {
            name,
            params,
            target,
            rules: self.style_block(),
        }
    }

    /// `{ set … use … when … { … } }`
    pub(super) fn style_block(&mut self) -> Vec<Style> {
        let mut rules = Vec::new();
        self.members("`set`, `use`, `when` or `}`", |p, open| {
            let start = p.tok.span.start;
            if let Some(kind) = p.style_rule(open) {
                rules.push(Style {
                    span: p.span_from(start),
                    kind,
                });
            }
        });
        rules
    }

    fn style_rule(&mut self, open: usize) -> Option<StyleKind> {
        let next = self.nth_token(1);
        let named = !next.newline_before && next.kind.is_name();
        Some(match self.tok.kind {
            T::Use if self.at_use_with_choice() => {
                let (cond, rules) = self.use_with_choice("; ");
                StyleKind::When { cond, rules }
            }
            T::Use if named => {
                self.bump();
                StyleKind::Use(self.use_rest())
            }
            T::Set if next.kind.is_word() && !next.newline_before => {
                self.bump();
                return Some(self.set_rest(open));
            }
            T::Set | T::Use => {
                let what = if self.at(T::Set) {
                    "a property after `set`"
                } else {
                    "a template after `use`"
                };
                self.bump();
                self.expected(what);
                return None;
            }
            T::When => {
                self.bump();
                if self.at(T::Colon) && self.same_line() {
                    self.state_colon();
                }
                self.when_rest()
            }
            T::If => {
                self.read_as(T::When);
                self.bump();
                self.when_rest()
            }
            T::On if named => {
                let start = self.tok.span.start;
                self.structural(|p| {
                    Diagnostic::error(
                        "syntax.handler",
                        p.tok.span,
                        "styles can't handle events; put `on` in the arguments of the view",
                    )
                });
                self.bump();
                self.handler(start);
                return None;
            }
            kind if kind.is_name() && matches!(next.kind, T::Colon | T::Eq) => {
                let name = self.tok.span;
                let mut edits = vec![self.edit(name.start, name.start, "set ")];
                let colon = next.kind == T::Colon && !next.newline_before;
                if colon {
                    edits.push(self.equals_for(name.end, next.span, self.nth_token(2).span));
                }
                let message = format!("a style sets a property with `set {} = …`", self.word());
                self.grouped(
                    open,
                    Diagnostic::error("syntax.set", name, message).fix_edits(
                        FixStatus::Certain,
                        "add `set`",
                        edits,
                    ),
                );
                return Some(self.set_value(open, colon));
            }
            _ => return None,
        })
    }

    /// `when :hover { … }`, after the selectors of CSS.
    #[cold]
    fn state_colon(&mut self) {
        let colon = self.tok.span;
        self.bump();
        let state = match self.word() {
            _ if !self.same_line() || self.nth(1) == T::Minus => "",
            "hover" => "hovered",
            "active" => "pressed",
            "focus" => "focused",
            _ => "",
        };
        let diagnostic = Diagnostic::error(
            "syntax.unexpected",
            colon,
            "a state has no `:` in front of it: `when hovered { … }`",
        );
        self.report(if state.is_empty() {
            diagnostic.fix(FixStatus::Certain, "remove it", colon, "")
        } else {
            let whole = colon.to(self.tok.span);
            diagnostic.fix(FixStatus::Certain, format!("write `{state}`"), whole, state)
        });
    }

    fn when_rest(&mut self) -> StyleKind {
        let cond = self.head(|p| p.expr_after("`when`"));
        StyleKind::When {
            cond,
            rules: self.style_block(),
        }
    }

    /// `p = raw e`
    fn set_rest(&mut self, open: usize) -> StyleKind {
        self.set_value(open, false)
    }

    /// The same. With `colon`, there is a `:` for the `=`, which is reported already.
    fn set_value(&mut self, open: usize, colon: bool) -> StyleKind {
        let name = if self.tok.kind.is_name() {
            self.ident()
        } else {
            self.reserved_name()
        };
        if colon {
            self.bump();
        } else if self.at(T::Colon) && self.same_line() {
            self.colon_equals(open, "styles are written `set name = value`");
        } else {
            self.expect(T::Eq);
        }
        let mode = self.arg_mode();
        if mode == ArgMode::Bind {
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.mode",
                    p.prev.span,
                    "a style can't bind; it only gives values",
                )
            });
        }
        let value = self.expr_after("`=`");
        StyleKind::Set {
            name,
            raw: mode == ArgMode::Raw,
            value,
        }
    }

    /// The change of a `:` between a name that ends at `name` and a value into `=`.
    fn equals_for(&self, name: u32, colon: Span, value: Span) -> Edit {
        let text = if value.start == colon.end {
            " = "
        } else {
            " ="
        };
        self.edit(name, colon.end, text)
    }

    /// `:` where `=` belongs, repeated in the braces at `open`.
    #[cold]
    pub(super) fn colon_equals(&mut self, open: usize, message: &str) {
        let span = self.tok.span;
        let edit = self.equals_for(self.prev.span.end, span, self.nth_token(1).span);
        self.grouped(
            open,
            Diagnostic::error("syntax.colon_equals", span, message).fix_edits(
                FixStatus::Certain,
                "write `=`",
                vec![edit],
            ),
        );
        self.bump();
    }

    /// `theme T: Base { … }`
    pub(super) fn theme(&mut self) -> Theme {
        self.bump();
        let name = self.type_name("`theme`", "theme");
        let base = self.eat(T::Colon).then(|| self.path());
        let mut entries = Vec::new();
        self.members(
            "a group of tokens such as `color { … }`, `use`, `func` or `}`",
            |p, open| {
                p.theme_entry(open, true, &mut entries);
            },
        );
        Theme {
            name,
            base,
            entries,
        }
    }

    fn theme_entry(&mut self, open: usize, outer: bool, out: &mut Vec<ThemeEntry>) {
        let docs = self.docs();
        let first = self.nth(1);
        let mut modifiers = Modifiers {
            hiding: Hiding::Public,
            ..Modifiers::default()
        };
        // A token or a group can be called `static`.
        if !matches!(first, T::Eq | T::Colon | T::LBrace) {
            modifiers = self.modifiers(modifiers);
        }
        let next = self.nth_token(1);
        let same_line = !next.newline_before;
        // `color: { … }`, as in JavaScript
        let is_object = outer
            && same_line
            && self.tok.kind.is_name()
            && matches!(next.kind, T::Eq | T::Colon)
            && self.nth(2) == T::LBrace
            && !self.nth_token(2).newline_before;
        let is_token =
            self.tok.kind.is_word() && matches!(next.kind, T::Eq | T::Colon) && !is_object;
        let is_group = self.tok.kind.is_name() && next.kind == T::LBrace || is_object;
        let is_use = self.at(T::Use) && same_line && next.kind.is_name();
        if modifiers.start.is_some() && (is_token || is_group || is_use) {
            self.odd_modifiers(false);
        }
        if is_token {
            if outer {
                let diagnostic = Diagnostic::error(
                    "syntax.misplaced",
                    self.tok.span,
                    "the tokens of a theme stand in a group such as `color { … }` or `space { … }`",
                );
                self.grouped(open, diagnostic);
            }
            out.push(ThemeEntry::Token(self.theme_token(docs, open)));
            self.eat(T::Comma);
            return;
        }
        if is_group {
            if !outer {
                self.report(Diagnostic::error(
                    "syntax.misplaced",
                    self.tok.span,
                    "a group of tokens can't hold another group",
                ));
            }
            let name = self.ident();
            self.declare(name, Case::Snake, "token group");
            if is_object {
                self.sign_of_group(open);
            }
            if !same_line {
                self.group_on_next_line();
            }
            let mut entries = Vec::new();
            self.members("a token such as `accent = …` or `}`", |p, open| {
                p.theme_entry(open, false, &mut entries);
            });
            out.push(ThemeEntry::Group(name, entries));
            return;
        }
        if is_use {
            if !outer {
                self.report(Diagnostic::error(
                    "syntax.misplaced",
                    self.tok.span,
                    "the templates of a theme are chosen directly in it, not in a group",
                ));
            }
            self.bump();
            let template = self.use_rest();
            let target = if self.expect(T::For) {
                self.ty_next("`for`")
            } else {
                self.missing_type()
            };
            out.push(ThemeEntry::Use(template, target));
            return;
        }
        self.member_words(Hiding::Public);
        let modifiers = self.modifiers(modifiers);
        self.foreign_func_word();
        if self.at(T::Func) {
            if !outer {
                self.structural(|p| {
                    Diagnostic::error(
                        "syntax.misplaced",
                        p.tok.span,
                        "the functions of a theme stand directly in it, not in a group",
                    )
                });
            }
            let func = self.func(docs, modifiers);
            self.need_body(&func);
            out.push(ThemeEntry::Func(func));
        } else if self.tok.kind.is_name()
            && (next.newline_before || matches!(next.kind, T::RBrace | T::Comma))
        {
            // `accent`, while typing.
            let name = self.ident();
            let binding = self.binding(name, &format!("`{}`", name.name));
            out.push(ThemeEntry::Token(ThemeToken {
                docs,
                name,
                ty: None,
                value: binding.value,
            }));
            self.eat(T::Comma);
        }
    }

    /// `color: { … }`, at the sign.
    #[cold]
    fn sign_of_group(&mut self, open: usize) {
        let sign = self.tok.span;
        let glued = self.nth_token(1).span.start == sign.end;
        let edit = self.edit(self.prev.span.end, sign.end, if glued { " " } else { "" });
        self.grouped(
            open,
            Diagnostic::error(
                "syntax.unexpected",
                sign,
                format!(
                    "nothing stands between the name of a group and its `{{`, so {} doesn't belong here",
                    self.found_text()
                ),
            )
            .fix_edits(FixStatus::Certain, "remove it", vec![edit]),
        );
        self.bump();
    }

    /// `color` with its `{` on the next line.
    #[cold]
    fn group_on_next_line(&mut self) {
        let brace = self.tok.span;
        let edit = self.edit(self.prev.span.end, brace.end, " {");
        self.report(
            Diagnostic::error(
                "syntax.brace_line",
                brace,
                "the `{` of a group goes on the same line as its name",
            )
            .fix_edits(FixStatus::Certain, "move it up", vec![edit]),
        );
    }

    /// `accent: Color = e`
    fn theme_token(&mut self, docs: Option<String>, open: usize) -> ThemeToken {
        let name = if self.tok.kind.is_name() {
            let name = self.ident();
            self.declare(name, Case::Snake, "token");
            name
        } else {
            self.reserved_name()
        };
        if self.at(T::Colon) && !self.typed_token() {
            self.colon_equals(open, "tokens are written `name = value`");
            let value = self.expr_after("`=`");
            return ThemeToken {
                docs,
                name,
                ty: None,
                value,
            };
        }
        let binding = self.binding(name, "a token");
        ThemeToken {
            docs,
            name,
            ty: binding.ty,
            value: binding.value,
        }
    }

    /// At `:` after the name of a token: true when a type follows, and not its value.
    fn typed_token(&self) -> bool {
        let first = self.nth_token(1);
        if first.newline_before || !super::expr::starts_operand(first.kind) {
            return true;
        }
        match self.scan_type(self.pos + 1, 0) {
            Some(end) => {
                let after = self.tokens[end];
                matches!(after.kind, T::Eq | T::Ge)
                    || (self.slice(first.span).starts_with(char::is_uppercase)
                        && (after.newline_before || after.kind == T::RBrace))
            }
            None => self.nth(1) == T::Eq,
        }
    }
}
