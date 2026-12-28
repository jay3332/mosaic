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
use crate::services::{Level, Needs, Start};
use crate::text::list_of_names;

/// What is shown or made, and where the program says so.
struct Place {
    start: Start,
    span: Span,
    /// The app, or the `test` or `render` whose `with` gives the services. What it lacks is one mistake.
    of: Span,
    /// The app, or a test.
    is_app: bool,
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

    /// Reports what is missing for the app and for tests, and implementations that need each other. The services that a
    /// component of a library needs are up to those who use it.
    pub(super) fn missing_implementations(&mut self) {
        let mut places = Vec::new();
        let mut levels = Vec::new();
        let mut found = Vec::new();
        let mut in_app = Vec::new();
        if let Some(app) = &self.program.app {
            let entries = app.provides.iter().map(|(of, by)| (*of, Some(by.comp)));
            levels.push(Level {
                span: app.span,
                entries: entries.collect(),
                around: self.apps.unclear.clone(),
            });
            let given: Vec<_> = app.provides.iter().map(|(service, _)| *service).collect();
            let unclear = &self.apps.unclear;
            let place = |comp, own| Place {
                start: Start {
                    comp,
                    props: None,
                    provided: given.iter().chain(unclear).copied().collect(),
                    own,
                },
                span: app.span,
                of: app.span,
                is_app: true,
            };
            // What the routes show is in the views of a window.
            places.extend(app.windows.iter().map(|w| place(w.comp, None)));
            places.extend(
                app.provides
                    .iter()
                    .map(|(of, by)| place(by.comp, Some(*of))),
            );
            if let Some(func) = app.on_stop {
                let mut code = TestCode {
                    checker: self,
                    given,
                    is_unclear: false,
                    places: &mut places,
                    levels: &mut levels,
                    missing: Vec::new(),
                    seen: Set::default(),
                    at: func,
                };
                code.func(func);
                let missing = code.missing.drain(..);
                in_app.extend(missing.map(|(service, span)| (service, span, app.span)));
            }
        }
        for test in &self.program.tests {
            let mut code = TestCode {
                checker: self,
                given: test.services.iter().map(|(service, _)| *service).collect(),
                is_unclear: self.unclear_with.contains(&test.span),
                places: &mut places,
                levels: &mut levels,
                missing: Vec::new(),
                seen: Set::default(),
                at: test.func,
            };
            code.func(test.func);
            let entries = test.services.iter().map(|(of, value)| (*of, &value.expr));
            code.entries(&entries.collect::<Vec<_>>(), Vec::new(), test.span);
            found.append(&mut code.missing);
        }
        self.service_circles(&levels);
        for (service, span) in found {
            self.report(self.nobody_provides(service, span, None, false));
        }
        let services = &self.program.services;
        if services.iter().all(|service| service.default.is_some()) {
            return;
        }
        let mut problems = Vec::new();
        let mut needs = Needs::new(&self.program);
        let mut seen = Set::default();
        for place in &places {
            for missing in needs.missing(&place.start) {
                // The first user of each is enough.
                if seen.insert((place.of, missing.service)) {
                    problems.push((missing, place.span, place.is_app));
                }
            }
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
        // One that uses the service itself wouldn't be enough.
        let known: Vec<_> = (known.into_iter())
            .filter(|comp| !comp.consumes.contains(&service))
            .collect();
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
    places: &'t mut Vec<Place>,
    levels: &'t mut Vec<Level>,
    /// Services that its code needs, and where first.
    missing: Vec<(ServiceId, Span)>,
    seen: Set<FuncId>,
    /// The function that is looked at.
    at: FuncId,
}

impl TestCode<'_, '_> {
    fn func(&mut self, id: FuncId) {
        if !self.seen.insert(id) {
            return;
        }
        let checker = self.checker;
        if let FuncBody::Expr(body) = &checker.program.funcs[id].body {
            let around = std::mem::replace(&mut self.at, id);
            self.expr(body);
            self.at = around;
        }
    }

    fn place(&mut self, start: Start, span: Span, of: Span) {
        if !self.is_unclear {
            self.places.push(Place {
                start,
                span,
                of,
                is_app: false,
            });
        }
    }

    /// The entries of a `with`, with the services that are provided around it. They see each other, and an implementation
    /// that uses its own service gets the one around it.
    fn entries(&mut self, entries: &[(ServiceId, &Expr)], around: Vec<ServiceId>, of: Span) {
        let mut level = Vec::new();
        for (service, value) in entries {
            let ExprKind::MakeService(comp, _) = &value.kind else {
                level.push((*service, None));
                self.expr(value);
                continue;
            };
            level.push((*service, Some(*comp)));
            let given = entries.iter().map(|(other, _)| other).chain(&around);
            let start = Start {
                comp: *comp,
                props: None,
                provided: given.copied().collect(),
                own: Some(*service).filter(|service| !around.contains(service)),
            };
            self.place(start, value.span, of);
            walk_expr(self, value);
        }
        if !self.is_unclear && !level.is_empty() {
            self.levels.push(Level {
                span: of,
                entries: level,
                around,
            });
        }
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
            ExprKind::MakeService(comp, _) => {
                let start = Start {
                    comp: *comp,
                    props: None,
                    provided: self.given.clone(),
                    own: None,
                };
                self.place(start, e.span, e.span);
            }
            ExprKind::Render(render) => {
                if self.is_unclear || self.checker.unclear_with.contains(&e.span) {
                    return;
                }
                for (_, value) in &render.props {
                    self.expr(value);
                }
                for (_, value) in &render.contexts {
                    self.expr(value);
                }
                let own = render.services.iter().map(|(service, _)| service);
                let start = Start {
                    comp: render.comp,
                    props: Some((self.at, render.props.clone())),
                    provided: self.given.iter().chain(own).copied().collect(),
                    own: None,
                };
                self.place(start, e.span, e.span);
                let entries = render.services.iter().map(|(of, value)| (*of, value));
                self.entries(&entries.collect::<Vec<_>>(), self.given.clone(), e.span);
                return;
            }
            _ => {}
        }
        walk_expr(self, e);
    }
}
