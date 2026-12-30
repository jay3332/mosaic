//! What a name in code stands for.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, Expr, ExprKind, FuncId, GlobalId, ServiceId, Ty, TyId};
use mosaic_syntax::ast::{self, Ident};

use super::instance::FACTS;
use super::members::{Object, Target};
use super::{Body, LocalName, VarId};
use crate::checker::{GlobalState, Mention};
use crate::comps::Change;
use crate::comps::{CellState, CodeRole, InstanceKind, InstanceName, Sort};
use crate::decl::{Def, Entry, Inside, Needed, OtherId, TypeDef};
use crate::effects::EffectKind;
use crate::members::{Candidate, TypeOrName};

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
    /// `dark`, `reduced_motion`, `can_hover`, `direction`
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
    Module(Inside),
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
                let group = Ident {
                    name: *symbol,
                    span: object.span,
                };
                if self.names_token(group, name) {
                    return Some(Root::Other);
                }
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
        let member = self.instance_name(name);
        self.names.iter().any(|(n, _)| *n == name) || member.is_some_and(|m| !self.is_kept(&m))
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

    /// `store()` for a service that leaves functions open: what to say about it isn't that `store` has to be consumed.
    pub(super) fn open_service(&mut self, name: Ident) -> Option<Target<'a>> {
        let Some(Named::Entry(entry)) = self.find(name.name) else {
            return None;
        };
        let Def::Service(id) = entry.def else {
            return None;
        };
        if self.c.services[id].made.is_some() {
            return None;
        }
        self.c.index.refer(name.span, self.c.services[id].place.def);
        Some(Target::NotAValue(entry.def))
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
        if name == crate::syms::sym().self_type {
            return self.scope.this.map(Named::Param);
        }
        if crate::collect::is_reserved(name, self.c.is_strict()) {
            return self.c.lookup(module, name).map(Named::Entry);
        }
        // With the small prelude, a group is no nearer than the names of the module.
        let is_strict = self.c.is_strict();
        if let Some(theme) = self.theme {
            if !is_strict && self.c.knows_group(module, name) {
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
        if let Some((ty, _)) = self.c.type_alone(name, &self.scope) {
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
            // It can have the name of a group. `names_token` says when the group is meant.
            if !is_default
                && let Some(found) = self.instance_name(name)
                && !self.is_kept(&found)
            {
                return Some(Named::Instance(found));
            }
            // A service has no tokens, so they hide nothing there.
            if !is_strict && self.has_facts() && self.c.knows_group(module, name) {
                return Some(Named::Group(name));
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
        let own = self.c.lookup_own(module, name);
        if own.is_none() && self.has_facts() {
            if let Some(fact) = FACTS.iter().find(|f| name == **f) {
                return Some(Named::Fact(fact));
            }
            if name == "window" {
                return Some(Named::Window);
            }
        }
        if is_strict && own.is_none() && self.c.knows_group(module, name) {
            return Some(Named::Group(name));
        }
        if let Some(entry) = own.or_else(|| self.c.known_in(module).get(&name).copied()) {
            return Some(Named::Entry(entry));
        }
        // Functions see the tokens of the place that calls them.
        if self.c.knows_group(module, name) {
            return Some(Named::Group(name));
        }
        // Tests and the app have nothing to say with that they need a service. Others hear that they have to.
        if let Some(entry) = self.c.behind_words.get(&name).copied() {
            return Some(Named::Entry(entry));
        }
        // Nobody sees the private names of another module, so they take nothing away from the ones here.
        let kept = self.instance_name(name).filter(|found| self.is_kept(found));
        kept.map(Named::Instance)
    }

    /// What `name` and `module.name` stand for, if that is an item of a module or a function of the component around the code,
    /// and how many of its type parameters are those of this component.
    pub(super) fn item(&mut self, e: &ast::Expr) -> Option<(Def, usize)> {
        let (first, name) = match &e.kind {
            ast::ExprKind::Name(name) => (*name, None),
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } => match &object.kind {
                ast::ExprKind::Name(module) => (*module, Some(name.name)),
                _ => return None,
            },
            _ => return None,
        };
        match (self.find(first)?, name) {
            (Named::Entry(entry), None) => Some((entry.def, 0)),
            (Named::Entry(entry), Some(name)) => {
                let entry = self.c.item_in(entry.def.inside()?, name)?;
                Some((entry.def, 0))
            }
            (Named::Instance(member), None) => {
                let InstanceKind::Func(func) = member.kind else {
                    return None;
                };
                let comp = self.comp()?;
                Some((Def::Func(func), self.c.comps[comp].env.generics.len()))
            }
            _ => None,
        }
    }

    /// Whether `group.name` is a token, also if a member of the component has the name of the group. A service has no tokens, so its own members are meant.
    /// With the small prelude, everything that has the name of the group is meant only if it has such a member.
    pub(super) fn names_token(&mut self, group: Ident, name: Symbol) -> bool {
        let module = self.env.module;
        if self.c.known_token(module, group.name, name).is_none()
            || !self.c.knows_group(module, group.name)
        {
            return false;
        }
        let is_strict = self.c.is_strict();
        match self.find(group.name) {
            Some(Named::Group(_)) => true,
            Some(Named::Instance(_)) if !is_strict || !self.has_facts() => self.has_facts(),
            Some(named) if is_strict => !self.has_member(&named, group.span, name),
            _ => false,
        }
    }

    /// Whether what a name stands for has a member. If its type isn't known, it can have it.
    fn has_member(&mut self, named: &Named, place: Span, name: Symbol) -> bool {
        let ty = match named {
            Named::Var(var) => self.vars[*var].ty,
            Named::Instance(member) => match member.kind {
                InstanceKind::Cell(cell, _) => {
                    let known = self.comp().map(|comp| &self.c.comps[comp].cells[cell]);
                    // `state space = space.md` can only mean the token.
                    if known.is_some_and(|info| info.state == CellState::Open && !info.typed) {
                        return false;
                    }
                    self.type_of_cell(cell, place)
                }
                InstanceKind::Func(_) | InstanceKind::Event(..) => return false,
            },
            Named::Entry(entry) => match entry.def {
                Def::Const(id) => self.type_of_global(id),
                Def::Func(_) => return false,
                def => {
                    let inside = def.inside();
                    return inside.is_none_or(|of| self.c.names_in(of).contains_key(&name));
                }
            },
            _ => return true,
        };
        ty == mosaic_ir::TypeTable::ERROR || !self.c.value_members(ty, name, &self.env).is_empty()
    }

    /// Whether the code belongs to something that is shown, so that it has tokens and knows its surroundings.
    pub(super) fn has_facts(&self) -> bool {
        self.comp()
            .is_some_and(|c| !matches!(self.c.comps[c].sort, Sort::Service(_) | Sort::Made))
    }

    /// Whether the code belongs to a service, which knows the facts that there are of all windows together.
    pub(super) fn is_in_service(&self) -> bool {
        self.comp()
            .is_some_and(|c| matches!(self.c.comps[c].sort, Sort::Service(_)))
    }

    /// What a name stands for that is called. `int(2.5)` stays a conversion after `let int = 1`, which is wrong by itself.
    /// A call of a service makes one, so it doesn't need a `consume`.
    pub(super) fn named_in_call(&mut self, name: Ident) -> Target<'a> {
        if crate::collect::is_reserved(name.name, self.c.is_strict())
            && let Some(Named::Var(var)) = self.find(name.name)
            && !matches!(self.c.kind(self.vars[var].ty), Ty::Func { .. })
            && let Some(entry) = self.c.lookup(self.env.module, name.name)
        {
            return self.entry(entry, name);
        }
        self.meaning(name, true)
    }

    /// The type before the `.` in `int.parse(text)` after `let int = 1`, if only the type has the member.
    pub(super) fn type_with_taken_name(
        &mut self,
        object: &ast::Expr,
        name: Ident,
    ) -> Option<TypeOrName> {
        let ast::ExprKind::Name(symbol) = object.kind else {
            return None;
        };
        if !crate::collect::is_reserved(symbol, self.c.is_strict()) {
            return None;
        }
        let Some(Named::Var(var)) = self.find(symbol) else {
            return None;
        };
        let ty = self.vars[var].ty;
        if !self.c.value_members(ty, name.name, &self.env).is_empty() {
            return None;
        }
        let entry = self.c.lookup(self.env.module, symbol)?;
        let Def::Type(def) = entry.def else {
            return None;
        };
        let of = self.type_named(def);
        let found = self.c.type_members(of, name.name, &self.env);
        if found.is_empty() {
            return None;
        }
        if let Some(def) = self.c.definition_of(entry.def) {
            self.c.index.refer(object.span, def);
        }
        Some(of)
    }

    /// What a name by itself stands for.
    pub(super) fn named(&mut self, name: Ident) -> Target<'a> {
        self.meaning(name, false)
    }

    fn meaning(&mut self, name: Ident, is_called: bool) -> Target<'a> {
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
            Some(Named::Consumed(i)) => self.consumed_value(i, name),
            Some(Named::Fact(fact)) => Target::Value(self.fact(fact, name.span)),
            Some(Named::Group(group)) => {
                self.group_alone(group, name.span);
                Target::Error
            }
            Some(Named::Window) => {
                self.report(Diagnostic::error(
                    "name.not_a_value",
                    name.span,
                    "`window` isn't a value; it has the parts `window.width`, `window.height`, `window.visible`, `window.active` and `window.full_screen`",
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
                match entry.def {
                    Def::Service(_) if is_called => Target::NotAValue(entry.def),
                    _ => self.entry(entry, name),
                }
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
            let what = match name {
                "self.width" | "self.height" => "the size",
                _ => "what people do with it,",
            };
            self.not_in_default(Symbol::new(name), what, span);
            return self.error(span);
        }
        let is_size = matches!(name, "self.width" | "self.height");
        if is_size && self.size_comes_otherwise(name, span) {
            return self.error(span);
        }
        let cell = self.c.fact_cell(comp, name);
        if is_size {
            self.c.comps[comp].sizes.push((Symbol::new(name), span));
        }
        self.effect(EffectKind::Read(Symbol::new(name)), span);
        let ty = self.c.program.comps[comp].cells[cell].ty;
        Expr::new(ExprKind::Cell(cell), ty, span)
    }

    /// `color` without a token after it.
    fn group_alone(&mut self, group: Symbol, span: Span) {
        let diagnostic = Diagnostic::error(
            "name.not_a_value",
            span,
            format!("`{group}` is a group of tokens, not a value"),
        );
        let diagnostic = if let Some(hidden) =
            self.c.modules[self.env.module].names.get(&group).copied()
        {
            self.hidden_by_group(group, hidden, span)
        } else {
            let tokens = self.c.known_tokens(self.env.module, group);
            match tokens.iter().map(|(name, _)| name.as_str()).min() {
                Some(first) => diagnostic.note(format!("a token is written as `{group}.{first}`")),
                None => diagnostic,
            }
        };
        self.report(diagnostic);
    }

    /// `look(3)` in a component, where the module has a function with the name of a group.
    fn hidden_by_group(&mut self, group: Symbol, hidden: Entry, span: Span) -> Diagnostic {
        let what = self.c.what(hidden.def);
        let what = what.split_once(' ').map_or(what, |(_, what)| what);
        let mut diagnostic = Diagnostic::error(
            "name.not_a_value",
            span,
            format!("`{group}` is a group of tokens here, not the {what} with this name"),
        );
        let def = self.c.definition_of(hidden.def);
        if let Some(def) = def {
            // Another name is for all uses, and this is one.
            self.c.index.refer(span, def);
            let declared = self.c.index.definitions[def].span;
            diagnostic = diagnostic.label(declared, format!("the {what} needs another name"));
        }
        if let Some(origin) = self.c.origin_of_group(self.env.module, group) {
            diagnostic = diagnostic.label(origin, "the group is declared here");
        }
        // Elsewhere an `import` would have the old name.
        let new = match hidden.def {
            Def::Func(_) => format!("{group}_of"),
            _ => format!("{group}_value"),
        };
        let new = Symbol::new(&new);
        let is_free = !self.c.modules[self.env.module].names.contains_key(&new);
        if hidden.import.is_none() && !hidden.exported && is_free {
            let title = format!("give the {what} another name");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, hidden.span, new.as_str());
        }
        diagnostic
    }

    /// `color.accent`
    pub(super) fn token(&mut self, group: Ident, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        self.tokens_here(name.span, group.name);
        let module = self.env.module;
        let Some(id) = self.c.known_token(module, group.name, name.name) else {
            self.c.unknown_token(module, group, name, self.theme);
            return Target::Error;
        };
        self.c.uses_token(module, id);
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
                self.part_read(*cell, name, span);
                let ty = self.type_of_cell(*cell, span);
                self.track_cell(*cell, name, ty, *change);
                self.effect(EffectKind::Read(name), span);
                Target::Value(Expr::new(ExprKind::Cell(*cell), ty, span))
            }
            InstanceKind::Func(func) => {
                // It has the type parameters of the component. Those of the function around the call are others.
                let shared = self
                    .comp()
                    .map(|comp| self.c.comps[comp].env.generics.len());
                let own = self.env.generics.iter().take(shared.unwrap_or(0));
                let own = own.enumerate();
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
            Def::Service(id) => {
                if !self.names_itself(id, name, None) {
                    self.not_consumed(name, "service");
                }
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
    pub(super) fn type_named(&mut self, def: TypeDef) -> TypeOrName {
        if self.c.type_params(def).is_empty() {
            TypeOrName::Type(self.c.applied(def, Vec::new()))
        } else {
            TypeOrName::Name(def)
        }
    }

    /// The value of a constant.
    pub(super) fn global(&mut self, id: GlobalId, span: Span) -> Expr {
        self.mention(Mention::Const(id), span);
        let ty = self.type_of_global(id);
        Expr::new(ExprKind::Global(id), ty, span)
    }

    /// The type of a constant, whose value may have to be checked for it.
    fn type_of_global(&mut self, id: GlobalId) -> TyId {
        if self.c.program.globals[id].ty == mosaic_ir::TypeTable::ERROR
            && self.c.globals[id].state == GlobalState::New
        {
            self.c.global(id);
        }
        self.c.program.globals[id].ty
    }

    /// What a component consumes, as a value.
    pub(super) fn consumed_value(&mut self, i: usize, name: Ident) -> Target<'a> {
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

    /// What a component consumes, in front of a `.`.
    fn consumed_service(&mut self, i: usize, at: Span) -> Option<Prefix> {
        let comp = self.comp()?;
        let found = &mut self.c.comps[comp].consumed[i];
        let Needed::Service(id) = found.what else {
            return None;
        };
        found.used = true;
        self.c.index.refer(at, self.c.services[id].place.def);
        Some(Prefix::Service(id))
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
                    Named::Consumed(i) => self.consumed_service(i, e.span),
                    Named::Group(group) => Some(Prefix::Group(group)),
                    Named::Window => Some(Prefix::Window),
                    Named::Entry(entry) => self.entry_prefix(entry, name, e.span),
                    _ => None,
                }
            }
            ast::ExprKind::SelfValue if self.self_var.is_none() && self.inside.is_some() => {
                Some(Prefix::Instance)
            }
            // `self.store`
            ast::ExprKind::Member { object, name, .. }
                if matches!(object.kind, ast::ExprKind::SelfValue) && self.self_var.is_none() =>
            {
                let i = self.consumed(name.name)?;
                self.consumed_service(i, name.span)
            }
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } if self.starts_with_type(object) => {
                let Some(Prefix::Type(TypeOrName::Type(ty))) = self.prefix(object) else {
                    return None;
                };
                let found = self.c.types_named(ty, name.name, &self.scope);
                let (found, def) = found.into_iter().next()?;
                if let Some(def) = def {
                    self.c.index.refer(name.span, def);
                }
                Some(Prefix::Type(TypeOrName::Type(found)))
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
                    self.entry_prefix(entry, *name, e.span)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a chain of names starts with a type, such as `S` in `S.Item.zero`.
    fn starts_with_type(&mut self, e: &ast::Expr) -> bool {
        let mut root = e;
        while let ast::ExprKind::Member { object, .. } = &root.kind {
            root = object;
        }
        let ast::ExprKind::Name(symbol) = &root.kind else {
            return false;
        };
        matches!(
            self.find(*symbol),
            Some(
                Named::Param(_)
                    | Named::Entry(Entry {
                        def: Def::Type(_),
                        ..
                    })
            )
        )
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
                def: Def::Module(_) | Def::Public(_) | Def::Other(_),
                ..
            }) => self.prefix(e),
            _ => None,
        }
    }

    fn entry_prefix(&mut self, entry: Entry, name: Ident, whole: Span) -> Option<Prefix> {
        let prefix = match entry.def {
            Def::Module(id) => Prefix::Module(Inside::Module(id)),
            Def::Public(id) => Prefix::Module(Inside::Public(id)),
            Def::Type(def) => Prefix::Type(self.type_named(def)),
            Def::Error => Prefix::Error,
            Def::Service(id) if self.test.is_some() => Prefix::Service(id),
            Def::Service(id) if self.names_itself(id, name, Some(whole)) => {
                // Then other mistakes in what the code does with it are found at once.
                Prefix::Instance
            }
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
            Def::Func(func) if self.c.lang.asset == Some(func) => {
                Prefix::Module(Inside::Module(self.c.lang.asset_members?))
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
}
