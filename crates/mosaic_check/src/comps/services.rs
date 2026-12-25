//! Implementations of services: which members each of them has, and whether they fit the service.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, CompId, CompKind, FuncBody, FuncId, Implements, ServiceId, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, MemberKind};

use super::signature::Declared;
use super::{CellState, Change, InstanceKind, Sort, ViewSig, ViewTarget, Written};
use crate::checker::{Checker, ServiceMember};
use crate::decl::{Def, ModuleId, OtherId, Sig, TypeParams};
use crate::functions::intrinsic_name;
use crate::hash::Set;
use crate::index::{DefinitionId, Meaning};
use crate::members::Env;
use crate::text::{has_word, list_of_names};

impl<'a> Checker<'a> {
    /// Declares the implementations of all services: those that services have themselves, and those with `for`.
    pub(super) fn service_implementations(&mut self) {
        for id in (0..self.services.len()).map(|i| ServiceId(i as u32)) {
            let place = self.services[id].place;
            // One with a property that has no value can only be made where it is provided.
            let is_whole =
                |m: &ast::Member| has_code(m) || matches!(m.kind, MemberKind::Property(_));
            if !place.ast.members.iter().all(is_whole) {
                continue;
            }
            let name = place.ast.name;
            let written = place.ast.members.iter().map(|member| Written {
                member,
                module: place.module,
                quiet: false,
            });
            let written = written.collect();
            let made = self.service_implementation(id, name, place.module, place.def, written);
            let (comp, declared) = made;
            if place.ast.members.iter().all(has_code) {
                self.program.services[id].default = Some(comp);
            }
            let sig = service_sig(name, comp, declared, place.def);
            self.services[id].made = Some(Arc::new(sig));
            let all = 0..place.ast.members.len();
            self.services[id].homes = all.map(|member| (member, comp)).collect();
        }
        for other in (0..self.others.len()).map(|i| OtherId(i as u32)) {
            let ItemKind::Service(ast) = &self.others[other].item.kind else {
                continue;
            };
            let (module, def) = (self.others[other].module, self.others[other].def);
            let Some(path) = &ast.implements else {
                continue;
            };
            let Some(service) = self.service_named(path, module) else {
                continue;
            };
            let name = path.parts.last().map(|name| (name.span, service));
            self.implemented.extend(name);
            self.implementation_for(other, ast, service, module, def);
        }
        for id in (0..self.services.len()).map(|i| ServiceId(i as u32)) {
            let info = &self.services[id];
            let place = info.place;
            // Every implementation can have its own code for a member.
            let has_code = |m: &ast::Member| match &m.kind {
                MemberKind::Func(f) => f.body.is_some(),
                MemberKind::Open { .. } => false,
                _ => true,
            };
            let mut members = place.ast.members.iter().enumerate();
            if !members.any(|(i, member)| has_code(member) && !info.homes.contains_key(&i)) {
                continue;
            }
            let written = place.ast.members.iter().enumerate();
            let written = written.map(|(i, member)| Written {
                member,
                module: place.module,
                quiet: info.homes.contains_key(&i),
            });
            let written = written.collect();
            let name = place.ast.name;
            let (comp, _) = self.service_implementation(id, name, place.module, place.def, written);
            self.services[id].shape = Some(comp);
            for member in 0..place.ast.members.len() {
                self.services[id].homes.entry(member).or_insert(comp);
            }
        }
    }

    /// Empties what was only made to check the code of services without an implementation.
    pub fn drop_shapes(&mut self) {
        let shapes: Set<CompId> = self.services.iter().filter_map(|s| s.shape).collect();
        if shapes.is_empty() {
            return;
        }
        for comp in &shapes {
            let of = &mut self.program.comps[*comp];
            of.cells = Default::default();
            of.props.clear();
            of.consumes.clear();
            of.funcs.clear();
            of.watches.clear();
            of.mounts.clear();
            of.blocks = Default::default();
            of.implements = None;
            self.comps[*comp].is_broken = true;
        }
        for func in self.program.funcs.iter_mut() {
            if func.owner.is_some_and(|(comp, _)| shapes.contains(&comp)) {
                func.owner = None;
                func.body = FuncBody::None;
            }
        }
    }

    /// What `for s` means.
    fn service_named(&mut self, path: &'a ast::Path, module: ModuleId) -> Option<ServiceId> {
        let entry = self.path_entry(path, module, crate::types::Wanted::Need)?;
        let name = *path.parts.last()?;
        match entry.def {
            Def::Service(id) => Some(id),
            Def::Error => None,
            other => {
                let what = self.what(other);
                let mut diagnostic = Diagnostic::error(
                    "service.not_a_service",
                    name.span,
                    format!("`{}` is {what}, not a service", name.name),
                );
                // Types that are built in are declared nowhere.
                if !entry.span.is_empty() {
                    diagnostic = diagnostic.label(entry.span, "declared here");
                }
                self.report(diagnostic);
                None
            }
        }
    }

    fn implementation_for(
        &mut self,
        other: OtherId,
        ast: &'a ast::Service,
        service: ServiceId,
        module: ModuleId,
        def: DefinitionId,
    ) {
        let place = self.services[service].place;
        let mut own: Vec<&'a ast::Member> = ast.members.iter().collect();
        let mut written = Vec::with_capacity(own.len() + place.ast.members.len());
        let mut missing = Vec::new();
        let mut taken = Vec::new();
        // The members of the service that are in it.
        let mut used = Vec::new();
        for (i, member) in place.ast.members.iter().enumerate() {
            // Mistakes in what it takes over are reported once.
            let quiet = self.services[service].homes.contains_key(&i);
            let Some(name) = member_name(member) else {
                used.push(i);
                written.push(Written {
                    member,
                    module: place.module,
                    quiet,
                });
                continue;
            };
            let instead = own
                .iter()
                .position(|m| member_name(m).is_some_and(|n| n.name == name.name));
            if let Some(at) = instead {
                let instead = own.remove(at);
                if self.private_instead(service, member, instead, module) {
                    written.push(Written {
                        member: instead,
                        module,
                        quiet: false,
                    });
                    continue;
                }
                used.push(i);
                written.push(Written {
                    member,
                    module: place.module,
                    quiet,
                });
            } else {
                if !has_code(member) && !matches!(member.kind, MemberKind::Property(_)) {
                    missing.push(name);
                }
                taken.push(name.name);
                used.push(i);
                written.push(Written {
                    member,
                    module: place.module,
                    quiet,
                });
            }
        }
        written.extend(own.into_iter().map(|member| Written {
            member,
            module,
            quiet: false,
        }));
        let (comp, declared) = self.service_implementation(service, ast.name, module, def, written);
        for member in used {
            self.services[service].homes.entry(member).or_insert(comp);
        }
        if !missing.is_empty() {
            if !self.private_missing(ast, service, &missing, module) {
                self.missing_members(ast, service, &missing);
            }
            self.comps[comp].is_broken = true;
        }
        self.same_signatures(comp, service);
        // What it takes over from the library is still the library's.
        let of = self.program.services[service].name;
        for name in taken {
            if let Some(InstanceKind::Func(func)) = self.comps[comp]
                .members
                .get(&name)
                .map(|member| &member.kind)
                && let body @ FuncBody::Intrinsic(_) = &mut self.program.funcs[*func].body
            {
                *body = FuncBody::Intrinsic(intrinsic_name(Symbol::new(&format!("{of}.{name}"))));
            }
        }
        let sig = service_sig(ast.name, comp, declared, def);
        self.views.insert(other, Arc::new(sig));
    }

    /// Makes something with instances that implements a service.
    fn service_implementation(
        &mut self,
        service: ServiceId,
        name: Ident,
        module: ModuleId,
        def: DefinitionId,
        written: Vec<Written<'a>>,
    ) -> (CompId, Declared) {
        let env = Env::module(module);
        let names = TypeParams::from([]);
        let sort = Sort::Service(service);
        let comp = self.new_comp(name, module, sort, CompKind::Service, env, names);
        self.comps[comp].def = Some(def);
        self.comps[comp].written = written;
        let declared = self.declare_members(comp, def);
        self.program.comps[comp].implements = Some(self.implements_of(comp, service));
        (comp, declared)
    }

    /// The functions and cells of an implementation, in the order of the service.
    fn implements_of(&mut self, comp: CompId, service: ServiceId) -> Implements {
        let members = self.comps[comp].members.clone();
        let of = &self.program.services[service];
        let methods = of.methods.iter().map(|func| {
            let name = self.funcs[*func].sig.as_ref().map(|s| s.name);
            let found = name.and_then(|name| members.get(&name));
            match found.map(|m| &m.kind) {
                Some(InstanceKind::Func(own)) => *own,
                _ => *func,
            }
        });
        let methods: Vec<FuncId> = methods.collect();
        let cells = of
            .cells
            .iter()
            .map(|(name, _)| match members.get(name).map(|m| &m.kind) {
                Some(InstanceKind::Cell(cell, _)) => *cell,
                _ => CellId(u32::MAX),
            });
        let cells = cells.collect();
        Implements {
            service,
            methods,
            cells,
        }
    }

    fn missing_members(&mut self, ast: &ast::Service, service: ServiceId, missing: &[Ident]) {
        let names = list_of_names(missing.iter().map(|n| n.name));
        let of = self.program.services[service].name;
        let mut diagnostic = Diagnostic::error(
            "service.incomplete",
            ast.name.span,
            format!(
                "`{}` has no {names}, which `{of}` leaves open",
                ast.name.name
            ),
        );
        for name in missing {
            diagnostic = diagnostic.label(name.span, "declared here");
        }
        let heads: Vec<String> = missing
            .iter()
            .map(|name| self.head_of(service, name.name))
            .collect();
        diagnostic = diagnostic.note(format!("it needs {}", heads.join(", ")));
        self.report(diagnostic);
    }

    /// How the service declares a member: `` `func now() -> Instant` `` or `` `state token: string?` ``
    fn head_of(&self, service: ServiceId, name: Symbol) -> String {
        let mut members = self.services[service].place.ast.members.iter();
        let word = members.find_map(|m| {
            match &m.kind {
                MemberKind::Open {
                    is_computed, name, ..
                } => Some((if *is_computed { "computed" } else { "state" }, name.name)),
                MemberKind::State(decl) => Some(("state", decl.name.name)),
                MemberKind::Computed { decl, .. } => Some(("computed", decl.name.name)),
                _ => None,
            }
            .filter(|(_, of)| *of == name)
        });
        let method = match self.services[service].members.get(&name) {
            Some(ServiceMember::Method(method)) => method,
            Some(ServiceMember::Cell(cell)) => {
                let word = word.map_or("state", |(word, _)| word);
                let ty = self.program.services[service].cells[*cell as usize].1;
                return format!("`{word} {name}: {}`", self.show(ty));
            }
            None => return format!("`{name}`"),
        };
        let func = self.program.services[service].methods[*method as usize];
        let head = crate::index::func_signature(&self.program, func, name);
        format!("`{head}`")
    }

    /// Holds the functions of an implementation against those of the service.
    fn same_signatures(&mut self, comp: CompId, service: ServiceId) {
        let methods = self.program.services[service].methods.clone();
        let own = self.program.comps[comp].implements.as_ref();
        let own = own.map(|i| i.methods.clone()).unwrap_or_default();
        for (own, wanted) in own.into_iter().zip(methods) {
            if own == wanted || self.funcs[own].quiet {
                continue;
            }
            let (Some(a), Some(b)) = (self.funcs[own].sig.clone(), self.funcs[wanted].sig.clone())
            else {
                continue;
            };
            let has_error = a
                .params
                .iter()
                .chain(&b.params)
                .any(|p| self.has_error(p.ty))
                || self.has_error(a.ret)
                || self.has_error(b.ret);
            let same_params = a.params.len() == b.params.len()
                && a.params.iter().zip(&b.params).all(|(a, b)| {
                    a.name == b.name && a.ty == b.ty && a.has_default == b.has_default
                });
            if has_error || same_params && a.ret == b.ret && a.is_async == b.is_async {
                continue;
            }
            let name = a.name;
            let head = crate::index::func_signature(&self.program, wanted, name);
            let Some(ast) = self.funcs[own].source.func() else {
                continue;
            };
            let start = self.func_start(ast);
            let end = match &ast.ret {
                Some(ret) => ret.span.end,
                None => self.after_params(ast).map_or(ast.name.span.end, |s| s.end),
            };
            let place = Span::new(ast.span.file, start, end);
            let of = self.program.services[service].name;
            let mut diagnostic = Diagnostic::error(
                "service.signature",
                ast.name.span,
                format!("`{name}` isn't declared as in the service `{of}`"),
            )
            .label(self.program.funcs[wanted].span, "the service has it here")
            .note(format!("the service says `{head}`"));
            // Its code would lose the names that the service doesn't have.
            let body = ast
                .body
                .as_ref()
                .map(|_| Span::new(place.file, place.end, ast.span.end));
            let body = body.map_or("", |span| self.text(span));
            let loses = a.params.iter().any(|p| {
                b.params.iter().all(|other| other.name != p.name) && has_word(body, p.name.as_str())
            });
            if !loses && b.params.iter().all(|p| !p.has_default) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "declare it as the service does",
                    place,
                    head,
                );
            }
            self.report(diagnostic);
            self.comps[comp].is_broken = true;
        }
    }

    /// Where the words of a function start, `async` included.
    fn func_start(&self, ast: &ast::Func) -> u32 {
        let head = Span::new(ast.span.file, ast.span.start, ast.name.span.start);
        let text = self.text(head);
        let word = text.rfind("async").or_else(|| text.rfind("func"));
        head.start + word.unwrap_or(0) as u32
    }

    /// The type of a state or computed value of a service, which is used at `asked`. Where it isn't written, that of the first
    /// value counts.
    pub fn service_cell_type(&mut self, service: ServiceId, index: u32, asked: Span) -> TyId {
        let (name, ty) = self.program.services[service].cells[index as usize];
        if ty != TypeTable::ERROR {
            return ty;
        }
        let place = self.services[service].place;
        let mut members = place.ast.members.iter().enumerate();
        let found = members.find_map(|(i, m)| match &m.kind {
            MemberKind::State(decl) | MemberKind::Computed { decl, .. }
                if decl.name.name == name =>
            {
                Some((i, decl))
            }
            _ => None,
        });
        let Some((member, _)) = found.filter(|(_, decl)| decl.ty.is_none()) else {
            return ty;
        };
        let home = self.services[service].homes.get(&member).copied();
        let implements = home.and_then(|comp| self.program.comps[comp].implements.as_ref());
        let cell = implements.map(|i| i.cells[index as usize]);
        let ty = match (home, cell.filter(|c| *c != CellId(u32::MAX))) {
            (Some(comp), Some(cell)) => {
                if self.comps[comp].cells[cell].state == CellState::Open {
                    self.service_value_cycles.push((name, asked));
                }
                self.cell_type(comp, cell, asked)
            }
            _ => TypeTable::ERROR,
        };
        self.program.services[service].cells[index as usize].1 = ty;
        if let Some(def) = self.service_cells.get(&(service, name)) {
            self.index.definitions[*def].meaning = Meaning::Type(ty);
        }
        ty
    }

    /// Reports a state of the service that is another kind of value in an implementation. The service's own functions could change it.
    fn no_state(&mut self, comp: CompId, service: ServiceId, name: Symbol) -> bool {
        let mut members = self.services[service].place.ast.members.iter();
        let is_state = members.any(|m| match &m.kind {
            MemberKind::State(decl) => decl.name.name == name,
            MemberKind::Open {
                is_computed: false,
                name: open,
                ..
            } => open.name == name,
            _ => false,
        });
        let Some(member) = self.comps[comp].members.get(&name) else {
            return false;
        };
        if !is_state || matches!(member.kind, InstanceKind::Cell(_, Change::Assigned)) {
            return false;
        }
        let span = self.index.definitions[member.def].span;
        let word = self.program.services[service].name;
        self.comps[comp].is_broken = true;
        self.report(
            Diagnostic::error(
                "service.signature",
                span,
                format!("`{name}` is a `state` of the service `{word}`, so it is one here, too"),
            )
            .note(format!(
                "functions of `{word}` can change a `state`. A `computed` of the service can be either here"
            )),
        );
        true
    }

    /// Reports a value in an implementation that is a function in the service.
    fn is_function(&mut self, comp: CompId, service: ServiceId, wanted: FuncId) {
        let Some(sig) = self.funcs[wanted].sig.clone() else {
            return;
        };
        let Some(member) = self.comps[comp].members.get(&sig.name) else {
            return;
        };
        let InstanceKind::Cell(cell, _) = member.kind else {
            return;
        };
        let name = sig.name;
        let span = self.index.definitions[member.def].span;
        self.comps[comp].is_broken = true;
        let of = self.program.services[service].name;
        let head = self.head_of(service, name);
        let mut diagnostic = Diagnostic::error(
            "service.signature",
            span,
            format!("`{name}` is a function of the service `{of}`, and a value here"),
        )
        .note(format!("the service says {head}"));
        let written = self.comps[comp].written.iter();
        let decl = written.map(|w| w.member).find_map(|m| match &m.kind {
            MemberKind::State(decl) if decl.name.span == span => Some(("state", decl)),
            MemberKind::Computed { decl, .. } if decl.name.span == span => Some(("computed", decl)),
            _ => None,
        });
        if let Some((word, decl)) = decl
            && sig.params.is_empty()
            && !sig.is_async
            && self.cell_type(comp, cell, Span::default()) == sig.ret
        {
            let start = self.start_of_word(span, word);
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "make it a function",
                Span::new(span.file, start, decl.value.span.start),
                format!("{} = ", head.trim_matches('`')),
            );
        }
        self.report(diagnostic);
    }

    /// Where the word before a name starts, such as the `state` of a declaration.
    fn start_of_word(&self, name: Span, word: &str) -> u32 {
        let before = &self.project.sources.file(name.file).text[..name.start as usize];
        before.rfind(word).unwrap_or(name.start as usize) as u32
    }

    /// Holds the values of an implementation against those of the service, now that all types are known.
    pub(super) fn same_values(&mut self, comp: CompId) {
        let Some(implements) = &self.program.comps[comp].implements else {
            return;
        };
        let (service, cells) = (implements.service, implements.cells.clone());
        for func in self.program.services[service].methods.clone() {
            self.is_function(comp, service, func);
        }
        for (i, cell) in cells.into_iter().enumerate() {
            let wanted = self.service_cell_type(service, i as u32, Span::default());
            let name = self.program.services[service].cells[i].0;
            let word = self.program.services[service].name;
            if cell == CellId(u32::MAX) {
                self.comps[comp].is_broken = true;
                if let Some(member) = self.comps[comp].members.get(&name) {
                    let span = self.index.definitions[member.def].span;
                    let head = self.head_of(service, name);
                    let message = format!(
                        "`{name}` is a value of the service `{word}`, and something else here"
                    );
                    self.report(
                        Diagnostic::error("service.signature", span, message)
                            .note(format!("the service says {head}")),
                    );
                }
                continue;
            }
            if self.no_state(comp, service, name) {
                continue;
            }
            let found = self.cell_type(comp, cell, Span::default());
            if found == wanted || self.has_error(found) || self.has_error(wanted) {
                continue;
            }
            let (shown, own) = (self.show(wanted), self.show(found));
            let span = self.program.comps[comp].cells[cell].span;
            self.comps[comp].is_broken = true;
            self.report(Diagnostic::error(
                "service.signature",
                span,
                format!("`{name}` is a `{shown}` in the service `{word}`, and a `{own}` here"),
            ));
        }
    }
}

/// The name of a member, if it has one.
pub(crate) fn member_name(member: &ast::Member) -> Option<Ident> {
    match &member.kind {
        MemberKind::Property(p) => Some(p.name),
        MemberKind::Event { name, .. } => Some(*name),
        MemberKind::State(d) | MemberKind::Computed { decl: d, .. } => Some(d.name),
        MemberKind::Open { name, .. } => Some(*name),
        MemberKind::Func(f) => Some(f.name),
        _ => None,
    }
}

/// Whether nothing is missing for a service to work with this member as it is.
fn has_code(member: &ast::Member) -> bool {
    match &member.kind {
        MemberKind::Func(f) => f.body.is_some() || f.is_intrinsic,
        MemberKind::Property(p) => p.default.is_some(),
        MemberKind::Open { .. } => false,
        _ => true,
    }
}

/// How an implementation is made: `StripePayments(key: "…")`.
fn service_sig(name: Ident, comp: CompId, declared: Declared, def: DefinitionId) -> ViewSig {
    let sig = Arc::new(Sig {
        name: name.name,
        generics: Vec::new(),
        params: declared.params,
        this: None,
        ret: TypeTable::VOID,
        is_async: false,
    });
    ViewSig {
        sig,
        prop_defs: declared.prop_defs,
        cells: declared.cells,
        events: Vec::new(),
        def,
        target: ViewTarget::Comp(comp),
    }
}
