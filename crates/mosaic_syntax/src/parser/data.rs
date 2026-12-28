//! Structs, enums, traits and extensions.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::func::{Hiding, Modifiers};
use super::naming::Case;
use crate::ast::{
    Case as EnumCase, CasePart, Enum, Extend, Field, Ident, Struct, Trait, TraitConst, TraitMember,
    TraitType, TypeMember,
};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// The members of a type, whose functions can have a sign as their name.
    fn type_members(&mut self, what: &str, member: impl FnMut(&mut Self, usize)) {
        let outer = std::mem::replace(&mut self.in_type, true);
        self.members(what, member);
        self.in_type = outer;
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
        self.type_members("a field, a function or `}`", |p, _| {
            let docs = p.docs();
            let hiding = p.member_words(Hiding::Open);
            let is_private = hiding == Hiding::Private;
            let labeled = match p.nth(1) {
                T::Colon => true,
                T::Question => p.nth(2) == T::Colon,
                _ => false,
            };
            if p.tok.kind.is_word() && labeled {
                fields.extend(p.field(docs, is_private));
                p.field_end();
            } else if matches!(p.tok.kind, T::Let | T::Var) && p.nth(1).is_word() {
                p.drop_field_word();
                fields.extend(p.field(docs, is_private));
                p.field_end();
            } else if let Some(member) = p.type_member(docs, hiding, false) {
                members.push(member);
            } else if p.at_constructor(name) {
                p.constructor(name, fields.first());
            } else if p.at_type_then_name() {
                fields.push(p.misordered_field(is_private));
                p.eat(T::Comma);
            } else if p.tok.kind.is_name()
                && (p.nth_token(1).newline_before || matches!(p.nth(1), T::RBrace | T::Eq))
            {
                fields.push(p.untyped_field(is_private));
                p.field_end();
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

    fn field_end(&mut self) {
        if self.at(T::Comma) {
            self.thousands();
            self.eat(T::Comma);
        }
    }

    /// `name: T = e`
    fn field(&mut self, docs: Option<String>, is_private: bool) -> Option<Field> {
        let name = if self.tok.kind.is_name() {
            let name = self.ident();
            self.declare(name, Case::Snake, "field");
            name
        } else {
            self.reserved_field()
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
            is_private,
            name,
            ty,
            default,
        })
    }

    /// `name` alone, while typing, or `name = value`.
    #[cold]
    fn untyped_field(&mut self, is_private: bool) -> Field {
        let name = self.ident();
        self.declare(name, Case::Snake, "field");
        let default =
            (self.same_line() && self.eat(T::Eq)).then(|| self.beside(|p| p.expr_after("`=`")));
        if default.is_some() {
            self.untyped("a field", name, default.as_ref());
        } else {
            let text = name.name;
            self.structural(|_| {
                Diagnostic::error(
                    "syntax.missing_type",
                    name.span,
                    format!("the field `{text}` needs its type: `{text}: T`"),
                )
            });
        }
        Field {
            docs: None,
            name,
            ty: self.missing_type(),
            default,
            is_private,
        }
    }

    /// A constant, computed value or function in a type or `extend`.
    pub(super) fn type_member(
        &mut self,
        docs: Option<String>,
        hiding: Hiding,
        has_trait: bool,
    ) -> Option<TypeMember> {
        let modifiers = self.modifiers(Modifiers {
            hiding,
            ..Modifiers::default()
        });
        let is_private = modifiers.hiding == Hiding::Private;
        if self.at(T::Ident) {
            self.foreign_type_word();
            self.foreign_func_word();
        }
        if modifiers.is_static && matches!(self.tok.kind, T::Let | T::Var) && self.nth(1).is_word()
        {
            self.read_as_const();
        }
        let gives = self.at(T::Type) && self.same_line_name(1);
        if gives && (has_trait || self.nth(2) == T::Eq) {
            if modifiers.start.is_some() {
                self.odd_modifiers(false);
            }
            return Some(self.given_type(docs, has_trait));
        }
        match self.tok.kind {
            T::Func => {
                let func = self.func(docs, modifiers);
                self.need_body(&func);
                Some(TypeMember::Func(func))
            }
            T::Const => {
                if modifiers.start.is_some() {
                    self.odd_modifiers(false);
                }
                Some(TypeMember::Const {
                    docs,
                    is_private,
                    decl: self.constant(),
                })
            }
            T::Computed if self.nth(1).is_word() => {
                if modifiers.start.is_some() {
                    self.odd_modifiers(true);
                }
                self.bump();
                let name = self.name("`computed`", Case::Snake, "computed value");
                let ty = self
                    .eat(T::Colon)
                    .then(|| self.beside(|p| p.ty_after("`:`")));
                let value = if modifiers.is_intrinsic {
                    if self.at(T::Eq) {
                        self.intrinsic_value();
                    }
                    None
                } else if self.at(T::LBrace) && !name.name.is_empty() {
                    Some(self.block_after(name, "`computed`"))
                } else if self.arrow_for_equals("`computed`") || self.expect(T::Eq) {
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
                    is_private,
                    is_intrinsic: modifiers.is_intrinsic,
                    name,
                    ty,
                    value,
                })
            }
            _ => {
                if modifiers.start.is_some() || is_private {
                    self.expected("`func`");
                    self.skip_line();
                }
                None
            }
        }
    }

    /// `intrinsic computed x: T = e`, at `=`.
    #[cold]
    fn intrinsic_value(&mut self) {
        let from = self.prev.span.end;
        let sign = self.tok.span;
        self.bump();
        self.beside(|p| p.expr_after("`=`"));
        let edit = self.edit(from, self.prev.span.end, "");
        self.report(
            Diagnostic::error(
                "syntax.unexpected",
                sign,
                "what is `intrinsic` gets its value from the target, so it has no `=` here",
            )
            .fix_edits(FixStatus::Likely, "remove the value", vec![edit]),
        );
    }

    /// `enum E<T> { … }`
    pub(super) fn enumeration(&mut self) -> Enum {
        self.bump();
        self.enum_class();
        let name = self.type_name("`enum`", "enum");
        let generics = self.generics();
        let number_type = self.number_type();
        let foreign = (self.is_foreign && self.eat(T::Eq))
            .then(|| self.str_lit("the foreign type in quotes"));
        if number_type.is_none() {
            self.conformance(name);
        }
        let mut cases = Vec::new();
        let mut members = Vec::new();
        self.type_members("`case`, a function or `}`", |p, open| {
            let docs = p.docs();
            if p.word() == "indirect" && p.nth(1) == T::Case && !p.nth_token(1).newline_before {
                p.indirect_case();
            }
            if p.at(T::Case) {
                p.bump();
                let name = p.name("`case`", Case::Snake, "case");
                cases.push(p.enum_case(docs, name));
                // `case a, b`, from Swift.
                while p.eat(T::Comma) && p.at_case_name() {
                    p.missing_case_word(open, "each `case` declares one case");
                    let name = p.ident();
                    p.declare(name, Case::Snake, "case");
                    cases.push(p.enum_case(None, name));
                }
                return;
            }
            let hiding = p.member_words(Hiding::Open);
            if hiding == Hiding::Private && p.at(T::Case) {
                p.private_case();
                return;
            }
            if let Some(member) = p.type_member(docs.clone(), hiding, false) {
                members.push(member);
            } else if p.tok.kind.is_name() && p.ends_case_name() {
                p.missing_case_word(open, "each case of an enum starts with `case`");
                let name = p.ident();
                p.declare(name, Case::Snake, "case");
                cases.push(p.enum_case(docs, name));
                p.eat(T::Comma);
            }
        });
        let made = self.numbered(name, number_type.as_ref(), &cases);
        Enum {
            name,
            generics,
            number_type,
            foreign,
            cases,
            members,
            made,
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
                let ty = p.ty_after("`:`");
                let default = p.eat(T::Eq).then(|| p.expr_after("`=`"));
                Some(CasePart {
                    name: label,
                    ty,
                    default,
                })
            });
        } else if self.at(T::LBrace) && self.same_line() {
            payload = self.braces_payload();
        }
        let (mut number, mut foreign) = (None, None);
        if self.at(T::Eq) && self.same_line() {
            if self.is_foreign && matches!(self.nth(1), T::Str | T::StrStart) {
                self.bump();
                foreign = Some(self.str_lit("the foreign name in quotes"));
            } else {
                number = self.case_number();
            }
        }
        EnumCase {
            docs,
            name,
            payload,
            number,
            foreign,
        }
    }

    /// `trait T { … }`
    pub(super) fn trait_item(&mut self) -> Trait {
        self.bump();
        let name = self.type_name("`trait`", "trait");
        let generics = self.generics();
        let above = self.traits_above();
        let mut members = Vec::new();
        self.type_members("`type`, `const`, `func` or `}`", |p, _| {
            let docs = p.docs();
            let hiding = p.member_words(Hiding::Impossible);
            let modifiers = p.modifiers(Modifiers {
                hiding,
                ..Modifiers::default()
            });
            if p.at(T::Ident) {
                p.foreign_type_word();
                p.foreign_func_word();
            }
            if modifiers.is_static && matches!(p.tok.kind, T::Let | T::Var) && p.nth(1).is_word() {
                p.read_as(T::Const);
            }
            let is_value = p.at(T::Const) || p.at(T::Type) && p.same_line_name(1);
            if is_value && modifiers.start.is_some() {
                p.odd_modifiers(false);
            }
            match p.tok.kind {
                T::Func => members.push(TraitMember::Func(p.func(docs, modifiers))),
                T::Const => members.push(TraitMember::Const(p.trait_const(docs))),
                T::Type if is_value => members.push(TraitMember::Type(p.trait_type(docs))),
                _ if modifiers.start.is_some() => {
                    p.expected("`func`");
                    p.skip_line();
                }
                kind if kind.is_name() => p.trait_member(&mut members, docs),
                _ => {}
            }
        });
        Trait {
            name,
            generics,
            above,
            members,
        }
    }

    /// `: Named + Counted` behind the name of a trait.
    fn traits_above(&mut self) -> Vec<crate::ast::Type> {
        let mut above = Vec::new();
        if !self.same_line() {
            return above;
        }
        if self.word_in(&["extends", "implements"]) {
            self.bounds_word();
        }
        if self.eat(T::Colon) {
            above.push(self.ty_after("`:`"));
            while self.eat(T::Plus)
                || self.at(T::Amp) && self.and_between_bounds()
                || self.at(T::Comma) && self.and_between_bounds()
            {
                above.push(self.ty_next("`+`"));
            }
        }
        above
    }

    /// `type Item: Hashable`
    fn trait_type(&mut self, docs: Option<String>) -> TraitType {
        self.bump();
        let name = self.type_name("`type`", "type");
        self.no_type_params("a type of a trait");
        let bounds = if self.same_line() && self.eat(T::Colon) {
            self.bounds()
        } else {
            Vec::new()
        };
        let equals = self.tok.span;
        let default = (self.same_line() && self.eat(T::Eq)).then(|| self.ty_next("`=`"));
        if let Some(default) = &default {
            let span = equals.to(default.span);
            self.report(
                Diagnostic::error(
                    "syntax.misplaced",
                    span,
                    format!("a trait can't say what `{}` is", name.name),
                )
                .note("each `extend` with the trait does; `type Item: Hashable` says which traits it must have"),
            );
        }
        TraitType {
            docs,
            name,
            bounds,
            default,
        }
    }

    /// `const limit: int = 1000`, whose value can be missing.
    fn trait_const(&mut self, docs: Option<String>) -> TraitConst {
        self.bump();
        let name = self.name("`const`", Case::Snake, "constant");
        let ty = self.type_note();
        if self.at(T::LBrace) && self.same_line() {
            self.accessors();
        }
        let value = (self.eat(T::Eq) || self.at(T::FatArrow) && self.arrow_for_equals("`const`"))
            .then(|| self.beside(|p| p.expr_after("`=`")));
        let ty = ty.unwrap_or_else(|| {
            self.untyped("a constant of a trait", name, value.as_ref());
            crate::ast::Type {
                span: name.span.at_end(),
                kind: crate::ast::TypeKind::Error,
            }
        });
        TraitConst {
            docs,
            name,
            ty,
            value,
        }
    }

    /// `type Item = string`, in an `extend` with a trait.
    fn given_type(&mut self, docs: Option<String>, has_trait: bool) -> TypeMember {
        let start = self.tok.span;
        self.bump();
        let name = self.type_name("`type`", "type");
        self.no_type_params("a type of a trait");
        let ty = if self.expect(T::Eq) {
            self.ty_next("`=`")
        } else {
            crate::ast::Type {
                span: name.span.at_end(),
                kind: crate::ast::TypeKind::Error,
            }
        };
        if !has_trait {
            let span = start.to(ty.span);
            self.report(
                Diagnostic::error(
                    "syntax.misplaced",
                    span,
                    "a type of a trait stands in the `extend` with the trait",
                )
                .note("Another name for a type stands outside of the braces."),
            );
        }
        TypeMember::Type { docs, name, ty }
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
        let has_trait = implements.is_some();
        let hiding = match has_trait {
            true => Hiding::Impossible,
            false => Hiding::Open,
        };
        self.type_members("`func`, `const`, `computed` or `}`", |p, _| {
            let docs = p.docs();
            let hiding = p.member_words(hiding);
            members.extend(p.type_member(docs, hiding, has_trait));
        });
        Extend {
            generics,
            ty,
            implements,
            members,
        }
    }
}
