//! What could stand in the place of a name, for an editor that asks: see [`crate::look`].

use mosaic_abi::{EventId, Interaction};
use mosaic_base::{Span, Symbol};
use mosaic_ir::{CellKind, CompId, ServiceId, Ty, TyId, TypeTable, ViewKind};

use super::infer::Given;
use super::instance::FACTS;
use super::spec::Subject;
use super::{Body, LocalName, Want};
use crate::checker::ServiceMember;
use crate::comps::specs::ANY;
use crate::comps::{Change, EventSig, InstanceKind, Sort, ViewSig};
use crate::decl::{MemberKind, Needed, Sig};
use crate::hash::Map;
use crate::look::{Called, Choice, ChoiceKind, Origin, Parameter, sorted};
use crate::members::{Candidate, TypeOrName, Written};
use crate::syms::sym;
use crate::types::Wanted;

impl<'a> Body<'_, 'a> {
    /// Notes everything that can be named where a value stands.
    pub(super) fn values_here(&mut self, name: Span) {
        if !self.c.is_here(name) {
            return;
        }
        let mut out = Vec::new();
        for (name, what) in self.names.clone().into_iter().rev() {
            let found = match what {
                LocalName::Var(var) => {
                    let var = &self.vars[var];
                    let ty = known(var.ty);
                    let definition = Some(var.def);
                    choice(name, ChoiceKind::Variable, ty, definition, Origin::Local)
                }
                LocalName::Need(i) => {
                    let Some(found) = self.needed(self.needs[i].what, name, Origin::Local) else {
                        continue;
                    };
                    found
                }
            };
            out.push(found);
        }
        for (i, (name, def)) in self.scope.names.iter().enumerate().rev() {
            let ty = self.c.program.types.intern(Ty::Param(i as u32, *name));
            let kind = ChoiceKind::Type;
            out.push(choice(*name, kind, Some(ty), Some(*def), Origin::Local));
        }
        if self.in_rule {
            for interaction in Interaction::ALL {
                out.push(fact(interaction.name(), TypeTable::BOOL));
            }
        }
        self.groups(&mut out);
        self.instance(&mut out);
        if let Some(var) = self.self_var
            && self.default_of.is_none()
        {
            let ty = self.vars[var].ty;
            let members = self.members_of(TypeOrName::Type(ty), true, Origin::Instance);
            out.extend(members);
        }
        if self.self_var.is_some() {
            let ty = self.self_var.map(|var| self.vars[var].ty);
            let kind = ChoiceKind::Variable;
            out.push(choice(sym().self_, kind, ty, None, Origin::Local));
        }
        let module = self.env.module;
        out.extend(self.c.module_choices(module, Wanted::Value));
        let wanted = self.implied.filter(|w| !self.c.is_open(*w));
        self.c.found_here(wanted, out);
        if let Some(wanted) = wanted {
            self.ready_values(wanted);
        }
    }

    /// Notes members of an expected type and tokens that have it.
    fn ready_values(&mut self, wanted: TyId) {
        let below = self.c.below_optionals(self.c.underlying(wanted));
        let below = self.c.underlying(below);
        let mut implied = self.members_of(TypeOrName::Type(below), false, Origin::Member);
        implied.retain(|c| c.ty == Some(below));
        let module = self.env.module;
        let groups = self.c.known_groups(module);
        let tokens = groups.flat_map(|group| {
            let tokens = self.c.known_tokens(module, group).into_iter();
            tokens.map(move |(name, id)| (id, group, name))
        });
        let mut all: Vec<_> = tokens.collect();
        all.sort_unstable_by_key(|(id, ..)| *id);
        let mut tokens = Vec::new();
        for (id, group, name) in all {
            if self.c.token_type(id) == below {
                let def = self.c.tokens.infos[id].def;
                let kind = ChoiceKind::Token;
                let origin = Origin::Instance;
                tokens.push((group, choice(name, kind, Some(below), Some(def), origin)));
            }
        }
        self.c.here.implied = implied;
        self.c.here.tokens = tokens;
    }

    /// Groups of tokens.
    fn groups(&mut self, out: &mut Vec<Choice>) {
        let groups = self.c.known_groups(self.env.module);
        let origin = Origin::Instance;
        let groups = groups.map(|name| choice(name, ChoiceKind::Group, None, None, origin));
        out.extend(sorted(groups.collect()));
    }

    /// Members of the component around the code, what it consumes, and facts that it knows.
    fn instance(&mut self, out: &mut Vec<Choice>) {
        let Some(comp) = self.comp() else {
            return;
        };
        let info = &self.c.comps[comp];
        let is_made = info.sort == Sort::Made;
        let consumed = info.consumed.clone();
        let mut found = self.members_of_comp(comp, Origin::Instance);
        for consumed in consumed.iter().filter(|c| c.is_everywhere) {
            found.extend(self.needed(consumed.what, consumed.name.name, Origin::Instance));
        }
        found.retain(|choice| self.is_in_sight(choice.name));
        if self.has_facts() {
            for name in FACTS {
                let direction = (name == "direction").then(|| self.c.enum_called("TextDirection"));
                found.push(fact(name, direction.flatten().unwrap_or(TypeTable::BOOL)));
            }
            let window = Symbol::new("window");
            let origin = Origin::Instance;
            found.push(choice(window, ChoiceKind::Group, None, None, origin));
        }
        if !is_made {
            let kind = ChoiceKind::Variable;
            found.push(choice(sym().self_, kind, None, None, Origin::Instance));
        }
        out.extend(sorted(found));
    }

    /// What a component or service declares.
    fn members_of_comp(&mut self, comp: CompId, origin: Origin) -> Vec<Choice> {
        let members = self.c.comps[comp].members.clone();
        let mut found = Vec::new();
        for (name, member) in members.iter() {
            if self.is_kept(member) {
                continue;
            }
            let (kind, ty) = match &member.kind {
                InstanceKind::Cell(cell, change) => {
                    let kind = match change {
                        Change::Property => ChoiceKind::Property,
                        Change::Assigned => ChoiceKind::State,
                        Change::Derived => ChoiceKind::Computed,
                    };
                    (kind, Some(self.c.cell_type(comp, *cell, Span::default())))
                }
                InstanceKind::Func(func) => {
                    let sig = self.c.funcs[*func].sig.as_ref();
                    (ChoiceKind::Func, sig.map(|sig| sig.ret))
                }
                InstanceKind::Event(..) => (ChoiceKind::Event, None),
            };
            let ty = ty.and_then(known);
            found.push(choice(*name, kind, ty, Some(member.def), origin));
        }
        found
    }

    /// A service or context that the code can use.
    fn needed(&mut self, what: Needed, name: Symbol, origin: Origin) -> Option<Choice> {
        Some(match what {
            Needed::Error => return None,
            Needed::Service(id) => {
                let def = self.c.services[id].place.def;
                choice(name, ChoiceKind::Service, None, Some(def), origin)
            }
            Needed::Context(id) => {
                let ty = known(self.c.program.contexts[id].ty);
                let def = self.c.contexts[id].def;
                choice(name, ChoiceKind::Context, ty, Some(def), origin)
            }
        })
    }

    /// Notes the members of a value.
    pub(super) fn members_here(&mut self, name: Span, value: &mosaic_ir::Expr) {
        if !self.c.is_here(name) {
            return;
        }
        let mut out = self.members_of(TypeOrName::Type(value.ty), true, Origin::Member);
        if let mosaic_ir::ExprKind::Cell(cell) = value.kind
            && let Some(comp) = self.comp()
            && matches!(
                self.c.program.comps[comp].cells[cell].kind,
                CellKind::Async { .. }
            )
        {
            let loaded = match self.c.kind(value.ty).clone() {
                Ty::Enum(_, args) => args.first().map(|ty| self.c.optional(*ty)),
                _ => None,
            };
            let own = [
                ("value", ChoiceKind::Computed, loaded),
                ("reload", ChoiceKind::Func, Some(TypeTable::VOID)),
            ];
            for (name, kind, ty) in own {
                let name = Symbol::new(name);
                out.insert(0, choice(name, kind, ty, None, Origin::Member));
            }
        }
        if let Ty::Service(_, comp) = *self.c.kind(value.ty) {
            out = sorted(self.members_of_comp(comp, Origin::Member));
        }
        if let Ty::Tuple(parts) = self.c.kind(value.ty).clone() {
            for (i, ty) in parts.into_iter().enumerate() {
                let name = Symbol::new(&i.to_string());
                out.push(choice(
                    name,
                    ChoiceKind::Field,
                    Some(ty),
                    None,
                    Origin::Member,
                ));
            }
        }
        self.found_members(out);
    }

    /// Notes the members of a type, which stand after its name or after a `.` alone.
    pub(super) fn type_members_here(&mut self, name: Span, of: TypeOrName) {
        if self.c.is_here(name) {
            let out = self.members_of(of, false, Origin::Member);
            self.found_members(out);
        }
    }

    /// Notes the cases that a pattern for a type can have.
    pub(super) fn cases_here(&mut self, name: Span, ty: TyId) {
        if !self.c.is_here(name) {
            return;
        }
        let below = self.c.below_optionals(self.c.underlying(ty));
        let below = self.c.underlying(below);
        let mut out = self.members_of(TypeOrName::Type(below), false, Origin::Member);
        out.retain(|c| matches!(c.kind, ChoiceKind::Case { .. }));
        self.c.found_here(Some(ty), out);
    }

    /// Notes the members of a service.
    pub(super) fn service_members_here(&mut self, name: Span, id: ServiceId) {
        if !self.c.is_here(name) {
            return;
        }
        let members: Vec<(Symbol, ServiceMember)> = self.c.services[id]
            .members
            .iter()
            .filter(|(name, _)| {
                let private = self.c.private_of_service(id, **name);
                private.is_none_or(|(_, home)| home == self.env.module)
            })
            .map(|(name, member)| (*name, *member))
            .collect();
        let mut out = Vec::new();
        for (name, member) in members {
            out.push(match member {
                ServiceMember::Method(method) => {
                    let func = self.c.program.services[id].methods[method as usize];
                    let info = &self.c.funcs[func];
                    let ty = info.sig.as_ref().map(|sig| sig.ret);
                    choice(name, ChoiceKind::Func, ty, info.def, Origin::Member)
                }
                ServiceMember::Cell(cell) => {
                    let ty = known(self.c.service_cell_type(id, cell, Span::default()));
                    let def = self.c.service_cells.get(&(id, name)).copied();
                    choice(name, ChoiceKind::State, ty, def, Origin::Member)
                }
            });
        }
        if let Some(comp) = self.is_stood_in_by(id) {
            let mut more = self.members_of_comp(comp, Origin::Member);
            more.retain(|choice| out.iter().all(|known| known.name != choice.name));
            out.extend(more);
        }
        self.found_members(sorted(out));
    }

    /// Notes the tokens of a group.
    pub(super) fn tokens_here(&mut self, name: Span, group: Symbol) {
        if self.c.is_here(name) {
            let tokens = self.choices_of(group);
            self.found_members(tokens);
        }
    }

    /// Notes the tokens of a group too, if a member of the component has its name: `color.` can go on with `accent` and with what a color has.
    pub(super) fn tokens_beside(&mut self, name: Span, group: Symbol) {
        if self.c.is_here(name)
            && self.c.knows_group(self.env.module, group)
            && self.member_here(group).is_some()
        {
            let members = std::mem::take(&mut self.c.here.choices);
            self.c.here.choices = self.choices_of(group);
            self.c.here.choices.extend(members);
        }
    }

    fn choices_of(&mut self, group: Symbol) -> Vec<Choice> {
        let tokens = self.c.known_tokens(self.env.module, group);
        let mut out = Vec::new();
        for (name, id) in tokens {
            let ty = known(self.c.token_type(id));
            let def = self.c.tokens.infos[id].def;
            out.push(choice(
                name,
                ChoiceKind::Token,
                ty,
                Some(def),
                Origin::Member,
            ));
        }
        out
    }

    /// Notes the members of the component around the code, after `self.`.
    pub(super) fn instance_here(&mut self, name: Span) {
        if !self.c.is_here(name) {
            return;
        }
        let mut out = Vec::new();
        self.instance(&mut out);
        let is_member = |c: &Choice| {
            !matches!(
                c.kind,
                ChoiceKind::Fact
                    | ChoiceKind::Group
                    | ChoiceKind::Service
                    | ChoiceKind::Context
                    | ChoiceKind::Variable
            )
        };
        out.retain(is_member);
        let missing = self.without_facts();
        if self.has_facts() && missing.is_none_or(|(_, kind)| kind == ViewKind::Thing) {
            if missing.is_none() && !self.is_without_size() {
                out.extend(["width", "height"].map(|name| fact(name, TypeTable::PX)));
            }
            // A `given` is about what comes from outside, which is only the size.
            if !self.is_template() && !self.is_in_given() {
                let asked = ["hovered", "pressed", "focused"];
                out.extend(asked.map(|name| fact(name, TypeTable::BOOL)));
            }
        }
        for one in &mut out {
            one.origin = Origin::Member;
        }
        self.found_members(out);
    }

    /// Notes what `window` has.
    pub(super) fn window_here(&mut self, name: Span) {
        if self.c.is_here(name) {
            let (px, bool) = (TypeTable::PX, TypeTable::BOOL);
            let all = [
                ("width", px),
                ("height", px),
                ("visible", bool),
                ("active", bool),
            ];
            self.found_members(all.map(|(name, ty)| fact(name, ty)).into());
        }
    }

    /// Notes the facts that a `spec` can ask for, before the members that a component has besides.
    pub(super) fn facts_here(&mut self, name: Span, subject: Subject) {
        if !self.c.is_here(name) {
            return;
        }
        let mut out = Vec::new();
        for name in self.facts_of(subject) {
            let ty = self.fact_type(subject, name).and_then(known);
            out.push(choice(name, ChoiceKind::Fact, ty, None, Origin::Member));
        }
        if subject == Subject::Component {
            let others = std::mem::take(&mut self.c.here.choices);
            let is_new = |c: &Choice| out.iter().all(|fact| fact.name != c.name);
            let others: Vec<Choice> = others.into_iter().filter(is_new).collect();
            out.extend(others);
        }
        self.found_members(out);
    }

    /// Notes the cases that a component's states can have.
    pub(super) fn states_here(&mut self, name: Span, comp: CompId) {
        if !self.c.is_here(name) || comp == ANY {
            return;
        }
        let mut out = Vec::new();
        for cell in self.c.state_cells(comp) {
            let ty = self.c.cell_type(comp, cell, Span::default());
            let below = self.c.below_optionals(self.c.underlying(ty));
            let below = self.c.underlying(below);
            let cases = self.members_of(TypeOrName::Type(below), false, Origin::Member);
            out.extend(
                cases
                    .into_iter()
                    .filter(|c| matches!(c.kind, ChoiceKind::Case { .. })),
            );
        }
        self.c.found_here(None, out);
    }

    /// Notes the events that a `spec` can ask about.
    pub(super) fn events_here(&mut self, name: Span) {
        if self.c.is_here(name) {
            let events = EventId::ALL.iter().map(|event| Symbol::new(event.name()));
            let events =
                events.map(|name| choice(name, ChoiceKind::Fact, None, None, Origin::Member));
            let events = events.collect();
            self.c.found_here(None, events);
        }
    }

    fn found_members(&mut self, choices: Vec<Choice>) {
        let wanted = self.implied.filter(|w| !self.c.is_open(*w));
        self.c.found_here(wanted, choices);
    }

    /// The members of values of a type, or of the type itself.
    fn members_of(&mut self, of: TypeOrName, values: bool, origin: Origin) -> Vec<Choice> {
        let ty = match of {
            TypeOrName::Type(ty) => ty,
            TypeOrName::Name(def) => {
                let args = self.c.type_params(def);
                let args = crate::types::params_of(&args);
                let args = args.into_iter().map(|t| self.c.ty(t)).collect();
                self.c.applied(def, args)
            }
        };
        if self.c.has_error(ty) {
            return Vec::new();
        }
        let env = self.env.clone();
        let written = match origin {
            Origin::Instance => Written::Alone,
            _ => Written::Dotted,
        };
        let mut out = Vec::new();
        for name in self.c.member_names(ty, values, written, &env) {
            let found = match values {
                true if written == Written::Alone => self.c.members_alone(ty, name, &env),
                true => self.c.value_members(ty, name, &env),
                false => self.c.type_members(of, name, &env),
            };
            let found = found.into_iter().next();
            out.extend(found.map(|found| self.member_choice(name, found, origin)));
        }
        if !values && let Ty::Refined(_) = self.c.kind(ty) {
            for name in [sym().from, sym().clamp] {
                out.push(choice(name, ChoiceKind::Func, Some(ty), None, origin));
            }
        }
        // As they are declared, because related members stand together. What is built in comes last.
        out.sort_by_key(|c| {
            let def = c.definition.map(|def| self.c.index.definitions[def].span);
            let is_value = !matches!(c.kind, ChoiceKind::Func);
            (!is_value, def.is_none(), def.map(|d| (d.file, d.start)))
        });
        out
    }

    fn member_choice(&mut self, name: Symbol, found: Candidate, origin: Origin) -> Choice {
        let (kind, ty, definition) = match found {
            Candidate::Member { id, args, on } => {
                let member = self.c.members[id];
                let args: Vec<TyId> = super::target::known_types(&args);
                let (kind, ty) = match member.kind {
                    MemberKind::Field(index) => {
                        let ty = match self.c.kind(on).clone() {
                            Ty::Struct(id, args) => {
                                let ty = self.c.program.structs[id].fields[index as usize].ty;
                                Some(self.c.subst(ty, &args, None))
                            }
                            _ => None,
                        };
                        (ChoiceKind::Field, ty)
                    }
                    MemberKind::Const(global) => {
                        self.c.global(global);
                        (ChoiceKind::Const, Some(self.c.program.globals[global].ty))
                    }
                    MemberKind::Case(case) => {
                        let payload = match self.c.kind(on) {
                            Ty::Enum(id, _) => {
                                let case = &self.c.program.enums[*id].cases[case as usize];
                                !case.payload.is_empty()
                            }
                            _ => false,
                        };
                        (ChoiceKind::Case { payload }, Some(on))
                    }
                    MemberKind::Computed(func) | MemberKind::GenericConst(func) => {
                        let ret = self.c.program.funcs[func].ret;
                        let kind = match member.kind {
                            MemberKind::Computed(_) => ChoiceKind::Computed,
                            _ => ChoiceKind::Const,
                        };
                        (kind, Some(self.c.subst(ret, &args, None)))
                    }
                    MemberKind::Func(func)
                    | MemberKind::Mutating(func)
                    | MemberKind::Static(func) => {
                        let ret = self.c.program.funcs[func].ret;
                        (ChoiceKind::Func, Some(self.c.subst(ret, &args, None)))
                    }
                };
                (kind, ty, Some(member.def))
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                let info = &self.c.funcs[func];
                let (def, sig) = (info.def, info.sig.clone());
                let ty = sig.map(|sig| self.c.subst(sig.ret, &args, Some(on)));
                let kind = match self.c.is_const_of_trait(func) {
                    true => ChoiceKind::Const,
                    false => ChoiceKind::Func,
                };
                (kind, ty, def)
            }
            Candidate::With(_, on) => (ChoiceKind::Func, Some(on), None),
            Candidate::CaseName(..) => (ChoiceKind::Computed, Some(TypeTable::STR), None),
            Candidate::AllCases(id) => {
                let ty = self.c.ty(Ty::Enum(id, Vec::new()));
                (ChoiceKind::Const, Some(self.c.list(ty)), None)
            }
        };
        choice(name, kind, ty.and_then(known), definition, origin)
    }

    /// Notes a call around the place, with the arguments that it has.
    pub(super) fn arguments_here(&mut self, sig: &Sig, given: Given<'a>, by: &[Option<Span>]) {
        let Some(parens) = given.parens.filter(|parens| self.c.is_here_in(*parens)) else {
            return;
        };
        let params = self.params_here(sig, |i| by.get(i).copied().flatten());
        self.c.call_here(Called {
            name: given.name,
            parens,
            own_params: params.len(),
            params,
            events: Vec::new(),
            own_events: 0,
            gives: known(sig.ret),
        });
    }

    fn params_here(&self, sig: &Sig, given: impl Fn(usize) -> Option<Span>) -> Vec<Parameter> {
        let params = sig.params.iter().enumerate();
        let params = params.map(|(i, param)| Parameter {
            name: param.name,
            ty: known(param.ty),
            declared: param.span,
            definition: None,
            is_optional: param.has_default,
            // The name that is being written doesn't count.
            is_given: given(i).is_some_and(|at| !self.c.is_here(at)),
        });
        params.collect()
    }

    /// Notes a call of a view around the place.
    pub(super) fn view_here(
        &mut self,
        sig: &ViewSig,
        every: &ViewSig,
        given: Given<'a>,
        names: &Map<Symbol, Span>,
        handled: &Map<Symbol, Span>,
    ) {
        let Some(parens) = given.parens.filter(|parens| self.c.is_here_in(*parens)) else {
            return;
        };
        let mut params = Vec::new();
        let mut events: Vec<Parameter> = Vec::new();
        let event = |event: &EventSig, declared: Span| Parameter {
            name: event.sig.name,
            ty: None,
            declared,
            definition: Some(event.def),
            is_optional: event.optional,
            is_given: handled
                .get(&event.sig.name)
                .is_some_and(|at| !self.c.is_here(*at)),
        };
        let mut own = (0, 0);
        for of in [sig, every] {
            let given = |i: usize| names.get(&of.sig.params[i].name).copied();
            let mut found = self.params_here(&of.sig, given);
            for (param, def) in found.iter_mut().zip(&of.prop_defs) {
                param.definition = Some(*def);
            }
            // What the component has itself hides what every view has.
            found.retain(|p| !params.iter().any(|q: &Parameter| q.name == p.name));
            params.extend(found);
            for one in &of.events {
                if !events.iter().any(|e| e.name == one.sig.name) {
                    let declared = self.c.index.definitions[one.def].span;
                    events.push(event(one, declared));
                }
            }
            if own == (0, 0) && std::ptr::eq(of, sig) {
                own = (params.len(), events.len());
            }
        }
        self.c.call_here(Called {
            name: given.name,
            parens,
            params,
            own_params: own.0,
            events,
            own_events: own.1,
            gives: None,
        });
    }
}

fn choice(
    name: Symbol,
    kind: ChoiceKind,
    ty: Want,
    definition: Option<crate::index::DefinitionId>,
    origin: Origin,
) -> Choice {
    Choice {
        name,
        kind,
        ty,
        definition,
        origin,
    }
}

fn fact(name: &str, ty: TyId) -> Choice {
    let origin = Origin::Instance;
    choice(Symbol::new(name), ChoiceKind::Fact, Some(ty), None, origin)
}

fn known(ty: TyId) -> Option<TyId> {
    (ty != TypeTable::ERROR).then_some(ty)
}
