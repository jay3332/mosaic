//! Declarations at the top level, and what types and functions have in common.

use mosaic_base::Diagnostic;

use super::naming::Case;
use super::recover::is_closer;
use super::{Ctx, Parser};
use crate::ast::{
    Alias, Const, Context, Enum, Extend, Field, Func, FuncBody, Ident, Import, ImportName, Item,
    ItemKind, Param, StrLit, StrPart, Struct, Test, Trait, TypeMember,
};
use crate::ast::{Case as EnumCase, Expr, ExprKind, Number, NumberValue, Unit};
use crate::token::TokenKind as T;

/// Words before `func`, `type`, `component` and `computed`.
#[derive(Clone, Copy, Default)]
pub(super) struct Modifiers {
    pub(super) is_async: bool,
    pub(super) is_static: bool,
    pub(super) is_mutating: bool,
    pub(super) is_pure: bool,
    pub(super) is_intrinsic: bool,
    /// Where the first one starts.
    pub(super) start: Option<u32>,
}

impl Parser<'_> {
    /// Everything in a file.
    pub(super) fn items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        // Statements at the top level come in groups; one message is enough for each.
        let mut loose = false;
        while !self.at(T::Eof) {
            self.recovery.item = self.pos;
            self.ctx = Ctx::BLOCK;
            self.height = 0;
            if self.eat(T::Semi) {
                continue;
            }
            if is_closer(self.tok.kind) {
                if self.recovery.namespace_end.take_if(|end| *end == self.pos).is_some() {
                    self.bump();
                } else {
                    self.unexpected();
                }
                continue;
            }
            if self.at_loose_member() {
                self.loose_member();
                loose = false;
                continue;
            }
            let before = self.pos;
            if let Some(item) = self.item() {
                items.push(item);
                loose = false;
                self.end_item();
            } else if self.pos == before {
                self.loose_stmt(loose);
                loose = true;
            }
        }
        items
    }

    fn end_item(&mut self) {
        if self.tok.newline_before
            || matches!(self.tok.kind, T::Semi | T::Eof | T::RBrace)
            || self.starts_item()
        {
            return;
        }
        self.structural(|p| {
            Diagnostic::error(
                "syntax.unexpected",
                p.tok.span,
                format!(
                    "expected a new line after this declaration, but {}",
                    p.found()
                ),
            )
        });
        self.skip_line();
    }

    /// True at the first token of a declaration that only stands at the top level, or `func` and `const`.
    pub(super) fn starts_item(&self) -> bool {
        let next = self.nth_token(1);
        let name_follows = !next.newline_before && next.kind.is_name();
        match self.tok.kind {
            T::Import
            | T::Export
            | T::Const
            | T::Func
            | T::Struct
            | T::Enum
            | T::Trait
            | T::Extend => true,
            T::Async => next.kind == T::Func,
            T::Test | T::Kernel => name_follows || (next.kind == T::Str && !next.newline_before),
            T::Component
            | T::Template
            | T::Theme
            | T::Context
            | T::Service
            | T::Layout
            | T::Draw
            | T::Gesture
            | T::Platform
            | T::Extern
            | T::Explore
            | T::App
            | T::Type => name_follows,
            T::Intrinsic => {
                !next.newline_before && matches!(next.kind, T::Func | T::Type | T::Component)
            }
            T::Ident => name_follows && self.foreign_item_word(),
            _ => false,
        }
    }

    /// One declaration. `None` when there is none here, with nothing consumed, or when it was reported and
    /// stands for nothing.
    pub(super) fn item(&mut self) -> Option<Item> {
        let docs = self.docs();
        self.attributes();
        let start = self.tok.span.start;
        let mut exported = self.eat(T::Export);
        if self.at(T::Ident) {
            exported |= self.visibility(!exported);
        }
        let modifiers = self.modifiers(Modifiers::default());
        if let Some(component) = self.component_as_value(modifiers) {
            return Some(self.finish_item(start, exported, docs, ItemKind::Component(component)));
        }
        match self.tok.kind {
            T::Ident if self.word() == "from" && self.same_line_name(1) => {
                let import = self.python_import()?;
                return Some(self.finish_item(start, exported, docs, ItemKind::Import(import)));
            }
            T::Ident if matches!(self.word(), "namespace" | "module" | "package") && self.same_line_name(1) => {
                self.namespace();
                return None;
            }
            T::Ident => self.foreign_item(),
            T::Impl if self.same_line_name(1) || self.nth(1) == T::Lt => {
                let extend = self.rust_impl();
                return Some(self.finish_item(start, exported, docs, ItemKind::Extend(extend)));
            }
            T::Use if self.same_line_name(1) => self.rust_use(),
            T::Let | T::Var if self.nth(1).is_word() => {
                let word = self.tok;
                self.read_as(T::Const);
                if word.kind == T::Var
                    && let Some(diagnostic) = self.diagnostics.last_mut()
                {
                    diagnostic
                        .notes
                        .push("What changes is the `state` of a component or service.".to_owned());
                }
            }
            _ => {}
        }
        let kind = match self.item_kind(modifiers, exported) {
            Some(kind) => kind,
            None => {
                if exported || modifiers.start.is_some() {
                    self.expected("a declaration");
                    if !self.starts_item() {
                        self.skip_line();
                    }
                }
                return None;
            }
        };
        Some(self.finish_item(start, exported, docs, kind))
    }

    fn finish_item(
        &self,
        start: u32,
        exported: bool,
        docs: Option<String>,
        kind: ItemKind,
    ) -> Item {
        Item {
            exported,
            docs,
            span: self.span_from(start),
            kind,
        }
    }

    fn item_kind(&mut self, modifiers: Modifiers, exported: bool) -> Option<ItemKind> {
        let same_line = !self.nth_token(1).newline_before;
        // Contextual words are names when an operator follows, as in `app.run()`.
        let declares = same_line && self.nth(1).is_word();
        Some(match self.tok.kind {
            T::Import => ItemKind::Import(self.import()?),
            T::Const => ItemKind::Const(self.constant()),
            T::Func => {
                let func = self.func(None, modifiers);
                self.need_body(&func);
                self.no_receiver(&func);
                ItemKind::Func(func)
            }
            T::Struct => {
                if self.struct_view() {
                    ItemKind::Component(self.component(false))
                } else {
                    ItemKind::Struct(self.structure())
                }
            }
            T::Enum => ItemKind::Enum(self.enumeration()),
            T::Trait => ItemKind::Trait(self.trait_item()),
            T::Extend => ItemKind::Extend(self.extend()),
            T::Type if modifiers.is_intrinsic => {
                self.bump();
                self.naming.off = true;
                let name = self.type_name("`type`", "type");
                self.naming.off = false;
                ItemKind::IntrinsicType(name, self.generics())
            }
            T::Component if declares || exported || modifiers.is_intrinsic => {
                ItemKind::Component(self.component(modifiers.is_intrinsic))
            }
            T::Type if self.at_object_type() => ItemKind::Struct(self.structure()),
            T::Type if declares || exported => ItemKind::Alias(self.alias()),
            T::Template if declares || exported => ItemKind::Template(self.template()),
            T::Theme if declares || exported => ItemKind::Theme(self.theme()),
            T::Context if declares || exported => ItemKind::Context(self.context()),
            T::Service if declares || exported => ItemKind::Service(self.service()),
            T::Layout if declares || exported => ItemKind::Layout(self.primitive("layout")),
            T::Draw if declares || exported => ItemKind::Draw(self.primitive("draw")),
            T::Gesture if declares || exported => ItemKind::Gesture(self.gesture()),
            T::Platform if declares || exported => ItemKind::Platform(self.platform()),
            T::Extern if declares || exported => ItemKind::Extern(self.external()),
            T::Kernel if declares || exported => ItemKind::Kernel(self.kernel()),
            T::Test
                if declares
                    || (same_line && matches!(self.nth(1), T::Str | T::StrStart | T::LBrace)) =>
            {
                ItemKind::Test(self.test())
            }
            T::Explore if declares => ItemKind::Explore(self.explore()),
            T::App if declares || self.nth(1) == T::LBrace => ItemKind::App(self.app()),
            // `component` alone, while someone is typing.
            T::Component
            | T::Theme
            | T::Template
            | T::Service
            | T::Gesture
            | T::Layout
            | T::Draw
            | T::Platform
            | T::Kernel
            | T::Test
            | T::App
            | T::Explore
            | T::Context
            | T::Type
                if self.nth_token(1).newline_before
                    || self.nth(1) == T::Eof
                    || self.nth(1) == T::LBrace =>
            {
                let word = self.tok.kind.describe();
                self.bump();
                self.expected(&format!("a name after {word}"));
                if self.at(T::LBrace) {
                    self.skip_one();
                }
                return None;
            }
            _ => return None,
        })
    }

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
                T::Mutating => &mut found.is_mutating,
                T::Pure => &mut found.is_pure,
                T::Intrinsic => &mut found.is_intrinsic,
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

    // Names.

    /// The name after `after`, which must be on the same line.
    pub(super) fn name(&mut self, after: &str, case: Case, what: &'static str) -> Ident {
        if self.same_line() {
            if self.tok.kind.is_name() {
                let name = self.ident();
                self.declare(name, case, what);
                return name;
            }
            if self.tok.kind.is_keyword() {
                return self.reserved_name();
            }
        }
        self.expected(&format!("a name after {after}"));
        self.missing_ident()
    }

    pub(super) fn type_name(&mut self, after: &str, what: &'static str) -> Ident {
        self.name(after, Case::Upper, what)
    }

    /// A string without interpolation.
    pub(super) fn str_lit(&mut self, what: &str) -> StrLit {
        if !matches!(self.tok.kind, T::Str | T::StrStart) {
            self.expected(what);
            return StrLit {
                value: String::new(),
                span: self.missing(),
            };
        }
        let string = self.beside(Self::string);
        let mut value = String::new();
        let mut plain = true;
        if let ExprKind::Str(parts) = string.kind {
            for part in parts {
                match part {
                    StrPart::Text(text) => value.push_str(&text),
                    StrPart::Expr(_) => plain = false,
                }
            }
        }
        if !plain {
            self.report(
                Diagnostic::error(
                    "syntax.interpolation",
                    string.span,
                    format!("{what} can't hold values that change"),
                )
                .note("Write `\\$` for a plain `$`."),
            );
        }
        StrLit {
            value,
            span: string.span,
        }
    }

    // Members of anything in braces.

    /// `{ … }` holding what `member` reads, on separate lines or side by side.
    pub(super) fn members(&mut self, what: &str, mut member: impl FnMut(&mut Self, usize)) {
        if !self.at(T::LBrace) {
            if self.at(T::Colon) && self.same_line() && self.nth_token(1).newline_before {
                // `class A:` and indented lines, from Python.
                let base = self.colon_opens();
                self.deeper(|p| {
                    while p.in_colon_block(base, false) {
                        let before = p.pos;
                        p.beside(|p| member(p, before));
                        if p.pos == before {
                            p.expected(what);
                            p.skip_one();
                            p.skip_line();
                        }
                    }
                });
                self.colon_closes(base, false);
                return;
            }
            self.expected("`{`");
            return;
        }
        let open = self.pos;
        self.deeper(|p| {
            p.bump();
            let outer = std::mem::replace(&mut p.ctx, Ctx::BLOCK);
            while !p.block_ends(open) {
                if p.eat(T::Semi) {
                    continue;
                }
                if p.at(T::Comma) {
                    p.odd_comma(
                        open,
                        "declarations are separated by line breaks, not commas",
                    );
                    continue;
                }
                let before = p.pos;
                p.beside(|p| member(p, open));
                if p.pos == before {
                    p.expected(what);
                    p.skip_one();
                    p.skip_line();
                }
            }
            p.ctx = outer;
        });
    }

    // Items.

    /// `import a.b.{C, D as E}`
    fn import(&mut self) -> Option<Import> {
        let start = self.tok.span;
        self.bump();
        if self.same_line()
            && (matches!(self.tok.kind, T::LBrace | T::Star | T::Str) || self.js_import())
        {
            return self.foreign_import(start.start);
        }
        let mut path = Vec::new();
        if self.tok.kind.is_name() && self.same_line() {
            path.push(self.ident());
        } else {
            self.expected("the name of a module after `import`");
            return Some(Import { path, names: None });
        }
        let mut names = None;
        loop {
            match self.tok.kind {
                T::Dot => {
                    self.bump();
                    if self.at(T::LBrace) {
                        names = Some(self.import_names());
                        break;
                    }
                    if self.at(T::Star) && self.same_line() {
                        self.import_all();
                        break;
                    }
                    path.push(self.member_name());
                }
                T::Slash | T::Colon if self.same_line() && self.nth(1) != T::Str => {
                    self.odd_import_separator();
                    if self.at(T::LBrace) {
                        names = Some(self.import_names());
                        break;
                    }
                    if self.tok.kind.is_name() {
                        path.push(self.ident());
                    }
                }
                _ => break,
            }
        }
        if names.is_none()
            && path.len() > 1
            && let Some(last) = path.last().copied()
            && self.slice(last.span).starts_with(char::is_uppercase)
        {
            path.pop();
            self.import_name_in_path(last);
            names = Some(vec![ImportName {
                name: last,
                alias: None,
            }]);
        }
        if self.at(T::As) && self.same_line() {
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.import",
                    p.tok.span,
                    "only names in braces can be renamed: `import a.b.{C as D}`",
                )
            });
            self.skip_line();
        }
        Some(Import { path, names })
    }

    pub(super) fn import_names(&mut self) -> Vec<ImportName> {
        self.list("a name", |p| {
            if !p.tok.kind.is_name() {
                return None;
            }
            let name = p.ident();
            let alias = if p.at(T::As) {
                p.bump();
                if p.tok.kind.is_name() {
                    Some(p.ident())
                } else {
                    p.expected("a name after `as`");
                    None
                }
            } else {
                None
            };
            Some(ImportName { name, alias })
        })
    }

    /// `const name: T = e`
    pub(super) fn constant(&mut self) -> Const {
        let word = self.tok.kind.describe();
        self.bump();
        let name = self.name(word, Case::Snake, "constant");
        self.binding(name, word)
    }

    /// What follows the name of a constant, state or computed value: `: T = e`.
    pub(super) fn binding(&mut self, name: Ident, word: &str) -> Const {
        let ty = if self.at(T::Colon) && self.nth(1) != T::Eq {
            self.bump();
            Some(self.beside(|p| p.ty_after("`:`")))
        } else {
            if self.at(T::Colon) {
                self.walrus();
            }
            None
        };
        let value = if self.eat(T::Eq) {
            self.beside(|p| p.expr_after("`=`"))
        } else {
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.missing_value",
                    p.here(),
                    if name.name.is_empty() {
                        format!("expected a name and `= …` after {word}")
                    } else {
                        format!("{word} needs a value: `{} = …`", name.name)
                    },
                )
            });
            self.missing_expr()
        };
        Const { name, ty, value }
    }

    /// `type A<T> = B where e`
    fn alias(&mut self) -> Alias {
        self.bump();
        let name = self.type_name("`type`", "type");
        let generics = self.generics();
        let ty = if self.expect(T::Eq) {
            Some(self.ty_after("`=`"))
        } else {
            None
        };
        let condition = (self.at(T::Where)).then(|| {
            self.bump();
            self.beside(|p| p.expr_after("`where`"))
        });
        Alias {
            name,
            generics,
            ty,
            condition,
        }
    }

    /// `struct S<T> { … }`
    pub(super) fn structure(&mut self) -> Struct {
        let word = self.tok;
        self.bump();
        let name = self.type_name("`struct`", "struct");
        let generics = self.generics();
        if word.kind == T::Type {
            self.object_type(word.span);
        }
        let mut fields = Vec::new();
        let mut members = Vec::new();
        if self.at(T::LParen) && self.same_line() {
            self.fields_in_parens(&mut fields);
            if !self.at(T::LBrace) {
                return Struct {
                    name,
                    generics,
                    fields,
                    members,
                };
            }
        }
        self.conformance(name);
        self.members("a field, a function or `}`", |p, _| {
            let docs = p.docs();
            p.member_words();
            let labeled = match p.nth(1) {
                T::Colon => true,
                T::Question => p.nth(2) == T::Colon,
                _ => false,
            };
            if p.tok.kind.is_word() && labeled {
                fields.extend(p.field(docs));
            } else if matches!(p.tok.kind, T::Let | T::Var) && p.nth(1).is_word() {
                p.drop_field_word();
                fields.extend(p.field(docs));
            } else if let Some(member) = p.type_member(docs) {
                members.push(member);
            } else if p.at_type_then_name() {
                fields.push(p.misordered_field());
            }
        });
        Struct {
            name,
            generics,
            fields,
            members,
        }
    }

    /// True when the token `n` after the current one is a name on the same line.
    pub(super) fn same_line_name(&self, n: usize) -> bool {
        let next = self.nth_token(n);
        next.kind.is_name() && !next.newline_before
    }

    /// `name: T = e`
    fn field(&mut self, docs: Option<String>) -> Option<Field> {
        let name = if self.tok.kind.is_name() {
            let name = self.ident();
            self.declare(name, Case::Snake, "field");
            name
        } else {
            self.reserved_name()
        };
        let optional = self.question_before_colon();
        self.expect(T::Colon);
        let mut ty = self.beside(|p| p.ty_after("`:`"));
        if optional {
            ty = crate::ast::Type {
                span: ty.span,
                kind: crate::ast::TypeKind::Optional(Box::new(ty)),
            };
        }
        let default = self
            .eat(T::Eq)
            .then(|| self.beside(|p| p.expr_after("`=`")));
        Some(Field {
            docs,
            name,
            ty,
            default,
        })
    }

    /// A constant, computed value or function in a type or `extend`.
    pub(super) fn type_member(&mut self, docs: Option<String>) -> Option<TypeMember> {
        let modifiers = self.modifiers(Modifiers::default());
        if self.at(T::Ident) {
            self.foreign_func_word();
        }
        match self.tok.kind {
            T::Func => {
                let func = self.func(docs, modifiers);
                self.need_body(&func);
                Some(TypeMember::Func(func))
            }
            T::Const => Some(TypeMember::Const(docs, self.constant())),
            T::Computed if self.nth(1).is_word() => {
                self.bump();
                let name = self.name("`computed`", Case::Snake, "computed value");
                let ty = self
                    .eat(T::Colon)
                    .then(|| self.beside(|p| p.ty_after("`:`")));
                let value = if modifiers.is_intrinsic && !self.at(T::Eq) {
                    None
                } else if self.expect(T::Eq) {
                    Some(self.beside(|p| p.expr_after("`=`")))
                } else {
                    None
                };
                let ty = ty.unwrap_or_else(|| {
                    self.untyped("a computed value of a type", name, value.as_ref());
                    crate::ast::Type {
                        span: name.span.at_end(),
                        kind: crate::ast::TypeKind::Error,
                    }
                });
                Some(TypeMember::Computed {
                    docs,
                    is_intrinsic: modifiers.is_intrinsic,
                    name,
                    ty,
                    value,
                })
            }
            _ => {
                if modifiers.start.is_some() {
                    self.expected("`func`");
                    self.skip_line();
                }
                None
            }
        }
    }

    /// `enum E<T> { … }`
    fn enumeration(&mut self) -> Enum {
        self.bump();
        self.enum_class();
        let name = self.type_name("`enum`", "enum");
        let generics = self.generics();
        self.conformance(name);
        let mut cases = Vec::new();
        let mut members = Vec::new();
        self.members("`case`, a function or `}`", |p, open| {
            let docs = p.docs();
            if p.at(T::Case) {
                p.bump();
                let name = p.name("`case`", Case::Snake, "case");
                cases.push(p.enum_case(docs, name));
                // `case a, b`, from Swift.
                while p.at(T::Comma) && p.nth(1).is_name() {
                    p.several_cases(open);
                    let name = p.ident();
                    p.declare(name, Case::Snake, "case");
                    cases.push(p.enum_case(None, name));
                }
                return;
            }
            p.member_words();
            if let Some(member) = p.type_member(docs.clone()) {
                members.push(member);
            } else if p.tok.kind.is_name() && !matches!(p.nth(1), T::Colon | T::Dot) {
                p.missing_case_word(open);
                let name = p.ident();
                p.declare(name, Case::Snake, "case");
                cases.push(p.enum_case(docs, name));
                if p.at(T::Comma) {
                    p.comma_after_case(open);
                }
            }
        });
        Enum {
            name,
            generics,
            cases,
            members,
        }
    }

    /// The payload of a case, after its name.
    fn enum_case(&mut self, docs: Option<String>, name: Ident) -> EnumCase {
        let mut payload = Vec::new();
        if self.at(T::LParen) && self.same_line() {
            payload = self.list("a type", |p| {
                let label = if p.tok.kind.is_word() && p.nth(1) == T::Colon {
                    let label = if p.tok.kind.is_name() {
                        let label = p.ident();
                        p.declare(label, Case::Snake, "payload");
                        label
                    } else {
                        p.reserved_name()
                    };
                    p.bump();
                    Some(label)
                } else {
                    None
                };
                if label.is_none() && !p.starts_type() {
                    return None;
                }
                Some((label, p.ty_after("`:`")))
            });
        } else if self.at(T::LBrace) && self.same_line() {
            payload = self.braces_payload();
        }
        if self.at(T::Eq) && self.same_line() {
            self.raw_value();
        }
        EnumCase {
            docs,
            name,
            payload,
        }
    }

    /// `trait T { … }`
    fn trait_item(&mut self) -> Trait {
        self.bump();
        let name = self.type_name("`trait`", "trait");
        let generics = self.generics();
        self.conformance(name);
        let mut funcs = Vec::new();
        self.members("`func` or `}`", |p, _| {
            let docs = p.docs();
            p.member_words();
            let modifiers = p.modifiers(Modifiers::default());
            if p.at(T::Ident) {
                p.foreign_func_word();
            }
            if p.at(T::Func) {
                funcs.push(p.func(docs, modifiers));
            } else if modifiers.start.is_some() {
                p.expected("`func`");
                p.skip_line();
            } else if p.tok.kind.is_name() {
                p.trait_member(&mut funcs, docs);
            }
        });
        Trait {
            name,
            generics,
            funcs,
        }
    }

    /// `extend<T> S: Trait { … }`
    pub(super) fn extend(&mut self) -> Extend {
        self.bump();
        let generics = self.generics();
        let ty = self.ty_after("`extend`");
        let implements = self.implemented_trait();
        self.extend_body(generics, ty, implements)
    }

    pub(super) fn extend_body(
        &mut self,
        generics: Vec<crate::ast::Generic>,
        ty: crate::ast::Type,
        implements: Option<crate::ast::Type>,
    ) -> Extend {
        let mut members = Vec::new();
        self.members("`func`, `const`, `computed` or `}`", |p, _| {
            let docs = p.docs();
            p.member_words();
            members.extend(p.type_member(docs));
        });
        Extend {
            generics,
            ty,
            implements,
            members,
        }
    }

    /// `context c: T = e`
    fn context(&mut self) -> Context {
        self.bump();
        let name = self.name("`context`", Case::Snake, "context");
        let binding = self.binding(name, "`context`");
        let ty = binding.ty.unwrap_or_else(|| {
            self.untyped("a context", name, Some(&binding.value));
            crate::ast::Type {
                span: name.span.at_end(),
                kind: crate::ast::TypeKind::Error,
            }
        });
        Context {
            name,
            ty,
            default: binding.value,
        }
    }

    /// `test "name" { … }`
    fn test(&mut self) -> Test {
        self.bump();
        let name = if self.tok.kind.is_name() && self.nth(1) == T::LBrace {
            self.unquoted_test()
        } else {
            self.str_lit("the name of the test in quotes")
        };
        Test {
            name,
            body: self.beside(Self::block),
        }
    }

    // Functions.

    /// `func f<T>(x: T) -> U needs { a } { … }`, at a modifier or `func`.
    pub(super) fn func(&mut self, docs: Option<String>, modifiers: Modifiers) -> Func {
        let modifiers = self.modifiers(modifiers);
        let start = modifiers.start.unwrap_or(self.tok.span.start);
        self.expect(T::Func);
        self.func_after_word(docs, modifiers, start)
    }

    /// A function after `func`.
    pub(super) fn func_after_word(
        &mut self,
        docs: Option<String>,
        modifiers: Modifiers,
        start: u32,
    ) -> Func {
        let name = if self.tok.kind.is_word() && self.same_line() {
            // After `func` every word is a name: `func is(key: NamedKey)` is called `k.is(.enter)`.
            let name = self.ident();
            self.declare(name, Case::Snake, "function");
            name
        } else {
            self.expected("a name after `func`");
            self.missing_ident()
        };
        let generics = self.generics();
        let params = if self.at(T::LParen) && self.same_line() {
            self.params()
        } else {
            if !name.name.is_empty() {
                self.missing_params();
            }
            Vec::new()
        };
        let mut needs = if self.at(T::Needs) {
            self.needs()
        } else {
            Vec::new()
        };
        if self.at(T::Ident) {
            self.throws();
        }
        if self.at(T::Colon) && self.same_line() && !self.at_python_body() {
            self.colon_result();
        }
        let ret = if self.eat(T::Arrow) {
            Some(self.beside(|p| p.ty_after("`->`")))
        } else {
            None
        };
        if self.at(T::Needs) {
            needs.extend(self.needs());
        }
        let body = match self.tok.kind {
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
        Func {
            docs,
            span: self.span_from(start),
            is_async: modifiers.is_async,
            is_static: modifiers.is_static,
            is_mutating: modifiers.is_mutating,
            is_pure: modifiers.is_pure,
            is_intrinsic: modifiers.is_intrinsic,
            name,
            generics,
            params,
            ret,
            needs,
            body,
        }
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

    /// `name: T = e`, `out name: T`. The type is missing when it was not written.
    pub(super) fn param(&mut self) -> Option<Param> {
        let is_out = self.at(T::Out) && self.nth(1).is_name();
        if is_out {
            self.bump();
        }
        if self.odd_param_start() {
            return None;
        }
        if self.at_type_then_name() {
            return Some(self.misordered_param(is_out));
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
        Some(self.param_rest(is_out, name))
    }

    /// What follows the name of a parameter or property.
    pub(super) fn param_rest(&mut self, is_out: bool, name: Ident) -> Param {
        let optional = self.question_before_colon();
        let mut ty = self
            .eat(T::Colon)
            .then(|| self.beside(|p| p.ty_after("`:`")));
        if optional && let Some(inner) = ty.take() {
            ty = Some(crate::ast::Type {
                span: inner.span,
                kind: crate::ast::TypeKind::Optional(Box::new(inner)),
            });
        }
        let default = self
            .eat(T::Eq)
            .then(|| self.beside(|p| p.expr_after("`=`")));
        Param {
            is_out,
            name,
            ty,
            default,
        }
    }

    /// Reports that what declares `name` needs its type, and suggests that of `value` when it is a literal.
    #[cold]
    pub(super) fn untyped(&mut self, what: &str, name: Ident, value: Option<&Expr>) {
        if name.name.is_empty() || value.is_some_and(|v| matches!(v.kind, ExprKind::Error)) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.missing_type",
            name.span,
            format!("{what} needs its type: `{}: T`", name.name),
        );
        if let Some(ty) = value.and_then(literal_type) {
            diagnostic = diagnostic.fix(
                mosaic_base::FixStatus::Likely,
                format!("add `: {ty}`"),
                name.span.at_end(),
                format!(": {ty}"),
            );
        }
        self.report(diagnostic);
    }

    // Statements at the top level.

    /// Something that belongs in a function or component. `again` when the previous one was reported.
    fn loose_stmt(&mut self, again: bool) {
        let first = self.tok;
        let view = self.word().starts_with(char::is_uppercase)
            || matches!(first.kind, T::Str | T::StrStart);
        let before = self.pos;
        let known = self.diagnostics.len();
        let stmt = self.stmt_line();
        if self.pos == before {
            self.unexpected();
            return;
        }
        // What went wrong inside says enough.
        if again || self.diagnostics.len() > known || stmt.is_none() {
            return;
        }
        let word = self.slice(first.span);
        self.report(if view {
            Diagnostic::error(
                "syntax.misplaced",
                first.span,
                "views belong in a component",
            )
            .note("For example `component App { Text(\"Hi\") }`.")
        } else if first.kind == T::Ident && self.tokens[before + 1].kind.is_word() {
            Diagnostic::error(
                "syntax.expected",
                first.span,
                format!("expected a declaration such as `component` or `func`, but found `{word}`"),
            )
        } else {
            Diagnostic::error(
                "syntax.misplaced",
                first.span,
                "statements belong in a function, test or event handler",
            )
        });
    }
}

/// The type of a literal, for fixes.
fn literal_type(expr: &Expr) -> Option<&'static str> {
    Some(match &expr.kind {
        ExprKind::Number(Number { value, unit }) => match unit {
            None => match value {
                NumberValue::Int(_) => "int",
                NumberValue::Float(_) => "float",
            },
            Some(Unit::Px) => "px",
            Some(Unit::Fr) => "fr",
            Some(Unit::Deg) => "deg",
            Some(Unit::Ms | Unit::S | Unit::Min | Unit::H) => "Duration",
            Some(Unit::Percent | Unit::Times) => "Ratio",
            Some(Unit::Kb | Unit::Mb) => "ByteSize",
        },
        ExprKind::Str(_) => "string",
        ExprKind::Bool(_) => "bool",
        ExprKind::Char(_) => "char",
        ExprKind::Color(_) => "Color",
        _ => return None,
    })
}
