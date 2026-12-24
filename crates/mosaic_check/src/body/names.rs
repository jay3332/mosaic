//! What a name in code stands for.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{ExprKind, GlobalId, Ty, TyId};
use mosaic_syntax::ast::{self, Ident};

use super::instance::{Change, InstanceKind, InstanceName};
use super::members::{Object, Target};
use super::{Body, LocalName, VarId};
use crate::checker::{GlobalState, Mention};
use crate::decl::{Def, DefaultOf, Entry, ModuleId, Needed, TypeDef};
use crate::effects::EffectKind;
use crate::members::{Candidate, TypeOrName};
use crate::types::Wanted;

/// What was found for a name.
enum Named {
    Var(VarId),
    Need(usize),
    /// A type parameter.
    Param(TyId),
    Instance(InstanceName),
    /// A member of `self`.
    Member(VarId, Vec<Candidate>),
    Entry(Entry),
}

/// Something before a `.` that isn't a value.
pub(super) enum Prefix {
    Module(ModuleId),
    Type(TypeOrName),
    Need(usize),
    /// `self` in a component.
    Instance,
    /// Reported.
    Error,
}

impl<'a> Body<'_, 'a> {
    /// Looks for a name in all places, from the nearest one.
    fn find(&mut self, name: Symbol) -> Option<Named> {
        let module = self.env.module;
        if let Some((_, what)) = self.names.iter().rev().find(|(n, _)| *n == name) {
            return Some(match what {
                LocalName::Var(var) => Named::Var(*var),
                LocalName::Need(i) => Named::Need(*i),
            });
        }
        if crate::collect::is_reserved(name) {
            return self.c.lookup(module, name).map(Named::Entry);
        }
        let param = self.scope.names.iter().rposition(|(n, _)| *n == name);
        if let Some(i) = param {
            let ty = self.c.ty(Ty::Param(i as u32, name));
            return Some(Named::Param(ty));
        }
        if let Some(instance) = &self.instance
            && let Some(found) = instance.members.get(&name)
        {
            return Some(Named::Instance(found.clone()));
        }
        if let Some(var) = self.self_var
            && self.default_of.is_none()
        {
            let ty = self.vars[var].ty;
            let found = self.c.value_members(ty, name, &self.env);
            if !found.is_empty() {
                return Some(Named::Member(var, found));
            }
        }
        self.c.lookup(module, name).map(Named::Entry)
    }

    /// What a name by itself stands for.
    pub(super) fn named(&mut self, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        match self.find(name.name) {
            None => {
                self.unknown(name);
                Target::Error
            }
            Some(Named::Var(var)) => {
                self.c.index.refer(name.span, self.vars[var].def);
                Target::Value(self.read(var, name.span))
            }
            Some(Named::Need(i)) => {
                let need = &mut self.needs[i];
                need.used = true;
                match need.what {
                    Needed::Error => Target::Error,
                    Needed::Context(id) => {
                        let def = self.c.contexts[id].def;
                        self.c.index.refer(name.span, def);
                        match self.context(id, name.span) {
                            Some(value) => Target::Value(value),
                            None => Target::Error,
                        }
                    }
                    Needed::Service(id) => {
                        let def = self.c.services[id].place.def;
                        self.c.index.refer(name.span, def);
                        Target::NotAValue(Def::Service(id))
                    }
                }
            }
            Some(Named::Param(ty)) => Target::Type(TypeOrName::Type(ty)),
            Some(Named::Instance(member)) => self.instance_member(&member, name.span),
            Some(Named::Member(var, found)) => {
                let object = self.read(var, name.span);
                self.candidates(object, Object::SelfValue, found, name)
            }
            Some(Named::Entry(entry)) => {
                if let Some(def) = self.c.definition_of(entry.def) {
                    self.c.index.refer(name.span, def);
                }
                self.entry(entry, name)
            }
        }
    }

    /// The value that a context has for the code: it is passed along like an argument.
    pub(super) fn context(
        &mut self,
        id: mosaic_ir::ContextId,
        span: Span,
    ) -> Option<mosaic_ir::Expr> {
        if let Some((_, var)) = self.contexts.iter().find(|(c, _)| *c == id) {
            return Some(self.read(*var, span));
        }
        let instance = self.instance.clone()?;
        let need = self
            .needs
            .iter_mut()
            .find(|n| n.what == Needed::Context(id))?;
        need.used = true;
        let member = instance.members.get(&need.name.name)?;
        match self.instance_member(member, span) {
            Target::Value(value) => Some(value),
            _ => None,
        }
    }

    pub(super) fn instance_member(&mut self, member: &InstanceName, span: Span) -> Target<'a> {
        self.c.index.refer(span, member.def);
        match &member.kind {
            InstanceKind::Cell(cell, ty, change) => {
                let name = self.c.index.definitions[member.def].name;
                self.track_cell(*cell, name, *ty, *change);
                if *change != Change::Never {
                    self.effect(EffectKind::Read(name), span);
                }
                Target::Value(mosaic_ir::Expr::new(ExprKind::Cell(*cell), *ty, span))
            }
            InstanceKind::Func(func) => Target::Func {
                func: *func,
                known: Vec::new(),
                this: None,
            },
            InstanceKind::Event(number, sig) => Target::Event(*number, sig.clone()),
        }
    }

    /// What an item of a module stands for in an expression.
    pub(super) fn entry(&mut self, entry: Entry, name: Ident) -> Target<'a> {
        match entry.def {
            Def::Error => Target::Error,
            Def::Func(func) => Target::Func {
                func,
                known: Vec::new(),
                this: None,
            },
            Def::Const(global) => Target::Value(self.global(global, name.span)),
            Def::Type(def) => Target::Type(self.type_named(def)),
            Def::Other(id) => Target::Other(id),
            Def::Service(_) => {
                self.not_consumed(name, "service");
                Target::Error
            }
            Def::Context(_) => {
                self.not_consumed(name, "context");
                Target::Error
            }
            other => Target::NotAValue(other),
        }
    }

    /// A type by its name. One with type parameters stays without them.
    fn type_named(&mut self, def: TypeDef) -> TypeOrName {
        if self.c.type_params(def).is_empty() {
            TypeOrName::Type(self.c.applied(def, Vec::new()))
        } else {
            TypeOrName::Name(def)
        }
    }

    /// The value of a constant.
    pub(super) fn global(&mut self, id: GlobalId, span: Span) -> mosaic_ir::Expr {
        self.mention(Mention::Const(id), span);
        if self.c.program.globals[id].ty == mosaic_ir::TypeTable::ERROR
            && self.c.globals[id].state == GlobalState::New
        {
            self.c.global(id);
        }
        let ty = self.c.program.globals[id].ty;
        mosaic_ir::Expr::new(ExprKind::Global(id), ty, span)
    }

    /// What stands before a `.`, if it isn't a value.
    pub(super) fn prefix(&mut self, e: &'a ast::Expr) -> Option<Prefix> {
        match &e.kind {
            ast::ExprKind::Name(symbol) => {
                let name = Ident {
                    name: *symbol,
                    span: e.span,
                };
                match self.find(*symbol)? {
                    Named::Param(ty) => {
                        if let Some((_, def)) =
                            self.scope.names.iter().rev().find(|(n, _)| n == symbol)
                        {
                            self.c.index.refer(e.span, *def);
                        }
                        Some(Prefix::Type(TypeOrName::Type(ty)))
                    }
                    Named::Need(i) => {
                        let need = &mut self.needs[i];
                        let what = need.what;
                        match what {
                            Needed::Service(id) => {
                                need.used = true;
                                self.c.index.refer(e.span, self.c.services[id].place.def);
                                Some(Prefix::Need(i))
                            }
                            _ => None,
                        }
                    }
                    Named::Entry(entry) => self.entry_prefix(entry, name),
                    _ => None,
                }
            }
            ast::ExprKind::SelfValue if self.self_var.is_none() && self.instance.is_some() => {
                Some(Prefix::Instance)
            }
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } => match self.module_prefix(object)? {
                Prefix::Module(module) => {
                    let Some(entry) = self.c.module_item(module, *name, self.env.module) else {
                        return Some(Prefix::Error);
                    };
                    self.entry_prefix(entry, *name)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a chain of names starts with a module, without a report if it doesn't.
    fn module_prefix(&mut self, e: &'a ast::Expr) -> Option<Prefix> {
        let mut root = e;
        while let ast::ExprKind::Member { object, .. } = &root.kind {
            root = object;
        }
        let ast::ExprKind::Name(symbol) = &root.kind else {
            return None;
        };
        match self.find(*symbol)? {
            Named::Entry(Entry {
                def: Def::Module(_),
                ..
            }) => self.prefix(e),
            _ => None,
        }
    }

    fn entry_prefix(&mut self, entry: Entry, name: Ident) -> Option<Prefix> {
        let prefix = match entry.def {
            Def::Module(module) => Prefix::Module(module),
            Def::Type(def) => Prefix::Type(self.type_named(def)),
            Def::Error => Prefix::Error,
            Def::Service(_) => {
                self.not_consumed(name, "service");
                Prefix::Error
            }
            Def::Trait(_) => {
                self.not_a_value(entry.def, name.span);
                Prefix::Error
            }
            Def::Other(_) => {
                self.later(name.span);
                Prefix::Error
            }
            Def::Const(_) | Def::Func(_) | Def::Context(_) => return None,
        };
        if let Some(def) = self.c.definition_of(entry.def) {
            self.c.index.refer(name.span, def);
        }
        Some(prefix)
    }

    /// A service or context that is used without saying so.
    fn not_consumed(&mut self, name: Ident, what: &str) {
        if !self.unknown.insert(name.name) {
            return;
        }
        if self.is_constant {
            self.report(
                Diagnostic::error(
                    "const.not_pure",
                    name.span,
                    format!("a constant can't use the {what} `{}`", name.name),
                )
                .note("constants are evaluated while compiling; a function with `needs`, a component or a service can use it"),
            );
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "context.not_consumed",
            name.span,
            format!(
                "the {what} `{}` is used, but nothing here says that it is needed",
                name.name
            ),
        );
        // Not once more for each function that is called.
        self.needs_wrong = true;
        if let Some(func) = self.func
            && self.default_of.is_none()
            && let Some(edit) = self.c.needs_edit(func, &[name.name])
        {
            diagnostic = diagnostic
                .note("`needs` tells callers and tests what a function depends on")
                .fix_edits(
                    FixStatus::Certain,
                    format!("add `{}` to `needs`", name.name),
                    vec![edit],
                );
        } else if self.instance.is_some() {
            diagnostic = diagnostic.note(format!(
                "`consume {}` in the component makes it known",
                name.name
            ));
        } else {
            diagnostic =
                diagnostic.note("only functions with `needs`, components and services can use it");
        }
        self.report(diagnostic);
    }

    // Reports

    /// A default that uses something which only exists in the function or struct itself.
    pub(super) fn default_uses(&mut self, name: Ident) {
        if !self.unknown.insert(name.name) {
            return;
        }
        let what = match self.default_of {
            _ if name.name == "self" => "`self`".to_string(),
            Some(DefaultOf::Field(..)) => format!("the field `{}`", name.name),
            _ => format!("the parameter `{}`", name.name),
        };
        self.report(
            Diagnostic::error(
                "call.default",
                name.span,
                format!(
                    "a default can't use {what}, because it is evaluated before that has a value"
                ),
            )
            .note("make it an optional with the default `none`, and choose the value inside"),
        );
    }

    /// Whether a name is one of those that a default can't use.
    fn is_beside_default(&mut self, name: Symbol) -> bool {
        match self.default_of {
            Some(DefaultOf::Param(func, _)) => {
                let sig = self.c.sig(func);
                if sig.params.iter().any(|p| p.name == name) {
                    return true;
                }
                match sig.this {
                    Some(this) => !self.c.value_members(this, name, &self.env).is_empty(),
                    None => false,
                }
            }
            Some(DefaultOf::Field(id, _)) => {
                let fields = &self.c.program.structs[id].fields;
                fields.iter().any(|f| f.name == name)
            }
            None => false,
        }
    }

    fn unknown(&mut self, name: Ident) {
        if self.is_beside_default(name.name) {
            self.default_uses(name);
            return;
        }
        if !self.unknown.insert(name.name) {
            return;
        }
        if let Some(this) = self.scope.this {
            let shown = self.show(this);
            let of_type = self
                .c
                .type_members(TypeOrName::Type(this), name.name, &self.env);
            if let Some(first) = of_type.first() {
                let what = match first {
                    Candidate::Member { id, .. } => self.c.members[*id].kind.what(),
                    _ => "a member",
                };
                let written = if self.c.has_params(this) {
                    "Self".to_string()
                } else {
                    shown
                };
                self.report(
                    Diagnostic::error(
                        "name.unknown",
                        name.span,
                        format!(
                            "`{}` is {what} of the type, so it needs the type before it",
                            name.name
                        ),
                    )
                    .fix(
                        FixStatus::Certain,
                        format!("use `{written}.{}`", name.name),
                        name.span.at_start(),
                        format!("{written}."),
                    ),
                );
                return;
            }
            if self.self_var.is_none() {
                let of_values = self.c.value_members(this, name.name, &self.env);
                if let Some(first) = of_values.first() {
                    let what = match first {
                        Candidate::Member { id, .. } => self.c.members[*id].kind.what(),
                        _ => "a member",
                    };
                    self.report(Diagnostic::error(
                        "name.unknown",
                        name.span,
                        format!(
                            "`{}` is {what} of a value, and static functions and constants have no `self`",
                            name.name
                        ),
                    ));
                    return;
                }
            }
        }
        let mut known: Vec<Symbol> = self.names.iter().map(|(n, _)| *n).collect();
        if let Some(var) = self.self_var {
            let ty = self.vars[var].ty;
            known.extend(self.c.member_names(ty, true, &self.env));
        }
        if let Some(instance) = &self.instance {
            known.extend(instance.members.keys());
        }
        self.c
            .unknown_name(name, self.env.module, Wanted::Value, &known);
    }

    /// Something with a name that isn't a value.
    pub(super) fn not_a_value(&mut self, def: Def, span: Span) {
        let what = self.c.what(def);
        let text = self.c.text(span);
        let mut diagnostic = Diagnostic::error(
            "name.not_a_value",
            span,
            format!("`{text}` is {what}, not a value"),
        );
        match def {
            Def::Module(_) => {
                diagnostic = diagnostic.note(format!("its items are used as `{text}.name`"));
            }
            Def::Service(_) => {
                diagnostic =
                    diagnostic.note(format!("its functions are called as `{text}.name(…)`"));
            }
            Def::Other(id) if self.c.others[id].is_view() => {
                diagnostic = diagnostic.fix(FixStatus::Likely, "make one", span.at_end(), "()");
            }
            _ => {}
        }
        self.report(diagnostic);
    }
}
