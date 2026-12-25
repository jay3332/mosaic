//! Making and copying values with private fields in code that doesn't know these.

use std::sync::Arc;

use mosaic_ir::{CompId, Expr, ExprKind, StructId, TyId};
use mosaic_syntax::ast::{ArgKind, Ident};

use super::call::after;
use super::infer::{Callee, Defaults, Given};
use super::{Body, Direct, Want};
use crate::comps::{InstanceName, Sort, ViewSig};
use crate::decl::Sig;

impl<'a> Body<'_, 'a> {
    /// Makes a struct in another module than its own. That works if each private field has a default.
    pub(super) fn make_elsewhere(
        &mut self,
        id: StructId,
        known: Vec<Option<TyId>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let declared = self.c.struct_sig(id);
        let hidden: Vec<_> = self.c.hidden_fields(id, self.env.module).collect();
        let needed = hidden.iter().find(|(_, field)| field.default.is_none());
        let is_wrong = match needed {
            Some((_, field)) => {
                self.quietly(given);
                let module = self.c.structs[id].module;
                let part = ("field", field.name);
                let diagnostic = self
                    .c
                    .made_elsewhere(given.name, declared.name, part, module);
                self.report(diagnostic);
                true
            }
            None => self.names_private_field(id, given),
        };
        if is_wrong {
            return match declared.generics.is_empty() {
                true => Expr::new(ExprKind::Error, declared.ret, given.span),
                false => self.error(given.span),
            };
        }
        let places: Vec<usize> = hidden.iter().map(|(i, _)| *i).collect();
        let callee = Callee {
            sig: Arc::new(without(&declared, &places)),
            known,
            this: None,
            defaults: Defaults::Known(id),
            direct: Direct::Pure,
        };
        let called = self.call_with(&callee, given, want);
        let mut values = called.values;
        for i in places {
            let ty = declared.params[i].ty;
            let ty = self.c.subst(ty, &called.type_args, None);
            let of = Defaults::Struct(id);
            let value = self.default_for(of, i as u32, &called.type_args, ty, given.span);
            values.insert(i.min(values.len()), value);
        }
        let expr = Expr::new(ExprKind::Struct(values), called.ret, given.span);
        after(called.before, expr)
    }

    /// Reports arguments for private fields of another module.
    pub(super) fn names_private_field(&mut self, id: StructId, given: Given<'a>) -> bool {
        let mut wrong = Vec::new();
        for (_, field) in self.c.hidden_fields(id, self.env.module) {
            let names = given.args.iter().filter_map(|arg| match &arg.kind {
                ArgKind::Value { name, .. } => *name,
                _ => None,
            });
            wrong.extend(
                names
                    .filter(|name| name.name == field.name.name)
                    .map(|name| (name, field.name.span)),
            );
        }
        if wrong.is_empty() {
            return false;
        }
        self.quietly(given);
        let module = self.c.structs[id].module;
        let of = self.c.program.structs[id].name;
        for (name, declared) in wrong {
            let diagnostic = self.c.private_member(name, of.as_str(), declared, module);
            self.report(diagnostic);
        }
        true
    }

    /// The properties of an implementation of a service that this module doesn't know. `None` after a mistake.
    pub(super) fn hidden_properties(
        &mut self,
        sig: &ViewSig,
        given: Given<'a>,
    ) -> Option<Vec<usize>> {
        let own = self.env.module;
        let members = sig.comp().map(|comp| self.c.comps[comp].members.clone())?;
        let mut hidden = Vec::new();
        for (i, param) in sig.sig.params.iter().enumerate() {
            let home = members.get(&param.name).and_then(|m| m.private_in);
            let Some(home) = home.filter(|home| *home != own) else {
                continue;
            };
            hidden.push(i);
            let declared = Ident {
                name: param.name,
                span: param.span,
            };
            let names = given.args.iter().filter_map(|arg| match &arg.kind {
                ArgKind::Value { name, .. } => *name,
                _ => None,
            });
            let named = names.into_iter().find(|n| n.name == param.name);
            let of = sig.sig.name;
            let diagnostic = match named {
                Some(name) => self.c.private_member(name, of.as_str(), param.span, home),
                None if !param.has_default => {
                    let part = ("property", declared);
                    self.c.made_elsewhere(given.name, of, part, home)
                }
                None => continue,
            };
            self.quietly(given);
            self.report(diagnostic);
            return None;
        }
        Some(hidden)
    }

    /// Reports a member of something with instances that belongs to another module.
    pub(super) fn is_private_elsewhere(
        &mut self,
        member: &InstanceName,
        comp: CompId,
        name: Ident,
    ) -> bool {
        let Some(home) = member.private_in.filter(|m| *m != self.env.module) else {
            return false;
        };
        let info = &self.c.comps[comp];
        // An implementation takes it over from its service.
        let of = match info.sort {
            Sort::Service(id) if self.c.private_of_service(id, name.name).is_some() => {
                self.c.program.services[id].name
            }
            _ => info.name,
        };
        let declared = self.c.index.definitions[member.def].span;
        let diagnostic = self.c.private_member(name, of.as_str(), declared, home);
        self.report(diagnostic);
        true
    }
}

/// A signature without some of its parameters.
pub(super) fn without(sig: &Sig, hidden: &[usize]) -> Sig {
    let params = sig.params.iter().enumerate();
    let params = params.filter(|(i, _)| !hidden.contains(i));
    Sig {
        name: sig.name,
        generics: sig.generics.clone(),
        params: params.map(|(_, param)| param.clone()).collect(),
        this: sig.this,
        ret: sig.ret,
        is_async: sig.is_async,
    }
}
