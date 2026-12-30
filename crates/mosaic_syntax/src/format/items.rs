//! Declarations at the top level.

use super::walk::Walker;
use crate::ast::{
    Alias, App, AppRoute, Case, Const, Enum, Explore, Extend, Extern, ExternItem, Func, Item,
    ItemKind, Kernel, Struct, Template, Theme, ThemeEntry, Trait, TraitMember, TypeMember,
};
use crate::token::TokenKind as T;

impl<'a> Walker<'a> {
    /// An item other than an import.
    pub fn item(&mut self, item: &'a Item) {
        if item.exported {
            self.tok(T::Export);
            self.space();
        }
        match &item.kind {
            ItemKind::Import(_) => self.lost = true,
            ItemKind::Const(inner) => self.decl(inner),
            ItemKind::Func(func) => self.func(func),
            ItemKind::Struct(inner) => self.struct_item(inner),
            ItemKind::Enum(inner) => self.enum_item(inner),
            ItemKind::Alias(inner) => self.alias(inner),
            ItemKind::Trait(inner) => self.trait_item(inner),
            ItemKind::Extend(inner) => self.extend(inner),
            ItemKind::IntrinsicType(_, generics) => {
                self.tok(T::Intrinsic);
                self.space();
                self.tok(T::Type);
                self.space();
                self.any();
                self.generics(generics);
            }
            ItemKind::Component(inner) => self.component(inner),
            ItemKind::Template(inner) => self.template(inner),
            ItemKind::Theme(inner) => self.theme(inner),
            ItemKind::Context(inner) => {
                self.tok(T::Context);
                self.space();
                self.any();
                self.type_note(Some(&inner.ty));
                if let Some(default) = &inner.default {
                    self.equals(default);
                }
            }
            ItemKind::Service(inner) => self.service(inner),
            ItemKind::Layout(inner) | ItemKind::Draw(inner) => self.primitive(inner),
            ItemKind::Gesture(inner) => self.gesture(inner),
            ItemKind::Platform(inner) => self.platform(inner),
            ItemKind::Extern(inner) => self.extern_item(inner),
            ItemKind::Kernel(inner) => self.kernel(inner),
            ItemKind::Test(inner) => {
                self.tok(T::Test);
                self.space();
                self.plain_string();
                self.space();
                if self.next() == T::With {
                    self.with(&inner.with);
                    self.space();
                }
                self.block(&inner.body);
            }
            ItemKind::Explore(inner) => self.explore(inner),
            ItemKind::App(inner) => self.app(inner),
        }
    }

    /// `const a: T = b`, `state a = b` or `computed a = b`, at the word.
    pub fn decl(&mut self, decl: &'a Const) {
        self.any();
        self.space();
        self.any();
        self.type_note(decl.ty.as_ref());
        self.equals(&decl.value);
    }

    pub fn func(&mut self, func: &'a Func) {
        self.signature(func);
        if let Some(body) = &func.body {
            self.func_body(body);
        }
    }

    /// Braces around parts of a declaration, which are always on lines of their own.
    pub fn body(&mut self, inside: impl FnOnce(&mut Self)) {
        self.space();
        let group = self.open();
        self.braces(1, |w| {
            w.doc.force();
            inside(w);
        });
        self.doc.close(group);
    }

    /// The start of a part in [`Self::body`].
    pub fn part(&mut self) {
        self.skip_semis();
        self.line_between(1);
        self.annotations();
    }

    /// The annotations of what follows, each on a line of its own.
    pub fn annotations(&mut self) {
        while self.next() == T::AtSign {
            self.any();
            self.any();
            if self.next() == T::LParen {
                self.any();
                while !matches!(self.next(), T::RParen | T::Eof) {
                    match (self.next(), self.nth(1)) {
                        (T::Comma, T::RParen) => {
                            self.settle_inside();
                            self.skip(T::Comma);
                        }
                        (T::Comma, _) => {
                            self.any();
                            self.space();
                        }
                        (T::Str, _) => {
                            self.plain_string();
                        }
                        _ => self.any(),
                    }
                }
                self.tok(T::RParen);
            }
            self.doc.force();
            self.line(1);
        }
    }

    /// Adds parts as long as there are any. `part` adds one or returns false.
    pub fn parts(&mut self, mut part: impl FnMut(&mut Self) -> bool) {
        loop {
            self.skip_semis();
            if matches!(self.next(), T::RBrace | T::Eof) {
                return;
            }
            self.part();
            if !part(self) {
                self.lost = true;
                return;
            }
        }
    }

    // Types.

    fn struct_item(&mut self, item: &'a Struct) {
        self.tok(T::Struct);
        self.space();
        self.any();
        self.generics(&item.generics);
        self.space();
        let (mut fields, mut members) = (item.fields.iter(), item.members.iter());
        let mut field = fields.next();
        let group = self.open();
        self.braces(1, |w| {
            if w.next_is_on_new_line() || !item.members.is_empty() {
                w.doc.force();
            }
            w.skip_semis();
            while !matches!(w.next(), T::RBrace | T::Eof) {
                w.line_between(1);
                w.annotations();
                if let Some(inner) = field
                    && inner.name.span.start == w.start_of(usize::from(inner.is_private))
                {
                    w.private(inner.is_private);
                    w.any();
                    w.type_note(Some(&inner.ty));
                    if let Some(default) = &inner.default {
                        w.equals(default);
                    }
                    field = fields.next();
                    w.separate(",", field.is_some());
                } else if let Some(member) = members.next() {
                    w.type_member(member);
                    w.skip_semis();
                } else {
                    w.lost = true;
                    break;
                }
            }
        });
        self.doc.close(group);
    }

    /// `private`, if the tree says that it is there.
    pub fn private(&mut self, is_there: bool) {
        if is_there {
            self.tok(T::Private);
            self.space();
        }
    }

    pub fn type_member(&mut self, member: &'a TypeMember) {
        match member {
            TypeMember::Const {
                is_private, decl, ..
            } => {
                self.private(*is_private);
                self.decl(decl);
            }
            TypeMember::Computed {
                is_private,
                ty,
                value,
                ..
            } => {
                self.private(*is_private);
                self.modifiers();
                self.tok(T::Computed);
                self.space();
                self.any();
                self.type_note(Some(ty));
                if let Some(value) = value {
                    self.equals(value);
                }
            }
            TypeMember::Func(func) => self.func(func),
            TypeMember::Type { ty, .. } => {
                self.tok(T::Type);
                self.space();
                self.any();
                self.space();
                self.tok(T::Eq);
                self.space();
                self.ty(ty);
            }
        }
    }

    fn enum_item(&mut self, item: &'a Enum) {
        self.tok(T::Enum);
        self.space();
        self.any();
        self.generics(&item.generics);
        if let Some(ty) = &item.number_type {
            self.tok(T::Colon);
            self.space();
            self.ty(ty);
        }
        if item.foreign.is_some() {
            self.foreign_name();
        }
        self.space();
        let (mut cases, mut members) = (item.cases.iter(), item.members.iter());
        let group = self.open();
        self.braces(1, |w| {
            if w.next_is_on_new_line() || !item.members.is_empty() {
                w.doc.force();
            }
            w.skip_semis();
            while !matches!(w.next(), T::RBrace | T::Eof) {
                w.line_between(1);
                w.annotations();
                if w.next() == T::Case
                    && let Some(case) = cases.next()
                {
                    w.case(case);
                    w.separate(",", cases.len() > 0);
                } else if let Some(member) = members.next() {
                    w.type_member(member);
                    w.skip_semis();
                } else {
                    w.lost = true;
                    break;
                }
            }
        });
        self.doc.close(group);
    }

    fn case(&mut self, case: &'a Case) {
        self.tok(T::Case);
        self.space();
        self.any();
        if self.next() == T::LParen {
            self.list(T::LParen, T::RParen, &case.payload, |w, part| {
                if part.name.is_some() {
                    w.any();
                    w.tok(T::Colon);
                    w.space();
                }
                w.ty(&part.ty);
                if let Some(default) = &part.default {
                    w.equals(default);
                }
            });
        }
        if let Some(number) = &case.number {
            self.equals(number);
        }
        if case.foreign.is_some() {
            self.foreign_name();
        }
    }

    fn alias(&mut self, item: &'a Alias) {
        self.tok(T::Type);
        self.space();
        self.any();
        self.generics(&item.generics);
        if let Some(ty) = &item.ty {
            self.space();
            self.tok(T::Eq);
            self.space();
            self.ty(ty);
        }
        if let Some(condition) = &item.condition {
            self.space();
            self.tok(T::Where);
            self.space();
            self.expr(condition);
        }
    }

    fn trait_item(&mut self, item: &'a Trait) {
        self.tok(T::Trait);
        self.space();
        self.any();
        self.generics(&item.generics);
        self.bounds(&item.above);
        self.body(|w| {
            for member in &item.members {
                w.part();
                w.trait_member(member);
            }
        });
    }

    fn trait_member(&mut self, member: &'a TraitMember) {
        match member {
            TraitMember::Type(of) => {
                self.tok(T::Type);
                self.space();
                self.any();
                self.bounds(&of.bounds);
                if let Some(ty) = &of.default {
                    self.space();
                    self.tok(T::Eq);
                    self.space();
                    self.ty(ty);
                }
            }
            TraitMember::Const(of) => {
                self.tok(T::Const);
                self.space();
                self.any();
                self.type_note(Some(&of.ty));
                if let Some(value) = &of.value {
                    self.equals(value);
                }
            }
            TraitMember::Func(func) => self.func(func),
        }
    }

    fn extend(&mut self, item: &'a Extend) {
        self.tok(T::Extend);
        self.generics(&item.generics);
        self.space();
        self.ty(&item.ty);
        self.type_note(item.implements.as_ref());
        self.body(|w| {
            for member in &item.members {
                w.part();
                w.type_member(member);
            }
        });
    }

    // Styles.

    fn template(&mut self, item: &'a Template) {
        self.tok(T::Template);
        self.space();
        self.any();
        if self.next() == T::LParen {
            self.params(&item.params);
        }
        self.space();
        self.tok(T::For);
        self.space();
        self.ty(&item.target);
        self.body(|w| {
            for rule in &item.rules {
                w.part();
                w.style(rule);
            }
        });
    }

    fn theme(&mut self, item: &'a Theme) {
        self.tok(T::Theme);
        self.space();
        self.any();
        if let Some(base) = &item.base {
            self.tok(T::Colon);
            self.space();
            self.path(base.parts.len());
        }
        self.body(|w| {
            for entry in &item.entries {
                w.part();
                w.theme_entry(entry);
            }
        });
    }

    fn theme_entry(&mut self, entry: &'a ThemeEntry) {
        match entry {
            ThemeEntry::Group(_, tokens) => {
                self.any();
                self.space();
                let group = self.open();
                self.row(",", tokens, Self::theme_entry);
                self.doc.close(group);
            }
            ThemeEntry::Token(token) => {
                self.any();
                self.type_note(token.ty.as_ref());
                self.equals(&token.value);
            }
            ThemeEntry::Use(inner, target) => {
                self.use_style(inner);
                self.space();
                self.tok(T::For);
                self.space();
                self.ty(target);
            }
            ThemeEntry::Func(func) => self.func(func),
        }
    }

    // Foreign code.

    fn extern_item(&mut self, item: &'a Extern) {
        self.tok(T::Extern);
        self.space();
        self.any();
        self.space();
        self.plain_string();
        for (_, value) in &item.options {
            self.space();
            self.any();
            self.space();
            self.expr(value);
        }
        self.body(|w| {
            for item in &item.items {
                w.part();
                w.extern_part(item);
            }
        });
    }

    fn extern_part(&mut self, item: &'a ExternItem) {
        match item {
            ExternItem::Type {
                foreign,
                close,
                cancel,
                ..
            } => {
                self.tok(T::Type);
                self.space();
                self.any();
                if foreign.is_some() {
                    self.foreign_name();
                }
                for _ in close.iter().chain(cancel) {
                    self.space();
                    self.any();
                    self.tok(T::Colon);
                    self.space();
                    self.any();
                }
            }
            ExternItem::Struct(_, inner) => self.struct_item(inner),
            ExternItem::Enum(_, inner) => self.enum_item(inner),
            ExternItem::Const(_, _, ty) => {
                self.tok(T::Const);
                self.space();
                self.any();
                self.type_note(Some(ty));
            }
            ExternItem::Func(func, foreign) => {
                self.signature(func);
                if foreign.is_some() {
                    self.foreign_name();
                }
            }
        }
    }

    fn kernel(&mut self, item: &'a Kernel) {
        self.tok(T::Kernel);
        self.space();
        self.any();
        self.params(&item.params);
        self.space();
        self.tok(T::Arrow);
        self.space();
        self.ty(&item.ret);
        let mut impls = item.impls.iter();
        self.body(|w| {
            w.parts(|w| {
                match w.next() {
                    T::Reference if item.reference.is_some() => {
                        w.any();
                        if let Some(body) = &item.reference {
                            w.func_body(body);
                        }
                    }
                    T::Impl => {
                        w.any();
                        w.space();
                        // `impl gpu` has nothing after it.
                        let is_gpu = item.gpu.is_some_and(|gpu| gpu.span == w.next_span());
                        w.any();
                        if is_gpu {
                            return true;
                        }
                        let Some((_, body)) = impls.next() else {
                            return false;
                        };
                        w.func_body(body);
                    }
                    T::Verify => {
                        let Some(value) = &item.verify else {
                            return false;
                        };
                        w.any();
                        w.space();
                        w.expr(value);
                        if let Some(within) = &item.within {
                            w.space();
                            w.any();
                            w.space();
                            w.expr(within);
                        }
                    }
                    T::Keep => {
                        let Some(value) = &item.keep else {
                            return false;
                        };
                        w.any();
                        w.space();
                        w.tok(T::If);
                        w.space();
                        w.expr(value);
                    }
                    _ => return false,
                }
                true
            });
        });
    }

    // Tools.

    fn explore(&mut self, item: &'a Explore) {
        self.tok(T::Explore);
        self.space();
        self.path(item.target.parts.len());
        let (mut vary, mut across) = (item.vary.iter(), item.across.iter());
        self.body(|w| {
            w.parts(|w| {
                let range = match w.next() {
                    T::Vary => vary.next(),
                    T::Across => across.next(),
                    T::Judge => {
                        let Some(value) = &item.judge else {
                            return false;
                        };
                        w.any();
                        w.space();
                        w.expr(value);
                        return true;
                    }
                    _ => None,
                };
                let Some((what, values)) = range else {
                    return false;
                };
                w.any();
                w.space();
                w.expr(what);
                w.space();
                w.tok(T::In);
                w.space();
                w.expr(values);
                true
            });
        });
    }

    fn app(&mut self, item: &'a App) {
        self.tok(T::App);
        self.space();
        self.any();
        let mut settings = item.settings.iter().peekable();
        let mut routes = item.routes.iter();
        let mut provides = item.provides.iter();
        let mut windows = item.windows.iter();
        let mut handlers = item.handlers.iter();
        self.body(|w| {
            w.parts(|w| {
                let start = w.next_start();
                if let Some((_, value)) = settings.next_if(|(name, _)| name.span.start == start) {
                    w.any();
                    w.equals(value);
                    return true;
                }
                match w.next() {
                    T::Targets => {
                        let end = w.end_of_braces(1);
                        let first = item.targets.partition_point(|t| t.span.start < start);
                        let last = item.targets.partition_point(|t| t.span.start < end);
                        w.any();
                        w.space();
                        w.list(T::LBrace, T::RBrace, &item.targets[first..last], |w, _| {
                            w.any();
                        });
                    }
                    T::Route | T::For => {
                        return routes.next().is_some_and(|route| w.route(route));
                    }
                    T::Provide => {
                        let Some((path, value)) = provides.next() else {
                            return false;
                        };
                        w.any();
                        w.space();
                        w.path(path.parts.len());
                        w.equals(value);
                    }
                    T::Window => {
                        let Some(window) = windows.next() else {
                            return false;
                        };
                        w.any();
                        w.space();
                        w.any();
                        if w.next() == T::LParen {
                            w.args(&window.args, false);
                        }
                        w.space();
                        w.block(&window.body);
                    }
                    T::On => {
                        let Some(handler) = handlers.next() else {
                            return false;
                        };
                        w.handler(handler);
                    }
                    _ => return false,
                }
                true
            });
        });
    }

    /// `route "/" => Home()`, or a `for` with routes in it. Returns whether that is what stands here.
    fn route(&mut self, route: &'a AppRoute) -> bool {
        match (route, self.next()) {
            (AppRoute::One(route), T::Route) => {
                self.any();
                self.space();
                self.string(&route.pattern);
                self.arrow_value(&route.shows);
            }
            (AppRoute::Each(each), T::For) => {
                let group = self.open();
                self.any();
                self.space();
                self.pattern(&each.pattern);
                self.space();
                self.tok(T::In);
                self.space();
                self.expr_indented(&each.list, 2);
                self.space();
                let mut routes = each.routes.iter();
                self.braces(1, |w| {
                    if each.routes.len() > 1 || w.next_is_on_new_line() {
                        w.doc.force();
                    }
                    w.parts(|w| routes.next().is_some_and(|route| w.route(route)));
                });
                self.doc.close(group);
            }
            _ => return false,
        }
        true
    }
}
