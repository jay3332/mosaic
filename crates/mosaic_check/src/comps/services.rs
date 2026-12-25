//! Implementations of services: which members each of them has, and whether they fit the service.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::{
    CellId, CellKind, CompId, CompKind, FuncBody, FuncId, Implements, ServiceId, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, MemberKind};

use super::signature::Declared;
use super::{Change, InstanceKind, Sort, ViewSig, ViewTarget, Written};
use crate::body::{has_errors, is_literal};
use crate::checker::{Checker, ServiceMember};
use crate::consts::STEPS;
use crate::decl::{Def, ModuleId, OtherId, Sig, TypeParams};
use crate::functions::intrinsic_name;
use crate::hash::Set;
use crate::index::{DefinitionId, Meaning};
use crate::members::Env;
use crate::text::{has_word, is_inside, list_of_names};
use crate::types::TypeScope;

impl<'a> Checker<'a> {
    /// Declares the implementations of all services: those that services have themselves, and those with `for`.
    pub(super) fn service_implementations(&mut self) {
        for id in (0..self.services.len()).map(|i| ServiceId(i as u32)) {
            let place = self.services[id].place;
            // One with a property that has no value can only be made where it is provided.
            let is_open =
                |m: &ast::Member| !has_code(m) && !matches!(m.kind, MemberKind::Property(_));
            let is_whole = !place.ast.members.iter().any(is_open);
            let has_some = place.ast.members.iter().any(|m| match &m.kind {
                MemberKind::Func(f) => f.body.is_some(),
                MemberKind::Open { .. } => false,
                _ => true,
            });
            if !is_whole && !has_some {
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
            self.services[id].home = Some(comp);
            if !is_whole {
                self.services[id].shape = Some(comp);
                continue;
            }
            if place.ast.members.iter().all(has_code) {
                self.program.services[id].default = Some(comp);
            }
            let sig = service_sig(name, comp, declared, place.def);
            self.services[id].made = Some(Arc::new(sig));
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
    }

    /// Empties what was only made to check the code of services that leave something open.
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
        let is_whole = self.has_bodies(ast, service);
        // Mistakes in what it takes over are reported where the service itself is checked.
        let taken_over = |member| Written {
            member,
            module: place.module,
            quiet: true,
        };
        let mut own: Vec<&'a ast::Member> = ast.members.iter().collect();
        let mut written = Vec::with_capacity(own.len() + place.ast.members.len());
        let mut missing = Vec::new();
        let mut taken = Vec::new();
        for member in &place.ast.members {
            let Some(name) = member_name(member) else {
                written.push(taken_over(member));
                continue;
            };
            let instead = own
                .iter()
                .position(|m| member_name(m).is_some_and(|n| n.name == name.name));
            if let Some(at) = instead {
                let instead = own.remove(at);
                written.push(
                    match self.private_instead(service, member, instead, module) {
                        true => Written {
                            member: instead,
                            module,
                            quiet: false,
                        },
                        false => taken_over(member),
                    },
                );
            } else {
                if !has_code(member) && !matches!(member.kind, MemberKind::Property(_)) {
                    missing.push(name);
                }
                taken.push(name.name);
                written.push(taken_over(member));
            }
        }
        written.extend(own.into_iter().map(|member| Written {
            member,
            module,
            quiet: false,
        }));
        let (comp, declared) = self.service_implementation(service, ast.name, module, def, written);
        if !missing.is_empty() {
            if !self.private_missing(ast, service, &missing, module) {
                self.missing_members(ast, service, &missing);
            }
            self.comps[comp].is_broken = true;
        }
        self.comps[comp].is_broken |= !is_whole;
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

    /// Whether something was made of the text of a service alone: its default implementation, or what checks its code.
    pub fn is_made_of(&self, comp: CompId, service: ServiceId) -> bool {
        self.services[service].home == Some(comp)
    }

    /// The service in whose text some code stands that an implementation has taken over. A service whose own code is its
    /// implementation has nothing else.
    pub fn taken_from(&self, comp: CompId, code: Span) -> Option<ServiceId> {
        let Sort::Service(service) = self.comps[comp].sort else {
            return None;
        };
        if self.is_made_of(comp, service) {
            return None;
        }
        let members = &self.services[service].place.ast.members;
        let whole = members.first()?.span.to(members.last()?.span);
        is_inside(code, whole).then_some(service)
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

    /// Reports functions that an implementation leaves open itself. Values without `=` are reported by the parser.
    fn has_bodies(&mut self, ast: &ast::Service, service: ServiceId) -> bool {
        let place = self.services[service].place;
        let mut is_whole = true;
        for member in &ast.members {
            let MemberKind::Func(func) = &member.kind else {
                continue;
            };
            if has_code(member) {
                continue;
            }
            is_whole = false;
            let name = func.name;
            let mut diagnostic = Diagnostic::error(
                "service.incomplete",
                name.span,
                format!(
                    "`{}` needs a body, because an implementation leaves nothing open",
                    name.name
                ),
            );
            if let Some(wanted) = named(&place.ast.members, name.name).filter(|m| !has_code(m)) {
                let at = member_name(wanted).map_or(wanted.span, |n| n.span);
                let of = place.ast.name.name;
                diagnostic = diagnostic.label(at, format!("`{of}` leaves it open here"));
            }
            self.report(diagnostic);
        }
        is_whole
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
            if has_error
                || same_params
                    && a.ret == b.ret
                    && a.is_async == b.is_async
                    && self.same_generics(comp, &a, &b)
            {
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

    /// Whether a function of an implementation takes the types that the one of the service takes.
    fn same_generics(&mut self, comp: CompId, own: &Sig, wanted: &Sig) -> bool {
        if own.generics.len() != wanted.generics.len() {
            return false;
        }
        let params = wanted.generics.iter().enumerate();
        let params = params.map(|(i, param)| Ty::Param(i as u32, param.name));
        let params: Vec<TyId> = params.map(|param| self.ty(param)).collect();
        let around = Env::module(self.comps[comp].module);
        self.bound_besides(&around, None, wanted, own, &params)
            .is_none()
    }

    /// Holds the defaults in functions of implementations against those of the services, when all of them have a value.
    pub(super) fn same_defaults(&mut self) {
        let mut pairs = Vec::new();
        for comp in self.program.comps.iter() {
            let Some(implements) = &comp.implements else {
                continue;
            };
            let service = implements.service;
            let methods = &self.program.services[service].methods;
            for (own, wanted) in implements.methods.iter().zip(methods) {
                let params = self.funcs[*own].source.params();
                let of_service = self.funcs[*wanted].source.params();
                for (i, (a, b)) in params.iter().zip(of_service).enumerate() {
                    let (Some(here), Some(there)) = (&a.default, &b.default) else {
                        continue;
                    };
                    // What it takes over is the same text.
                    if here.span != there.span && !self.project.is_std(here.span.file) {
                        pairs.push((service, (*own, *wanted, i), a.name.name, here, there));
                    }
                }
            }
        }
        let mut others = Vec::new();
        for (service, (own, wanted, i), name, here, there) in pairs {
            let (here_ty, is_written) = {
                let ty = self.program.funcs[own].locals.raw[i].ty;
                (ty, self.text(here.span) == self.text(there.span))
            };
            // Two functions are never the same value, so what is written counts.
            let by_text = self.holds_function(here_ty);
            let value = |func: FuncId| {
                let code = self.program.funcs[func].defaults.get(i)?.as_ref()?;
                (!has_errors(&code.expr)).then_some(code)
            };
            let (Some(own), Some(wanted)) = (value(own), value(wanted)) else {
                continue;
            };
            let mut evaluator = Evaluator::new(&self.program, STEPS);
            let same = evaluator.same(own, wanted).filter(|_| !by_text);
            if !same.unwrap_or(is_written) {
                others.push((service, name, here, there));
            }
        }
        for (service, name, here, there) in others {
            let of = self.program.services[service].name;
            let mut diagnostic = Diagnostic::error(
                "service.signature",
                here.span,
                format!("`{name}` has another default in the service `{of}`"),
            )
            .label(there.span, "the service has this one")
            .note(format!(
                "who calls `{of}` gets the default of the service, and code in the implementation this one"
            ));
            if is_literal(there) {
                let written = self.text(there.span).to_owned();
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "use the default of the service",
                    here.span,
                    written,
                );
            }
            self.report(diagnostic);
        }
    }

    /// Where the words of a function start, `async` included.
    fn func_start(&self, ast: &ast::Func) -> u32 {
        let head = Span::new(ast.span.file, ast.span.start, ast.name.span.start);
        let text = self.text(head);
        let word = text.rfind("async").or_else(|| text.rfind("func"));
        head.start + word.unwrap_or(0) as u32
    }

    /// The type of a state or computed value of a service. Where it isn't written, that of the first value counts.
    pub fn service_cell_type(&mut self, service: ServiceId, index: u32) -> TyId {
        let (name, ty) = self.program.services[service].cells[index as usize];
        if ty != TypeTable::ERROR {
            return ty;
        }
        let place = self.services[service].place;
        let has_no_type = |m: &ast::Member| match &m.kind {
            MemberKind::State(decl) | MemberKind::Computed { decl, .. } => {
                decl.name.name == name && decl.ty.is_none()
            }
            _ => false,
        };
        if !place.ast.members.iter().any(has_no_type) {
            return ty;
        }
        let home = self.services[service].home;
        let implements = home.and_then(|comp| self.program.comps[comp].implements.as_ref());
        let cell = implements.map(|i| i.cells[index as usize]);
        let ty = match (home, cell.filter(|c| *c != CellId(u32::MAX))) {
            (Some(comp), Some(cell)) => self.cell_type(comp, cell, Span::default()),
            _ => TypeTable::ERROR,
        };
        self.program.services[service].cells[index as usize].1 = ty;
        if let Some(def) = self.service_cells.get(&(service, name)) {
            self.index.definitions[*def].meaning = Meaning::Type(ty);
        }
        ty
    }

    /// Reports a value of an implementation that is of another kind than in the service, whose own functions rely on it.
    fn another_kind(&mut self, comp: CompId, service: ServiceId, name: Symbol) -> bool {
        let Some(member) = self.comps[comp].members.get(&name) else {
            return false;
        };
        let InstanceKind::Cell(cell, change) = member.kind else {
            return false;
        };
        let span = self.index.definitions[member.def].span;
        let kind = &self.program.comps[comp].cells[cell].kind;
        let mut members = self.services[service].place.ast.members.iter();
        let wrong = members.find_map(|m| match &m.kind {
            MemberKind::State(ast::Const { name: of, .. })
            | MemberKind::Open {
                is_computed: false,
                name: of,
                ..
            } if of.name == name && of.span != span && change != Change::Assigned => {
                Some(("a `state`", "change it"))
            }
            MemberKind::Computed {
                is_async: true,
                decl: ast::Const { name: of, .. },
            } if of.name == name && of.span != span && !matches!(kind, CellKind::Async { .. }) => {
                Some(("an `async computed`", "use its `value` and reload it"))
            }
            _ => None,
        });
        let Some((what, can)) = wrong else {
            return false;
        };
        let word = self.program.services[service].name;
        self.comps[comp].is_broken = true;
        self.report(
            Diagnostic::error(
                "service.signature",
                span,
                format!("`{name}` is {what} of the service `{word}`, so it is one here, too"),
            )
            .note(format!(
                "functions of `{word}` can {can}. A `computed` of the service can be any kind of value here"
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
        let (name, member_def) = (sig.name, member.def);
        let span = self.index.definitions[member_def].span;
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
        // Where it is used as a value, a function would be a mistake.
        let is_used = self.index.references_to(member_def).any(|at| at != span);
        if let Some((word, decl)) = decl
            && sig.params.is_empty()
            && !sig.is_async
            && !is_used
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
            let wanted = self.service_cell_type(service, i as u32);
            let name = self.program.services[service].cells[i].0;
            if cell == CellId(u32::MAX) {
                self.comps[comp].is_broken = true;
                if let Some(member) = self.comps[comp].members.get(&name) {
                    let span = self.index.definitions[member.def].span;
                    let head = self.head_of(service, name);
                    let of = self.program.services[service].name;
                    let message =
                        format!("`{name}` is a value of the service `{of}`, and a function here");
                    self.report(
                        Diagnostic::error("service.signature", span, message)
                            .note(format!("the service says {head}")),
                    );
                }
                continue;
            }
            if self.another_kind(comp, service, name) {
                continue;
            }
            self.same_type(comp, cell, service, wanted);
        }
        // Properties don't belong to the interface, but the code of the service uses them.
        let place = self.services[service].place;
        for member in &place.ast.members {
            let MemberKind::Property(property) = &member.kind else {
                continue;
            };
            let name = property.name;
            let Some(own) = self.comps[comp].members.get(&name.name) else {
                continue;
            };
            let InstanceKind::Cell(cell, _) = own.kind else {
                let span = self.index.definitions[own.def].span;
                let of = self.program.services[service].name;
                let message = format!(
                    "`{}` is a value of the service `{of}`, and a function here",
                    name.name
                );
                self.comps[comp].is_broken = true;
                self.report(
                    Diagnostic::error("service.signature", span, message)
                        .label(name.span, "the service has it here"),
                );
                continue;
            };
            let Some(ty) = &property.ty else {
                continue;
            };
            if self.program.comps[comp].cells[cell].span == property.name.span {
                continue;
            }
            let before = self.before();
            let wanted = self.written(ty, &TypeScope::module(place.module));
            self.take_back_names(before, ty.span);
            self.same_type(comp, cell, service, wanted);
        }
    }

    /// Reports a value of an implementation whose type is another one than in the service.
    fn same_type(&mut self, comp: CompId, cell: CellId, service: ServiceId, wanted: TyId) {
        let found = self.cell_type(comp, cell, Span::default());
        if found == wanted || self.has_error(found) || self.has_error(wanted) {
            return;
        }
        let (shown, own) = (self.show(wanted), self.show(found));
        let of = &self.program.comps[comp].cells[cell];
        let (name, span) = (of.name, of.span);
        let word = self.program.services[service].name;
        self.comps[comp].is_broken = true;
        self.report(Diagnostic::error(
            "service.signature",
            span,
            format!("`{name}` is a `{shown}` in the service `{word}`, and a `{own}` here"),
        ));
    }
}

/// The member with a name, if there is one.
fn named(members: &[ast::Member], name: Symbol) -> Option<&ast::Member> {
    let mut members = members.iter();
    members.find(|m| member_name(m).is_some_and(|n| n.name == name))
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
