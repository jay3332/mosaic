//! Declarations at the top level, and what those with braces have in common.

use mosaic_base::{Diagnostic, FixStatus, Severity, Span};

use super::func::Modifiers;
use super::naming::Case;
use super::recover::is_closer;
use super::{Ctx, Parser};
use crate::ast::{
    Alias, BinaryOp, Block, Const, Context, Expr, ExprKind, Ident, Import, ImportName, Item,
    ItemKind, Number, NumberValue, StmtKind, StrLit, StrPart, Test, Type, UnaryOp, Unit,
};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// Everything in a file.
    pub(super) fn items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        // Statements at the top level come in groups; one message is enough for each.
        let mut loose = false;
        // After members that belong to nothing.
        let mut body = false;
        while !self.at(T::Eof) {
            self.recovery.item = self.pos;
            self.ctx = Ctx::BLOCK;
            self.height = 0;
            if self.eat(T::Semi) {
                continue;
            }
            if is_closer(self.tok.kind) {
                self.stray_brace();
                let ends = |end: &mut usize| *end == self.pos;
                let of_namespace = self.recovery.namespace_end.take_if(ends).is_some();
                if of_namespace || std::mem::take(&mut body) && self.at(T::RBrace) {
                    self.bump();
                } else {
                    self.unexpected();
                }
                continue;
            }
            let start = self.tok.span.start;
            let annotations = self.annotations();
            if annotations.is_some() && self.at(T::Eof) {
                self.expected("a declaration");
                break;
            }
            if self.at_loose_member() {
                self.loose_member(body);
                (body, loose) = (true, true);
                continue;
            }
            let before = self.pos;
            // The next declaration ends such a list.
            let is_in_list = std::mem::take(&mut self.recovery.is_in_list);
            if let Some(mut item) = self.item() {
                self.annotated(annotations);
                if annotations.is_some() {
                    self.annotated_import(&item);
                    item.span.start = start;
                }
                items.push(item);
                self.end_item();
                (body, loose) = (false, self.recovery.is_in_list);
            } else if self.pos == before {
                self.recovery.is_in_list = is_in_list;
                self.loose_stmt(loose);
                loose = true;
            }
        }
        items
    }

    /// Imports are sorted, and those of one module are joined, so nothing can stand in front of one.
    #[cold]
    fn annotated_import(&mut self, item: &Item) {
        if let (ItemKind::Import(_), Some(last)) = (&item.kind, self.annotations.last()) {
            let gap = last.span.to(item.span.at_start());
            let message = "nothing can stand in front of an `import`";
            self.report(
                Diagnostic::error("annotation.place", last.span, message)
                    .note("`mosaic fmt` sorts the imports, and joins those of one module.")
                    .fix(FixStatus::Likely, "remove it", gap, ""),
            );
        }
    }

    fn end_item(&mut self) {
        if self.tok.newline_before
            || matches!(self.tok.kind, T::Semi | T::Eof | T::RBrace)
            || self.starts_item()
            || self.at_func()
            || self.at(T::AtSign) && self.is_annotation()
        {
            return;
        }
        if self.at(T::Comma) && self.thousands() {
            return self.end_item();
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
        self.recovery.is_in_list = matches!(self.tok.kind, T::Comma | T::Colon);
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
            T::Test | T::Kernel | T::Extern => {
                name_follows || (next.kind == T::Str && !next.newline_before)
            }
            T::Component
            | T::Template
            | T::Theme
            | T::Context
            | T::Service
            | T::Layout
            | T::Draw
            | T::Gesture
            | T::Platform
            | T::Explore
            | T::App
            | T::Type => name_follows,
            T::Intrinsic => {
                !next.newline_before && matches!(next.kind, T::Func | T::Type | T::Component)
            }
            T::Ident => name_follows && self.foreign_item_word(),
            // `private in xs` is about a variable.
            T::Private => {
                next.kind.is_word() && !matches!(next.kind, T::In | T::Is) && !next.newline_before
            }
            _ => false,
        }
    }

    /// One declaration. `None` when there is none here, with nothing consumed, or when it was reported and
    /// stands for nothing.
    pub(super) fn item(&mut self) -> Option<Item> {
        let docs = self.docs();
        self.attributes();
        let start = self.tok.span.start;
        let word = self.tok;
        let mut exported = self.eat(T::Export);
        if matches!(self.tok.kind, T::Ident | T::Private) {
            exported |= self.visibility(!exported);
        }
        let modifiers = self.modifiers(Modifiers::default());
        if modifiers.start.is_some()
            && !matches!(self.tok.kind, T::Func | T::Ident)
            && self.starts_item()
        {
            self.odd_modifiers(matches!(self.tok.kind, T::Type | T::Component));
        }
        if let Some(component) = self.component_as_value(modifiers) {
            return Some(self.finish_item(start, exported, docs, ItemKind::Component(component)));
        }
        match self.tok.kind {
            T::Ident if self.word() == "from" && self.same_line_name(1) => {
                let import = self.python_import()?;
                return Some(self.finish_item(start, exported, docs, ItemKind::Import(import)));
            }
            T::Ident
                if matches!(self.word(), "namespace" | "module" | "package")
                    && self.same_line_name(1) =>
            {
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
                self.read_as_const();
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
        if exported
            && word.kind == T::Export
            && let Some(what) = match kind {
                ItemKind::Import(_) => Some("import"),
                ItemKind::Test(_) => Some("test"),
                ItemKind::Explore(_) => Some("explore"),
                ItemKind::App(_) => Some("app"),
                _ => None,
            }
        {
            self.odd_export(word.span, what);
            exported = false;
        }
        Some(self.finish_item(start, exported, docs, kind))
    }

    /// `export import a`
    #[cold]
    fn odd_export(&mut self, word: Span, what: &str) {
        let after = &self.text[word.end as usize..];
        let space = after.len() - after.trim_start_matches([' ', '\t']).len();
        let edit = self.edit(word.start, word.end + space as u32, "");
        let mut diagnostic = Diagnostic::error(
            "syntax.modifier",
            word,
            format!("`{what}` can't be exported"),
        );
        let mut status = FixStatus::Certain;
        if what == "import" {
            diagnostic =
                diagnostic.note("Other modules import the names from where they are declared.");
            // Some may import them from here.
            status = FixStatus::Likely;
        }
        self.report(diagnostic.fix_edits(status, "remove `export`", vec![edit]));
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
            T::Extern if declares || exported || same_line && self.nth(1) == T::Str => {
                ItemKind::Extern(self.external())
            }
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
                        let annotations = p.annotations();
                        let before = p.pos;
                        p.beside(|p| member(p, before));
                        p.annotated(annotations);
                        if p.pos == before {
                            p.no_member(what);
                            p.skip_one();
                            p.skip_line();
                        }
                    }
                });
                self.colon_closes(base, false);
                return;
            }
            self.no_brace("`{`", |p| {
                let annotations = p.annotations();
                let before = p.pos;
                p.beside(|p| member(p, before));
                p.annotated(annotations);
                if p.pos == before {
                    p.no_member(what);
                    p.skip_one();
                    p.skip_line();
                }
            });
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
                    p.odd_comma(open);
                    continue;
                }
                let annotations = p.annotations();
                let before = p.pos;
                p.beside(|p| member(p, open));
                p.annotated(annotations);
                if p.pos == before {
                    p.no_member(what);
                    p.skip_one();
                    if p.tok.newline_before {
                        // The next line can be right.
                        p.hush();
                    } else {
                        p.skip_line();
                    }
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
                    path.push(self.path_part());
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
        if self.at(T::Comma) && self.same_line() {
            self.several_imports();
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

    /// `let x = 1` or `var x = 1` where only a `const` can be, at `let` or `var`.
    #[cold]
    pub(super) fn read_as_const(&mut self) {
        let word = self.tok.kind;
        self.read_as(T::Const);
        if word == T::Var
            && let Some(diagnostic) = self.diagnostics.last_mut()
        {
            let note = "What changes is the `state` of a component or service.";
            diagnostic.notes.push(note.to_owned());
            for fix in &mut diagnostic.fixes {
                fix.status = FixStatus::Likely;
            }
        }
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
        let ty = self.type_note();
        self.initial(name, ty, word)
    }

    /// `: T`, if it is there.
    pub(super) fn type_note(&mut self) -> Option<Type> {
        if self.at(T::Colon) && self.nth(1) != T::Eq {
            self.bump();
            return Some(self.beside(|p| p.ty_after("`:`")));
        }
        if self.at(T::Colon) {
            self.walrus();
        }
        None
    }

    /// `= e` after a name and its type.
    pub(super) fn initial(&mut self, name: Ident, ty: Option<Type>, word: &str) -> Const {
        let value = if self.eat(T::Eq) {
            self.beside(|p| p.expr_after("`=`"))
        } else if !name.name.is_empty() && self.arrow_for_equals(word) {
            self.beside(|p| p.expr_after("`=`"))
        } else if self.at(T::LBrace) && !name.name.is_empty() {
            self.block_after(name, word)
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

    /// Takes the `=>` in `computed double: int => x * 2`, where a `=` belongs.
    pub(super) fn arrow_for_equals(&mut self, word: &str) -> bool {
        if !(self.at(T::FatArrow) && self.same_line()) {
            return false;
        }
        let arrow = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.missing_value",
                arrow,
                format!("the value of {word} stands after `=`"),
            )
            .fix(FixStatus::Certain, "write `=`", arrow, "="),
        );
        self.bump();
        true
    }

    /// `type A<T> = B where e`
    fn alias(&mut self) -> Alias {
        self.bump();
        let name = self.type_name("`type`", "type");
        let generics = self.generics();
        let ty = if self.expect(T::Eq) {
            Some(self.ty_next("`=`"))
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

    /// `context c: T = e` or `context c: T`
    fn context(&mut self) -> Context {
        self.bump();
        let name = self.name("`context`", Case::Snake, "context");
        let ty = self.type_note();
        let has_value = matches!(self.tok.kind, T::Eq | T::FatArrow | T::LBrace);
        let default = (has_value || name.name.is_empty())
            .then(|| self.initial(name, None, "`context`").value);
        let ty = ty.unwrap_or_else(|| {
            self.untyped("a context", name, default.as_ref());
            crate::ast::Type {
                span: name.span.at_end(),
                kind: crate::ast::TypeKind::Error,
            }
        });
        Context { name, ty, default }
    }

    /// `test "name" with { … } { … }`
    fn test(&mut self) -> Test {
        self.bump();
        let name = if self.tok.kind.is_name() && self.nth(1) == T::LBrace {
            self.unquoted_test()
        } else {
            self.str_lit("the name of the test in quotes")
        };
        let with = if self.at(T::With) && self.same_line() && self.nth(1) == T::LBrace {
            self.with_list()
        } else {
            Vec::new()
        };
        self.in_test = true;
        let body = self.beside(Self::block);
        self.in_test = false;
        Test { name, with, body }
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
                FixStatus::Likely,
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
        let stmt = self.one_stmt();
        if self.pos == before {
            self.unexpected();
            return;
        }
        // What went wrong inside says enough.
        let new = self.diagnostics.get(known..).unwrap_or_default();
        let wrong_inside = new.iter().any(|d| d.severity == Severity::Error);
        if again || wrong_inside || stmt.is_none() {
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

/// The type of a literal, of a comparison, and of an `if` with a literal in each branch, for fixes.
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
            Some(Unit::B | Unit::Kb | Unit::Mb | Unit::Gb) => "ByteSize",
        },
        ExprKind::Str(_) => "string",
        ExprKind::Bool(_) => "bool",
        ExprKind::Char(_) => "char",
        ExprKind::Color(_) => "Color",
        ExprKind::Paren(inner) => literal_type(inner)?,
        ExprKind::Is(..) | ExprKind::Unary(UnaryOp::Not, _) => "bool",
        ExprKind::Binary(op, ..) => match op {
            BinaryOp::Or
            | BinaryOp::And
            | BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Gt
            | BinaryOp::Le
            | BinaryOp::Ge
            | BinaryOp::In => "bool",
            _ => return None,
        },
        ExprKind::If(i) => {
            let of = |block: &Block| match &block.stmts.last()?.kind {
                StmtKind::Expr(value) => literal_type(value),
                _ => None,
            };
            let ty = of(&i.then)?;
            (of(i.or_else.as_ref()?) == Some(ty)).then_some(ty)?
        }
        _ => return None,
    })
}
