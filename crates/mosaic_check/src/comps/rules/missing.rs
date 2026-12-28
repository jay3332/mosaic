//! Services that the app and the tests need, and that nobody gives them: only one with a body for everything is there by
//! itself.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::{Visitor, read::walk_expr};
use mosaic_ir::{CompId, Component, Expr, ExprKind, FuncBody, FuncId, ServiceId};

use mosaic_syntax::ast::ItemKind;

use crate::checker::Checker;
use crate::comps::{CompInfo, Sort};
use crate::decl::Needed;
use crate::hash::Set;
use crate::services::missing_services;
use crate::text::list_of_names;

/// From where components are reached.
struct Start {
    span: Span,
    /// The app, or the `test` or `render` whose `with` gives the services. What it lacks is one mistake.
    of: Span,
    /// The app, or a test.
    is_app: bool,
    given: Vec<ServiceId>,
    comps: Vec<CompId>,
}

impl Checker<'_> {
    /// Several functions of a component that use the same service without saying so are one mistake: it lacks a `consume`.
    pub(crate) fn consume_for_all(&mut self) {
        let comps = self.comps.iter_enumerated();
        let lacking = comps.filter(|(_, info)| {
            info.undeclared.len() > 1 && info.made_for.is_none() && info.sort != Sort::Primitive
        });
        let mut found: Vec<(CompId, Symbol, Vec<Span>)> = Vec::new();
        for (comp, info) in lacking {
            for (name, at) in &info.undeclared {
                match found.iter_mut().find(|(c, n, _)| *c == comp && n == name) {
                    Some((.., places)) => places.push(*at),
                    None => found.push((comp, *name, vec![*at])),
                }
            }
        }
        for (comp, name, places) in found.into_iter().filter(|(.., places)| places.len() > 1) {
            let reported = self.diagnostics.iter().enumerate().filter(|(_, d)| {
                d.code == "context.not_consumed" && places.contains(&d.span) && !d.fixes.is_empty()
            });
            let reported: Vec<usize> = reported.map(|(at, _)| at).collect();
            for at in reported {
                let mut diagnostic = self.diagnostics[at].clone();
                diagnostic.fixes.clear();
                diagnostic.notes.clear();
                self.diagnostics[at] = self.with_consume(comp, diagnostic, &[name]);
            }
        }
    }

    /// Reports what is missing for the app and for tests. The services that a component of a library needs are up to those
    /// who use it.
    pub(super) fn missing_implementations(&mut self) {
        let services = &self.program.services;
        if services.iter().all(|service| service.default.is_some()) {
            return;
        }
        let mut starts = Vec::new();
        if let Some(app) = &self.program.app {
            let implementations = app.provides.iter().map(|(_, provided)| provided.comp);
            let windows = app.windows.iter().map(|w| w.comp);
            let routes = app.routes.iter().map(|(_, comp)| *comp);
            let given = app.provides.iter().map(|(service, _)| *service);
            starts.push(Start {
                span: app.span,
                of: app.span,
                is_app: true,
                given: given.chain(self.apps.unclear.iter().copied()).collect(),
                comps: windows.chain(routes).chain(implementations).collect(),
            });
        }
        let mut found = Vec::new();
        let mut in_app = Vec::new();
        if let Some(app) = &self.program.app
            && let Some(func) = app.on_stop
        {
            let mut code = TestCode {
                checker: self,
                given: app.provides.iter().map(|(service, _)| *service).collect(),
                is_unclear: false,
                starts: &mut starts,
                missing: Vec::new(),
                seen: Set::default(),
            };
            code.func(func);
            let missing = code.missing.drain(..);
            in_app.extend(missing.map(|(service, span)| (service, span, app.span)));
        }
        for test in &self.program.tests {
            let mut code = TestCode {
                checker: self,
                given: test.services.iter().map(|(service, _)| *service).collect(),
                is_unclear: self.unclear_with.contains(&test.span),
                starts: &mut starts,
                missing: Vec::new(),
                seen: Set::default(),
            };
            code.func(test.func);
            for (service, value) in &test.services {
                code.entry(*service, &value.expr, code.given.clone(), test.span);
            }
            found.append(&mut code.missing);
        }
        let mut problems = Vec::new();
        let mut seen = Set::default();
        for start in &starts {
            for comp in &start.comps {
                for missing in missing_services(&self.program, *comp, &start.given) {
                    // The first user of each is enough.
                    if seen.insert((start.of, missing.service)) {
                        problems.push((missing, start.span, start.is_app));
                    }
                }
            }
        }
        for (service, span) in found {
            self.report(self.nobody_provides(service, span, None, false));
        }
        for (service, span, app) in in_app {
            if seen.insert((app, service)) {
                self.report(self.nobody_provides(service, span, None, true));
            }
        }
        for (missing, span, is_app) in problems {
            self.report(self.nobody_provides(missing.service, span, Some(missing.user), is_app));
        }
    }

    fn nobody_provides(
        &self,
        service: ServiceId,
        span: Span,
        user: Option<CompId>,
        is_app: bool,
    ) -> Diagnostic {
        let name = self.program.services[service].name;
        let message = match user {
            Some(comp) => format!(
                "`{}` needs the service `{name}`, and nothing provides it",
                self.comps[comp].name
            ),
            None => format!("this needs the service `{name}`, and nothing provides it"),
        };
        let mut diagnostic = Diagnostic::error("service.missing", span, message);
        let consumed = user.and_then(|comp| {
            let mut consumed = self.comps[comp].consumed.iter();
            consumed.find(|c| c.what == Needed::Service(service))
        });
        if let Some(consumed) = consumed.filter(|c| !self.project.is_std(c.name.span.file)) {
            diagnostic = diagnostic.label(consumed.name.span, "it is needed here");
        }
        let own = user.and_then(|comp| self.program.comps[comp].implements.as_ref());
        if own.is_some_and(|own| own.service == service) {
            return diagnostic.note(format!(
                "an implementation of `{name}` that uses `{name}` gets the one that is provided around it, and there is none; its own members are known without `{name}.`"
            ));
        }
        let place = self.services[service].place.ast.name.span;
        let known = self.implementers_of(service);
        if let Some(sig) = &self.services[service].made {
            let open = sig.sig.params.iter().filter(|p| !p.has_default);
            let open: Vec<Symbol> = open.map(|p| p.name).collect();
            let values: Vec<String> = open.iter().map(|p| format!("{p}: …")).collect();
            let made = format!("{name}({})", values.join(", "));
            let have = if open.len() == 1 { "has" } else { "have" };
            let open = list_of_names(open.iter());
            return diagnostic
                .label(
                    place,
                    format!("{open} {have} no value, so it is only there where it is made"),
                )
                .note(match is_app {
                    true => format!("make it in the app: `provide {name} = {made}`"),
                    false => format!("give it one: `with {{ {name}: {made} }}`"),
                });
        }
        let bodies = "it has functions without a body, so it needs an implementation";
        diagnostic = diagnostic.label(place, bodies);
        let ready: Vec<Symbol> = (known.iter())
            .filter(|comp| comp.props.iter().all(|p| p.default.is_some()))
            .map(|comp| comp.name)
            .collect();
        match (&ready[..], is_app) {
            ([only], true) => match self.provided_in_app(service, *only) {
                Some(edits) => {
                    let title = format!("provide `{only}` in the app");
                    diagnostic.fix_edits(FixStatus::Likely, title, edits)
                }
                None => diagnostic.note(format!(
                    "`{only}` implements it, which the app could `provide` if its module exported both"
                )),
            },
            (_, true) if known.is_empty() => diagnostic.note(format!(
                "write an implementation, `service My{} for {name} {{ … }}`, and provide it in the app",
                capital(name.as_str())
            )),
            (_, true) => {
                let names = list_of_names(known.iter().map(|comp| comp.name));
                diagnostic.note(format!("provide one of its implementations in the app: {names}"))
            }
            _ => {
                let example = ready.first().map_or_else(
                    || format!("Fake{}", capital(name.as_str())),
                    Symbol::to_string,
                );
                diagnostic.note(format!("give it one: `with {{ {name}: {example}() }}`"))
            }
        }
    }

    /// What implements a service, besides the service itself.
    fn implementers_of(&self, service: ServiceId) -> Vec<&Component> {
        let name = self.program.services[service].name;
        let is_one = |comp: &&Component| {
            let of = comp.implements.as_ref().map(|i| i.service);
            of == Some(service) && comp.name != name
        };
        self.program.comps.iter().filter(is_one).collect()
    }

    /// What to write for a service that can't be made itself.
    pub fn instead_of_service(&self, service: ServiceId) -> String {
        let name = self.program.services[service].name;
        let known = self.implementers_of(service);
        let names = list_of_names(known.iter().map(|comp| comp.name));
        match &known[..] {
            [] => format!(
                "it leaves functions open, which an implementation has: `service My{} for {name} {{ … }}`",
                capital(name.as_str())
            ),
            [_] => format!("it leaves functions open, and {names} implements it"),
            _ => format!("it leaves functions open, and {names} implement it"),
        }
    }

    /// The changes that make the app provide an implementation of a service.
    fn provided_in_app(&self, service: ServiceId, implementation: Symbol) -> Option<Vec<Edit>> {
        let app = self.others.iter().find(|other| {
            matches!(other.item.kind, ItemKind::App(_)) && !self.modules[other.module].is_std
        })?;
        let name = self.program.services[service].name;
        let is_it = |c: &&CompInfo<'_>| {
            c.name == implementation && matches!(c.sort, Sort::Service(of) if of == service)
        };
        let by = self.comps.iter().find(is_it)?.def?;
        let mut edits = self.reach(app.module, name, self.services[service].place.def)?;
        edits.extend(self.reach(app.module, implementation, by)?);
        let (at, is_alone) = self.start_of_app()?;
        let line = format!("\n  provide {name} = {implementation}()");
        edits.push(Edit {
            span: at,
            text: if is_alone { line } else { format!("{line}\n ") },
        });
        Some(edits)
    }

    /// Where the first line of the app goes, and whether nothing else follows on the line.
    fn start_of_app(&self) -> Option<(Span, bool)> {
        let name = self.program.app.as_ref()?.span;
        let text = &self.project.sources().file(name.file).text;
        let after = &text[name.end as usize..];
        let brace = after.find('{')?;
        let at = name.end + brace as u32 + 1;
        let rest = after[brace + 1..].lines().next().unwrap_or("");
        Some((Span::new(name.file, at, at), rest.trim().is_empty()))
    }
}

/// `LogOf` for `log_of`.
fn capital(name: &str) -> String {
    let words = name.split('_').filter(|word| !word.is_empty());
    words.fold(String::new(), |mut all, word| {
        let mut chars = word.chars();
        all.extend(chars.next().into_iter().flat_map(char::to_uppercase));
        all.push_str(chars.as_str());
        all
    })
}

// Tests

/// Goes through what a test does itself.
struct TestCode<'t, 'a> {
    checker: &'t Checker<'a>,
    given: Vec<ServiceId>,
    /// What it is given isn't known.
    is_unclear: bool,
    starts: &'t mut Vec<Start>,
    /// Services that its code needs, and where first.
    missing: Vec<(ServiceId, Span)>,
    seen: Set<FuncId>,
}

impl TestCode<'_, '_> {
    fn func(&mut self, id: FuncId) {
        if !self.seen.insert(id) {
            return;
        }
        let checker = self.checker;
        if let FuncBody::Expr(body) = &checker.program.funcs[id].body {
            self.expr(body);
        }
    }

    /// An entry of a `with`. The entries see each other, and an implementation that uses its own service gets the one
    /// around it.
    fn entry(&mut self, service: ServiceId, value: &Expr, mut given: Vec<ServiceId>, of: Span) {
        let ExprKind::MakeService(comp, _) = &value.kind else {
            self.expr(value);
            return;
        };
        if let Some(at) = given.iter().rposition(|s| *s == service) {
            given.remove(at);
        }
        if !self.is_unclear {
            self.starts.push(Start {
                span: value.span,
                of,
                is_app: false,
                given,
                comps: vec![*comp],
            });
        }
        walk_expr(self, value);
    }

    fn needs(&mut self, service: ServiceId, span: Span) {
        let is_there = self.given.contains(&service)
            || self.is_unclear
            || self.checker.program.services[service].default.is_some();
        // The entry after `with` is one mistake, however often the service is used.
        if !is_there && self.missing.iter().all(|(known, _)| *known != service) {
            self.missing.push((service, span));
        }
    }
}

impl Visitor for TestCode<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.needs(*service, e.span);
            }
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => {
                let needs = self.checker.funcs[*func].needs.iter().flatten();
                let services: Vec<ServiceId> = needs
                    .filter_map(|need| match need.what {
                        Needed::Service(service) => Some(service),
                        _ => None,
                    })
                    .collect();
                for service in services {
                    self.needs(service, e.span);
                }
            }
            ExprKind::Closure(func, _) | ExprKind::Background(func, _) => self.func(*func),
            ExprKind::MakeService(comp, _) if !self.is_unclear => {
                self.starts.push(Start {
                    span: e.span,
                    of: e.span,
                    is_app: false,
                    given: self.given.clone(),
                    comps: vec![*comp],
                });
            }
            ExprKind::Render(render) => {
                if self.is_unclear || self.checker.unclear_with.contains(&e.span) {
                    return;
                }
                let mut given = self.given.clone();
                given.extend(render.services.iter().map(|(service, _)| *service));
                for (_, value) in &render.props {
                    self.expr(value);
                }
                for (_, value) in &render.contexts {
                    self.expr(value);
                }
                self.starts.push(Start {
                    span: e.span,
                    of: e.span,
                    is_app: false,
                    given: given.clone(),
                    comps: vec![render.comp],
                });
                for (service, value) in &render.services {
                    self.entry(*service, value, given.clone(), e.span);
                }
                return;
            }
            _ => {}
        }
        walk_expr(self, e);
    }
}
