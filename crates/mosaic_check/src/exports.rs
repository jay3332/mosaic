//! Exported declarations only name what is exported too.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId};
use mosaic_syntax::ast::{self, ItemKind, MemberKind, TypeKind, TypeMember};

use crate::checker::{Checker, GlobalState};
use crate::decl::{Def, ModuleId, TypeDef};
use crate::types::TypeScope;

impl<'a> Checker<'a> {
    pub(super) fn private_types(&mut self) {
        for module in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            let ast = self.modules[module].ast;
            for item in ast.items.iter().filter(|i| i.exported) {
                self.exported_item(module, &item.kind);
            }
        }
    }

    fn exported_item(&mut self, module: ModuleId, item: &'a ItemKind) {
        let scope = TypeScope::module(module);
        match item {
            ItemKind::Const(c) => {
                if let Some(ty) = &c.ty {
                    self.no_private(ty, &scope, &[]);
                }
            }
            ItemKind::Func(f) => self.no_private_in_func(f, &scope, &[]),
            ItemKind::Kernel(k) => {
                self.no_private_in_params(&k.params, &scope, &[]);
                self.no_private(&k.ret, &scope, &[]);
            }
            ItemKind::Struct(s) => {
                self.no_private_bounds(&s.generics, &scope);
                for field in s.fields.iter().filter(|f| !f.is_private) {
                    self.no_private(&field.ty, &scope, &s.generics);
                }
                self.no_private_in_members(&s.members, &scope, &s.generics);
            }
            ItemKind::Enum(e) => {
                self.no_private_bounds(&e.generics, &scope);
                for part in e.cases.iter().flat_map(|c| &c.payload) {
                    self.no_private(&part.ty, &scope, &e.generics);
                }
                self.no_private_in_members(&e.members, &scope, &e.generics);
            }
            ItemKind::Alias(a) => {
                if let Some(ty) = &a.ty {
                    self.no_private(ty, &scope, &a.generics);
                }
            }
            ItemKind::Trait(t) => {
                self.no_private_bounds(&t.generics, &scope);
                for ty in &t.above {
                    self.no_private(ty, &scope, &t.generics);
                }
                // The names of its types come before those of the module.
                let mut names = t.generics.clone();
                names.extend(t.members.iter().filter_map(|member| match member {
                    ast::TraitMember::Type(of) => Some(ast::Generic {
                        name: of.name,
                        bounds: Vec::new(),
                        default: None,
                    }),
                    _ => None,
                }));
                for member in &t.members {
                    match member {
                        ast::TraitMember::Type(of) => {
                            for ty in of.bounds.iter().chain(&of.default) {
                                self.no_private(ty, &scope, &t.generics);
                            }
                        }
                        ast::TraitMember::Const(of) => self.no_private(&of.ty, &scope, &names),
                        ast::TraitMember::Func(f) => self.no_private_in_func(f, &scope, &names),
                    }
                }
            }
            ItemKind::Extend(e) => {
                self.no_private_bounds(&e.generics, &scope);
                self.no_private_in_members(&e.members, &scope, &e.generics);
            }
            ItemKind::Context(c) => self.no_private(&c.ty, &scope, &[]),
            ItemKind::Service(s) if s.implements.is_none() => {
                for member in s.members.iter().filter(|m| !m.is_private) {
                    match &member.kind {
                        MemberKind::Func(f) => self.no_private_in_func(f, &scope, &[]),
                        MemberKind::State(d) | MemberKind::Computed { decl: d, .. } => {
                            if let Some(ty) = &d.ty {
                                self.no_private(ty, &scope, &[]);
                            }
                        }
                        ast::MemberKind::Open { ty, .. } => self.no_private(ty, &scope, &[]),
                        _ => {}
                    }
                }
            }
            ItemKind::Service(s) => self.no_private_for_users(&s.members, &scope, &[]),
            ItemKind::Component(c) => {
                self.no_private_bounds(&c.generics, &scope);
                self.no_private_for_users(&c.members, &scope, &c.generics);
            }
            ItemKind::Gesture(g) => {
                self.no_private_in_params(&g.params, &scope, &[]);
                self.no_private_for_users(&g.members, &scope, &[]);
            }
            ItemKind::Template(t) => self.no_private_in_params(&t.params, &scope, &[]),
            ItemKind::Layout(p) | ItemKind::Draw(p) => {
                self.no_private_in_params(&p.params, &scope, &[]);
            }
            _ => {}
        }
    }

    /// Properties and events are what others see of a component. The rest is its own.
    fn no_private_for_users(
        &mut self,
        members: &'a [ast::Member],
        scope: &TypeScope,
        generics: &[ast::Generic],
    ) {
        for member in members {
            match &member.kind {
                MemberKind::Property(p) => {
                    self.no_private_in_params(std::slice::from_ref(p), scope, generics);
                }
                MemberKind::Event { params, .. } => {
                    self.no_private_in_params(params, scope, generics);
                }
                _ => {}
            }
        }
    }

    fn no_private_in_params(
        &mut self,
        params: &'a [ast::Param],
        scope: &TypeScope,
        generics: &[ast::Generic],
    ) {
        for ty in params.iter().filter_map(|p| p.ty.as_ref()) {
            self.no_private(ty, scope, generics);
        }
    }

    fn no_private_in_members(
        &mut self,
        members: &'a [TypeMember],
        scope: &TypeScope,
        generics: &[ast::Generic],
    ) {
        for member in members.iter().filter(|m| !m.is_private()) {
            match member {
                TypeMember::Func(f) => self.no_private_in_func(f, scope, generics),
                TypeMember::Const { decl: c, .. } => {
                    if let Some(ty) = &c.ty {
                        self.no_private(ty, scope, generics);
                    }
                }
                TypeMember::Computed { ty, .. } | TypeMember::Type { ty, .. } => {
                    self.no_private(ty, scope, generics);
                }
            }
        }
    }

    fn no_private_bounds(&mut self, generics: &'a [ast::Generic], scope: &TypeScope) {
        for bound in generics
            .iter()
            .flat_map(|g| g.bounds.iter().chain(&g.default))
        {
            self.no_private(bound, scope, generics);
        }
    }

    fn no_private_in_func(&mut self, f: &'a ast::Func, scope: &TypeScope, outer: &[ast::Generic]) {
        self.no_private_bounds(&f.generics, scope);
        let all: Vec<ast::Generic> = outer.iter().chain(&f.generics).cloned().collect();
        for ty in f.params.iter().filter_map(|p| p.ty.as_ref()).chain(&f.ret) {
            self.no_private(ty, scope, &all);
        }
        for need in &f.needs {
            let entry = self.lookup(scope.module, need.name);
            if let Some(entry) = entry
                && entry.import.is_none()
                && !entry.exported
                && matches!(entry.def, Def::Service(_) | Def::Context(_))
            {
                self.private(need.span, need.name, entry.span, entry.def);
            }
        }
    }

    /// Reports types that aren't exported in a type that users of the module see.
    fn no_private(&mut self, ty: &ast::Type, scope: &TypeScope, generics: &[ast::Generic]) {
        match &ty.kind {
            TypeKind::Named(path, args) => {
                for arg in args {
                    self.no_private(arg, scope, generics);
                }
                let [name] = path.parts[..] else {
                    return;
                };
                if generics.iter().any(|g| g.name.name == name.name) {
                    return;
                }
                if let Some(entry) = self.lookup(scope.module, name.name)
                    && entry.import.is_none()
                    && !entry.exported
                    && matches!(entry.def, Def::Type(_) | Def::Trait(_))
                {
                    self.private(name.span, name.name, entry.span, entry.def);
                }
            }
            TypeKind::Optional(inner) => self.no_private(inner, scope, generics),
            TypeKind::Fixed(of) => self.no_private(&of.item, scope, generics),
            TypeKind::Tuple(parts) => {
                for part in parts {
                    self.no_private(part, scope, generics);
                }
            }
            TypeKind::Func { params, ret, .. } => {
                for part in params.iter().chain([&**ret]) {
                    self.no_private(part, scope, generics);
                }
            }
            TypeKind::Given(_, ty) => self.no_private(ty, scope, generics),
            TypeKind::Asked(_, bounds) => {
                for bound in bounds {
                    self.no_private(bound, scope, generics);
                }
            }
            TypeKind::Error => {}
        }
    }

    fn private(&mut self, span: Span, name: Symbol, declared: Span, def: Def) {
        let what = match def {
            Def::Trait(_) => "trait",
            Def::Service(_) => "service",
            Def::Context(_) => "context",
            _ => "type",
        };
        let mut diagnostic = Diagnostic::error(
            "export.private_type",
            span,
            format!(
                "this is exported, but the {what} `{name}` in it isn't, so others couldn't name it"
            ),
        )
        .label(declared, format!("`{name}` is declared here"));
        let module = self.modules.iter().find(|m| m.file == declared.file);
        let item = module.and_then(|m| {
            m.ast
                .items
                .iter()
                .find(|i| i.span.start <= declared.start && declared.end <= i.span.end)
        });
        if let Some(item) = item {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("export `{name}` too"),
                item.span.at_start(),
                "export ",
            );
        }
        self.report(diagnostic);
    }

    /// Constants without a written type can have one that isn't exported.
    pub fn private_types_of_constants(&mut self) {
        let mut found = Vec::new();
        for (id, info) in self.globals.iter_enumerated() {
            let exported = match info.owner {
                Some(_) => false,
                None => self.modules[info.module]
                    .names
                    .get(&info.ast.name.name)
                    .is_some_and(|e| e.exported),
            };
            if exported && info.ast.ty.is_none() && info.state == GlobalState::Done {
                found.push((info.ast.name.span, self.program.globals[id].ty));
            }
        }
        for (span, ty) in found {
            let mut hidden = None;
            self.each_declared(ty, &mut |def, name, declared, exported| {
                if !exported && hidden.is_none() {
                    hidden = Some((def, name, declared));
                }
            });
            if let Some((def, name, declared)) = hidden {
                self.private(span, name, declared, def);
            }
        }
    }

    /// Calls `f` for the declared types in a type, with name, place and whether they are exported.
    fn each_declared(&self, ty: TyId, f: &mut dyn FnMut(Def, Symbol, Span, bool)) {
        let kind = self.kind(ty);
        match kind {
            Ty::Struct(id, _) => {
                let p = &self.structs[*id];
                f(
                    Def::Type(TypeDef::Struct(*id)),
                    p.ast.name.name,
                    p.ast.name.span,
                    p.exported,
                );
            }
            Ty::Enum(id, _) => {
                let p = &self.enums[*id];
                if let Some(ast) = p.ast {
                    let name = ast.name;
                    f(
                        Def::Type(TypeDef::Enum(*id)),
                        name.name,
                        name.span,
                        p.exported,
                    );
                }
            }
            Ty::Refined(id) => {
                let p = &self.refined[*id];
                f(Def::Error, p.ast.name.name, p.ast.name.span, p.exported);
            }
            _ => {}
        }
        crate::checker::each_part(kind, &mut |part| self.each_declared(part, f));
    }
}
