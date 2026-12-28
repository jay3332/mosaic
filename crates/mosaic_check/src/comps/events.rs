//! `C.Event`: the events of a component as values, for tests.

use mosaic_base::Symbol;
use mosaic_ir::{Case, Enum, EnumId};
use mosaic_syntax::ast::{self, ItemKind, MemberKind};

use crate::checker::Checker;
use crate::decl::{Extend, MemberKind as TypeMemberKind, OtherId, Place, Visibility};
use crate::index::DefinitionKind;
use crate::types::TypeScope;

impl Checker<'_> {
    /// The enum of the events of a component, made when somebody first names it. It has the type parameters of the component,
    /// and a case for each event in the order of their declaration, with the parameters of the event.
    pub fn event_enum(&mut self, id: OtherId) -> Option<EnumId> {
        if let Some(known) = self.event_enums.get(&id) {
            return Some(*known);
        }
        let other = &self.others[id];
        let ItemKind::Component(ast) = &other.item.kind else {
            return None;
        };
        let (module, def) = (other.module, other.def);
        // Types and names are reported where the component is declared.
        let reported = self.diagnostics.len();
        let duties = self.obligations.len();
        let references = self.index.references.len();
        let (mut generics, names) = self.generics(&ast.generics, &TypeScope::module(module));
        let scope = self.declared_scope(module, &names);
        // It is there before its cases are, because an event can have the events of its own component in it.
        let name = Symbol::new(&format!("{}.Event", ast.name.name));
        let made = self.program.enums.push(Enum {
            name,
            generics: generics.clone(),
            cases: Vec::new(),
            numbers: None,
            foreign: None,
            span: ast.name.span,
        });
        self.enums.push(Place {
            ast: None,
            module,
            exported: false,
            def,
        });
        self.enum_names.push(names.clone());
        self.event_enums.insert(id, made);
        self.bounds(&ast.generics, &mut generics, &scope);
        let mut cases = Vec::new();
        let mut defs = Vec::new();
        for member in &ast.members {
            let MemberKind::Event { name, params, .. } = &member.kind else {
                continue;
            };
            let payload = params.iter().map(|param| {
                let ty = self.declared_type(param, &scope, "a parameter");
                (Some(param.name.name), ty)
            });
            cases.push(Case {
                name: name.name,
                payload: payload.collect(),
                defaults: Vec::new(),
            });
            let docs = member.docs.as_deref();
            let own = self.define_once(*name, DefinitionKind::Cell, docs, def);
            self.service_defs.insert(name.span, own);
            defs.push((*name, own));
        }
        self.settle(duties, &mut generics);
        self.diagnostics.truncate(reported);
        self.index.references.truncate(references);
        self.program.enums[made].generics.clone_from(&generics);
        self.program.enums[made].cases = cases;
        let ty = self.enum_type(made);
        let span = ast.name.span;
        self.has_end(ty, ast::Ident { name, span });
        let block = self.extends.push(Extend {
            module,
            seen: Visibility::Everywhere,
            seen_alone: Visibility::Everywhere,
            generics,
            ty,
            implements: None,
            own: true,
            ast: None,
            span: ast.name.span,
            names,
        });
        for (i, (name, def)) in defs.into_iter().enumerate() {
            self.member(block, name, TypeMemberKind::Case(i as u32), def, false);
        }
        Some(made)
    }

    /// Whether `name` after the name of a component means its events.
    pub fn is_event_type(&self, id: OtherId, name: Symbol) -> bool {
        name == "Event" && matches!(self.others[id].item.kind, ast::ItemKind::Component(_))
    }
}
