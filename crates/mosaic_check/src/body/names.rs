//! What a name in code stands for.

use mosaic_abi::Interaction;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, Expr, ExprKind, FuncId, GlobalId, ServiceId, Ty, TyId};
use mosaic_syntax::ast::{self, Ident};

use super::instance::FACTS;
use super::members::{Object, Target};
use super::{Body, LocalName, VarId};
use crate::checker::{GlobalState, Mention};
use crate::comps::Change;
use crate::comps::{CodeRole, InstanceKind, InstanceName, Sort};
use crate::decl::{Def, DefaultOf, Entry, ModuleId, Needed, OtherId, TypeDef};
use crate::effects::EffectKind;
use crate::members::{Candidate, TypeOrName, Written};
use crate::types::Wanted;

/// What was found for a name.
enum Named {
    Var(VarId),
    Need(usize),
    /// A type parameter.
    Param(TyId),
    /// A group of tokens.
    Group(Symbol),
    /// A member of the component around the code.
    Instance(InstanceName),
    /// Something that the component consumes, by its place.
    Consumed(usize),
    /// `dark`, `reduced_motion`, `direction`
    Fact(&'static str),
    /// `window`
    Window,
    /// A function of the theme around the code.
    ThemeFunc(FuncId),
    /// A member of `self`.
    Member(VarId, Vec<Candidate>),
    Entry(Entry),
}

/// Something before a `.` that isn't a value.
pub(super) enum Prefix {
    Module(ModuleId),
    Type(TypeOrName),
    Service(ServiceId),
    /// A component, for its events.
    Other(OtherId),
    /// `self` in a component.
    Instance,
    /// `window`, whose size a component can use.
    Window,
    /// A group of tokens.
    Group(Symbol),
    /// Reported.
    Error,
}

/// What a place that `bind` changes starts with.
pub(super) enum Root {
    /// Nothing has the name.
    Unknown,
    /// A member of the component.
    Instance(InstanceName),
    /// A variable, which in views is a cell.
    Var(Option<CellId>),
    /// Something of this service.
    Service(Symbol),
    Other,
}

impl<'a> Body<'_, 'a> {
    /// What a name at the start of a place is.
    pub(super) fn root(&mut self, name: Symbol) -> Root {
        match self.find(name) {
            None => Root::Unknown,
            Some(Named::Instance(member)) => Root::Instance(member),
            Some(Named::Var(var)) => Root::Var(self.vars[var].cell),
            Some(_) => Root::Other,
        }
    }

    /// The same for `object.name`, if the object isn't a value.
    pub(super) fn root_member(&mut self, object: &'a ast::Expr, name: Symbol) -> Option<Root> {
        match &object.kind {
            ast::ExprKind::SelfValue if self.self_var.is_none() && self.inside.is_some() => {
                Some(match self.instance_name(name) {
                    Some(member) => Root::Instance(member),
                    None if matches!(name.as_str(), "width" | "height") => Root::Other,
                    None => Root::Unknown,
                })
            }
            ast::ExprKind::Name(symbol) => {
                let what = match self.find(*symbol)? {
                    Named::Need(i) => self.needs[i].what,
                    Named::Consumed(i) => {
                        let comp = self.comp()?;
                        self.c.comps[comp].consumed[i].what
                    }
                    Named::Param(_) | Named::Group(_) | Named::Window => return Some(Root::Other),
                    Named::Entry(entry) => {
                        let is_value = matches!(entry.def, Def::Const(_) | Def::Context(_));
                        return (!is_value).then_some(Root::Other);
                    }
                    _ => return None,
                };
                match what {
                    Needed::Service(id) => Some(Root::Service(self.c.program.services[id].name)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Whether a name means a variable or a member of the component around the code, before anything else.
    pub(super) fn is_near(&self, name: Symbol) -> bool {
        self.names.iter().any(|(n, _)| *n == name) || self.instance_name(name).is_some()
    }

    /// Whether a name belongs to the standard library, and not to the code around.
    pub(super) fn is_of_std(&mut self, name: Symbol) -> bool {
        let Some(Named::Entry(entry)) = self.find(name) else {
            return false;
        };
        let Some(def) = self.c.definition_of(entry.def) else {
            // Built into the language.
            return true;
        };
        let file = self.c.index.definitions[def].span.file;
        self.c.project.is_std(file)
    }

    /// Whether a name has a value of a type here.
    pub(super) fn has_value_called(&mut self, name: Symbol, ty: TyId) -> bool {
        match self.find(name) {
            Some(Named::Var(var)) => self.vars[var].ty == ty,
            Some(Named::Instance(member)) => match (member.kind, self.comp()) {
                (InstanceKind::Cell(cell, _), Some(comp)) => {
                    self.c.program.comps[comp].cells[cell].ty == ty
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether a name stands for a service here, or for `window` as a component knows it.
    pub(super) fn stands_for_service(&mut self, name: Symbol) -> bool {
        let need = match self.find(name) {
            Some(Named::Window) => return true,
            Some(Named::Entry(entry)) => return matches!(entry.def, Def::Service(_)),
            Some(Named::Need(i)) => self.needs[i].what,
            Some(Named::Consumed(i)) => match self.comp() {
                Some(comp) => self.c.comps[comp].consumed[i].what,
                None => return false,
            },
            _ => return false,
        };
        matches!(need, Needed::Service(_))
    }

    /// Whether a name means something here already.
    pub(super) fn is_known(&mut self, name: Symbol) -> bool {
        self.find(name).is_some()
    }

    /// The member of the component that a name stands for by itself.
    pub(super) fn member_here(&mut self, name: Symbol) -> Option<InstanceName> {
        match self.find(name)? {
            Named::Instance(member) => Some(member),
            _ => None,
        }
    }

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
        if let Some(theme) = self.theme {
            if self.c.knows_group(module, name) {
                return Some(Named::Group(name));
            }
            if let Some(func) = self.c.themes.infos[theme].funcs.get(&name) {
                return Some(Named::ThemeFunc(*func));
            }
        }
        let param = self.scope.names.iter().rposition(|(n, _)| *n == name);
        if let Some(i) = param {
            let ty = self.c.ty(Ty::Param(i as u32, name));
            return Some(Named::Param(ty));
        }
        if let Some(comp) = self.comp() {
            let sort = self.c.comps[comp].sort;
            // The default of a parameter doesn't see the others, as in a function.
            let is_default =
                matches!(sort, Sort::Template(_)) && self.role == Some(CodeRole::Default);
            if let Sort::Template(id) = sort
                && !is_default
                && let Some(param) = self.c.template_param(id, name)
            {
                return Some(Named::Instance(param));
            }
            if sort != Sort::Made && self.c.knows_group(module, name) {
                return Some(Named::Group(name));
            }
            if !is_default && let Some(found) = self.instance_name(name) {
                return Some(Named::Instance(found));
            }
            if let Some(i) = self.consumed(name) {
                return Some(Named::Consumed(i));
            }
        }
        if let Some(var) = self.self_var
            && self.default_of.is_none()
        {
            let ty = self.vars[var].ty;
            let found = self.c.members_alone(ty, name, &self.env);
            if !found.is_empty() {
                return Some(Named::Member(var, found));
            }
        }
        if self.has_facts() {
            if let Some(fact) = FACTS.iter().find(|f| name == **f) {
                return Some(Named::Fact(fact));
            }
            if name == "window" {
                return Some(Named::Window);
            }
        }
        if let Some(entry) = self.c.lookup(module, name) {
            return Some(Named::Entry(entry));
        }
        // Functions see the tokens of the place that calls them.
        let is_group = self.c.knows_group(module, name);
        is_group.then_some(Named::Group(name))
    }

    /// Whether the code belongs to something that is shown.
    pub(super) fn has_facts(&self) -> bool {
        self.comp()
            .is_some_and(|c| !matches!(self.c.comps[c].sort, Sort::Service(_) | Sort::Made))
    }

    /// What a name by itself stands for.
    pub(super) fn named(&mut self, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        self.values_here(name.span);
        match self.find(name.name) {
            None => {
                self.unknown(name);
                // Everything else is checked as if a missing import was there.
                match self.unknown.get(&name.name).copied().flatten() {
                    Some(entry) => self.entry(entry, name),
                    None => Target::Error,
                }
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
            Some(Named::Consumed(i)) => {
                let Some(comp) = self.comp() else {
                    return Target::Error;
                };
                let found = &mut self.c.comps[comp].consumed[i];
                found.used = true;
                let what = found.what;
                match what {
                    Needed::Error => Target::Error,
                    Needed::Context(id) => {
                        let def = self.c.contexts[id].def;
                        self.c.index.refer(name.span, def);
                        match self.consumed_context(what, name.span) {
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
            Some(Named::Fact(fact)) => Target::Value(self.fact(fact, name.span)),
            Some(Named::Group(group)) => {
                self.group_alone(group, name.span);
                Target::Error
            }
            Some(Named::Window) => {
                self.report(Diagnostic::error(
                    "name.not_a_value",
                    name.span,
                    "`window` isn't a value; it has the parts `window.width` and `window.height`",
                ));
                Target::Error
            }
            Some(Named::Param(ty)) => Target::Type(TypeOrName::Type(ty)),
            Some(Named::ThemeFunc(func)) => {
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                Target::Func {
                    func,
                    known: Vec::new(),
                    this: None,
                }
            }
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
    pub(super) fn context(&mut self, id: mosaic_ir::ContextId, span: Span) -> Option<Expr> {
        if let Some((_, var)) = self.contexts.iter().find(|(c, _)| *c == id) {
            return Some(self.read(*var, span));
        }
        let what = Needed::Context(id);
        if let Some(need) = self.needs.iter_mut().find(|n| n.what == what) {
            need.used = true;
        }
        let found = self.consumed_context(what, span);
        found.or_else(|| self.context_in_test(id, span))
    }

    /// A fact about the window or the instance.
    pub(super) fn fact(&mut self, name: &'static str, span: Span) -> Expr {
        let Some(comp) = self.comp() else {
            return self.error(span);
        };
        if self.role == Some(CodeRole::Default) && name.starts_with("self.") {
            self.not_in_default(Symbol::new(name), "the size", span);
            return self.error(span);
        }
        let cell = self.c.fact_cell(comp, name);
        if name.starts_with("self.") {
            self.c.comps[comp].sizes.push((Symbol::new(name), span));
        }
        self.effect(EffectKind::Read(Symbol::new(name)), span);
        let ty = self.c.program.comps[comp].cells[cell].ty;
        Expr::new(ExprKind::Cell(cell), ty, span)
    }

    /// `color` without a token after it.
    fn group_alone(&mut self, group: Symbol, span: Span) {
        let mut diagnostic = Diagnostic::error(
            "name.not_a_value",
            span,
            format!("`{group}` is a group of tokens, not a value"),
        );
        diagnostic = if self.instance_name(group).is_some() {
            let shown = format!("self.{group}");
            diagnostic.fix(
                FixStatus::Certain,
                format!("use the member with this name: `{shown}`"),
                span,
                shown,
            )
        } else {
            let tokens = self.c.tokens.groups[&group].keys();
            match tokens.map(|n| n.as_str()).min() {
                Some(first) => diagnostic.note(format!("a token is written as `{group}.{first}`")),
                None => diagnostic,
            }
        };
        self.report(diagnostic);
    }

    /// `color.accent`
    pub(super) fn token(&mut self, group: Symbol, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        self.tokens_here(name.span, group);
        let Some(id) = self.c.tokens.groups[&group].get(&name.name).copied() else {
            // The member that the group hides may be meant.
            self.c.unknown_token(group, name);
            return Target::Error;
        };
        let def = self.c.tokens.infos[id].def;
        self.c.index.refer(name.span, def);
        if !self.has_theme(name.span) {
            return Target::Error;
        }
        let ty = self.c.token_type(id);
        self.effect(EffectKind::Token(id), name.span);
        Target::Value(Expr::new(ExprKind::Token(id), ty, name.span))
    }

    pub(super) fn instance_member(&mut self, member: &InstanceName, span: Span) -> Target<'a> {
        let name = self.c.index.definitions[member.def].name;
        if let Some(comp) = self.comp()
            && self.is_private_elsewhere(member, comp, Ident { name, span })
        {
            return Target::Error;
        }
        self.c.index.refer(span, member.def);
        if let Some(comp) = self.comp() {
            self.c.comps[comp].used.insert(name);
        }
        if self.role == Some(CodeRole::Default) {
            let what = match &member.kind {
                InstanceKind::Cell(_, Change::Property) => None,
                InstanceKind::Cell(_, Change::Assigned) => Some("the state"),
                InstanceKind::Cell(_, Change::Derived) => Some("the computed value"),
                InstanceKind::Func(_) => Some("the function"),
                InstanceKind::Event(..) => Some("the event"),
            };
            if let Some(what) = what {
                self.not_in_default(name, what, span);
                return Target::Error;
            }
        }
        match &member.kind {
            InstanceKind::Cell(cell, change) => {
                let ty = self.type_of_cell(*cell, span);
                self.track_cell(*cell, name, ty, *change);
                self.effect(EffectKind::Read(name), span);
                Target::Value(Expr::new(ExprKind::Cell(*cell), ty, span))
            }
            InstanceKind::Func(func) => {
                // It has the type parameters of the component.
                let own = self.env.generics.iter().enumerate();
                let own: Vec<_> = own
                    .map(|(i, name)| mosaic_ir::Ty::Param(i as u32, name.name))
                    .collect();
                let known = own.into_iter().map(|ty| Some(self.c.ty(ty))).collect();
                Target::Func {
                    func: *func,
                    known,
                    this: None,
                }
            }
            InstanceKind::Event(number, sig) => Target::Event(*number, sig.clone()),
        }
    }

    /// What an item of a module stands for in an expression.
    pub(super) fn entry(&mut self, entry: Entry, name: Ident) -> Target<'a> {
        match entry.def {
            Def::Error => Target::Error,
            Def::Func(func) if self.c.is_foreign_const(func) => {
                self.effect(EffectKind::Call(func), name.span);
                let ty = self.c.program.funcs[func].ret;
                let read = ExprKind::Call(func, Vec::new(), Vec::new());
                Target::Value(Expr::new(read, ty, name.span))
            }
            Def::Func(func) => Target::Func {
                func,
                known: Vec::new(),
                this: None,
            },
            Def::Const(global) => Target::Value(self.global(global, name.span)),
            Def::Type(def) => Target::Type(self.type_named(def)),
            Def::Other(id) if self.c.others[id].is_gesture() => Target::NotAValue(entry.def),
            Def::Other(id) => match self.c.theme_named(id, name.span) {
                Some(theme) => Target::Value(theme),
                None => Target::Other(id),
            },
            Def::Service(_) if self.test.is_some() => Target::NotAValue(entry.def),
            Def::Service(_) => {
                self.not_consumed(name, "service");
                Target::Error
            }
            Def::Context(id) => {
                if let Some(value) = self.context_in_test(id, name.span) {
                    return Target::Value(value);
                }
                self.not_consumed(name, "context");
                let ty = self.c.program.contexts[id].ty;
                Target::Value(Expr::new(ExprKind::Error, ty, name.span))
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
    pub(super) fn global(&mut self, id: GlobalId, span: Span) -> Expr {
        self.mention(Mention::Const(id), span);
        if self.c.program.globals[id].ty == mosaic_ir::TypeTable::ERROR
            && self.c.globals[id].state == GlobalState::New
        {
            self.c.global(id);
        }
        let ty = self.c.program.globals[id].ty;
        Expr::new(ExprKind::Global(id), ty, span)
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
                                Some(Prefix::Service(id))
                            }
                            _ => None,
                        }
                    }
                    Named::Consumed(i) => {
                        let comp = self.comp()?;
                        let found = &mut self.c.comps[comp].consumed[i];
                        match found.what {
                            Needed::Service(id) => {
                                found.used = true;
                                self.c.index.refer(e.span, self.c.services[id].place.def);
                                Some(Prefix::Service(id))
                            }
                            _ => None,
                        }
                    }
                    Named::Group(group) => Some(Prefix::Group(group)),
                    Named::Window => Some(Prefix::Window),
                    Named::Entry(entry) => self.entry_prefix(entry, name),
                    _ => None,
                }
            }
            ast::ExprKind::SelfValue if self.self_var.is_none() && self.inside.is_some() => {
                Some(Prefix::Instance)
            }
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } => match self.module_prefix(object)? {
                Prefix::Other(id) => {
                    if !self.c.is_event_type(id, name.name) {
                        return None;
                    }
                    let events = self.c.event_enum(id)?;
                    self.c.index.refer(name.span, self.c.enums[events].def);
                    Some(Prefix::Type(self.type_named(TypeDef::Enum(events))))
                }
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

    /// Whether a chain of names starts with a module or component, without a report if it doesn't.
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
                def: Def::Module(_) | Def::Other(_),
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
            Def::Service(id) if self.test.is_some() => Prefix::Service(id),
            Def::Service(id) => {
                self.not_consumed(name, "service");
                // Then other mistakes in what the code does with it are found at once.
                if self.is_constant || self.role == Some(CodeRole::Default) {
                    Prefix::Error
                } else {
                    Prefix::Service(id)
                }
            }
            Def::Trait(_) => {
                self.not_a_value(entry.def, name.span);
                Prefix::Error
            }
            // The name of a theme is a value.
            Def::Other(id) if self.c.themes.by_item.contains_key(&id) => return None,
            Def::Other(id) => Prefix::Other(id),
            Def::Const(_) | Def::Func(_) | Def::Context(_) => return None,
        };
        if let Some(def) = self.c.definition_of(entry.def) {
            self.c.index.refer(name.span, def);
        }
        Some(prefix)
    }

    /// A service or context that is used without saying so.
    fn not_consumed(&mut self, name: Ident, what: &str) {
        if !self.is_first_unknown(name.name) {
            return;
        }
        if self.role == Some(CodeRole::Default) && what == "service" {
            self.not_in_default(name.name, "the service", name.span);
            return;
        }
        if self.is_constant {
            let (of, all) = match self.theme {
                Some(_) => ("a token", "values of tokens"),
                None => ("a constant", "constants"),
            };
            self.report(
                Diagnostic::error(
                    "const.not_pure",
                    name.span,
                    format!("{of} can't use the {what} `{}`", name.name),
                )
                .note(format!("{all} are evaluated while compiling; a function with `needs`, a component or a service can use it")),
            );
            return;
        }
        // A name in `needs` or `consume` that doesn't exist was meant to be this one.
        let in_needs = self.needs.iter().any(|n| n.what == Needed::Error);
        let in_comp = self.comp().is_some_and(|comp| {
            let mut consumed = self.c.comps[comp].consumed.iter();
            consumed.any(|c| c.what == Needed::Error)
        });
        if in_needs || in_comp {
            self.needs_wrong = true;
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
            && let Some(ast) = self.c.funcs[func].source.func()
            && ast.is_mutating
        {
            let why = "a `mutating` function only changes its value, so it can't have `needs`";
            self.report(diagnostic.note(why).note(format!(
                "ask `{}` where `{}` is called, and give it what comes out as a parameter",
                name.name, ast.name.name
            )));
            return;
        }
        if let Some(func) = self.func
            && self.default_of.is_none()
            && !self.c.is_in_drawing(func)
            && let Some(edit) = self.c.needs_edit(func, &[name.name])
        {
            diagnostic = diagnostic
                .note("`needs` tells callers and tests what a function depends on")
                .fix_edits(
                    FixStatus::Certain,
                    format!("add `{}` to `needs`", name.name),
                    vec![edit],
                );
        } else if let Some(comp) = self.comp()
            && self.c.comps[comp].sort != Sort::Made
        {
            diagnostic = self.c.with_consume(comp, diagnostic, &[name.name]);
            self.c.comps[comp].missing.insert(name.name);
        } else {
            diagnostic =
                diagnostic.note("only functions with `needs`, components and services can use it");
        }
        self.report(diagnostic);
    }

    // Reports

    /// A default that uses something which only exists in the function or struct itself.
    pub(super) fn default_uses(&mut self, name: Ident) {
        if !self.is_first_unknown(name.name) {
            return;
        }
        let what = match self.default_of {
            _ if name.name == "self" => "`self`".to_string(),
            Some(DefaultOf::Field(..)) => format!("the field `{}`", name.name),
            Some(DefaultOf::Part(..)) => format!("the part `{}`", name.name),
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
                    Some(this) => !self.c.members_alone(this, name, &self.env).is_empty(),
                    None => false,
                }
            }
            Some(DefaultOf::Field(id, _)) => {
                let fields = &self.c.program.structs[id].fields;
                fields.iter().any(|f| f.name == name)
            }
            Some(DefaultOf::Part(id, case, _)) => {
                let parts = &self.c.program.enums[id].cases[case as usize].payload;
                parts.iter().any(|(part, _)| *part == Some(name))
            }
            None => match self.comp().map(|comp| self.c.comps[comp].sort) {
                Some(Sort::Template(id)) if self.role == Some(CodeRole::Default) => {
                    self.c.template_param(id, name).is_some()
                }
                _ => false,
            },
        }
    }

    fn unknown(&mut self, name: Ident) {
        if self.is_beside_default(name.name) {
            self.default_uses(name);
            return;
        }
        if !self.is_first_unknown(name.name) {
            self.c.fix_again(name);
            return;
        }
        if self.report_meant(name) || self.report_setter(name) || self.report_let_of_view(name) {
            return;
        }
        if FACTS.iter().any(|f| name.name == **f) {
            self.fact_elsewhere(name.span);
            return;
        }
        if self.report_interaction(name, None) {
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
        // The pattern that should have given it a value was reported.
        if self.not_bound.contains(&name.name) {
            return;
        }
        if self.needs_self(name) {
            return;
        }
        let mut known: Vec<Symbol> = self.names.iter().map(|(n, _)| *n).collect();
        if let Some(var) = self.self_var {
            let ty = self.vars[var].ty;
            known.extend(self.c.member_names(ty, true, Written::Alone, &self.env));
        }
        if let Some(comp) = self.comp() {
            let info = &self.c.comps[comp];
            known.extend(info.members.keys());
            known.extend(info.consumed.iter().map(|c| c.name.name));
            known.extend(self.c.known_groups(self.env.module));
        }
        if self.in_rule {
            known.extend(Interaction::ALL.iter().map(|i| Symbol::new(i.name())));
        }
        self.uses_similar(name.name);
        let (module, wanted) = (self.env.module, Wanted::Value);
        let holds = Some(self.holds.kind);
        let missing = self.c.not_imported(name.name, module, wanted, holds);
        let missing = missing.map(|(_, def)| Entry {
            def,
            exported: true,
            span: name.span,
            import: None,
        });
        self.unknown.insert(name.name, missing);
        self.c.unknown_name(name, module, wanted, &known, holds);
        self.has_ended(name);
    }

    /// Whether a name wasn't reported as unknown in this code. From now on it was.
    pub(super) fn is_first_unknown(&mut self, name: Symbol) -> bool {
        let is_first = !self.unknown.contains_key(&name);
        if is_first {
            self.unknown.insert(name, None);
        }
        is_first
    }

    /// Reports a name that is a member of `self` from an `extend` that the module doesn't see.
    fn needs_self(&mut self, name: Ident) -> bool {
        let Some(var) = self.self_var.filter(|_| self.default_of.is_none()) else {
            return false;
        };
        let ty = self.vars[var].ty;
        let found = self.c.value_members(ty, name.name, &self.env);
        let place = match found.first() {
            Some(Candidate::Member { id, .. }) => Some(self.c.members[*id].span),
            Some(Candidate::Trait { .. }) => None,
            _ => return false,
        };
        let word = name.name;
        let mut diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("`{word}` comes from an `extend` of another module, so it needs `self.`"),
        );
        if let Some(place) = place {
            diagnostic = diagnostic.label(place, "it is here");
        }
        self.report(diagnostic.fix(
            FixStatus::Certain,
            format!("write `self.{word}`"),
            name.span.at_start(),
            "self.",
        ));
        true
    }

    /// Says where a name was known that is used after its block.
    fn has_ended(&mut self, name: Ident) {
        let before = self.vars.iter().rev().find(|var| {
            var.span.file == name.span.file
                && var.span.start < name.span.start
                && var.name == name.name
        });
        let Some(place) = before.map(|var| var.span) else {
            return;
        };
        let about_it = |d: &&mut Diagnostic| d.code == "name.unknown" && d.span == name.span;
        if let Some(diagnostic) = self.c.diagnostics.last_mut().filter(about_it) {
            // A similar name isn't meant.
            let fixes = &mut diagnostic.fixes;
            fixes.retain(|fix| fix.status == FixStatus::Certain);
            let message = format!("this `{}` is only known in its block", name.name);
            *diagnostic = diagnostic.clone().label(place, message);
        }
    }

    /// Whether `()` is enough to call a component.
    pub(super) fn needs_no_arguments(&mut self, view: OtherId) -> bool {
        let sig = self.c.view_sig(view);
        sig.is_some_and(|sig| {
            sig.sig.params.iter().all(|p| p.has_default) && sig.events.iter().all(|e| e.optional)
        })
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
            Def::Other(id) if self.c.others[id].is_gesture() => {
                diagnostic = diagnostic.note(attaches(text));
            }
            Def::Other(id)
                if (self.c.others[id].is_view() || self.c.others[id].is_service())
                    && !self.is_constant =>
            {
                diagnostic = match self.needs_no_arguments(id) {
                    true => diagnostic.fix(FixStatus::Likely, "make one", span.at_end(), "()"),
                    false => diagnostic.note(format!("`{text}(…)` makes one")),
                };
            }
            Def::Other(id) => match self.c.others[id].item.kind {
                ast::ItemKind::Gesture(_) => {
                    diagnostic = diagnostic.note(format!(
                        "`use {text}(…)` in the arguments of a view attaches it"
                    ));
                }
                ast::ItemKind::Template(_) => {
                    diagnostic = diagnostic.note(format!(
                        "`use {text}(…)` in the arguments of a view gives it this look"
                    ));
                }
                ast::ItemKind::Service(_) if !self.is_constant => {
                    diagnostic = diagnostic.note(format!("`{text}(…)` makes one"));
                }
                _ => {}
            },
            _ => {}
        }
        self.report(diagnostic);
    }
}

/// How a gesture is used, for messages.
pub(super) fn attaches(gesture: &str) -> String {
    format!("`use {gesture}` among the arguments of a view attaches it")
}
